//! Cosmos DB (NoSQL API) via Microsoft's vNext Linux emulator, with a data-explorer data plane.
use crate::*;
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use docker_driver::{free_port, LABEL_RESOURCE};
use hmac::{Hmac, Mac};
use portal_core::Error;
use serde_json::json;
use sha2::Sha256;
use std::time::Duration;

pub struct Cosmos;
pub const TYPE: &str = "Microsoft.DocumentDB/databaseAccounts";
pub const IMAGE: &str = "mcr.microsoft.com/cosmosdb/linux/azure-cosmos-emulator:vnext-latest";
/// The emulator's well-known public key (not a secret).
pub const EMULATOR_KEY: &str = "C2y6yDjf5/R+ob0N8A7Cgv30VRDJIWEHLM+4QDU5DE2nQ9nDuVTqobD4b8mGGyPMbIZnqyMsEcaGQy67XIw/Jw==";
const API_VERSION: &str = "2018-12-31";

fn scheme(res: &Resource) -> &str {
    if res.prop_str("protocol") == Some("https") { "https" } else { "http" }
}
fn endpoint(res: &Resource) -> String {
    format!("{}://localhost:{}", scheme(res), port_prop(res, "main").unwrap_or(8081))
}

fn client(res: &Resource) -> Result<reqwest::Client> {
    let p = port_prop(res, "main").unwrap_or(8081);
    net::client_via_localhost(&net::target(res, "cosmos", p, p), Duration::from_secs(60))
}

fn auth(verb: &str, rtype: &str, rlink: &str, date: &str) -> String {
    let sts = format!("{}\n{}\n{}\n{}\n\n", verb.to_lowercase(), rtype.to_lowercase(), rlink, date.to_lowercase());
    let key = B64.decode(EMULATOR_KEY).unwrap_or_default();
    let mut mac = Hmac::<Sha256>::new_from_slice(&key).expect("hmac");
    mac.update(sts.as_bytes());
    let sig = B64.encode(mac.finalize().into_bytes());
    urlencoding::encode(&format!("type=master&ver=1.0&sig={sig}")).into_owned()
}

struct Reply {
    status: u16,
    body: Value,
    continuation: Option<String>,
}

#[allow(clippy::too_many_arguments)]
async fn call(
    res: &Resource,
    method: &str,
    path: &str,
    rtype: &str,
    rlink: &str,
    body: Option<Value>,
    headers: &[(&str, String)],
) -> Result<Reply> {
    let date = chrono::Utc::now().format("%a, %d %b %Y %H:%M:%S GMT").to_string().to_lowercase();
    let m = reqwest::Method::from_bytes(method.as_bytes()).map_err(|e| Error::Invalid(e.to_string()))?;
    let mut rb = client(res)?
        .request(m, format!("{}/{}", endpoint(res), path))
        .header("x-ms-date", &date)
        .header("x-ms-version", API_VERSION)
        .header("authorization", auth(method, rtype, rlink, &date));
    for (k, v) in headers {
        rb = rb.header(*k, v);
    }
    if let Some(b) = body {
        let ct = headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("content-type")).map(|(_, v)| v.clone()).unwrap_or("application/json".into());
        rb = rb.header("content-type", ct).body(b.to_string());
    }
    let r = rb.send().await.map_err(|e| Error::Provider(format!("cosmos request failed: {e}")))?;
    let status = r.status().as_u16();
    let continuation = r.headers().get("x-ms-continuation").and_then(|v| v.to_str().ok()).map(String::from);
    let text = r.text().await.map_err(|e| Error::Provider(e.to_string()))?;
    let body = serde_json::from_str(&text).unwrap_or(Value::String(text));
    Ok(Reply { status, body, continuation })
}

fn ok(r: Reply) -> Result<Reply> {
    if r.status >= 400 {
        let msg = r.body.get("message").and_then(|m| m.as_str()).map(|s| s.lines().next().unwrap_or("").to_string()).unwrap_or_else(|| r.body.to_string());
        return Err(match r.status {
            404 => Error::NotFound(msg),
            409 => Error::Conflict(msg),
            _ => Error::Invalid(format!("cosmos {}: {msg}", r.status)),
        });
    }
    Ok(r)
}

fn name(s: &str) -> Result<&str> {
    if s.is_empty() || s.contains(['/', '\\', '?', '#']) {
        return Err(Error::Invalid(format!("invalid name '{s}'")));
    }
    Ok(s)
}

/// Partition key value (JSON) at a path like `/pk/inner`.
fn pk_value(doc: &Value, path: &str) -> Value {
    let mut cur = doc;
    for p in path.trim_start_matches('/').split('/') {
        match cur.get(p) {
            Some(v) => cur = v,
            None => return Value::Null,
        }
    }
    cur.clone()
}

#[async_trait]
impl ServiceProvider for Cosmos {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            resource_type: TYPE.into(),
            title: "Azure Cosmos DB (emulator)".into(),
            description: "NoSQL API via Microsoft's Linux emulator (vNext), with a built-in data explorer.".into(),
            category: "Databases".into(),
            est_ram_mb: 1024,
            schema: json!({"type":"object","properties":{
                "protocol":{"type":"string","title":"Protocol","enum":["http","https"],"default":"http",
                  "description":"The .NET and Java SDKs require https; Node, Python and Go work with http."}
            }}),
            eula: Some("I accept the Azure Cosmos DB emulator license terms from Microsoft.".into()),
        }
    }

    fn prepare(&self, res: &mut Resource, req: &Value) -> Result<()> {
        let proto = req.get("protocol").and_then(|v| v.as_str()).unwrap_or("http");
        if !["http", "https"].contains(&proto) {
            return Err(Error::Invalid("protocol must be http or https".into()));
        }
        res.set_prop("protocol", json!(proto));
        res.set_prop("ports", json!({"main": free_port(), "explorer": free_port(), "health": free_port()}));
        res.set_secret("key", json!(EMULATOR_KEY));
        Ok(())
    }

    fn containers(&self, res: &Resource) -> Vec<ContainerSpec> {
        let (p, e, h) = (port_prop(res, "main").unwrap_or(8081), port_prop(res, "explorer").unwrap_or(1234), port_prop(res, "health").unwrap_or(8080));
        vec![ContainerSpec {
            name: container_name(res, "cosmos"),
            image: IMAGE.into(),
            // gateway/explorer ports must match the published host ports: the gateway advertises its own URL to SDKs
            cmd: Some(vec![
                "--port".into(), p.to_string(), "--protocol".into(), scheme(res).into(),
                "--explorer-port".into(), e.to_string(), "--data-path".into(), "/data".into(),
            ]),
            ports: vec![(p, p), (e, e), (h, 8080)],
            volumes: vec![(volume_name(res, "cosmos"), "/data".into())],
            labels: [(LABEL_RESOURCE.to_string(), res.id.clone())].into(),
            memory_mb: Some(1024),
            ..Default::default()
        }]
    }

    fn ready_port(&self, res: &Resource) -> Option<u16> {
        port_prop(res, "main")
    }

    async fn post_start(&self, res: &Resource) -> Result<()> {
        let h = port_prop(res, "health").unwrap_or(8080);
        let mut last = String::new();
        for _ in 0..90 {
            let (hh, hp) = net::target(res, "cosmos", h, 8080);
            let c = reqwest::Client::builder().timeout(Duration::from_secs(10)).build().map_err(|e| Error::Provider(e.to_string()))?;
            match c.get(format!("http://{hh}:{hp}/ready")).send().await {
                Ok(r) if r.status().is_success() => return Ok(()),
                Ok(r) => last = format!("status {}", r.status()),
                Err(e) => last = e.to_string(),
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
        Err(Error::Provider(format!("Cosmos emulator did not become ready: {last}")))
    }

    fn connection(&self, res: &Resource) -> ConnectionInfo {
        let ep = endpoint(res);
        let mut c = ConnectionInfo::default();
        c.endpoints.insert("gateway".into(), ep.clone());
        c.endpoints.insert("emulator data explorer".into(), format!("{}://localhost:{}", scheme(res), port_prop(res, "explorer").unwrap_or(1234)));
        c.keys.insert("primary key (well-known emulator key)".into(), EMULATOR_KEY.into());
        c.connection_strings.insert("connection string".into(), format!("AccountEndpoint={ep}/;AccountKey={EMULATOR_KEY};"));
        c
    }

    async fn data(&self, res: &Resource, req: DataRequest) -> Result<DataResponse> {
        let seg: Vec<&str> = req.path.split('/').filter(|s| !s.is_empty()).collect();
        let body: Value = if req.body.is_empty() { Value::Null } else { serde_json::from_slice(&req.body).map_err(|e| Error::Invalid(e.to_string()))? };
        match (seg.as_slice(), req.method.as_str()) {
            (["databases"], "GET") => {
                let r = ok(call(res, "GET", "dbs", "dbs", "", None, &[]).await?)?;
                Ok(DataResponse::json(200, &r.body["Databases"]))
            }
            (["databases"], "POST") => {
                let id = body["id"].as_str().unwrap_or("");
                ok(call(res, "POST", "dbs", "dbs", "", Some(json!({"id": name(id)?})), &[]).await?)?;
                Ok(DataResponse::empty(201))
            }
            (["databases", db], "DELETE") => {
                ok(call(res, "DELETE", &format!("dbs/{}", name(db)?), "dbs", &format!("dbs/{db}"), None, &[]).await?)?;
                Ok(DataResponse::empty(204))
            }
            (["databases", db, "containers"], "GET") => {
                let r = ok(call(res, "GET", &format!("dbs/{}/colls", name(db)?), "colls", &format!("dbs/{db}"), None, &[]).await?)?;
                Ok(DataResponse::json(200, &r.body["DocumentCollections"]))
            }
            (["databases", db, "containers"], "POST") => {
                let id = body["id"].as_str().unwrap_or("");
                let pk = body["partitionKeyPath"].as_str().unwrap_or("/id");
                let pk = if pk.starts_with('/') { pk.to_string() } else { format!("/{pk}") };
                let b = json!({"id": name(id)?, "partitionKey": {"paths": [pk], "kind": "Hash", "version": 2}});
                ok(call(res, "POST", &format!("dbs/{}/colls", name(db)?), "colls", &format!("dbs/{db}"), Some(b), &[]).await?)?;
                Ok(DataResponse::empty(201))
            }
            (["databases", db, "containers", c], "DELETE") => {
                let link = format!("dbs/{}/colls/{}", name(db)?, name(c)?);
                ok(call(res, "DELETE", &link, "colls", &link, None, &[]).await?)?;
                Ok(DataResponse::empty(204))
            }
            (["databases", db, "containers", c, "query"], "POST") => {
                let link = format!("dbs/{}/colls/{}", name(db)?, name(c)?);
                let mut headers = vec![
                    ("content-type", "application/query+json".to_string()),
                    ("x-ms-documentdb-isquery", "true".to_string()),
                    ("x-ms-documentdb-query-enablecrosspartition", "true".to_string()),
                    ("x-ms-max-item-count", "100".to_string()),
                ];
                if let Some(cont) = body["continuation"].as_str().filter(|s| !s.is_empty()) {
                    headers.push(("x-ms-continuation", cont.to_string()));
                }
                let q = json!({"query": body["query"].as_str().unwrap_or("SELECT * FROM c"), "parameters": body.get("parameters").cloned().unwrap_or(json!([]))});
                let r = ok(call(res, "POST", &format!("{link}/docs"), "docs", &link, Some(q), &headers).await?)?;
                Ok(DataResponse::json(200, &json!({"items": r.body["Documents"], "continuation": r.continuation})))
            }
            (["databases", db, "containers", c, "items"], "POST") => {
                let link = format!("dbs/{}/colls/{}", name(db)?, name(c)?);
                let coll = ok(call(res, "GET", &link, "colls", &link, None, &[]).await?)?;
                let path = coll.body["partitionKey"]["paths"][0].as_str().unwrap_or("/id").to_string();
                let pk = pk_value(&body, &path);
                let headers = [
                    ("x-ms-documentdb-partitionkey", json!([pk]).to_string()),
                    ("x-ms-documentdb-is-upsert", "true".to_string()),
                ];
                let r = ok(call(res, "POST", &format!("{link}/docs"), "docs", &link, Some(body), &headers).await?)?;
                Ok(DataResponse::json(200, &r.body))
            }
            (["databases", db, "containers", c, "items"], "DELETE") => {
                let link = format!("dbs/{}/colls/{}", name(db)?, name(c)?);
                let id = req.query.get("id").cloned().unwrap_or_default();
                let pk: Value = serde_json::from_str(req.query.get("pk").map(|s| s.as_str()).unwrap_or("null")).unwrap_or(Value::Null);
                let doc_link = format!("{link}/docs/{}", name(&id)?);
                let doc_path = format!("{link}/docs/{}", urlencoding::encode(&id));
                ok(call(res, "DELETE", &doc_path, "docs", &doc_link, None, &[("x-ms-documentdb-partitionkey", json!([pk]).to_string())]).await?)?;
                Ok(DataResponse::empty(204))
            }
            _ => Err(Error::NotFound(format!("data path '{}'", req.path))),
        }
    }
}
