//! Environment export/import: share one setup (resource groups + resources + settings) as a file.
//! Secrets are excluded by default; if included they are encrypted with a passphrase (AES-256-GCM).
use crate::Manager;
use aes_gcm::{aead::{Aead, KeyInit}, Aes256Gcm, Nonce};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use portal_core::{Error, Result, DEFAULT_LOCATION, SUBSCRIPTION_ID};
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::Arc;

pub const FORMAT: &str = "local-azure-portal/environment";
pub const VERSION: u64 = 1;
const PBKDF2_ROUNDS: u32 = 200_000;

fn derive(passphrase: &str, salt: &[u8]) -> [u8; 32] {
    let mut key = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<sha2::Sha256>(passphrase.as_bytes(), salt, PBKDF2_ROUNDS, &mut key);
    key
}

pub fn encrypt(passphrase: &str, plaintext: &[u8]) -> Value {
    let salt: [u8; 16] = rand::random();
    let nonce: [u8; 12] = rand::random();
    let cipher = Aes256Gcm::new_from_slice(&derive(passphrase, &salt)).expect("key length");
    let ct = cipher.encrypt(Nonce::from_slice(&nonce), plaintext).expect("encrypt");
    json!({"alg": "AES-256-GCM", "kdf": "PBKDF2-HMAC-SHA256", "rounds": PBKDF2_ROUNDS,
           "salt": B64.encode(salt), "nonce": B64.encode(nonce), "data": B64.encode(ct)})
}

pub fn decrypt(passphrase: &str, blob: &Value) -> Result<Vec<u8>> {
    let get = |k: &str| -> Result<Vec<u8>> {
        B64.decode(blob.get(k).and_then(|v| v.as_str()).unwrap_or("")).map_err(|_| Error::Invalid("corrupt encrypted block".into()))
    };
    let (salt, nonce, data) = (get("salt")?, get("nonce")?, get("data")?);
    if nonce.len() != 12 {
        return Err(Error::Invalid("corrupt encrypted block".into()));
    }
    let cipher = Aes256Gcm::new_from_slice(&derive(passphrase, &salt)).expect("key length");
    cipher
        .decrypt(Nonce::from_slice(&nonce), data.as_ref())
        .map_err(|_| Error::Invalid("wrong passphrase or corrupted file".into()))
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct ImportItem {
    pub resource: String,
    pub status: String, // created | skipped | failed | would-create | would-skip
    pub message: String,
}

impl Manager {
    pub fn export_environment(&self, groups: Option<&[String]>, include_secrets: bool, passphrase: Option<&str>) -> Result<Value> {
        if include_secrets && passphrase.map(|p| p.len() < 8).unwrap_or(true) {
            return Err(Error::Invalid("including secrets requires a passphrase of at least 8 characters".into()));
        }
        let want = |g: &str| groups.map(|l| l.iter().any(|x| x.eq_ignore_ascii_case(g))).unwrap_or(true);
        let rgs: Vec<Value> = self
            .store
            .list_groups()?
            .iter()
            .filter(|g| want(&g.name))
            .map(|g| json!({"name": g.name, "location": g.location, "tags": g.tags}))
            .collect();
        let mut resources = vec![];
        let mut secrets = serde_json::Map::new();
        for r in self.store.list_resources(None)?.into_iter().filter(|r| want(&r.resource_group)) {
            if self.provider(&r.rtype).is_err() {
                continue;
            }
            resources.push(json!({
                "type": r.rtype, "name": r.name, "resourceGroup": r.resource_group,
                "location": r.location, "tags": r.tags,
                "spec": r.properties.get("spec").cloned().unwrap_or(json!({})),
            }));
            if include_secrets && r.secrets.as_object().map(|o| !o.is_empty()).unwrap_or(false) {
                secrets.insert(r.id.to_lowercase(), r.secrets.clone());
            }
        }
        let mut doc = json!({
            "format": FORMAT, "version": VERSION, "exportedAt": portal_core::store::now(),
            "resourceGroups": rgs, "resources": resources,
        });
        if include_secrets {
            doc["secrets"] = encrypt(passphrase.unwrap(), Value::Object(secrets).to_string().as_bytes());
        }
        Ok(doc)
    }

    /// Import an environment document. `dry_run` only reports what would happen.
    pub async fn import_environment(self: &Arc<Self>, doc: &Value, passphrase: Option<&str>, dry_run: bool) -> Result<Vec<ImportItem>> {
        if doc["format"] != FORMAT {
            return Err(Error::Invalid("not a Local Azure Portal environment file".into()));
        }
        if doc["version"].as_u64().unwrap_or(0) > VERSION {
            return Err(Error::Invalid("this file was exported by a newer version of the portal".into()));
        }
        let secrets: Value = match doc.get("secrets") {
            Some(blob) if !blob.is_null() => {
                let pass = passphrase.filter(|p| !p.is_empty()).ok_or_else(|| Error::Invalid("this file contains encrypted secrets: a passphrase is required".into()))?;
                serde_json::from_slice(&decrypt(pass, blob)?)?
            }
            _ => json!({}),
        };
        let mut report = vec![];
        for g in doc["resourceGroups"].as_array().cloned().unwrap_or_default() {
            let name = g["name"].as_str().unwrap_or_default().to_string();
            let exists = self.store.get_group(&name).is_ok();
            if !dry_run && !exists {
                let tags = serde_json::from_value(g["tags"].clone()).unwrap_or_default();
                self.store.put_group(&name, g["location"].as_str().unwrap_or(DEFAULT_LOCATION), &tags)?;
            }
            report.push(ImportItem {
                resource: format!("resource group {name}"),
                status: match (dry_run, exists) { (true, true) => "would-skip", (true, false) => "would-create", (false, true) => "skipped", _ => "created" }.into(),
                message: String::new(),
            });
        }
        for r in doc["resources"].as_array().cloned().unwrap_or_default() {
            let (rg, rtype, name) = (r["resourceGroup"].as_str().unwrap_or(""), r["type"].as_str().unwrap_or(""), r["name"].as_str().unwrap_or(""));
            let label = format!("{rtype}/{name}");
            let id = portal_core::ids::resource_id(SUBSCRIPTION_ID, rg, rtype, name);
            let item = |status: &str, message: String| ImportItem { resource: label.clone(), status: status.into(), message };
            if self.provider(rtype).is_err() {
                report.push(item("failed", format!("unsupported resource type '{rtype}'")));
                continue;
            }
            if self.store.find_resource(&id)?.is_some() {
                report.push(item(if dry_run { "would-skip" } else { "skipped" }, "already exists".into()));
                continue;
            }
            if dry_run {
                report.push(item("would-create", String::new()));
                continue;
            }
            let body = json!({"location": r["location"], "tags": r["tags"], "properties": r["spec"]});
            let restored = secrets.get(id.to_lowercase()).cloned();
            match self.put_resource_with(SUBSCRIPTION_ID, rg, rtype, name, &body, restored).await {
                Ok(_) => report.push(item("created", "provisioning started".into())),
                Err(e) => report.push(item("failed", e.to_string())),
            }
        }
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crypto_roundtrip() {
        let blob = encrypt("correct horse", b"{\"a\":1}");
        assert_eq!(decrypt("correct horse", &blob).unwrap(), b"{\"a\":1}");
        assert!(decrypt("wrong pass", &blob).is_err());
    }
}
