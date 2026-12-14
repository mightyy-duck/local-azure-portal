//! Needs Docker + the Functions node image (~600 MB). cargo test -p portal-server --test functions_e2e
mod common;
use common::*;
use serde_json::json;
use std::io::Write;

const HOST_JSON: &str = r#"{"version":"2.0"}"#;
const FN_JSON: &str = r#"{"bindings":[{"authLevel":"anonymous","type":"httpTrigger","direction":"in","name":"req","methods":["get","post"],"route":"hello"},{"type":"http","direction":"out","name":"res"}]}"#;
const INDEX_JS: &str = r#"module.exports = async function (context, req) {
  context.log("hello invoked");
  context.res = { body: (process.env.GREETING || "Hello") + ", " + (req.query.name || "world") };
};"#;

async fn put_file(a: &App, d: &str, path: &str, body: &str) {
    let (c, _) = a.raw("PUT", &format!("{d}/file?path={path}&restart=false"), "text/plain", body.as_bytes().to_vec()).await;
    assert_eq!(c, 204, "put {path}");
}

async fn wait_function(a: &App, d: &str, name: &str) {
    for _ in 0..60 {
        let (c, _, v) = a.call("GET", &format!("{d}/functions"), None).await;
        if c == 200 && v.as_array().is_some_and(|l| l.iter().any(|f| f["name"] == name)) {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
    panic!("function {name} never appeared");
}

#[tokio::test]
async fn function_app_deploy_invoke_settings_flow() {
    let a = app();
    if a.manager.docker.ping().await.is_err() {
        eprintln!("SKIP: docker not available");
        return;
    }
    let base = format!("/subscriptions/{SUB}/resourcegroups/e2e-fn");
    a.call("PUT", &base, Some(json!({}))).await;
    let url = format!("{base}/providers/Microsoft.Web/sites/fn1");
    assert_eq!(a.call("PUT", &url, Some(json!({"properties":{"runtime":"cobol"}}))).await.0, 400);
    assert_eq!(a.call("PUT", &url, Some(json!({"properties":{"runtime":"node","runtimeVersion":"1"}}))).await.0, 400);
    let (c, h, v) = a.call("PUT", &url, Some(json!({"properties":{"runtime":"node"}}))).await;
    assert_eq!(c, 201, "{v}");
    let op = a.wait_op(&h).await;
    assert_eq!(op["status"], "Succeeded", "{op}");
    let d = format!("{url}/data");

    // write code into the volume (host not yet reloaded), then restart so it is discovered
    put_file(&a, &d, "host.json", HOST_JSON).await;
    put_file(&a, &d, "hello/function.json", FN_JSON).await;
    put_file(&a, &d, "hello/index.js", INDEX_JS).await;
    assert_eq!(a.raw("PUT", &format!("{d}/file?path=../evil"), "text/plain", b"x".to_vec()).await.0, 400);
    let (c, _, _) = a.call("POST", &format!("{url}/restart"), None).await;
    assert_eq!(c, 200);
    wait_function(&a, &d, "hello").await;

    let (_, _, fns) = a.call("GET", &format!("{d}/functions"), None).await;
    let f = fns.as_array().unwrap().iter().find(|f| f["name"] == "hello").unwrap();
    assert_eq!((f["trigger"].as_str(), f["route"].as_str()), (Some("httpTrigger"), Some("hello")), "{f}");

    let invoke = |q: &str| json!({"method":"GET","route":"hello","query":q});
    let (c, _, v) = a.call("POST", &format!("{d}/invoke"), Some(invoke("name=Tester"))).await;
    assert_eq!(c, 200, "{v}");
    assert_eq!((v["status"].as_u64(), v["body"].as_str()), (Some(200), Some("Hello, Tester")), "{v}");

    // files API
    let (_, _, list) = a.call("GET", &format!("{d}/files"), None).await;
    assert!(list.as_array().unwrap().iter().any(|f| f["path"] == "hello/index.js"), "{list}");
    let (c, body) = a.raw("GET", &format!("{d}/file?path=hello/index.js"), "text/plain", vec![]).await;
    assert_eq!(c, 200);
    assert!(String::from_utf8_lossy(&body).contains("hello invoked"));

    // app settings recreate the container; code (volume) must survive and the setting must apply
    let (c, _, v) = a.call("POST", &format!("{url}/configure"), Some(json!({"appSettings":{"GREETING":"Howdy"}}))).await;
    assert_eq!(c, 200, "{v}");
    wait_function(&a, &d, "hello").await;
    let (_, _, v) = a.call("POST", &format!("{d}/invoke"), Some(invoke("name=Tester"))).await;
    assert_eq!(v["body"], "Howdy, Tester", "{v}");
    assert_eq!(a.call("POST", &format!("{url}/configure"), Some(json!({"appSettings":{"bad name":"x"}}))).await.0, 400);

    // zip deploy overlays files and the host reloads
    let mut zip_bytes = Vec::new();
    {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(&mut zip_bytes));
        let o = zip::write::SimpleFileOptions::default();
        z.start_file("bye/function.json", o).unwrap();
        z.write_all(FN_JSON.replace("\"route\":\"hello\"", "\"route\":\"bye\"").as_bytes()).unwrap();
        z.start_file("bye/index.js", o).unwrap();
        z.write_all(b"module.exports = async (context) => { context.res = { body: 'bye' } }").unwrap();
        z.finish().unwrap();
    }
    let (c, body) = a.raw("POST", &format!("{d}/deploy"), "application/zip", zip_bytes).await;
    assert_eq!(c, 200, "{}", String::from_utf8_lossy(&body));
    wait_function(&a, &d, "bye").await;
    assert_eq!(a.raw("POST", &format!("{d}/deploy"), "application/zip", b"not a zip".to_vec()).await.0, 400);

    // stopped apps can still be browsed, without being started
    assert_eq!(a.call("POST", &format!("{url}/stop"), None).await.0, 200);
    let (c, _, list) = a.call("GET", &format!("{d}/files"), None).await;
    assert_eq!(c, 200);
    assert!(list.as_array().unwrap().iter().any(|f| f["path"] == "bye/index.js"), "{list}");
    let (_, _, r) = a.call("GET", &url, None).await;
    assert_eq!(r["properties"]["powerState"], "Stopped", "browsing must not start the app");

    let (_, _, k) = a.call("POST", &format!("{url}/listKeys"), None).await;
    assert!(k["keys"]["master"].as_str().unwrap().len() >= 32);
    assert_eq!(a.call("DELETE", &base, None).await.0, 200);
}
