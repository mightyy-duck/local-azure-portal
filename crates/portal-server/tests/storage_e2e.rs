//! Needs Docker (pulls Azurite). cargo test -p portal-server --test storage_e2e
mod common;
use common::*;
use serde_json::json;

#[tokio::test]
async fn storage_account_explorer_flow() {
    let a = app();
    if a.manager.docker.ping().await.is_err() {
        eprintln!("SKIP: docker not available");
        return;
    }
    let base = format!("/subscriptions/{SUB}/resourcegroups/e2e-storage");
    a.call("PUT", &base, Some(json!({}))).await;

    // invalid name rejected
    let (code, _, _) = a.call("PUT", &format!("{base}/providers/Microsoft.Storage/storageAccounts/Bad-Name"), Some(json!({}))).await;
    assert_eq!(code, 400);

    let url = format!("{base}/providers/Microsoft.Storage/storageAccounts/e2estore");
    let (code, h, v) = a.call("PUT", &url, Some(json!({}))).await;
    assert_eq!(code, 201, "{v}");
    let op = a.wait_op(&h).await;
    assert_eq!(op["status"], "Succeeded", "{op}");
    let d = format!("{url}/data");

    // blobs
    let (c, _, v) = a.call("PUT", &format!("{d}/containers/docs"), None).await; assert_eq!(c, 201, "{v}");
    let (c, _, v) = a.call("GET", &format!("{d}/containers"), None).await;
    assert_eq!(c, 200, "{v}");
    assert_eq!(v[0]["name"], "docs");
    let (c, _) = a.raw("PUT", &format!("{d}/containers/docs/blob?name=dir/hello.txt"), "text/plain", b"hello azurite".to_vec()).await;
    assert_eq!(c, 201);
    let (_, _, v) = a.call("GET", &format!("{d}/containers/docs/blobs"), None).await;
    assert_eq!(v["prefixes"][0], "dir/", "{v}");
    let (_, _, v) = a.call("GET", &format!("{d}/containers/docs/blobs?prefix=dir/"), None).await;
    assert_eq!(v["blobs"][0]["name"], "dir/hello.txt");
    assert_eq!(v["blobs"][0]["size"], 13);
    let (c, body) = a.raw("GET", &format!("{d}/containers/docs/blob?name=dir/hello.txt"), "", vec![]).await;
    assert_eq!((c, body.as_slice()), (200, &b"hello azurite"[..]));
    assert_eq!(a.call("DELETE", &format!("{d}/containers/docs/blob?name=dir/hello.txt"), None).await.0, 204);

    // queues
    assert_eq!(a.call("PUT", &format!("{d}/queues/jobs"), None).await.0, 201);
    let (c, _) = a.raw("POST", &format!("{d}/queues/jobs/messages"), "text/plain", b"do <it> & go".to_vec()).await;
    assert_eq!(c, 201);
    let (_, _, v) = a.call("GET", &format!("{d}/queues/jobs/messages"), None).await;
    assert_eq!(v[0]["text"], "do <it> & go", "{v}");
    assert_eq!(a.call("DELETE", &format!("{d}/queues/jobs/messages"), None).await.0, 204);
    let (_, _, v) = a.call("GET", &format!("{d}/queues/jobs/messages"), None).await;
    assert_eq!(v.as_array().map(|x| x.len()), Some(0), "{v}");

    // tables
    assert_eq!(a.call("PUT", &format!("{d}/tables/people"), None).await.0, 201);
    let (c, _, v) = a.call("POST", &format!("{d}/tables/people/entities"), Some(json!({"PartitionKey":"p","RowKey":"1","Name":"Ada"}))).await;
    assert_eq!(c, 201, "{v}");
    let (_, _, v) = a.call("GET", &format!("{d}/tables/people/entities"), None).await;
    assert_eq!(v[0]["Name"], "Ada", "{v}");
    assert_eq!(a.call("DELETE", &format!("{d}/tables/people/entities?pk=p&rk=1"), None).await.0, 204);
    let (_, _, v) = a.call("GET", &format!("{d}/tables"), None).await;
    assert_eq!(v[0]["name"], "people");

    // connection string
    let (_, _, k) = a.call("POST", &format!("{url}/listKeys"), None).await;
    assert!(k["connection_strings"]["connection string"].as_str().unwrap().contains("AccountName=e2estore"));

    assert_eq!(a.call("DELETE", &base, None).await.0, 200);
}
