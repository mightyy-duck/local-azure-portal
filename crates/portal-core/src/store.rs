use crate::{ids, model::*, Error, Result};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

pub struct Store {
    conn: Mutex<Connection>,
}

pub fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS resource_groups(
  name TEXT PRIMARY KEY COLLATE NOCASE, location TEXT NOT NULL, tags TEXT NOT NULL, created TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS resources(
  id TEXT PRIMARY KEY COLLATE NOCASE, rg TEXT NOT NULL COLLATE NOCASE, rtype TEXT NOT NULL COLLATE NOCASE,
  name TEXT NOT NULL, location TEXT NOT NULL, tags TEXT NOT NULL, properties TEXT NOT NULL,
  secrets TEXT NOT NULL, created TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS operations(
  id TEXT PRIMARY KEY, resource_id TEXT NOT NULL, kind TEXT NOT NULL, status TEXT NOT NULL,
  message TEXT NOT NULL, started TEXT NOT NULL, finished TEXT);
CREATE TABLE IF NOT EXISTS settings(k TEXT PRIMARY KEY, v TEXT NOT NULL);
"#;

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        Self::init(conn)
    }
    pub fn memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }
    fn init(conn: Connection) -> Result<Self> {
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self { conn: Mutex::new(conn) })
    }
    fn c(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().unwrap()
    }

    // ---- resource groups ----
    pub fn put_group(&self, name: &str, location: &str, tags: &BTreeMap<String, String>) -> Result<(ResourceGroup, bool)> {
        ids::validate_name(name)?;
        let c = self.c();
        let existing = c
            .query_row("SELECT 1 FROM resource_groups WHERE name=?1", [name], |_| Ok(()))
            .optional()?;
        if existing.is_some() {
            c.execute(
                "UPDATE resource_groups SET tags=?2 WHERE name=?1",
                params![name, serde_json::to_string(tags)?],
            )?;
        } else {
            c.execute(
                "INSERT INTO resource_groups VALUES(?1,?2,?3,?4)",
                params![name, location, serde_json::to_string(tags)?, now()],
            )?;
        }
        drop(c);
        Ok((self.get_group(name)?, existing.is_none()))
    }
    pub fn get_group(&self, name: &str) -> Result<ResourceGroup> {
        self.c()
            .query_row("SELECT name,location,tags,created FROM resource_groups WHERE name=?1", [name], group_row)
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("resource group '{name}'")))
    }
    pub fn list_groups(&self) -> Result<Vec<ResourceGroup>> {
        let c = self.c();
        let mut st = c.prepare("SELECT name,location,tags,created FROM resource_groups ORDER BY name")?;
        let rows = st.query_map([], group_row)?.collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }
    pub fn delete_group(&self, name: &str) -> Result<()> {
        self.get_group(name)?;
        let c = self.c();
        c.execute("DELETE FROM resources WHERE rg=?1", [name])?;
        c.execute("DELETE FROM resource_groups WHERE name=?1", [name])?;
        Ok(())
    }

    // ---- resources ----
    pub fn insert_resource(&self, r: &Resource) -> Result<()> {
        let c = self.c();
        let n = c.execute(
            "INSERT OR IGNORE INTO resources VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![
                r.id, r.resource_group, r.rtype, r.name, r.location,
                serde_json::to_string(&r.tags)?, r.properties.to_string(), r.secrets.to_string(), r.created
            ],
        )?;
        if n == 0 {
            return Err(Error::Conflict(format!("resource '{}' already exists", r.id)));
        }
        Ok(())
    }
    pub fn update_resource(&self, r: &Resource) -> Result<()> {
        let n = self.c().execute(
            "UPDATE resources SET tags=?2, properties=?3, secrets=?4 WHERE id=?1",
            params![r.id, serde_json::to_string(&r.tags)?, r.properties.to_string(), r.secrets.to_string()],
        )?;
        if n == 0 {
            return Err(Error::NotFound(r.id.clone()));
        }
        Ok(())
    }
    pub fn get_resource(&self, id: &str) -> Result<Resource> {
        self.find_resource(id)?.ok_or_else(|| Error::NotFound(id.to_string()))
    }
    pub fn find_resource(&self, id: &str) -> Result<Option<Resource>> {
        Ok(self.c().query_row(RES_SQL_ONE, [id], resource_row).optional()?)
    }
    pub fn list_resources(&self, rg: Option<&str>) -> Result<Vec<Resource>> {
        let c = self.c();
        let (sql, p): (&str, Vec<&str>) = match rg {
            Some(g) => (RES_SQL_RG, vec![g]),
            None => (RES_SQL_ALL, vec![]),
        };
        let mut st = c.prepare(sql)?;
        let rows = st
            .query_map(rusqlite::params_from_iter(p), resource_row)?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }
    pub fn delete_resource(&self, id: &str) -> Result<()> {
        self.c().execute("DELETE FROM resources WHERE id=?1", [id])?;
        Ok(())
    }

    // ---- operations ----
    pub fn start_operation(&self, resource_id: &str, kind: &str) -> Result<Operation> {
        let op = Operation {
            id: uuid::Uuid::new_v4().to_string(),
            resource_id: resource_id.into(),
            kind: kind.into(),
            status: "InProgress".into(),
            message: String::new(),
            started: now(),
            finished: None,
        };
        self.c().execute(
            "INSERT INTO operations VALUES(?1,?2,?3,?4,?5,?6,NULL)",
            params![op.id, op.resource_id, op.kind, op.status, op.message, op.started],
        )?;
        Ok(op)
    }
    pub fn finish_operation(&self, id: &str, ok: bool, message: &str) -> Result<()> {
        self.c().execute(
            "UPDATE operations SET status=?2, message=?3, finished=?4 WHERE id=?1",
            params![id, if ok { "Succeeded" } else { "Failed" }, message, now()],
        )?;
        Ok(())
    }
    pub fn get_operation(&self, id: &str) -> Result<Operation> {
        self.c()
            .query_row(OP_SQL_ONE, [id], op_row)
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("operation {id}")))
    }
    pub fn list_operations(&self, limit: u32) -> Result<Vec<Operation>> {
        let c = self.c();
        let mut st = c.prepare(&format!(
            "SELECT id,resource_id,kind,status,message,started,finished FROM operations ORDER BY started DESC LIMIT {limit}"
        ))?;
        let rows = st.query_map([], op_row)?.collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }
    /// Mark operations left InProgress by a previous process as failed.
    pub fn fail_stale_operations(&self) -> Result<()> {
        self.c().execute(
            "UPDATE operations SET status='Failed', message='interrupted by restart', finished=?1 WHERE status='InProgress'",
            [now()],
        )?;
        Ok(())
    }

    // ---- settings ----
    pub fn get_setting(&self, k: &str) -> Result<Option<String>> {
        Ok(self.c().query_row("SELECT v FROM settings WHERE k=?1", [k], |r| r.get(0)).optional()?)
    }
    pub fn set_setting(&self, k: &str, v: &str) -> Result<()> {
        self.c().execute("INSERT INTO settings VALUES(?1,?2) ON CONFLICT(k) DO UPDATE SET v=?2", params![k, v])?;
        Ok(())
    }
}

const RES_COLS: &str = "id,rg,rtype,name,location,tags,properties,secrets,created";
const RES_SQL_ONE: &str = "SELECT id,rg,rtype,name,location,tags,properties,secrets,created FROM resources WHERE id=?1";
const RES_SQL_RG: &str = "SELECT id,rg,rtype,name,location,tags,properties,secrets,created FROM resources WHERE rg=?1 ORDER BY name";
const RES_SQL_ALL: &str = "SELECT id,rg,rtype,name,location,tags,properties,secrets,created FROM resources ORDER BY name";
const OP_SQL_ONE: &str = "SELECT id,resource_id,kind,status,message,started,finished FROM operations WHERE id=?1";
#[allow(dead_code)]
const _: &str = RES_COLS;

fn group_row(r: &Row) -> rusqlite::Result<ResourceGroup> {
    let tags: String = r.get(2)?;
    Ok(ResourceGroup {
        name: r.get(0)?,
        location: r.get(1)?,
        tags: serde_json::from_str(&tags).unwrap_or_default(),
        created: r.get(3)?,
    })
}
fn resource_row(r: &Row) -> rusqlite::Result<Resource> {
    let tags: String = r.get(5)?;
    let props: String = r.get(6)?;
    let secrets: String = r.get(7)?;
    Ok(Resource {
        id: r.get(0)?,
        resource_group: r.get(1)?,
        rtype: r.get(2)?,
        name: r.get(3)?,
        location: r.get(4)?,
        tags: serde_json::from_str(&tags).unwrap_or_default(),
        properties: serde_json::from_str(&props).unwrap_or(json!({})),
        secrets: serde_json::from_str::<Value>(&secrets).unwrap_or(json!({})),
        created: r.get(8)?,
    })
}
fn op_row(r: &Row) -> rusqlite::Result<Operation> {
    Ok(Operation {
        id: r.get(0)?,
        resource_id: r.get(1)?,
        kind: r.get(2)?,
        status: r.get(3)?,
        message: r.get(4)?,
        started: r.get(5)?,
        finished: r.get(6)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ids::resource_id, SUBSCRIPTION_ID};

    fn res(name: &str) -> Resource {
        Resource {
            id: resource_id(SUBSCRIPTION_ID, "rg1", "Microsoft.Cache/redis", name),
            name: name.into(),
            rtype: "Microsoft.Cache/redis".into(),
            location: "local".into(),
            resource_group: "rg1".into(),
            tags: Default::default(),
            properties: json!({"provisioningState":"Creating"}),
            secrets: json!({"k":"v"}),
            created: now(),
        }
    }

    #[test]
    fn group_and_resource_crud() {
        let s = Store::memory().unwrap();
        let (_, created) = s.put_group("rg1", "local", &Default::default()).unwrap();
        assert!(created);
        let (_, created) = s.put_group("RG1", "local", &Default::default()).unwrap();
        assert!(!created, "names are case-insensitive");
        s.insert_resource(&res("r1")).unwrap();
        assert!(matches!(s.insert_resource(&res("r1")), Err(Error::Conflict(_))));
        let got = s.get_resource(&res("r1").id.to_uppercase()).unwrap();
        assert_eq!(got.secret_str("k"), Some("v"));
        assert_eq!(s.list_resources(Some("rg1")).unwrap().len(), 1);
        s.delete_group("rg1").unwrap();
        assert!(s.list_resources(None).unwrap().is_empty());
    }

    #[test]
    fn operations() {
        let s = Store::memory().unwrap();
        let op = s.start_operation("x", "create").unwrap();
        s.finish_operation(&op.id, true, "ok").unwrap();
        assert_eq!(s.get_operation(&op.id).unwrap().status, "Succeeded");
    }
}
