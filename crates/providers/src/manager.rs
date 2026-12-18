use crate::ServiceProvider;
use docker_driver::DockerHost;
use portal_core::{ids, store::now, ConnectionInfo, Error, Operation, ProviderInfo, Resource, Result, Store};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::broadcast;

#[derive(Debug, Clone, Serialize)]
pub struct Event {
    pub kind: String, // "resource" | "operation" | "progress"
    pub resource_id: String,
    pub data: Value,
}

pub struct Manager {
    pub store: Arc<Store>,
    pub docker: DockerHost,
    providers: HashMap<String, Arc<dyn ServiceProvider>>,
    events: broadcast::Sender<Event>,
    /// resource id -> (last portal activity, last seen network byte count)
    activity: std::sync::Mutex<HashMap<String, (std::time::Instant, u64)>>,
    pub(crate) chaos: crate::chaos::Hub,
}

/// Where to probe for readiness: the provider's ready host port, mapped to the container that publishes it.
pub(crate) fn ready_target(p: &dyn ServiceProvider, res: &Resource) -> Option<(String, u16)> {
    let port = p.ready_port(res)?;
    if !crate::net::in_docker() {
        return Some(("127.0.0.1".into(), port));
    }
    p.containers(res).into_iter().find_map(|c| c.ports.iter().find(|(h, _)| *h == port).map(|(_, cp)| (c.name.clone(), *cp)))
}

fn docker_err(e: docker_driver::DockerError) -> Error {
    Error::Docker(e.to_string())
}

impl Manager {
    pub fn new(store: Arc<Store>, docker: DockerHost, providers: Vec<Arc<dyn ServiceProvider>>) -> Arc<Self> {
        let (events, _) = broadcast::channel(256);
        Arc::new(Self {
            store,
            docker,
            providers: providers.into_iter().map(|p| (p.info().resource_type.to_lowercase(), p)).collect(),
            events,
            activity: Default::default(),
            chaos: Default::default(),
        })
    }

    /// Record that something just used this resource (keeps it from being auto-stopped).
    pub fn touch(&self, id: &str) {
        let key = id.to_lowercase();
        let mut a = self.activity.lock().unwrap();
        let bytes = a.get(&key).map(|v| v.1).unwrap_or(0);
        a.insert(key, (std::time::Instant::now(), bytes));
    }

    /// Start a stopped resource on demand (low-spec machines keep idle resources stopped).
    pub async fn ensure_running(self: &Arc<Self>, id: &str) -> Result<()> {
        self.touch(id);
        let res = self.store.get_resource(id)?;
        if res.properties.get("powerState").and_then(|v| v.as_str()) == Some("Stopped") {
            self.set_power(id, "start").await?;
        }
        Ok(())
    }

    /// Stop resources that have been idle (no portal activity and no network traffic) for `idle`.
    /// Containers keep their volumes, so data survives; they start again on next use.
    pub fn spawn_idle_reaper(self: &Arc<Self>, idle: Duration) {
        let m = self.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(60));
            loop {
                tick.tick().await;
                if m.docker.ping().await.is_err() {
                    continue;
                }
                let Ok(all) = m.store.list_resources(None) else { continue };
                for r in all {
                    if r.state() != portal_core::ProvisioningState::Succeeded
                        || r.properties.get("powerState").and_then(|v| v.as_str()) != Some("Running")
                    {
                        continue;
                    }
                    let Ok(p) = m.provider(&r.rtype) else { continue };
                    let mut bytes = 0u64;
                    for s in p.containers(&r) {
                        bytes += m.docker.net_bytes(&s.name).await.unwrap_or(0);
                    }
                    let key = r.id.to_lowercase();
                    let stop = {
                        let mut a = m.activity.lock().unwrap();
                        let e = a.entry(key).or_insert((std::time::Instant::now(), bytes));
                        // background chatter of a few KB per minute is not "use"; real traffic is
                        if bytes.saturating_sub(e.1) > 64 * 1024 {
                            e.0 = std::time::Instant::now();
                        }
                        e.1 = bytes;
                        e.0.elapsed() >= idle
                    };
                    if stop {
                        eprintln!("auto-stopping idle resource {}", r.id);
                        if m.set_power(&r.id, "stop").await.is_ok() {
                            if let Ok(mut r2) = m.store.get_resource(&r.id) {
                                r2.set_prop("autoStopped", json!(true));
                                let _ = m.store.update_resource(&r2);
                            }
                        }
                    }
                }
            }
        });
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }
    pub(crate) fn emit_progress(&self, id: &str, msg: &str) {
        self.emit("progress", id, json!({"message": msg}));
    }
    pub(crate) fn emit_op(&self, id: &str, op: &Operation) {
        self.emit("operation", id, json!(op));
        self.emit("resource", id, json!({}));
    }
    fn emit(&self, kind: &str, resource_id: &str, data: Value) {
        let _ = self.events.send(Event { kind: kind.into(), resource_id: resource_id.into(), data });
    }
    fn docker(&self) -> Result<&DockerHost> {
        Ok(&self.docker)
    }
    async fn require_docker(&self) -> Result<&DockerHost> {
        self.docker.ping().await.map_err(|_| Error::Docker("Docker is not available. Is Docker running?".into()))?;
        Ok(&self.docker)
    }
    pub fn provider(&self, rtype: &str) -> Result<Arc<dyn ServiceProvider>> {
        self.providers
            .get(&rtype.to_lowercase())
            .cloned()
            .ok_or_else(|| Error::NotFound(format!("resource type '{rtype}' is not supported")))
    }
    pub fn catalog(&self) -> Vec<ProviderInfo> {
        let mut v: Vec<_> = self.providers.values().map(|p| p.info()).collect();
        v.sort_by(|a, b| a.title.cmp(&b.title));
        v
    }

    /// PUT semantics. Returns (resource, operation if provisioning started).
    pub async fn put_resource(
        self: &Arc<Self>,
        sub: &str,
        rg: &str,
        rtype: &str,
        name: &str,
        body: &Value,
    ) -> Result<(Resource, Option<Operation>)> {
        self.put_resource_with(sub, rg, rtype, name, body, None).await
    }

    /// Like [`put_resource`], optionally restoring previously exported `secrets` (keys/passwords).
    pub async fn put_resource_with(
        self: &Arc<Self>,
        sub: &str,
        rg: &str,
        rtype: &str,
        name: &str,
        body: &Value,
        secrets: Option<Value>,
    ) -> Result<(Resource, Option<Operation>)> {
        ids::validate_name(name)?;
        let provider = self.provider(rtype)?;
        let canonical = provider.info().resource_type;
        let group = self.store.get_group(rg)?;
        let id = ids::resource_id(sub, &group.name, &canonical, name);
        let tags = body
            .get("tags")
            .and_then(|t| serde_json::from_value(t.clone()).ok())
            .unwrap_or_default();

        if let Some(mut existing) = self.store.find_resource(&id)? {
            existing.tags = tags;
            self.store.update_resource(&existing)?;
            return Ok((existing, None));
        }
        let mut res = Resource {
            id: id.clone(),
            name: name.into(),
            rtype: canonical,
            location: body.get("location").and_then(|l| l.as_str()).unwrap_or(&group.location).into(),
            resource_group: group.name.clone(),
            tags,
            properties: json!({"provisioningState": "Creating", "powerState": "Unknown"}),
            secrets: json!({}),
            created: now(),
        };
        let props = body.get("properties").cloned().unwrap_or(json!({}));
        if provider.info().eula.is_some() && props.get("acceptEula") != Some(&json!(true)) {
            return Err(Error::Invalid("this service requires accepting its license terms (properties.acceptEula=true)".into()));
        }
        provider.prepare(&mut res, &props)?;
        res.set_prop("spec", props.clone()); // the create request, kept so the environment can be exported
        if let Some(Value::Object(restored)) = secrets {
            for (k, v) in restored {
                res.set_secret(&k, v);
            }
        }
        self.require_docker().await?; // fail fast if Docker is down
        self.store.insert_resource(&res)?;
        let op = self.store.start_operation(&id, "create")?;
        self.emit("resource", &id, json!({"state":"Creating"}));
        self.emit("operation", &id, json!(op));
        let this = self.clone();
        let (rid, opid) = (id.clone(), op.id.clone());
        tokio::spawn(async move {
            let result = this.provision(&rid).await;
            this.finish(&rid, &opid, result).await;
        });
        Ok((res, Some(op)))
    }

    /// The portal registry resource that serves `image` (`localhost:<port>/repo:tag`), if any.
    fn local_registry_for(&self, image: &str) -> Option<Resource> {
        let host = image.strip_prefix("localhost:")?.split('/').next()?;
        let port: u64 = host.parse().ok()?;
        self.store.list_resources(None).ok()?.into_iter()
            .find(|r| r.rtype.eq_ignore_ascii_case("Microsoft.ContainerRegistry/registries") && r.properties["ports"]["main"].as_u64() == Some(port))
    }

    async fn ensure_registry_started(&self, reg: &Resource) -> Result<()> {
        let d = self.docker()?;
        let p = self.provider(&reg.rtype)?;
        for s in p.containers(reg) {
            if d.is_running(&s.name).await.map_err(docker_err)? == Some(false) {
                d.start(&s.name).await.map_err(docker_err)?;
            }
        }
        if let Some((h, port)) = ready_target(p.as_ref(), reg) {
            docker_driver::wait_tcp(&h, port, Duration::from_secs(60)).await.map_err(docker_err)?;
        }
        if reg.properties.get("powerState").and_then(|v| v.as_str()) == Some("Stopped") {
            let mut r = reg.clone();
            r.set_prop("powerState", json!("Running"));
            self.store.update_resource(&r)?;
        }
        Ok(())
    }

    async fn provision(&self, id: &str) -> Result<()> {
        let res = self.store.get_resource(id)?;
        let provider = self.provider(&res.rtype)?;
        let d = self.docker()?;
        d.ensure_network().await.map_err(docker_err)?;
        let mut specs = provider.containers(&res);
        for s in specs.iter_mut() {
            let rid = id.to_string();
            let (platform, emulated) = d.resolve_platform(&s.image, s.platform.as_deref()).await.map_err(docker_err)?;
            if emulated {
                self.emit("progress", &rid, json!({"message": format!("{} has no native build for this machine; running {} under emulation (slower, more RAM)", s.image, platform.as_deref().unwrap_or(""))}));
            }
            s.platform = platform.clone();
            let progress = |m: String| self.emit("progress", &rid, json!({"message": m}));
            if let Some(reg) = self.local_registry_for(&s.image) {
                // image lives in one of the portal's registries: make sure it is running, then always pull
                self.ensure_registry_started(&reg).await?;
                if d.pull_image(&s.image, platform.as_deref(), &progress).await.is_err() && !d.image_present(&s.image).await {
                    return Err(Error::Provider(format!("image {} was not found in registry '{}' (push it first)", s.image, reg.name)));
                }
            } else {
                d.ensure_image(&s.image, platform.as_deref(), progress).await.map_err(docker_err)?;
            }
        }
        for s in &specs {
            for (v, _) in &s.volumes {
                d.create_volume(v).await.map_err(docker_err)?;
            }
            self.emit("progress", id, json!({"message": format!("Starting {}", s.name)}));
            d.run(s).await.map_err(docker_err)?;
        }
        if let Some((host, port)) = ready_target(provider.as_ref(), &res) {
            self.emit("progress", id, json!({"message": "Waiting for service to accept connections"}));
            docker_driver::wait_tcp(&host, port, Duration::from_secs(180)).await.map_err(docker_err)?;
        }
        provider.post_start(&res).await?;
        Ok(())
    }

    async fn finish(&self, id: &str, op_id: &str, result: Result<()>) {
        let (ok, msg) = match &result {
            Ok(()) => (true, "Succeeded".to_string()),
            Err(e) => (false, e.to_string()),
        };
        if let Ok(mut r) = self.store.get_resource(id) {
            r.set_prop("provisioningState", json!(if ok { "Succeeded" } else { "Failed" }));
            r.set_prop("powerState", json!(if ok { "Running" } else { "Stopped" }));
            if !ok {
                r.set_prop("error", json!(msg));
            }
            let _ = self.store.update_resource(&r);
        }
        let _ = self.store.finish_operation(op_id, ok, &msg);
        self.emit("resource", id, json!({"state": if ok {"Succeeded"} else {"Failed"}}));
        if let Ok(op) = self.store.get_operation(op_id) {
            self.emit("operation", id, json!(op));
        }
    }

    pub async fn set_power(self: &Arc<Self>, id: &str, action: &str) -> Result<Resource> {
        let mut res = self.store.get_resource(id)?;
        let provider = self.provider(&res.rtype)?;
        let d = self.docker()?;
        let specs = provider.containers(&res);
        let op = self.store.start_operation(id, action)?;
        let r: Result<()> = async {
            match action {
                "start" => {
                    for s in &specs {
                        d.start(&s.name).await.map_err(docker_err)?;
                    }
                    if let Some((h, p)) = ready_target(provider.as_ref(), &res) {
                        docker_driver::wait_tcp(&h, p, Duration::from_secs(120)).await.map_err(docker_err)?;
                    }
                }
                "stop" => {
                    for s in specs.iter().rev() {
                        d.stop(&s.name).await.map_err(docker_err)?;
                    }
                }
                "restart" => {
                    for s in specs.iter().rev() {
                        d.stop(&s.name).await.map_err(docker_err)?;
                    }
                    for s in &specs {
                        d.start(&s.name).await.map_err(docker_err)?;
                    }
                    if let Some((h, p)) = ready_target(provider.as_ref(), &res) {
                        docker_driver::wait_tcp(&h, p, Duration::from_secs(120)).await.map_err(docker_err)?;
                    }
                }
                _ => return Err(Error::Invalid(format!("unknown action '{action}'"))),
            }
            Ok(())
        }
        .await;
        let ok = r.is_ok();
        let _ = self.store.finish_operation(&op.id, ok, &r.as_ref().err().map(|e| e.to_string()).unwrap_or_default());
        r?;
        res.set_prop("powerState", json!(if action == "stop" { "Stopped" } else { "Running" }));
        if action != "stop" {
            res.set_prop("autoStopped", json!(false));
        }
        self.store.update_resource(&res)?;
        self.emit("resource", id, json!({"powerState": res.properties["powerState"]}));
        Ok(res)
    }

    /// Regenerate a key and recreate the containers (keys are baked into container env). Volumes are kept.
    pub async fn regenerate_key(self: &Arc<Self>, id: &str, which: &str) -> Result<Resource> {
        let w = which.to_string();
        self.recreate(id, &format!("regenerate {which}"), move |p, r| p.rotate_secret(r, &w)).await
    }

    /// A free port from the range the portal container publishes (18100-18119), used by traffic shaper proxies
    /// and Easy Auth proxies when the portal runs in Docker.
    pub fn pick_published_port(&self) -> Result<u16> {
        let mut used: Vec<u16> = vec![];
        for r in self.store.list_resources(None).unwrap_or_default() {
            if let Some(p) = r.properties.get("chaos").and_then(|c| c.get("port")).and_then(|p| p.as_u64()) { used.push(p as u16); }
            if r.rtype.eq_ignore_ascii_case("Microsoft.Web/sites") && r.properties["authSettings"]["enabled"] == json!(true) {
                if let Some(p) = r.properties["ports"]["main"].as_u64() { used.push(p as u16); }
            }
        }
        (18100..18120u16)
            .find(|p| !used.contains(p) && std::net::TcpListener::bind(("0.0.0.0", *p)).is_ok())
            .ok_or_else(|| Error::Invalid("no free published port (18100-18119 are all in use by traffic shapers or Easy Auth)".into()))
    }

    /// Change a resource's configuration (e.g. function app settings) and recreate its containers.
    pub async fn reconfigure(self: &Arc<Self>, id: &str, req: &Value) -> Result<Resource> {
        let mut req = req.clone();
        // Portal in Docker: an Easy Auth proxy can only listen on a port the portal container publishes (18100-18119).
        if crate::net::in_docker() && req["authSettings"]["enabled"] == json!(true) {
            let cur = self.store.get_resource(id)?;
            if cur.rtype.eq_ignore_ascii_case("Microsoft.Web/sites") && cur.prop_str("kind") == Some("webapp") {
                let main = cur.properties["ports"]["main"].as_u64().unwrap_or(0) as u16;
                let backend = cur.properties["ports"]["backend"].as_u64().unwrap_or(0) as u16;
                let port = if main != backend && (18100..18120).contains(&main) { main } else { self.pick_published_port()? };
                req["_proxyPort"] = json!(port);
            }
        }
        self.recreate(id, "configure", move |p, r| p.configure(r, &req)).await
    }

    /// Apply `change` to the resource, then recreate its containers (volumes kept) so it takes effect.
    async fn recreate(
        self: &Arc<Self>,
        id: &str,
        label: &str,
        change: impl FnOnce(&dyn ServiceProvider, &mut Resource) -> Result<()>,
    ) -> Result<Resource> {
        let mut res = self.store.get_resource(id)?;
        let provider = self.provider(&res.rtype)?;
        let was_running = res.properties.get("powerState").and_then(|v| v.as_str()) == Some("Running");
        change(provider.as_ref(), &mut res)?;
        self.store.update_resource(&res)?;
        let op = self.store.start_operation(id, label)?;
        let r: Result<()> = async {
            let d = self.docker()?;
            for s in provider.containers(&res).iter().rev() {
                // graceful stop first: emulators like Azurite flush their metadata on SIGTERM, not on SIGKILL
                d.stop(&s.name).await.map_err(docker_err)?;
                d.remove(&s.name, false).await.map_err(docker_err)?;
            }
            self.provision(id).await?;
            if !was_running {
                for s in provider.containers(&res).iter().rev() {
                    d.stop(&s.name).await.map_err(docker_err)?;
                }
            }
            Ok(())
        }
        .await;
        let _ = self.store.finish_operation(&op.id, r.is_ok(), &r.as_ref().err().map(|e| e.to_string()).unwrap_or_default());
        r?;
        self.emit("resource", id, json!({}));
        self.store.get_resource(id)
    }

    pub async fn delete_resource(self: &Arc<Self>, id: &str, delete_data: bool) -> Result<()> {
        let mut res = self.store.get_resource(id)?;
        let provider = self.provider(&res.rtype)?;
        res.set_prop("provisioningState", json!("Deleting"));
        self.store.update_resource(&res)?;
        self.emit("resource", id, json!({"state":"Deleting"}));
        let d = self.require_docker().await?;
        for s in provider.containers(&res) {
            d.remove(&s.name, false).await.map_err(docker_err)?;
            if delete_data {
                for (v, _) in &s.volumes {
                    d.remove_volume(v).await.map_err(docker_err)?;
                }
            }
        }
        self.chaos_forget(id);
        self.store.delete_resource(id)?;
        let op = self.store.start_operation(id, "delete")?;
        self.store.finish_operation(&op.id, true, "Deleted")?;
        self.emit("resource", id, json!({"state":"Deleted"}));
        Ok(())
    }

    pub async fn delete_group(self: &Arc<Self>, rg: &str, delete_data: bool) -> Result<()> {
        self.store.get_group(rg)?;
        for r in self.store.list_resources(Some(rg))? {
            self.delete_resource(&r.id, delete_data).await?;
        }
        self.store.delete_group(rg)
    }

    pub fn connection(&self, id: &str) -> Result<ConnectionInfo> {
        let res = self.store.get_resource(id)?;
        Ok(self.provider(&res.rtype)?.connection(&res))
    }

    pub async fn logs(&self, id: &str, tail: u32) -> Result<String> {
        let res = self.store.get_resource(id)?;
        let provider = self.provider(&res.rtype)?;
        let d = self.docker()?;
        let mut out = String::new();
        for s in provider.containers(&res) {
            out.push_str(&format!("=== {} ===\n", s.name));
            out.push_str(&d.logs(&s.name, tail).await.map_err(docker_err)?);
        }
        Ok(out)
    }

    /// Sync stored power state with Docker; fail stale in-flight operations. Call at startup.
    pub async fn reconcile(&self) -> Result<()> {
        self.store.fail_stale_operations()?;
        for mut r in self.store.list_resources(None)? {
            let Ok(p) = self.provider(&r.rtype) else { continue };
            if r.state() == portal_core::ProvisioningState::Creating || r.state() == portal_core::ProvisioningState::Deleting {
                r.set_prop("provisioningState", json!("Failed"));
                r.set_prop("error", json!("interrupted by restart"));
            }
            if self.docker.ping().await.is_ok() {
                let d = &self.docker;
                let mut running = true;
                let mut any = false;
                for s in p.containers(&r) {
                    match d.is_running(&s.name).await.unwrap_or(None) {
                        Some(v) => {
                            any = true;
                            running &= v
                        }
                        None => running = false,
                    }
                }
                r.set_prop("powerState", json!(if any && running { "Running" } else { "Stopped" }));
            }
            self.store.update_resource(&r)?;
        }
        Ok(())
    }

}
