//! Needs Docker + the Cosmos vNext emulator image. cargo test -p portal-server --test cosmos_e2e
mod common;
use common::*;
use serde_json::json;

#[tokio::test]
async fn cosmos_data_explorer_flow() {
    let a = app();
    if a.manager.docker.ping().await.is_err() {
        eprintln!("SKIP: docker not available");
        return;
    }
    let base = format!("/subscriptions/{SUB}/resourcegroups/e2e-cosmos");
    a.call("PUT", &base, Some(json!({}))).await;
    let url = format!("{base}/providers/Microsoft.DocumentDB/databaseAccounts/cosmos1");
    let (c, _, _) = a.call("PUT", &url, Some(json!({"properties":{}}))).await;
    assert_eq!(c, 400, "EULA required");
    let (c, h, v) = a.call("PUT", &url, Some(json!({"properties":{"acceptEula":true}}))).await;
    assert_eq!(c, 201, "{v}");
    let op = a.wait_op(&h).await;
    assert_eq!(op["status"], "Succeeded", "{op}");
    let d = format!("{url}/data");

    assert_eq!(a.call("POST", &format!("{d}/databases"), Some(json!({"id":"shop"}))).await.0, 201);
    let (_, _, v) = a.call("GET", &format!("{d}/databases"), None).await;
    assert_eq!(v[0]["id"], "shop", "{v}");
    let (c, _, v) = a.call("POST", &format!("{d}/databases/shop/containers"), Some(json!({"id":"orders","partitionKeyPath":"/customer"}))).await;
    assert_eq!(c, 201, "{v}");
    let (_, _, v) = a.call("GET", &format!("{d}/databases/shop/containers"), None).await;
    assert_eq!(v[0]["partitionKey"]["paths"][0], "/customer", "{v}");

    for (id, cust, total) in [("o1", "ada", 10), ("o2", "ada", 25), ("o3", "bob", 7)] {
        let (c, _, v) = a.call("POST", &format!("{d}/databases/shop/containers/orders/items"), Some(json!({"id": id, "customer": cust, "total": total}))).await;
        assert_eq!(c, 200, "{v}");
    }
    let (c, _, v) = a.call("POST", &format!("{d}/databases/shop/containers/orders/query"), Some(json!({"query":"SELECT * FROM c ORDER BY c.total"}))).await;
    assert_eq!(c, 200, "{v}");
    assert_eq!(v["items"].as_array().unwrap().len(), 3, "{v}");
    assert_eq!(v["items"][0]["id"], "o3");
    let (_, _, v) = a.call("POST", &format!("{d}/databases/shop/containers/orders/query"), Some(json!({"query":"SELECT VALUE SUM(c.total) FROM c WHERE c.customer = 'ada'"}))).await;
    assert_eq!(v["items"][0], 35, "{v}");

    let (c, _, v) = a.call("DELETE", &format!("{d}/databases/shop/containers/orders/items?id=o1&pk=%22ada%22"), None).await;
    assert_eq!(c, 204, "{v}");
    let (_, _, v) = a.call("POST", &format!("{d}/databases/shop/containers/orders/query"), Some(json!({"query":"SELECT * FROM c"}))).await;
    assert_eq!(v["items"].as_array().unwrap().len(), 2);

    let (_, _, k) = a.call("POST", &format!("{url}/listKeys"), None).await;
    assert!(k["connection_strings"]["connection string"].as_str().unwrap().starts_with("AccountEndpoint=http://localhost:"));

    assert_eq!(a.call("DELETE", &format!("{d}/databases/shop"), None).await.0, 204);
    assert_eq!(a.call("DELETE", &base, None).await.0, 200);
}
