//! Simulated Entra ID: discovery, JWKS, authorize/login, PKCE code flow, client credentials, refresh. No Docker needed.
mod common;
use axum::{body::Body, http::Request};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use common::*;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tower::ServiceExt;

const T: &str = portal_server::entra::TENANT_ID;

async fn send(a: &App, method: &str, uri: &str, ctype: &str, body: String) -> (u16, axum::http::HeaderMap, String) {
    let req = Request::builder().method(method).uri(uri).header("content-type", ctype).header("host", "localhost:8080").body(Body::from(body)).unwrap();
    let resp = a.svc.clone().oneshot(portal_server::arm::normalize(req)).await.unwrap();
    let (p, b) = resp.into_parts();
    (p.status.as_u16(), p.headers, String::from_utf8_lossy(&b.collect().await.unwrap().to_bytes()).to_string())
}
fn form(pairs: &[(&str, &str)]) -> String {
    pairs.iter().map(|(k, v)| format!("{k}={}", urlencoding::encode(v))).collect::<Vec<_>>().join("&")
}
fn claims(jwt: &str) -> Value {
    serde_json::from_slice(&B64.decode(jwt.split('.').nth(1).unwrap()).unwrap()).unwrap()
}

#[tokio::test]
async fn entra_flows() {
    let a = app();
    let ru = "http://localhost:3000/cb";
    let (code, _, v) = a.call("POST", "/api/entra/apps", Some(json!({"displayName": "My Web", "redirectUris": [ru]}))).await;
    assert_eq!(code, 201, "{v}");
    let cid = v["appId"].as_str().unwrap().to_string();
    let (code, _, _) = a.call("POST", "/api/entra/apps", Some(json!({"displayName": "bad", "redirectUris": ["http://evil.example/cb"]}))).await;
    assert_eq!(code, 400);
    let (_, _, s) = a.call("POST", &format!("/api/entra/apps/{cid}/secrets"), None).await;
    let secret = s["value"].as_str().unwrap().to_string();
    // listing never exposes secret values
    let (_, _, l) = a.call("GET", "/api/entra/apps", None).await;
    assert!(l[0]["secrets"][0].get("value").is_none(), "{l}");
    a.call("PUT", &format!("/api/entra/apps/{cid}"), Some(json!({"appRoles": [{"id": "r1", "value": "Task.Read"}]}))).await;

    // discovery + jwks
    let (code, _, v) = a.call("GET", &format!("/{T}/v2.0/.well-known/openid-configuration"), None).await;
    assert_eq!(code, 200);
    assert!(v["issuer"].as_str().unwrap().ends_with(&format!("/{T}/v2.0")) && v["jwks_uri"].is_string() && v["authorization_endpoint"].is_string(), "{v}");
    let (_, _, jwks) = a.call("GET", &format!("/{T}/discovery/v2.0/keys"), None).await;
    assert_eq!(jwks["keys"][0]["alg"], "RS256");
    assert!(jwks["keys"][0]["n"].as_str().unwrap().len() > 300);

    // authorize: unknown client / bad redirect give an AADSTS error page, valid shows the user picker
    let q = |cid: &str, ru: &str| format!("/{T}/oauth2/v2.0/authorize?client_id={cid}&redirect_uri={}&response_type=code&scope=openid%20profile%20offline_access&state=xyz", urlencoding::encode(ru));
    let (_, _, h) = send(&a, "GET", &q("nope", ru), "text/plain", String::new()).await;
    assert!(h.contains("AADSTS700016"), "{h}");
    let (_, _, h) = send(&a, "GET", &q(&cid, "http://localhost:9/other"), "text/plain", String::new()).await;
    assert!(h.contains("AADSTS50011"), "{h}");
    let (code, _, h) = send(&a, "GET", &q(&cid, ru), "text/plain", String::new()).await;
    assert!(code == 200 && h.contains("alice@local.onmicrosoft.com"), "{h}");

    // login with PKCE
    let verifier = "v".repeat(50);
    let challenge = B64.encode(Sha256::digest(verifier.as_bytes()));
    let login = |oid: &str| form(&[("client_id", &cid), ("redirect_uri", ru), ("response_type", "code"), ("scope", "openid profile offline_access api://x/Task.Read"),
        ("state", "xyz"), ("nonce", "n-1"), ("code_challenge", &challenge), ("code_challenge_method", "S256"), ("oid", oid)]);
    let (code, hd, _) = send(&a, "POST", &format!("/{T}/oauth2/v2.0/authorize/login"), "application/x-www-form-urlencoded", login("11111111-1111-1111-1111-111111111112")).await;
    assert!(code == 303 || code == 307 || code == 302, "{code}");
    let loc = hd.get("location").unwrap().to_str().unwrap().to_string();
    assert!(loc.starts_with(&format!("{ru}?code=")) && loc.ends_with("&state=xyz"), "{loc}");
    let code_v = loc.split("code=").nth(1).unwrap().split('&').next().unwrap().to_string();
    let code_v = urlencoding::decode(&code_v).unwrap().into_owned();

    let tok = |extra: &[(&str, &str)]| {
        let mut p = vec![("client_id", cid.as_str()), ("redirect_uri", ru)];
        p.extend_from_slice(extra);
        form(&p)
    };
    // wrong verifier is rejected (and burns the code), right one works on a fresh code
    let (code, _, b) = send(&a, "POST", &format!("/{T}/oauth2/v2.0/token"), "application/x-www-form-urlencoded", tok(&[("grant_type", "authorization_code"), ("code", &code_v), ("code_verifier", "wrong")])).await;
    assert_eq!(code, 400, "{b}");
    assert!(b.contains("AADSTS501481"), "{b}");
    let (_, hd, _) = send(&a, "POST", &format!("/{T}/oauth2/v2.0/authorize/login"), "application/x-www-form-urlencoded", login("11111111-1111-1111-1111-111111111112")).await;
    let loc = hd.get("location").unwrap().to_str().unwrap().to_string();
    let code_v = urlencoding::decode(loc.split("code=").nth(1).unwrap().split('&').next().unwrap()).unwrap().into_owned();
    let (code, _, b) = send(&a, "POST", &format!("/{T}/oauth2/v2.0/token"), "application/x-www-form-urlencoded", tok(&[("grant_type", "authorization_code"), ("code", &code_v), ("code_verifier", &verifier)])).await;
    assert_eq!(code, 200, "{b}");
    let t: Value = serde_json::from_str(&b).unwrap();
    let keys = portal_server::entra::keys(&a.manager.store);
    let id = portal_server::entra::verify_jwt(keys, t["id_token"].as_str().unwrap()).expect("id_token signature");
    assert_eq!((id["aud"].as_str().unwrap(), id["tid"].as_str().unwrap(), id["nonce"].as_str().unwrap(), id["ver"].as_str().unwrap()), (cid.as_str(), T, "n-1", "2.0"));
    assert_eq!(id["preferred_username"], "alice@local.onmicrosoft.com");
    assert_eq!(id["roles"], json!(["User"]));
    let at = portal_server::entra::verify_jwt(keys, t["access_token"].as_str().unwrap()).expect("access_token signature");
    assert_eq!(at["scp"], "Task.Read", "{at}");
    assert_eq!(at["azp"], cid.as_str());
    assert_eq!(t["token_type"], "Bearer");
    // header carries kid matching the JWKS
    let hdr: Value = serde_json::from_slice(&B64.decode(t["id_token"].as_str().unwrap().split('.').next().unwrap()).unwrap()).unwrap();
    assert_eq!(hdr["kid"], jwks["keys"][0]["kid"]);
    // tampered token fails verification
    let bad = format!("{}x", t["access_token"].as_str().unwrap());
    assert!(portal_server::entra::verify_jwt(keys, &bad).is_none());
    // userinfo
    let (code, _, b) = {
        let req = Request::builder().method("GET").uri("/oidc/userinfo").header("authorization", format!("Bearer {}", t["access_token"].as_str().unwrap())).body(Body::empty()).unwrap();
        let r = a.svc.clone().oneshot(req).await.unwrap();
        let (p, bd) = r.into_parts();
        (p.status.as_u16(), p.headers, String::from_utf8_lossy(&bd.collect().await.unwrap().to_bytes()).to_string())
    };
    assert_eq!(code, 200, "{b}");
    // refresh
    let (code, _, b) = send(&a, "POST", &format!("/{T}/oauth2/v2.0/token"), "application/x-www-form-urlencoded", tok(&[("grant_type", "refresh_token"), ("refresh_token", t["refresh_token"].as_str().unwrap())])).await;
    assert_eq!(code, 200, "{b}");

    // client credentials: bad secret rejected, good secret gets app roles; unknown client is lenient (ARM tooling)
    let scope = format!("api://{cid}/.default");
    let cc = |secret: &str| form(&[("grant_type", "client_credentials"), ("client_id", &cid), ("client_secret", secret), ("scope", &scope)]);
    let (code, _, b) = send(&a, "POST", &format!("/{T}/oauth2/v2.0/token"), "application/x-www-form-urlencoded", cc("wrong")).await;
    assert_eq!(code, 401, "{b}");
    assert!(b.contains("AADSTS7000215"));
    let (code, _, b) = send(&a, "POST", &format!("/{T}/oauth2/v2.0/token"), "application/x-www-form-urlencoded", cc(&secret)).await;
    assert_eq!(code, 200, "{b}");
    let app_tok = claims(serde_json::from_str::<Value>(&b).unwrap()["access_token"].as_str().unwrap());
    assert_eq!((app_tok["aud"].as_str().unwrap(), app_tok["roles"].clone()), (cid.as_str(), json!(["Task.Read"])));
    let (code, _, b) = send(&a, "POST", &format!("/{T}/oauth2/token"), "application/x-www-form-urlencoded", form(&[("grant_type", "client_credentials"), ("client_id", "az-cli"), ("client_secret", "x"), ("resource", "https://management.azure.com/")])).await;
    assert_eq!(code, 200, "{b}");
    assert_eq!(claims(serde_json::from_str::<Value>(&b).unwrap()["access_token"].as_str().unwrap())["aud"], "https://management.azure.com");
}

#[tokio::test]
async fn entra_app_lifecycle() {
    let a = app();
    let (_, _, v) = a.call("POST", "/api/entra/apps", Some(json!({"displayName": "Lifecycle", "redirectUris": []}))).await;
    let cid = v["appId"].as_str().unwrap().to_string();
    assert_eq!((v["state"].as_str(), v["deletedDateTime"].is_null()), (Some("Activated"), true));
    // SPA + public client redirect URIs are valid redirect targets
    let (code, _, v) = a.call("PUT", &format!("/api/entra/apps/{cid}"), Some(json!({"spaRedirectUris": ["http://localhost:4200/"], "publicClientRedirectUris": ["myapp://auth"]}))).await;
    assert_eq!(code, 200, "{v}");
    let authz = |ru: &str| format!("/{T}/oauth2/v2.0/authorize?client_id={cid}&redirect_uri={}&response_type=code&scope=openid", urlencoding::encode(ru));
    for ru in ["http://localhost:4200/", "myapp://auth"] {
        let (_, _, h) = send(&a, "GET", &authz(ru), "text/plain", String::new()).await;
        assert!(h.contains("alice@local.onmicrosoft.com"), "{ru}: {h}");
    }
    // secrets carry a description and a chosen lifetime
    let (code, _, s) = a.call("POST", &format!("/api/entra/apps/{cid}/secrets"), Some(json!({"description": "ci", "months": 6}))).await;
    assert_eq!(code, 201, "{s}");
    let life = s["expires"].as_i64().unwrap() - s["created"].as_i64().unwrap();
    assert_eq!((s["description"].as_str(), life), (Some("ci"), 6 * 2_592_000));
    // deactivated apps cannot sign in or get tokens; activating restores them
    a.call("POST", &format!("/api/entra/apps/{cid}/deactivate"), None).await;
    let (_, _, h) = send(&a, "GET", &authz("http://localhost:4200/"), "text/plain", String::new()).await;
    assert!(h.contains("AADSTS7000112"), "{h}");
    let (code, _, b) = send(&a, "POST", &format!("/{T}/oauth2/v2.0/token"), "application/x-www-form-urlencoded", form(&[("grant_type", "client_credentials"), ("client_id", &cid), ("client_secret", s["value"].as_str().unwrap()), ("scope", "https://graph.microsoft.com/.default")])).await;
    assert_eq!(code, 401, "{b}");
    a.call("POST", &format!("/api/entra/apps/{cid}/activate"), None).await;
    let (_, _, h) = send(&a, "GET", &authz("http://localhost:4200/"), "text/plain", String::new()).await;
    assert!(h.contains("alice@"), "{h}");
    // soft delete -> Deleted applications -> restore; the client id stops working while deleted
    let (code, _, _) = send(&a, "DELETE", &format!("/api/entra/apps/{cid}"), "application/json", String::new()).await;
    assert_eq!(code, 204);
    let (_, _, active) = a.call("GET", "/api/entra/apps", None).await;
    let (_, _, deleted) = a.call("GET", "/api/entra/apps?deleted=true", None).await;
    assert!(!active.to_string().contains(&cid) && deleted.to_string().contains(&cid));
    let (_, _, h) = send(&a, "GET", &authz("http://localhost:4200/"), "text/plain", String::new()).await;
    assert!(h.contains("AADSTS700016"), "{h}");
    a.call("POST", &format!("/api/entra/apps/{cid}/restore"), None).await;
    let (_, _, active) = a.call("GET", "/api/entra/apps", None).await;
    assert!(active.to_string().contains(&cid));
    let (code, _, _) = send(&a, "DELETE", &format!("/api/entra/apps/{cid}?permanent=true"), "application/json", String::new()).await;
    assert_eq!(code, 204);
}
