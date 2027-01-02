pub(crate) mod monitor;
pub(crate) mod schema_catalog;
pub(crate) mod catalog;
mod compare;
pub(crate) mod debugger;
pub(crate) mod database_tools;
pub mod editor;
mod login;
pub mod oracle_thin;
pub mod sandbox;
pub mod session_browser;

use crate::models::{
    ActiveSessionInfo, ConnectMethod, ConnectRequest, DataCompareResult, ExplainPlanResult,
    HealthCheckRun, ObjectDetailResponse, QueryResult, SchemaCompareResult, SchemaObjectSummary,
    ScriptExecutionResult,
};
use crate::store::UserStore;
use crate::tns;
use anyhow::{anyhow, Result};
use async_trait::async_trait;
use chrono::Utc;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use uuid::Uuid;

#[async_trait]
pub trait OracleBackend: Send + Sync {
    async fn execute_statement(&self, sql: &str, max_rows: usize) -> Result<QueryResult>;
    async fn execute_editor(&self, sql: &str, settings: &editor::Settings, cancel: editor::Cancel,
        emit: editor::Emit<'_>) -> Result<editor::Outcome>;
    async fn editor_suggestions(&self, owner:&str, prefix:&str, scope:&editor::Scope) -> Result<Vec<editor::Suggestion>> {
        use editor::{Scope,Suggestion,SuggestionKind};
        if let Scope::Columns {owner,table}=scope {
            let detail=self.get_object_detail(owner,"TABLE",table).await?;
            let columns=detail.tabs.iter().find(|tab|tab.tab_id.eq_ignore_ascii_case("columns"))
                .into_iter().flat_map(|tab|&tab.rows);
            return Ok(columns.filter_map(|row|row.first()?.as_str()).filter(|name|name.starts_with(prefix))
                .map(|name|Suggestion{name:name.into(),kind:SuggestionKind::Column,detail:table.clone()}).collect());
        }
        let schema=match scope {Scope::Qualified {name,owner:None}=>name.as_str(),_=>owner};
        let mut result=Vec::new();
        for object_type in ["TABLE","VIEW","SYNONYM","PACKAGE"] {
            let objects=self.list_objects(schema,object_type,Some(prefix)).await?;
            result.extend(objects.into_iter().filter(|item|item.name.starts_with(prefix))
                .map(|item|Suggestion{name:item.name,kind:SuggestionKind::from_catalog(object_type),detail:item.owner}));
        }
        Ok(result)
    }
    async fn execute_script(&self, script: &str, max_rows: usize) -> Result<ScriptExecutionResult>;
    async fn cached_plan(&self,_sql_id:&str,_child:u32)->Result<ExplainPlanResult>{anyhow::bail!("Cached plans require an Oracle connection.")}
    async fn explain_plan(&self, sql: &str) -> Result<ExplainPlanResult>;
    async fn commit(&self) -> Result<String>;
    async fn rollback(&self) -> Result<String>;
    async fn ping(&self) -> Result<String>;
    async fn set_current_schema(&self, schema: &str) -> Result<()>;

    // Schema Browser
    async fn list_schemas(&self, only_with_objects: bool) -> Result<Vec<String>>;
    async fn list_objects(
        &self,
        schema: &str,
        object_type: &str,
        filter: Option<&str>,
    ) -> Result<Vec<SchemaObjectSummary>>;
    async fn get_object_detail(
        &self,
        schema: &str,
        object_type: &str,
        name: &str,
    ) -> Result<ObjectDetailResponse>;
    /// Browser-only path. Backends may defer DDL and metadata until a page is visible.
    async fn get_browser_detail(
        &self,
        schema: &str,
        object_type: &str,
        name: &str,
    ) -> Result<ObjectDetailResponse> {
        self.get_object_detail(schema, object_type, name).await
    }
    async fn prepare_table_keys(&self, _owner: &str, _table: &str) {}
    async fn get_browser_grid(
        &self,
        _owner: &str,
        _kind: &str,
        _name: &str,
        _page: &str,
    ) -> Result<crate::models::ObjectDetailTab> {
        Err(anyhow!("Separate metadata loading is unavailable on this connection."))
    }
    async fn get_browser_script(&self, _owner: &str, _kind: &str, _name: &str) -> Result<String> {
        Err(anyhow!(
            "Separate script loading is unavailable on this connection."
        ))
    }
    async fn primary_key_columns(&self, schema: &str, table: &str) -> Result<Vec<String>>;
    async fn edit_table_row(
        &self,
        schema: &str,
        table: &str,
        action: &str, // "insert" | "update" | "delete"
        keys: &HashMap<String, serde_json::Value>,
        values: &HashMap<String, serde_json::Value>,
    ) -> Result<String>;
    async fn compile_invalid_objects(&self, schema: &str) -> Result<serde_json::Value>;

    // Session Browser (TSessionBrowserForm)
    async fn get_sessions(&self, filter: Option<&str>) -> Result<serde_json::Value>;
    async fn get_session_detail(&self, sid: i64) -> Result<serde_json::Value>;
    async fn session_action(&self, sid: i64, serial: i64, action: &str) -> Result<String>;

    async fn browser_snapshot(&self, request: &session_browser::SnapshotRequest) -> Result<serde_json::Value> {
        use session_browser::*;
        use serde_json::json;
        let mut data = self.get_sessions(None).await?;
        let (mut columns, mut rows) = read_table(&data["sessions"]).ok_or_else(|| anyhow!("Missing sessions grid"))?;
        for name in ["INST_ID","CON_ID","SERVER","TYPE","CLIENT_IDENTIFIER","RESOURCE_CONSUMER_GROUP",
                     "STATE","SCHEMANAME","PHYSICAL_READS","BLOCK_CHANGES","SQL_ID","QC_SID"] {
            if columns.iter().any(|column| column == name) { continue }
            for (index, row) in rows.iter_mut().enumerate() {
                let value = match name {
                    "INST_ID" | "CON_ID" => json!(1),
                    "SERVER" => json!(if index % 2 == 0 { "DEDICATED" } else { "SHARED" }),
                    "TYPE" => json!(if cell(&columns,row,"USERNAME").and_then(|s| s.as_str())==Some("SYS") { "BACKGROUND" } else { "USER" }),
                    "PHYSICAL_READS" => json!(index * 180),
                    "BLOCK_CHANGES" => json!(index * 30),
                    "SQL_ID" => json!(format!("sandbox{index:06}")),
                    "SCHEMANAME" => cell(&columns,row,"USERNAME").cloned().unwrap_or_default(),
                    _ => serde_json::Value::Null,
                };
                row.push(value);
            }
            columns.push(name.into());
        }
        let owner = rows.first().and_then(|row|cell(&columns,row,"USERNAME")).and_then(serde_json::Value::as_str).unwrap_or("HR");
        let filtered = filter_rows(&columns, &rows, request, owner)?;
        let mut links = Vec::new();
        for row in &rows {
            let Some(waiter) = SessionKey::read(&columns, row) else { continue };
            let Some(blocker_sid) = cell(&columns,row,"BLOCKING_SESSION").and_then(serde_json::Value::as_i64) else { continue };
            let Some(blocker) = rows.iter().filter_map(|row| SessionKey::read(&columns,row)).find(|key|key.sid==blocker_sid) else { continue };
            links.push(vec![json!(waiter.instance),json!(waiter.sid),json!(waiter.serial),json!(waiter.container),
                json!(blocker.instance),json!(blocker.sid),json!(blocker.serial),json!(blocker.container),json!("HR"),json!("EMPLOYEES"),json!("TX")]);
        }
        data["sessions"] = json!({"columns": columns, "rows": filtered});
        data["links"] = table(LINK_COLUMNS, links);
        data["system_locks"] = table(&["INST_ID","TYPE","MODE_HELD","MODE_REQUESTED","ID1","ID2"], vec![]);
        data["local_instance"] = json!(1);
        data["monitor_sid"] = json!(101);
        data["wait_events"] = table(&["INST_ID","SID","SERIAL#","CON_ID","EVENT","WAIT_CLASS","TOTAL_WAITS","TOTAL_TIMEOUTS","TIME_WAITED_MICRO"],
            vec![vec![json!(1),json!(108),json!(19844),json!(1),json!("enq: TX - row lock contention"),json!("Application"),json!(3),json!(0),json!(742000)]]);
        Ok(data)
    }

    async fn browser_details(&self, key: session_browser::SessionKey, _rac: bool, section: &str) -> Result<serde_json::Value> {
        let detail = self.get_session_detail(key.sid).await?;
        if detail["serial"].as_i64() != Some(key.serial) || key.instance != 1 || key.container != 1 {
            return Err(anyhow!("The selected session no longer matches {key}"));
        }
        let mut data = serde_json::Map::new();
        data.insert(section.into(), detail[if section == "open_cursors_full" { "open_cursors" } else { section }].clone());
        if section=="waits" {
            data.insert("current_waits".into(),session_browser::table(&["SID","EVENT"],vec![vec![serde_json::json!(key.sid),
                detail["waits"]["rows"][0][0].clone()]]));
        }
        if section=="locks" {
            let mut request = session_browser::SnapshotRequest::default();
            request.top="locks".into();
            data.insert("links".into(), self.browser_snapshot(&request).await?["links"].clone());
        }
        Ok(serde_json::Value::Object(data))
    }

    async fn browser_sql(&self, key: session_browser::SessionKey, rac: bool, cursor: Option<&str>) -> Result<session_browser::SqlInspection> {
        use session_browser::*;
        let data = self.browser_details(key, rac, if cursor.is_some() {"open_cursors"} else {"current_statement"}).await?;
        let sql = if let Some(id) = cursor {
            let (cols, rows) = read_table(&data["open_cursors"]).ok_or_else(|| anyhow!("No cursor grid"))?;
            rows.iter().find(|row| cell(&cols,row,"SQL_ID").and_then(|v|v.as_str()) == Some(id))
                .and_then(|row|cell(&cols,row,"SQL_TEXT")).and_then(|v|v.as_str()).unwrap_or_default().to_owned()
        } else { data["current_statement"].as_str().unwrap_or_default().to_owned() };
        let plan = if sql.is_empty() {String::new()} else {
            self.explain_plan(&sql).await.map(|p|p.dbms_xplan_text).unwrap_or_default()
        };
        Ok(SqlInspection { sql_id: cursor.unwrap_or_default().into(), text:sql, plan, ..Default::default() })
    }

    async fn browser_action(&self, key: session_browser::SessionKey, _rac: bool, action: session_browser::SessionAction, _sql_id: Option<&str>) -> Result<String> {
        self.browser_details(key, false, "session_kv").await?;
        self.session_action(key.sid, key.serial, action.legacy()).await
    }

    // Database Browser (TDBrowserForm - 12 tabs)
    async fn tune_sql(&self, _sql_id: &str) -> Result<String> {
        Err(anyhow!("Oracle SQL Tuning Advisor requires a live Oracle connection"))
    }

    async fn get_database_browser(&self) -> Result<serde_json::Value>;

    // Tablespaces
    async fn get_tablespaces(&self) -> Result<serde_json::Value>;

    // DB Health Check (TDBHealthCheckForm)
    async fn run_health_threshold(&self,checked_ids:Option<Vec<String>>,percent:u8)->Result<HealthCheckRun>{
        anyhow::ensure!(percent==90,"This backend only supports the default threshold");
        self.run_health_check(checked_ids).await
    }
    async fn run_health_check(&self, checked_ids: Option<Vec<String>>) -> Result<HealthCheckRun>;

    // Object Search
    async fn object_search(
        &self,
        term: &str,
        schemas: &[String],
        search_objects: bool,
        search_columns: bool,
        search_source: bool,
    ) -> Result<Vec<serde_json::Value>>;

    // Compare Schemas & Compare Data
    async fn compare_schemas(&self, source_schema: &str, target_schema: &str) -> Result<SchemaCompareResult>;
    async fn compare_data(
        &self,
        source_schema: &str,
        source_table: &str,
        target_schema: &str,
        target_table: &str,
    ) -> Result<DataCompareResult>;

    // Export DDL
    async fn export_ddl(&self, schema: &str, object_types: &[String], object_names: &[String]) -> Result<String>;

    async fn utplsql_report(&self, _path: &str) -> Result<String> {
        Err(anyhow!("utPLSQL requires a live Oracle connection with utPLSQL installed"))
    }

    async fn debug_plsql(&self, _sql: &str, _schema: &str, _points: Vec<debugger::Breakpoint>, _session: debugger::Session) -> Result<()> {
        Err(anyhow!("The PL/SQL debugger requires a live Oracle connection"))
    }

    async fn routine_parameters(&self, _schema: &str, _routine: &[String]) -> Result<Vec<editor::RoutineParameter>> {
        Ok(Vec::new())
    }

    async fn verify_statement(&self, sql: &str) -> Result<()>;

    async fn schema_catalog(&self, owner: &str) -> Result<catalog::Catalog>;

    async fn team_lock(&self, _key: u32, _operation: &str) -> Result<()> {
        Err(anyhow!("Team Coding checkout requires an Oracle connection with DBMS_LOCK access"))
    }

    async fn close(&self) -> Result<()>;
}

pub(crate) const SCHEMA_DETAIL_LIMIT: usize = 5_000;

pub struct LiveSession {
    pub info: RwLock<ActiveSessionInfo>,
    pub backend: Arc<dyn OracleBackend>,
}

pub struct SessionManager {
    sessions: RwLock<HashMap<String, Arc<LiveSession>>>,
    order: RwLock<Vec<String>>,
    store: Arc<UserStore>,
}

impl SessionManager {
    pub fn new(store: Arc<UserStore>) -> Self {
        Self {
            sessions: RwLock::new(HashMap::new()),
            order: RwLock::new(Vec::new()),
            store,
        }
    }

    pub async fn connect(&self, req: ConnectRequest) -> Result<ActiveSessionInfo> {
        self.open_with_limit(req, true, login::LIMIT).await
    }

    pub async fn test_connection(&self, req: ConnectRequest) -> Result<ActiveSessionInfo> {
        self.open_with_limit(req, false, login::LIMIT).await
    }

    async fn open_with_limit(&self, req: ConnectRequest, register: bool, limit: std::time::Duration) -> Result<ActiveSessionInfo> {
        let (info, backend, saved) = login::prepare(register, limit,
            Self::prepare_login(self.store.clone(), req, register)).await?;
        if !register {
            return Ok(info);
        }
        let session_id = info.session_id.clone();
        self.store.upsert_connection(saved).map_err(|e| anyhow!("Oracle accepted the login, but the login record could not be saved: {e}"))?;

        let live = Arc::new(LiveSession {
            info: RwLock::new(info.clone()),
            backend,
        });
        self.sessions.write().await.insert(session_id.clone(), live);
        self.order.write().await.push(session_id);
        Ok(info)
    }

    async fn prepare_login(store: Arc<UserStore>, mut req: ConnectRequest, register: bool)
        -> Result<(ActiveSessionInfo, Arc<dyn OracleBackend>, crate::models::SavedConnection)>
    {
        let records = if register || req.connection_id.is_some() {
            store.list_connections()?
        } else {
            Vec::new()
        };
        // A Direct login typed over a selected sandbox must not replace HR/SYS
        // or inherit its alias. Existing real records keep their identity.
        if matches!(req.method, ConnectMethod::Direct | ConnectMethod::Ldap)
            && let Some(profile) = records.iter().find(|c| Some(&c.id) == req.connection_id.as_ref())
            && profile.is_builtin_sandbox()
        {
            req.connection_id = None;
            if req.alias == profile.alias {
                req.alias.clear();
            }
        }
        let mut saved = req.saved_record();
        let existing = if let Some(id) = &req.connection_id {
            records.into_iter().find(|item| &item.id == id)
        } else if register {
            records.into_iter().find(|item| {
                // A one-off CLI login must not revoke an unrelated saved credential.
                (!item.save_password || req.save_password)
                    && item.method == saved.method && item.connect_as == saved.connect_as
                    && item.user.eq_ignore_ascii_case(&saved.user)
                    && item.database.eq_ignore_ascii_case(&saved.database)
            })
        } else {
            None
        };
        let mut password = req.password.clone();
        if let Some(record) = &existing {
            if password.is_empty() && req.save_password && record.save_password
                && record.user == saved.user
                && record.method == saved.method
                && record.database.eq_ignore_ascii_case(&saved.database)
                && record.protocol == saved.protocol
                && let Some(record) = store.get_connection(&record.id)?
            {
                password = record.password;
            }
            saved.id.clone_from(&record.id);
            saved.relative_position = record.relative_position;
            saved.custom_notes.clone_from(&record.custom_notes);
        }

        // Resolve TNS / Direct / LDAP / Sandbox
        let mut target_host = req.host.clone();
        let mut target_port = if req.port == 0 { 1521 } else { req.port };
        let mut target_service = req.service_name.clone();
        let mut target_sid = req.sid.clone();
        let mut target_instance = req.instance_name.clone();
        let mut use_sid = matches!(req.target_type, crate::models::DirectTargetType::Sid);
        let mut use_tls = matches!(req.protocol, crate::models::DirectProtocol::TCPS);
        let mut db_label = req.database.clone();

        if req.method == ConnectMethod::Tns && !req.database.is_empty() {
            login::phase("TNS");
            let entries = tns::load_tns_entries();
            if let Some(e) = entries.iter().find(|x| x.alias.eq_ignore_ascii_case(&req.database)) {
                target_host = e.host.clone();
                target_port = e.port;
                target_service = e.service_name.clone();
                target_sid = e.sid.clone();
                target_instance = e.instance_name.clone();
                use_sid = e.service_name.is_empty() && !e.sid.is_empty();
                use_tls = e.protocol.eq_ignore_ascii_case("TCPS");
                db_label = e.alias.clone();
            } else if !req.database.eq_ignore_ascii_case("ORCL_SANDBOX") {
                anyhow::bail!("TNS alias '{}' was not found in tnsnames.ora", req.database);
            }
        } else if req.method == ConnectMethod::Direct {
            db_label = saved.database.clone();
        } else if req.method == ConnectMethod::Ldap {
            // Parse LDAP descriptor host:port/service or alias
            let desc = req.ldap_descriptor.trim();
            if let Some((hp, svc)) = desc.split_once('/') {
                if let Some((h, p)) = hp.split_once(':') {
                    target_host = h.to_string();
                    target_port = p.parse().unwrap_or(1521);
                } else {
                    target_host = hp.to_string();
                }
                target_service = svc.to_string();
                use_sid = false;
            } else {
                anyhow::ensure!(!desc.is_empty(), "Enter an LDAP database alias");
                login::phase("LDAP");
                let entry = tns::resolve_ldap_alias(desc).await?;
                target_host = entry.host;
                target_port = entry.port;
                target_service = entry.service_name;
                target_sid = entry.sid;
                target_instance = entry.instance_name;
                use_tls = entry.protocol.eq_ignore_ascii_case("TCPS");
                use_sid = target_service.is_empty() && !target_sid.is_empty();
            }
            db_label = if desc.is_empty() { "LDAP".into() } else { desc.to_string() };
        }

        let is_sandbox = req.method == ConnectMethod::Sandbox
            || req.method == ConnectMethod::Tns && db_label.eq_ignore_ascii_case("ORCL_SANDBOX");
        if !is_sandbox {
            anyhow::ensure!(!req.user.trim().is_empty(), "User is required");
            anyhow::ensure!(!password.is_empty(), "Password is required");
            anyhow::ensure!(!if use_sid { &target_sid } else { &target_service }.trim().is_empty(),
                "Oracle {} is required", if use_sid { "SID" } else { "service name" });
        }

        let (backend, server_version, instance_name): (Arc<dyn OracleBackend>, String, String) =
            if is_sandbox {
                let sb = sandbox::OracleSandbox::open(&req.user, req.read_only)?;
                (
                    Arc::new(sb),
                    "Oracle Database 19c Enterprise Edition (Voad Local Sandbox 19.24.0.0)".into(),
                    "ORCL1".into(),
                )
            } else {
                let mut thin = oracle_thin::OracleThinBackend::connect(
                    &target_host,
                    target_port,
                    &target_service,
                    &target_sid,
                    use_sid,
                    use_tls,
                    &req.wallet_path,
                    &req.user,
                    &password,
                    req.connect_as,
                    req.read_only,
                    &target_instance,
                )
                .await?;
                if register{
                    let label=if req.alias.is_empty(){format!("{}@{}",req.user.to_uppercase(),db_label)}else{req.alias.clone()};
                    thin.spool=Some((store.clone(),label));
                }
                let ver = thin.server_version.clone();
                let inst = thin.instance_name.clone();
                (Arc::new(thin), ver, inst)
            };

        let session_id = format!("sess-{}", Uuid::new_v4());
        let user_upper = if req.user.trim().is_empty() {
            "HR".into()
        } else {
            req.user.trim().to_uppercase()
        };
        let info = ActiveSessionInfo {
            session_id,
            user: user_upper.clone(),
            current_schema: user_upper.clone(),
            database: db_label.clone(),
            alias: if req.alias.is_empty() {
                format!("{}@{}", user_upper, db_label)
            } else {
                req.alias.clone()
            },
            method: req.method,
            connect_as: req.connect_as,
            color: if req.color.is_empty() {
                "#2b6cb0".into()
            } else {
                req.color.clone()
            },
            read_only: req.read_only,
            secure: use_tls || is_sandbox,
            is_sandbox,
            server_version,
            instance_name,
            connected_at: Utc::now().to_rfc3339(),
            uncommitted_changes: 0,
            auto_commit: store.get_options().map(|o| o.auto_commit).unwrap_or(false),
            dbms_output_enabled: true,
            auto_trace_enabled: false,
            spool_enabled: true,
        };

        saved.database = db_label;
        saved.password = password;
        saved.last_connect = Some(info.connected_at.clone());
        Ok((info, backend, saved))
    }

    pub async fn get(&self, session_id: &str) -> Result<Arc<LiveSession>> {
        self.sessions
            .read()
            .await
            .get(session_id)
            .cloned()
            .ok_or_else(|| anyhow!("Session '{}' not found or disconnected", session_id))
    }

    pub async fn list(&self) -> Vec<ActiveSessionInfo> {
        let ord = self.order.read().await;
        let map = self.sessions.read().await;
        let mut out = Vec::new();
        for id in ord.iter() {
            if let Some(s) = map.get(id) {
                out.push(s.info.read().await.clone());
            }
        }
        out
    }

    pub async fn disconnect(&self, session_id: &str) -> Result<()> {
        let removed = self.sessions.write().await.remove(session_id);
        self.order.write().await.retain(|id| id != session_id);
        if let Some(s) = removed {
            let _ = s.backend.close().await;
        }
        Ok(())
    }

    pub async fn disconnect_all(&self) -> Result<()> {
        let ids: Vec<String> = self.order.read().await.clone();
        for id in ids {
            let _ = self.disconnect(&id).await;
        }
        Ok(())
    }
}

pub(crate) fn sql_identifier(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}

pub(crate) fn sql_literal(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Null => "NULL".into(),
        serde_json::Value::Number(value) => value.to_string(),
        serde_json::Value::Bool(value) => if *value { "1" } else { "0" }.into(),
        other => {
            let text = other
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| other.to_string());
            format!("'{}'", text.replace('\'', "''"))
        }
    }
}

pub(crate) fn table_edit_sql(
    table: &str,
    action: &str,
    keys: &HashMap<String, serde_json::Value>,
    values: &HashMap<String, serde_json::Value>,
) -> Result<String> {
    let mut assignments: Vec<_> = values.iter().collect();
    assignments.sort_unstable_by_key(|(column, _)| *column);
    let predicate = || -> Result<String> {
        if keys.is_empty() || keys.values().any(serde_json::Value::is_null) {
            return Err(anyhow!("A complete, non-null primary key is required"));
        }
        let mut parts = keys
            .iter()
            .map(|(column, value)| format!("{} = {}", sql_identifier(column), sql_literal(value)))
            .collect::<Vec<_>>();
        parts.sort_unstable();
        Ok(parts.join(" AND "))
    };
    match action {
        "insert" if !assignments.is_empty() => {
            let columns = assignments
                .iter()
                .map(|(column, _)| sql_identifier(column))
                .collect::<Vec<_>>()
                .join(", ");
            let literals = assignments
                .iter()
                .map(|(_, value)| sql_literal(value))
                .collect::<Vec<_>>()
                .join(", ");
            Ok(format!(
                "INSERT INTO {table} ({columns}) VALUES ({literals})"
            ))
        }
        "update" if !assignments.is_empty() => {
            let set = assignments
                .iter()
                .map(|(column, value)| {
                    format!("{} = {}", sql_identifier(column), sql_literal(value))
                })
                .collect::<Vec<_>>()
                .join(", ");
            Ok(format!("UPDATE {table} SET {set} WHERE {}", predicate()?))
        }
        "delete" => Ok(format!("DELETE FROM {table} WHERE {}", predicate()?)),
        "insert" | "update" => Err(anyhow!("Supply at least one column value")),
        _ => Err(anyhow!("Unsupported row action: {action}")),
    }
}

#[cfg(test)]
mod release_tests;
