//! Needs Docker (pulls registry:2 once). Does a REAL `docker push` into the portal registry.
//! Run with: cargo test -p portal-server --test registry_e2e
mod common;
use common::*;
use serde_json::json;
use std::process::Command;

fn docker(args: &[&str]) -> bool {
    Command::new("docker").args(args).output().map(|o| o.status.success()).unwrap_or(false)
}

#[tokio::test]
async fn registry_push_and_browse() {
    let a = app();
    if a.manager.docker.ping().await.is_err() {
        eprintln!("SKIP: docker not available");
        return;
    }
    let base = format!("/subscriptions/{SUB}/resourcegroups/e2e-acr");
    a.call("PUT", &base, Some(json!({}))).await;
    let url = format!("{base}/providers/Microsoft.ContainerRegistry/registries/reg1");
    let (code, h, v) = a.call("PUT", &url, Some(json!({"properties":{"sku":"Basic"}}))).await;
    assert_eq!(code, 201, "{v}");
    let op = a.wait_op(&h).await;
    assert_eq!(op["status"], "Succeeded", "{op}");

    let (_, _, v) = a.call("GET", &url, None).await;
    let login = v["properties"]["loginServer"].as_str().unwrap().to_string();
    assert!(login.starts_with("localhost:"), "{v}");

    // real push: any local image works (alpine-based node image is already used by other tests)
    let src = "redis:7-alpine";
    if !docker(&["image", "inspect", src]) && !docker(&["pull", src]) {
        eprintln!("SKIP: no image to push");
    } else {
        let dst = format!("{login}/team/app:v1");
        assert!(docker(&["tag", src, &dst]), "tag");
        assert!(docker(&["push", &dst]), "docker push to {login} failed");

        let (_, _, v) = a.call("GET", &format!("{url}/data/repositories"), None).await;
        let repos = v["repositories"].as_array().unwrap();
        assert!(repos.iter().any(|r| r["name"] == "team/app" && r["tags"] == json!(["v1"])), "{v}");
        let (code, _, m) = a.call("GET", &format!("{url}/data/manifest?repo=team/app&tag=v1"), None).await;
        assert_eq!(code, 200, "{m}");
        assert!(m["digest"].as_str().unwrap().starts_with("sha256:") && m["sizeBytes"].as_i64().unwrap() > 0, "{m}");
        assert!(m["platform"]["architecture"].is_string(), "{m}");
        let (code, _, r) = a.call("GET", &format!("{url}/data/repository?name=team/app"), None).await;
        assert_eq!(code, 200, "{r}");
        assert_eq!((r["tagCount"].as_i64(), r["manifestCount"].as_i64()), (Some(1), Some(1)), "{r}");
        assert!(r["lastUpdated"].is_string() && r["tags"][0]["digest"].as_str().unwrap().starts_with("sha256:"), "{r}");
        let (code, _, _) = a.call("DELETE", &format!("{url}/data/tag?repo=team/app&tag=v1"), None).await;
        assert_eq!(code, 200);
        let (_, _, v) = a.call("GET", &format!("{url}/data/repositories"), None).await;
        let still = v["repositories"].as_array().unwrap().iter().any(|r| r["name"] == "team/app" && !r["tags"].as_array().map(|t| t.is_empty()).unwrap_or(true));
        assert!(!still, "tag not deleted: {v}");
        docker(&["rmi", &dst]);
    }
    let (code, _, _) = a.call("DELETE", &url, None).await;
    assert_eq!(code, 200);
    a.call("DELETE", &base, None).await;
}
