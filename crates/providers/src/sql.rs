//! SQL Server (real engine, Developer edition) with a query-editor data plane over TDS (tiberius).
use crate::*;
use docker_driver::{free_port, LABEL_RESOURCE};
use futures_util::TryStreamExt;
use portal_core::Error;
use serde_json::json;
use std::time::{Duration, Instant};
use tiberius::{AuthMethod, Client, ColumnData, Config, QueryItem};
use tokio::net::TcpStream;
use tokio_util::compat::TokioAsyncWriteCompatExt;

pub struct SqlServer;
pub const TYPE: &str = "Microsoft.Sql/servers";
const MAX_ROWS: usize = 1000;

fn config(res: &Resource, database: Option<&str>) -> Config {
    let mut c = Config::new();
    let (host, port) = net::target(res, "mssql", port_prop(res, "main").unwrap_or(1433), 1433);
    c.host(host);
    c.port(port);
    c.authentication(AuthMethod::sql_server("sa", res.secret_str("password").unwrap_or_default()));
    c.trust_cert();
    if let Some(d) = database {
        c.database(d);
    }
    c
}

async fn connect(res: &Resource, database: Option<&str>) -> Result<Client<tokio_util::compat::Compat<TcpStream>>> {
    let cfg = config(res, database);
    let tcp = TcpStream::connect(cfg.get_addr()).await.map_err(|e| Error::Provider(format!("connect: {e}")))?;
    tcp.set_nodelay(true).ok();
    Client::connect(cfg, tcp.compat_write()).await.map_err(|e| Error::Provider(e.to_string()))
}

fn cell(d: &ColumnData<'static>) -> Value {
    use ColumnData::*;
    match d {
        Bit(v) => json!(v),
        U8(v) => json!(v),
        I16(v) => json!(v),
        I32(v) => json!(v),
        I64(v) => json!(v),
        F32(v) => json!(v),
        F64(v) => json!(v),
        String(v) => json!(v.as_deref()),
        Guid(v) => json!(v.map(|g| g.to_string())),
        Numeric(v) => json!(v.map(|n| n.to_string())),
        Binary(v) => json!(v.as_ref().map(|b| format!("0x{}", b.iter().map(|x| format!("{x:02X}")).collect::<std::string::String>()))),
        DateTime(_) | SmallDateTime(_) | Time(_) | Date(_) | DateTime2(_) | DateTimeOffset(_) => {
            let s = format!("{d:?}");
            // Prefer chrono formatting via FromSql
            use tiberius::FromSql;
            if let Ok(Some(v)) = chrono::NaiveDateTime::from_sql(d) {
                json!(v.format("%Y-%m-%d %H:%M:%S%.f").to_string())
            } else if let Ok(Some(v)) = chrono::NaiveDate::from_sql(d) {
                json!(v.to_string())
            } else if let Ok(Some(v)) = chrono::NaiveTime::from_sql(d) {
                json!(v.to_string())
            } else if let Ok(Some(v)) = chrono::DateTime::<chrono::Utc>::from_sql(d) {
                json!(v.to_rfc3339())
            } else {
                json!(s)
            }
        }
        Xml(v) => json!(v.as_ref().map(|x| x.to_string())),
    }
}

async fn run_query(res: &Resource, database: Option<&str>, sql: &str) -> Result<Value> {
    let started = Instant::now();
    let mut client = connect(res, database).await?;
    let mut stream = client.simple_query(sql).await.map_err(|e| Error::Invalid(e.to_string()))?;
    let mut sets: Vec<(Vec<String>, Vec<Value>, bool)> = vec![];
    while let Some(item) = stream.try_next().await.map_err(|e| Error::Invalid(e.to_string()))? {
        match item {
            QueryItem::Metadata(m) => sets.push((m.columns().iter().map(|c| c.name().to_string()).collect(), vec![], false)),
            QueryItem::Row(r) => {
                if let Some(set) = sets.last_mut() {
                    if set.1.len() < MAX_ROWS {
                        set.1.push(Value::Array(r.cells().map(|(_, d)| cell(d)).collect()));
                    } else {
                        set.2 = true;
                    }
                }
            }
        }
    }
    Ok(json!({
        "resultSets": sets.iter().map(|(c, r, t)| json!({"columns": c, "rows": r, "truncated": t})).collect::<Vec<_>>(),
        "elapsedMs": started.elapsed().as_millis() as u64,
    }))
}

fn ident(name: &str) -> Result<String> {
    if name.is_empty() || name.len() > 128 || name.chars().any(|c| c == ']' || c == '\0' || c.is_control()) {
        return Err(Error::Invalid(format!("invalid database name '{name}'")));
    }
    Ok(format!("[{name}]"))
}

#[async_trait]
impl ServiceProvider for SqlServer {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            resource_type: TYPE.into(),
            title: "SQL Server".into(),
            description: "Real Microsoft SQL Server (Developer edition) in a container, with a query editor.".into(),
            category: "Databases".into(),
            est_ram_mb: 2048,
            schema: json!({"type":"object","properties":{
                "version":{"type":"string","title":"Version","enum":["2022-latest","2019-latest"],"default":"2022-latest"}
            }}),
            eula: Some("I accept the SQL Server Developer edition license terms (EULA) from Microsoft.".into()),
        }
    }

    fn prepare(&self, res: &mut Resource, req: &Value) -> Result<()> {
        let v = req.get("version").and_then(|v| v.as_str()).unwrap_or("2022-latest");
        if !["2022-latest", "2019-latest"].contains(&v) {
            return Err(Error::Invalid(format!("unsupported SQL Server version '{v}'")));
        }
        res.set_prop("version", json!(v));
        res.set_prop("ports", json!({"main": free_port()}));
        // meets SQL Server password policy: upper, lower, digit, symbol, >= 8 chars
        res.set_secret("password", json!(format!("Aa1!{}", rand_secret(24))));
        Ok(())
    }

    fn containers(&self, res: &Resource) -> Vec<ContainerSpec> {
        vec![ContainerSpec {
            name: container_name(res, "mssql"),
            image: format!("mcr.microsoft.com/mssql/server:{}", res.prop_str("version").unwrap_or("2022-latest")),
            env: vec![
                ("ACCEPT_EULA".into(), "Y".into()),
                ("MSSQL_PID".into(), "Developer".into()),
                ("MSSQL_MEMORY_LIMIT_MB".into(), "1024".into()), // keep SQL Server from taking all RAM on small machines
                ("MSSQL_SA_PASSWORD".into(), res.secret_str("password").unwrap_or_default().into()),
            ],
            ports: vec![(port_prop(res, "main").unwrap_or(1433), 1433)],
            volumes: vec![(volume_name(res, "mssql"), "/var/opt/mssql".into())],
            memory_mb: Some(2048),
            labels: [(LABEL_RESOURCE.to_string(), res.id.clone())].into(),
            platform: Some("linux/amd64".into()),
            ..Default::default()
        }]
    }

    fn ready_port(&self, res: &Resource) -> Option<u16> {
        port_prop(res, "main")
    }

    /// SQL Server needs a while after the port opens: wait for a real login.
    async fn post_start(&self, res: &Resource) -> Result<()> {
        let mut last = String::new();
        for _ in 0..90 {
            match run_query(res, None, "SELECT 1").await {
                Ok(_) => return Ok(()),
                Err(e) => last = e.to_string(),
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
        Err(Error::Provider(format!("SQL Server did not accept logins: {last}")))
    }

    fn connection(&self, res: &Resource) -> ConnectionInfo {
        let p = port_prop(res, "main").unwrap_or(1433);
        let pw = res.secret_str("password").unwrap_or_default();
        let mut c = ConnectionInfo::default();
        c.endpoints.insert("server".into(), format!("localhost,{p}"));
        c.endpoints.insert("login".into(), "sa".into());
        c.keys.insert("sa password".into(), pw.into());
        c.connection_strings.insert("ADO.NET".into(), format!("Server=localhost,{p};User Id=sa;Password={pw};TrustServerCertificate=True;"));
        c.connection_strings.insert("JDBC".into(), format!("jdbc:sqlserver://localhost:{p};user=sa;password={pw};trustServerCertificate=true"));
        c.connection_strings.insert("ODBC".into(), format!("Driver={{ODBC Driver 18 for SQL Server}};Server=localhost,{p};UID=sa;PWD={pw};TrustServerCertificate=yes;"));
        c.connection_strings.insert("sqlcmd".into(), format!("sqlcmd -S localhost,{p} -U sa -P '{pw}' -C"));
        c
    }

    async fn data(&self, res: &Resource, req: DataRequest) -> Result<DataResponse> {
        let seg: Vec<&str> = req.path.split('/').filter(|s| !s.is_empty()).collect();
        match (seg.as_slice(), req.method.as_str()) {
            (["databases"], "GET") => {
                let r = run_query(res, None, "SELECT name, state_desc, create_date FROM sys.databases ORDER BY name").await?;
                Ok(DataResponse::json(200, &r["resultSets"][0]))
            }
            (["databases"], "POST") => {
                let b: Value = serde_json::from_slice(&req.body).map_err(|e| Error::Invalid(e.to_string()))?;
                let name = ident(b["name"].as_str().unwrap_or(""))?;
                run_query(res, None, &format!("CREATE DATABASE {name}")).await?;
                Ok(DataResponse::empty(201))
            }
            (["databases", db], "DELETE") => {
                let name = ident(db)?;
                run_query(res, None, &format!("ALTER DATABASE {name} SET SINGLE_USER WITH ROLLBACK IMMEDIATE; DROP DATABASE {name}")).await?;
                Ok(DataResponse::empty(204))
            }
            (["databases", db, "objects"], "GET") => {
                let r = run_query(
                    res,
                    Some(db),
                    "SELECT t.TABLE_SCHEMA, t.TABLE_NAME, t.TABLE_TYPE, c.COLUMN_NAME, c.DATA_TYPE, c.IS_NULLABLE \
                     FROM INFORMATION_SCHEMA.TABLES t LEFT JOIN INFORMATION_SCHEMA.COLUMNS c \
                     ON c.TABLE_SCHEMA=t.TABLE_SCHEMA AND c.TABLE_NAME=t.TABLE_NAME \
                     ORDER BY t.TABLE_SCHEMA, t.TABLE_NAME, c.ORDINAL_POSITION",
                )
                .await?;
                Ok(DataResponse::json(200, &r["resultSets"][0]))
            }
            // ---------- backup / restore (files live in the server's data volume) ----------
            (["backups"], "GET") => {
                run_query(res, None, "EXEC master.dbo.xp_create_subdir N'/var/opt/mssql/backup'").await?;
                let r = run_query(res, None, "EXEC master.dbo.xp_dirtree N'/var/opt/mssql/backup', 1, 1").await?;
                let files: Vec<Value> = r["resultSets"][0]["rows"].as_array().cloned().unwrap_or_default().iter()
                    .filter(|row| row[2] == json!(1) && row[0].as_str().is_some_and(|n| n.ends_with(".bak")))
                    .map(|row| row[0].clone()).collect();
                Ok(DataResponse::json(200, &json!(files)))
            }
            (["databases", db, "backup"], "POST") => {
                let name = ident(db)?;
                run_query(res, None, "EXEC master.dbo.xp_create_subdir N'/var/opt/mssql/backup'").await?;
                let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S");
                let file = format!("{}-{stamp}.bak", db.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect::<String>());
                run_query(res, None, &format!("BACKUP DATABASE {name} TO DISK = N'/var/opt/mssql/backup/{file}' WITH INIT, COMPRESSION")).await?;
                Ok(DataResponse::json(201, &json!({"file": file})))
            }
            (["restore"], "POST") => {
                let b: Value = serde_json::from_slice(&req.body).map_err(|e| Error::Invalid(e.to_string()))?;
                let file = b["file"].as_str().unwrap_or("");
                if file.is_empty() || !file.ends_with(".bak") || !file.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)) {
                    return Err(Error::Invalid("file must be a .bak name from the backup list".into()));
                }
                let target = b["name"].as_str().unwrap_or("");
                let t = ident(target)?;
                let path = format!("/var/opt/mssql/backup/{file}");
                let fl = run_query(res, None, &format!("RESTORE FILELISTONLY FROM DISK = N'{path}'")).await?;
                let set = &fl["resultSets"][0];
                let idx = |n: &str| set["columns"].as_array().and_then(|c| c.iter().position(|x| x == n)).unwrap_or(0);
                let (ln, ty) = (idx("LogicalName"), idx("Type"));
                let mut moves = String::new();
                for (i, row) in set["rows"].as_array().cloned().unwrap_or_default().iter().enumerate() {
                    let logical = row[ln].as_str().unwrap_or_default().replace('\'', "''");
                    let ext = if row[ty] == "L" { "ldf" } else if i == 0 { "mdf" } else { "ndf" };
                    let safe: String = target.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                    moves.push_str(&format!(", MOVE N'{logical}' TO N'/var/opt/mssql/data/{safe}_{i}.{ext}'"));
                }
                let replace = if b["overwrite"] == json!(true) { ", REPLACE" } else { "" };
                run_query(res, None, &format!("RESTORE DATABASE {t} FROM DISK = N'{path}' WITH RECOVERY{moves}{replace}")).await?;
                Ok(DataResponse::json(200, &json!({"restored": target})))
            }
            (["query"], "POST") => {
                let b: Value = serde_json::from_slice(&req.body).map_err(|e| Error::Invalid(e.to_string()))?;
                let sql = b["sql"].as_str().unwrap_or("");
                if sql.trim().is_empty() {
                    return Err(Error::Invalid("sql is empty".into()));
                }
                let db = b["database"].as_str().filter(|d| !d.is_empty());
                Ok(DataResponse::json(200, &run_query(res, db, sql).await?))
            }
            _ => Err(Error::NotFound(format!("data path '{}'", req.path))),
        }
    }
}
