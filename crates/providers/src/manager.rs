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
}

/// Where to probe for readiness: the provider's ready host port, mapped to the container that publishes it.
fn ready_target(p: &dyn ServiceProvider, res: &Resource) -> Option<(String, u16)> {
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
        })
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

    async fn provision(&self, id: &str) -> Result<()> {
        let res = self.store.get_resource(id)?;
        let provider = self.provider(&res.rtype)?;
        let d = self.docker()?;
        d.ensure_network().await.map_err(docker_err)?;
        let specs = provider.containers(&res);
        for s in &specs {
            let rid = id.to_string();
            d.ensure_image(&s.image, |m| self.emit("progress", &rid, json!({"message": m}))).await.map_err(docker_err)?;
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
        self.store.update_resource(&res)?;
        self.emit("resource", id, json!({"powerState": res.properties["powerState"]}));
        Ok(res)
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
