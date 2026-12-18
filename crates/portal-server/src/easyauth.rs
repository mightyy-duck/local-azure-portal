//! App Service Authentication ("Easy Auth") for container web apps. The portal owns the app's public port
//! (`ports.main`) and proxies to the container (`ports.backend`). With auth enabled it implements the
//! `/.auth/*` endpoints against the simulated Entra and injects the `X-MS-CLIENT-PRINCIPAL*` headers.
use crate::entra::{self, TENANT_ID};
use axum::{
    body::Body,
    extract::{Request, State},
    http::{header, HeaderMap, HeaderName, HeaderValue, Method, StatusCode},
    response::{IntoResponse, Redirect, Response},
    Router,
};
use base64::{engine::general_purpose::STANDARD as B64STD, engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use providers::Manager;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use tokio::task::JoinHandle;

const COOKIE: &str = "AppServiceAuthSession";
type M = Arc<Manager>;

static LISTENERS: OnceLock<Mutex<HashMap<String, (u16, JoinHandle<()>)>>> = OnceLock::new();
static SESSIONS: OnceLock<Mutex<HashMap<String, Value>>> = OnceLock::new();
static PENDING: OnceLock<Mutex<HashMap<String, Value>>> = OnceLock::new();
fn listeners() -> &'static Mutex<HashMap<String, (u16, JoinHandle<()>)>> { LISTENERS.get_or_init(Default::default) }
fn sessions() -> &'static Mutex<HashMap<String, Value>> { SESSIONS.get_or_init(Default::default) }
fn pending() -> &'static Mutex<HashMap<String, Value>> { PENDING.get_or_init(Default::default) }

#[derive(Clone)]
struct Ctx {
    m: M,
    id: String,
    http: reqwest::Client,
}

/// Where the portal's own (Entra) endpoints are reachable by the browser and by this process.
fn public_base() -> String {
    std::env::var("PORTAL_PUBLIC_URL").unwrap_or_else(|_| format!("http://{}", std::env::var("PORTAL_ADDR").unwrap_or_else(|_| "127.0.0.1:8080".into())))
}
fn internal_base() -> String {
    format!("http://{}", std::env::var("PORTAL_ADDR").unwrap_or_else(|_| "127.0.0.1:8080".into()))
}
fn public_host() -> String {
    public_base().trim_start_matches("http://").trim_start_matches("https://").to_string()
}

fn rand_id() -> String {
    use rand_core::RngCore;
    let mut b = [0u8; 24];
    rand_core::OsRng.fill_bytes(&mut b);
    B64.encode(b)
}

/// Make the set of listeners match the web apps in the store (create/remove/port changes) and keep each
/// auth-enabled app's callback URL registered. Idempotent; call after changes and periodically.
pub fn reconcile(m: &M) {
    let Ok(all) = m.store.list_resources(None) else { return };
    let mut want: HashMap<String, u16> = HashMap::new();
    for r in all.iter().filter(|r| r.rtype.eq_ignore_ascii_case("Microsoft.Web/sites") && r.properties["kind"] == "webapp"
        // in Docker the container is published directly unless Easy Auth is on (then the proxy owns a published port)
        && (!providers::net::in_docker() || r.properties["authSettings"]["enabled"] == json!(true))) {
        if r.properties["provisioningState"] == "Failed" || r.properties["provisioningState"] == "Deleting" {
            continue;
        }
        if let Some(p) = r.properties["ports"]["main"].as_u64() {
            want.insert(r.id.to_lowercase(), p as u16);
        }
        let a = &r.properties["authSettings"];
        if a["enabled"] == json!(true) && a["autoRegister"] != json!(false) {
            if let (Some(cid), Some(p)) = (a["clientId"].as_str(), r.properties["ports"]["main"].as_u64()) {
                ensure_redirect(m, cid, &format!("http://localhost:{p}/.auth/login/aad/callback"));
            }
        }
    }
    let mut l = listeners().lock().unwrap();
    l.retain(|id, (port, h)| {
        let keep = want.get(id) == Some(port) && !h.is_finished();
        if !keep { h.abort(); }
        keep
    });
    for (id, port) in want {
        if l.contains_key(&id) { continue; }
        let ctx = Ctx { m: m.clone(), id: id.clone(), http: reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).timeout(std::time::Duration::from_secs(120)).build().unwrap() };
        let app = Router::new().fallback(handle).with_state(ctx);
        let h = tokio::spawn(async move {
            let bind_host = if providers::net::in_docker() { "0.0.0.0" } else { "127.0.0.1" };
            match tokio::net::TcpListener::bind((bind_host, port)).await {
                Ok(lis) => { let _ = axum::serve(lis, app).await; }
                Err(e) => tracing::warn!("web app proxy cannot bind port {port}: {e}"),
            }
        });
        l.insert(id, (port, h));
    }
}

/// Run `reconcile` every few seconds (started from main).
pub fn spawn(m: M) {
    tokio::spawn(async move {
        loop {
            reconcile(&m);
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        }
    });
}

fn ensure_redirect(m: &M, client_id: &str, uri: &str) {
    if let Some(a) = entra::find_app(&m.store, client_id) {
        let mut r: Vec<String> = a["redirectUris"].as_array().map(|r| r.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
        if !r.iter().any(|x| x == uri) {
            r.push(uri.into());
            let mut all = entra::apps(&m.store);
            if let Some(x) = all.iter_mut().find(|x| x["appId"] == a["appId"]) {
                x["redirectUris"] = json!(r);
            }
            let _ = m.store.set_setting("entra.apps", &Value::Array(all).to_string());
        }
    }
}

fn cookie(h: &HeaderMap, name: &str) -> Option<String> {
    h.get(header::COOKIE)?.to_str().ok()?.split(';').filter_map(|c| c.trim().split_once('=')).find(|(k, _)| *k == name).map(|(_, v)| v.to_string())
}

fn text(status: StatusCode, body: &str) -> Response {
    (status, body.to_string()).into_response()
}

async fn handle(State(c): State<Ctx>, req: Request) -> Response {
    let Ok(res) = c.m.store.get_resource(&c.id) else { return text(StatusCode::NOT_FOUND, "web app not found") };
    let auth = res.properties["authSettings"].clone();
    let enabled = auth["enabled"] == json!(true);
    let port = res.properties["ports"]["main"].as_u64().unwrap_or(0);
    let path = req.uri().path().to_string();
    if enabled && path.starts_with("/.auth/") {
        return auth_endpoint(&c, &res, &auth, port, req).await;
    }
    // resolve the caller (session cookie, or a bearer token for API calls)
    let mut principal: Option<Value> = None;
    if enabled {
        if let Some(s) = cookie(req.headers(), COOKIE).and_then(|sid| sessions().lock().unwrap().get(&sid).cloned()) {
            principal = Some(s);
        } else if let Some(t) = req.headers().get(header::AUTHORIZATION).and_then(|h| h.to_str().ok()).and_then(|h| h.strip_prefix("Bearer ")) {
            if let Some(cl) = entra::verify_jwt(entra::keys(&c.m.store), t) {
                let cid = auth["clientId"].as_str().unwrap_or_default();
                let aud_ok = cl["aud"].as_str().is_some_and(|a| a.eq_ignore_ascii_case(cid) || auth["allowedAudiences"].as_array().is_some_and(|l| l.iter().any(|x| x.as_str() == Some(a))));
                if aud_ok {
                    principal = Some(json!({"id_token": t, "access_token": t, "claims": cl, "expires_on": cl["exp"]}));
                }
            }
        }
        if principal.is_none() && auth["requireAuthentication"] != json!(false) && auth["unauthenticatedAction"] != json!("AllowAnonymous") {
            return match auth["unauthenticatedAction"].as_str().unwrap_or("RedirectToLoginPage") {
                "Return401" => text(StatusCode::UNAUTHORIZED, "You do not have permission to view this directory or page."),
                "Return403" => text(StatusCode::FORBIDDEN, "You do not have permission to view this directory or page."),
                _ => {
                    let back = req.uri().path_and_query().map(|p| p.as_str()).unwrap_or("/");
                    Redirect::to(&format!("/.auth/login/aad?post_login_redirect_uri={}", urlencoding::encode(back))).into_response()
                }
            };
        }
    }
    forward(&c, &res, principal, req).await
}

async fn forward(c: &Ctx, res: &portal_core::Resource, principal: Option<Value>, req: Request) -> Response {
    let _ = c.m.ensure_running(&res.id).await; // start on demand
    let backend = providers::port_prop(res, "backend").or(providers::port_prop(res, "main")).unwrap_or(80);
    let app_port = res.properties["appPort"].as_u64().unwrap_or(80) as u16;
    let (host, port) = providers::net::target(res, "main", backend, app_port);
    let pq = req.uri().path_and_query().map(|p| p.as_str().to_string()).unwrap_or("/".into());
    let (parts, body) = req.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, 64 * 1024 * 1024).await else { return text(StatusCode::PAYLOAD_TOO_LARGE, "request too large") };
    let mut rb = c.http.request(parts.method.clone(), format!("http://{host}:{port}{pq}"));
    for (k, v) in parts.headers.iter() {
        let n = k.as_str();
        // never trust client supplied principal headers; hop-by-hop headers are not forwarded
        if n.starts_with("x-ms-client-principal") || n.starts_with("x-ms-token-") || matches!(n, "host" | "connection" | "content-length" | "transfer-encoding") {
            continue;
        }
        rb = rb.header(k, v);
    }
    if let Some(h) = parts.headers.get(header::HOST) {
        rb = rb.header("x-forwarded-host", h);
    }
    if let Some(p) = &principal {
        let claims = &p["claims"];
        let list: Vec<Value> = claims.as_object().map(|o| o.iter().flat_map(|(k, v)| match v {
            Value::Array(a) => a.iter().map(|x| json!({"typ": k, "val": x.as_str().map(String::from).unwrap_or_else(|| x.to_string())})).collect::<Vec<_>>(),
            Value::String(s) => vec![json!({"typ": k, "val": s})],
            other => vec![json!({"typ": k, "val": other.to_string()})],
        }).collect()).unwrap_or_default();
        let principal_json = json!({"auth_typ": "aad", "claims": list, "name_typ": "name", "role_typ": "roles"});
        rb = rb
            .header("x-ms-client-principal", B64STD.encode(principal_json.to_string()))
            .header("x-ms-client-principal-id", claims["oid"].as_str().unwrap_or_default())
            .header("x-ms-client-principal-name", claims["preferred_username"].as_str().unwrap_or_default())
            .header("x-ms-client-principal-idp", "aad")
            .header("x-ms-token-aad-id-token", p["id_token"].as_str().unwrap_or_default())
            .header("x-ms-token-aad-access-token", p["access_token"].as_str().unwrap_or_default())
            .header("x-ms-token-aad-expires-on", claims["exp"].to_string());
        if let Some(r) = p["refresh_token"].as_str() {
            rb = rb.header("x-ms-token-aad-refresh-token", r);
        }
    }
    match rb.body(bytes).send().await {
        Ok(r) => {
            let mut out = Response::builder().status(r.status());
            for (k, v) in r.headers() {
                if !matches!(k.as_str(), "connection" | "transfer-encoding" | "content-length") {
                    out = out.header(k, v);
                }
            }
            let b = r.bytes().await.unwrap_or_default();
            out.body(Body::from(b)).unwrap()
        }
        Err(e) => text(StatusCode::BAD_GATEWAY, &format!("The web app is not reachable: {e}")),
    }
}

async fn auth_endpoint(c: &Ctx, res: &portal_core::Resource, auth: &Value, port: u64, req: Request) -> Response {
    let q: HashMap<String, String> = req.uri().query().map(|q| url_pairs(q)).unwrap_or_default();
    let path = req.uri().path().to_string();
    let client_id = auth["clientId"].as_str().unwrap_or_default().to_string();
    let callback = format!("http://localhost:{port}/.auth/login/aad/callback");
    let safe_back = |s: Option<&String>| s.filter(|s| s.starts_with('/') && !s.starts_with("//")).cloned().unwrap_or_else(|| "/".into());
    match (req.method().clone(), path.as_str()) {
        (Method::GET, "/.auth/login/aad") | (Method::GET, "/.auth/login/aad/") => {
            let state = rand_id();
            let verifier = rand_id() + &rand_id();
            pending().lock().unwrap().insert(state.clone(), json!({"verifier": verifier, "back": safe_back(q.get("post_login_redirect_uri")), "app": res.id}));
            let challenge = B64.encode(Sha256::digest(verifier.as_bytes()));
            let nonce = rand_id();
            let url = format!(
                "{}/{TENANT_ID}/oauth2/v2.0/authorize?client_id={}&response_type=code&redirect_uri={}&scope={}&state={}&nonce={}&code_challenge={challenge}&code_challenge_method=S256",
                public_base(), urlencoding::encode(&client_id), urlencoding::encode(&callback), urlencoding::encode("openid profile email offline_access"), state, nonce);
            Redirect::to(&url).into_response()
        }
        (Method::GET, "/.auth/login/aad/callback") => {
            let (Some(code), Some(state)) = (q.get("code"), q.get("state")) else {
                return text(StatusCode::BAD_REQUEST, &format!("Login failed: {} {}", q.get("error").cloned().unwrap_or_default(), q.get("error_description").cloned().unwrap_or_default()));
            };
            let Some(p) = pending().lock().unwrap().remove(state) else { return text(StatusCode::BAD_REQUEST, "Login failed: unknown or expired state") };
            if p["app"] != json!(res.id) {
                return text(StatusCode::BAD_REQUEST, "Login failed: state belongs to another app");
            }
            let mut form = vec![("grant_type", "authorization_code".to_string()), ("client_id", client_id.clone()), ("code", code.clone()), ("redirect_uri", callback.clone()),
                ("code_verifier", p["verifier"].as_str().unwrap_or_default().to_string())];
            if let Some(s) = res.secret_str("authClientSecret") {
                form.push(("client_secret", s.to_string()));
            }
            let r = c.http.post(format!("{}/{TENANT_ID}/oauth2/v2.0/token", internal_base())).header(header::HOST, public_host()).form(&form).send().await;
            let Ok(r) = r else { return text(StatusCode::BAD_GATEWAY, "Login failed: cannot reach the identity provider") };
            let ok = r.status().is_success();
            let t: Value = r.json().await.unwrap_or(json!({}));
            if !ok {
                return text(StatusCode::UNAUTHORIZED, &format!("Login failed: {}", t["error_description"].as_str().unwrap_or("token request failed")));
            }
            let Some(claims) = t["id_token"].as_str().and_then(|i| entra::verify_jwt(entra::keys(&c.m.store), i)) else { return text(StatusCode::UNAUTHORIZED, "Login failed: invalid id_token") };
            let sid = rand_id() + &rand_id();
            sessions().lock().unwrap().insert(sid.clone(), json!({"id_token": t["id_token"], "access_token": t["access_token"], "refresh_token": t["refresh_token"], "claims": claims, "expires_on": claims["exp"], "app": res.id}));
            let mut resp = Redirect::to(p["back"].as_str().unwrap_or("/")).into_response();
            resp.headers_mut().append(header::SET_COOKIE, HeaderValue::from_str(&format!("{COOKIE}={sid}; Path=/; HttpOnly; SameSite=Lax")).unwrap());
            resp
        }
        (Method::GET, "/.auth/me") => {
            let s = cookie(req.headers(), COOKIE).and_then(|sid| sessions().lock().unwrap().get(&sid).cloned());
            match s {
                None => axum::Json(json!([])).into_response(),
                Some(s) => {
                    let cl: Vec<Value> = s["claims"].as_object().map(|o| o.iter().flat_map(|(k, v)| match v {
                        Value::Array(a) => a.iter().map(|x| json!({"typ": k, "val": x})).collect::<Vec<_>>(),
                        other => vec![json!({"typ": k, "val": other})],
                    }).collect()).unwrap_or_default();
                    axum::Json(json!([{"access_token": s["access_token"], "expires_on": s["expires_on"], "id_token": s["id_token"], "provider_name": "aad",
                        "user_claims": cl, "user_id": s["claims"]["preferred_username"], "refresh_token": s["refresh_token"]}])).into_response()
                }
            }
        }
        (Method::GET, "/.auth/refresh") => {
            let Some(sid) = cookie(req.headers(), COOKIE) else { return text(StatusCode::UNAUTHORIZED, "no session") };
            let Some(s) = sessions().lock().unwrap().get(&sid).cloned() else { return text(StatusCode::UNAUTHORIZED, "no session") };
            let Some(rt) = s["refresh_token"].as_str() else { return text(StatusCode::BAD_REQUEST, "no refresh token") };
            let mut form = vec![("grant_type", "refresh_token".to_string()), ("client_id", client_id), ("refresh_token", rt.to_string())];
            if let Some(sec) = res.secret_str("authClientSecret") {
                form.push(("client_secret", sec.to_string()));
            }
            let r = c.http.post(format!("{}/{TENANT_ID}/oauth2/v2.0/token", internal_base())).header(header::HOST, public_host()).form(&form).send().await;
            match r {
                Ok(r) if r.status().is_success() => {
                    let t: Value = r.json().await.unwrap_or(json!({}));
                    let mut s2 = s.clone();
                    s2["access_token"] = t["access_token"].clone();
                    if let Some(cl) = t["access_token"].as_str().and_then(|a| entra::verify_jwt(entra::keys(&c.m.store), a)) { s2["expires_on"] = cl["exp"].clone(); }
                    sessions().lock().unwrap().insert(sid, s2);
                    text(StatusCode::OK, "Refreshed")
                }
                _ => text(StatusCode::UNAUTHORIZED, "refresh failed"),
            }
        }
        (Method::GET, "/.auth/logout") => {
            if let Some(sid) = cookie(req.headers(), COOKIE) {
                sessions().lock().unwrap().remove(&sid);
            }
            let back = safe_back(q.get("post_logout_redirect_uri"));
            let mut resp = Redirect::to(&format!("{}/{TENANT_ID}/oauth2/v2.0/logout?post_logout_redirect_uri={}", public_base(), urlencoding::encode(&format!("http://localhost:{port}{back}")))).into_response();
            resp.headers_mut().append(header::SET_COOKIE, HeaderValue::from_str(&format!("{COOKIE}=; Path=/; Max-Age=0; HttpOnly")).unwrap());
            resp
        }
        _ => text(StatusCode::NOT_FOUND, "Not Found"),
    }
}

fn url_pairs(q: &str) -> HashMap<String, String> {
    q.split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (urlencoding::decode(k).unwrap_or_default().into_owned(), urlencoding::decode(&v.replace('+', " ")).unwrap_or_default().into_owned())).collect()
}

#[allow(dead_code)]
fn _unused(_: HeaderName) {}
