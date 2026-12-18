//! Service providers: each one describes containers + connection info; `Manager` runs the lifecycle.
pub mod chaos;
pub mod manager;
pub mod net;
pub mod resp;
pub mod cosmos;
pub mod environment;
pub mod functions;
pub mod keyvault;
pub mod redis;
pub mod registry;
pub mod samples;
pub mod sql;
pub mod storage;

use async_trait::async_trait;
use docker_driver::ContainerSpec;
use portal_core::{ConnectionInfo, ProviderInfo, Resource, Result};
use serde_json::Value;
use std::sync::Arc;

pub use manager::{Event, Manager};

#[async_trait]
pub trait ServiceProvider: Send + Sync {
    fn info(&self) -> ProviderInfo;

    /// Validate the create request and fill `properties`/`secrets` (ports, keys). No docker calls.
    fn prepare(&self, res: &mut Resource, req: &Value) -> Result<()>;

    /// Containers that make up this resource (names must be derived via [`container_name`]).
    fn containers(&self, res: &Resource) -> Vec<ContainerSpec>;

    /// Host port to wait on for readiness.
    fn ready_port(&self, res: &Resource) -> Option<u16>;

    /// Extra readiness / setup work after containers started (default: nothing).
    async fn post_start(&self, _res: &Resource) -> Result<()> {
        Ok(())
    }

    fn connection(&self, res: &Resource) -> ConnectionInfo;

    /// Regenerate a named key (e.g. `key1`) in `res.secrets`. The manager recreates the containers afterwards.
    fn rotate_secret(&self, _res: &mut Resource, _which: &str) -> Result<()> {
        Err(portal_core::Error::Invalid("this resource type has no regenerable keys".into()))
    }

    /// Change configuration (e.g. app settings) in `res`; the manager recreates the containers afterwards.
    fn configure(&self, _res: &mut Resource, _req: &Value) -> Result<()> {
        Err(portal_core::Error::Invalid("this resource type has no editable configuration".into()))
    }

    /// Whether a data-plane call needs the resource running (false for e.g. browsing stored files, so a
    /// stopped resource is not started just to look at it).
    fn needs_running(&self, _method: &str, _path: &str) -> bool {
        true
    }

    /// Data-plane calls used by the portal explorers (blob list, key vault secrets, SQL query, ...).
    async fn data(&self, _res: &Resource, _req: DataRequest) -> Result<DataResponse> {
        Err(portal_core::Error::Invalid("this resource type has no data plane".into()))
    }
}

pub struct DataRequest {
    pub method: String,
    /// Path after `/data/`, e.g. `containers/c1/blobs`.
    pub path: String,
    pub query: std::collections::HashMap<String, String>,
    pub content_type: Option<String>,
    pub body: Vec<u8>,
}

pub struct DataResponse {
    pub status: u16,
    pub content_type: String,
    pub body: Vec<u8>,
}

impl DataResponse {
    pub fn json(status: u16, v: &Value) -> Self {
        Self { status, content_type: "application/json".into(), body: v.to_string().into_bytes() }
    }
    pub fn empty(status: u16) -> Self {
        Self { status, content_type: "application/json".into(), body: vec![] }
    }
}

pub fn registry() -> Vec<Arc<dyn ServiceProvider>> {
    vec![Arc::new(redis::Redis), Arc::new(storage::Storage), Arc::new(keyvault::KeyVault), Arc::new(sql::SqlServer), Arc::new(cosmos::Cosmos), Arc::new(functions::FunctionApp), Arc::new(registry::Registry)]
}

/// Deterministic container name for a resource role, e.g. `lap-rg1-cache1-main`.
pub fn container_name(res: &Resource, role: &str) -> String {
    let clean = |s: &str| {
        s.to_ascii_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' })
            .collect::<String>()
    };
    // PORTAL_NAME_PREFIX lets tests (and a second portal) run without touching the real resources
    let prefix = std::env::var("PORTAL_NAME_PREFIX").unwrap_or_else(|_| "lap".into());
    format!("{}-{}-{}-{}", prefix, clean(&res.resource_group), clean(&res.name), role)
}

pub fn volume_name(res: &Resource, role: &str) -> String {
    format!("{}-data", container_name(res, role))
}

pub fn rand_secret(len: usize) -> String {
    use rand::distr::{Alphanumeric, SampleString};
    Alphanumeric.sample_string(&mut rand::rng(), len)
}

pub fn port_prop(res: &Resource, key: &str) -> Option<u16> {
    res.properties.get("ports").and_then(|p| p.get(key)).and_then(|v| v.as_u64()).map(|v| v as u16)
}
