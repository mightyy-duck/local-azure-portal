//! Key Vault via Lowkey Vault (community emulator: NOT secure, dev only).
use crate::*;
use docker_driver::{free_port, LABEL_RESOURCE};
use portal_core::Error;
use serde_json::json;
use std::time::Duration;

pub struct KeyVault;
pub const TYPE: &str = "Microsoft.KeyVault/vaults";
pub const IMAGE: &str = "nagyesta/lowkey-vault:7.4.38-ubi10-minimal";
const API_VERSION: &str = "7.4";
const ALLOWED: &[&str] = &["secrets", "keys", "certificates", "deletedsecrets", "deletedkeys", "deletedcertificates"];

fn port(res: &Resource) -> u16 {
    port_prop(res, "main").unwrap_or(8443)
}

fn http() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .danger_accept_invalid_certs(true) // Lowkey Vault uses a self-signed certificate
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| Error::Provider(e.to_string()))
}

#[async_trait]
impl ServiceProvider for KeyVault {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            resource_type: TYPE.into(),
            title: "Key Vault".into(),
            description: "Secrets, keys and certificates (Lowkey Vault emulator). Development use only: not secure.".into(),
            category: "Security".into(),
            est_ram_mb: 250,
            schema: json!({"type":"object","properties":{}}),
            eula: None,
        }
    }

    fn prepare(&self, res: &mut Resource, _req: &Value) -> Result<()> {
        res.set_prop("ports", json!({"main": free_port()}));
        Ok(())
    }

    fn containers(&self, res: &Resource) -> Vec<ContainerSpec> {
        let p = port(res);
        let args = format!(
            "--server.port={p} --LOWKEY_VAULT_NAMES=- --LOWKEY_IMPORT_LOCATION=/import/export.json \
             --LOWKEY_IMPORT_TEMPLATE_HOST=localhost --LOWKEY_IMPORT_TEMPLATE_PORT={p} \
             --LOWKEY_EXPORT_LOCATION=/import/export.json"
        );
        vec![ContainerSpec {
            name: container_name(res, "lowkey"),
            image: IMAGE.into(),
            env: vec![("LOWKEY_ARGS".into(), args)],
            // the vault URI must equal https://localhost:<published port>, so host and container ports match
            ports: vec![(p, p)],
            volumes: vec![(volume_name(res, "lowkey"), "/import".into())],
            labels: [(LABEL_RESOURCE.to_string(), res.id.clone())].into(),
            ..Default::default()
        }]
    }

    fn ready_port(&self, res: &Resource) -> Option<u16> {
        Some(port(res))
    }

    /// Register the vault (`https://localhost:<port>`) unless it was restored from the export file.
    async fn post_start(&self, res: &Resource) -> Result<()> {
        let p = port(res);
        let base = format!("https://localhost:{p}");
        let c = http()?;
        let mut last = String::new();
        for _ in 0..30 {
            match c.get(format!("{base}/management/vault")).send().await {
                Ok(r) if r.status().is_success() => {
                    let list: Value = r.json().await.unwrap_or(json!([]));
                    if list.as_array().map(|a| !a.is_empty()).unwrap_or(false) {
                        return Ok(());
                    }
                    let r = c
                        .post(format!("{base}/management/vault"))
                        .json(&json!({"baseUri": base, "recoveryLevel": "CustomizedRecoverable+Purgeable", "recoverableDays": 30}))
                        .send()
                        .await
                        .map_err(|e| Error::Provider(e.to_string()))?;
                    if r.status().is_success() {
                        return Ok(());
                    }
                    last = format!("management API returned {}", r.status());
                }
                Ok(r) => last = format!("status {}", r.status()),
                Err(e) => last = e.to_string(),
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        Err(Error::Provider(format!("Lowkey Vault did not become ready: {last}")))
    }

    fn connection(&self, res: &Resource) -> ConnectionInfo {
        let p = port(res);
        let mut c = ConnectionInfo::default();
        c.endpoints.insert("vault uri".into(), format!("https://localhost:{p}"));
        c.endpoints.insert("note".into(), "Self-signed certificate; any bearer token is accepted. Development only.".into());
        c.connection_strings.insert("env".into(), format!("AZURE_KEYVAULT_URL=https://localhost:{p}"));
        c
    }

    async fn data(&self, res: &Resource, req: DataRequest) -> Result<DataResponse> {
        let first = req.path.split('/').next().unwrap_or("");
        if !ALLOWED.contains(&first) {
            return Err(Error::NotFound(format!("data path '{}'", req.path)));
        }
        let method = reqwest::Method::from_bytes(req.method.as_bytes()).map_err(|e| Error::Invalid(e.to_string()))?;
        let mut rb = http()?
            .request(method, format!("https://localhost:{}/{}", port(res), req.path))
            .header("Authorization", "Bearer local")
            .query(&[("api-version", API_VERSION)]);
        let extra: Vec<(&String, &String)> = req.query.iter().filter(|(k, _)| k.as_str() != "api-version").collect();
        rb = rb.query(&extra);
        if !req.body.is_empty() {
            rb = rb.header("Content-Type", "application/json").body(req.body);
        }
        let r = rb.send().await.map_err(|e| Error::Provider(format!("vault request failed: {e}")))?;
        let status = r.status().as_u16();
        let body = r.bytes().await.map_err(|e| Error::Provider(e.to_string()))?.to_vec();
        Ok(DataResponse { status, content_type: "application/json".into(), body })
    }
}
