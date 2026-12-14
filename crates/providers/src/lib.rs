//! Service providers: each one describes containers + connection info; `Manager` runs the lifecycle.
pub mod manager;
pub mod redis;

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
}

pub fn registry() -> Vec<Arc<dyn ServiceProvider>> {
    vec![Arc::new(redis::Redis)]
}

/// Deterministic container name for a resource role, e.g. `lap-rg1-cache1-main`.
pub fn container_name(res: &Resource, role: &str) -> String {
    let clean = |s: &str| {
        s.to_ascii_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' })
            .collect::<String>()
    };
    format!("lap-{}-{}-{}", clean(&res.resource_group), clean(&res.name), role)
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
