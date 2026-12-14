//! A queue-triggered function reading/writing a sibling Storage account (Azurite) over the portal network.
//! Needs Docker + the Functions node image + Azurite. cargo test -p portal-server --test functions_storage_e2e
mod common;
use common::*;
use serde_json::json;

const HOST_JSON: &str = r#"{"version":"2.0","extensionBundle":{"id":"Microsoft.Azure.Functions.ExtensionBundle","version":"[4.*, 5.0.0)"},"extensions":{"queues":{"messageEncoding":"none"}}}"#;
const FN_JSON: &str = r#"{"bindings":[
 {"name":"msg","type":"queueTrigger","direction":"in","queueName":"in-q","connection":"AzureWebJobsStorage"},
 {"name":"outMsg","type":"queue","direction":"out","queueName":"out-q","connection":"AzureWebJobsStorage"}]}"#;
const INDEX_JS: &str = r#"module.exports = async function (context, msg) { context.bindings.outMsg = "processed:" + msg; };"#;

#[tokio::test]
async fn queue_trigger_roundtrip_through_azurite() {
    let a = app();
    if a.manager.docker.ping().await.is_err() {
        eprintln!("SKIP: docker not available");
        return;
    }
    let base = format!("/subscriptions/{SUB}/resourcegroups/e2e-fnst");
    a.call("PUT", &base, Some(json!({}))).await;

    let st = format!("{base}/providers/Microsoft.Storage/storageAccounts/fnstore");
    let (c, h, v) = a.call("PUT", &st, Some(json!({"properties":{}}))).await;
    assert_eq!(c, 201, "{v}");
    assert_eq!(a.wait_op(&h).await["status"], "Succeeded");
    let (_, _, k) = a.call("POST", &format!("{st}/listKeys"), None).await;
    let internal = k["connection_strings"]["connection string (internal, for containers)"].as_str().expect("internal connection string").to_string();

    let fnapp = format!("{base}/providers/Microsoft.Web/sites/fnq");
    let (c, h, v) = a.call("PUT", &fnapp, Some(json!({"properties":{"runtime":"node","appSettings":{"AzureWebJobsStorage": internal}}}))).await;
    assert_eq!(c, 201, "{v}");
    assert_eq!(a.wait_op(&h).await["status"], "Succeeded");
    let d = format!("{fnapp}/data");
    for (p, body) in [("host.json", HOST_JSON), ("qproc/function.json", FN_JSON), ("qproc/index.js", INDEX_JS)] {
        let (c, _) = a.raw("PUT", &format!("{d}/file?path={p}&restart=false"), "text/plain", body.as_bytes().to_vec()).await;
        assert_eq!(c, 204);
    }
    assert_eq!(a.call("POST", &format!("{fnapp}/restart"), None).await.0, 200);

    // wait for discovery, then drop a message into the trigger queue
    let mut found = false;
    for _ in 0..60 {
        let (_, _, v) = a.call("GET", &format!("{d}/functions"), None).await;
        if v.as_array().is_some_and(|l| l.iter().any(|f| f["name"] == "qproc" && f["trigger"] == "queueTrigger")) { found = true; break; }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
    assert!(found, "queue function was not discovered");
    let sd = format!("{st}/data");
    a.call("PUT", &format!("{sd}/queues/in-q"), None).await;
    let (c, _) = a.raw("POST", &format!("{sd}/queues/in-q/messages"), "text/plain", b"hello".to_vec()).await;
    assert_eq!(c, 201);

    let mut got = String::new();
    for _ in 0..60 {
        let (c, _, v) = a.call("GET", &format!("{sd}/queues/out-q/messages"), None).await;
        if c == 200 {
            if let Some(m) = v.as_array().and_then(|l| l.first()) { got = m["text"].as_str().unwrap_or_default().to_string(); break; }
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
    assert_eq!(got, "processed:hello", "function output never reached out-q");
    assert_eq!(a.call("DELETE", &base, None).await.0, 200);
}
