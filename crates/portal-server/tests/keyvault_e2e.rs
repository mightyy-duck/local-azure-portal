//! Needs Docker (pulls Lowkey Vault). cargo test -p portal-server --test keyvault_e2e
mod common;
use common::*;
use serde_json::json;

#[tokio::test]
async fn keyvault_secrets_keys_certs_and_persistence() {
    let a = app();
    if a.manager.docker.ping().await.is_err() {
        eprintln!("SKIP: docker not available");
        return;
    }
    let base = format!("/subscriptions/{SUB}/resourcegroups/e2e-kv");
    a.call("PUT", &base, Some(json!({}))).await;
    let url = format!("{base}/providers/Microsoft.KeyVault/vaults/vault1");
    let (code, h, v) = a.call("PUT", &url, Some(json!({}))).await;
    assert_eq!(code, 201, "{v}");
    let op = a.wait_op(&h).await;
    assert_eq!(op["status"], "Succeeded", "{op}");
    let d = format!("{url}/data");

    // secrets
    let (c, _, v) = a.call("PUT", &format!("{d}/secrets/db-password"), Some(json!({"value":"s3cr3t","tags":{"env":"dev"}}))).await;
    assert_eq!(c, 200, "{v}");
    let (_, _, v) = a.call("PUT", &format!("{d}/secrets/db-password"), Some(json!({"value":"s3cr3t-v2"}))).await;
    assert!(v["id"].as_str().unwrap().contains("/secrets/db-password/"));
    let (_, _, v) = a.call("GET", &format!("{d}/secrets/db-password"), None).await;
    assert_eq!(v["value"], "s3cr3t-v2");
    let (_, _, v) = a.call("GET", &format!("{d}/secrets/db-password/versions"), None).await;
    assert_eq!(v["value"].as_array().unwrap().len(), 2, "{v}");
    let (_, _, v) = a.call("GET", &format!("{d}/secrets"), None).await;
    assert_eq!(v["value"][0]["id"].as_str().unwrap().rsplit('/').next().unwrap(), "db-password");

    // keys
    let (c, _, v) = a.call("POST", &format!("{d}/keys/signing/create"), Some(json!({"kty":"RSA","key_size":2048}))).await;
    assert_eq!(c, 200, "{v}");
    assert_eq!(v["key"]["kty"], "RSA");

    // certificates (self-signed)
    let policy = json!({"policy":{"key_props":{"exportable":true,"kty":"RSA","key_size":2048,"reuse_key":false},
        "secret_props":{"contentType":"application/x-pkcs12"},
        "x509_props":{"subject":"CN=local","validity_months":12},
        "issuer":{"name":"Self"}}});
    let (c, _, v) = a.call("POST", &format!("{d}/certificates/web/create"), Some(policy)).await;
    assert_eq!(c, 202, "{v}");

    // not an allowed path
    let (c, _, _) = a.call("GET", &format!("{d}/management/vault"), None).await;
    assert_eq!(c, 404);

    // persistence across stop/start
    assert_eq!(a.call("POST", &format!("{url}/stop"), None).await.0, 200);
    let (c, _, v) = a.call("POST", &format!("{url}/start"), None).await;
    assert_eq!(c, 200, "{v}");
    let (_, _, v) = a.call("GET", &format!("{d}/secrets/db-password"), None).await;
    assert_eq!(v["value"], "s3cr3t-v2", "secret must survive restart: {v}");

    // delete secret
    let (c, _, _) = a.call("DELETE", &format!("{d}/secrets/db-password"), None).await;
    assert_eq!(c, 200);
    assert_eq!(a.call("DELETE", &base, None).await.0, 200);
}
