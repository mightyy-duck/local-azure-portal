use crate::*;
use docker_driver::{free_port, LABEL_RESOURCE};
use portal_core::Error;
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
}
