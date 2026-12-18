use docker_driver::DockerHost;
use portal_core::Store;
use portal_server::{arm, web};
use providers::Manager;
use std::sync::Arc;
use tower::ServiceBuilder;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt().init();
    let data = std::path::PathBuf::from(std::env::var("PORTAL_DATA").unwrap_or_else(|_| "./data".into()));
    std::fs::create_dir_all(&data).expect("create data dir");
    let store = Arc::new(Store::open(&data.join("portal.db")).expect("open store"));
    let _ = store.put_group("default", portal_core::DEFAULT_LOCATION, &Default::default());
    let docker = DockerHost::connect().expect("docker client");
    if providers::net::in_docker() {
        if let Err(e) = docker.join_network_as_self().await {
            tracing::warn!("could not join the resource network: {e}");
        }
    }
    let manager = Manager::new(store, docker, providers::registry());
    let idle_min: f64 = std::env::var("PORTAL_IDLE_STOP_MINUTES").ok().and_then(|v| v.parse().ok()).unwrap_or(30.0);
    if idle_min > 0.0 {
        manager.spawn_idle_reaper(std::time::Duration::from_secs((idle_min * 60.0) as u64));
    }
    if let Err(e) = manager.reconcile().await {
        tracing::warn!("reconcile failed: {e}");
    }
    manager.chaos_restore();
    portal_server::easyauth::spawn(manager.clone());
    let app = arm::router(manager).fallback(web::static_handler);
    let svc = ServiceBuilder::new().map_request(arm::normalize).service(app);
    let addr = std::env::var("PORTAL_ADDR").unwrap_or_else(|_| "127.0.0.1:8080".into());
    let listener = tokio::net::TcpListener::bind(&addr).await.expect("bind");
    tracing::info!("Local Azure Portal listening on http://{addr}");
    axum::serve(listener, axum::ServiceExt::into_make_service(svc)).await.unwrap();
}
