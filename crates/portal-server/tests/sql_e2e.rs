//! Needs Docker + the SQL Server image (~1.5 GB). cargo test -p portal-server --test sql_e2e
mod common;
use common::*;
use serde_json::json;

#[tokio::test]
async fn sql_server_query_editor_flow() {
    let a = app();
    if a.manager.docker.ping().await.is_err() {
        eprintln!("SKIP: docker not available");
        return;
    }
    let base = format!("/subscriptions/{SUB}/resourcegroups/e2e-sql");
    a.call("PUT", &base, Some(json!({}))).await;
    let url = format!("{base}/providers/Microsoft.Sql/servers/sql1");
    // EULA must be accepted
    let (c, _, v) = a.call("PUT", &url, Some(json!({"properties":{}}))).await;
    assert_eq!(c, 400, "{v}");
    let (c, h, v) = a.call("PUT", &url, Some(json!({"properties":{"acceptEula":true}}))).await;
    assert_eq!(c, 201, "{v}");
    let op = a.wait_op(&h).await;
    assert_eq!(op["status"], "Succeeded", "{op}");
    let d = format!("{url}/data");

    let (c, _, v) = a.call("POST", &format!("{d}/databases"), Some(json!({"name":"shop"}))).await;
    assert_eq!(c, 201, "{v}");
    let q = |db: &str, sql: &str| json!({"database": db, "sql": sql});
    let (c, _, v) = a.call("POST", &format!("{d}/query"), Some(q("shop",
        "CREATE TABLE items(id INT PRIMARY KEY, name NVARCHAR(50), price DECIMAL(10,2), added DATETIME2, ok BIT); \
         INSERT INTO items VALUES (1, N'Widget', 9.99, '2024-05-01 10:30:00', 1), (2, NULL, 0.5, '2024-05-02', 0);"))).await;
    assert_eq!(c, 200, "{v}");
    let (c, _, v) = a.call("POST", &format!("{d}/query"), Some(q("shop", "SELECT * FROM items ORDER BY id; SELECT COUNT(*) AS n FROM items"))).await;
    assert_eq!(c, 200, "{v}");
    let sets = v["resultSets"].as_array().unwrap();
    assert_eq!(sets.len(), 2, "{v}");
    assert_eq!(sets[0]["columns"], json!(["id", "name", "price", "added", "ok"]));
    assert_eq!(sets[0]["rows"][0][1], "Widget");
    assert_eq!(sets[0]["rows"][0][2], "9.99");
    assert_eq!(sets[0]["rows"][0][3], "2024-05-01 10:30:00");
    assert_eq!(sets[0]["rows"][0][4], true);
    assert!(sets[0]["rows"][1][1].is_null());
    assert_eq!(sets[1]["rows"][0][0], 2);

    // errors surface as 400 with the server message
    let (c, _, v) = a.call("POST", &format!("{d}/query"), Some(q("shop", "SELECT * FROM nope"))).await;
    assert_eq!(c, 400, "{v}");
    assert!(v["error"]["message"].as_str().unwrap().contains("nope"));

    let (_, _, v) = a.call("GET", &format!("{d}/databases"), None).await;
    assert!(v["rows"].as_array().unwrap().iter().any(|r| r[0] == "shop"), "{v}");
    let (_, _, v) = a.call("GET", &format!("{d}/databases/shop/objects"), None).await;
    assert!(v["rows"].as_array().unwrap().iter().any(|r| r[1] == "items" && r[3] == "price"), "{v}");

    // backup -> list -> restore under a new name -> data is back
    let (c, _, v) = a.call("POST", &format!("{d}/databases/shop/backup"), None).await;
    assert_eq!(c, 201, "{v}");
    let file = v["file"].as_str().unwrap().to_string();
    let (_, _, v) = a.call("GET", &format!("{d}/backups"), None).await;
    assert!(v.as_array().unwrap().iter().any(|f| f == file.as_str()), "{v}");
    let (c, _, v) = a.call("POST", &format!("{d}/restore"), Some(json!({"file": file, "name": "shop_copy"}))).await;
    assert_eq!(c, 200, "{v}");
    let (_, _, v) = a.call("POST", &format!("{d}/query"), Some(q("shop_copy", "SELECT COUNT(*) FROM items"))).await;
    assert_eq!(v["resultSets"][0]["rows"][0][0], 2, "{v}");
    let (c, _, _) = a.call("POST", &format!("{d}/restore"), Some(json!({"file": "../etc/passwd", "name": "x"}))).await;
    assert_eq!(c, 400);
    assert_eq!(a.call("DELETE", &format!("{d}/databases/shop_copy"), None).await.0, 204);

    let (_, _, k) = a.call("POST", &format!("{url}/listKeys"), None).await;
    assert!(k["connection_strings"]["ODBC"].as_str().unwrap().contains("ODBC Driver 18"));
    assert!(k["connection_strings"]["ADO.NET"].as_str().unwrap().contains("TrustServerCertificate"));

    assert_eq!(a.call("DELETE", &format!("{d}/databases/shop"), None).await.0, 204);
    assert_eq!(a.call("DELETE", &base, None).await.0, 200);
}
