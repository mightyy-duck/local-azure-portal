//! Needs Docker. Push an app image into a portal registry, run it as an App Service container web app.
//! Run with: cargo test -p portal-server --test webapp_e2e
mod common;
use common::*;
use serde_json::json;
use std::io::Write;
use std::process::{Command, Stdio};

fn docker(args: &[&str]) -> bool {
    Command::new("docker").args(args).output().map(|o| o.status.success()).unwrap_or(false)
}

fn build_app_image(tag: &str) -> bool {
    let df = "FROM node:24.22.1-alpine\nCMD [\"node\",\"-e\",\"require('http').createServer((q,s)=>s.end('hello '+process.env.GREETING+' port '+process.env.WEBSITES_PORT)).listen(8080)\"]\n";
    let mut c = Command::new("docker").args(["build", "-q", "-t", tag, "-"]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    c.stdin.take().unwrap().write_all(df.as_bytes()).unwrap();
    c.wait().map(|s| s.success()).unwrap_or(false)
}

#[tokio::test]
async fn webapp_runs_image_from_registry() {
    let a = app();
    if a.manager.docker.ping().await.is_err() || !docker(&["image", "inspect", "node:24.22.1-alpine"]) {
        eprintln!("SKIP: docker or base image not available");
        return;
    }
    let base = format!("/subscriptions/{SUB}/resourcegroups/e2e-webapp");
    a.call("PUT", &base, Some(json!({}))).await;
    let reg = format!("{base}/providers/Microsoft.ContainerRegistry/registries/appreg");
    let (_, h, _) = a.call("PUT", &reg, Some(json!({"properties":{}}))).await;
    assert_eq!(a.wait_op(&h).await["status"], "Succeeded");
    let (_, _, v) = a.call("GET", &reg, None).await;
    let login = v["properties"]["loginServer"].as_str().unwrap().to_string();

    let local = "lap-e2e-webapp:src";
    assert!(build_app_image(local), "build");
    let image = format!("{login}/team/web:v1");
    assert!(docker(&["tag", local, &image]) && docker(&["push", &image]), "push");
    docker(&["rmi", &image]); // force the app to pull from the registry

    // stopped registry must be started on demand by the app deployment
    let (code, _, _) = a.call("POST", &format!("{reg}/stop"), None).await;
    assert_eq!(code, 200);

    let app_url = format!("{base}/providers/Microsoft.Web/sites/web1");
    let (code, h, v) = a.call("PUT", &app_url, Some(json!({"properties":{"kind":"webapp","image":image,"port":"8080","appSettings":{"GREETING":"portal"}}}))).await;
    assert_eq!(code, 201, "{v}");
    let op = a.wait_op(&h).await;
    assert_eq!(op["status"], "Succeeded", "{op}");

    portal_server::easyauth::reconcile(&a.manager); // the app's public port is served by the portal proxy
    let (_, _, v) = a.call("GET", &app_url, None).await;
    assert_eq!(v["properties"]["linuxFxVersion"], format!("DOCKER|{image}"), "{v}");
    let port = v["properties"]["ports"]["main"].as_u64().unwrap();
    let mut body = String::new();
    for _ in 0..20 {
        if let Ok(r) = reqwest::get(format!("http://127.0.0.1:{port}/")).await {
            body = r.text().await.unwrap_or_default();
            if !body.is_empty() { break; }
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
    assert_eq!(body, "hello portal port 8080");

    // wrong image gives a clear error
    let (_, h, _) = a.call("PUT", &format!("{base}/providers/Microsoft.Web/sites/bad"), Some(json!({"properties":{"kind":"webapp","image":format!("{login}/nope:v1")}}))).await;
    let op = a.wait_op(&h).await;
    assert_eq!(op["status"], "Failed", "{op}");
    // missing image rejected up front
    let (code, _, _) = a.call("PUT", &format!("{base}/providers/Microsoft.Web/sites/noimg"), Some(json!({"properties":{"kind":"webapp"}}))).await;
    assert_eq!(code, 400);

    a.call("DELETE", &app_url, None).await;
    a.call("DELETE", &format!("{base}/providers/Microsoft.Web/sites/bad"), None).await;
    a.call("DELETE", &reg, None).await;
    docker(&["rmi", local]);
    a.call("DELETE", &base, None).await;
}
