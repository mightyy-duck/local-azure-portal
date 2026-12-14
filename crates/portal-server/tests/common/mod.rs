#![allow(dead_code)]
use axum::{body::Body, http::Request};
use docker_driver::DockerHost;
use http_body_util::BodyExt;
use portal_core::Store;
use portal_server::arm;
use providers::Manager;
use serde_json::Value;
use std::sync::Arc;
use tower::ServiceExt;

pub const SUB: &str = portal_core::SUBSCRIPTION_ID;

pub struct App {
    pub svc: axum::Router,
    pub manager: Arc<Manager>,
}

pub fn app() -> App {
    // never share container/volume names with a real portal running on this machine
    std::env::set_var("PORTAL_NAME_PREFIX", "laptest");
    let store = Arc::new(Store::memory().unwrap());
    let manager = Manager::new(store, DockerHost::connect().unwrap(), providers::registry());
    App { svc: arm::router(manager.clone()), manager }
}

impl App {
    pub async fn call(&self, method: &str, uri: &str, body: Option<Value>) -> (u16, axum::http::HeaderMap, Value) {
        let req = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json")
            .body(Body::from(body.map(|b| b.to_string()).unwrap_or_default()))
            .unwrap();
        let req = arm::normalize(req);
        let resp = self.svc.clone().oneshot(req).await.unwrap();
        let (parts, body) = resp.into_parts();
        let bytes = body.collect().await.unwrap().to_bytes();
        let v = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (parts.status.as_u16(), parts.headers, v)
    }
    /// Raw call returning bytes (for data-plane downloads).
    pub async fn raw(&self, method: &str, uri: &str, ctype: &str, body: Vec<u8>) -> (u16, Vec<u8>) {
        let req = Request::builder().method(method).uri(uri).header("content-type", ctype).body(Body::from(body)).unwrap();
        let resp = self.svc.clone().oneshot(arm::normalize(req)).await.unwrap();
        let status = resp.status().as_u16();
        (status, resp.into_body().collect().await.unwrap().to_bytes().to_vec())
    }
    pub async fn wait_op(&self, headers: &axum::http::HeaderMap) -> Value {
        let url = headers["azure-asyncoperation"].to_str().unwrap().to_string();
        for _ in 0..240 {
            let (_, _, v) = self.call("GET", &url, None).await;
            if v["status"] != "InProgress" {
                return v;
            }
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
        panic!("operation timed out");
    }
}
