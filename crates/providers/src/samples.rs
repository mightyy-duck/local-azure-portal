//! "Sample environment": one of every service in resource group `samples`, filled with example data.
use crate::{container_name, net, port_prop, DataRequest, Manager, ServiceProvider};
use portal_core::{Error, Resource, Result, DEFAULT_LOCATION, SUBSCRIPTION_ID};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

pub const GROUP: &str = "samples";

#[derive(Serialize)]
pub struct SampleItem {
    pub resource: String,
    pub status: String,
}

const SAMPLES: &[(&str, &str, bool)] = &[
    ("Microsoft.Cache/redis", "samplecache", false),
    ("Microsoft.Storage/storageAccounts", "samplestore", false),
    ("Microsoft.KeyVault/vaults", "samplevault", false),
    ("Microsoft.Sql/servers", "samplesql", true),
    ("Microsoft.DocumentDB/databaseAccounts", "samplecosmos", true),
];

impl Manager {
    /// Create the sample resources (skipping ones that exist) and seed new ones once they are ready.
    pub async fn load_samples(self: &Arc<Self>, accept_eula: bool) -> Result<Vec<SampleItem>> {
        if !accept_eula {
            return Err(Error::Invalid("loading the samples includes SQL Server and the Cosmos DB emulator: accept their license terms (acceptEula=true)".into()));
        }
        self.store.put_group(GROUP, DEFAULT_LOCATION, &[("purpose".to_string(), "sample data".to_string())].into())?;
        let mut out = vec![];
        for (rtype, name, eula) in SAMPLES {
            let id = portal_core::ids::resource_id(SUBSCRIPTION_ID, GROUP, rtype, name);
            if self.store.find_resource(&id)?.is_some() {
                out.push(SampleItem { resource: format!("{rtype}/{name}"), status: "exists".into() });
                continue;
            }
            let props = if *eula { json!({"acceptEula": true}) } else { json!({}) };
            match self.put_resource(SUBSCRIPTION_ID, GROUP, rtype, name, &json!({"properties": props, "tags": {"sample": "true"}})).await {
                Ok(_) => {
                    let (this, rid, rt) = (self.clone(), id.clone(), rtype.to_string());
                    tokio::spawn(async move { this.seed_when_ready(&rid, &rt).await });
                    out.push(SampleItem { resource: format!("{rtype}/{name}"), status: "creating".into() });
                }
                Err(e) => out.push(SampleItem { resource: format!("{rtype}/{name}"), status: format!("failed: {e}") }),
            }
        }
        Ok(out)
    }

    async fn seed_when_ready(self: &Arc<Self>, id: &str, rtype: &str) {
        for _ in 0..600 {
            match self.store.find_resource(id) {
                Ok(Some(r)) if r.state() == portal_core::ProvisioningState::Succeeded => break,
                Ok(Some(r)) if r.state() == portal_core::ProvisioningState::Failed => return,
                Ok(Some(_)) => tokio::time::sleep(Duration::from_secs(2)).await,
                _ => return,
            }
        }
        let Ok(res) = self.store.get_resource(id) else { return };
        let Ok(provider) = self.provider(rtype) else { return };
        let op = self.store.start_operation(id, "seed sample data").ok();
        self.emit_progress(id, "Loading sample data");
        let r = seed(provider.as_ref(), &res).await;
        if let Some(op) = op {
            let _ = self.store.finish_operation(&op.id, r.is_ok(), &r.as_ref().err().map(|e| e.to_string()).unwrap_or_default());
            if let Ok(o) = self.store.get_operation(&op.id) {
                self.emit_op(id, &o);
            }
        }
    }
}

async fn dp(p: &dyn ServiceProvider, res: &Resource, method: &str, path: &str, ct: Option<&str>, body: Value) -> Result<()> {
    let bytes = match &body {
        Value::Null => vec![],
        Value::String(s) => s.clone().into_bytes(),
        v => v.to_string().into_bytes(),
    };
    let r = p
        .data(res, DataRequest { method: method.into(), path: path.into(), query: HashMap::new(), content_type: ct.map(String::from), body: bytes })
        .await?;
    if r.status >= 400 && r.status != 409 {
        return Err(Error::Provider(format!("{method} {path} returned {}: {}", r.status, String::from_utf8_lossy(&r.body).chars().take(200).collect::<String>())));
    }
    Ok(())
}
async fn dpq(p: &dyn ServiceProvider, res: &Resource, method: &str, path: &str, query: &[(&str, &str)], ct: &str, body: &str) -> Result<()> {
    let r = p
        .data(res, DataRequest { method: method.into(), path: path.into(), query: query.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), content_type: Some(ct.into()), body: body.as_bytes().to_vec() })
        .await?;
    if r.status >= 400 && r.status != 409 {
        return Err(Error::Provider(format!("{method} {path} returned {}", r.status)));
    }
    Ok(())
}

async fn seed(p: &dyn ServiceProvider, res: &Resource) -> Result<()> {
    match res.rtype.to_lowercase().as_str() {
        "microsoft.storage/storageaccounts" => {
            for c in ["documents", "images"] {
                dp(p, res, "PUT", &format!("containers/{c}"), None, Value::Null).await?;
            }
            let blobs: [(&str, &str, &str, &str); 4] = [
                ("documents", "hello.txt", "text/plain", "Hello from the Local Azure Portal sample data!\n"),
                ("documents", "data/products.json", "application/json", r#"[{"id":1,"name":"Widget","price":9.99},{"id":2,"name":"Gadget","price":24.5},{"id":3,"name":"Gizmo","price":4.25}]"#),
                ("documents", "data/customers.csv", "text/csv", "id,name,city\n1,Ada,London\n2,Grace,New York\n3,Linus,Helsinki\n"),
                ("images", "logo.svg", "image/svg+xml", r##"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="120"><rect width="120" height="120" rx="16" fill="#0f6cbd"/><text x="60" y="72" font-size="40" text-anchor="middle" fill="#fff">LAP</text></svg>"##),
            ];
            for (c, name, ct, body) in blobs {
                dpq(p, res, "PUT", &format!("containers/{c}/blob"), &[("name", name)], ct, body).await?;
            }
            dp(p, res, "PUT", "queues/orders", None, Value::Null).await?;
            for m in ["order-1001: 2x Widget", "order-1002: 1x Gadget", "order-1003: 5x Gizmo"] {
                dpq(p, res, "POST", "queues/orders/messages", &[], "text/plain", m).await?;
            }
            dp(p, res, "PUT", "tables/customers", None, Value::Null).await?;
            for (rk, name, city) in [("1", "Ada Lovelace", "London"), ("2", "Grace Hopper", "New York"), ("3", "Linus Torvalds", "Helsinki")] {
                dp(p, res, "POST", "tables/customers/entities", Some("application/json"), json!({"PartitionKey": "customers", "RowKey": rk, "Name": name, "City": city})).await?;
            }
        }
        "microsoft.keyvault/vaults" => {
            let j = Some("application/json");
            dp(p, res, "PUT", "secrets/db-connection", j, json!({"value": "Server=localhost,1433;Database=shop;User Id=sa;Password=<sample>", "contentType": "text/plain", "tags": {"sample": "true"}})).await?;
            dp(p, res, "PUT", "secrets/api-key", j, json!({"value": "sample-api-key-0123456789", "tags": {"sample": "true"}})).await?;
            dp(p, res, "POST", "keys/signing-key/create", j, json!({"kty": "RSA", "key_size": 2048})).await?;
            dp(p, res, "POST", "certificates/web-cert/create", j, json!({"policy": {
                "key_props": {"exportable": true, "kty": "RSA", "key_size": 2048, "reuse_key": false},
                "secret_props": {"contentType": "application/x-pkcs12"},
                "x509_props": {"subject": "CN=sample.local", "validity_months": 12}, "issuer": {"name": "Self"}}})).await?;
        }
        "microsoft.sql/servers" => {
            let j = Some("application/json");
            dp(p, res, "POST", "databases", j, json!({"name": "shop"})).await?;
            let sql = "IF OBJECT_ID('dbo.Customers') IS NULL BEGIN \
              CREATE TABLE dbo.Customers(Id INT PRIMARY KEY, Name NVARCHAR(100) NOT NULL, City NVARCHAR(100)); \
              CREATE TABLE dbo.Products(Id INT PRIMARY KEY, Name NVARCHAR(100) NOT NULL, Price DECIMAL(10,2) NOT NULL); \
              CREATE TABLE dbo.Orders(Id INT PRIMARY KEY, CustomerId INT NOT NULL REFERENCES dbo.Customers(Id), ProductId INT NOT NULL REFERENCES dbo.Products(Id), Quantity INT NOT NULL, OrderedAt DATETIME2 NOT NULL); \
              INSERT dbo.Customers VALUES (1,N'Ada Lovelace',N'London'),(2,N'Grace Hopper',N'New York'),(3,N'Linus Torvalds',N'Helsinki'); \
              INSERT dbo.Products VALUES (1,N'Widget',9.99),(2,N'Gadget',24.50),(3,N'Gizmo',4.25); \
              INSERT dbo.Orders VALUES (1001,1,1,2,'2026-01-05 09:30'),(1002,2,2,1,'2026-01-06 14:10'),(1003,3,3,5,'2026-01-07 11:45'); \
              END; \
              IF OBJECT_ID('dbo.OrderSummary') IS NULL EXEC('CREATE VIEW dbo.OrderSummary AS SELECT o.Id, c.Name AS Customer, p.Name AS Product, o.Quantity, o.Quantity*p.Price AS Total FROM dbo.Orders o JOIN dbo.Customers c ON c.Id=o.CustomerId JOIN dbo.Products p ON p.Id=o.ProductId');";
            dp(p, res, "POST", "query", j, json!({"database": "shop", "sql": sql})).await?;
        }
        "microsoft.documentdb/databaseaccounts" => {
            let j = Some("application/json");
            dp(p, res, "POST", "databases", j, json!({"id": "shop"})).await?;
            dp(p, res, "POST", "databases/shop/containers", j, json!({"id": "orders", "partitionKeyPath": "/customerId"})).await?;
            dp(p, res, "POST", "databases/shop/containers", j, json!({"id": "products", "partitionKeyPath": "/category"})).await?;
            for (id, cust, product, qty) in [("o1001", "ada", "Widget", 2), ("o1002", "grace", "Gadget", 1), ("o1003", "linus", "Gizmo", 5)] {
                dp(p, res, "POST", "databases/shop/containers/orders/items", j, json!({"id": id, "customerId": cust, "product": product, "quantity": qty, "status": "shipped"})).await?;
            }
            for (id, cat, name, price) in [("p1", "tools", "Widget", 9.99), ("p2", "electronics", "Gadget", 24.5), ("p3", "toys", "Gizmo", 4.25)] {
                dp(p, res, "POST", "databases/shop/containers/products/items", j, json!({"id": id, "category": cat, "name": name, "price": price})).await?;
            }
        }
        "microsoft.cache/redis" => seed_redis(res).await?,
        _ => {}
    }
    Ok(())
}

/// Minimal RESP client: enough to AUTH and run a few commands.
async fn seed_redis(res: &Resource) -> Result<()> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let (host, port) = net::target(res, "main", port_prop(res, "main").unwrap_or(6379), 6379);
    let _ = container_name; // (name resolution happens inside net::target)
    let mut s = tokio::net::TcpStream::connect((host.as_str(), port)).await.map_err(|e| Error::Provider(e.to_string()))?;
    let pw = res.secret_str("password").unwrap_or_default();
    let cmds: Vec<Vec<&str>> = vec![
        vec!["AUTH", pw],
        vec!["SET", "greeting", "Hello from the sample data"],
        vec!["SET", "config:theme", "dark"],
        vec!["HSET", "user:1", "name", "Ada Lovelace", "city", "London"],
        vec!["HSET", "user:2", "name", "Grace Hopper", "city", "New York"],
        vec!["DEL", "recent-orders"],
        vec!["RPUSH", "recent-orders", "order-1001", "order-1002", "order-1003"],
        vec!["ZADD", "leaderboard", "120", "ada", "95", "grace", "80", "linus"],
    ];
    for c in cmds {
        let mut buf = format!("*{}\r\n", c.len());
        for a in &c {
            buf.push_str(&format!("${}\r\n{}\r\n", a.len(), a));
        }
        s.write_all(buf.as_bytes()).await.map_err(|e| Error::Provider(e.to_string()))?;
        let mut r = [0u8; 256];
        let n = tokio::time::timeout(Duration::from_secs(5), s.read(&mut r)).await.map_err(|_| Error::Provider("redis timeout".into()))?.map_err(|e| Error::Provider(e.to_string()))?;
        if r[..n].first() == Some(&b'-') {
            return Err(Error::Provider(format!("redis: {}", String::from_utf8_lossy(&r[..n]).trim())));
        }
    }
    Ok(())
}
