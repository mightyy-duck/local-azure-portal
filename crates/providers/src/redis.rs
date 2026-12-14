use crate::*;
use docker_driver::{free_port, LABEL_RESOURCE};
use portal_core::Error;
use crate::resp::Conn;
use serde_json::json;


pub struct Redis;

pub const TYPE: &str = "Microsoft.Cache/redis";

#[async_trait]
impl ServiceProvider for Redis {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            resource_type: TYPE.into(),
            title: "Cache for Redis".into(),
            description: "In-memory data store (Redis) running as a local container.".into(),
            category: "Databases".into(),
            est_ram_mb: 64,
            schema: json!({
                "type": "object",
                "properties": {
                    "version": {"type":"string","title":"Redis version","enum":["7-alpine","6-alpine"],"default":"7-alpine"}
                }
            }),
            eula: None,
        }
    }

    fn prepare(&self, res: &mut Resource, req: &Value) -> Result<()> {
        let version = req.get("version").and_then(|v| v.as_str()).unwrap_or("7-alpine");
        if !["7-alpine", "6-alpine"].contains(&version) {
            return Err(Error::Invalid(format!("unsupported Redis version '{version}'")));
        }
        res.set_prop("version", json!(version));
        res.set_prop("ports", json!({"main": free_port()}));
        res.set_secret("password", json!(rand_secret(32)));
        Ok(())
    }

    fn containers(&self, res: &Resource) -> Vec<ContainerSpec> {
        let pw = res.secret_str("password").unwrap_or_default().to_string();
        let name = container_name(res, "main");
        vec![ContainerSpec {
            name: name.clone(),
            image: format!("redis:{}", res.prop_str("version").unwrap_or("7-alpine")),
            cmd: Some(vec!["redis-server".into(), "--requirepass".into(), pw, "--appendonly".into(), "yes".into(), "--maxmemory".into(), "128mb".into()]),
            ports: vec![(port_prop(res, "main").unwrap_or(6379), 6379)],
            volumes: vec![(volume_name(res, "main"), "/data".into())],
            memory_mb: Some(192),
            labels: [(LABEL_RESOURCE.to_string(), res.id.clone())].into(),
            ..Default::default()
        }]
    }

    fn ready_port(&self, res: &Resource) -> Option<u16> {
        port_prop(res, "main")
    }

    fn connection(&self, res: &Resource) -> ConnectionInfo {
        let port = port_prop(res, "main").unwrap_or(6379);
        let pw = res.secret_str("password").unwrap_or_default();
        let mut c = ConnectionInfo::default();
        c.endpoints.insert("host".into(), format!("localhost:{port}"));
        c.endpoints.insert("internal".into(), format!("{}:6379", container_name(res, "main")));
        c.keys.insert("primary".into(), pw.into());
        c.connection_strings.insert("redis-url".into(), format!("redis://:{pw}@localhost:{port}"));
        c.connection_strings.insert("stackexchange".into(), format!("localhost:{port},password={pw},ssl=False"));
        c
    }

    async fn data(&self, res: &Resource, req: DataRequest) -> Result<DataResponse> {
        let mut c = Conn::open(res).await?;
        let q = |k: &str| req.query.get(k).cloned().unwrap_or_default();
        match (req.method.as_str(), req.path.as_str()) {
            // console: {"args": ["GET", "key"]}
            ("POST", "command") => {
                let body: Value = serde_json::from_slice(&req.body).map_err(|e| Error::Invalid(e.to_string()))?;
                let args: Vec<String> = body["args"].as_array().ok_or_else(|| Error::Invalid("args must be an array".into()))?
                    .iter().map(|v| v.as_str().map(String::from).unwrap_or_else(|| v.to_string())).collect();
                let name = args.first().map(|a| a.to_ascii_lowercase()).ok_or_else(|| Error::Invalid("empty command".into()))?;
                const BLOCKED: &[&str] = &["shutdown", "debug", "monitor", "subscribe", "psubscribe", "ssubscribe", "sync", "psync",
                    "replicaof", "slaveof", "config", "module", "acl", "save", "bgsave", "bgrewriteaof", "client", "multi", "exec", "watch", "blpop", "brpop", "wait"];
                if BLOCKED.contains(&name.as_str()) {
                    return Ok(DataResponse::json(200, &json!({"error": format!("ERR '{}' is not available in the portal console", args[0])})));
                }
                Ok(DataResponse::json(200, &match c.raw(&args).await? {
                    crate::resp::Reply::Val(v) => json!({"reply": v}),
                    crate::resp::Reply::Err(e) => json!({"error": e}),
                }))
            }
            // key browser: SCAN with type + ttl per key
            ("GET", "keys") => {
                let cursor = if q("cursor").is_empty() { "0".into() } else { q("cursor") };
                let pattern = if q("match").is_empty() { "*".into() } else { q("match") };
                let r = c.cmd(&["SCAN", &cursor, "MATCH", &pattern, "COUNT", "200"]).await?;
                let next = r[0].as_str().unwrap_or("0").to_string();
                let mut keys = Vec::new();
                for k in r[1].as_array().cloned().unwrap_or_default().iter().take(200) {
                    let k = k.as_str().unwrap_or_default();
                    let t = c.cmd(&["TYPE", k]).await?;
                    let ttl = c.cmd(&["TTL", k]).await?;
                    keys.push(json!({"key": k, "type": t, "ttl": ttl}));
                }
                let size = c.cmd(&["DBSIZE"]).await?;
                Ok(DataResponse::json(200, &json!({"cursor": next, "keys": keys, "dbsize": size})))
            }
            ("GET", "key") => {
                let k = q("name");
                let t = c.cmd(&["TYPE", &k]).await?;
                let ttl = c.cmd(&["TTL", &k]).await?;
                let value = match t.as_str().unwrap_or("none") {
                    "string" => c.cmd(&["GET", &k]).await?,
                    "hash" => c.cmd(&["HGETALL", &k]).await?,
                    "list" => c.cmd(&["LRANGE", &k, "0", "199"]).await?,
                    "set" => c.cmd(&["SSCAN", &k, "0", "COUNT", "200"]).await?[1].clone(),
                    "zset" => c.cmd(&["ZRANGE", &k, "0", "199", "WITHSCORES"]).await?,
                    "stream" => c.cmd(&["XRANGE", &k, "-", "+", "COUNT", "100"]).await?,
                    _ => return Err(Error::NotFound(format!("key '{k}'"))),
                };
                Ok(DataResponse::json(200, &json!({"key": k, "type": t, "ttl": ttl, "value": value})))
            }
            ("PUT", "key") => {
                let b: Value = serde_json::from_slice(&req.body).map_err(|e| Error::Invalid(e.to_string()))?;
                let (name, value) = (b["name"].as_str().unwrap_or_default(), b["value"].as_str().unwrap_or_default());
                if name.is_empty() {
                    return Err(Error::Invalid("key name is required".into()));
                }
                match b["ttl"].as_i64().filter(|t| *t > 0) {
                    Some(t) => c.cmd(&["SET", name, value, "EX", &t.to_string()]).await?,
                    None => c.cmd(&["SET", name, value]).await?,
                };
                Ok(DataResponse::json(200, &json!({"ok": true})))
            }
            ("DELETE", "key") => {
                let n = c.cmd(&["DEL", &q("name")]).await?;
                Ok(DataResponse::json(200, &json!({"deleted": n})))
            }
            ("GET", "info") => {
                let text = c.cmd(&["INFO"]).await?;
                let mut m = serde_json::Map::new();
                for l in text.as_str().unwrap_or_default().lines() {
                    if let Some((k, v)) = l.split_once(':') {
                        m.insert(k.to_string(), json!(v.trim()));
                    }
                }
                let size = c.cmd(&["DBSIZE"]).await?;
                m.insert("dbsize".into(), size);
                Ok(DataResponse::json(200, &Value::Object(m)))
            }
            _ => Err(Error::NotFound(format!("data path '{}'", req.path))),
        }
    }
}
