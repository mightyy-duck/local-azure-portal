//! Minimal Azure Storage REST client (SharedKeyLite) for Azurite: blobs, queues, tables.
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use hmac::{Hmac, Mac};
use portal_core::{Error, Result};
use serde::Deserialize;
use sha2::Sha256;

pub const API_VERSION: &str = "2021-08-06";

#[derive(Clone)]
pub struct Account {
    pub name: String,
    pub key: String,
    pub blob: (String, u16),
    pub queue: (String, u16),
    pub table: (String, u16),
}

#[derive(Clone, Copy, PartialEq)]
pub enum Svc {
    Blob,
    Queue,
    Table,
}

pub struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
    /// response headers, names lower-cased
    pub headers: Vec<(String, String)>,
}

impl Reply {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
}

impl Account {
    fn target(&self, s: Svc) -> &(String, u16) {
        match s {
            Svc::Blob => &self.blob,
            Svc::Queue => &self.queue,
            Svc::Table => &self.table,
        }
    }

    /// Sign a string-to-sign with the account key (SAS generation).
    pub fn sign(&self, sts: &str) -> String {
        self.hmac(sts)
    }

    fn hmac(&self, sts: &str) -> String {
        let key = B64.decode(&self.key).unwrap_or_default();
        let mut mac = Hmac::<Sha256>::new_from_slice(&key).expect("hmac key");
        mac.update(sts.as_bytes());
        B64.encode(mac.finalize().into_bytes())
    }

    /// Table service: SharedKeyLite = Date \n CanonicalizedResource (only `comp` is canonicalized).
    fn sign_table(&self, date: &str, path: &str, comp: Option<&str>) -> String {
        let mut canon = format!("/{}{}", self.name, path);
        if let Some(c) = comp {
            canon.push_str(&format!("?comp={c}"));
        }
        format!("SharedKeyLite {}:{}", self.name, self.hmac(&format!("{date}\n{canon}")))
    }

    /// Blob/queue: full SharedKey.
    #[allow(clippy::too_many_arguments)]
    fn sign_full(&self, verb: &str, len: usize, ctype: &str, xms: &[(String, String)], path: &str, query: &[(&str, String)]) -> String {
        let mut h: Vec<(String, String)> = xms.iter().map(|(k, v)| (k.to_ascii_lowercase(), v.trim().to_string())).collect();
        h.sort();
        let canon_headers: String = h.iter().map(|(k, v)| format!("{k}:{v}\n")).collect();
        let mut q: Vec<(String, String)> = query.iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (k.to_ascii_lowercase(), v.clone())).collect();
        q.sort();
        let canon_q: String = q.iter().map(|(k, v)| format!("\n{k}:{v}")).collect();
        let len = if len == 0 { String::new() } else { len.to_string() };
        let sts = format!("{verb}\n\n\n{len}\n\n{ctype}\n\n\n\n\n\n\n{canon_headers}/{}{}{canon_q}", self.name, path);
        format!("SharedKey {}:{}", self.name, self.hmac(&sts))
    }

    /// `path` is the resource path *below* the account (e.g. `/container/blob`), already URL-encoded.
    pub async fn call(
        &self,
        s: Svc,
        method: &str,
        path: &str,
        query: &[(&str, String)],
        headers: &[(&str, String)],
        body: Vec<u8>,
        content_type: &str,
    ) -> Result<Reply> {
        let date = chrono::Utc::now().format("%a, %d %b %Y %H:%M:%S GMT").to_string();
        let query: Vec<(&str, String)> = query.iter().filter(|(_, v)| !v.is_empty()).cloned().collect();
        let query = &query[..];
        let full_path = if path.is_empty() { format!("/{}/", self.name) } else { format!("/{}{}", self.name, path) };
        let auth = if s == Svc::Table {
            let comp = query.iter().find(|(k, _)| *k == "comp").map(|(_, v)| v.as_str());
            self.sign_table(&date, &full_path, comp)
        } else {
            let mut xms: Vec<(String, String)> = vec![("x-ms-date".into(), date.clone()), ("x-ms-version".into(), API_VERSION.into())];
            xms.extend(headers.iter().filter(|(k, _)| k.to_ascii_lowercase().starts_with("x-ms-")).map(|(k, v)| (k.to_string(), v.clone())));
            self.sign_full(method, body.len(), content_type, &xms, &full_path, query)
        };
        // Azurite derives the account from the Host header when it is not an IP, so dial a resolved IP.
        let sa = crate::net::addr(self.target(s))?;
        let url = format!("http://{}{}", sa, full_path);
        let client = reqwest::Client::new();
        let m = reqwest::Method::from_bytes(method.as_bytes()).map_err(|e| Error::Invalid(e.to_string()))?;
        let mut rb = client
            .request(m, &url)
            .query(query)
            .header("x-ms-date", &date)
            .header("x-ms-version", API_VERSION)
            .header("Authorization", auth);
        if s == Svc::Table {
            rb = rb
                .header("Date", &date)
                .header("Accept", "application/json;odata=nometadata")
                .header("DataServiceVersion", "3.0;NetFx")
                .header("MaxDataServiceVersion", "3.0;NetFx");
        }
        // Table lite uses Date header; blob/queue lite uses x-ms-date. Both are sent.
        if !content_type.is_empty() {
            rb = rb.header("Content-Type", content_type);
        }
        for (k, v) in headers {
            rb = rb.header(*k, v);
        }
        let resp = rb.body(body).send().await.map_err(|e| Error::Provider(format!("storage request failed: {e}")))?;
        let status = resp.status().as_u16();
        let headers = resp.headers().iter().map(|(k, v)| (k.as_str().to_string(), v.to_str().unwrap_or_default().to_string())).collect();
        let body = resp.bytes().await.map_err(|e| Error::Provider(e.to_string()))?.to_vec();
        Ok(Reply { status, body, headers })
    }

    pub async fn ok(&self, s: Svc, method: &str, path: &str, query: &[(&str, String)], headers: &[(&str, String)], body: Vec<u8>, ct: &str) -> Result<Reply> {
        let r = self.call(s, method, path, query, headers, body, ct).await?;
        if r.status >= 400 {
            let msg = summarize(&r.body);
            return Err(match r.status {
                400 => Error::Invalid(msg),
                404 => Error::NotFound(msg),
                409 => Error::Conflict(msg),
                s => Error::Provider(format!("storage returned {s}: {msg}")),
            });
        }
        Ok(r)
    }
}

fn summarize(b: &[u8]) -> String {
    let t = String::from_utf8_lossy(b);
    // Pull <Message>…</Message> if present.
    if let (Some(a), Some(z)) = (t.find("<Message>"), t.find("</Message>")) {
        return t[a + 9..z].lines().next().unwrap_or("").to_string();
    }
    t.chars().take(200).collect()
}

pub fn enc_path(p: &str) -> String {
    p.split('/').map(|s| urlencoding::encode(s).into_owned()).collect::<Vec<_>>().join("/")
}

// ---- XML shapes ----
#[derive(Deserialize, Default)]
pub struct ContainerList {
    #[serde(rename = "Containers", default)]
    pub containers: Containers,
}
#[derive(Deserialize, Default)]
pub struct Containers {
    #[serde(rename = "Container", default)]
    pub items: Vec<ContainerItem>,
}
#[derive(Deserialize)]
pub struct ContainerItem {
    #[serde(rename = "Name")]
    pub name: String,
    #[serde(rename = "Properties", default)]
    pub props: Props,
}
#[derive(Deserialize, Default)]
pub struct Props {
    #[serde(rename = "Last-Modified")]
    pub last_modified: Option<String>,
    #[serde(rename = "Content-Length")]
    pub length: Option<u64>,
    #[serde(rename = "Content-Type")]
    pub content_type: Option<String>,
}
#[derive(Deserialize, Default)]
pub struct BlobList {
    #[serde(rename = "Blobs", default)]
    pub blobs: Blobs,
}
#[derive(Deserialize, Default)]
pub struct Blobs {
    #[serde(rename = "Blob", default)]
    pub blob: Vec<BlobItem>,
    #[serde(rename = "BlobPrefix", default)]
    pub prefix: Vec<BlobPrefix>,
}
#[derive(Deserialize)]
pub struct BlobItem {
    #[serde(rename = "Name")]
    pub name: String,
    #[serde(rename = "Properties", default)]
    pub props: Props,
}
#[derive(Deserialize)]
pub struct BlobPrefix {
    #[serde(rename = "Name")]
    pub name: String,
}
#[derive(Deserialize, Default)]
pub struct QueueList {
    #[serde(rename = "Queues", default)]
    pub queues: Queues,
}
#[derive(Deserialize, Default)]
pub struct Queues {
    #[serde(rename = "Queue", default)]
    pub items: Vec<QueueItem>,
}
#[derive(Deserialize)]
pub struct QueueItem {
    #[serde(rename = "Name")]
    pub name: String,
}
#[derive(Deserialize, Default)]
pub struct MessageList {
    #[serde(rename = "QueueMessage", default)]
    pub items: Vec<Message>,
}
#[derive(Deserialize)]
pub struct Message {
    #[serde(rename = "MessageId")]
    pub id: String,
    #[serde(rename = "InsertionTime", default)]
    pub inserted: String,
    #[serde(rename = "DequeueCount", default)]
    pub dequeue_count: u32,
    #[serde(rename = "MessageText", default)]
    pub text: String,
}

pub fn parse_xml<'a, T: Deserialize<'a>>(b: &'a [u8]) -> Result<T> {
    let s = std::str::from_utf8(b).map_err(|e| Error::Provider(e.to_string()))?;
    quick_xml::de::from_str(s).map_err(|e| Error::Provider(format!("bad storage response: {e}")))
}

pub fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
