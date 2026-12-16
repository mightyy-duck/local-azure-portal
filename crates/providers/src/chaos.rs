//! Traffic shaper ("chaos proxy"): an opt-in TCP middleman in front of a resource's main port that
//! simulates real-world connections: latency, limited bandwidth, refused/stalled/cut connections and
//! HTTP 503s. One shared in-process listener task per *enabled* resource (idle cost ~0). The proxy
//! also starts a stopped resource on first connection, like the portal's other data-plane paths.
use crate::{manager::ready_target, Manager};
use docker_driver::free_port;
use portal_core::{Error, Resource, Result};
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Profile {
    pub enabled: bool,
    /// Listening port of the proxy on the host (allocated on first enable, then kept stable).
    pub port: u16,
    /// Added delay for every request chunk (ms) plus up to `jitter_ms` random extra.
    pub latency_ms: u32,
    pub jitter_ms: u32,
    /// Bandwidth cap in kilobit/s for each direction (0 = unlimited).
    pub bandwidth_kbps: u32,
    /// % of connections refused (reset immediately).
    pub drop_pct: f64,
    /// % of connections that get an HTTP 503 (only when the client speaks HTTP).
    pub error_pct: f64,
    /// % of connections accepted and then left hanging until the client times out.
    pub stall_pct: f64,
    /// % of connections cut mid-transfer after a random number of bytes.
    pub cut_pct: f64,
    /// Preset name, informational only.
    pub preset: String,
}

impl Profile {
    fn validate(&self) -> Result<()> {
        for (n, v) in [("dropPct", self.drop_pct), ("errorPct", self.error_pct), ("stallPct", self.stall_pct), ("cutPct", self.cut_pct)] {
            if !(0.0..=100.0).contains(&v) {
                return Err(Error::Invalid(format!("{n} must be between 0 and 100")));
            }
        }
        if self.latency_ms > 60_000 || self.jitter_ms > 60_000 {
            return Err(Error::Invalid("latency and jitter are limited to 60000 ms".into()));
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct Stats {
    pub connections: AtomicU64,
    pub refused: AtomicU64,
    pub errors: AtomicU64,
    pub stalled: AtomicU64,
    pub cut: AtomicU64,
    pub bytes_up: AtomicU64,
    pub bytes_down: AtomicU64,
}

struct Running {
    profile: Arc<Mutex<Profile>>,
    stats: Arc<Stats>,
    task: tokio::task::JoinHandle<()>,
}

#[derive(Default)]
pub struct Hub {
    running: Mutex<HashMap<String, Running>>,
}

fn chance(pct: f64) -> bool {
    pct > 0.0 && rand::rng().random_range(0.0..100.0) < pct
}

fn profile_of(res: &Resource) -> Profile {
    res.properties.get("chaos").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
}

fn looks_like_http(b: &[u8]) -> bool {
    [&b"GET "[..], b"POST ", b"PUT ", b"HEAD ", b"DELETE ", b"PATCH ", b"OPTIONS "].iter().any(|m| b.starts_with(m))
}

async fn throttle(kbps: u32, bytes: usize) {
    if kbps > 0 {
        tokio::time::sleep(Duration::from_secs_f64(bytes as f64 * 8.0 / (kbps as f64 * 1000.0))).await;
    }
}

#[allow(deprecated)] // linger 0 never blocks; it makes the close an RST
async fn reset(s: TcpStream) {
    let _ = s.set_linger(Some(Duration::ZERO));
    drop(s);
}

async fn handle(m: Arc<Manager>, id: String, mut client: TcpStream, p: Profile, stats: Arc<Stats>) {
    stats.connections.fetch_add(1, Relaxed);
    m.touch(&id);
    if chance(p.drop_pct) {
        stats.refused.fetch_add(1, Relaxed);
        return reset(client).await;
    }
    if chance(p.stall_pct) {
        stats.stalled.fetch_add(1, Relaxed);
        tokio::time::sleep(Duration::from_secs(60)).await;
        return;
    }
    let jitter = |p: &Profile| p.latency_ms as u64 + if p.jitter_ms > 0 { rand::rng().random_range(0..=p.jitter_ms as u64) } else { 0 };

    // first request chunk: lets us answer a 503 before touching the upstream
    let mut first = vec![0u8; 16 * 1024];
    let n = match tokio::time::timeout(Duration::from_secs(30), client.read(&mut first)).await {
        Ok(Ok(n)) if n > 0 => n,
        _ => return,
    };
    first.truncate(n);
    tokio::time::sleep(Duration::from_millis(jitter(&p))).await;
    if looks_like_http(&first) && chance(p.error_pct) {
        stats.errors.fetch_add(1, Relaxed);
        let body = "Simulated failure from the Local Azure Portal traffic shaper";
        let _ = client.write_all(format!("HTTP/1.1 503 Service Unavailable\r\nRetry-After: 1\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await;
        return;
    }

    if m.ensure_running(&id).await.is_err() {
        return;
    }
    let Ok(res) = m.store.get_resource(&id) else { return };
    let Ok(prov) = m.provider(&res.rtype) else { return };
    let Some(target) = ready_target(prov.as_ref(), &res) else { return };
    let Ok(addr) = crate::net::addr(&target) else { return };
    let Ok(Ok(mut up)) = tokio::time::timeout(Duration::from_secs(10), TcpStream::connect(addr)).await else { return };

    // a connection that will be cut after a random amount of data
    let budget: Option<u64> = chance(p.cut_pct).then(|| rand::rng().random_range(512..48 * 1024));
    if budget.is_some() {
        stats.cut.fetch_add(1, Relaxed);
    }
    let (mut cr, mut cw) = client.split();
    let (mut ur, mut uw) = up.split();
    throttle(p.bandwidth_kbps, first.len()).await;
    if uw.write_all(&first).await.is_err() {
        return;
    }
    stats.bytes_up.fetch_add(first.len() as u64, Relaxed);

    let live = &m;
    let upstream = async {
        let mut buf = vec![0u8; 16 * 1024];
        while let Ok(n) = cr.read(&mut buf).await {
            if n == 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(jitter(&p))).await;
            throttle(p.bandwidth_kbps, n).await;
            if uw.write_all(&buf[..n]).await.is_err() {
                break;
            }
            stats.bytes_up.fetch_add(n as u64, Relaxed);
            live.touch(&id);
        }
        let _ = uw.shutdown().await;
    };
    let downstream = async {
        let mut buf = vec![0u8; 16 * 1024];
        let mut sent = 0u64;
        while let Ok(n) = ur.read(&mut buf).await {
            if n == 0 {
                break;
            }
            throttle(p.bandwidth_kbps, n).await;
            let mut n = n;
            let mut cutting = false;
            if let Some(b) = budget {
                if sent + n as u64 >= b {
                    n = (b - sent) as usize;
                    cutting = true;
                }
            }
            if cw.write_all(&buf[..n]).await.is_err() {
                break;
            }
            sent += n as u64;
            stats.bytes_down.fetch_add(n as u64, Relaxed);
            if cutting {
                break;
            }
        }
    };
    // the connection ends when the server side finishes (or is cut); abort the other direction then
    tokio::select! { _ = downstream => {}, _ = upstream => {} }
    if budget.is_some() {
        reset(client).await; // RST instead of a clean close
    }
}

impl Manager {
    fn chaos_spawn(self: &Arc<Self>, id: &str, port: u16, profile: Arc<Mutex<Profile>>, stats: Arc<Stats>) -> Result<tokio::task::JoinHandle<()>> {
        let host = if crate::net::in_docker() { "0.0.0.0" } else { "127.0.0.1" };
        let std_l = std::net::TcpListener::bind((host, port)).map_err(|e| Error::Provider(format!("cannot listen on port {port}: {e}")))?;
        std_l.set_nonblocking(true).map_err(|e| Error::Provider(e.to_string()))?;
        let l = TcpListener::from_std(std_l).map_err(|e| Error::Provider(e.to_string()))?;
        let (m, id) = (self.clone(), id.to_string());
        Ok(tokio::spawn(async move {
            while let Ok((c, _)) = l.accept().await {
                let p = profile.lock().unwrap().clone(); // profile edits apply to new connections
                tokio::spawn(handle(m.clone(), id.clone(), c, p, stats.clone()));
            }
        }))
    }

    /// Apply a traffic profile to a resource: persists it and starts/updates/stops its proxy.
    pub fn chaos_set(self: &Arc<Self>, id: &str, mut p: Profile) -> Result<Value> {
        p.validate()?;
        let mut res = self.store.get_resource(id)?;
        let key = id.to_lowercase();
        let old = profile_of(&res);
        if p.enabled {
            let prov = self.provider(&res.rtype)?;
            if prov.ready_port(&res).is_none() {
                return Err(Error::Invalid("this resource type has no network endpoint to shape".into()));
            }
            p.port = if old.port != 0 { old.port } else { self.chaos_pick_port()? };
        } else {
            p.port = old.port;
        }
        let mut hub = self.chaos.running.lock().unwrap();
        if p.enabled {
            if let Some(r) = hub.get(&key) {
                *r.profile.lock().unwrap() = p.clone();
            } else {
                let (prof, stats) = (Arc::new(Mutex::new(p.clone())), Arc::new(Stats::default()));
                let task = self.chaos_spawn(id, p.port, prof.clone(), stats.clone())?;
                hub.insert(key, Running { profile: prof, stats, task });
            }
        } else if let Some(r) = hub.remove(&key) {
            r.task.abort();
        }
        drop(hub);
        res.set_prop("chaos", serde_json::to_value(&p)?);
        self.store.update_resource(&res)?;
        Ok(self.chaos_view(&res))
    }

    /// Proxy port: a random free port, or (portal in Docker) one from the published range 18100-18119.
    fn chaos_pick_port(&self) -> Result<u16> {
        if !crate::net::in_docker() {
            return Ok(free_port());
        }
        let used: Vec<u16> = self.store.list_resources(None).unwrap_or_default().iter().map(|r| profile_of(r).port).collect();
        (18100..18120u16)
            .find(|p| !used.contains(p) && std::net::TcpListener::bind(("0.0.0.0", *p)).is_ok())
            .ok_or_else(|| Error::Invalid("no free traffic shaper port (18100-18119 are all in use)".into()))
    }

    fn chaos_view(&self, res: &Resource) -> Value {
        let p = profile_of(res);
        let stats = self.chaos.running.lock().unwrap().get(&res.id.to_lowercase()).map(|r| {
            let s = &r.stats;
            json!({"connections": s.connections.load(Relaxed), "refused": s.refused.load(Relaxed), "errors": s.errors.load(Relaxed),
                   "stalled": s.stalled.load(Relaxed), "cut": s.cut.load(Relaxed), "bytesUp": s.bytes_up.load(Relaxed), "bytesDown": s.bytes_down.load(Relaxed)})
        });
        let shapeable = self.provider(&res.rtype).ok().and_then(|pr| pr.ready_port(res)).is_some();
        json!({"id": res.id, "name": res.name, "type": res.rtype, "shapeable": shapeable,
               "powerState": res.properties.get("powerState"), "profile": p, "stats": stats})
    }

    pub fn chaos_list(&self) -> Result<Vec<Value>> {
        Ok(self.store.list_resources(None)?.iter().map(|r| self.chaos_view(r)).collect())
    }

    /// Restart proxies of resources whose profile is enabled. Call at startup.
    pub fn chaos_restore(self: &Arc<Self>) {
        for r in self.store.list_resources(None).unwrap_or_default() {
            let p = profile_of(&r);
            if p.enabled && p.port != 0 {
                if let Err(e) = self.chaos_set(&r.id, p) {
                    eprintln!("traffic shaper for {} not restored: {e}", r.name);
                }
            }
        }
    }

    /// Called when a resource is deleted.
    pub(crate) fn chaos_forget(&self, id: &str) {
        if let Some(r) = self.chaos.running.lock().unwrap().remove(&id.to_lowercase()) {
            r.task.abort();
        }
    }
}
