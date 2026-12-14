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
