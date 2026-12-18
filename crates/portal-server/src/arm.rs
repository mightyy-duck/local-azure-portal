use crate::{ApiError, ApiResult};
use axum::{
    extract::{Path, Query, Request, State},
    http::{header, HeaderValue, StatusCode},
    response::{sse::Event as SseEvent, sse::Sse, IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use futures_util::StreamExt;
use portal_core::{ids, Error, Resource, SUBSCRIPTION_ID, SUBSCRIPTION_NAME};
use providers::Manager;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::Arc;
use tokio_stream::wrappers::BroadcastStream;

type S = Arc<Manager>;

pub fn router(m: S) -> Router {
    Router::new()
        // portal helper API
        .route("/api/health", get(health))
        .route("/api/catalog", get(catalog))
        .route("/api/operations", get(operations))
        .route("/api/traffic", get(traffic_list).put(traffic_set))
        .route("/api/operations/{id}", get(operation))
        .route("/api/events", get(events))
        // ARM discovery / auth surface used by az CLI, SDKs and Terraform
        .route("/tenants", get(tenants))
        .route("/providers", get(list_providers))
        .route("/subscriptions/{sub}/providers", get(list_providers))
        .route("/subscriptions/{sub}/providers/{ns}", get(get_provider))
        .route("/subscriptions/{sub}/providers/{ns}/register", post(register_provider))
        .route("/metadata/endpoints", get(metadata_endpoints))
        .route("/{tenant}/oauth2/v2.0/token", post(token))
        .route("/{tenant}/oauth2/token", post(token))
        .route("/api/samples/load", post(load_samples))
        .route("/api/environment/export", post(env_export))
        .route("/api/environment/import", post(env_import))
        // ARM-style API (path segments are normalised to lower case, see `normalize`)
        .route("/subscriptions", get(list_subs))
        .route("/subscriptions/{sub}", get(get_sub))
        .route("/subscriptions/{sub}/resourcegroups", get(list_groups))
        .route(
            "/subscriptions/{sub}/resourcegroups/{rg}",
            get(get_group).put(put_group).delete(delete_group),
        )
        .route("/subscriptions/{sub}/resources", get(list_all))
        .route("/subscriptions/{sub}/resourcegroups/{rg}/resources", get(list_in_group))
        // SDK-style "list by type": GET .../providers/{ns}/{rtype}
        .route("/subscriptions/{sub}/resourcegroups/{rg}/providers/{ns}/{rtype}", get(list_type_in_group))
        .route("/subscriptions/{sub}/providers/{ns}/{rtype}", get(list_type_all))
        .route(
            "/subscriptions/{sub}/resourcegroups/{rg}/providers/{ns}/{rtype}/{name}",
            get(get_res).put(put_res).delete(delete_res),
        )
        .route("/subscriptions/{sub}/resourcegroups/{rg}/providers/{ns}/{rtype}/{name}/{action}", post(action))
        .route("/subscriptions/{sub}/resourcegroups/{rg}/providers/{ns}/{rtype}/{name}/logs", get(logs))
        .route(
            "/subscriptions/{sub}/resourcegroups/{rg}/providers/{ns}/{rtype}/{name}/data/{*rest}",
            axum::routing::any(data_plane),
        )
        .route("/cosmos-explorer/{rg}/{name}/{*rest}", axum::routing::any(cosmos_explorer))
        .layer(axum::middleware::from_fn(request_ids))
        .with_state(m)
}

/// ARM paths are case-insensitive: lower-case the fixed segments before routing.
pub fn normalize<B>(mut req: Request<B>) -> Request<B> {
    let uri = req.uri().clone();
    let path: Vec<String> = uri
        .path()
        .split('/')
        .enumerate()
        .map(|(i, s)| if i >= 10 { s.to_string() } else { match s.to_ascii_lowercase().as_str() {
            k @ ("subscriptions" | "resourcegroups" | "providers" | "listkeys" | "configure" | "start" | "stop" | "restart" | "logs") => {
                k.to_string()
            }
            _ => s.to_string(),
        } })
        .collect();
    let mut pq = path.join("/");
    if let Some(q) = uri.query() {
        pq.push('?');
        pq.push_str(q);
    }
    let mut parts = uri.into_parts();
    if let Ok(p) = pq.parse() {
        parts.path_and_query = Some(p);
        if let Ok(u) = axum::http::Uri::from_parts(parts) {
            *req.uri_mut() = u;
        }
    }
    req
}

fn check_sub(sub: &str) -> Result<(), ApiError> {
    if sub.eq_ignore_ascii_case(SUBSCRIPTION_ID) {
        Ok(())
    } else {
        Err(Error::NotFound(format!("subscription '{sub}'")).into())
    }
}

fn res_json(r: &Resource) -> Value {
    let mut props = r.properties.clone();
    // ARM clients (SDKs, Terraform) read these from properties.primaryEndpoints
    if r.rtype.eq_ignore_ascii_case("Microsoft.Storage/storageAccounts") {
        let ep: serde_json::Map<String, Value> = ["blob", "queue", "table"].iter()
            .filter_map(|k| props["ports"][*k].as_u64().map(|p| (k.to_string(), json!(format!("http://localhost:{p}/{}/", r.name)))))
            .collect();
        if !ep.is_empty() {
            props["primaryEndpoints"] = Value::Object(ep);
        }
    }
    if r.rtype.eq_ignore_ascii_case("Microsoft.KeyVault/vaults") {
        if let Some(p) = props["ports"]["main"].as_u64() {
            props["vaultUri"] = json!(format!("https://localhost:{p}/"));
        }
        props["tenantId"] = json!("00000000-0000-0000-0000-000000000000");
        props["sku"] = json!({"family": "A", "name": "standard"});
        props["enableSoftDelete"] = json!(true);
        props["accessPolicies"] = json!([]);
    }
    if r.rtype.eq_ignore_ascii_case("Microsoft.ContainerRegistry/registries") {
        props["provisioningState"] = json!("Succeeded");
        props["creationDate"] = json!(r.created.clone());
    }
    json!({
        "id": r.id, "name": r.name, "type": r.rtype, "location": r.location,
        "tags": r.tags, "properties": props,
    })
}
/// listKeys body. Storage returns the real ARM shape `keys: [{keyName, value, permissions}]`
/// (the web client converts it back); other services keep the portal's name->value map.
fn conn_json(storage: bool, c: portal_core::ConnectionInfo) -> Value {
    if !storage {
        return json!(c);
    }
    let keys: Vec<Value> = c.keys.iter().filter(|(k, _)| k.starts_with("key"))
        .map(|(k, v)| json!({"keyName": k, "value": v, "permissions": "FULL"})).collect();
    json!({"keys": keys, "endpoints": c.endpoints, "connection_strings": c.connection_strings})
}
fn group_json(g: &portal_core::ResourceGroup) -> Value {
    json!({
        "id": format!("/subscriptions/{SUBSCRIPTION_ID}/resourceGroups/{}", g.name),
        "name": g.name, "type": "Microsoft.Resources/resourceGroups", "location": g.location,
        "tags": g.tags, "properties": {"provisioningState": "Succeeded"},
    })
}

async fn health(State(m): State<S>) -> Json<Value> {
    let ok = m.docker.ping().await.is_ok();
    let arch = if ok { m.docker.arch().await.unwrap_or_default() } else { String::new() };
    let mem = if ok { m.docker.memory_mb().await.unwrap_or(0) } else { 0 };
    Json(json!({"status": "ok", "docker": ok, "dockerArch": arch, "dockerMemoryMb": mem, "version": env!("CARGO_PKG_VERSION")}))
}
async fn catalog(State(m): State<S>) -> Json<Value> {
    Json(json!({"value": m.catalog()}))
}
async fn traffic_list(State(m): State<S>) -> ApiResult<Json<Value>> {
    Ok(Json(json!({"value": m.chaos_list()?})))
}
async fn traffic_set(State(m): State<S>, Query(q): Query<HashMap<String, String>>, Json(p): Json<providers::chaos::Profile>) -> ApiResult<Json<Value>> {
    let id = q.get("id").ok_or_else(|| Error::Invalid("missing ?id=".into()))?;
    Ok(Json(m.chaos_set(id, p)?))
}
async fn operations(State(m): State<S>) -> ApiResult<Json<Value>> {
    Ok(Json(json!({"value": m.store.list_operations(100)?})))
}
async fn operation(State(m): State<S>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let op = m.store.get_operation(&id)?;
    Ok(Json(json!({"id": op.id, "name": op.id, "status": op.status, "error": if op.status=="Failed" {json!({"message": op.message})} else {Value::Null}})))
}
async fn events(State(m): State<S>) -> Sse<impl futures_util::Stream<Item = Result<SseEvent, Infallible>>> {
    let s = BroadcastStream::new(m.subscribe()).filter_map(|e| async move {
        let e = e.ok()?;
        Some(Ok(SseEvent::default().event(e.kind.clone()).data(serde_json::to_string(&e).ok()?)))
    });
    Sse::new(s).keep_alive(axum::response::sse::KeepAlive::default())
}

async fn list_subs() -> Json<Value> {
    Json(json!({"value": [sub_json()]}))
}
fn sub_json() -> Value {
    json!({"id": format!("/subscriptions/{SUBSCRIPTION_ID}"), "subscriptionId": SUBSCRIPTION_ID,
           "displayName": SUBSCRIPTION_NAME, "state": "Enabled"})
}
async fn get_sub(Path(sub): Path<String>) -> ApiResult<Json<Value>> {
    check_sub(&sub)?;
    Ok(Json(sub_json()))
}

async fn list_groups(State(m): State<S>, Path(sub): Path<String>) -> ApiResult<Json<Value>> {
    check_sub(&sub)?;
    Ok(Json(json!({"value": m.store.list_groups()?.iter().map(group_json).collect::<Vec<_>>()})))
}
async fn get_group(State(m): State<S>, method: axum::http::Method, Path((sub, rg)): Path<(String, String)>) -> ApiResult<Response> {
    check_sub(&sub)?;
    let g = m.store.get_group(&rg)?;
    // ARM's "check existence" is HEAD: 204 when present (404 comes from the error above)
    if method == axum::http::Method::HEAD {
        return Ok(StatusCode::NO_CONTENT.into_response());
    }
    Ok(Json(group_json(&g)).into_response())
}
async fn put_group(
    State(m): State<S>,
    Path((sub, rg)): Path<(String, String)>,
    body: Option<Json<Value>>,
) -> ApiResult<Response> {
    check_sub(&sub)?;
    let body = body.map(|b| b.0).unwrap_or(json!({}));
    let location = body.get("location").and_then(|v| v.as_str()).unwrap_or(portal_core::DEFAULT_LOCATION);
    let tags = body.get("tags").and_then(|t| serde_json::from_value(t.clone()).ok()).unwrap_or_default();
    let (g, created) = m.store.put_group(&rg, location, &tags)?;
    let code = if created { StatusCode::CREATED } else { StatusCode::OK };
    Ok((code, Json(group_json(&g))).into_response())
}
#[derive(Deserialize, Default)]
struct DelQ {
    #[serde(rename = "deleteData")]
    delete_data: Option<bool>,
}
async fn delete_group(
    State(m): State<S>,
    Path((sub, rg)): Path<(String, String)>,
    Query(q): Query<DelQ>,
) -> ApiResult<StatusCode> {
    check_sub(&sub)?;
    m.delete_group(&rg, q.delete_data.unwrap_or(true)).await?;
    Ok(StatusCode::OK)
}

async fn list_all(State(m): State<S>, Path(sub): Path<String>) -> ApiResult<Json<Value>> {
    check_sub(&sub)?;
    Ok(Json(json!({"value": m.store.list_resources(None)?.iter().map(res_json).collect::<Vec<_>>()})))
}
async fn list_in_group(State(m): State<S>, Path((sub, rg)): Path<(String, String)>) -> ApiResult<Json<Value>> {
    check_sub(&sub)?;
    m.store.get_group(&rg)?;
    Ok(Json(json!({"value": m.store.list_resources(Some(&rg))?.iter().map(res_json).collect::<Vec<_>>()})))
}

fn of_type(list: Vec<Resource>, ns: &str, rt: &str) -> Value {
    let t = format!("{ns}/{rt}").to_ascii_lowercase();
    json!({"value": list.iter().filter(|r| r.rtype.to_ascii_lowercase() == t).map(res_json).collect::<Vec<_>>()})
}
async fn list_type_in_group(State(m): State<S>, Path((sub, rg, ns, rt)): Path<(String, String, String, String)>) -> ApiResult<Json<Value>> {
    check_sub(&sub)?;
    m.store.get_group(&rg)?;
    Ok(Json(of_type(m.store.list_resources(Some(&rg))?, &ns, &rt)))
}
async fn list_type_all(State(m): State<S>, Path((sub, ns, rt)): Path<(String, String, String)>) -> ApiResult<Json<Value>> {
    check_sub(&sub)?;
    Ok(Json(of_type(m.store.list_resources(None)?, &ns, &rt)))
}

type ResPath = Path<(String, String, String, String, String)>;
fn rid(sub: &str, rg: &str, ns: &str, rtype: &str, name: &str) -> String {
    ids::resource_id(sub, rg, &format!("{ns}/{rtype}"), name)
}
async fn get_res(State(m): State<S>, method: axum::http::Method, Path((sub, rg, ns, rt, name)): ResPath) -> ApiResult<Response> {
    check_sub(&sub)?;
    let r = m.store.get_resource(&rid(&sub, &rg, &ns, &rt, &name))?;
    if method == axum::http::Method::HEAD {
        return Ok(StatusCode::NO_CONTENT.into_response());
    }
    Ok(Json(res_json(&r)).into_response())
}
async fn put_res(
    State(m): State<S>,
    Path((sub, rg, ns, rt, name)): ResPath,
    body: Option<Json<Value>>,
) -> ApiResult<Response> {
    check_sub(&sub)?;
    let body = body.map(|b| b.0).unwrap_or(json!({}));
    let (res, op) = m.put_resource(&sub, &rg, &format!("{ns}/{rt}"), &name, &body).await?;
    let mut resp = match &op {
        Some(_) => (StatusCode::CREATED, Json(res_json(&res))).into_response(),
        None => (StatusCode::OK, Json(res_json(&res))).into_response(),
    };
    if let Some(op) = op {
        if let Ok(v) = HeaderValue::from_str(&format!("/api/operations/{}", op.id)) {
            resp.headers_mut().insert("Azure-AsyncOperation", v);
        }
    }
    Ok(resp)
}
async fn delete_res(
    State(m): State<S>,
    Path((sub, rg, ns, rt, name)): ResPath,
    Query(q): Query<DelQ>,
) -> ApiResult<StatusCode> {
    check_sub(&sub)?;
    let id = rid(&sub, &rg, &ns, &rt, &name);
    if m.store.find_resource(&id)?.is_none() {
        return Ok(StatusCode::NO_CONTENT); // ARM: deleting a missing resource succeeds
    }
    m.delete_resource(&id, q.delete_data.unwrap_or(true)).await?;
    Ok(StatusCode::OK)
}
async fn action(
    State(m): State<S>,
    Path((sub, rg, ns, rt, name, action)): Path<(String, String, String, String, String, String)>,
    Query(q): Query<HashMap<String, String>>,
    raw: axum::body::Bytes,
) -> ApiResult<Response> {
    check_sub(&sub)?;
    // POST actions may carry an empty body with a JSON content-type; tolerate that
    let body: Option<Json<Value>> = serde_json::from_slice(&raw).ok().map(Json);
    let id = rid(&sub, &rg, &ns, &rt, &name);
    let is_storage = ns.eq_ignore_ascii_case("Microsoft.Storage");
    match action.to_ascii_lowercase().as_str() {
        "regeneratekey" => {
            // real ARM sends {"keyName":"key1"} in the body; the portal UI uses ?keyName=
            let which = body.as_ref().and_then(|b| b.0["keyName"].as_str().map(String::from))
                .or_else(|| q.get("keyName").cloned()).unwrap_or_else(|| "key1".into());
            m.regenerate_key(&id, &which).await?;
            Ok(Json(conn_json(is_storage, m.connection(&id)?)).into_response())
        }
        "configure" => {
            let r = m.reconfigure(&id, &body.map(|b| b.0).unwrap_or(json!({}))).await?;
            Ok(Json(res_json(&r)).into_response())
        }
        "listkeys" | "listconnectionstrings" => {
            let c = m.connection(&id)?;
            Ok(Json(conn_json(is_storage, c)).into_response())
        }
        "start" | "stop" | "restart" => {
            let r = m.set_power(&id, &action.to_ascii_lowercase()).await?;
            Ok(Json(res_json(&r)).into_response())
        }
        _ => Err(Error::Invalid(format!("unknown action '{action}'")).into()),
    }
}
async fn logs(
    State(m): State<S>,
    Path((sub, rg, ns, rt, name)): ResPath,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult<Response> {
    check_sub(&sub)?;
    let tail = q.get("tail").and_then(|t| t.parse().ok()).unwrap_or(200);
    let text = m.logs(&rid(&sub, &rg, &ns, &rt, &name), tail).await?;
    Ok(([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], text).into_response())
}

async fn data_plane(
    State(m): State<S>,
    Path((sub, rg, ns, rt, name, rest)): Path<(String, String, String, String, String, String)>,
    Query(query): Query<HashMap<String, String>>,
    req: Request,
) -> ApiResult<Response> {
    check_sub(&sub)?;
    let id = rid(&sub, &rg, &ns, &rt, &name);
    let method = req.method().to_string();
    let provider = m.provider(&format!("{ns}/{rt}"))?;
    if provider.needs_running(&method, &rest) {
        m.ensure_running(&id).await?;
    }
    let res = m.store.get_resource(&id)?;
    if res.state() != portal_core::ProvisioningState::Succeeded {
        return Err(Error::Conflict("resource is not ready".into()).into());
    }
    let content_type = req.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).map(String::from);
    let body = axum::body::to_bytes(req.into_body(), 256 * 1024 * 1024)
        .await
        .map_err(|e| Error::Invalid(e.to_string()))?
        .to_vec();
    let out = provider
        .data(&res, providers::DataRequest { method, path: rest, query, content_type, body })
        .await?;
    Ok((
        StatusCode::from_u16(out.status).unwrap_or(StatusCode::OK),
        [(header::CONTENT_TYPE, out.content_type)],
        out.body,
    )
        .into_response())
}

#[derive(Deserialize, Default)]
struct ExportReq {
    #[serde(default)]
    groups: Option<Vec<String>>,
    #[serde(default, rename = "includeSecrets")]
    include_secrets: bool,
    passphrase: Option<String>,
}
async fn env_export(State(m): State<S>, Json(q): Json<ExportReq>) -> ApiResult<Response> {
    let doc = m.export_environment(q.groups.as_deref(), q.include_secrets, q.passphrase.as_deref())?;
    Ok((
        [(header::CONTENT_DISPOSITION, "attachment; filename=\"environment.localazure.json\"")],
        Json(doc),
    )
        .into_response())
}
#[derive(Deserialize)]
struct ImportReq {
    environment: Value,
    passphrase: Option<String>,
    #[serde(default, rename = "dryRun")]
    dry_run: bool,
}
async fn env_import(State(m): State<S>, Json(q): Json<ImportReq>) -> ApiResult<Json<Value>> {
    if !q.dry_run {
        m.docker.ping().await.map_err(|_| Error::Docker("Docker is not available. Is Docker running?".into()))?;
    }
    let report = m.import_environment(&q.environment, q.passphrase.as_deref(), q.dry_run).await?;
    Ok(Json(json!({"items": report})))
}

/// ARM clients expect these headers on every response.
async fn request_ids(req: Request, next: axum::middleware::Next) -> Response {
    let id = uuid_like();
    let mut resp = next.run(req).await;
    if let Ok(v) = HeaderValue::from_str(&id) {
        resp.headers_mut().insert("x-ms-request-id", v.clone());
        resp.headers_mut().insert("x-ms-correlation-request-id", v);
    }
    resp
}
fn uuid_like() -> String {
    let b: [u8; 16] = std::array::from_fn(|_| rand_byte());
    format!("{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0],b[1],b[2],b[3],b[4],b[5],b[6],b[7],b[8],b[9],b[10],b[11],b[12],b[13],b[14],b[15])
}
fn rand_byte() -> u8 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static S: AtomicU64 = AtomicU64::new(0x9E3779B97F4A7C15);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    let mut x = S.fetch_add(t | 1, Ordering::Relaxed) ^ t;
    x ^= x << 13; x ^= x >> 7; x ^= x << 17;
    (x >> 24) as u8
}

const TENANT_ID: &str = "00000000-0000-0000-0000-0000000000a1";

async fn tenants() -> Json<Value> {
    Json(json!({"value": [{"id": format!("/tenants/{TENANT_ID}"), "tenantId": TENANT_ID, "displayName": "Local tenant"}]}))
}
fn provider_docs(m: &Manager) -> Vec<Value> {
    let mut by_ns: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for c in m.catalog() {
        if let Some((ns, t)) = c.resource_type.split_once('/') {
            by_ns.entry(ns.to_string()).or_default().push(t.to_string());
        }
    }
    by_ns.into_iter().map(|(ns, types)| json!({
        "id": format!("/subscriptions/{SUBSCRIPTION_ID}/providers/{ns}"), "namespace": ns, "registrationState": "Registered",
        "resourceTypes": types.iter().map(|t| json!({"resourceType": t, "locations": ["Local"], "apiVersions": ["2021-04-01", "2023-01-01"]})).collect::<Vec<_>>(),
    })).collect()
}
async fn list_providers(State(m): State<S>) -> Json<Value> {
    Json(json!({"value": provider_docs(&m)}))
}
async fn get_provider(State(m): State<S>, Path((sub, ns)): Path<(String, String)>) -> ApiResult<Json<Value>> {
    check_sub(&sub)?;
    provider_docs(&m).into_iter().find(|p| p["namespace"].as_str().map(|n| n.eq_ignore_ascii_case(&ns)).unwrap_or(false))
        .map(Json).ok_or_else(|| Error::NotFound(format!("resource provider '{ns}'")).into())
}
async fn register_provider(State(m): State<S>, Path((sub, ns)): Path<(String, String)>) -> ApiResult<Json<Value>> {
    get_provider(State(m), Path((sub, ns))).await
}
async fn metadata_endpoints(headers: axum::http::HeaderMap) -> Json<Value> {
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or("localhost:8080");
    let base = format!("http://{host}");
    Json(json!({
        "name": "LocalAzurePortal", "portal": base, "authentication": {"loginEndpoint": base, "audiences": [base], "tenant": TENANT_ID},
        "resourceManager": base, "suffixes": {"keyVaultDns": "localhost", "storage": "localhost"},
    }))
}
/// Fake OAuth token endpoint: the local portal does not authenticate, any client gets a bearer token.
async fn token(Path(_tenant): Path<String>) -> Json<Value> {
    Json(json!({"token_type": "Bearer", "expires_in": 86400, "ext_expires_in": 86400, "access_token": "local-azure-portal-token"}))
}

#[derive(Deserialize, Default)]
struct SamplesReq {
    #[serde(default, rename = "acceptEula")]
    accept_eula: bool,
}
async fn load_samples(State(m): State<S>, Json(q): Json<SamplesReq>) -> ApiResult<Json<Value>> {
    m.docker.ping().await.map_err(|_| Error::Docker("Docker is not available. Is Docker running?".into()))?;
    Ok(Json(json!({"items": m.load_samples(q.accept_eula).await?})))
}

/// Reverse proxy for the Cosmos emulator's own Data Explorer, so it can be shown inside the portal.
/// The explorer fails when its parent window is cross-origin, so it is served from the portal's origin;
/// `config.json` is rewritten so its `/proxy` data calls come back through this route too.
async fn cosmos_explorer(
    State(m): State<S>,
    Path((rg, name, rest)): Path<(String, String, String)>,
    req: Request,
) -> ApiResult<Response> {
    let id = rid(SUBSCRIPTION_ID, &rg, "Microsoft.DocumentDB", "databaseAccounts", &name);
    m.ensure_running(&id).await?;
    let res = m.store.get_resource(&id)?;
    let port = providers::port_prop(&res, "explorer").ok_or_else(|| Error::Conflict("explorer port unavailable".into()))?;
    let main = providers::port_prop(&res, "main").unwrap_or(8081);
    let base = format!("/cosmos-explorer/{}/{}", res.resource_group, res.name);
    if rest == "config.json" {
        let body = json!({"PROXY_PATH": format!("{base}/proxy"), "EMULATOR_ENDPOINT": format!("http://localhost:{main}"), "platform": "VNextEmulator"});
        return Ok(([(header::CONTENT_TYPE, "application/json"), (header::CACHE_CONTROL, "no-store")], body.to_string()).into_response());
    }
    let (host, hport) = providers::net::target(&res, "cosmos", port, port);
    let query = req.uri().query().map(|q| format!("?{q}")).unwrap_or_default();
    let url = format!("http://{host}:{hport}/{rest}{query}");
    let method = reqwest::Method::from_bytes(req.method().as_str().as_bytes()).map_err(|e| Error::Invalid(e.to_string()))?;
    let mut out = reqwest::Client::new().request(method, url);
    for (k, v) in req.headers() {
        let k = k.as_str();
        if !matches!(k, "host" | "content-length" | "connection" | "accept-encoding" | "origin" | "referer") {
            out = out.header(k, v.as_bytes());
        }
    }
    let body = axum::body::to_bytes(req.into_body(), 64 * 1024 * 1024).await.map_err(|e| Error::Invalid(e.to_string()))?;
    let resp = out.body(body.to_vec()).send().await.map_err(|e| Error::Provider(format!("explorer unreachable: {e}")))?;
    let mut builder = Response::builder().status(resp.status().as_u16());
    for (k, v) in resp.headers() {
        if matches!(k.as_str(), "content-type" | "cache-control" | "etag" | "x-ms-continuation") || k.as_str().starts_with("x-ms-") {
            builder = builder.header(k.as_str(), v.as_bytes());
        }
    }
    let bytes = resp.bytes().await.map_err(|e| Error::Provider(e.to_string()))?;
    builder.body(axum::body::Body::from(bytes)).map_err(|e| Error::Invalid(e.to_string()).into())
}
