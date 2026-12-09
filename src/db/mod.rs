pub mod oracle_thin;
pub mod sandbox;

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
    async fn execute_script(&self, script: &str, max_rows: usize) -> Result<ScriptExecutionResult>;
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

    // Database Browser (TDBrowserForm - 12 tabs)
    async fn get_database_browser(&self) -> Result<serde_json::Value>;

    // Tablespaces (TfrmTableSpaces - 5 tabs)
    async fn get_tablespaces(&self) -> Result<serde_json::Value>;

    // DB Health Check (TDBHealthCheckForm)
    async fn run_health_check(&self, checked_ids: Option<Vec<String>>) -> Result<HealthCheckRun>;

    // Object Search (TFormObjectSearch)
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

    async fn close(&self) -> Result<()>;
}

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
        let mut password = req.password.clone();
        if password.is_empty() {
            if let Some(cid) = &req.connection_id {
                if let Ok(Some(saved)) = self.store.get_connection(cid) {
                    if !saved.password.is_empty() {
                        password = saved.password;
                    }
                }
            }
        }

        // Resolve TNS / Direct / LDAP / Sandbox
        let mut target_host = req.host.clone();
        let mut target_port = if req.port == 0 { 1521 } else { req.port };
        let mut target_service = req.service_name.clone();
        let mut target_sid = req.sid.clone();
        let mut use_tls = matches!(req.protocol, crate::models::DirectProtocol::TCPS);
        let mut db_label = req.database.clone();

        if req.method == ConnectMethod::Tns && !req.database.is_empty() {
            let entries = tns::load_tns_entries();
            if let Some(e) = entries.iter().find(|x| x.alias.eq_ignore_ascii_case(&req.database)) {
                target_host = e.host.clone();
                target_port = e.port;
                target_service = e.service_name.clone();
                target_sid = e.sid.clone();
                use_tls = e.protocol.eq_ignore_ascii_case("TCPS");
                db_label = e.alias.clone();
            }
        } else if req.method == ConnectMethod::Direct {
            let svc_part = if matches!(req.target_type, crate::models::DirectTargetType::Sid) {
                format!(":{}", target_sid)
            } else {
                format!("/{}", target_service)
            };
            db_label = format!("{}:{}{}", target_host, target_port, svc_part);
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
            }
            db_label = if desc.is_empty() { "LDAP".into() } else { desc.to_string() };
        }

        let is_sandbox = req.method == ConnectMethod::Sandbox
            || target_host.eq_ignore_ascii_case("sandbox.local")
            || db_label.eq_ignore_ascii_case("ORCL_SANDBOX")
            || req.oracle_home.contains("Sandbox");

        let (backend, server_version, instance_name): (Arc<dyn OracleBackend>, String, String) =
            if is_sandbox {
                let sb = sandbox::OracleSandbox::open(&req.user, req.read_only)?;
                (
                    Arc::new(sb),
                    "Oracle Database 19c Enterprise Edition (Voad Local Sandbox 19.24.0.0)".into(),
                    "ORCL1".into(),
                )
            } else {
                let thin = oracle_thin::OracleThinBackend::connect(
                    &target_host,
                    target_port,
                    &target_service,
                    &target_sid,
                    matches!(req.target_type, crate::models::DirectTargetType::Sid),
                    use_tls,
                    &req.wallet_path,
                    &req.user,
                    &password,
                    req.connect_as,
                    req.read_only,
                )
                .await?;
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
            session_id: session_id.clone(),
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
            auto_commit: self.store.get_options().map(|o| o.auto_commit).unwrap_or(false),
            dbms_output_enabled: true,
            auto_trace_enabled: false,
            spool_enabled: true,
        };

        // Persist / update saved connection record
        let saved = crate::models::SavedConnection {
            id: req.connection_id.unwrap_or_default(),
            user: user_upper,
            database: db_label,
            alias: info.alias.clone(),
            method: req.method,
            connect_as: req.connect_as,
            host: target_host,
            port: target_port,
            target_type: req.target_type,
            service_name: target_service,
            sid: target_sid,
            instance_name: req.instance_name,
            protocol: req.protocol,
            ldap_descriptor: req.ldap_descriptor,
            oracle_home: if req.oracle_home.is_empty() {
                "Voad Pure-Rust Thin Client (No OCI Required)".into()
            } else {
                req.oracle_home
            },
            wallet_path: req.wallet_path,
            save_password: req.save_password,
            password: if req.save_password { password } else { String::new() },
            encrypted_password: None,
            favorite: req.favorite,
            auto_connect: req.auto_connect,
            read_only: req.read_only,
            color: info.color.clone(),
            last_connect: Some(info.connected_at.clone()),
            relative_position: 0,
            custom_notes: String::new(),
        };
        let _ = self.store.upsert_connection(saved);

        let live = Arc::new(LiveSession {
            info: RwLock::new(info.clone()),
            backend,
        });
        self.sessions.write().await.insert(session_id.clone(), live);
        self.order.write().await.push(session_id);
        Ok(info)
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
