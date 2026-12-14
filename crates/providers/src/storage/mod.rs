mod client;
use crate::*;
use client::*;
use docker_driver::{free_port, LABEL_RESOURCE};
use portal_core::Error;
use serde_json::json;
use base64::{engine::general_purpose::STANDARD as B64, Engine};

pub struct Storage;
pub const TYPE: &str = "Microsoft.Storage/storageAccounts";

fn new_key() -> String {
    let key: Vec<u8> = (0..64).map(|_| rand::random::<u8>()).collect();
    B64.encode(key)
}

fn account(res: &Resource) -> Result<Account> {
    Ok(Account {
        name: res.prop_str("accountName").unwrap_or(&res.name).to_string(),
        key: res.secret_str("accountKey").unwrap_or_default().to_string(),
        blob: net::target(res, "azurite", port_prop(res, "blob").ok_or_else(|| Error::Invalid("not provisioned".into()))?, 10000),
        queue: net::target(res, "azurite", port_prop(res, "queue").unwrap_or(0), 10001),
        table: net::target(res, "azurite", port_prop(res, "table").unwrap_or(0), 10002),
    })
}

#[async_trait]
impl ServiceProvider for Storage {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            resource_type: TYPE.into(),
            title: "Storage account".into(),
            description: "Blob, Queue and Table storage (Azurite emulator) with a built-in Storage Explorer.".into(),
            category: "Storage".into(),
            est_ram_mb: 100,
            schema: json!({"type":"object","properties":{}}),
            eula: None,
        }
    }

    fn prepare(&self, res: &mut Resource, _req: &Value) -> Result<()> {
        let n = &res.name;
        if !(3..=24).contains(&n.len()) || !n.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()) {
            return Err(Error::Invalid("storage account name must be 3-24 lowercase letters and digits".into()));
        }
        res.set_prop("accountName", json!(n.clone()));
        res.set_prop("ports", json!({"blob": free_port(), "queue": free_port(), "table": free_port()}));
        let key: Vec<u8> = (0..64).map(|_| rand::random::<u8>()).collect();
        res.set_secret("accountKey", json!(B64.encode(key)));
        res.set_secret("accountKey2", json!(new_key()));
        Ok(())
    }

    fn containers(&self, res: &Resource) -> Vec<ContainerSpec> {
        let key = res.secret_str("accountKey").unwrap_or_default();
        vec![ContainerSpec {
            name: container_name(res, "azurite"),
            image: "mcr.microsoft.com/azure-storage/azurite".into(),
            env: vec![("AZURITE_ACCOUNTS".into(), match res.secret_str("accountKey2") {
                Some(k2) if !k2.is_empty() => format!("{}:{}:{}", res.name, key, k2),
                _ => format!("{}:{}", res.name, key),
            })],
            cmd: Some(
                ["azurite", "--blobHost", "0.0.0.0", "--queueHost", "0.0.0.0", "--tableHost", "0.0.0.0", "--location", "/data", "--loose", "--skipApiVersionCheck", "--disableProductStyleUrl"]
                    .iter().map(|s| s.to_string()).collect(),
            ),
            ports: vec![
                (port_prop(res, "blob").unwrap_or(10000), 10000),
                (port_prop(res, "queue").unwrap_or(10001), 10001),
                (port_prop(res, "table").unwrap_or(10002), 10002),
            ],
            volumes: vec![(volume_name(res, "azurite"), "/data".into())],
            memory_mb: Some(256),
            labels: [(LABEL_RESOURCE.to_string(), res.id.clone())].into(),
            ..Default::default()
        }]
    }

    fn ready_port(&self, res: &Resource) -> Option<u16> {
        port_prop(res, "table") // last service to come up
    }

    fn connection(&self, res: &Resource) -> ConnectionInfo {
        let n = &res.name;
        let key = res.secret_str("accountKey").unwrap_or_default();
        let (b, q, t) = (port_prop(res, "blob").unwrap_or(0), port_prop(res, "queue").unwrap_or(0), port_prop(res, "table").unwrap_or(0));
        let mut c = ConnectionInfo::default();
        c.endpoints.insert("blob".into(), format!("http://127.0.0.1:{b}/{n}"));
        c.endpoints.insert("queue".into(), format!("http://127.0.0.1:{q}/{n}"));
        c.endpoints.insert("table".into(), format!("http://127.0.0.1:{t}/{n}"));
        c.endpoints.insert("account name".into(), n.clone());
        c.keys.insert("key1".into(), key.into());
        let conn = |k: &str| format!("DefaultEndpointsProtocol=http;AccountName={n};AccountKey={k};BlobEndpoint=http://127.0.0.1:{b}/{n};QueueEndpoint=http://127.0.0.1:{q}/{n};TableEndpoint=http://127.0.0.1:{t}/{n};");
        c.connection_strings.insert("connection string".into(), conn(key));
        // for other containers on the portal network (e.g. a Function App's AzureWebJobsStorage)
        let h = container_name(res, "azurite");
        c.connection_strings.insert("connection string (internal, for containers)".into(), format!(
            "DefaultEndpointsProtocol=http;AccountName={n};AccountKey={key};BlobEndpoint=http://{h}:10000/{n};QueueEndpoint=http://{h}:10001/{n};TableEndpoint=http://{h}:10002/{n};"));
        if let Some(k2) = res.secret_str("accountKey2").filter(|k| !k.is_empty()) {
            c.keys.insert("key2".into(), k2.into());
            c.connection_strings.insert("connection string (key2)".into(), conn(k2));
        }
        c
    }

    fn rotate_secret(&self, res: &mut Resource, which: &str) -> Result<()> {
        match which.to_ascii_lowercase().as_str() {
            "key1" => res.set_secret("accountKey", json!(new_key())),
            "key2" => res.set_secret("accountKey2", json!(new_key())),
            other => return Err(Error::Invalid(format!("unknown key '{other}' (use key1 or key2)"))),
        }
        Ok(())
    }

    async fn data(&self, res: &Resource, req: DataRequest) -> Result<DataResponse> {
        let a = account(res)?;
        let seg: Vec<&str> = req.path.split('/').filter(|s| !s.is_empty()).collect();
        let m = req.method.as_str();
        let q = |k: &str| req.query.get(k).cloned().unwrap_or_default();
        match (seg.as_slice(), m) {
            // ---------- blobs ----------
            (["containers"], "GET") => {
                let r = a.ok(Svc::Blob, "GET", "", &[("comp", "list".into())], &[], vec![], "").await?;
                let l: ContainerList = parse_xml(&r.body)?;
                Ok(DataResponse::json(200, &json!(l.containers.items.iter().map(|c| json!({"name": c.name, "lastModified": c.props.last_modified})).collect::<Vec<_>>())))
            }
            (["containers", c], "PUT") => {
                let r = a.call(Svc::Blob, "PUT", &format!("/{}", enc_path(c)), &[("restype", "container".into())], &[], vec![], "").await?;
                if r.status >= 400 && r.status != 409 {
                    return Err(Error::Invalid(format!("storage returned {} (names must be 3-63 lowercase letters, digits or '-')", r.status)));
                }
                Ok(DataResponse::empty(if r.status == 409 { 409 } else { 201 }))
            }
            (["containers", c], "DELETE") => {
                a.ok(Svc::Blob, "DELETE", &format!("/{}", enc_path(c)), &[("restype", "container".into())], &[], vec![], "").await?;
                Ok(DataResponse::empty(204))
            }
            (["containers", c, "blobs"], "GET") => {
                let r = a.ok(Svc::Blob, "GET", &format!("/{}", enc_path(c)),
                    &[("restype", "container".into()), ("comp", "list".into()), ("prefix", q("prefix")), ("delimiter", "/".into())], &[], vec![], "").await?;
                let l: BlobList = parse_xml(&r.body)?;
                Ok(DataResponse::json(200, &json!({
                    "blobs": l.blobs.blob.iter().map(|b| json!({"name": b.name, "size": b.props.length, "contentType": b.props.content_type, "lastModified": b.props.last_modified})).collect::<Vec<_>>(),
                    "prefixes": l.blobs.prefix.iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
                })))
            }
            (["containers", c, "blob"], "PUT") => {
                let ct = req.content_type.clone().unwrap_or_else(|| "application/octet-stream".into());
                a.ok(Svc::Blob, "PUT", &format!("/{}/{}", enc_path(c), enc_path(&q("name"))), &[],
                    &[("x-ms-blob-type", "BlockBlob".into()), ("x-ms-blob-content-type", ct.clone())], req.body, &ct).await?;
                Ok(DataResponse::empty(201))
            }
            (["containers", c, "blob"], "GET") => {
                let r = a.ok(Svc::Blob, "GET", &format!("/{}/{}", enc_path(c), enc_path(&q("name"))), &[], &[], vec![], "").await?;
                let ct = mime_guess_ct(&q("name"));
                Ok(DataResponse { status: 200, content_type: ct, body: r.body })
            }
            (["containers", c, "blob"], "DELETE") => {
                a.ok(Svc::Blob, "DELETE", &format!("/{}/{}", enc_path(c), enc_path(&q("name"))), &[], &[], vec![], "").await?;
                Ok(DataResponse::empty(204))
            }
            // ---------- queues ----------
            (["queues"], "GET") => {
                let r = a.ok(Svc::Queue, "GET", "", &[("comp", "list".into())], &[], vec![], "").await?;
                let l: QueueList = parse_xml(&r.body)?;
                Ok(DataResponse::json(200, &json!(l.queues.items.iter().map(|x| json!({"name": x.name})).collect::<Vec<_>>())))
            }
            (["queues", n], "PUT") => {
                a.ok(Svc::Queue, "PUT", &format!("/{}", enc_path(n)), &[], &[], vec![], "").await?;
                Ok(DataResponse::empty(201))
            }
            (["queues", n], "DELETE") => {
                a.ok(Svc::Queue, "DELETE", &format!("/{}", enc_path(n)), &[], &[], vec![], "").await?;
                Ok(DataResponse::empty(204))
            }
            (["queues", n, "messages"], "GET") => {
                let r = a.ok(Svc::Queue, "GET", &format!("/{}/messages", enc_path(n)), &[("peekonly", "true".into()), ("numofmessages", "32".into())], &[], vec![], "").await?;
                let l: MessageList = parse_xml(&r.body)?;
                Ok(DataResponse::json(200, &json!(l.items.iter().map(|x| json!({"id": x.id, "insertionTime": x.inserted, "dequeueCount": x.dequeue_count, "text": x.text})).collect::<Vec<_>>())))
            }
            (["queues", n, "messages"], "POST") => {
                let text = String::from_utf8_lossy(&req.body).to_string();
                let xml = format!("<QueueMessage><MessageText>{}</MessageText></QueueMessage>", xml_escape(&text));
                a.ok(Svc::Queue, "POST", &format!("/{}/messages", enc_path(n)), &[], &[], xml.into_bytes(), "application/xml").await?;
                Ok(DataResponse::empty(201))
            }
            (["queues", n, "messages"], "DELETE") => {
                a.ok(Svc::Queue, "DELETE", &format!("/{}/messages", enc_path(n)), &[], &[], vec![], "").await?;
                Ok(DataResponse::empty(204))
            }
            // ---------- tables ----------
            (["tables"], "GET") => {
                let r = a.ok(Svc::Table, "GET", "/Tables", &[], &[], vec![], "").await?;
                let v: Value = serde_json::from_slice(&r.body)?;
                let names: Vec<Value> = v["value"].as_array().cloned().unwrap_or_default().iter().map(|t| json!({"name": t["TableName"]})).collect();
                Ok(DataResponse::json(200, &json!(names)))
            }
            (["tables", t], "PUT") => {
                let r = a.call(Svc::Table, "POST", "/Tables", &[], &[("Prefer", "return-no-content".into())], json!({"TableName": t}).to_string().into_bytes(), "application/json").await?;
                if r.status >= 400 && r.status != 409 {
                    return Err(Error::Invalid(format!("storage returned {} (names must be 3-63 lowercase letters, digits or '-')", r.status)));
                }
                Ok(DataResponse::empty(if r.status == 409 { 409 } else { 201 }))
            }
            (["tables", t], "DELETE") => {
                a.ok(Svc::Table, "DELETE", &format!("/Tables('{t}')"), &[], &[], vec![], "").await?;
                Ok(DataResponse::empty(204))
            }
            (["tables", t, "entities"], "GET") => {
                let mut qs: Vec<(&str, String)> = vec![("$top", "200".into())];
                if !q("filter").is_empty() {
                    qs.push(("$filter", q("filter")));
                }
                let r = a.ok(Svc::Table, "GET", &format!("/{}()", enc_path(t)), &qs, &[], vec![], "").await?;
                let v: Value = serde_json::from_slice(&r.body)?;
                Ok(DataResponse::json(200, &v["value"]))
            }
            (["tables", t, "entities"], "POST") => {
                a.ok(Svc::Table, "POST", &format!("/{}", enc_path(t)), &[], &[("Prefer", "return-no-content".into())], req.body, "application/json").await?;
                Ok(DataResponse::empty(201))
            }
            (["tables", t, "entities"], "DELETE") => {
                let path = format!("/{}(PartitionKey='{}',RowKey='{}')", enc_path(t), q("pk").replace('\'', "''"), q("rk").replace('\'', "''"));
                a.ok(Svc::Table, "DELETE", &path, &[], &[("If-Match", "*".into())], vec![], "").await?;
                Ok(DataResponse::empty(204))
            }
            // ---------- blob properties / metadata, container access level ----------
            (["containers", c, "blob", "properties"], "GET") => {
                let r = a.ok(Svc::Blob, "HEAD", &format!("/{}/{}", enc_path(c), enc_path(&q("name"))), &[], &[], vec![], "").await?;
                let h = |k: &str| r.header(k).unwrap_or_default().to_string();
                let metadata: serde_json::Map<String, Value> = r.headers.iter()
                    .filter_map(|(k, v)| k.strip_prefix("x-ms-meta-").map(|n| (n.to_string(), json!(v)))).collect();
                Ok(DataResponse::json(200, &json!({
                    "name": q("name"), "contentType": h("content-type"), "size": h("content-length").parse::<u64>().unwrap_or(0),
                    "etag": h("etag"), "lastModified": h("last-modified"), "blobType": h("x-ms-blob-type"),
                    "accessTier": h("x-ms-access-tier"), "leaseState": h("x-ms-lease-state"),
                    "cacheControl": h("cache-control"), "contentEncoding": h("content-encoding"), "contentDisposition": h("content-disposition"),
                    "metadata": metadata,
                })))
            }
            (["containers", c, "blob", "properties"], "PUT") => {
                let b: Value = serde_json::from_slice(&req.body).map_err(|e| Error::Invalid(e.to_string()))?;
                let path = format!("/{}/{}", enc_path(c), enc_path(&q("name")));
                let mut hdrs: Vec<(&str, String)> = Vec::new();
                for (field, header) in [("contentType", "x-ms-blob-content-type"), ("cacheControl", "x-ms-blob-cache-control"),
                    ("contentEncoding", "x-ms-blob-content-encoding"), ("contentDisposition", "x-ms-blob-content-disposition")] {
                    if let Some(v) = b[field].as_str().filter(|v| !v.is_empty()) {
                        hdrs.push((header, v.to_string()));
                    }
                }
                a.ok(Svc::Blob, "PUT", &path, &[("comp", "properties".into())], &hdrs, vec![], "").await?;
                if let Some(m) = b["metadata"].as_object() {
                    let owned: Vec<(String, String)> = m.iter().map(|(k, v)| (format!("x-ms-meta-{k}"), v.as_str().unwrap_or_default().to_string())).collect();
                    let hs: Vec<(&str, String)> = owned.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
                    a.ok(Svc::Blob, "PUT", &path, &[("comp", "metadata".into())], &hs, vec![], "").await?;
                }
                Ok(DataResponse::json(200, &json!({"ok": true})))
            }
            (["containers", c, "access"], "GET") => {
                let r = a.ok(Svc::Blob, "GET", &format!("/{}", enc_path(c)), &[("restype", "container".into()), ("comp", "acl".into())], &[], vec![], "").await?;
                let lvl = r.header("x-ms-blob-public-access").unwrap_or("private");
                Ok(DataResponse::json(200, &json!({"access": lvl})))
            }
            (["containers", c, "access"], "PUT") => {
                let b: Value = serde_json::from_slice(&req.body).map_err(|e| Error::Invalid(e.to_string()))?;
                let lvl = b["access"].as_str().unwrap_or("private");
                let hdrs: Vec<(&str, String)> = match lvl {
                    "private" => vec![],
                    "blob" | "container" => vec![("x-ms-blob-public-access", lvl.to_string())],
                    other => return Err(Error::Invalid(format!("unknown access level '{other}'"))),
                };
                a.ok(Svc::Blob, "PUT", &format!("/{}", enc_path(c)), &[("restype", "container".into()), ("comp", "acl".into())], &hdrs, vec![], "").await?;
                Ok(DataResponse::json(200, &json!({"access": lvl})))
            }
            // ---------- account SAS generator ----------
            (["sas"], "POST") => {
                let b: Value = serde_json::from_slice(&req.body).map_err(|e| Error::Invalid(e.to_string()))?;
                let key = match b["key"].as_str().unwrap_or("key1") {
                    "key2" => res.secret_str("accountKey2").filter(|k| !k.is_empty()).ok_or_else(|| Error::Invalid("key2 does not exist yet; regenerate it first".into()))?.to_string(),
                    _ => a.key.clone(),
                };
                let services = b["services"].as_str().unwrap_or("b");
                let rtypes = b["resourceTypes"].as_str().unwrap_or("sco");
                let perms = b["permissions"].as_str().unwrap_or("rl");
                let protocol = b["protocol"].as_str().unwrap_or("https,http");
                let ip = b["ip"].as_str().unwrap_or("");
                let fmt = |t: chrono::DateTime<chrono::Utc>| t.format("%Y-%m-%dT%H:%M:%SZ").to_string();
                let start = b["start"].as_str().unwrap_or("").to_string();
                let expiry = match b["expiry"].as_str().filter(|e| !e.is_empty()) {
                    Some(e) => e.to_string(),
                    None => fmt(chrono::Utc::now() + chrono::Duration::hours(b["expiryHours"].as_i64().unwrap_or(24))),
                };
                let sv = API_VERSION;
                let sts = format!("{}\n{perms}\n{services}\n{rtypes}\n{start}\n{expiry}\n{ip}\n{protocol}\n{sv}\n\n", a.name);
                let sig = Account { key, ..a.clone() }.sign(&sts);
                let mut token = format!("sv={sv}&ss={services}&srt={rtypes}&sp={perms}&se={}", urlencoding::encode(&expiry));
                if !start.is_empty() { token.push_str(&format!("&st={}", urlencoding::encode(&start))); }
                if !ip.is_empty() { token.push_str(&format!("&sip={ip}")); }
                token.push_str(&format!("&spr={}&sig={}", urlencoding::encode(protocol), urlencoding::encode(&sig)));
                let ep = |k: &str| self.connection(res).endpoints.get(k).cloned().unwrap_or_default();
                Ok(DataResponse::json(200, &json!({
                    "sasToken": format!("?{token}"),
                    "blobServiceSasUrl": format!("{}?{token}", ep("blob")),
                    "queueServiceSasUrl": format!("{}?{token}", ep("queue")),
                    "tableServiceSasUrl": format!("{}?{token}", ep("table")),
                    "expiry": expiry,
                })))
            }
            _ => Err(Error::NotFound(format!("data path '{}'", req.path))),
        }
    }
}

fn mime_guess_ct(name: &str) -> String {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "json" => "application/json",
        "txt" | "log" | "csv" | "md" => "text/plain; charset=utf-8",
        "html" => "text/html",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    }
    .to_string()
}
