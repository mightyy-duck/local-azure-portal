//! Loads the whole sample environment (all five services) and checks the seeded data.
mod common;
use common::*;
use serde_json::json;

#[tokio::test]
async fn sample_environment_loads_with_data() {
    let a = app();
    if a.manager.docker.ping().await.is_err() {
        eprintln!("SKIP: docker not available");
        return;
    }
    let (c, _, _) = a.call("POST", "/api/samples/load", Some(json!({}))).await;
    assert_eq!(c, 400, "EULA acceptance required");
    let (c, _, v) = a.call("POST", "/api/samples/load", Some(json!({"acceptEula": true}))).await;
    assert_eq!(c, 200, "{v}");
    assert!(v["items"].as_array().unwrap().iter().all(|i| i["status"] == "creating"), "{v}");

    // wait for every resource to be provisioned and every seed operation to finish
    let g = format!("/subscriptions/{SUB}/resourcegroups/samples");
    for _ in 0..240 {
        let (_, _, r) = a.call("GET", &format!("{g}/resources"), None).await;
        let (_, _, ops) = a.call("GET", "/api/operations", None).await;
        let seeded = ops["value"].as_array().unwrap().iter().filter(|o| o["kind"] == "seed sample data" && o["status"] != "InProgress").count();
        let ready = r["value"].as_array().unwrap().iter().filter(|x| x["properties"]["provisioningState"] == "Succeeded").count();
        if ready == 5 && seeded == 5 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
    let (_, _, ops) = a.call("GET", "/api/operations", None).await;
    for o in ops["value"].as_array().unwrap().iter().filter(|o| o["kind"] == "seed sample data") {
        assert_eq!(o["status"], "Succeeded", "seed failed: {o}");
    }
    let p = |t: &str, n: &str| format!("{g}/providers/{t}/{n}/data");

    let (_, _, v) = a.call("GET", &format!("{}/containers", p("Microsoft.Storage/storageAccounts", "samplestore")), None).await;
    assert_eq!(v.as_array().unwrap().len(), 2, "{v}");
    let (_, _, v) = a.call("GET", &format!("{}/tables/customers/entities", p("Microsoft.Storage/storageAccounts", "samplestore")), None).await;
    assert_eq!(v.as_array().unwrap().len(), 3, "{v}");
    let (_, _, v) = a.call("GET", &format!("{}/queues/orders/messages", p("Microsoft.Storage/storageAccounts", "samplestore")), None).await;
    assert_eq!(v.as_array().unwrap().len(), 3, "{v}");
    let (_, _, v) = a.call("GET", &format!("{}/secrets", p("Microsoft.KeyVault/vaults", "samplevault")), None).await;
    assert_eq!(v["value"].as_array().unwrap().len(), 3, "{v}"); // 2 secrets + the certificate's managed secret
    let (_, _, v) = a.call("POST", &format!("{}/query", p("Microsoft.Sql/servers", "samplesql")), Some(json!({"database":"shop","sql":"SELECT COUNT(*) FROM dbo.OrderSummary"}))).await;
    assert_eq!(v["resultSets"][0]["rows"][0][0], 3, "{v}");
    let (_, _, v) = a.call("POST", &format!("{}/databases/shop/containers/orders/query", p("Microsoft.DocumentDB/databaseAccounts", "samplecosmos")), Some(json!({"query":"SELECT * FROM c"}))).await;
    assert_eq!(v["items"].as_array().unwrap().len(), 3, "{v}");

    // loading again changes nothing
    let (_, _, v) = a.call("POST", "/api/samples/load", Some(json!({"acceptEula": true}))).await;
    assert!(v["items"].as_array().unwrap().iter().all(|i| i["status"] == "exists"), "{v}");

    assert_eq!(a.call("DELETE", &g, None).await.0, 200);
}
