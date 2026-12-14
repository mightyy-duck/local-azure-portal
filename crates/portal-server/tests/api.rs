mod common;
use common::*;
use serde_json::json;

#[tokio::test]
async fn groups_crud_and_case_insensitive_paths() {
    let a = app();
    let (code, _, v) = a.call("PUT", &format!("/subscriptions/{SUB}/resourceGroups/rg1?api-version=2021-04-01"), Some(json!({"location":"local","tags":{"env":"dev"}}))).await;
    assert_eq!(code, 201);
    assert_eq!(v["name"], "rg1");
    let (code, _, _) = a.call("PUT", &format!("/subscriptions/{SUB}/resourcegroups/RG1"), Some(json!({}))).await;
    assert_eq!(code, 200);
    let (_, _, v) = a.call("GET", &format!("/SUBSCRIPTIONS/{SUB}/resourcegroups"), None).await;
    assert_eq!(v["value"].as_array().unwrap().len(), 1);
    let (code, _, _) = a.call("DELETE", &format!("/subscriptions/{SUB}/resourcegroups/rg1"), None).await;
    assert_eq!(code, 200);
    let (code, _, v) = a.call("GET", &format!("/subscriptions/{SUB}/resourcegroups/rg1"), None).await;
    assert_eq!(code, 404);
    assert_eq!(v["error"]["code"], "ResourceNotFound");
}

#[tokio::test]
async fn bad_subscription_and_unknown_type() {
    let a = app();
    let (code, _, _) = a.call("GET", "/subscriptions/nope/resourcegroups", None).await;
    assert_eq!(code, 404);
    a.call("PUT", &format!("/subscriptions/{SUB}/resourcegroups/g"), Some(json!({}))).await;
    let (code, _, v) = a.call("PUT", &format!("/subscriptions/{SUB}/resourcegroups/g/providers/Microsoft.Nope/things/x"), Some(json!({}))).await;
    assert_eq!(code, 404, "{v}");
}

#[tokio::test]
async fn catalog_lists_providers() {
    let a = app();
    let (_, _, v) = a.call("GET", "/api/catalog", None).await;
    assert!(v["value"].as_array().unwrap().iter().any(|p| p["resource_type"] == "Microsoft.Cache/redis"));
}

#[tokio::test]
async fn arm_discovery_and_headers() {
    let a = app();
    let (code, h, v) = a.call("GET", &format!("/subscriptions/{SUB}/providers?api-version=2021-04-01"), None).await;
    assert_eq!(code, 200);
    assert!(h.contains_key("x-ms-request-id") && h.contains_key("x-ms-correlation-request-id"));
    assert!(v["value"].as_array().unwrap().iter().any(|p| p["namespace"] == "Microsoft.Storage"));
    let (code, _, v) = a.call("POST", &format!("/subscriptions/{SUB}/providers/microsoft.keyvault/register"), None).await;
    assert_eq!((code, v["registrationState"].as_str()), (200, Some("Registered")));
    let (code, _, _) = a.call("GET", &format!("/subscriptions/{SUB}/providers/Microsoft.Nope"), None).await;
    assert_eq!(code, 404);
    let (_, _, v) = a.call("GET", "/tenants", None).await;
    assert_eq!(v["value"].as_array().unwrap().len(), 1);
    let (code, _, v) = a.call("POST", "/some-tenant/oauth2/v2.0/token", None).await;
    assert_eq!((code, v["token_type"].as_str()), (200, Some("Bearer")));
    let (code, _, v) = a.call("GET", "/metadata/endpoints?api-version=2020-01-01", None).await;
    assert_eq!(code, 200);
    assert!(v["resourceManager"].as_str().unwrap().starts_with("http://"));
}
