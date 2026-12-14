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

    // blob properties + metadata
    let (_, _, p) = a.call("GET", &format!("{d}/containers/docs/blob/properties?name=dir/hello.txt"), None).await;
    assert_eq!(p["contentType"], "text/plain", "{p}");
    assert_eq!(p["size"], 13, "{p}");
    assert_eq!(p["blobType"], "BlockBlob", "{p}");
    let (c, _, v) = a.call("PUT", &format!("{d}/containers/docs/blob/properties?name=dir/hello.txt"),
        Some(json!({"contentType": "text/markdown", "cacheControl": "max-age=60", "metadata": {"owner": "ada", "env": "dev"}}))).await;
    assert_eq!(c, 200, "{v}");
    let (_, _, p) = a.call("GET", &format!("{d}/containers/docs/blob/properties?name=dir/hello.txt"), None).await;
    assert_eq!(p["contentType"], "text/markdown", "{p}");
    assert_eq!(p["cacheControl"], "max-age=60", "{p}");
    assert_eq!(p["metadata"]["owner"], "ada", "{p}");
    assert_eq!(p["metadata"]["env"], "dev", "{p}");

    // container access level
    let (_, _, v) = a.call("GET", &format!("{d}/containers/docs/access"), None).await;
    assert_eq!(v["access"], "private", "{v}");
    assert_eq!(a.call("PUT", &format!("{d}/containers/docs/access"), Some(json!({"access": "blob"}))).await.0, 200);
    let (_, _, v) = a.call("GET", &format!("{d}/containers/docs/access"), None).await;
    assert_eq!(v["access"], "blob", "{v}");

    // account SAS: generated token must be accepted by Azurite, a tampered one rejected
    let (_, _, ks) = a.call("POST", &format!("{url}/listKeys"), None).await;
    // real ARM shape: keys is an array of {keyName, value, permissions}
    let key = |v: &serde_json::Value, n: &str| v["keys"].as_array().unwrap_or_else(|| panic!("keys not an array: {v}")).iter().find(|k| k["keyName"] == n).map(|k| k["value"].clone());
    assert!(key(&ks, "key2").is_some_and(|v| v.is_string()), "second key must exist: {ks}");
    assert_eq!(ks["keys"][0]["permissions"], "FULL");
    let (c, _, sas) = a.call("POST", &format!("{d}/sas"), Some(json!({"services": "b", "resourceTypes": "sco", "permissions": "rl", "expiryHours": 1}))).await;
    assert_eq!(c, 200, "{sas}");
    let blob_ep = ks["endpoints"]["blob"].as_str().unwrap();
    let token = sas["sasToken"].as_str().unwrap();
    let http = reqwest::Client::new();
    let ok = http.get(format!("{blob_ep}?comp=list&{}", &token[1..])).send().await.unwrap();
    assert_eq!(ok.status().as_u16(), 200, "valid SAS rejected: {}", ok.text().await.unwrap_or_default());
    let bad = http.get(format!("{blob_ep}?comp=list&{}", token[1..].replace("sp=rl", "sp=rwdl"))).send().await.unwrap();
    assert_eq!(bad.status().as_u16(), 403, "tampered SAS accepted");
    let (c, _, v) = a.call("POST", &format!("{d}/sas"), Some(json!({"key": "key2", "permissions": "rl"}))).await;
    assert_eq!(c, 200, "{v}");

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

    // regenerate key1: containers are recreated, data survives, key changes, key2 untouched
    let (_, _, before) = a.call("POST", &format!("{url}/listKeys"), None).await;
    let (c, _, after) = a.call("POST", &format!("{url}/regenerateKey?keyName=key1"), None).await;
    assert_eq!(c, 200, "{after}");
    assert_ne!(key(&before, "key1"), key(&after, "key1"));
    assert_eq!(key(&before, "key2"), key(&after, "key2"));
    // the SDK sends keyName in the body
    let (c, _, _) = a.call("POST", &format!("{url}/regenerateKey"), Some(json!({"keyName": "key2"}))).await;
    assert_eq!(c, 200);
    let (_, _, after2) = a.call("POST", &format!("{url}/listKeys"), None).await;
    assert_ne!(key(&after, "key2"), key(&after2, "key2"));
    // SDK-visible properties and HEAD existence checks
    let (_, _, r) = a.call("GET", &url, None).await;
    assert!(r["properties"]["primaryEndpoints"]["blob"].as_str().unwrap().contains("/e2estore"), "{r}");
    assert_eq!(a.call("HEAD", &url, None).await.0, 204);
    assert_eq!(a.call("HEAD", &format!("{url}x"), None).await.0, 404);
    let (c, _, v) = a.call("GET", &format!("{d}/containers"), None).await;
    assert_eq!((c, v[0]["name"].as_str()), (200, Some("docs")), "data must survive key rotation: {v}");
    assert_eq!(a.call("POST", &format!("{url}/regenerateKey?keyName=nope"), None).await.0, 400);

    // connection string
    let (_, _, k) = a.call("POST", &format!("{url}/listKeys"), None).await;
    assert!(k["connection_strings"]["connection string"].as_str().unwrap().contains("AccountName=e2estore"));

    assert_eq!(a.call("DELETE", &base, None).await.0, 200);
}
