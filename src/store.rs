mod vault;
use crate::crypto::{decrypt_password, encrypt_password};
use crate::models::{
    CodeSnippet, ConnectAs, ConnectMethod, DirectProtocol, DirectTargetType, HealthCheckRun,
    SavedConnection, SpoolEntry, SqlRecallEntry, VoadOptions, WorkspaceLayout,
};
use anyhow::Result;
use chrono::Utc;
use rusqlite::{params, Connection};
use std::path::PathBuf;
use std::sync::Mutex;
use uuid::Uuid;

pub struct UserStore {
    vault: std::sync::Arc<dyn vault::Vault>,
    pub(crate) conn: Mutex<Connection>,
    pub(crate) capture_internal:std::sync::atomic::AtomicBool,
    pub(crate) capture_error:Mutex<Option<String>>,
}

impl UserStore {
    pub fn open() -> Result<Self> {
        let dir = crate::paths::voad_data_dir();
        std::fs::create_dir_all(&dir)?;
        let db_path = dir.join("voad_user.db");
        Self::from_connection(Connection::open(db_path)?)
    }

    pub(crate) fn from_connection(conn: Connection) -> Result<Self> {
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS saved_connections (
                id TEXT PRIMARY KEY,
                payload TEXT NOT NULL,
                relative_position INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS sql_recall (
                id TEXT PRIMARY KEY,
                sql TEXT NOT NULL,
                name TEXT,
                connection_label TEXT NOT NULL,
                executed_at TEXT NOT NULL,
                elapsed_ms INTEGER NOT NULL,
                status TEXT NOT NULL,
                named INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS spool_log (
                id TEXT PRIMARY KEY,
                timestamp TEXT NOT NULL,
                session_label TEXT NOT NULL,
                sql TEXT NOT NULL,
                elapsed_ms INTEGER NOT NULL,
                status TEXT NOT NULL,
                rows_info TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS snippets (
                id TEXT PRIMARY KEY,
                category TEXT NOT NULL,
                name TEXT NOT NULL,
                description TEXT NOT NULL,
                body TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS favorites (
                id TEXT PRIMARY KEY,
                folder TEXT NOT NULL,
                schema_name TEXT NOT NULL,
                object_type TEXT NOT NULL,
                object_name TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS workspaces (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                payload TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS health_runs (
                run_id TEXT PRIMARY KEY,
                timestamp TEXT NOT NULL,
                database TEXT NOT NULL,
                payload TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS kv_settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS tc_locks (
                object_key TEXT PRIMARY KEY,
                schema_name TEXT NOT NULL,
                object_type TEXT NOT NULL,
                object_name TEXT NOT NULL,
                checked_out_by TEXT NOT NULL,
                checked_out_at TEXT NOT NULL,
                comment TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS tc_revisions (
                rev_id TEXT PRIMARY KEY,
                object_key TEXT NOT NULL,
                schema_name TEXT NOT NULL,
                object_type TEXT NOT NULL,
                object_name TEXT NOT NULL,
                revision_num INTEGER NOT NULL,
                author TEXT NOT NULL,
                commit_msg TEXT NOT NULL,
                ddl_text TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS ut_tests (
                id TEXT PRIMARY KEY,
                suite TEXT NOT NULL,
                name TEXT NOT NULL,
                description TEXT NOT NULL,
                sql_query TEXT NOT NULL,
                assertion_kind TEXT NOT NULL,
                expected_value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS auto_apps (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                description TEXT NOT NULL,
                steps_json TEXT NOT NULL,
                last_run TEXT,
                last_status TEXT
            );
            "#,
        )?;
        let store = Self {
            vault: std::sync::Arc::new(vault::System),
            conn: Mutex::new(conn),capture_internal:Default::default(),capture_error:Default::default(),
        };
        store.seed_defaults()?;
        if let Ok(opts)=store.get_options(){store.update_capture(&opts);}
        Ok(store)
    }

    fn seed_defaults(&self) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM saved_connections", [], |r| r.get(0))?;
        if count == 0 {
            let defaults = vec![
                SavedConnection {
                    id: "conn-sandbox-hr".into(),
                    user: "HR".into(),
                    database: "ORCL_SANDBOX".into(),
                    alias: "ORCL_SANDBOX (HR — Built-in Oracle Sandbox)".into(),
                    method: ConnectMethod::Tns,
                    connect_as: ConnectAs::Normal,
                    host: "sandbox.local".into(),
                    port: 1521,
                    target_type: DirectTargetType::ServiceName,
                    service_name: "ORCL_SANDBOX".into(),
                    sid: "ORCL".into(),
                    instance_name: "ORCL1".into(),
                    protocol: DirectProtocol::TCP,
                    ldap_descriptor: String::new(),
                    oracle_home: "Voad Pure-Rust Thin Client (No OCI Required)".into(),
                    wallet_path: String::new(),
                    save_password: false,
                    password: String::new(),
                    encrypted_password: None,
                    favorite: true,
                    auto_connect: false,
                    read_only: false,
                    color: "#2b6cb0".into(),
                    last_connect: Some(Utc::now().to_rfc3339()),
                    relative_position: 0,
                    custom_notes: "Built-in local Oracle-compatible sandbox with HR, SCOTT, SALES, SYS schemas".into(),
                },
                SavedConnection {
                    id: "conn-sandbox-sys".into(),
                    user: "SYS".into(),
                    database: "ORCL_SANDBOX".into(),
                    alias: "ORCL_SANDBOX (SYS as SYSDBA)".into(),
                    method: ConnectMethod::Tns,
                    connect_as: ConnectAs::SysDBA,
                    host: "sandbox.local".into(),
                    port: 1521,
                    target_type: DirectTargetType::ServiceName,
                    service_name: "ORCL_SANDBOX".into(),
                    sid: "ORCL".into(),
                    instance_name: "ORCL1".into(),
                    protocol: DirectProtocol::TCP,
                    ldap_descriptor: String::new(),
                    oracle_home: "Voad Pure-Rust Thin Client (No OCI Required)".into(),
                    wallet_path: String::new(),
                    save_password: false,
                    password: String::new(),
                    encrypted_password: None,
                    favorite: true,
                    auto_connect: false,
                    read_only: false,
                    color: "#c53030".into(),
                    last_connect: None,
                    relative_position: 1,
                    custom_notes: "DBA administrative sandbox session (red connection color coding)".into(),
                },
                SavedConnection {
                    id: "conn-direct-local".into(),
                    user: "SYSTEM".into(),
                    database: "127.0.0.1:1521/FREEPDB1".into(),
                    alias: "Oracle 23ai Free (Direct TCP)".into(),
                    method: ConnectMethod::Direct,
                    connect_as: ConnectAs::Normal,
                    host: "127.0.0.1".into(),
                    port: 1521,
                    target_type: DirectTargetType::ServiceName,
                    service_name: "FREEPDB1".into(),
                    sid: "FREE".into(),
                    instance_name: String::new(),
                    protocol: DirectProtocol::TCP,
                    ldap_descriptor: String::new(),
                    oracle_home: "Voad Pure-Rust Thin Client (No OCI Required)".into(),
                    wallet_path: String::new(),
                    save_password: false,
                    password: String::new(),
                    encrypted_password: None,
                    favorite: false,
                    auto_connect: false,
                    read_only: false,
                    color: "#2f855a".into(),
                    last_connect: None,
                    relative_position: 2,
                    custom_notes: "Direct TCP connection template for real Oracle Free/XE/19c/21c/23ai".into(),
                },
            ];
            for sc in defaults {
                let json = serde_json::to_string(&sc)?;
                conn.execute(
                    "INSERT INTO saved_connections (id, payload, relative_position) VALUES (?1, ?2, ?3)",
                    params![sc.id, json, sc.relative_position],
                )?;
            }
        }

        let tx = conn.transaction()?;
        let snippets_initialized = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM kv_settings WHERE key='snippets_initialized')",
            [],
            |row| row.get::<_, bool>(0),
        )?;
        let snip_count: i64 = tx.query_row("SELECT COUNT(*) FROM snippets", [], |r| r.get(0))?;
        if !snippets_initialized && snip_count == 0 {
            let snippets = vec![
                ("SQL Queries", "Top N Query (FETCH FIRST)", "Oracle 12c+ row limiting clause", "SELECT *\n  FROM employees\n ORDER BY salary DESC\n FETCH FIRST 10 ROWS ONLY;"),
                ("SQL Queries", "Hierarchical Query (CONNECT BY)", "Oracle org chart hierarchy", "SELECT LPAD(' ', 2 * (LEVEL - 1)) || first_name || ' ' || last_name AS org_tree,\n       employee_id, manager_id, salary\n  FROM employees\n START WITH manager_id IS NULL\nCONNECT BY PRIOR employee_id = manager_id;"),
                ("PL/SQL Blocks", "Anonymous PL/SQL + DBMS_OUTPUT", "Standard PL/SQL block with exception handler", "DECLARE\n  v_count NUMBER;\nBEGIN\n  SELECT COUNT(*) INTO v_count FROM employees;\n  DBMS_OUTPUT.PUT_LINE('Total employees: ' || v_count);\nEXCEPTION\n  WHEN OTHERS THEN\n    DBMS_OUTPUT.PUT_LINE('Error: ' || SQLERRM);\n    RAISE;\nEND;\n/"),
                ("PL/SQL Blocks", "Cursor FOR Loop", "Implicit cursor iteration", "BEGIN\n  FOR rec IN (SELECT department_id, department_name FROM departments ORDER BY 1) LOOP\n    DBMS_OUTPUT.PUT_LINE(rec.department_id || ' - ' || rec.department_name);\n  END LOOP;\nEND;\n/"),
                ("DBA Scripts", "Active Sessions & Blocking Locks", "Inspect V$SESSION and V$LOCK", "SELECT s.sid, s.serial#, s.username, s.status, s.program, s.machine, s.event\n  FROM v$session s\n WHERE s.username IS NOT NULL\n ORDER BY s.status, s.sid;"),
                ("DBA Scripts", "Tablespace Space Utilization", "Check free/used MB across tablespaces", "SELECT tablespace_name, status, contents, total_mb, used_mb, free_mb, pct_used\n  FROM dba_tablespace_usage_metrics\n ORDER BY pct_used DESC;"),
                ("DDL Templates", "Create Table with PK & Audit Columns", "Standard Oracle table DDL", "CREATE TABLE hr.audit_events (\n  event_id     NUMBER(12)    NOT NULL,\n  event_type   VARCHAR2(50)  NOT NULL,\n  payload      CLOB,\n  created_at   DATE          DEFAULT SYSDATE NOT NULL,\n  CONSTRAINT pk_audit_events PRIMARY KEY (event_id)\n);"),
                ("DDL Templates", "Create Trigger (BEFORE INSERT)", "Auto-populate sequence ID", "CREATE OR REPLACE TRIGGER hr.trg_audit_events_bi\nBEFORE INSERT ON hr.audit_events\nFOR EACH ROW\nBEGIN\n  IF :NEW.event_id IS NULL THEN\n    :NEW.event_id := seq_audit_events.NEXTVAL;\n  END IF;\nEND;\n/"),
            ];
            for (cat, name, desc, body) in snippets {
                tx.execute(
                    "INSERT INTO snippets (id, category, name, description, body) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![Uuid::new_v4().to_string(), cat, name, desc, body],
                )?;
            }
        }
        tx.execute("INSERT OR IGNORE INTO kv_settings (key, value) VALUES ('snippets_initialized', 'true')", [])?;
        tx.commit()?;
        Ok(())
    }

    pub fn list_connections(&self) -> Result<Vec<SavedConnection>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT payload FROM saved_connections ORDER BY relative_position ASC, id ASC",
        )?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        let mut list = Vec::new();
        for r in rows {
            if let Ok(mut sc) = serde_json::from_str::<SavedConnection>(&r?) {
                sc.password.clear();
                // Old versions saved by default. Require fresh consent, even on upgrade.
                if sc.encrypted_password.as_deref().is_some_and(|v| !v.starts_with("vault:")) {
                    sc.auto_connect = false;
                    sc.save_password = false;
                    sc.encrypted_password = None;
                }
                list.push(sc);
            }
        }
        Ok(list)
    }

    fn stored(conn: &Connection, id: &str) -> Result<Option<SavedConnection>> {
        use rusqlite::OptionalExtension;
        let json: Option<String> = conn.query_row(
            "SELECT payload FROM saved_connections WHERE id=?1", [id], |r| r.get(0)
        ).optional()?;
        Ok(json.map(|s| serde_json::from_str(&s)).transpose()?)
    }

    pub fn get_connection(&self, id: &str) -> Result<Option<SavedConnection>> {
        let mut item = Self::stored(&self.conn.lock().unwrap(), id)?;
        if let Some(sc) = &mut item {
            sc.password.clear();
            if let Some(reference) = sc.encrypted_password.as_deref().filter(|_| sc.save_password) {
                anyhow::ensure!(reference.starts_with("vault:"),
                    "Older login record. Re-enter the password and choose Save Pwd to migrate it to the OS password store.");
                sc.password = self.vault.read(reference).map_err(|_| anyhow::anyhow!(vault::UNAVAILABLE))?;
            }
        }
        Ok(item)
    }

    pub fn upsert_connection(&self, sc: SavedConnection) -> Result<SavedConnection> {
        Ok(self.upsert_connections(vec![sc])?.remove(0))
    }

    pub fn upsert_connections(&self, items: Vec<SavedConnection>) -> Result<Vec<SavedConnection>> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let mut created = Vec::new();
        let mut retired = Vec::new();
        // Stage new credentials under fresh keys. A failed import must leave old keys usable.
        let result = (|| -> Result<Vec<SavedConnection>> {
            let mut records = Vec::new();
            for mut sc in items {
                if sc.id.is_empty() {
                    sc.id = format!("conn-{}", Uuid::new_v4());
                }
                let old = Self::stored(&tx, &sc.id)?;
                let previous = old.as_ref().and_then(|r| r.encrypted_password.as_deref())
                    .filter(|v| v.starts_with("vault:"));
                sc.encrypted_password = if !sc.save_password {
                    sc.auto_connect = false;
                    None
                } else if !sc.password.is_empty() {
                    let key = format!("vault:{}", Uuid::new_v4());
                    self.vault.put(&key, &sc.password).map_err(|_| anyhow::anyhow!(vault::UNAVAILABLE))?;
                    created.push(key.clone());
                    Some(key)
                } else {
                    // Never accept references supplied by imports or another profile.
                    previous.filter(|k| Some(*k) == sc.encrypted_password.as_deref() &&
                        old.as_ref().is_some_and(|r| r.user == sc.user && r.method == sc.method &&
                            r.database == sc.database && r.protocol == sc.protocol && r.connect_as == sc.connect_as))
                        .map(str::to_owned)
                };
                if let Some(key) = previous.filter(|k| Some(*k) != sc.encrypted_password.as_deref()) {
                    retired.push(key.to_owned());
                }
                sc.password.clear();
                tx.execute(
                    "INSERT INTO saved_connections (id, payload, relative_position) VALUES (?1, ?2, ?3)
                     ON CONFLICT(id) DO UPDATE SET payload = excluded.payload, relative_position = excluded.relative_position",
                    params![sc.id, serde_json::to_string(&sc)?, sc.relative_position],
                )?;
                records.push(sc);
            }
            tx.commit()?;
            Ok(records)
        })();
        if result.is_err() {
            for key in created { let _ = self.vault.remove(&key); }
        } else {
            self.retire(&retired)?;
        }
        result
    }

    fn retire(&self, keys: &[String]) -> Result<()> {
        let mut failed = false;
        for key in keys {
            failed |= self.vault.remove(key).is_err();
        }
        anyhow::ensure!(!failed, "Old OS credentials could not be removed. Check VOAD entries in the OS password store.");
        Ok(())
    }

    pub fn update_login_flags(&self, id: &str, save_password: bool, auto_connect: bool) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let mut record = Self::stored(&conn,id)?.ok_or_else(|| anyhow::anyhow!("Missing login record"))?;
        record.save_password = save_password;
        record.auto_connect = auto_connect && save_password;
        record.password.clear();
        if (!save_password || record.encrypted_password.as_deref().is_some_and(|k| !k.starts_with("vault:")))
            && let Some(key) = record.encrypted_password.take().filter(|v| v.starts_with("vault:"))
        {
            self.retire(&[key])?;
        }
        conn.execute("UPDATE saved_connections SET payload=?1 WHERE id=?2", params![serde_json::to_string(&record)?, id])?;
        Ok(())
    }

    pub fn delete_connection(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        if let Some(key) = Self::stored(&conn,id)?.and_then(|r| r.encrypted_password).filter(|v| v.starts_with("vault:")) {
            self.retire(&[key])?;
        }
        conn.execute("DELETE FROM saved_connections WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn reorder_connections(&self, ordered_ids: &[String]) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        for (idx, id) in ordered_ids.iter().enumerate() {
            let mut stmt = conn.prepare("SELECT payload FROM saved_connections WHERE id = ?1")?;
            let mut rows = stmt.query(params![id])?;
            if let Some(row) = rows.next()? {
                let s: String = row.get(0)?;
                if let Ok(mut sc) = serde_json::from_str::<SavedConnection>(&s) {
                    sc.relative_position = idx as i32;
                    let json = serde_json::to_string(&sc)?;
                    conn.execute(
                        "UPDATE saved_connections SET payload = ?1, relative_position = ?2 WHERE id = ?3",
                        params![json, idx as i32, id],
                    )?;
                }
            }
        }
        Ok(())
    }

    pub fn export_connections(&self, passphrase: Option<&str>) -> Result<Vec<SavedConnection>> {
        anyhow::ensure!(passphrase.is_some_and(|p| !p.trim().is_empty()), "An export passphrase is required");
        let list = self.list_connections()?;
        let mut out = Vec::with_capacity(list.len());
        for sc in list {
            let mut full = self.get_connection(&sc.id)?.unwrap_or(sc);
            full.encrypted_password = None;
            if full.save_password && !full.password.is_empty() {
                full.encrypted_password = Some(encrypt_password(&full.password, passphrase)?);
            }
            full.password = String::new();
            out.push(full);
        }
        Ok(out)
    }

    pub fn import_connections(
        &self,
        items: Vec<SavedConnection>,
        passphrase: Option<&str>,
    ) -> Result<usize> {
        let mut items = items;
        for sc in &mut items {
            sc.password.clear();
            sc.auto_connect = false;
            if let Some(enc) = sc.encrypted_password.take().filter(|_| sc.save_password) {
                anyhow::ensure!(enc.starts_with("enc:v1:") && passphrase.is_some_and(|p| !p.trim().is_empty()),
                    "A password export and its passphrase are required");
                sc.password = decrypt_password(&enc, passphrase)?;
            } else {
                sc.save_password = false;
            }
        }
        Ok(self.upsert_connections(items)?.len())
    }

    pub fn add_sql_recall(
        &self,
        sql: &str,
        connection_label: &str,
        elapsed_ms: u64,
        status: &str,
        name: Option<String>,
    ) -> Result<SqlRecallEntry> {
        let entry = SqlRecallEntry {
            id: Uuid::new_v4().to_string(),
            sql: sql.to_string(),
            name: name.clone(),
            connection_label: connection_label.to_string(),
            executed_at: Utc::now().to_rfc3339(),
            elapsed_ms,
            status: status.to_string(),
            named: name.is_some(),
        };
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO sql_recall (id, sql, name, connection_label, executed_at, elapsed_ms, status, named)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                entry.id,
                entry.sql,
                entry.name,
                entry.connection_label,
                entry.executed_at,
                entry.elapsed_ms as i64,
                entry.status,
                if entry.named { 1 } else { 0 }
            ],
        )?;
        Ok(entry)
    }

    pub fn list_sql_recall(&self, named_only: bool, filter: Option<&str>) -> Result<Vec<SqlRecallEntry>> {
        let conn = self.conn.lock().unwrap();
        let sql = if named_only {
            "SELECT id, sql, name, connection_label, executed_at, elapsed_ms, status, named FROM sql_recall WHERE named = 1 ORDER BY executed_at DESC LIMIT 200"
        } else {
            "SELECT id, sql, name, connection_label, executed_at, elapsed_ms, status, named FROM sql_recall ORDER BY executed_at DESC LIMIT 200"
        };
        let mut stmt = conn.prepare(sql)?;
        let rows = stmt.query_map([], |r| {
            Ok(SqlRecallEntry {
                id: r.get(0)?,
                sql: r.get(1)?,
                name: r.get(2)?,
                connection_label: r.get(3)?,
                executed_at: r.get(4)?,
                elapsed_ms: r.get::<_, i64>(5)? as u64,
                status: r.get(6)?,
                named: r.get::<_, i64>(7)? != 0,
            })
        })?;
        let q = filter.unwrap_or("").to_lowercase();
        let mut out = Vec::new();
        for r in rows {
            let item = r?;
            if q.is_empty()
                || item.sql.to_lowercase().contains(&q)
                || item.name.as_deref().unwrap_or("").to_lowercase().contains(&q)
            {
                out.push(item);
            }
        }
        Ok(out)
    }

    pub fn name_sql_recall(&self, id: &str, name: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE sql_recall SET name = ?1, named = 1 WHERE id = ?2",
            params![name, id],
        )?;
        Ok(())
    }

    pub fn delete_sql_recall(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM sql_recall WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn add_spool(
        &self,
        session_label: &str,
        sql: &str,
        elapsed_ms: u64,
        status: &str,
        rows_info: &str,
    ) -> Result<SpoolEntry> {
        let sql=if crate::db::monitor::sensitive(sql){"-- Credential statement omitted"}else{sql};
        let entry = SpoolEntry {
            id: Uuid::new_v4().to_string(),
            timestamp: Utc::now().format("%Y-%m-%d %H:%M:%S%.3f").to_string(),
            session_label: session_label.to_string(),
            sql: sql.to_string(),
            elapsed_ms,
            status: status.to_string(),
            rows_info: rows_info.to_string(),
        };
        let conn = self.conn.lock().unwrap();
        let opts = self.get_options_locked(&conn)?;
        if opts.spool_sql_to_screen {
            conn.execute(
            "INSERT INTO spool_log (id, timestamp, session_label, sql, elapsed_ms, status, rows_info)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                entry.id,
                entry.timestamp,
                entry.session_label,
                entry.sql,
                entry.elapsed_ms as i64,
                entry.status,
                entry.rows_info
            ],
        )?;
        }
        if opts.spool_sql_to_file {
            let path = opts.spool_file_path.trim();
            anyhow::ensure!(!path.is_empty(), "Spool file path is empty");
            let path =
                if let Some(rest) = path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")) {
                    dirs::home_dir()
                        .ok_or_else(|| anyhow::anyhow!("Home directory unavailable"))?
                        .join(rest)
                } else {
                    PathBuf::from(path)
                };
            use std::io::Write;
            if let Ok(meta)=path.symlink_metadata(){
                anyhow::ensure!(meta.is_file(),"Choose a regular file to record SQL.");
            }
            // Keep the lock through formatting, the write and any archive rename.
            let open=||->Result<std::fs::File>{
                let file=std::fs::OpenOptions::new().create(true).read(true).append(true).open(&path)?;
                file.try_lock().map_err(|e|anyhow::anyhow!("Cannot lock the spool log. Choose another file or retry. {e}"))?;
                Ok(file)
            };
            let mut file=open()?;
            if opts.spool_rotate_mb>0 && file.metadata()?.len()>=u64::from(opts.spool_rotate_mb)*1024*1024{
                let suffix=path.extension().and_then(|s|s.to_str()).unwrap_or("log");
                let archive=path.with_extension(format!("{}-{}.{}",Utc::now().format("%Y%m%d-%H%M%S"),Uuid::new_v4().simple(),suffix));
                std::fs::rename(&path,archive)?;
                file=open()?;
            }
            let elapsed=if opts.spool_hide_elapsed{String::new()}else{format!(" ({} ms)",entry.elapsed_ms)};
            let rows=if opts.spool_hide_rows{""}else{entry.rows_info.as_str()};
            writeln!(file,"-- [{}] {}{} [{}] {}\n{}\n",entry.timestamp,entry.session_label.replace(['\r','\n']," "),elapsed,entry.status,rows,entry.sql)?;
        }
        Ok(entry)
    }

    #[cfg(test)]
    pub fn list_spool(&self) -> Result<Vec<SpoolEntry>> {
        self.spool_page("", 0, 300)
    }
    #[cfg(test)]
    pub fn spool_page(&self, filter: &str, offset: usize, limit: usize) -> Result<Vec<SpoolEntry>> {
        self.spool_filtered(filter,"",0,offset,limit)
    }
    pub fn spool_filtered(&self, filter: &str, session:&str, min_ms:u64, offset: usize, limit: usize) -> Result<Vec<SpoolEntry>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, timestamp, session_label, sql, elapsed_ms, status, rows_info FROM spool_log
             WHERE (?1='' OR instr(lower(sql||' '||session_label||' '||status), lower(?1))>0)
             AND (?4='' OR session_label=?4) AND elapsed_ms>=?5
             ORDER BY rowid DESC LIMIT ?2 OFFSET ?3",
        )?;
        let rows = stmt.query_map(params![filter, limit, offset,session,min_ms], |r| {
            Ok(SpoolEntry {
                id: r.get(0)?,
                timestamp: r.get(1)?,
                session_label: r.get(2)?,
                sql: r.get(3)?,
                elapsed_ms: r.get::<_, i64>(4)? as u64,
                status: r.get(5)?,
                rows_info: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn clear_selected_spool(&self,ids:&std::collections::BTreeSet<String>)->Result<()> {
        anyhow::ensure!(!ids.is_empty(),"Select the entries to remove first.");
        let mut conn=self.conn.lock().unwrap();
        let tx=conn.transaction()?;
        {
            let mut delete=tx.prepare("DELETE FROM spool_log WHERE id=?1")?;
            for id in ids {delete.execute([id])?;}
        }
        tx.commit()?;
        Ok(())
    }

    pub fn clear_spool(&self) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM spool_log", [])?;
        Ok(())
    }

    pub fn list_snippets(&self) -> Result<Vec<CodeSnippet>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id, category, name, description, body FROM snippets ORDER BY category, name")?;
        let rows = stmt.query_map([], |r| {
            Ok(CodeSnippet {
                id: r.get(0)?,
                category: r.get(1)?,
                name: r.get(2)?,
                description: r.get(3)?,
                body: r.get(4)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn upsert_snippet(&self, mut s: CodeSnippet) -> Result<CodeSnippet> {
        if s.id.is_empty() {
            s.id = Uuid::new_v4().to_string();
        }
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO snippets (id, category, name, description, body) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET category=excluded.category, name=excluded.name, description=excluded.description, body=excluded.body",
            params![s.id, s.category, s.name, s.description, s.body],
        )?;
        Ok(s)
    }

    pub fn delete_snippet(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM snippets WHERE id = ?1", params![id])?;
        Ok(())
    }

    fn get_options_locked(&self, conn: &Connection) -> Result<VoadOptions> {
        // Read the pre-rename preferences by their stored shape. Always prefer the current key.
        let mut stmt = conn.prepare("SELECT value FROM kv_settings
            WHERE key = 'voad_options' OR (
                substr(key, -8) = '_options' AND length(key) = 12
                AND CASE WHEN json_valid(value) THEN json_type(value, '$.auto_commit') IN ('true','false')
                    AND json_type(value, '$.fetch_limit') = 'integer'
                    AND json_type(value, '$.font_family') = 'text' ELSE 0 END
            ) ORDER BY key = 'voad_options' DESC, key")?;
        let mut rows = stmt.query([])?;
        if let Some(r) = rows.next()? {
            let v: String = r.get(0)?;
            if let Ok(opts) = serde_json::from_str::<VoadOptions>(&v) {
                return Ok(opts);
            }
        }
        Ok(VoadOptions::default())
    }

    pub fn get_options(&self) -> Result<VoadOptions> {
        let conn = self.conn.lock().unwrap();
        self.get_options_locked(&conn)
    }

    fn update_capture(&self,opts:&VoadOptions){
        self.capture_internal.store(opts.spool_internal&&(opts.spool_sql_to_screen||opts.spool_sql_to_file),std::sync::atomic::Ordering::Relaxed);
    }
    pub fn save_options(&self, opts: &VoadOptions) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let v = serde_json::to_string(opts)?;
        conn.execute(
            "INSERT INTO kv_settings (key, value) VALUES ('voad_options', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![v],
        )?;
        self.update_capture(opts);
        Ok(())
    }

    pub fn save_health_run(&self, run: &HealthCheckRun) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let json = serde_json::to_string(run)?;
        conn.execute(
            "INSERT INTO health_runs (run_id, timestamp, database, payload) VALUES (?1, ?2, ?3, ?4)",
            params![run.run_id, run.timestamp, run.database, json],
        )?;
        Ok(())
    }

    pub fn list_health_runs(&self, limit: usize) -> Result<Vec<HealthCheckRun>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT payload FROM health_runs ORDER BY timestamp DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| r.get::<_, String>(0))?;
        Ok(rows
            .filter_map(|r| r.ok())
            .filter_map(|s| serde_json::from_str(&s).ok())
            .collect())
    }

    pub fn list_workspaces(&self) -> Result<Vec<WorkspaceLayout>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT payload FROM workspaces ORDER BY updated_at DESC")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows
            .filter_map(|r| r.ok())
            .filter_map(|s| serde_json::from_str(&s).ok())
            .collect())
    }

    pub fn save_workspace(&self, mut ws: WorkspaceLayout) -> Result<WorkspaceLayout> {
        if ws.id.is_empty() {
            ws.id = Uuid::new_v4().to_string();
        }
        ws.updated_at = Utc::now().to_rfc3339();
        let json = serde_json::to_string(&ws)?;
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO workspaces (id, name, payload, updated_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET name=excluded.name, payload=excluded.payload, updated_at=excluded.updated_at",
            params![ws.id, ws.name, json, ws.updated_at],
        )?;
        Ok(ws)
    }

    pub(crate) fn load_tool_setting<T: serde::de::DeserializeOwned + Default>(&self, key: &str) -> T {
        let conn = self.conn.lock().unwrap();
        conn.query_row("SELECT value FROM kv_settings WHERE key = ?1", [key], |row| row.get::<_, String>(0))
            .ok().and_then(|value| serde_json::from_str(&value).ok()).unwrap_or_default()
    }

    pub(crate) fn save_tool_setting(&self, key: &str, value: &impl serde::Serialize) -> Result<()> {
        let data = serde_json::to_string(value)?;
        self.conn.lock().unwrap().execute(
            "INSERT INTO kv_settings(key, value) VALUES(?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value", params![key, data],
        )?;
        Ok(())
    }

    pub fn list_favorites(&self) -> Result<Vec<serde_json::Value>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, folder, schema_name, object_type, object_name FROM favorites ORDER BY folder, object_name",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(serde_json::json!({
                "id": r.get::<_, String>(0)?,
                "folder": r.get::<_, String>(1)?,
                "schema": r.get::<_, String>(2)?,
                "object_type": r.get::<_, String>(3)?,
                "object_name": r.get::<_, String>(4)?,
            }))
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn add_favorite(&self, folder: &str, schema: &str, obj_type: &str, obj_name: &str) -> Result<String> {
        let id = Uuid::new_v4().to_string();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO favorites (id, folder, schema_name, object_type, object_name) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, folder, schema, obj_type, obj_name],
        )?;
        Ok(id)
    }

    pub(crate) fn move_favorite(&self, id: &str, folder: &str) -> Result<()> {
        self.conn.lock().unwrap().execute(
            "UPDATE favorites SET folder = ?1 WHERE id = ?2", params![folder, id],
        )?;
        Ok(())
    }

    pub fn delete_favorite(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM favorites WHERE id = ?1", params![id])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn preferences_survive_key_upgrade() -> anyhow::Result<()> {
        let store = UserStore::from_connection(Connection::open_in_memory()?)?;
        let mut opts = VoadOptions { fetch_limit: 763, ..Default::default() };
        store.conn.lock().unwrap().execute(
            "INSERT INTO kv_settings(key,value) VALUES ('prev_options',?1)",
            [serde_json::to_string(&opts)?],
        )?;
        assert_eq!(store.get_options()?.fetch_limit, 763);
        opts.fetch_limit = 427;
        store.save_options(&opts)?;
        assert_eq!(store.get_options()?.fetch_limit, 427);
        Ok(())
    }

    use super::*;

    #[derive(Default)]
    struct TestVault(Mutex<std::collections::HashMap<String,String>>);
    impl vault::Vault for TestVault {
        fn read(&self, key:&str) -> Result<String> {
            self.0.lock().unwrap().get(key).cloned().ok_or_else(||anyhow::anyhow!("locked"))
        }
        fn put(&self,key:&str,value:&str)->Result<()> {
            anyhow::ensure!(value!="cancel", "cancelled");
            self.0.lock().unwrap().insert(key.into(),value.into());
            Ok(())
        }
        fn remove(&self,key:&str)->Result<()> {
            self.0.lock().unwrap().remove(key);
            Ok(())
        }
    }

    #[test]
    fn login_upgrade_requires_consent_and_cancel_preserves_profiles() -> Result<()> {
        let mut store=UserStore::from_connection(Connection::open_in_memory()?)?;
        let vault=std::sync::Arc::new(TestVault::default());
        store.vault=vault.clone();
        let mut sc=SavedConnection{id:"upgrade".into(),user:"DEMO".into(),password:"once".into(),..Default::default()};
        assert!(!sc.save_password && !VoadOptions::default().save_passwords_default);
        store.upsert_connection(sc.clone())?;
        assert!(store.get_connection(&sc.id)?.unwrap().password.is_empty());
        assert!(vault.0.lock().unwrap().is_empty());
        sc.password.clear();
        sc.save_password=true;
        sc.auto_connect=true;
        sc.encrypted_password=Some(encrypt_password("legacy",None)?);
        store.conn.lock().unwrap().execute("UPDATE saved_connections SET payload=?1 WHERE id='upgrade'",[serde_json::to_string(&sc)?])?;
        assert!(!store.list_connections()?.iter().find(|r|r.id==sc.id).unwrap().auto_connect);
        assert!(store.get_connection(&sc.id).is_err());
        sc.password="fresh".into();
        store.upsert_connection(sc.clone())?;
        let mut cancel=sc.clone();
        cancel.id="another".into();
        cancel.password="cancel".into();
        sc.password="replacement".into();
        assert!(store.upsert_connections(vec![sc.clone(),cancel]).is_err());
        let restored=store.get_connection(&sc.id)?.unwrap();
        assert_eq!(restored.password,"fresh");
        assert!(restored.auto_connect);
        assert_eq!(vault.0.lock().unwrap().len(),1);
        assert!(store.import_connections(vec![restored],None).is_err());
        vault.0.lock().unwrap().clear();
        assert!(store.get_connection(&sc.id).is_err());
        assert!(store.list_connections()?.iter().any(|r|r.user=="DEMO"));
        store.delete_connection(&sc.id)?;
        assert!(store.get_connection(&sc.id)?.is_none());
        Ok(())
    }

    #[test]
    #[ignore = "use scripts/test-login-upgrade.sh with a generated v1.4.56 profile"]
    fn legacy_profile_with_isolated_keyring() -> Result<()> {
        let path = std::env::var("VOAD_UPGRADE_FIXTURE")?;
        let store = UserStore::from_connection(Connection::open(path)?)?;
        let id = "conn-sandbox-hr";
        let rows = store.list_connections()?;
        assert_eq!(rows.len(), 3);
        let mut hr = rows.into_iter().find(|r| r.id == id).unwrap();
        assert!(hr.password.is_empty() && hr.is_builtin_sandbox());
        match std::env::var("VOAD_UPGRADE_PHASE")?.as_str() {
            "migrate" => {
                assert!(!hr.save_password && !hr.auto_connect);
                assert!(store.get_connection(id).unwrap_err().to_string().contains("Older login"));
                hr.save_password = true;
                hr.password = "synthetic migration".into();
                store.upsert_connection(hr)?;
                assert_eq!(store.get_connection(id)?.unwrap().password, "synthetic migration");
            }
            "locked" => {
                assert!(hr.save_password);
                assert_eq!(store.get_connection(id).unwrap_err().to_string(), vault::UNAVAILABLE);
                assert!(hr.encrypted_password.unwrap().starts_with("vault:"));
            }
            "recover" => {
                assert_eq!(store.get_connection(id)?.unwrap().password, "synthetic migration");
                store.update_login_flags(id, false, false)?;
                assert!(store.get_connection(id)?.unwrap().password.is_empty());
            }
            _ => anyhow::bail!("unexpected migration phase"),
        }
        Ok(())
    }

    #[test]
    #[ignore="requires an isolated OS credential store"]
    fn os_vault_round_trip() -> Result<()> {
        use vault::Vault;
        let key=format!("vault:{}",Uuid::new_v4());
        let v=vault::System;
        v.put(&key,"sample 🦀
")?;
        let read=v.read(&key);
        v.remove(&key)?;
        assert_eq!(read?,"sample 🦀
");
        assert!(v.read(&key).is_err());
        v.remove(&key)?; // already gone, e.g. after manual deletion

        let path = std::env::temp_dir().join(format!("voad-{}.db", Uuid::new_v4()));
        let profile = SavedConnection {
            id: "vault-roundtrip".into(), password: "test 🦀".into(),
            save_password: true, auto_connect: true, ..Default::default()
        };
        UserStore::from_connection(Connection::open(&path)?)?.upsert_connection(profile.clone())?;
        let store = UserStore::from_connection(Connection::open(&path)?)?;
        let restored = store.get_connection(&profile.id)?.unwrap();
        store.update_login_flags(&profile.id, false, false)?;
        assert!(v.read(restored.encrypted_password.as_ref().unwrap()).is_err());
        assert!(restored.auto_connect && restored.password == profile.password);
        drop(store);
        std::fs::remove_file(path)?;
        Ok(())
    }

    #[test]
    fn login_password_survives_reopen_and_can_be_forgotten() -> Result<()> {
        let vault = std::sync::Arc::new(TestVault::default());
        let path = std::env::temp_dir().join(format!("voad-login-{}.db", Uuid::new_v4()));
        let password = "test-only password that must not appear in the payload";
        let record = SavedConnection {
            id: "test-logon".into(), user: "LOGIN_TEST".into(),
            password: password.into(), save_password: true, ..Default::default()
        };
        let id = record.id.clone();
        {
            let mut store = UserStore::from_connection(Connection::open(&path)?)?;
        store.vault = vault.clone();
            store.upsert_connection(record)?;
            let payload: String = store.conn.lock().unwrap().query_row(
                "SELECT payload FROM saved_connections WHERE id=?1", [&id], |row| row.get(0),
            )?;
            assert!(!payload.contains(password));
            assert!(payload.contains("vault:"));
        }
        let mut store = UserStore::from_connection(Connection::open(&path)?)?;
        store.vault = vault.clone();
        let listed = store.list_connections()?.into_iter().find(|r| r.id == id).unwrap();
        assert!(listed.password.is_empty());
        assert_eq!(store.get_connection(&id)?.unwrap().password, password);
        store.update_login_flags(&id, false, true)?;
        assert!(vault.0.lock().unwrap().is_empty());
        assert!(!store.get_connection(&id)?.unwrap().auto_connect);
        store.update_login_flags(&id, true, false)?;
        let cleared = store.get_connection(&id)?.unwrap();
        assert!(cleared.password.is_empty());
        assert!(cleared.encrypted_password.is_none());
        assert!(store.update_login_flags("missing", false, false).is_err());
        drop(store);
        std::fs::remove_file(path)?;
        Ok(())
    }

    #[test]
    fn login_password_export_requires_the_same_passphrase_and_import_is_atomic() -> Result<()> {
        let mut source = UserStore::from_connection(Connection::open_in_memory()?)?;
        let mut target = UserStore::from_connection(Connection::open_in_memory()?)?;
        source.vault = std::sync::Arc::new(TestVault::default());
        target.vault = std::sync::Arc::new(TestVault::default());
        let record = SavedConnection {id: "exported".into(), save_password:true, password: "test-password".into(), ..Default::default()};
        source.upsert_connection(record)?;
        assert!(source.export_connections(None).is_err());
        let exported: Vec<_> = source.export_connections(Some("the export passphrase"))?.into_iter().filter(|r| r.id == "exported").collect();
        let json = serde_json::to_string(&exported)?;
        assert!(!json.contains("vault:") && !json.contains("test-password"));
        assert!(target.import_connections(exported.clone(), Some("wrong passphrase")).is_err());
        assert!(target.get_connection("exported")?.is_none());
        target.import_connections(exported, Some("the export passphrase"))?;
        assert_eq!(target.get_connection("exported")?.unwrap().password, "test-password");
        Ok(())
    }

    #[test]
    fn snippet_favorite_and_named_sql_persist_across_reopens() -> Result<()> {
        let path = std::env::temp_dir().join(format!("voad-store-{}.db", Uuid::new_v4()));
        let store = UserStore::from_connection(Connection::open(&path)?)?;
        let mut snippet = store.upsert_snippet(CodeSnippet {
            id: String::new(),
            category: "Test".into(),
            name: "Lookup".into(),
            description: String::new(),
            body: "SELECT 1 FROM DUAL".into(),
        })?;
        snippet.body = "SELECT 2 FROM DUAL".into();
        store.upsert_snippet(snippet.clone())?;
        let favorite = store.add_favorite("Favorites", "HR", "TABLE", "EMPLOYEES")?;
        let saved = store.add_sql_recall(
            &snippet.body,
            "HR@ORCL_SANDBOX",
            0,
            "SAVED",
            Some("QA lookup".into()),
        )?;
        drop(store);
        let store = UserStore::from_connection(Connection::open(&path)?)?;
        assert!(
            store
                .list_snippets()?
                .iter()
                .any(|item| item.id == snippet.id && item.body == snippet.body)
        );
        assert!(
            store
                .list_favorites()?
                .iter()
                .any(|item| item["id"] == favorite)
        );
        assert_eq!(
            store.list_sql_recall(true, Some("QA lookup"))?[0].id,
            saved.id
        );
        assert!(
            store
                .list_sql_recall(true, Some("does not exist"))?
                .is_empty()
        );
        store.delete_snippet(&snippet.id)?;
        store.delete_favorite(&favorite)?;
        assert!(
            !store
                .list_snippets()?
                .iter()
                .any(|item| item.id == snippet.id)
        );
        assert!(store.list_favorites()?.is_empty());
        for snippet in store.list_snippets()? {
            store.delete_snippet(&snippet.id)?;
        }
        drop(store);
        let store = UserStore::from_connection(Connection::open(&path)?)?;
        assert!(store.list_snippets()?.is_empty());
        drop(store);
        std::fs::remove_file(path)?;
        Ok(())
    }

    #[test]
    fn deleting_missing_snippets_and_favorites_is_idempotent() -> Result<()> {
        let store = UserStore::from_connection(Connection::open_in_memory()?)?;
        store.delete_snippet("unknown")?;
        store.delete_favorite("unknown")?;
        assert!(store.list_favorites()?.is_empty());
        Ok(())
    }
}
