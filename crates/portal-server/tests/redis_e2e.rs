//! Needs a running Docker daemon (pulls redis:7-alpine). Run with: cargo test -p portal-server --test redis_e2e
mod common;
use common::*;
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[tokio::test]
async fn redis_lifecycle() {
    let a = app();
    if a.manager.docker.ping().await.is_err() {
        eprintln!("SKIP: docker not available");
        return;
    }
    let base = format!("/subscriptions/{SUB}/resourcegroups/e2e-redis");
    a.call("PUT", &base, Some(json!({}))).await;
    let url = format!("{base}/providers/Microsoft.Cache/redis/cache1");
    let (code, h, v) = a.call("PUT", &url, Some(json!({"properties":{}}))).await;
    assert_eq!(code, 201, "{v}");
    assert_eq!(v["properties"]["provisioningState"], "Creating");
    let op = a.wait_op(&h).await;
    assert_eq!(op["status"], "Succeeded", "{op}");

    let (_, _, keys) = a.call("POST", &format!("{url}/listKeys"), None).await;
    let url_str = keys["connection_strings"]["redis-url"].as_str().unwrap();
    let pw = keys["keys"]["primary"].as_str().unwrap();
    let port: u16 = url_str.rsplit(':').next().unwrap().parse().unwrap();
    // real PING with AUTH over RESP
    let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    s.write_all(format!("*2\r\n$4\r\nAUTH\r\n${}\r\n{}\r\n*1\r\n$4\r\nPING\r\n", pw.len(), pw).as_bytes()).await.unwrap();
    let mut buf = [0u8; 64];
    let n = tokio::time::timeout(std::time::Duration::from_secs(5), s.read(&mut buf)).await.unwrap().unwrap();
    let reply = String::from_utf8_lossy(&buf[..n]).to_string();
    assert!(reply.contains("+OK"), "reply: {reply}");

    // stop / start
    let (code, _, v) = a.call("POST", &format!("{url}/stop"), None).await;
    assert_eq!(code, 200, "{v}");
    assert_eq!(v["properties"]["powerState"], "Stopped");
    // Docker Desktop's port proxy can keep accepting briefly after the container stops: wait for it to close.
    let mut closed = false;
    for _ in 0..30 {
        if tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_err() {
            closed = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
    assert!(closed, "port still accepting connections 15 s after stop");
    let (code, _, v) = a.call("POST", &format!("{url}/start"), None).await;
    assert_eq!(code, 200, "{v}");
    assert_eq!(v["properties"]["powerState"], "Running");

    let (code, _, _) = a.call("DELETE", &url, None).await;
    assert_eq!(code, 200);
    let (code, _, _) = a.call("GET", &url, None).await;
    assert_eq!(code, 404);
    a.call("DELETE", &base, None).await;
}
