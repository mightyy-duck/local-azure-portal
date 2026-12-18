//! Needs Docker. Web app behind Easy Auth against the simulated Entra: login redirect, callback, principal headers,
//! /.auth/me, bearer tokens, 401 mode, logout. Run: cargo test -p portal-server --test easyauth_e2e
mod common;
use common::*;
use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn docker(args: &[&str]) -> bool {
    Command::new("docker").args(args).output().map(|o| o.status.success()).unwrap_or(false)
}
fn build(tag: &str) -> bool {
    let df = "FROM node:24.22.1-alpine\nCMD [\"node\",\"-e\",\"require('http').createServer((q,s)=>s.end(JSON.stringify(q.headers))).listen(8080)\"]\n";
    let mut c = Command::new("docker").args(["build", "-q", "-t", tag, "-"]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    c.stdin.take().unwrap().write_all(df.as_bytes()).unwrap();
    c.wait().map(|s| s.success()).unwrap_or(false)
}
fn location(r: &reqwest::Response) -> String {
    r.headers().get("location").map(|l| l.to_str().unwrap().to_string()).unwrap_or_default()
}

#[tokio::test]
async fn easy_auth_flow() {
    let a = app();
    if a.manager.docker.ping().await.is_err() || !docker(&["image", "inspect", "node:24.22.1-alpine"]) {
        eprintln!("SKIP: docker or base image not available");
        return;
    }
    // serve the portal API on a real port: the Easy Auth proxy talks to Entra over HTTP
    let lis = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let portal = lis.local_addr().unwrap();
    std::env::set_var("PORTAL_ADDR", portal.to_string());
    let router = a.svc.clone();
    tokio::spawn(async move { axum::serve(lis, router).await.unwrap() });

    let base = format!("/subscriptions/{SUB}/resourcegroups/e2e-auth");
    a.call("PUT", &base, Some(json!({}))).await;
    let reg = format!("{base}/providers/Microsoft.ContainerRegistry/registries/areg");
    let (_, h, _) = a.call("PUT", &reg, Some(json!({"properties":{}}))).await;
    assert_eq!(a.wait_op(&h).await["status"], "Succeeded");
    let (_, _, v) = a.call("GET", &reg, None).await;
    let image = format!("{}/team/echo:v1", v["properties"]["loginServer"].as_str().unwrap());
    assert!(build("lap-e2e-echo:src") && docker(&["tag", "lap-e2e-echo:src", &image]) && docker(&["push", &image]), "push");

    let (_, _, appreg) = a.call("POST", "/api/entra/apps", Some(json!({"displayName": "Echo", "redirectUris": []}))).await;
    let cid = appreg["appId"].as_str().unwrap().to_string();
    let (_, _, sec) = a.call("POST", &format!("/api/entra/apps/{cid}/secrets"), None).await;

    let url = format!("{base}/providers/Microsoft.Web/sites/echo");
    let (code, h, v) = a.call("PUT", &url, Some(json!({"properties":{"kind":"webapp","image":image,"port":8080}}))).await;
    assert_eq!(code, 201, "{v}");
    assert_eq!(a.wait_op(&h).await["status"], "Succeeded");
    let (_, _, v) = a.call("GET", &url, None).await;
    let port = v["properties"]["ports"]["main"].as_u64().unwrap();
    let app_base = format!("http://127.0.0.1:{port}");
    portal_server::easyauth::reconcile(&a.manager);
    let http = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap();
    let wait_up = || async {
        for _ in 0..40 {
            if let Ok(r) = http.get(format!("{app_base}/")).send().await { if r.status() != 502 { return r; } }
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
        panic!("app never became reachable")
    };
    // no auth configured: plain pass-through
    let r = wait_up().await;
    assert_eq!(r.status(), 200);

    // enable Easy Auth
    let (code, _, v) = a.call("POST", &format!("{url}/configure"), Some(json!({"authSettings": {"enabled": true, "clientId": cid, "clientSecret": sec["value"], "unauthenticatedAction": "RedirectToLoginPage"}}))).await;
    assert_eq!(code, 200, "{v}");
    assert!(v["properties"]["authSettings"].get("clientSecret").is_none(), "secret must not be returned: {v}");
    portal_server::easyauth::reconcile(&a.manager);
    wait_up().await;

    // 1. anonymous -> redirect to login
    let r = http.get(format!("{app_base}/hello?x=1")).send().await.unwrap();
    assert!(r.status().is_redirection(), "{}", r.status());
    let loc = location(&r);
    assert!(loc.starts_with("/.auth/login/aad?post_login_redirect_uri=%2Fhello%3Fx%3D1"), "{loc}");
    // 2. login endpoint -> Entra authorize
    let r = http.get(format!("{app_base}{loc}")).send().await.unwrap();
    let authz = location(&r);
    assert!(authz.contains("/oauth2/v2.0/authorize?") && authz.contains(&cid) && authz.contains("code_challenge_method=S256"), "{authz}");
    // 3. user picker lists users; log in as alice
    let page = reqwest::get(&authz).await.unwrap().text().await.unwrap();
    assert!(page.contains("alice@local.onmicrosoft.com"), "{page}");
    let q: Vec<(String, String)> = reqwest::Url::parse(&authz).unwrap().query_pairs().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let mut form = q.clone();
    form.push(("oid".into(), "11111111-1111-1111-1111-111111111112".into()));
    let r = http.post(format!("http://{portal}/{}/oauth2/v2.0/authorize/login", portal_server::entra::TENANT_ID)).form(&form).send().await.unwrap();
    let cb = location(&r);
    assert!(cb.starts_with(&format!("http://localhost:{port}/.auth/login/aad/callback?code=")), "{cb}");
    // 4. callback -> session cookie + back to the original page
    let r = http.get(cb.replace("localhost", "127.0.0.1")).send().await.unwrap();
    assert_eq!(location(&r), "/hello?x=1");
    let set = r.headers().get("set-cookie").unwrap().to_str().unwrap().to_string();
    assert!(set.starts_with("AppServiceAuthSession="), "{set}");
    let ck = set.split(';').next().unwrap().to_string();
    // 5. authenticated request reaches the app with principal headers (spoofed ones are dropped)
    let r = http.get(format!("{app_base}/hello")).header("cookie", &ck).header("x-ms-client-principal-name", "evil@x.com").send().await.unwrap();
    assert_eq!(r.status(), 200);
    let h: Value = r.json().await.unwrap();
    assert_eq!(h["x-ms-client-principal-name"], "alice@local.onmicrosoft.com", "{h}");
    assert_eq!(h["x-ms-client-principal-id"], "11111111-1111-1111-1111-111111111112");
    assert_eq!(h["x-ms-client-principal-idp"], "aad");
    let principal: Value = serde_json::from_slice(&base64::Engine::decode(&base64::engine::general_purpose::STANDARD, h["x-ms-client-principal"].as_str().unwrap()).unwrap()).unwrap();
    assert_eq!(principal["auth_typ"], "aad");
    assert!(principal["claims"].as_array().unwrap().iter().any(|c| c["typ"] == "roles" && c["val"] == "User"), "{principal}");
    let keys = portal_server::entra::keys(&a.manager.store);
    assert!(portal_server::entra::verify_jwt(keys, h["x-ms-token-aad-id-token"].as_str().unwrap()).is_some());
    // 6. /.auth/me
    let me: Value = http.get(format!("{app_base}/.auth/me")).header("cookie", &ck).send().await.unwrap().json().await.unwrap();
    assert_eq!(me[0]["provider_name"], "aad");
    assert_eq!(me[0]["user_id"], "alice@local.onmicrosoft.com");
    let me: Value = http.get(format!("{app_base}/.auth/me")).send().await.unwrap().json().await.unwrap();
    assert_eq!(me, json!([]));
    // 7. bearer token (API caller) with the app as audience is accepted; wrong audience is not
    let tok = |scope: &str| {
        let http = http.clone();
        let (cid, sec, portal) = (cid.clone(), sec["value"].as_str().unwrap().to_string(), portal);
        let scope = scope.to_string();
        async move {
            let r: Value = http.post(format!("http://{portal}/{}/oauth2/v2.0/token", portal_server::entra::TENANT_ID))
                .form(&[("grant_type", "client_credentials"), ("client_id", &cid), ("client_secret", &sec), ("scope", &scope)]).send().await.unwrap().json().await.unwrap();
            r["access_token"].as_str().unwrap().to_string()
        }
    };
    let good = tok(&format!("api://{cid}/.default")).await;
    let r = http.get(format!("{app_base}/api")).bearer_auth(&good).send().await.unwrap();
    assert_eq!(r.status(), 200);
    let bad = tok("https://graph.microsoft.com/.default").await;
    assert_ne!(http.get(format!("{app_base}/api")).bearer_auth(&bad).send().await.unwrap().status(), 200);
    // 8. logout clears the session
    let r = http.get(format!("{app_base}/.auth/logout")).header("cookie", &ck).send().await.unwrap();
    assert!(r.headers().get("set-cookie").unwrap().to_str().unwrap().contains("Max-Age=0"));
    assert!(location(&http.get(format!("{app_base}/hello")).header("cookie", &ck).send().await.unwrap()).starts_with("/.auth/login/aad"));
    // 9. Return401 mode and AllowAnonymous mode
    a.call("POST", &format!("{url}/configure"), Some(json!({"authSettings": {"enabled": true, "clientId": cid, "unauthenticatedAction": "Return401"}}))).await;
    portal_server::easyauth::reconcile(&a.manager);
    wait_up().await;
    assert_eq!(http.get(format!("{app_base}/x")).send().await.unwrap().status(), 401);
    a.call("POST", &format!("{url}/configure"), Some(json!({"authSettings": {"enabled": true, "clientId": cid, "requireAuthentication": false}}))).await;
    portal_server::easyauth::reconcile(&a.manager);
    let r = wait_up().await;
    assert_eq!(r.status(), 200);
    let h: Value = r.json().await.unwrap();
    assert!(h.get("x-ms-client-principal-name").is_none());

    a.call("DELETE", &url, None).await;
    a.call("DELETE", &reg, None).await;
    docker(&["rmi", "lap-e2e-echo:src"]);
    a.call("DELETE", &base, None).await;
    portal_server::easyauth::reconcile(&a.manager);
}
