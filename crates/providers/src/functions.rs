//! Function App: the official Azure Functions host image (`mcr.microsoft.com/azure-functions/<runtime>`),
//! code in a named volume at /home/site/wwwroot, a portal-owned master key seeded into the host's
//! secrets file so the admin API (list/invoke/status) can be used.
use crate::net;
use crate::*;
use docker_driver::{free_port, DockerHost, LABEL_RESOURCE};
use portal_core::Error;
use serde_json::json;
use std::time::Duration;

pub struct FunctionApp;

pub const TYPE: &str = "Microsoft.Web/sites";
const WWWROOT: &str = "/home/site/wwwroot";
const MAX_FILE: u64 = 2 * 1024 * 1024;

/// (runtime, default version, allowed versions, image tag template, RAM cap MB)
const RUNTIMES: &[(&str, &str, &[&str], &str, i64)] = &[
    ("node", "20", &["20", "22", "18"], "4-node{v}", 512),
    ("python", "3.11", &["3.11", "3.12", "3.10", "3.9"], "4-python{v}", 512),
    ("dotnet-isolated", "8.0", &["8.0", "9.0"], "4-dotnet-isolated{v}", 768),
    ("java", "17", &["17", "21", "11"], "4-java{v}", 768),
    ("powershell", "7.4", &["7.4", "7.2"], "4-powershell{v}", 768),
];

fn runtime_versions() -> Value {
    RUNTIMES.iter().map(|r| (r.0.to_string(), json!(r.2))).collect::<serde_json::Map<_, _>>().into()
}
fn runtime_defaults() -> Value {
    RUNTIMES.iter().map(|r| (r.0.to_string(), json!(r.1))).collect::<serde_json::Map<_, _>>().into()
}

fn runtime(res: &Resource) -> Result<&'static (&'static str, &'static str, &'static [&'static str], &'static str, i64)> {
    let rt = res.prop_str("runtime").unwrap_or("node");
    RUNTIMES.iter().find(|r| r.0 == rt).ok_or_else(|| Error::Invalid(format!("unsupported runtime '{rt}'")))
}

fn docker() -> Result<DockerHost> {
    DockerHost::connect().map_err(|e| Error::Provider(e.to_string()))
}
fn derr(e: docker_driver::DockerError) -> Error {
    Error::Provider(e.to_string())
}

fn host_json(master: &str) -> Vec<u8> {
    json!({
        "masterKey": {"name": "master", "value": master, "encrypted": false},
        "functionKeys": [{"name": "default", "value": format!("fk{master}"), "encrypted": false}],
        "systemKeys": []
    }).to_string().into_bytes()
}

fn safe_rel(p: &str) -> Result<String> {
    let p = p.trim_start_matches('/');
    if p.is_empty() || p.contains('\0') || p.split('/').any(|s| s == ".." || s.is_empty()) {
        return Err(Error::Invalid(format!("invalid path '{p}'")));
    }
    Ok(p.to_string())
}

/// A port given as a JSON number or a numeric string (the create wizard sends strings).
fn port_value(v: Option<&Value>) -> Option<u64> {
    v.and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())))
}

fn is_webapp(res: &Resource) -> bool {
    res.prop_str("kind") == Some("webapp")
}

fn settings(res: &Resource) -> Vec<(String, String)> {
    res.properties.get("appSettings").and_then(|v| v.as_object()).map(|o| {
        o.iter().map(|(k, v)| (k.clone(), v.as_str().map(String::from).unwrap_or_else(|| v.to_string()))).collect()
    }).unwrap_or_default()
}

fn validate_settings(v: &Value) -> Result<serde_json::Map<String, Value>> {
    let o = v.as_object().ok_or_else(|| Error::Invalid("appSettings must be an object".into()))?;
    for (k, val) in o {
        if k.is_empty() || !k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == ':' || c == '.' || c == '-') || k.contains('=') {
            return Err(Error::Invalid(format!("invalid setting name '{k}'")));
        }
        if !val.is_string() {
            return Err(Error::Invalid(format!("setting '{k}' must be a string")));
        }
    }
    Ok(o.clone())
}

/// Base URL of the host as seen from the portal process.
fn base(res: &Resource) -> String {
    let t = net::target(res, "main", port_prop(res, "main").unwrap_or(80), 80);
    format!("http://{}:{}", t.0, t.1)
}

fn client() -> Result<reqwest::Client> {
    reqwest::Client::builder().timeout(Duration::from_secs(60)).build().map_err(|e| Error::Provider(e.to_string()))
}

async fn admin(res: &Resource, method: reqwest::Method, path: &str, body: Option<Value>) -> Result<(u16, String)> {
    let key = res.secret_str("masterKey").unwrap_or_default().to_string();
    let mut rb = client()?.request(method, format!("{}{path}", base(res))).header("x-functions-key", key);
    if let Some(b) = body {
        rb = rb.json(&b);
    }
    let r = rb.send().await.map_err(|e| Error::Provider(format!("function host not reachable: {e}")))?;
    let s = r.status().as_u16();
    Ok((s, r.text().await.unwrap_or_default()))
}

#[async_trait]
impl ServiceProvider for FunctionApp {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            resource_type: TYPE.into(),
            title: "App Service / Function App".into(),
            description: "Function App (official Functions host) or a container Web App that runs an image from your container registry.".into(),
            category: "Compute".into(),
            est_ram_mb: 512,
            schema: json!({"type":"object","properties":{
                "kind":{"type":"string","title":"Type","enum":["functionapp","webapp"],"default":"functionapp",
                    "description":"functionapp = Azure Functions host. webapp = container Web App (set Container image below)."},
                "image":{"type":"string","title":"Container image (web app only)","description":"e.g. localhost:5000/myapp:v1 from your Container registry"},
                "port":{"type":"number","title":"App port (web app only)","default":80,"description":"Port the app listens on (WEBSITES_PORT)"},
                "runtime":{"type":"string","title":"Runtime stack","enum":["node","python","dotnet-isolated","java","powershell"],"default":"node"},
                "runtimeVersion":{"type":"string","title":"Runtime version","description":"Choices depend on the runtime stack.",
                    "enumBy":{"field":"runtime","values":runtime_versions(),"defaults":runtime_defaults()}}
            }}),
            eula: None,
        }
    }

    fn prepare(&self, res: &mut Resource, req: &Value) -> Result<()> {
        let kind = req.get("kind").and_then(|v| v.as_str()).unwrap_or("functionapp");
        if !["functionapp", "webapp"].contains(&kind) {
            return Err(Error::Invalid(format!("unsupported kind '{kind}'")));
        }
        res.set_prop("kind", json!(kind));
        if kind == "webapp" {
            let image = req.get("image").and_then(|v| v.as_str()).map(str::trim).unwrap_or_default();
            if image.is_empty() || image.contains(char::is_whitespace) {
                return Err(Error::Invalid("a web app needs a container image (e.g. localhost:5000/myapp:v1)".into()));
            }
            let port = match req.get("port") {
                None | Some(Value::Null) => 80,
                Some(v) if v.as_str() == Some("") => 80,
                v => port_value(v).ok_or_else(|| Error::Invalid("port must be a number".into()))?,
            };
            if port == 0 || port > 65535 {
                return Err(Error::Invalid("port must be 1-65535".into()));
            }
            res.set_prop("image", json!(image));
            res.set_prop("linuxFxVersion", json!(format!("DOCKER|{image}")));
            res.set_prop("appPort", json!(port));
            res.set_prop("appSettings", match req.get("appSettings") {
                Some(s) => Value::Object(validate_settings(s)?),
                None => json!({}),
            });
            let p = free_port();
            // Web apps sit behind the portal's Easy Auth proxy: `main` is the public (proxy) port, `backend` the container's.
            // When the portal itself runs in Docker it cannot open host ports, so the container is published directly.
            let backend = if net::in_docker() { p } else { free_port() };
            res.set_prop("ports", json!({"main": p, "backend": backend}));
            res.set_prop("defaultHostName", json!(format!("localhost:{p}")));
            res.set_prop("authSettings", json!({"enabled": false}));
            return Ok(());
        }
        let rt = req.get("runtime").and_then(|v| v.as_str()).unwrap_or("node");
        let def = RUNTIMES.iter().find(|r| r.0 == rt).ok_or_else(|| Error::Invalid(format!("unsupported runtime '{rt}'")))?;
        let ver = req.get("runtimeVersion").and_then(|v| v.as_str()).filter(|v| !v.is_empty()).unwrap_or(def.1);
        if !def.2.contains(&ver) {
            return Err(Error::Invalid(format!("{rt} version '{ver}' is not supported (use one of {})", def.2.join(", "))));
        }
        res.set_prop("runtime", json!(rt));
        res.set_prop("runtimeVersion", json!(ver));
        res.set_prop("appSettings", match req.get("appSettings") {
            Some(s) => Value::Object(validate_settings(s)?),
            None => json!({}),
        });
        res.set_prop("ports", json!({"main": free_port()}));
        res.set_secret("masterKey", json!(rand_secret(40)));
        Ok(())
    }

    fn configure(&self, res: &mut Resource, req: &Value) -> Result<()> {
        if is_webapp(res) {
            if let Some(i) = req.get("image").and_then(|v| v.as_str()).map(str::trim).filter(|i| !i.is_empty() && !i.contains(char::is_whitespace)) {
                res.set_prop("image", json!(i));
                res.set_prop("linuxFxVersion", json!(format!("DOCKER|{i}")));
            }
            if let Some(p) = port_value(req.get("port")).filter(|p| *p > 0 && *p <= 65535) {
                res.set_prop("appPort", json!(p));
            }
            if let Some(c) = req.get("startupCommand").and_then(|v| v.as_str()) {
                res.set_prop("startupCommand", json!(c.trim()));
            }
            if let Some(a) = req.get("authSettings") {
                if net::in_docker() {
                    // the container stays published on `backend`; with Easy Auth the public port is the proxy's (published range)
                    let backend = res.properties["ports"]["backend"].as_u64().unwrap_or(0);
                    let public = if a["enabled"] == json!(true) {
                        req.get("_proxyPort").and_then(|v| v.as_u64()).unwrap_or(backend)
                    } else {
                        backend
                    };
                    res.set_prop("ports", json!({"main": public, "backend": backend}));
                    res.set_prop("defaultHostName", json!(format!("localhost:{public}")));
                }
                let enabled = a["enabled"].as_bool().unwrap_or(false);
                let client_id = a["clientId"].as_str().unwrap_or_default().trim().to_string();
                if enabled && client_id.is_empty() {
                    return Err(Error::Invalid("Easy Auth needs a clientId (an app registration)".into()));
                }
                let action = a["unauthenticatedAction"].as_str().unwrap_or("RedirectToLoginPage");
                if !["RedirectToLoginPage", "Return401", "Return403", "AllowAnonymous"].contains(&action) {
                    return Err(Error::Invalid(format!("unknown unauthenticatedAction '{action}'")));
                }
                if let Some(sec) = a["clientSecret"].as_str().filter(|s| !s.is_empty()) {
                    res.set_secret("authClientSecret", json!(sec));
                }
                res.set_prop("authSettings", json!({
                    "enabled": enabled, "clientId": client_id, "provider": "azureActiveDirectory",
                    "requireAuthentication": a["requireAuthentication"].as_bool().unwrap_or(true),
                    "unauthenticatedAction": action,
                    "allowedAudiences": a.get("allowedAudiences").cloned().unwrap_or(json!([])),
                    "autoRegister": a["autoRegister"].as_bool().unwrap_or(true),
                    "hasSecret": res.secret_str("authClientSecret").is_some(),
                }));
            }
        }
        if let Some(s) = req.get("appSettings") {
            res.set_prop("appSettings", Value::Object(validate_settings(s)?));
        }
        Ok(())
    }

    fn containers(&self, res: &Resource) -> Vec<ContainerSpec> {
        if is_webapp(res) {
            let port = res.properties.get("appPort").and_then(|v| v.as_u64()).unwrap_or(80);
            let mut env: Vec<(String, String)> = vec![("WEBSITES_PORT".into(), port.to_string()), ("PORT".into(), port.to_string())];
            for (k, v) in settings(res) {
                env.retain(|(ek, _)| *ek != k);
                env.push((k, v));
            }
            return vec![ContainerSpec {
                name: container_name(res, "main"),
                image: res.prop_str("image").unwrap_or_default().to_string(),
                env,
                // Startup command, like App Service: run through a shell
                cmd: res.prop_str("startupCommand").map(str::trim).filter(|c| !c.is_empty()).map(|c| vec!["sh".to_string(), "-c".to_string(), c.to_string()]),
                ports: vec![(port_prop(res, "backend").or(port_prop(res, "main")).unwrap_or(80), port as u16)],
                memory_mb: Some(512),
                labels: [(LABEL_RESOURCE.to_string(), res.id.clone())].into(),
                ..Default::default()
            }];
        }
        let Ok(def) = runtime(res) else { return vec![] };
        let ver = res.prop_str("runtimeVersion").unwrap_or(def.1);
        let master = res.secret_str("masterKey").unwrap_or_default().to_string();
        let mut env: Vec<(String, String)> = vec![
            ("AzureWebJobsSecretStorageType".into(), "files".into()),
            ("AzureWebJobsStorage".into(), String::new()),
            ("FUNCTIONS_WORKER_RUNTIME".into(), def.0.into()),
            ("AzureFunctionsJobHost__Logging__Console__IsEnabled".into(), "true".into()),
        ];
        for (k, v) in settings(res) {
            env.retain(|(ek, _)| *ek != k);
            env.push((k, v));
        }
        vec![ContainerSpec {
            name: container_name(res, "main"),
            image: format!("mcr.microsoft.com/azure-functions/{}:{}", def.0, def.3.replace("{v}", ver)),
            env,
            ports: vec![(port_prop(res, "main").unwrap_or(80), 80)],
            volumes: vec![(volume_name(res, "main"), WWWROOT.into())],
            memory_mb: Some(def.4),
            labels: [(LABEL_RESOURCE.to_string(), res.id.clone())].into(),
            files: vec![("/azure-functions-host/Secrets/host.json".into(), host_json(&master))],
            ..Default::default()
        }]
    }

    fn ready_port(&self, res: &Resource) -> Option<u16> {
        if is_webapp(res) {
            return port_prop(res, "backend").or(port_prop(res, "main"));
        }
        port_prop(res, "main")
    }

    /// The published port opens before the host is up; wait for the admin API.
    async fn post_start(&self, res: &Resource) -> Result<()> {
        if is_webapp(res) {
            return Ok(());
        }
        for _ in 0..90 {
            if let Ok((200, _)) = admin(res, reqwest::Method::GET, "/admin/host/status", None).await {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        Err(Error::Provider("the Functions host did not become ready (see Logs)".into()))
    }

    fn connection(&self, res: &Resource) -> ConnectionInfo {
        let port = port_prop(res, "main").unwrap_or(80);
        let mut c = ConnectionInfo::default();
        if is_webapp(res) {
            c.endpoints.insert("url".into(), format!("http://localhost:{port}"));
            c.endpoints.insert("internal".into(), format!("http://{}:{}", container_name(res, "main"), res.properties.get("appPort").and_then(|v| v.as_u64()).unwrap_or(80)));
            return c;
        }
        let master = res.secret_str("masterKey").unwrap_or_default();
        c.endpoints.insert("url".into(), format!("http://localhost:{port}"));
        c.endpoints.insert("internal".into(), format!("http://{}:80", container_name(res, "main")));
        c.keys.insert("master".into(), master.into());
        c.keys.insert("default".into(), format!("fk{master}"));
        c
    }

    fn needs_running(&self, method: &str, path: &str) -> bool {
        // browsing/editing stored code works on a stopped container; everything else talks to the host
        if path == "settings" || path == "app" {
            return false;
        }
        !(path == "files" || path.starts_with("files/") || path == "file" || (path == "deploy" && method == "POST") || path == "settings")
    }

    async fn data(&self, res: &Resource, req: DataRequest) -> Result<DataResponse> {
        let seg: Vec<&str> = req.path.split('/').filter(|s| !s.is_empty()).collect();
        let q = |k: &str| req.query.get(k).cloned().unwrap_or_default();
        let running = res.properties.get("powerState").and_then(|v| v.as_str()) == Some("Running");
        if is_webapp(res) {
            return match (seg.as_slice(), req.method.as_str()) {
                (["app"], "GET") | (["settings"], "GET") => Ok(DataResponse::json(200, &json!({
                    "image": res.properties.get("image"), "port": res.properties.get("appPort"),
                    "url": format!("http://localhost:{}", port_prop(res, "main").unwrap_or(80)),
                    "appSettings": res.properties.get("appSettings").cloned().unwrap_or(json!({})),
                }))),
                _ => Err(Error::NotFound(format!("data path '{}' (web apps have no Functions data plane)", req.path))),
            };
        }
        match (seg.as_slice(), req.method.as_str()) {
            (["status"], "GET") => {
                let (s, b) = admin(res, reqwest::Method::GET, "/admin/host/status", None).await?;
                Ok(DataResponse { status: s, content_type: "application/json".into(), body: b.into_bytes() })
            }
            (["functions"], "GET") => {
                let (s, b) = admin(res, reqwest::Method::GET, "/admin/functions", None).await?;
                if s != 200 {
                    return Err(Error::Provider(format!("host returned {s}: {b}")));
                }
                let list: Vec<Value> = serde_json::from_str(&b).unwrap_or_default();
                let out: Vec<Value> = list.iter().map(|f| {
                    let bindings = f["config"]["bindings"].as_array().cloned().unwrap_or_default();
                    let trig = bindings.iter().find(|b| b["direction"] == "in" && b["type"].as_str().is_some_and(|t| t.ends_with("Trigger")));
                    let ttype = trig.and_then(|t| t["type"].as_str()).unwrap_or("unknown");
                    json!({
                        "name": f["name"], "language": f["language"], "trigger": ttype,
                        "disabled": f["config"]["disabled"].as_bool().unwrap_or(false),
                        "route": trig.and_then(|t| t["route"].as_str()).unwrap_or(f["name"].as_str().unwrap_or("")),
                        "methods": trig.map(|t| t["methods"].clone()).unwrap_or(Value::Null),
                        "authLevel": trig.and_then(|t| t["authLevel"].as_str()).unwrap_or(""),
                    })
                }).collect();
                Ok(DataResponse::json(200, &json!(out)))
            }
            // invoke: {"method","route","query","body","headers"} for HTTP triggers; {"name","input"} for the rest
            (["invoke"], "POST") => {
                let b: Value = serde_json::from_slice(&req.body).map_err(|e| Error::Invalid(e.to_string()))?;
                let started = std::time::Instant::now();
                if let Some(name) = b["name"].as_str() {
                    let (s, body) = admin(res, reqwest::Method::POST, &format!("/admin/functions/{}", urlencoding::encode(name)),
                        Some(json!({"input": b["input"].as_str().unwrap_or("")}))).await?;
                    return Ok(DataResponse::json(200, &json!({"status": s, "body": body, "headers": {}, "elapsedMs": started.elapsed().as_millis() as u64})));
                }
                let route = b["route"].as_str().unwrap_or("").trim_start_matches('/');
                let method = reqwest::Method::from_bytes(b["method"].as_str().unwrap_or("GET").to_ascii_uppercase().as_bytes())
                    .map_err(|_| Error::Invalid("bad method".into()))?;
                let mut url = format!("{}/api/{route}", base(res));
                if let Some(qs) = b["query"].as_str().filter(|s| !s.is_empty()) {
                    url.push('?');
                    url.push_str(qs.trim_start_matches('?'));
                }
                let mut rb = client()?.request(method, url);
                if let Some(h) = b["headers"].as_object() {
                    for (k, v) in h {
                        if let Some(v) = v.as_str() {
                            rb = rb.header(k.as_str(), v);
                        }
                    }
                }
                if let Some(code) = b["code"].as_str().filter(|c| !c.is_empty()) {
                    rb = rb.header("x-functions-key", code);
                }
                if let Some(body) = b["body"].as_str().filter(|s| !s.is_empty()) {
                    rb = rb.body(body.to_string());
                }
                let r = rb.send().await.map_err(|e| Error::Provider(format!("request failed: {e}")))?;
                let status = r.status().as_u16();
                let headers: serde_json::Map<String, Value> = r.headers().iter().map(|(k, v)| (k.to_string(), json!(v.to_str().unwrap_or("")))).collect();
                let text = r.text().await.unwrap_or_default();
                Ok(DataResponse::json(200, &json!({"status": status, "headers": headers, "body": text, "elapsedMs": started.elapsed().as_millis() as u64})))
            }
            (["settings"], "GET") => Ok(DataResponse::json(200, &json!({"appSettings": res.properties.get("appSettings").cloned().unwrap_or(json!({}))}))),
            (["files"], "GET") => {
                let all = docker()?.get_files(&container_name(res, "main"), WWWROOT, MAX_FILE).await.map_err(derr)?;
                let mut list: Vec<Value> = all.iter()
                    .map(|(p, c)| (p.strip_prefix("wwwroot/").unwrap_or(p).to_string(), c.len()))
                    .filter(|(p, _)| !p.is_empty() && !p.starts_with("node_modules/") && !p.starts_with(".python_packages/") && !p.starts_with("bin/") && !p.starts_with("obj/"))
                    .map(|(p, n)| json!({"path": p, "size": n})).collect();
                list.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
                Ok(DataResponse::json(200, &json!(list)))
            }
            (["file"], "GET") => {
                let rel = safe_rel(&q("path"))?;
                let files = docker()?.get_files(&container_name(res, "main"), &format!("{WWWROOT}/{rel}"), MAX_FILE).await.map_err(derr)?;
                let (_, content) = files.into_iter().next().ok_or_else(|| Error::NotFound(format!("file '{rel}'")))?;
                Ok(DataResponse { status: 200, content_type: "text/plain; charset=utf-8".into(), body: content })
            }
            (["file"], "PUT") => {
                let rel = safe_rel(&q("path"))?;
                docker()?.put_files(&container_name(res, "main"), WWWROOT, &[(rel, req.body)]).await.map_err(derr)?;
                if running && q("restart") != "false" {
                    let _ = admin(res, reqwest::Method::POST, "/admin/host/restart", None).await;
                }
                Ok(DataResponse::empty(204))
            }
            // zip deploy: extract and overlay onto wwwroot
            (["deploy"], "POST") => {
                let mut z = zip::ZipArchive::new(std::io::Cursor::new(req.body)).map_err(|e| Error::Invalid(format!("not a zip file: {e}")))?;
                let mut files = Vec::new();
                let mut total = 0u64;
                for i in 0..z.len() {
                    let mut f = z.by_index(i).map_err(|e| Error::Invalid(e.to_string()))?;
                    if f.is_dir() {
                        continue;
                    }
                    let Some(name) = f.enclosed_name().map(|p| p.to_string_lossy().replace('\\', "/")) else {
                        return Err(Error::Invalid("zip contains an unsafe path".into()));
                    };
                    total += f.size();
                    if total > 200 * 1024 * 1024 {
                        return Err(Error::Invalid("zip is larger than 200 MB uncompressed".into()));
                    }
                    let mut buf = Vec::with_capacity(f.size() as usize);
                    std::io::Read::read_to_end(&mut f, &mut buf).map_err(|e| Error::Invalid(e.to_string()))?;
                    files.push((name, buf));
                }
                if files.is_empty() {
                    return Err(Error::Invalid("zip is empty".into()));
                }
                let n = files.len();
                docker()?.put_files(&container_name(res, "main"), WWWROOT, &files).await.map_err(derr)?;
                if running {
                    let _ = admin(res, reqwest::Method::POST, "/admin/host/restart", None).await;
                }
                Ok(DataResponse::json(200, &json!({"files": n})))
            }
            _ => Err(Error::NotFound(format!("data path '{}'", req.path))),
        }
    }
}
