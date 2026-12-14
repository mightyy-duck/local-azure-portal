//! Export an environment, wipe it, import it elsewhere. Needs Docker (redis:7-alpine).
mod common;
use common::*;
use serde_json::json;

#[tokio::test]
async fn environment_export_import_roundtrip() {
    let a = app();
    if a.manager.docker.ping().await.is_err() {
        eprintln!("SKIP: docker not available");
        return;
    }
    let base = format!("/subscriptions/{SUB}/resourcegroups/env-team");
    a.call("PUT", &base, Some(json!({"tags":{"team":"data"}}))).await;
    let url = format!("{base}/providers/Microsoft.Cache/redis/shared-cache");
    let (c, h, v) = a.call("PUT", &url, Some(json!({"tags":{"owner":"lead"},"properties":{"version":"6-alpine"}}))).await;
    assert_eq!(c, 201, "{v}");
    assert_eq!(a.wait_op(&h).await["status"], "Succeeded");
    let (_, _, keys) = a.call("POST", &format!("{url}/listKeys"), None).await;
    let pw = keys["keys"]["primary"].as_str().unwrap().to_string();

    // export without secrets: no secrets block, no password anywhere
    let (c, _, plain) = a.call("POST", "/api/environment/export", Some(json!({}))).await;
    assert_eq!(c, 200);
    assert!(plain.get("secrets").is_none());
    assert!(!plain.to_string().contains(&pw));
    // secrets need a passphrase
    let (c, _, _) = a.call("POST", "/api/environment/export", Some(json!({"includeSecrets":true}))).await;
    assert_eq!(c, 400);
    // export with encrypted secrets
    let (c, _, doc) = a.call("POST", "/api/environment/export", Some(json!({"groups":["env-team"],"includeSecrets":true,"passphrase":"team-passphrase"}))).await;
    assert_eq!(c, 200);
    assert!(!doc.to_string().contains(&pw), "password must not appear in clear text");
    assert_eq!(doc["resources"][0]["spec"]["version"], "6-alpine");

    // wipe
    assert_eq!(a.call("DELETE", &base, None).await.0, 200);
    assert_eq!(a.call("GET", &url, None).await.0, 404);

    // wrong / missing passphrase
    let (c, _, v) = a.call("POST", "/api/environment/import", Some(json!({"environment": doc, "passphrase":"nope-nope"}))).await;
    assert_eq!(c, 400, "{v}");
    let (c, _, _) = a.call("POST", "/api/environment/import", Some(json!({"environment": doc}))).await;
    assert_eq!(c, 400);
    // not our format
    let (c, _, _) = a.call("POST", "/api/environment/import", Some(json!({"environment": {"format":"x"}}))).await;
    assert_eq!(c, 400);

    // dry run changes nothing
    let (c, _, v) = a.call("POST", "/api/environment/import", Some(json!({"environment": doc, "passphrase":"team-passphrase","dryRun":true}))).await;
    assert_eq!(c, 200, "{v}");
    assert!(v["items"].as_array().unwrap().iter().all(|i| i["status"] == "would-create"), "{v}");
    assert_eq!(a.call("GET", &url, None).await.0, 404);

    // real import
    let (c, _, v) = a.call("POST", "/api/environment/import", Some(json!({"environment": doc, "passphrase":"team-passphrase"}))).await;
    assert_eq!(c, 200, "{v}");
    assert!(v["items"].as_array().unwrap().iter().all(|i| i["status"] == "created"), "{v}");
    for _ in 0..60 {
        let (_, _, r) = a.call("GET", &url, None).await;
        if r["properties"]["provisioningState"] == "Succeeded" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
    let (_, _, r) = a.call("GET", &url, None).await;
    assert_eq!(r["properties"]["provisioningState"], "Succeeded", "{r}");
    assert_eq!(r["tags"]["owner"], "lead");
    assert_eq!(r["properties"]["version"], "6-alpine");
    let (_, _, keys2) = a.call("POST", &format!("{url}/listKeys"), None).await;
    assert_eq!(keys2["keys"]["primary"], json!(pw), "restored secret must match");
    let (_, _, g) = a.call("GET", &base, None).await;
    assert_eq!(g["tags"]["team"], "data");

    // importing again skips existing
    let (_, _, v) = a.call("POST", "/api/environment/import", Some(json!({"environment": doc, "passphrase":"team-passphrase"}))).await;
    assert!(v["items"].as_array().unwrap().iter().all(|i| i["status"] == "skipped"), "{v}");

    assert_eq!(a.call("DELETE", &base, None).await.0, 200);
}
