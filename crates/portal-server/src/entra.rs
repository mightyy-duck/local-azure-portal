//! Simulated Microsoft Entra ID (v2.0 endpoints): OIDC discovery, JWKS, authorize (pick-a-user login page),
//! token (authorization_code + PKCE, client_credentials, refresh_token), userinfo, logout, plus app
//! registration + local user management used by the portal UI and Easy Auth.
//! NOT a security boundary: it only issues real-shaped RS256 tokens/claims for local development.
use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
    Form, Json, Router,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use portal_core::Store;
use providers::Manager;
use rsa::{
    pkcs1v15::{SigningKey, VerifyingKey},
    pkcs8::{DecodePrivateKey, EncodePrivateKey, LineEnding},
    signature::{SignatureEncoding, Signer, Verifier},
    traits::PublicKeyParts,
    RsaPrivateKey,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

pub const TENANT_ID: &str = "00000000-0000-0000-0000-0000000000a1";
const GRAPH_APP: &str = "00000003-0000-0000-c000-000000000000";
type S = Arc<Manager>;

// ---------- signing key + JWT ----------
pub struct Keys {
    pub key: RsaPrivateKey,
    pub kid: String,
}

static KEYS: OnceLock<Keys> = OnceLock::new();
static CODES: OnceLock<Mutex<HashMap<String, Value>>> = OnceLock::new();
static REFRESH: OnceLock<Mutex<HashMap<String, Value>>> = OnceLock::new();

fn mem(c: &'static OnceLock<Mutex<HashMap<String, Value>>>) -> &'static Mutex<HashMap<String, Value>> {
    c.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Load the persisted signing key, or create it once (kept in the settings table).
pub fn keys(store: &Store) -> &'static Keys {
    KEYS.get_or_init(|| {
        let key = store.get_setting("entra.key").ok().flatten()
            .and_then(|pem| RsaPrivateKey::from_pkcs8_pem(&pem).ok())
            .unwrap_or_else(|| {
                let k = RsaPrivateKey::new(&mut rand_core::OsRng, 2048).expect("rsa key");
                if let Ok(pem) = k.to_pkcs8_pem(LineEnding::LF) {
                    let _ = store.set_setting("entra.key", pem.as_str());
                }
                k
            });
        let n = key.n().to_bytes_be();
        let kid = B64.encode(&Sha256::digest(&n)[..12]);
        Keys { key, kid }
    })
}

pub fn sign_jwt(k: &Keys, claims: &Value) -> String {
    let header = json!({"typ": "JWT", "alg": "RS256", "kid": k.kid});
    let input = format!("{}.{}", B64.encode(header.to_string()), B64.encode(claims.to_string()));
    let sig = SigningKey::<Sha256>::new(k.key.clone()).sign(input.as_bytes());
    format!("{input}.{}", B64.encode(sig.to_bytes()))
}

/// Verify signature + exp; returns the claims.
pub fn verify_jwt(k: &Keys, token: &str) -> Option<Value> {
    let mut p = token.split('.');
    let (h, c, s) = (p.next()?, p.next()?, p.next()?);
    let sig = rsa::pkcs1v15::Signature::try_from(B64.decode(s).ok()?.as_slice()).ok()?;
    VerifyingKey::<Sha256>::new(k.key.to_public_key()).verify(format!("{h}.{c}").as_bytes(), &sig).ok()?;
    let claims: Value = serde_json::from_slice(&B64.decode(c).ok()?).ok()?;
    (claims["exp"].as_i64()? > now()).then_some(claims)
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn rand_token(n: usize) -> String {
    use rand_core::RngCore;
    let mut b = vec![0u8; n];
    rand_core::OsRng.fill_bytes(&mut b);
    B64.encode(b)
}
fn guid() -> String {
    uuid::Uuid::new_v4().to_string()
}

// ---------- apps + users (persisted as JSON settings) ----------
fn load(store: &Store, k: &str) -> Vec<Value> {
    store.get_setting(k).ok().flatten().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}
fn save(store: &Store, k: &str, v: &[Value]) {
    let _ = store.set_setting(k, &Value::Array(v.to_vec()).to_string());
}
pub fn users(store: &Store) -> Vec<Value> {
    let u = load(store, "entra.users");
    if !u.is_empty() {
        return u;
    }
    let seed = vec![
        json!({"oid": "11111111-1111-1111-1111-111111111111", "upn": "admin@local.onmicrosoft.com", "name": "Local Admin", "groups": ["22222222-2222-2222-2222-222222222222"], "roles": ["Admin"]}),
        json!({"oid": "11111111-1111-1111-1111-111111111112", "upn": "alice@local.onmicrosoft.com", "name": "Alice Developer", "groups": ["22222222-2222-2222-2222-222222222223"], "roles": ["User"]}),
        json!({"oid": "11111111-1111-1111-1111-111111111113", "upn": "bob@local.onmicrosoft.com", "name": "Bob Reader", "groups": [], "roles": ["Reader"]}),
    ];
    save(store, "entra.users", &seed);
    seed
}
pub fn apps(store: &Store) -> Vec<Value> {
    load(store, "entra.apps")
}
pub fn find_app(store: &Store, client_id: &str) -> Option<Value> {
    apps(store).into_iter().find(|a| a["deletedDateTime"].is_null() && a["appId"].as_str().is_some_and(|i| i.eq_ignore_ascii_case(client_id)))
}
/// Redirect URIs of every platform (web, single-page app, public client).
fn redirect_ok(app: &Value, uri: &str) -> bool {
    ["redirectUris", "spaRedirectUris", "publicClientRedirectUris"].iter().any(|k| app[*k].as_array().is_some_and(|r| r.iter().any(|x| x.as_str() == Some(uri))))
}
fn deactivated(app: &Value) -> bool {
    app["state"] == "Deactivated"
}

fn public_app(a: &Value) -> Value {
    let mut a = a.clone();
    if let Some(s) = a["secrets"].as_array_mut() {
        for x in s.iter_mut() {
            if let Some(o) = x.as_object_mut() {
                o.remove("value");
            }
        }
    }
    a
}

// ---------- claims ----------
fn issuer(headers: &HeaderMap) -> String {
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or("localhost:8080");
    format!("http://{host}/{TENANT_ID}/v2.0")
}

fn user_claims(user: &Value) -> serde_json::Map<String, Value> {
    let mut m = serde_json::Map::new();
    m.insert("oid".into(), user["oid"].clone());
    m.insert("name".into(), user["name"].clone());
    m.insert("preferred_username".into(), user["upn"].clone());
    m.insert("email".into(), user["upn"].clone());
    m
}

fn pairwise_sub(client: &str, oid: &str) -> String {
    B64.encode(&Sha256::digest(format!("{client}:{oid}"))[..16])
}

/// (audience, resource app) for a requested scope list.
fn resolve_audience(store: &Store, scope: &str, default_client: &str) -> (String, Option<Value>) {
    for s in scope.split_whitespace() {
        if matches!(s, "openid" | "profile" | "email" | "offline_access") {
            continue;
        }
        let resource = s.rsplit_once('/').map(|(r, _)| r).unwrap_or(s);
        if let Some(a) = apps(store).into_iter().find(|a| {
            a["identifierUris"].as_array().is_some_and(|u| u.iter().any(|x| x.as_str() == Some(resource)))
                || a["appId"].as_str().is_some_and(|i| i.eq_ignore_ascii_case(resource))
        }) {
            return (a["appId"].as_str().unwrap_or_default().to_string(), Some(a));
        }
        if resource.contains("graph.microsoft.com") {
            return (GRAPH_APP.into(), None);
        }
        return (resource.to_string(), None);
    }
    (GRAPH_APP.into(), find_app(store, default_client).filter(|_| false))
}

pub struct Issued {
    pub access_token: String,
    pub id_token: Option<String>,
}

#[allow(clippy::too_many_arguments)]
fn issue(store: &Store, iss: &str, client_id: &str, user: Option<&Value>, scope: &str, nonce: Option<&str>) -> Issued {
    let k = keys(store);
    let t = now();
    let base = json!({"iss": iss, "iat": t, "nbf": t, "exp": t + 3599, "tid": TENANT_ID, "ver": "2.0"});
    let (aud, resource) = resolve_audience(store, scope, client_id);
    let mut at = base.as_object().cloned().unwrap();
    at.insert("aud".into(), json!(aud));
    at.insert("azp".into(), json!(client_id));
    at.insert("azpacr".into(), json!("1"));
    at.insert("uti".into(), json!(rand_token(12)));
    at.insert("rh".into(), json!(rand_token(18)));
    let scopes: Vec<&str> = scope.split_whitespace().filter(|s| !matches!(*s, "openid" | "profile" | "email" | "offline_access")).map(|s| s.rsplit('/').next().unwrap_or(s)).collect();
    match user {
        Some(u) => {
            at.extend(user_claims(u));
            at.insert("sub".into(), json!(pairwise_sub(client_id, u["oid"].as_str().unwrap_or_default())));
            at.insert("scp".into(), json!(if scopes.is_empty() || scopes == [".default"] { "user_impersonation".to_string() } else { scopes.join(" ") }));
            if u["roles"].as_array().is_some_and(|r| !r.is_empty()) {
                at.insert("roles".into(), u["roles"].clone());
            }
            if u["groups"].as_array().is_some_and(|g| !g.is_empty()) {
                at.insert("groups".into(), u["groups"].clone());
            }
        }
        None => {
            // app-only token: full grant (local), every app role of the resource
            at.insert("oid".into(), json!(pairwise_sub("sp", client_id)));
            at.insert("sub".into(), json!(pairwise_sub("sp", client_id)));
            at.insert("idtyp".into(), json!("app"));
            let roles: Vec<Value> = resource.as_ref().and_then(|r| r["appRoles"].as_array()).map(|r| r.iter().filter_map(|x| x.get("value").cloned()).collect()).unwrap_or_default();
            if !roles.is_empty() {
                at.insert("roles".into(), Value::Array(roles));
            }
        }
    }
    let access_token = sign_jwt(k, &Value::Object(at));
    let id_token = (user.is_some() && scope.split_whitespace().any(|s| s == "openid")).then(|| {
        let u = user.unwrap();
        let mut it = base.as_object().cloned().unwrap();
        it.insert("aud".into(), json!(client_id));
        it.extend(user_claims(u));
        it.insert("sub".into(), json!(pairwise_sub(client_id, u["oid"].as_str().unwrap_or_default())));
        if let Some(n) = nonce.filter(|n| !n.is_empty()) {
            it.insert("nonce".into(), json!(n));
        }
        if u["roles"].as_array().is_some_and(|r| !r.is_empty()) {
            it.insert("roles".into(), u["roles"].clone());
        }
        if u["groups"].as_array().is_some_and(|g| !g.is_empty()) {
            it.insert("groups".into(), u["groups"].clone());
        }
        sign_jwt(k, &Value::Object(it))
    });
    Issued { access_token, id_token }
}

// ---------- router ----------
pub fn router() -> Router<S> {
    Router::new()
        .route("/{tenant}/v2.0/.well-known/openid-configuration", get(discovery))
        .route("/{tenant}/.well-known/openid-configuration", get(discovery))
        .route("/discovery/v2.0/keys", get(jwks))
        .route("/{tenant}/discovery/v2.0/keys", get(jwks))
        .route("/{tenant}/oauth2/v2.0/authorize", get(authorize))
        .route("/{tenant}/oauth2/v2.0/authorize/login", post(login))
        .route("/{tenant}/oauth2/v2.0/token", post(token))
        .route("/{tenant}/oauth2/token", post(token))
        .route("/{tenant}/oauth2/v2.0/logout", get(logout))
        .route("/oidc/userinfo", get(userinfo))
        // portal management API (used by the App registrations page)
        .route("/api/entra/info", get(info))
        .route("/api/entra/apps", get(list_apps).post(create_app))
        .route("/api/entra/apps/{id}", axum::routing::put(update_app).delete(delete_app))
        .route("/api/entra/apps/{id}/restore", post(restore_app))
        .route("/api/entra/apps/{id}/{action}", post(set_state))
        .route("/api/entra/apps/{id}/secrets", post(add_secret))
        .route("/api/entra/apps/{id}/secrets/{sid}", axum::routing::delete(delete_secret))
        .route("/api/entra/users", get(list_users).put(put_users))
}

fn err(status: StatusCode, code: &str, desc: &str) -> Response {
    (status, Json(json!({"error": code, "error_description": desc, "error_codes": [], "timestamp": now()}))).into_response()
}

async fn discovery(State(_m): State<S>, headers: HeaderMap) -> Json<Value> {
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or("localhost:8080");
    let b = format!("http://{host}/{TENANT_ID}");
    Json(json!({
        "token_endpoint": format!("{b}/oauth2/v2.0/token"),
        "token_endpoint_auth_methods_supported": ["client_secret_post", "private_key_jwt", "client_secret_basic"],
        "jwks_uri": format!("http://{host}/{TENANT_ID}/discovery/v2.0/keys"),
        "response_modes_supported": ["query", "fragment", "form_post"],
        "subject_types_supported": ["pairwise"],
        "id_token_signing_alg_values_supported": ["RS256"],
        "response_types_supported": ["code", "id_token", "code id_token", "id_token token"],
        "scopes_supported": ["openid", "profile", "email", "offline_access"],
        "issuer": issuer(&headers),
        "request_uri_parameter_supported": false,
        "userinfo_endpoint": format!("http://{host}/oidc/userinfo"),
        "authorization_endpoint": format!("{b}/oauth2/v2.0/authorize"),
        "device_authorization_endpoint": format!("{b}/oauth2/v2.0/devicecode"),
        "http_logout_supported": true,
        "frontchannel_logout_supported": true,
        "end_session_endpoint": format!("{b}/oauth2/v2.0/logout"),
        "claims_supported": ["sub", "iss", "aud", "exp", "iat", "nbf", "name", "preferred_username", "email", "oid", "tid", "ver", "roles", "groups", "nonce"],
        "tenant_region_scope": "LOCAL",
        "cloud_instance_name": "localhost",
        "cloud_graph_host_name": "graph.localhost",
        "msgraph_host": "graph.localhost",
    }))
}

async fn jwks(State(m): State<S>) -> Json<Value> {
    let k = keys(&m.store);
    let p = k.key.to_public_key();
    Json(json!({"keys": [{
        "kty": "RSA", "use": "sig", "kid": k.kid, "x5t": k.kid, "alg": "RS256",
        "n": B64.encode(p.n().to_bytes_be()), "e": B64.encode(p.e().to_bytes_be()),
    }]}))
}

fn html_page(title: &str, body: &str) -> Html<String> {
    Html(format!("<!doctype html><meta charset=utf-8><title>{title}</title><style>body{{font-family:Segoe UI,system-ui,sans-serif;max-width:440px;margin:60px auto;padding:0 16px}}button{{display:block;width:100%;text-align:left;padding:10px 12px;margin:6px 0;border:1px solid #ccc;border-radius:4px;background:#fff;cursor:pointer;font-size:14px}}button:hover{{background:#f0f6ff}}small{{color:#666}}</style>{body}"))
}
fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

async fn authorize(State(m): State<S>, Path(_t): Path<String>, Query(q): Query<HashMap<String, String>>) -> Response {
    let g = |k: &str| q.get(k).cloned().unwrap_or_default();
    let Some(app) = find_app(&m.store, &g("client_id")) else {
        return html_page("Sign in error", &format!("<h3>AADSTS700016: Application with identifier '{}' was not found in the directory.</h3><small>Create it under App registrations in the portal.</small>", esc(&g("client_id")))).into_response();
    };
    if deactivated(&app) {
        return html_page("Sign in error", "<h3>AADSTS7000112: Application is disabled.</h3>").into_response();
    }
    let ru = g("redirect_uri");
    if !redirect_ok(&app, &ru) {
        return html_page("Sign in error", &format!("<h3>AADSTS50011: The redirect URI '{}' does not match the redirect URIs configured for the application.</h3>", esc(&ru))).into_response();
    }
    let rt = g("response_type");
    if !rt.split_whitespace().all(|t| matches!(t, "code" | "id_token" | "token")) || rt.is_empty() {
        return redirect_error(&ru, &g("state"), "unsupported_response_type", "unsupported response_type", false);
    }
    let allowed: Vec<String> = users(&m.store).iter().filter(|u| app["assignedUsers"].as_array().map_or(true, |a| a.is_empty() || a.iter().any(|x| x == &u["oid"]))).map(|u| format!(
        "<button name=oid value=\"{}\">{}<br><small>{}</small></button>", esc(u["oid"].as_str().unwrap_or("")), esc(u["name"].as_str().unwrap_or("")), esc(u["upn"].as_str().unwrap_or("")))).collect();
    let hidden: String = q.iter().map(|(k, v)| format!("<input type=hidden name=\"{}\" value=\"{}\">", esc(k), esc(v))).collect();
    html_page("Sign in", &format!(
        "<h2>Sign in</h2><p>to continue to <b>{}</b></p><form method=post action=\"/{TENANT_ID}/oauth2/v2.0/authorize/login\">{hidden}{}</form><small>Local Azure Portal simulated Entra ID. Pick a user; no password.</small>",
        esc(app["displayName"].as_str().unwrap_or("app")), allowed.join(""))).into_response()
}

fn redirect_error(ru: &str, state: &str, code: &str, desc: &str, fragment: bool) -> Response {
    let sep = if fragment { '#' } else if ru.contains('?') { '&' } else { '?' };
    Redirect::to(&format!("{ru}{sep}error={code}&error_description={}&state={}", urlencoding::encode(desc), urlencoding::encode(state))).into_response()
}

async fn login(State(m): State<S>, headers: HeaderMap, Form(f): Form<HashMap<String, String>>) -> Response {
    let g = |k: &str| f.get(k).cloned().unwrap_or_default();
    let Some(app) = find_app(&m.store, &g("client_id")) else { return err(StatusCode::BAD_REQUEST, "invalid_client", "AADSTS700016: unknown application") };
    if deactivated(&app) {
        return err(StatusCode::BAD_REQUEST, "invalid_client", "AADSTS7000112: Application is disabled.");
    }
    let ru = g("redirect_uri");
    if !redirect_ok(&app, &ru) {
        return err(StatusCode::BAD_REQUEST, "invalid_request", "AADSTS50011: redirect URI mismatch");
    }
    let Some(user) = users(&m.store).into_iter().find(|u| u["oid"].as_str() == Some(&g("oid"))) else { return err(StatusCode::BAD_REQUEST, "invalid_request", "unknown user") };
    let scope = if g("scope").is_empty() { "openid profile".to_string() } else { g("scope") };
    let rt = g("response_type");
    let mode = if g("response_mode").is_empty() { if rt == "code" { "query".to_string() } else { "fragment".to_string() } } else { g("response_mode") };
    let mut out: Vec<(String, String)> = vec![];
    if rt.split_whitespace().any(|t| t == "code") {
        let code = rand_token(32);
        mem(&CODES).lock().unwrap().insert(code.clone(), json!({
            "client_id": g("client_id"), "redirect_uri": ru, "scope": scope, "user": user, "nonce": g("nonce"),
            "challenge": g("code_challenge"), "method": g("code_challenge_method"), "exp": now() + 600, "iss": issuer(&headers),
        }));
        out.push(("code".into(), code));
    }
    if rt.split_whitespace().any(|t| t == "id_token" || t == "token") {
        let iss = issue(&m.store, &issuer(&headers), &g("client_id"), Some(&user), &scope, Some(&g("nonce")));
        if rt.split_whitespace().any(|t| t == "id_token") {
            out.push(("id_token".into(), iss.id_token.unwrap_or_default()));
        }
        if rt.split_whitespace().any(|t| t == "token") {
            out.push(("access_token".into(), iss.access_token));
            out.push(("token_type".into(), "Bearer".into()));
            out.push(("expires_in".into(), "3599".into()));
        }
    }
    if !g("state").is_empty() {
        out.push(("state".into(), g("state")));
    }
    let qs = out.iter().map(|(k, v)| format!("{k}={}", urlencoding::encode(v))).collect::<Vec<_>>().join("&");
    match mode.as_str() {
        "form_post" => {
            let inputs: String = out.iter().map(|(k, v)| format!("<input type=hidden name=\"{}\" value=\"{}\">", esc(k), esc(v))).collect();
            html_page("Working", &format!("<form method=post action=\"{}\" id=f>{inputs}</form><script>f.submit()</script>", esc(&ru))).into_response()
        }
        "fragment" => Redirect::to(&format!("{ru}#{qs}")).into_response(),
        _ => Redirect::to(&format!("{ru}{}{qs}", if ru.contains('?') { '&' } else { '?' })).into_response(),
    }
}

fn client_credentials(headers: &HeaderMap, f: &HashMap<String, String>) -> (String, Option<String>) {
    if let Some(b) = headers.get(header::AUTHORIZATION).and_then(|h| h.to_str().ok()).and_then(|h| h.strip_prefix("Basic ")) {
        if let Some((id, sec)) = base64::engine::general_purpose::STANDARD.decode(b).ok().and_then(|d| String::from_utf8(d).ok()).and_then(|s| s.split_once(':').map(|(a, b)| (urlencoding::decode(a).map(|c| c.into_owned()).unwrap_or_default(), urlencoding::decode(b).map(|c| c.into_owned()).unwrap_or_default()))) {
            return (id, Some(sec));
        }
    }
    (f.get("client_id").cloned().unwrap_or_default(), f.get("client_secret").cloned())
}

/// Lenient body parsing: form-encoded (real clients), or empty/other (old local tooling) which then behaves
/// like an anonymous client_credentials request.
async fn token(State(m): State<S>, headers: HeaderMap, Path(_t): Path<String>, body: axum::body::Bytes) -> Response {
    let f: HashMap<String, String> = String::from_utf8_lossy(&body).split('&').filter_map(|p| p.split_once('='))
        .map(|(k, v)| (urlencoding::decode(&k.replace('+', " ")).unwrap_or_default().into_owned(), urlencoding::decode(&v.replace('+', " ")).unwrap_or_default().into_owned())).collect();
    let g = |k: &str| f.get(k).cloned().unwrap_or_default();
    let (client_id, secret) = client_credentials(&headers, &f);
    let app = find_app(&m.store, &client_id);
    if app.as_ref().is_some_and(deactivated) {
        return err(StatusCode::UNAUTHORIZED, "invalid_client", "AADSTS7000112: Application is disabled.");
    }
    let secret_ok = |app: &Value| -> bool {
        let secrets = app["secrets"].as_array().cloned().unwrap_or_default();
        secret.as_ref().is_some_and(|s| secrets.iter().any(|x| x["value"].as_str() == Some(s.as_str()) && x["expires"].as_i64().map_or(true, |e| e > now())))
    };
    let iss = issuer(&headers);
    let body = |i: Issued, scope: &str, refresh: Option<String>| {
        let mut v = json!({"token_type": "Bearer", "scope": scope, "expires_in": 3599, "ext_expires_in": 3599, "access_token": i.access_token});
        if let Some(id) = i.id_token { v["id_token"] = json!(id); }
        if let Some(r) = refresh { v["refresh_token"] = json!(r); }
        Json(v).into_response()
    };
    match if f.contains_key("grant_type") { g("grant_type") } else { "client_credentials".to_string() }.as_str() {
        "client_credentials" => {
            // registered apps must present a valid secret; unknown clients (az CLI / SDK / Terraform pointed at the
            // local cloud) are accepted so ARM tooling works without setup ("full access first").
            if let Some(a) = &app {
                if !secret_ok(a) {
                    return err(StatusCode::UNAUTHORIZED, "invalid_client", "AADSTS7000215: Invalid client secret provided.");
                }
            }
            let scope = if g("scope").is_empty() { g("resource") } else { g("scope") };
            let scope = if scope.is_empty() { "https://management.azure.com/.default".to_string() } else { scope };
            body(issue(&m.store, &iss, &client_id, None, &scope, None), &scope, None)
        }
        "authorization_code" => {
            let Some(c) = mem(&CODES).lock().unwrap().remove(&g("code")) else { return err(StatusCode::BAD_REQUEST, "invalid_grant", "AADSTS70000: authorization code is invalid or already redeemed") };
            if c["exp"].as_i64().unwrap_or(0) < now() || c["client_id"].as_str().map(str::to_lowercase) != Some(client_id.to_lowercase()) || c["redirect_uri"] != json!(g("redirect_uri")) {
                return err(StatusCode::BAD_REQUEST, "invalid_grant", "AADSTS70000: code expired or redirect_uri/client mismatch");
            }
            let challenge = c["challenge"].as_str().unwrap_or("");
            if !challenge.is_empty() {
                let v = g("code_verifier");
                let ok = if c["method"] == "plain" { v == challenge } else { B64.encode(Sha256::digest(v.as_bytes())) == challenge };
                if !ok {
                    return err(StatusCode::BAD_REQUEST, "invalid_grant", "AADSTS501481: The Code_Verifier does not match the code_challenge supplied in the authorization request for PKCE.");
                }
            } else if app.as_ref().is_some_and(|a| a["secrets"].as_array().is_some_and(|s| !s.is_empty())) && !secret_ok(app.as_ref().unwrap()) {
                return err(StatusCode::UNAUTHORIZED, "invalid_client", "AADSTS7000215: Invalid client secret provided.");
            }
            let scope = c["scope"].as_str().unwrap_or_default().to_string();
            let user = c["user"].clone();
            let refresh = scope.split_whitespace().any(|s| s == "offline_access").then(|| {
                let r = rand_token(48);
                mem(&REFRESH).lock().unwrap().insert(r.clone(), json!({"client_id": client_id, "scope": scope, "user": user, "iss": iss}));
                r
            });
            body(issue(&m.store, &iss, &client_id, Some(&user), &scope, c["nonce"].as_str()), &scope, refresh)
        }
        "refresh_token" => {
            let Some(r) = mem(&REFRESH).lock().unwrap().get(&g("refresh_token")).cloned() else { return err(StatusCode::BAD_REQUEST, "invalid_grant", "AADSTS70000: refresh token is invalid") };
            if r["client_id"].as_str().map(str::to_lowercase) != Some(client_id.to_lowercase()) {
                return err(StatusCode::BAD_REQUEST, "invalid_grant", "AADSTS70000: refresh token was issued to another client");
            }
            let scope = r["scope"].as_str().unwrap_or_default().to_string();
            body(issue(&m.store, &iss, &client_id, Some(&r["user"]), &scope, None), &scope, Some(g("refresh_token")))
        }
        other => err(StatusCode::BAD_REQUEST, "unsupported_grant_type", &format!("AADSTS70003: grant_type '{other}' is not supported by the local Entra")),
    }
}

async fn logout(Query(q): Query<HashMap<String, String>>) -> Response {
    match q.get("post_logout_redirect_uri").filter(|u| !u.is_empty()) {
        Some(u) => Redirect::to(u).into_response(),
        None => html_page("Signed out", "<h2>You signed out of your account</h2><p>It's safe to close this window.</p>").into_response(),
    }
}

async fn userinfo(State(m): State<S>, headers: HeaderMap) -> Response {
    let tok = headers.get(header::AUTHORIZATION).and_then(|h| h.to_str().ok()).and_then(|h| h.strip_prefix("Bearer ")).unwrap_or_default();
    match verify_jwt(keys(&m.store), tok) {
        Some(c) => Json(json!({"sub": c["sub"], "name": c["name"], "email": c["email"], "picture": null})).into_response(),
        None => err(StatusCode::UNAUTHORIZED, "invalid_token", "InvalidAuthenticationToken"),
    }
}

// ---------- management API ----------
async fn info(headers: HeaderMap) -> Json<Value> {
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or("localhost:8080");
    Json(json!({"tenantId": TENANT_ID, "authority": format!("http://{host}/{TENANT_ID}"), "issuer": issuer(&headers),
        "openidConfiguration": format!("http://{host}/{TENANT_ID}/v2.0/.well-known/openid-configuration")}))
}
async fn list_apps(State(m): State<S>, Query(q): Query<HashMap<String, String>>) -> Json<Value> {
    let deleted = q.get("deleted").is_some_and(|v| v == "true");
    Json(Value::Array(apps(&m.store).iter().filter(|a| a["deletedDateTime"].is_null() != deleted).map(public_app).collect()))
}
#[derive(Deserialize)]
struct AppBody {
    #[serde(rename = "displayName")]
    display_name: Option<String>,
    #[serde(rename = "redirectUris")]
    redirect_uris: Option<Vec<String>>,
    #[serde(rename = "spaRedirectUris")]
    spa_redirect_uris: Option<Vec<String>>,
    #[serde(rename = "publicClientRedirectUris")]
    public_client_redirect_uris: Option<Vec<String>>,
    #[serde(rename = "identifierUris")]
    identifier_uris: Option<Vec<String>>,
    #[serde(rename = "appRoles")]
    app_roles: Option<Vec<Value>>,
    scopes: Option<Vec<String>>,
    #[serde(rename = "assignedUsers")]
    assigned_users: Option<Vec<String>>,
    #[serde(rename = "signInAudience")]
    sign_in_audience: Option<String>,
}
fn valid_redirects(r: &[String]) -> bool {
    r.iter().all(|u| u.starts_with("https://") || u.starts_with("http://localhost") || u.starts_with("http://127.0.0.1") || (u.contains("://") && !u.starts_with("http://")))
}
pub fn new_app(store: &Store, name: &str, redirects: Vec<String>) -> Value {
    let app_id = guid();
    let a = json!({"appId": app_id, "id": guid(), "displayName": name, "redirectUris": redirects, "spaRedirectUris": [], "publicClientRedirectUris": [],
        "secrets": [], "identifierUris": [format!("api://{app_id}")], "appRoles": [], "scopes": ["user_impersonation"], "assignedUsers": [],
        "signInAudience": "AzureADMyOrg", "state": "Activated", "deletedDateTime": null, "createdDateTime": now()});
    let mut all = apps(store);
    all.push(a.clone());
    save(store, "entra.apps", &all);
    a
}
async fn create_app(State(m): State<S>, Json(b): Json<AppBody>) -> Response {
    let name = b.display_name.unwrap_or_default();
    if name.trim().is_empty() {
        return err(StatusCode::BAD_REQUEST, "invalid_request", "displayName is required");
    }
    let r = b.redirect_uris.unwrap_or_default();
    if !valid_redirects(&r) {
        return err(StatusCode::BAD_REQUEST, "invalid_request", "redirect URIs must be https, localhost, or a custom scheme");
    }
    (StatusCode::CREATED, Json(new_app(&m.store, name.trim(), r))).into_response()
}
fn edit(store: &Store, id: &str, f: impl FnOnce(&mut Value) -> Option<Response>) -> Response {
    let mut all = apps(store);
    let Some(a) = all.iter_mut().find(|a| a["appId"].as_str() == Some(id) || a["id"].as_str() == Some(id)) else { return err(StatusCode::NOT_FOUND, "not_found", "application not found") };
    if let Some(r) = f(a) {
        return r;
    }
    let out = public_app(a);
    save(store, "entra.apps", &all);
    Json(out).into_response()
}
async fn update_app(State(m): State<S>, Path(id): Path<String>, Json(b): Json<AppBody>) -> Response {
    for r in [&b.redirect_uris, &b.spa_redirect_uris, &b.public_client_redirect_uris].into_iter().flatten() {
        if !valid_redirects(r) {
            return err(StatusCode::BAD_REQUEST, "invalid_request", "redirect URIs must be https, localhost, or a custom scheme");
        }
    }
    edit(&m.store, &id, |a| {
        if let Some(n) = b.display_name { a["displayName"] = json!(n); }
        if let Some(r) = b.redirect_uris { a["redirectUris"] = json!(r); }
        if let Some(r) = b.spa_redirect_uris { a["spaRedirectUris"] = json!(r); }
        if let Some(r) = b.public_client_redirect_uris { a["publicClientRedirectUris"] = json!(r); }
        if let Some(r) = b.identifier_uris { a["identifierUris"] = json!(r); }
        if let Some(r) = b.app_roles { a["appRoles"] = json!(r); }
        if let Some(s) = b.scopes { a["scopes"] = json!(s); }
        if let Some(u) = b.assigned_users { a["assignedUsers"] = json!(u); }
        if let Some(x) = b.sign_in_audience { a["signInAudience"] = json!(x); }
        None
    })
}
/// Soft delete (moves to "Deleted applications", restorable); `?permanent=true` removes it for good.
async fn delete_app(State(m): State<S>, Path(id): Path<String>, Query(q): Query<HashMap<String, String>>) -> Response {
    if q.get("permanent").is_some_and(|v| v == "true") {
        let mut all = apps(&m.store);
        let n = all.len();
        all.retain(|a| a["appId"].as_str() != Some(&id) && a["id"].as_str() != Some(&id));
        save(&m.store, "entra.apps", &all);
        return if all.len() == n { err(StatusCode::NOT_FOUND, "not_found", "application not found") } else { StatusCode::NO_CONTENT.into_response() };
    }
    let r = edit(&m.store, &id, |a| { a["deletedDateTime"] = json!(now()); None });
    if r.status() == StatusCode::OK { StatusCode::NO_CONTENT.into_response() } else { r }
}
async fn restore_app(State(m): State<S>, Path(id): Path<String>) -> Response {
    edit(&m.store, &id, |a| { a["deletedDateTime"] = Value::Null; None })
}
async fn set_state(State(m): State<S>, Path((id, st)): Path<(String, String)>) -> Response {
    let state = match st.as_str() { "activate" => "Activated", "deactivate" => "Deactivated", _ => return err(StatusCode::NOT_FOUND, "not_found", "unknown action") };
    edit(&m.store, &id, |a| { a["state"] = json!(state); None })
}
#[derive(Deserialize, Default)]
struct SecretBody {
    description: Option<String>,
    months: Option<i64>,
}
async fn add_secret(State(m): State<S>, Path(id): Path<String>, body: axum::body::Bytes) -> Response {
    let b: SecretBody = serde_json::from_slice(&body).unwrap_or_default(); // empty body = defaults
    let value = rand_token(24).replace(['-', '_'], "x");
    let sid = guid();
    let months = b.months.filter(|m| (1..=24).contains(m)).unwrap_or(24);
    let mut resp = None;
    let r = edit(&m.store, &id, |a| {
        let s = json!({"keyId": sid, "description": b.description.unwrap_or_default(), "hint": &value[..3], "value": value, "created": now(), "expires": now() + months * 2_592_000});
        a["secrets"].as_array_mut().map(|v| v.push(s.clone()));
        resp = Some(s);
        None
    });
    if r.status() != StatusCode::OK { return r; }
    (StatusCode::CREATED, Json(resp.unwrap())).into_response() // the secret value is only shown now
}
async fn delete_secret(State(m): State<S>, Path((id, sid)): Path<(String, String)>) -> Response {
    edit(&m.store, &id, |a| { a["secrets"].as_array_mut().map(|v| v.retain(|s| s["keyId"].as_str() != Some(&sid))); None })
}
async fn list_users(State(m): State<S>) -> Json<Value> {
    Json(Value::Array(users(&m.store)))
}
async fn put_users(State(m): State<S>, Json(u): Json<Vec<Value>>) -> Response {
    if u.iter().any(|x| x["upn"].as_str().is_none_or(str::is_empty) || x["name"].as_str().is_none_or(str::is_empty)) {
        return err(StatusCode::BAD_REQUEST, "invalid_request", "each user needs upn and name");
    }
    let u: Vec<Value> = u.into_iter().map(|mut x| { if x["oid"].as_str().is_none_or(str::is_empty) { x["oid"] = json!(guid()); } x }).collect();
    save(&m.store, "entra.users", &u);
    Json(Value::Array(u)).into_response()
}
