//! How the portal process reaches resource containers: via published loopback ports on the host,
//! or via container names on the `localazure` network when the portal itself runs in Docker.
use crate::container_name;
use portal_core::{Error, Resource, Result};
use std::net::{SocketAddr, ToSocketAddrs};
use std::time::Duration;

pub fn in_docker() -> bool {
    std::env::var("PORTAL_IN_DOCKER").map(|v| !v.is_empty() && v != "0").unwrap_or(false)
}

/// (host, port) to dial for `container_port` of the container with this `role`.
pub fn target(res: &Resource, role: &str, host_port: u16, container_port: u16) -> (String, u16) {
    if in_docker() {
        (container_name(res, role), container_port)
    } else {
        ("127.0.0.1".into(), host_port)
    }
}

pub fn addr(t: &(String, u16)) -> Result<SocketAddr> {
    let mut all: Vec<SocketAddr> = (t.0.as_str(), t.1)
        .to_socket_addrs()
        .map_err(|e| Error::Provider(format!("cannot resolve {}: {e}", t.0)))?
        .collect();
    all.sort_by_key(|a| a.is_ipv6());
    all.into_iter().next().ok_or_else(|| Error::Provider(format!("cannot resolve {}", t.0)))
}

/// HTTP client that sends requests for `localhost` to `target` (so Host headers and TLS names stay
/// `localhost:<port>`, which Lowkey Vault and the Cosmos gateway expect).
pub fn client_via_localhost(target: &(String, u16), timeout: Duration) -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .danger_accept_invalid_certs(true) // emulators use self-signed certificates
        .resolve("localhost", addr(target)?)
        .timeout(timeout)
        .build()
        .map_err(|e| Error::Provider(e.to_string()))
}
