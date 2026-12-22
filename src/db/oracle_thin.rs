pub(super) mod compare;
mod debugger;
mod editor;
mod reply;
mod session_browser;
mod user;
pub(crate) mod schema;

use crate::db::OracleBackend;
use crate::models::{
    AutoTraceStat, ColumnMeta, ConnectAs, DataCompareResult, ExplainPlanNode, ExplainPlanResult,
    HealthCheckItem, HealthCheckRun, ObjectDetailResponse, ObjectDetailTab, QueryResult,
    SchemaCompareResult, SchemaObjectSummary, ScriptExecutionResult,
    ScriptStatementResult,
};
use crate::sql_engine::split_statements;
use anyhow::{anyhow, Context as _, Result};
use async_trait::async_trait;
use chrono::Utc;
use oracle_rs::{Config, Connection, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::Mutex;
use uuid::Uuid;

#[derive(Clone)]
struct OracleConnectParams {
    host: String,
    port: u16,
    service_name: String,
    sid: String,
    use_sid: bool,
    use_tls: bool,
    wallet_path: String,
    user: String,
    password: String,
    connect_as: ConnectAs,
    instance_name: String,
}

impl OracleConnectParams {
    fn build_config(&self) -> Result<Config> {
        let mut cfg = if self.use_sid && !self.sid.is_empty() {
            Config::with_sid(&self.host, self.port, &self.sid, &self.user, &self.password)
        } else {
            let svc = if !self.service_name.is_empty() {
                &self.service_name
            } else {
                &self.sid
            };
            Config::new(&self.host, self.port, svc, &self.user, &self.password)
        };
        cfg = cfg.connect_timeout(super::login::LIMIT);
        cfg.instance_name.clone_from(&self.instance_name);
        use oracle_rs::constants::auth_mode;
        cfg.auth_mode = match self.connect_as {
            ConnectAs::Normal => 0,
            ConnectAs::SysASM => auth_mode::SYSASM,
            ConnectAs::SysBackup => auth_mode::SYSBKP,
            ConnectAs::SysDBA => auth_mode::SYSDBA,
            ConnectAs::SysDG => auth_mode::SYSDGD,
            ConnectAs::SysKM => auth_mode::SYSKMT,
            ConnectAs::SysOper => auth_mode::SYSOPER,
        };
        if !self.wallet_path.trim().is_empty() {
            cfg = cfg
                .with_wallet(self.wallet_path.trim(), None)
                .map_err(|e| anyhow!("Oracle Wallet TLS config error: {e}"))?;
        } else if self.use_tls {
            cfg = cfg
                .with_tls()
                .map_err(|e| anyhow!("Oracle TCPS TLS config error: {e}"))?;
        }
        Ok(cfg)
    }
}

fn make_grid(id: &str, label: &str, res: Result<(Vec<ColumnMeta>, Vec<Vec<serde_json::Value>>)>) -> ObjectDetailTab {
    let (columns, rows) = match res {
        Ok(grid) => grid,
        Err(error) => return ObjectDetailTab {
            tab_id: id.into(), label: label.into(), kind: "error".into(),
            columns: vec![], rows: vec![],
            text: Some(format!("{label} · {error:#}")), kv: vec![],
        },
    };
    ObjectDetailTab {
        tab_id: id.into(),
        label: label.into(),
        kind: "grid".into(),
        columns,
        rows,
        text: None,
        kv: Vec::new(),
    }
}

/// Pure-Rust real Oracle Database backend powered by `oracle-rs` (TNS/TTC wire protocol, no OCI needed).
pub struct OracleThinBackend {
    pub(super) spool: Option<(std::sync::Arc<crate::store::UserStore>,String)>,
    params: OracleConnectParams,
    conn: Mutex<Connection>,
    // Accessed only under conn. A replacement session cannot resolve the old transaction.
    write_pending: AtomicBool,
    table_keys_prepared: AtomicBool,
    table_keys_attempted: AtomicBool,
    editor_catalog: Mutex<Option<Connection>>,
    pub(super) pre_12c: bool,
    pub server_version: String,
    pub instance_name: String,
    #[allow(dead_code)]
    pub user: String,
    pub read_only: bool,
}

pub fn format_date_parts(year: i32, month: u8, day: u8, hour: u8, minute: u8, second: u8) -> String {
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}")
}

#[allow(clippy::too_many_arguments)]
pub fn format_timestamp_parts(
    year: i32,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: u8,
    microsecond: u32,
    tz_hour_offset: i8,
    tz_minute_offset: i8,
) -> String {
    let base = if microsecond > 0 {
        format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}.{microsecond:06}")
    } else {
        format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}")
    };
    if tz_hour_offset != 0 || tz_minute_offset != 0 {
        let sign = if tz_hour_offset < 0 || tz_minute_offset < 0 { "-" } else { "+" };
        format!(
            "{} {}{:02}:{:02}",
            base,
            sign,
            tz_hour_offset.unsigned_abs(),
            tz_minute_offset.unsigned_abs()
        )
    } else {
        base
    }
}

fn oracle_value_to_json(v: &Value) -> serde_json::Value {
    if v.is_null() {
        return serde_json::Value::Null;
    }
    if let Some(s) = v.as_str() {
        return serde_json::Value::String(s.to_string());
    }
    if let Value::Integer(i) = v {
        return serde_json::json!(i);
    }
    if let Value::Number(n) = v {
        if let Ok(number) = n.as_str().parse::<serde_json::Number>() {
            return serde_json::Value::Number(number);
        }
    }
    if let Some(f) = v.as_f64() {
        return serde_json::json!(f);
    }
    if let Some(b) = v.as_bool() {
        return serde_json::json!(b);
    }
    if let Some(d) = v.as_date() {
        return serde_json::Value::String(format_date_parts(
            d.year, d.month, d.day, d.hour, d.minute, d.second,
        ));
    }
    if let Some(ts) = v.as_timestamp() {
        return serde_json::Value::String(format_timestamp_parts(
            ts.year,
            ts.month,
            ts.day,
            ts.hour,
            ts.minute,
            ts.second,
            ts.microsecond,
            ts.tz_hour_offset,
            ts.tz_minute_offset,
        ));
    }
    if let Some(j) = v.as_json() {
        return j.clone();
    }
    if let Some(bytes) = v.as_bytes() {
        return serde_json::Value::String(format!("<RAW {} bytes>", bytes.len()));
    }
    serde_json::Value::String(format!("{:?}", v))
}

/// A new connection cannot continue the same script or resolve its transaction.
#[derive(Debug)]
enum SessionLoss {
    Disconnected,
    UnknownTransaction,
    TimedOut {
        action: &'static str,
        waited: Duration,
        unknown: bool,
    },
}

impl std::fmt::Display for SessionLoss {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Disconnected => return f.write_str("Oracle connection lost."),
            Self::UnknownTransaction => f.write_str("Connection lost. ")?,
            Self::TimedOut { action, waited, unknown } => {
                write!(f, "{action} timed out after {} seconds. Connection closed. ", waited.as_secs())?;
                if !unknown {
                    return f.write_str("Oracle may have completed the statement.");
                }
            }
        }
        f.write_str("Transaction outcome unknown. Disconnect and reconnect, then verify the data before retrying.")
    }
}

impl std::error::Error for SessionLoss {}

pub(crate) fn session_lost(error: &anyhow::Error) -> bool {
    error.is::<SessionLoss>() || error.downcast_ref::<oracle_rs::Error>().is_some_and(lost_connection)
}

fn lost_connection(error: &oracle_rs::Error) -> bool {
    error.is_connection_error() || matches!(error,
        oracle_rs::Error::ConnectionNotReady |
        oracle_rs::Error::OracleError { code: 28 | 1012 | 3113 | 3114 | 3135 | 12537 | 12547 | 12570 | 12571, .. })
}

fn plan_nodes(rows: Vec<Vec<serde_json::Value>>) -> Vec<ExplainPlanNode> {
        let mut nodes = Vec::new();
        for r in rows {
            let id = r.first().and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let pid = r.get(1).and_then(|v| v.as_i64()).map(|x| x as i32);
            nodes.push(ExplainPlanNode {
                id,
                parent_id: pid,
                depth: r.get(15).and_then(|v|v.as_u64()).unwrap_or(0).min(500) as usize,
                operation: r.get(2).and_then(|v| v.as_str()).unwrap_or("").into(),
                options: r.get(3).and_then(|v| v.as_str()).unwrap_or("").into(),
                object_owner: r.get(4).and_then(|v| v.as_str()).unwrap_or("").into(),
                object_name: r.get(5).and_then(|v| v.as_str()).unwrap_or("").into(),
                object_type: r.get(6).and_then(|v| v.as_str()).unwrap_or("").into(),
                cost: r.get(7).and_then(|v| v.as_i64()).unwrap_or(0),
                cardinality: r.get(8).and_then(|v| v.as_i64()).unwrap_or(0),
                bytes: r.get(9).and_then(|v| v.as_i64()).unwrap_or(0),
                cpu_cost: r.get(10).and_then(|v| v.as_i64()).unwrap_or(0),
                io_cost: r.get(11).and_then(|v| v.as_i64()).unwrap_or(0),
                access_predicates: r.get(12).and_then(|v| v.as_str()).unwrap_or("").into(),
                filter_predicates: r.get(13).and_then(|v| v.as_str()).unwrap_or("").into(),
                optimizer: r.get(14).and_then(|v| v.as_str()).unwrap_or("").into(),
            });
        }
    nodes
}

impl OracleThinBackend {
    #[allow(clippy::too_many_arguments)]
    pub async fn connect(
        host: &str,
        port: u16,
        service_name: &str,
        sid: &str,
        use_sid: bool,
        use_tls: bool,
        wallet_path: &str,
        user: &str,
        password: &str,
        connect_as: ConnectAs,
        read_only: bool,
        instance_name: &str,
    ) -> Result<Self> {
        if host.trim().is_empty() {
            return Err(anyhow!("Oracle host is required for live Direct/TNS connection"));
        }
        anyhow::ensure!(!instance_name.contains(['(', ')', '=']), "Invalid Oracle instance name");
        let params = OracleConnectParams {
            host: host.trim().to_string(),
            port,
            service_name: service_name.trim().to_string(),
            sid: sid.trim().to_string(),
            use_sid,
            use_tls,
            wallet_path: wallet_path.trim().to_string(),
            user: user.trim().to_string(),
            password: password.to_string(),
            connect_as,
            instance_name: instance_name.trim().to_owned(),
        };
        super::login::phase("configuration");
        let cfg = params.build_config()?;
        let conn = Connection::connect_with_progress(cfg, super::login::phase)
            .await
            .map_err(|e| {
                let message = format!("Oracle Login failed ({host}:{port}): {e}");
                anyhow::Error::new(e).context(message)
            })?;

        super::login::phase("module");

        if let Err(error) = conn
            .execute("BEGIN DBMS_APPLICATION_INFO.SET_MODULE('Voad', NULL); END;", &[])
            .await
            && (lost_connection(&error) || !matches!(error, oracle_rs::Error::OracleError { .. }))
        {
            return Err(error.into());
        }

        // Read version directly from negotiated server_info (avoids v$version ORA-00942 drops)
        let si = conn.server_info().await;
        let server_version = format!("Oracle Database ({:?})", si);

        super::login::phase("instance");
        let instance_name = match conn
            .query("SELECT SYS_CONTEXT('USERENV', 'INSTANCE_NAME') FROM DUAL", &[])
            .await
        {
            Ok(res) => res
                .first()
                .and_then(|r| r.get_string(0))
                .unwrap_or("ORCL")
                .to_string(),
            Err(error) if lost_connection(&error) || !matches!(error, oracle_rs::Error::OracleError { .. }) => {
                return Err(error.into());
            }
            Err(_) => {
                if !service_name.is_empty() {
                    service_name.to_uppercase()
                } else if !sid.is_empty() {
                    sid.to_uppercase()
                } else {
                    "ORCL".into()
                }
            }
        };

        Ok(Self {
            params,
            conn: Mutex::new(conn),
            write_pending: AtomicBool::new(false),
            table_keys_prepared: AtomicBool::new(false),
            table_keys_attempted: AtomicBool::new(false),spool:None,
            editor_catalog: Mutex::new(None),
            pre_12c: si.protocol_version < oracle_rs::constants::version::MIN_LARGE_SDU,
            server_version,
            instance_name,
            user: user.to_uppercase(),
            read_only,
        })
    }

    fn ensure_transaction(&self, conn: &Connection) -> Result<()> {
        anyhow::ensure!(!conn.is_closed() || !self.write_pending.load(Ordering::Relaxed), SessionLoss::UnknownTransaction);
        Ok(())
    }

    fn record_result<T>(&self, conn: &Connection, sql: &str, mut result: Result<T>) -> Result<T> {
        let write = !crate::db::editor::independent_read(sql);
        if let Err(ref mut error) = result {
            if conn.is_closed() || error.downcast_ref::<oracle_rs::Error>().is_some_and(lost_connection) {
                conn.mark_closed();
                let pending = write || self.write_pending.load(Ordering::Relaxed);
                self.write_pending.store(pending, Ordering::Relaxed);
                if let Some(SessionLoss::TimedOut { unknown, .. }) = error.downcast_mut() {
                    *unknown |= pending;
                    return result;
                }
                return result.context(if pending {
                    SessionLoss::UnknownTransaction
                } else {
                    SessionLoss::Disconnected
                });
            }
        } else if write {
            let complete = matches!(sql.trim_end_matches(';').trim(), "COMMIT" | "ROLLBACK");
            self.write_pending.store(!complete, Ordering::Relaxed);
        }
        result
    }

    async fn reconnect_locked(&self, guard: &mut Connection) -> Result<()> {
        self.ensure_transaction(guard)?;
        let cfg = self.params.build_config()?;
        let new_conn = Connection::connect_with_config(cfg).await.map_err(|e| {
            anyhow!(
                "Auto-reconnect failed ({}:{}): {e}",
                self.params.host,
                self.params.port
            )
        })?;
        let _ = new_conn
            .execute(
                "BEGIN DBMS_APPLICATION_INFO.SET_MODULE('Voad', NULL); END;",
                &[],
            )
            .await;
        *guard = new_conn;
        Ok(())
    }

    async fn catalog_objects(
        &self,
        schema: &str,
        object_type: &str,
        selection: schema::Selection<'_>,
    ) -> Result<Vec<SchemaObjectSummary>> {
        let ot_upper = object_type.to_uppercase();
        let ora_type = match ot_upper.as_str() {
            "TABLES" => "TABLE",
            "VIEWS" => "VIEW",
            "INDEXES" => "INDEX",
            "PROCEDURES" => "PROCEDURE",
            "FUNCTIONS" => "FUNCTION",
            "PACKAGES" => "PACKAGE",
            "TRIGGERS" => "TRIGGER",
            "SEQUENCES" => "SEQUENCE",
            "SYNONYMS" => "SYNONYM",
            "MATERIALIZED VIEWS" => "MATERIALIZED VIEW",
            "TYPES" => "TYPE",
            "DB LINKS" => "DATABASE LINK",
            "DIRECTORIES" => "DIRECTORY",
            "JOBS" => "JOB",
            "SCHEDULER JOBS" => "SCHEDULER JOB",
            "USERS" => "USER",
            "TABLESPACES" => "TABLESPACE",
            other => other,
        };
        if self.pre_12c && matches!(ora_type, "SQL TRANSLATION PROFILE" | "UNIFIED AUDIT POLICY") {
            anyhow::bail!("{ora_type} requires Oracle 12c or later. This database uses Oracle 11g.");
        }
        // Some Toad categories are dictionary collections rather than ALL_OBJECTS types.
        let catalog = match ora_type {
            "CONSTRAINT" => Some((
                "all_constraints",
                "owner",
                "constraint_name",
                "status",
                true,
            )),
            "DATABASE LINK" => Some(("all_db_links", "owner", "db_link", "'VALID'", true)),
            "USER" => Some(("all_users", "username", "username", "'VALID'", false)),
            "ROLE" => Some(("dba_roles", "'SYS'", "role", "'VALID'", false)),
            "PROFILE" => Some(("dba_profiles", "'SYS'", "profile", "'VALID'", false)),
            "TABLESPACE" => Some((
                "dba_tablespaces",
                "'SYS'",
                "tablespace_name",
                "status",
                false,
            )),
            "CONTEXT" => Some(("dba_context", "schema", "namespace", "'VALID'", true)),
            "DIRECTORY" => Some(("all_directories", "owner", "directory_name", "'VALID'", false)),
            "EDITION" => Some(("all_editions", "'SYS'", "edition_name", "usable", false)),
            "EVALUATION CONTEXT" => Some((
                "all_evaluation_contexts",
                "evaluation_context_owner",
                "evaluation_context_name",
                "'VALID'",
                true,
            )),
            "JOB" => Some(("user_jobs", "schema_user", "TO_CHAR(job)", "broken", true)),
            "SCHEDULER JOB" => Some(("all_scheduler_jobs", "owner", "job_name", "state", true)),
            "JOB CLASS" => Some((
                "all_scheduler_job_classes",
                if self.pre_12c { "'SYS'" } else { "owner" },
                "job_class_name",
                "'VALID'",
                false,
            )),
            "MATERIALIZED VIEW LOG" => {
                Some(("all_mview_logs", "log_owner", "master", "'VALID'", true))
            }
            "TRANSFORM" => Some(("all_transformations","owner","name","'VALID'",true)),
            "OUTLINE" => Some(("user_outlines", "USER", "name", "used", false)),
            "PROGRAM" => Some((
                "all_scheduler_programs",
                "owner",
                "program_name",
                "enabled",
                true,
            )),
            "QUEUE" => Some(("all_queues", "owner", "name", "'VALID'", true)),
            "QUEUE TABLE" => Some(("all_queue_tables", "owner", "queue_table", "'VALID'", true)),
            "REFRESH GROUP" => Some(("all_refresh", "rowner", "rname", "broken", true)),
            "RESOURCE PLAN" => Some(("dba_rsrc_plans", "'SYS'", "plan", "'VALID'", false)),
            "RULE" => Some(("all_rules", "rule_owner", "rule_name", "'VALID'", true)),
            "RULE SET" => Some((
                "all_rule_sets",
                "rule_set_owner",
                "rule_set_name",
                "'VALID'",
                true,
            )),
            "SCHEDULE" => Some((
                "all_scheduler_schedules",
                "owner",
                "schedule_name",
                "'VALID'",
                true,
            )),
            "SCHEDULER GROUP" => Some((
                "all_scheduler_groups",
                "owner",
                "group_name",
                "enabled",
                true,
            )),
            "SQL PROFILE" => Some(("dba_sql_profiles", "'SYS'", "name", "status", false)),
            "SQL TRANSLATION PROFILE" => Some((
                "all_sql_translation_profiles",
                "owner",
                "profile_name",
                "'VALID'",
                true,
            )),
            "UNIFIED AUDIT POLICY" => Some((
                "audit_unified_policies",
                "'SYS'",
                "policy_name",
                "'VALID'",
                false,
            )),
            "WINDOW" => Some((
                "all_scheduler_windows",
                if self.pre_12c { "'SYS'" } else { "owner" },
                "window_name",
                "enabled",
                false,
            )),
            "WINDOW GROUP" => Some((
                "all_scheduler_window_groups",
                "'SYS'",
                "window_group_name",
                "enabled",
                false,
            )),
            // XE 11g grants SELECT on the SYS view without a public synonym.
            "XML SCHEMA" => Some((
                if self.pre_12c { "sys.all_xml_schemas" } else { "all_xml_schemas" },
                "owner", "schema_url", "'VALID'", true,
            )),
            _ => None,
        };
        let object_type = super::sql_literal(&serde_json::json!(ora_type));
        let schema = super::sql_literal(&serde_json::json!(schema));
        let sql = if let Some((view, owner, name, status, scoped)) = catalog {
            let condition = if scoped {
                format!(" WHERE {owner} = {schema}")
            } else {
                String::new()
            };
            format!("SELECT DISTINCT {owner} AS object_owner, {name} AS object_name, {object_type} AS object_type,
                    {status} AS status, CAST(NULL AS VARCHAR2(10)) AS created, CAST(NULL AS VARCHAR2(10)) AS last_ddl, CAST(NULL AS VARCHAR2(1)) AS extra FROM {view}{condition}")
        } else {
            let condition = if ora_type == "INVALID OBJECTS" {
                "status <> 'VALID'".to_string()
            } else {
                format!("object_type = {object_type}")
            };
            format!("SELECT owner AS object_owner, object_name, object_type, status,
                    TO_CHAR(created,'YYYY-MM-DD') AS created, TO_CHAR(last_ddl_time,'YYYY-MM-DD') AS last_ddl,
                    CAST(NULL AS VARCHAR2(1)) AS extra FROM all_objects WHERE owner = {schema} AND {condition}")
        };
        let (sql, limit) = selection.query(&sql);
        // ALL_CONTEXT only lists namespaces active in this session.
        let (_, rows) = match self.browser_rows(&sql, limit).await {
            Err(e) if ora_type=="TABLESPACE" && (e.to_string().contains("ORA-00942") || e.to_string().contains("ORA-01031"))=>{
                self.browser_rows(&sql.replacen("FROM dba_tablespaces ", "FROM user_tablespaces ", 1),limit).await?
            }
            Err(e) if ora_type=="CONTEXT" && (e.to_string().contains("ORA-00942") || e.to_string().contains("ORA-01031"))=>{
                self.browser_rows(&sql.replacen("FROM dba_context ", "FROM all_context ", 1),limit).await?
            }
            result=>result?,
        };
        Ok(rows
            .into_iter()
            .map(|r| SchemaObjectSummary {
                owner: r.first().and_then(|v| v.as_str()).unwrap_or("").into(),
                name: r.get(1).and_then(|v| v.as_str()).unwrap_or("").into(),
                object_type: r.get(2).and_then(|v| v.as_str()).unwrap_or("").into(),
                status: r.get(3).and_then(|v| v.as_str()).unwrap_or("VALID").into(),
                created: r.get(4).and_then(|v| v.as_str()).unwrap_or("").into(),
                last_ddl: r.get(5).and_then(|v| v.as_str()).unwrap_or("").into(),
                extra: r.get(6).and_then(|v| v.as_str()).unwrap_or("").into(),
            })
            .collect())
    }

    async fn query_raw(&self, sql: &str, max_rows: usize) -> Result<(Vec<ColumnMeta>, Vec<Vec<serde_json::Value>>)> {
        let start=Instant::now();
        let result=super::monitor::traced(sql,self.query_raw_inner(sql,max_rows)).await;
        self.record_catalog(sql,start,&result).await;
        result
    }
    async fn record_catalog(&self,sql:&str,start:Instant,result:&Result<(Vec<ColumnMeta>,Vec<Vec<serde_json::Value>>)>) {
        let Some((store,label))=&self.spool else{return};
        if !store.capture_internal.load(Ordering::Relaxed)||super::monitor::TRACE.try_with(|_|()).is_ok(){return;}
        let (status,rows)=match result{Ok((_,rows))=>("OK",format!("{} rows",rows.len())),Err(_)=>("ERROR",String::new())};
        let (db,label,sql,ms)=(store.clone(),label.clone(),sql.to_string(),start.elapsed().as_millis() as u64);
        let task=tokio::task::spawn_blocking(move||db.add_spool(&label,&sql,ms,status,&rows).map(|_|()));
        if let Err(e)=task.await.map_err(anyhow::Error::from).and_then(|v|v)
            && let Ok(mut notice)=store.capture_error.lock(){*notice=Some(e.to_string());}
    }
    async fn query_raw_inner(&self, sql: &str, max_rows: usize) -> Result<(Vec<ColumnMeta>, Vec<Vec<serde_json::Value>>)> {
        let mut conn = self.conn.lock().await;
        if conn.is_closed() {
            self.reconnect_locked(&mut conn).await?;
        }
        let qr = match conn.query(sql, &[]).await {
            Ok(qr) => {
                if !crate::db::editor::independent_read(sql) {
                    self.write_pending.store(true, Ordering::Relaxed);
                }
                qr
            }
            Err(error) if lost_connection(&error)
                && !matches!(error, oracle_rs::Error::ConnectionClosedByServer(_))
                && !self.write_pending.load(Ordering::Relaxed)
                && crate::db::editor::independent_read(sql) => {
                self.reconnect_locked(&mut conn).await?;
                conn.query(sql, &[]).await?
            }
            Err(error) => return self.record_result(&conn, sql, Err(error.into())),
        };
        let columns: Vec<ColumnMeta> = qr
            .columns
            .iter()
            .map(|c| ColumnMeta {
                name: c.name.clone(),
                data_type: format!("{:?}", c.oracle_type),
                nullable: c.nullable,
            })
            .collect();
        let mut rows = Vec::new();
        for row in qr.rows.iter().take(max_rows) {
            let mut output = Vec::with_capacity(columns.len());
            for (column, value) in qr.columns.iter().zip(row.values()) {
                let cell = if let Value::Lob(lob) = value {
                    if matches!(column.oracle_type, oracle_rs::OracleType::Clob) {
                        let text = match lob.as_locator() {
                            Some(locator) => Some(
                                conn.read_clob(locator)
                                    .await
                                    .map_err(|error| anyhow!("Could not read CLOB: {error}"))?,
                            ),
                            None => lob.as_string()?,
                        };
                        text.map_or(serde_json::Value::Null, serde_json::Value::String)
                    } else {
                        lob.size().map_or(serde_json::Value::Null, |size| {
                            serde_json::json!(format!("<LOB {size} bytes>"))
                        })
                    }
                } else if column.oracle_type == oracle_rs::OracleType::Number
                    && let Some(text) = value.as_str()
                    && let Ok(number) = text.parse::<serde_json::Number>()
                {
                    serde_json::Value::Number(number)
                } else {
                    oracle_value_to_json(value)
                };
                output.push(cell);
            }
            rows.push(output);
        }
        Ok((columns, rows))
    }

    fn is_mutating(sql: &str) -> bool {
        let u = crate::sql_engine::strip_leading_comments(sql).to_uppercase();
        u.starts_with("INSERT")
            || u.starts_with("UPDATE")
            || u.starts_with("DELETE")
            || u.starts_with("MERGE")
            || u.starts_with("DROP")
            || u.starts_with("ALTER")
            || u.starts_with("CREATE")
            || u.starts_with("TRUNCATE")
            || u.starts_with("GRANT")
            || u.starts_with("REVOKE")
    }
}

#[async_trait]
impl OracleBackend for OracleThinBackend {
    async fn execute_editor(&self, sql: &str, settings: &crate::db::editor::Settings,
        cancel: crate::db::editor::Cancel, emit: crate::db::editor::Emit<'_>) -> Result<crate::db::editor::Outcome> {
        self.run_editor(sql, settings, cancel, emit).await
    }
    async fn editor_suggestions(&self, owner:&str,prefix:&str,scope:&crate::db::editor::Scope) -> Result<Vec<crate::db::editor::Suggestion>> {
        self.lookup_editor_catalog(owner,prefix,scope).await
    }
    async fn execute_statement(&self, sql: &str, max_rows: usize) -> Result<QueryResult> {
        let trimmed = sql.trim();
        let trimmed = trimmed.strip_suffix("\n/").unwrap_or(trimmed).trim_end();
        let effective = crate::sql_engine::strip_leading_comments(trimmed);
        let upper = effective.to_uppercase();
        let plsql = crate::sql_engine::is_plsql_unit(effective);
        let trimmed = if plsql {
            trimmed
        } else {
            trimmed.trim_end_matches(';').trim_end()
        };
        if effective.is_empty() {
            return Err(anyhow!("Empty SQL statement"));
        }
        if self.read_only && (plsql || Self::is_mutating(effective)) {
            return Err(anyhow!("Session is Read-Only: DML/DDL statements are blocked."));
        }
        let start = Instant::now();
        let is_select = upper.starts_with("SELECT") || upper.starts_with("WITH");

        if is_select {
            let (columns, rows) = self.query_raw(trimmed, max_rows).await?;
            let elapsed = start.elapsed().as_millis() as u64;
            let row_cnt = rows.len();
            Ok(QueryResult {
                columns,
                rows,
                rows_affected: row_cnt as u64,
                elapsed_ms: elapsed,
                statement_type: "SELECT".into(),
                message: format!("{} row(s) fetched in {} ms", row_cnt, elapsed),
                dbms_output: Vec::new(),
                auto_trace: vec![
                    AutoTraceStat { name: "elapsed time (ms)".into(), value: elapsed as i64 },
                    AutoTraceStat { name: "rows fetched".into(), value: row_cnt as i64 },
                ],
                warnings: Vec::new(),
                editable_table: None,
            })
        } else {
            let mut conn = self.conn.lock().await;
            if conn.is_closed() {
                self.reconnect_locked(&mut conn).await?;
            }
            // The server may have applied this statement before its reply was lost.
            let result = reply::transaction(&conn, &upper, conn.execute(trimmed, &[])).await;
            let res = self.record_result(&conn, &upper, result)?;
            let elapsed = start.elapsed().as_millis() as u64;
            let affected = res.rows_affected;
            let stype = upper.split_whitespace().next().unwrap_or("SQL").to_string();
            Ok(QueryResult {
                columns: Vec::new(),
                rows: Vec::new(),
                rows_affected: affected,
                elapsed_ms: elapsed,
                statement_type: stype.clone(),
                message: format!("{} completed ({} rows affected) in {} ms", stype, affected, elapsed),
                dbms_output: Vec::new(),
                auto_trace: vec![
                    AutoTraceStat { name: "elapsed time (ms)".into(), value: elapsed as i64 },
                    AutoTraceStat { name: "rows affected".into(), value: affected as i64 },
                ],
                warnings: Vec::new(),
                editable_table: None,
            })
        }
    }

    async fn execute_script(&self, script: &str, max_rows: usize) -> Result<ScriptExecutionResult> {
        let start = Instant::now();
        let stmts = split_statements(script);
        let mut results = Vec::new();
        let mut out_text = String::new();
        let mut errors = 0;
        for (idx, stmt) in stmts.iter().enumerate() {
            match self.execute_statement(stmt, max_rows).await {
                Ok(qr) => {
                    out_text.push_str(&format!("[Statement {}] {}\n", idx + 1, qr.message));
                    results.push(ScriptStatementResult {
                        partial: false,
                        cancelled: false,
                        index: idx + 1,
                        sql: stmt.clone(),
                        ok: true,
                        elapsed_ms: qr.elapsed_ms,
                        message: qr.message,
                        rows_affected: qr.rows_affected,
                        row_count: qr.rows.len(),
                        columns: qr.columns,
                        rows: qr.rows,
                    });
                }
                Err(e) => {
                    errors += 1;
                    let lost = session_lost(&e);
                    let msg = format!("ERROR: {}", super::editor::execution_error(&e));
                    out_text.push_str(&format!("[Statement {}] {}\n", idx + 1, msg));
                    results.push(ScriptStatementResult {
                        partial: false,
                        cancelled: false,
                        index: idx + 1,
                        sql: stmt.clone(),
                        ok: false,
                        elapsed_ms: 0,
                        message: msg,
                        rows_affected: 0,
                        row_count: 0,
                        columns: Vec::new(),
                        rows: Vec::new(),
                    });
                    if lost {
                        out_text.push_str("Script stopped after losing the Oracle connection.\n");
                        break;
                    }
                }
            }
        }
        Ok(ScriptExecutionResult {
            environment:Default::default(),
            statements: results,
            script_output: out_text,
            dbms_output: Vec::new(),
            total_elapsed_ms: start.elapsed().as_millis() as u64,
            error_count: errors,
        })
    }

    async fn cached_plan(&self, sql_id:&str, child:u32)->Result<ExplainPlanResult>{
        let start=Instant::now();
        anyhow::ensure!(sql_id.len()==13 && sql_id.bytes().all(|c|c.is_ascii_lowercase()||c.is_ascii_digit()),"Enter a 13-character Oracle SQL ID.");
        let (_,rows)=self.query_raw(&format!(
            "SELECT p.id,p.parent_id,p.operation,p.options,p.object_owner,p.object_name,p.object_type,
             p.cost,p.cardinality,p.bytes,p.cpu_cost,p.io_cost,p.access_predicates,p.filter_predicates,p.optimizer,p.depth,
             s.sql_text,s.plan_hash_value FROM v$sql_plan p JOIN v$sql s ON s.sql_id=p.sql_id AND s.child_number=p.child_number
             AND s.child_address=p.child_address AND s.plan_hash_value=p.plan_hash_value
             WHERE p.sql_id='{sql_id}' AND p.child_number={child} ORDER BY p.id"),10001).await?;
        anyhow::ensure!(!rows.is_empty(),"Cursor not found on this instance. Check SQL ID and child number or refresh the shared pool listing.");
        anyhow::ensure!(rows.len()<=10000 && rows.iter().filter(|r|r.first().and_then(|v|v.as_i64())==Some(0)).count()==1,"The cached plan is ambiguous or too large.");
        let sql=rows[0].get(16).and_then(|v|v.as_str()).unwrap_or("").to_string();
        let hash=rows[0][17].clone();
        let nodes=plan_nodes(rows);
        let text=match self.query_raw(&format!("SELECT plan_table_output FROM TABLE(DBMS_XPLAN.DISPLAY_CURSOR('{sql_id}',{child},'TYPICAL'))"),10000).await{
            Ok((_,v))=>v.iter().filter_map(|r|r.first()?.as_str()).collect::<Vec<_>>().join("\n"),
            Err(e)=>format!("DBMS_XPLAN unavailable. {e}"),
        };
        Ok(ExplainPlanResult{sql,nodes,dbms_xplan_text:format!("SQL ID {sql_id}, child {child}, plan hash {hash}\n{text}"),elapsed_ms:start.elapsed().as_millis() as u64})
    }

    async fn explain_plan(&self, sql: &str) -> Result<ExplainPlanResult> {
        let start = Instant::now();
        let stmt_id = format!("VOAD_{}", &Uuid::new_v4().simple().to_string()[..12]);
        let clean = sql.trim().trim_end_matches(';');
        {
            let conn = self.conn.lock().await;
            self.ensure_transaction(&conn)?;
            let command=format!("EXPLAIN PLAN SET STATEMENT_ID = '{}' FOR {}", stmt_id, clean);
            super::monitor::traced(&command,conn.execute(&command,&[]))
                .await
                .map_err(|e| anyhow!("EXPLAIN PLAN failed: {e}"))?;
        }
        let (_, rows) = self
            .query_raw(
                &format!(
                    "SELECT id, parent_id, operation, options, object_owner, object_name, object_type, \
                     NVL(cost,0), NVL(cardinality,0), NVL(bytes,0), NVL(cpu_cost,0), NVL(io_cost,0), \
                     NVL(access_predicates,''), NVL(filter_predicates,''), NVL(optimizer,''), depth \
                     FROM plan_table WHERE statement_id = '{}' ORDER BY id",
                    stmt_id
                ),
                500,
            )
            .await?;
        let nodes=plan_nodes(rows);
        anyhow::ensure!(!nodes.is_empty(),"Oracle returned no plan steps. Check PLAN_TABLE and session access.");
        let xplan = match self
            .query_raw(
                &format!("SELECT plan_table_output FROM TABLE(DBMS_XPLAN.DISPLAY('PLAN_TABLE','{}','TYPICAL'))", stmt_id),
                500,
            )
            .await
        {
            Ok((_, xrows)) => xrows
                .into_iter()
                .filter_map(|r| r.first().and_then(|v| v.as_str()).map(|s| s.to_string()))
                .collect::<Vec<_>>()
                .join("\n"),
            Err(e) => format!("DBMS_XPLAN output unavailable. {e}"),
        };
        Ok(ExplainPlanResult {
            sql: clean.into(),
            nodes,
            dbms_xplan_text: xplan,
            elapsed_ms: start.elapsed().as_millis() as u64,
        })
    }

    async fn commit(&self) -> Result<String> {
        let conn = self.conn.lock().await;
        self.ensure_transaction(&conn)?;
        let result = reply::transaction(&conn, "COMMIT", conn.commit()).await;
        self.record_result(&conn, "COMMIT", result)?;
        Ok("Commit complete.".into())
    }

    async fn rollback(&self) -> Result<String> {
        let conn = self.conn.lock().await;
        self.ensure_transaction(&conn)?;
        let result = reply::transaction(&conn, "ROLLBACK", conn.rollback()).await;
        self.record_result(&conn, "ROLLBACK", result)?;
        Ok("Rollback complete.".into())
    }

    async fn ping(&self) -> Result<String> {
        self.conn.lock().await.ping().await.map_err(|e| anyhow!("{e}"))?;
        Ok("Oracle connection is alive (PING OK).".into())
    }

    async fn set_current_schema(&self, schema: &str) -> Result<()> {
        let safe: String = schema.chars().filter(|c| c.is_alphanumeric() || *c == '_' || *c == '$').collect();
        self.conn
            .lock()
            .await
            .execute(&format!("ALTER SESSION SET CURRENT_SCHEMA = {}", safe), &[])
            .await
            .map_err(|e| anyhow!("{e}"))?;
        Ok(())
    }

    async fn list_schemas(&self, only_with_objects: bool) -> Result<Vec<String>> {
        let sql = if only_with_objects {
            "SELECT DISTINCT owner FROM all_objects ORDER BY owner"
        } else {
            "SELECT username FROM all_users ORDER BY username"
        };
        let (_, rows) = self.query_raw(sql, 2000).await?;
        Ok(rows
            .into_iter()
            .filter_map(|r| r.first().and_then(|v| v.as_str()).map(|s| s.to_string()))
            .collect())
    }

    async fn list_objects(
        &self,
        schema: &str,
        object_type: &str,
        filter: Option<&str>,
    ) -> Result<Vec<SchemaObjectSummary>> {
        self.catalog_objects(schema, object_type, schema::Selection::List(filter)).await
    }

    async fn get_object_detail(
        &self,
        schema: &str,
        object_type: &str,
        name: &str,
    ) -> Result<ObjectDetailResponse> {
        let mut detail = self.get_browser_detail(schema, object_type, name).await?;
        for tab in detail.tabs.iter_mut().filter(|tab| tab.kind == "lazy_grid") {
            *tab = self.get_browser_grid(&detail.owner, &detail.object_type, &detail.name, &tab.tab_id).await?;
        }
        if let Some(tab) = detail.tabs.iter_mut().find(|t| t.kind == "lazy_script") {
            let result = self
                .get_browser_script(&detail.owner, &detail.object_type, &detail.name)
                .await;
            tab.set_script(result.map_err(|e| format!("{e:#}")));
        }
        Ok(detail)
    }

    // Pay the dictionary hard parse once, off the foreground connection. Never
    // use rows from a different session for display or permission checks.
    async fn prepare_table_keys(&self, owner: &str, table: &str) {
        if self.pre_12c || !matches!(self.params.connect_as, ConnectAs::Normal)
            || self.table_keys_prepared.load(Ordering::Relaxed)
            || self.table_keys_attempted.swap(true, Ordering::Relaxed)
        {
            return;
        }
        let Ok(mut slot) = self.editor_catalog.try_lock() else { return };
        // Take ownership so a timeout cannot leave a half-read cursor in the pool.
        let existing = slot.take();
        drop(slot);
        let prepare = async {
            let conn = match existing {
                Some(conn) if !conn.is_closed() => conn,
                _ => Connection::connect_with_config(
                    self.params.build_config()?.with_statement_cache_size(0)
                ).await?,
            };
            let binds = ["C",owner,owner,table].map(|v| Value::String(v.into()));
            let page = conn.query_prefetched(schema::TABLE_KEYS, &binds, 1).await?;
            conn.discard_query_cursor(page.cursor_id).await;
            Ok::<_,anyhow::Error>(conn)
        };
        if let Ok(Ok(conn)) = tokio::time::timeout(Duration::from_secs(4),prepare).await {
            if let Ok(mut slot) = self.editor_catalog.try_lock() && slot.is_none() {
                *slot = Some(conn);
            }
            self.table_keys_prepared.store(true,Ordering::Relaxed);
        }
    }

    async fn get_browser_grid(
        &self, owner: &str, kind: &str, name: &str, page: &str,
    ) -> Result<ObjectDetailTab> {
        let label = schema::grid_label(kind, page)
            .ok_or_else(|| anyhow!("Unsupported metadata page {kind}.{page}"))?;
        // Keep the simple Constraints query on a first visit and for 11g LONG.
        // Reuse the shared statement after warmup or a successful Referential read.
        // This flag is just a plan preference. No rows are retained here.
        let references = page == "referential";
        if !self.pre_12c && kind == "TABLE"
            && (references || (page == "constraints" && self.table_keys_prepared.load(Ordering::Relaxed)))
        {
            let mode = if references { "R" } else { "C" };
            let binds = [mode, owner, owner, name].map(|v| Value::String(v.into()));
            let mut grid = self.browser_rows_bound(schema::TABLE_KEYS, &binds, crate::db::SCHEMA_DETAIL_LIMIT).await;
            if references && let Ok((columns, _)) = &mut grid {
                let labels = ["OWNER", "TABLE_NAME", "CONSTRAINT_NAME", "DELETE_RULE", "STATUS"];
                for (column, label) in columns.iter_mut().zip(labels) {
                    column.name = label.into();
                }
                self.table_keys_prepared.store(true, Ordering::Relaxed);
            }
            return Ok(make_grid(page, label, grid));
        }
        let (sql, bindings) = schema::bound_grid(kind, page, owner, name, self.pre_12c)
            .ok_or_else(|| anyhow!("Missing metadata query for {kind}.{page}"))?;
        Ok(make_grid(page, label, self.browser_rows_bound(&sql, &bindings, crate::db::SCHEMA_DETAIL_LIMIT).await))
    }

    async fn get_browser_script(&self, owner: &str, kind: &str, name: &str) -> Result<String> {
        let sql = schema::script_query(owner, kind, name)?;
        let (_, rows) = self.browser_rows(&sql, 1).await?;
        rows.first()
            .and_then(|row| row.first())
            .and_then(|value| value.as_str())
            .filter(|text| !text.trim().is_empty())
            .map(str::to_owned)
            .ok_or_else(|| anyhow!("No DDL returned for {owner}.{name} ({kind})."))
    }

    async fn get_browser_detail(
        &self,
        schema: &str,
        object_type: &str,
        name: &str,
    ) -> Result<ObjectDetailResponse> {
        let s = schema.replace('\'', "''");
        let n = name.replace('\'', "''");
        let ot = object_type.to_uppercase();
        if matches!(ot.as_str(), "USER" | "USERS") {
            return self.user_detail(name).await;
        }
        let objects = self.catalog_objects(schema, &ot, schema::Selection::Detail(name)).await?;
        let object = objects
            .iter()
            .find(|item| item.name == name)
            .or_else(|| {
                objects
                    .iter()
                    .find(|item| item.name == name.to_ascii_uppercase())
            })
            .cloned()
            .ok_or_else(|| anyhow!("Object {schema}.{name} does not exist or is not accessible"))?;
        let ot = object.object_type.clone();
        let s = if object.owner == schema {
            s
        } else {
            object.owner.replace('\'', "''")
        };
        let n = if object.name == name {
            n
        } else {
            object.name.replace('\'', "''")
        };
        let mut tabs = Vec::new();

        let script = if schema::deferred_script(&ot) {
            ObjectDetailTab {
                tab_id: "script".into(),
                label: "Script".into(),
                kind: "lazy_script".into(),
                columns: vec![],
                rows: vec![],
                text: None,
                kv: vec![],
            }
        } else {
            let ddl_type = match ot.as_str() {
                "PROCEDURES" | "PROCEDURE" => "PROCEDURE",
                "FUNCTIONS" | "FUNCTION" => "FUNCTION",
                "PACKAGES" | "PACKAGE" => "PACKAGE",
                "TRIGGERS" | "TRIGGER" => "TRIGGER",
                "SEQUENCES" | "SEQUENCE" => "SEQUENCE",
                "DATABASE LINK" => "DB_LINK",
                "PROGRAM" | "RULE" | "SCHEDULER JOB" | "SCHEDULE" | "WINDOW" | "JOB CLASS"
                | "WINDOW GROUP" | "RULE SET" | "EVALUATION CONTEXT" => "PROCOBJ",
                "MATERIALIZED VIEW LOG" => "MATERIALIZED_VIEW_LOG",
                "XML SCHEMA" => "XMLSCHEMA",
                "PACKAGE BODY" => "PACKAGE_BODY",
                "TYPE BODY" => "TYPE_BODY",
                other => other,
            };
            let ddl_type = ddl_type.replace(' ', "_").replace('\'', "''");
            let args = if matches!(
                ot.as_str(),
                "ROLE" | "PROFILE" | "TABLESPACE" | "DIRECTORY" | "CONTEXT" | "EDITION"
            ) {
                format!("'{ddl_type}','{n}'")
            } else {
                format!("'{ddl_type}','{n}','{s}'")
            };
            let ddl = if ot == "ROLE" {
                format!(
                    "SELECT REGEXP_REPLACE(DBMS_METADATA.GET_DDL({args}), 'IDENTIFIED BY VALUES ''[^'']*''', 'IDENTIFIED BY <password>', 1, 0, 'i') FROM dual"
                )
            } else {
                format!("SELECT DBMS_METADATA.GET_DDL({args}) FROM dual")
            };
            let ddl_text = match self.browser_rows(&ddl, 1).await {
                Ok((_, r)) => r
                    .first()
                    .and_then(|x| x.first())
                    .and_then(|v| v.as_str())
                    .filter(|text| {
                        !text.is_empty()
                            && (ot != "ROLE" || !text.to_ascii_uppercase().contains("BY VALUES"))
                    })
                    .unwrap_or("-- DDL unavailable")
                    .to_owned(),
                Err(e) => format!("-- DBMS_METADATA.GET_DDL error: {e}"),
            };
            ObjectDetailTab {
                tab_id: "script".into(),
                label: "Script".into(),
                kind: if ddl_text.starts_with("--") {
                    "error"
                } else {
                    "code"
                }
                .into(),
                columns: vec![],
                rows: vec![],
                text: Some(ddl_text),
                kv: vec![],
            }
        };

        if matches!(ot.as_str(), "INDEX" | "INDEXES") {
            // On 11g the index owner may be NULL for an implicit primary key.
            let usage = if self.pre_12c {
                // V$OBJECT_USAGE is always scoped to the logged-in user.
                if !object.owner.eq_ignore_ascii_case(&self.params.user) {
                    Err(anyhow!(
                        "Oracle 11g shows index usage only for the connected owner."
                    ))
                } else {
                    self.browser_rows(&format!("SELECT USER AS owner, index_name, table_name, monitoring, used, start_monitoring, end_monitoring FROM v$object_usage WHERE USER='{s}' AND index_name='{n}'"), crate::db::SCHEMA_DETAIL_LIMIT).await
                }
            } else {
                self.browser_rows(&format!("SELECT owner, index_name, table_name, monitoring, used, start_monitoring, end_monitoring FROM dba_object_usage WHERE owner='{s}' AND index_name='{n}'"), crate::db::SCHEMA_DETAIL_LIMIT).await
            };
            for (id, label, query) in [
                (
                    "columns",
                    "Columns",
                    format!(
                        "SELECT column_position, column_name, descend, column_length, table_owner, table_name FROM all_ind_columns WHERE index_owner='{s}' AND index_name='{n}' ORDER BY column_position"
                    ),
                ),
                (
                    "partitioning",
                    "Partitioning",
                    format!(
                        "SELECT partition_position, partition_name, status, tablespace_name, num_rows, last_analyzed FROM all_ind_partitions WHERE index_owner='{s}' AND index_name='{n}' ORDER BY partition_position"
                    ),
                ),
            ] {
                tabs.push(make_grid(id, label, self.browser_rows(&query, crate::db::SCHEMA_DETAIL_LIMIT).await));
            }
            tabs.push(make_grid("usage", "Usage", usage));
        }
        if matches!(
            ot.as_str(),
            "TABLE" | "TABLES" | "VIEW" | "VIEWS" | "MATERIALIZED VIEW"
        ) {
            tabs.push(make_grid("columns", "Columns", self.browser_rows(&format!("SELECT column_id, column_name, data_type, data_length, nullable FROM all_tab_columns WHERE owner='{}' AND table_name='{}' ORDER BY column_id", s, n), crate::db::SCHEMA_DETAIL_LIMIT).await));
            tabs.push(make_grid("indexes", "Indexes", self.browser_rows(&format!("SELECT index_name, index_type, uniqueness, status, tablespace_name FROM all_indexes WHERE table_owner='{}' AND table_name='{}'", s, n), crate::db::SCHEMA_DETAIL_LIMIT).await));
            // This extra page predates the materialized view layout.
            if ot == "MATERIALIZED VIEW" {
                tabs.push(schema::lazy_grid("constraints", "Constraints"));
            }
            tabs.push(make_grid("triggers", "Triggers", self.browser_rows(&format!("SELECT trigger_name, trigger_type, triggering_event, status FROM all_triggers WHERE table_owner='{}' AND table_name='{}'", s, n), crate::db::SCHEMA_DETAIL_LIMIT).await));
            // Fetch data only on activation with the current WHERE and Limit.
            tabs.push(ObjectDetailTab {
                tab_id: "data".into(),
                label: "Data".into(),
                kind: "lazy_data".into(),
                columns: vec![],
                rows: vec![],
                text: None,
                kv: vec![],
            });
            tabs.push(script);
            if ot == "MATERIALIZED VIEW" {
                tabs.push(make_grid("info","Info",self.browser_rows(&format!("SELECT refresh_mode,refresh_method,build_mode,last_refresh_date,staleness,compile_state FROM all_mviews WHERE owner='{s}' AND mview_name='{n}'"),1).await));
            }
            let grants = format!("SELECT grantee, grantor, privilege, grantable, NULL AS column_name
                FROM all_tab_privs WHERE table_schema='{s}' AND table_name='{n}'
                UNION ALL SELECT grantee, grantor, privilege, grantable, column_name
                FROM all_col_privs WHERE table_schema='{s}' AND table_name='{n}'
                ORDER BY 1,3,5");
            tabs.push(make_grid("grants", "Grants", self.browser_rows(&grants, crate::db::SCHEMA_DETAIL_LIMIT).await));
            tabs.push(make_grid("used_by", "Used By", self.browser_rows(&format!("SELECT owner, name, type, dependency_type FROM all_dependencies WHERE referenced_owner='{s}' AND referenced_name='{n}' AND referenced_type='{ot}'"), crate::db::SCHEMA_DETAIL_LIMIT).await));
            if matches!(ot.as_str(), "TABLE" | "TABLES" | "MATERIALIZED VIEW") {
                tabs.push(make_grid("partitioning","Partitioning",self.browser_rows(&format!(
                    "SELECT partition_position, partition_name, tablespace_name, num_rows, last_analyzed FROM all_tab_partitions WHERE table_owner='{s}' AND table_name='{n}' ORDER BY partition_position"),crate::db::SCHEMA_DETAIL_LIMIT).await));
            }
            if matches!(ot.as_str(), "TABLE" | "TABLES") {
                let mut stats=make_grid("stats_size","Stats/Size",self.browser_rows(&format!(
                    "SELECT num_rows, blocks, avg_row_len, last_analyzed, tablespace_name FROM all_tables
                     WHERE owner='{s}' AND table_name='{n}'"),1).await);
                if let Some(row) = stats.rows.pop() {
                    stats.kind = "kv".into();
                    stats.kv = stats
                        .columns
                        .drain(..)
                        .zip(row)
                        .map(|(col, v)| {
                            (
                                col.name,
                                v.as_str()
                                    .map(str::to_owned)
                                    .unwrap_or_else(|| v.to_string()),
                            )
                        })
                        .collect();
                }
                tabs.push(stats);
            }
            let active_tab = self
                .complete_pages(&ot, &object.owner, &object.name, &mut tabs)
                .await;
            return Ok(ObjectDetailResponse {
                owner: object.owner,
                name: object.name,
                object_type: ot,
                active_tab,
                tabs,
            });
        }

        if !matches!(
            ot.as_str(),
            "ROLE"
                | "PROCEDURE"
                | "FUNCTION"
                | "PACKAGE"
                | "PACKAGE BODY"
                | "TRIGGER"
                | "JAVA CLASS"
                | "JAVA SOURCE"
                | "JAVA RESOURCE"
                | "QUEUE"
                | "QUEUE TABLE"
                | "TABLESPACE"
                | "UNIFIED AUDIT POLICY"
        ) {
            tabs.push(ObjectDetailTab {
                tab_id: "info".into(),
                label: "Info".into(),
                kind: "kv".into(),
                columns: vec![],
                rows: vec![],
                text: None,
                kv: vec![
                    ("Owner".into(), object.owner.clone()),
                    ("Object".into(), object.name.clone()),
                    ("Type".into(), object.object_type.clone()),
                    ("Status".into(), object.status),
                    ("Created".into(), object.created),
                    ("Last DDL".into(), object.last_ddl),
                ],
            });
            let properties = match ot.as_str() {
            "ATTRIBUTE DIMENSION" => Some(format!(
                "SELECT dimension_type, all_member_name, all_member_caption, compile_state
                 FROM all_attribute_dimensions WHERE owner='{s}' AND dimension_name='{n}'"
            )),
            "ANALYTIC VIEW" => Some(format!(
                "SELECT table_owner, table_name, default_aggr, default_measure, compile_state
                 FROM all_analytic_views WHERE owner='{s}' AND analytic_view_name='{n}'"
            )),
            "HIERARCHY" => Some(format!(
                "SELECT dimension_owner, dimension_name, compile_state FROM all_hierarchies
                 WHERE owner='{s}' AND hier_name='{n}'"
            )),
            "RULE" => Some(format!(
                "SELECT rule_condition, rule_evaluation_context_owner, rule_evaluation_context_name, rule_comment
                 FROM all_rules WHERE rule_owner='{s}' AND rule_name='{n}'"
            )),
            "XML SCHEMA" => Some(format!(
                "SELECT schema_url, local, int_objname, qual_schema_url, hier_type, binary, hidden
                 FROM sys.all_xml_schemas WHERE owner='{s}' AND schema_url='{n}'"
            )),
            "PROGRAM" => Some(format!(
                "SELECT program_type, program_action, number_of_arguments, enabled, comments
                 FROM all_scheduler_programs WHERE owner='{s}' AND program_name='{n}'"
            )),
            _ => None,
        };
            if let Some(sql) = properties {
                let (fields, values) = self.browser_rows(&sql, 1).await?;
                let row = values
                    .first()
                    .ok_or_else(|| anyhow!("{ot} {s}.{n} is no longer available"))?;
                let info = tabs.last_mut().expect("Info tab was just added");
                info.kv
                    .extend(fields.iter().zip(row).map(|(column, value)| {
                        (
                            column.name.clone(),
                            value
                                .as_str()
                                .map(str::to_owned)
                                .unwrap_or_else(|| value.to_string()),
                        )
                    }));
            } else if !matches!(ot.as_str(), "INDEX" | "TYPE BODY" | "JAVA RESOURCE") {
                let (_, sql) = super::schema_catalog::catalog(&object.owner, &ot, &object.name);
                let sql = if self.pre_12c {
                    sql.replace("SEARCH_CONDITION_VC", "SEARCH_CONDITION")
                } else {
                    sql
                };
                tabs.pop();
                tabs.push(make_grid(
                    "info",
                    "Info",
                    self.browser_rows(sql.trim_end_matches(';'), crate::db::SCHEMA_DETAIL_LIMIT).await,
                ));
            }
        }
        if matches!(
            ot.as_str(),
            "ATTRIBUTE DIMENSION" | "HIERARCHY" | "ANALYTIC VIEW"
        ) {
            // Attribute dimensions expose metadata only. The two queryable objects
            // put Info after Used By, and get columns from their own catalogs.
            let columns = match ot.as_str() {
                "HIERARCHY" => Some(format!(
                    "SELECT column_name, order_num AS column_id, data_type, nullable FROM all_hier_columns
                     WHERE owner='{s}' AND hier_name='{n}' ORDER BY order_num"
                )),
                "ANALYTIC VIEW" => Some(format!(
                    "SELECT column_name, dimension_name, hier_name, order_num AS column_id, data_type, nullable, role
                     FROM all_analytic_view_columns WHERE owner='{s}' AND analytic_view_name='{n}' ORDER BY order_num"
                )),
                _ => None,
            };
            let info = if let Some(sql) = columns {
                let info = tabs.pop();
                tabs.push(make_grid(
                    "columns",
                    "Columns",
                    self.browser_rows(&sql, crate::db::SCHEMA_DETAIL_LIMIT).await,
                ));
                // Only render_schema_data fetches rows, with the user's filter and limit.
                tabs.push(ObjectDetailTab {
                    tab_id: "data".into(),
                    label: "Data".into(),
                    kind: "lazy_data".into(),
                    columns: vec![],
                    rows: vec![],
                    text: None,
                    kv: vec![],
                });
                info
            } else {
                None
            };
            tabs.push(make_grid(
                "uses",
                "Uses",
                self.browser_rows(
                    &format!(
                "SELECT referenced_owner, referenced_name, referenced_type FROM all_dependencies
                 WHERE owner='{s}' AND name='{n}' AND type='{ot}'
                 ORDER BY referenced_owner, referenced_name, referenced_type"
            ),
                    crate::db::SCHEMA_DETAIL_LIMIT,
                )
                .await,
            ));
            tabs.push(make_grid(
                "used_by",
                "Used By",
                self.browser_rows(
                    &format!(
                        "SELECT owner, name, type FROM all_dependencies
                 WHERE referenced_owner='{s}' AND referenced_name='{n}' AND referenced_type='{ot}'
                 ORDER BY owner, name, type"
                    ),
                    crate::db::SCHEMA_DETAIL_LIMIT,
                )
                .await,
            ));
            if let Some(info) = info {
                tabs.push(info);
            }
            tabs.push(make_grid(
                "grants",
                "Grants",
                self.browser_rows(
                    &format!(
                        "SELECT grantee, grantor, privilege, grantable FROM all_tab_privs
                 WHERE table_schema='{s}' AND table_name='{n}' AND type='{ot}'
                 ORDER BY grantee, privilege"
                    ),
                    crate::db::SCHEMA_DETAIL_LIMIT,
                )
                .await,
            ));
        }
        if ot == "PROGRAM" {
            // XE 21c reports Scheduler grants as UNKNOWN in ALL_TAB_PRIVS.
            // Restrict them to the resolved program owner and name.
            let pages = [
                ("arguments", "Arguments", format!(
                    "SELECT argument_position, argument_name, argument_type, default_value, out_argument
                     FROM all_scheduler_program_args WHERE owner='{s}' AND program_name='{n}'
                     ORDER BY argument_position"
                )),
                ("jobs", "Jobs", format!(
                    "SELECT owner, job_name, schedule_owner, schedule_name, start_date, repeat_interval,
                            end_date, run_count, failure_count, retry_count, comments, enabled, job_class, state
                     FROM all_scheduler_jobs WHERE program_owner='{s}' AND program_name='{n}'
                     ORDER BY owner, job_name"
                )),
                ("grants", "Grants", format!(
                    "SELECT grantee, grantor, privilege, grantable FROM all_tab_privs
                     WHERE table_schema='{s}' AND table_name='{n}' AND type IN ('PROGRAM', 'UNKNOWN')
                     ORDER BY grantee, privilege"
                )),
            ];
            for (id, label, sql) in pages {
                tabs.push(make_grid(id, label, self.browser_rows(&sql, crate::db::SCHEMA_DETAIL_LIMIT).await));
            }
        }
        tabs.push(script);
        let active_tab = self
            .complete_pages(&ot, &object.owner, &object.name, &mut tabs)
            .await;
        Ok(ObjectDetailResponse {
            owner: object.owner,
            name: object.name,
            object_type: ot,
            active_tab,
            tabs,
        })
    }

    async fn primary_key_columns(&self, schema: &str, table: &str) -> Result<Vec<String>> {
        let schema = super::sql_literal(&serde_json::json!(schema));
        let table = super::sql_literal(&serde_json::json!(table));
        let (_, rows) = self
            .query_raw(
                &format!(
                    "SELECT cc.column_name FROM all_constraints c JOIN all_cons_columns cc
             ON cc.owner = c.owner AND cc.constraint_name = c.constraint_name
             WHERE c.owner = {schema} AND c.table_name = {table} AND c.constraint_type = 'P'
             AND c.status = 'ENABLED' ORDER BY cc.position"
                ),
                64,
            )
            .await?;
        Ok(rows
            .into_iter()
            .filter_map(|row| row.first()?.as_str().map(str::to_owned))
            .collect())
    }

    async fn edit_table_row(
        &self,
        schema: &str,
        table: &str,
        action: &str,
        keys: &HashMap<String, serde_json::Value>,
        values: &HashMap<String, serde_json::Value>,
    ) -> Result<String> {
        if self.read_only {
            return Err(anyhow!("Session is Read-Only"));
        }
        if matches!(action, "update" | "delete") {
            let expected = self.primary_key_columns(schema, table).await?;
            if expected.is_empty()
                || keys.len() != expected.len()
                || expected.iter().any(|key| !keys.contains_key(key))
            {
                return Err(anyhow!(
                    "A complete primary key is required for {schema}.{table}"
                ));
            }
        }
        let name = format!(
            "{}.{}",
            super::sql_identifier(schema),
            super::sql_identifier(table)
        );
        let sql = super::table_edit_sql(&name, action, keys, values)?;
        let result = self.execute_statement(&sql, 1).await?;
        if result.rows_affected == 0 {
            return Err(anyhow!("The selected row no longer exists"));
        }
        Ok(format!(
            "{} row(s) affected. Commit or Rollback to finish.",
            result.rows_affected
        ))
    }

    async fn compile_invalid_objects(&self, schema: &str) -> Result<serde_json::Value> {
        if self.read_only {
            return Err(anyhow!("Session is Read-Only: compiling invalid objects is disabled"));
        }
        let invalid = self.list_objects(schema, "INVALID OBJECTS", None).await?;
        for object in &invalid {
            let (kind, suffix) = match object.object_type.as_str() {
                "PACKAGE BODY" => ("PACKAGE", " BODY"),
                "TYPE BODY" => ("TYPE", " BODY"),
                "PROCEDURE" | "FUNCTION" | "PACKAGE" | "TYPE" | "TRIGGER" | "VIEW"
                | "MATERIALIZED VIEW" | "SYNONYM" | "DIMENSION" | "JAVA SOURCE" => {
                    (object.object_type.as_str(), "")
                }
                _ => continue,
            };
            let owner = super::sql_identifier(&object.owner);
            let name = super::sql_identifier(&object.name);
            let ddl = format!("ALTER {kind} {owner}.{name} COMPILE{suffix}");
            let _ = self.execute_statement(&ddl, 1).await;
        }
        let remaining = self.list_objects(schema, "INVALID OBJECTS", None).await?;
        let failed = invalid.iter().filter(|object| remaining.iter().any(|other|
            other.name == object.name && other.object_type == object.object_type)).count();
        Ok(serde_json::json!({ "total": invalid.len(), "compiled": invalid.len() - failed, "failed": failed }))
    }

    async fn get_sessions(&self, filter: Option<&str>) -> Result<serde_json::Value> {
        let (cols, rows) = self
            .query_raw(
                "SELECT s.sid, s.serial#, s.username, s.status, s.osuser, s.machine, s.terminal, \
                 s.program, s.module, s.action, s.event, s.sql_id, s.logon_time, s.last_call_et, \
                 s.blocking_session, s.state, s.wait_class, s.type, s.sql_trace
                 FROM v$session s ORDER BY s.program, s.sid",
                500,
            )
            .await?;
        let f = filter.unwrap_or("").trim().to_lowercase();
        let filtered: Vec<_> = rows
            .into_iter()
            .filter(|r| {
                if f.is_empty() {
                    return true;
                }
                if f == "preset:active" {
                    return r.get(3).and_then(|v| v.as_str()).is_some_and(|s| s.eq_ignore_ascii_case("ACTIVE"));
                }
                if f == "preset:user" {
                    return r.get(2).is_some_and(|v| !v.is_null() && v.as_str().is_some_and(|s| !s.is_empty()));
                }
                if f == "preset:wait_lock" {
                    return r.get(14).is_some_and(|v| !v.is_null())
                        || (r.get(15).and_then(|v| v.as_str()) == Some("WAITING")
                            && r.get(16)
                                .and_then(|v| v.as_str())
                                .is_some_and(|class| class != "Idle"));
                }
                if f == "preset:toad" {
                    return [7, 8]
                        .iter()
                        .filter_map(|&index| r.get(index).and_then(|v| v.as_str()))
                        .any(|label| {
                            let label = label.to_lowercase();
                            label.contains("toad") || label.contains("voad")
                        });
                }
                r.iter().any(|v| v.to_string().to_lowercase().contains(&f))
            })
            .collect();
        let (lcols, lrows) = self
            .query_raw(
                "SELECT l.sid, s.username, l.type, l.id1, l.id2, \
                 DECODE(l.lmode,0,'None',1,'Null',2,'Row-S',3,'Row-X',4,'Share',5,'S/Row-X',6,'Exclusive',TO_CHAR(l.lmode)) AS lock_mode, \
                 DECODE(l.request,0,'None',1,'Null',2,'Row-S',3,'Row-X',4,'Share',5,'S/Row-X',6,'Exclusive',TO_CHAR(l.request)) AS request_mode, \
                 l.block FROM v$lock l LEFT JOIN v$session s ON l.sid = s.sid \
                 WHERE l.lmode > 0 OR l.request > 0 ORDER BY l.block DESC, l.sid",
                300,
            )
            .await
            .unwrap_or_default();
        let (rcols, rrows) = self
            .query_raw(
                "SELECT s.sid, s.serial#, s.username, r.name AS rbs_name, t.used_ublk, t.used_urec, t.status, t.start_time \
                 FROM v$transaction t JOIN v$session s ON t.ses_addr = s.saddr JOIN v$rollname r ON t.xidusn = r.usn",
                200,
            )
            .await
            .unwrap_or_default();
        let (wcols, wrows) = self
            .query_raw(
                "SELECT sid, seq#, event, wait_class, p1text, p1, p2text, p2, wait_time, seconds_in_wait, state \
                 FROM v$session_wait ORDER BY seconds_in_wait DESC",
                300,
            )
            .await
            .unwrap_or_default();
        Ok(serde_json::json!({
            "sessions": { "columns": cols, "rows": filtered },
            "locks": { "columns": lcols, "rows": lrows },
            "rbs_usage": { "columns": rcols, "rows": rrows },
            "waits": { "columns": wcols, "rows": wrows }
        }))
    }

    async fn get_session_detail(&self, sid: i64) -> Result<serde_json::Value> {
        let (columns, rows) = self.query_raw(&format!(
            "SELECT sid, serial#, username, schemaname, status, server, osuser, machine, terminal, \
             program, module, action, logon_time, last_call_et, sql_id, event, blocking_session, sql_trace \
             FROM v$session WHERE sid = {sid}"), 1).await?;
        let row = rows
            .first()
            .ok_or_else(|| anyhow!("Session SID {sid} not found"))?;
        let session_kv: Vec<_> = columns
            .iter()
            .zip(row)
            .map(|(column, value)| serde_json::json!([column.name, value]))
            .collect();

        // 2. Process KV
        let (pc, pr) = self
            .query_raw(
                &format!(
                    "SELECT p.pid, p.spid, p.username, p.program, p.pga_used_mem, p.pga_alloc_mem, p.pga_max_mem \
                     FROM v$process p JOIN v$session s ON s.paddr = p.addr WHERE s.sid = {}",
                    sid
                ),
                1,
            )
            .await
            .unwrap_or_default();
        let process_kv: Vec<serde_json::Value> = if let Some(row) = pr.first() {
            pc.iter()
                .zip(row.iter())
                .map(|(c, v)| serde_json::json!([c.name, v]))
                .collect()
        } else {
            Vec::new()
        };

        // 3. Current Statement
        let stmt = self
            .query_raw(
                &format!(
                    "SELECT q.sql_fulltext FROM v$session s JOIN v$sql q
                     ON q.sql_id = NVL(s.sql_id, s.prev_sql_id)
                     AND q.child_number = NVL(s.sql_child_number, s.prev_child_number) WHERE s.sid = {}",
                    sid
                ),
                1,
            )
            .await
            .ok()
            .and_then(|(_, r)| r.first().and_then(|x| x.first()).and_then(|v| v.as_str()).map(|s| s.to_string()))
            .unwrap_or_default();

        // 4. I/O, Waits, Open Cursors, Access, Locks, RBS Usage, Long Ops, Statistics
        let (io_c, io_r) = self
            .query_raw(&format!("SELECT sid, block_gets, consistent_gets, physical_reads, block_changes, consistent_changes FROM v$sess_io WHERE sid = {}", sid), 10)
            .await
            .unwrap_or_default();
        let (w_c, w_r) = self
            .query_raw(&format!("SELECT event, total_waits, time_waited, average_wait, max_wait, wait_class FROM v$session_event WHERE sid = {} ORDER BY time_waited DESC", sid), 100)
            .await
            .unwrap_or_default();
        let (oc_c, oc_r) = self
            .query_raw(&format!("SELECT sid, user_name, sql_id, sql_text FROM v$open_cursor WHERE sid = {}", sid), 100)
            .await
            .unwrap_or_default();
        let (ac_c, ac_r) = self
            .query_raw(&format!("SELECT owner, object, type FROM v$access WHERE sid = {} AND ROWNUM <= 200", sid), 200)
            .await
            .unwrap_or_default();
        let (lk_c, lk_r) = self
            .query_raw(&format!("SELECT type, id1, id2, lmode, request, block FROM v$lock WHERE sid = {}", sid), 100)
            .await
            .unwrap_or_default();
        let (rbs_c, rbs_r) = self
            .query_raw(&format!("SELECT r.name AS rbs_name, t.used_ublk, t.used_urec, t.status, t.start_time FROM v$transaction t JOIN v$session s ON t.ses_addr = s.saddr JOIN v$rollname r ON t.xidusn = r.usn WHERE s.sid = {}", sid), 20)
            .await
            .unwrap_or_default();
        let (lo_c, lo_r) = self
            .query_raw(&format!("SELECT sid, opname, target, sofar, totalwork, elapsed_seconds, time_remaining, message FROM v$session_longops WHERE sid = {}", sid), 50)
            .await
            .unwrap_or_default();
        let (st_c, st_r) = self
            .query_raw(&format!("SELECT n.name, s.value FROM v$sesstat s JOIN v$statname n ON s.statistic# = n.statistic# WHERE s.sid = {} AND s.value > 0 ORDER BY s.value DESC", sid), 150)
            .await
            .unwrap_or_default();

        Ok(serde_json::json!({
            "sid": sid,
            "session_kv": session_kv,
            "process_kv": process_kv,
            "io": { "columns": io_c, "rows": io_r },
            "waits": { "columns": w_c, "rows": w_r },
            "current_statement": stmt,
            "open_cursors": { "columns": oc_c, "rows": oc_r },
            "access": { "columns": ac_c, "rows": ac_r },
            "locks": { "columns": lk_c, "rows": lk_r },
            "rbs_usage": { "columns": rbs_c, "rows": rbs_r },
            "long_ops": { "columns": lo_c, "rows": lo_r },
            "statistics": { "columns": st_c, "rows": st_r },
        }))
    }

    async fn session_action(&self, sid: i64, serial: i64, action: &str) -> Result<String> {
        if self.read_only {
            return Err(anyhow!(
                "Session is Read-Only: session actions are disabled"
            ));
        }
        let sql = match action {
            "kill" => format!("ALTER SYSTEM KILL SESSION '{},{}' IMMEDIATE", sid, serial),
            "disconnect" => format!("ALTER SYSTEM DISCONNECT SESSION '{},{}' IMMEDIATE", sid, serial),
            "cancel_sql" if self.pre_12c => return Err(anyhow!(super::session_browser::CANCEL_UNAVAILABLE)),
            "cancel_sql" => format!("ALTER SYSTEM CANCEL SQL '{},{}'", sid, serial),
            "trace_on" => format!("BEGIN DBMS_MONITOR.SESSION_TRACE_ENABLE(session_id => {}, serial_num => {}, waits => TRUE, binds => TRUE); END;", sid, serial),
            "trace_off" => format!("BEGIN DBMS_MONITOR.SESSION_TRACE_DISABLE(session_id => {}, serial_num => {}); END;", sid, serial),
            _ => return Err(anyhow!("Unsupported session action: {}", action)),
        };
        self.execute_statement(&sql, 1).await?;
        Ok(format!("Executed: {}", sql))
    }

    async fn browser_snapshot(&self, request: &super::session_browser::SnapshotRequest) -> Result<serde_json::Value> {
        self.load_browser_snapshot(request).await
    }

    async fn browser_details(&self, key: super::session_browser::SessionKey, rac: bool, section: &str) -> Result<serde_json::Value> {
        self.load_browser_details(key, rac, section).await
    }

    async fn browser_sql(&self, key: super::session_browser::SessionKey, rac: bool, cursor: Option<&str>) -> Result<super::session_browser::SqlInspection> {
        self.load_browser_sql(key, rac, cursor).await
    }

    async fn browser_action(&self, key: super::session_browser::SessionKey, rac: bool, action: super::session_browser::SessionAction, sql_id: Option<&str>) -> Result<String> {
        self.apply_browser_action(key, rac, action, sql_id).await
    }

    async fn get_database_browser(&self) -> Result<serde_json::Value> {
        let mut snapshot = serde_json::json!({"active_tab":"instance"});
        for (key, sql) in crate::db::monitor::SECTIONS {
            snapshot[key] = match self.query_raw(sql, 2001).await {
                Ok((columns, mut rows)) => {
                    let truncated = rows.len() > 2000;
                    rows.truncate(2000);
                    serde_json::json!({"columns":columns,"rows":rows,"truncated":truncated})
                }
                Err(error) => serde_json::json!({"error":error.to_string()}),
            };
        }
        Ok(snapshot)
    }

    async fn get_tablespaces(&self) -> Result<serde_json::Value> {
        let (s_c, s_r) = match self
            .query_raw(
                "SELECT t.tablespace_name, t.status, t.contents, \
                 ROUND(NVL(df.total_mb, 0), 2) AS total_mb, \
                 ROUND(NVL(df.total_mb, 0) - NVL(fs.free_mb, 0), 2) AS used_mb, \
                 ROUND(NVL(fs.free_mb, 0), 2) AS free_mb, \
                 CASE WHEN NVL(df.total_mb, 0) > 0 THEN ROUND(((df.total_mb - NVL(fs.free_mb, 0)) / df.total_mb) * 100, 1) ELSE 0 END AS pct_used, \
                 t.block_size, t.extent_management, t.bigfile \
                 FROM dba_tablespaces t \
                 LEFT JOIN (SELECT tablespace_name, SUM(bytes)/1048576 AS total_mb FROM \
                   (SELECT tablespace_name, bytes FROM dba_data_files UNION ALL SELECT tablespace_name, bytes FROM dba_temp_files) \
                   GROUP BY tablespace_name) df ON t.tablespace_name = df.tablespace_name \
                 LEFT JOIN (SELECT tablespace_name, SUM(bytes)/1048576 AS free_mb FROM \
                   (SELECT tablespace_name, bytes FROM dba_free_space UNION ALL SELECT tablespace_name, free_space FROM dba_temp_free_space) \
                   GROUP BY tablespace_name) fs ON t.tablespace_name = fs.tablespace_name \
                 ORDER BY pct_used DESC, t.tablespace_name",
                200,
            )
            .await
        {
            Ok(res) if !res.1.is_empty() => res,
            _ => self
                .query_raw(
                    "SELECT tablespace_name, status, contents, CAST(NULL AS NUMBER) AS total_mb,
                            CAST(NULL AS NUMBER) AS used_mb, CAST(NULL AS NUMBER) AS free_mb,
                            CAST(NULL AS NUMBER) AS pct_used, block_size, extent_management, bigfile
                     FROM user_tablespaces
                     UNION ALL
                     SELECT default_tablespace, NULL, 'PERMANENT', NULL, NULL, NULL, NULL, NULL, NULL, NULL
                     FROM user_users WHERE default_tablespace NOT IN (SELECT tablespace_name FROM user_tablespaces)
                     UNION ALL
                     SELECT temporary_tablespace, NULL, 'TEMPORARY', NULL, NULL, NULL, NULL, NULL, NULL, NULL
                     FROM user_users WHERE temporary_tablespace NOT IN (SELECT tablespace_name FROM user_tablespaces)
                     ORDER BY 1",
                    200,
                )
                .await?,
        };
        let mut errors=serde_json::Map::new();
        let (f_c, f_r) = self
            .query_raw(
                "SELECT tablespace_name, file_id, file_name, ROUND(bytes/1048576, 2) AS total_mb, \
                 ROUND(maxbytes/1048576, 2) AS max_mb, autoextensible, status, increment_by \
                 FROM dba_data_files
                 UNION ALL
                 SELECT tablespace_name, file_id, file_name, ROUND(bytes/1048576, 2), ROUND(maxbytes/1048576, 2), autoextensible, status, increment_by
                 FROM dba_temp_files ORDER BY 1, 2",
                200,
            )
            .await
            .unwrap_or_else(|e|{errors.insert("files".into(),e.to_string().into());Default::default()});
        let (o_c, o_r) = self
            .query_raw(
                "SELECT owner, segment_name, segment_type, tablespace_name, ROUND(bytes/1048576, 2) AS size_mb, extents \
                 FROM (SELECT * FROM dba_segments ORDER BY bytes DESC) WHERE ROWNUM <= 200",
                200,
            )
            .await
            .unwrap_or_else(|e|{errors.insert("objects".into(),e.to_string().into());Default::default()});
        let (fr_c, fr_r) = self
            .query_raw(
                "SELECT tablespace_name, file_id, blocks, ROUND(bytes/1048576, 2) AS free_mb \
                 FROM (SELECT * FROM dba_free_space ORDER BY bytes DESC) WHERE ROWNUM <= 200",
                200,
            )
            .await
            .unwrap_or_else(|e|{errors.insert("free_space".into(),e.to_string().into());Default::default()});
        let (io_c, io_r) = self
            .query_raw(
                "SELECT d.tablespace_name, f.file# AS file_id, d.file_name, f.phyrds, f.phywrts, f.readtim, f.writetim
                 FROM v$filestat f JOIN dba_data_files d ON f.file# = d.file_id
                 UNION ALL
                 SELECT d.tablespace_name, f.file#, d.file_name, f.phyrds, f.phywrts, f.readtim, f.writetim
                 FROM v$tempstat f JOIN dba_temp_files d ON f.file# = d.file_id ORDER BY 4 DESC",
                200,
            )
            .await
            .unwrap_or_else(|e|{errors.insert("io_stats".into(),e.to_string().into());Default::default()});
        Ok(serde_json::json!({
            "errors": errors,
            "space": { "columns": s_c, "rows": s_r },
            "files": { "columns": f_c, "rows": f_r },
            "objects": { "columns": o_c, "rows": o_r },
            "free_space": { "columns": fr_c, "rows": fr_r },
            "io_stats": { "columns": io_c, "rows": io_r },
        }))
    }

    async fn run_health_check(&self, checked_ids: Option<Vec<String>>) -> Result<HealthCheckRun> {
        self.run_health_threshold(checked_ids,90).await
    }
    async fn run_health_threshold(&self,checked_ids:Option<Vec<String>>,percent:u8)->Result<HealthCheckRun>{
        anyhow::ensure!((1..=100).contains(&percent),"Enter a capacity threshold from 1 to 100 percent.");
        let mut items = Vec::new();
        for check in crate::db::monitor::CHECKS {
            if checked_ids
                .as_ref()
                .is_some_and(|ids| !ids.iter().any(|id| id == check.0))
            {
                continue;
            }
            let sql=match check.0{
                "hc_ts_space"=>check.3.replace(">=90",&format!(">={percent}")),
                "hc_segments"|"hc_resources"=>check.3.replace(">=0.9*",&format!(">=({percent}/100)*")),
                _=>check.3.to_string()
            };
            let result=self.query_raw(&sql,1).await;
            let value = result
                .as_ref()
                .ok()
                .and_then(|(_, rows)| rows.first()?.first()?.as_i64());
            let (severity, observed) = match value {
                Some(n) => (if n == 0 { "OK" } else { check.4 }, n.to_string()),
                None => (
                    "UNAVAILABLE",
                    result
                        .err()
                        .map_or_else(|| "No observation".into(), |e| e.to_string()),
                ),
            };
            items.push(HealthCheckItem {
                id: check.0.into(),
                category: check.1.into(),
                name: check.2.replace("90%",&format!("{percent}%")),
                severity: severity.into(),
                observed,
                threshold: if matches!(check.0,"hc_ts_space"|"hc_resources"|"hc_segments"){format!("0 at ≥ {percent}%")}else{"0".into()},
                recommendation: if value.is_none() {
                    "Check catalog permissions and database version."
                } else if value == Some(0) {
                    "No action required."
                } else {
                    check.5
                }
                .into(),
                checked: true,
            });
        }
        anyhow::ensure!(!items.is_empty(), "Select at least one supported check");
        Ok(HealthCheckRun {
            run_id: Uuid::new_v4().to_string(),
            timestamp: Utc::now().to_rfc3339(),
            database: self.instance_name.clone(),
            summary_ok: items.iter().filter(|i| i.severity == "OK").count(),
            summary_warn: items.iter().filter(|i| i.severity == "WARNING").count(),
            summary_crit: items.iter().filter(|i| i.severity == "CRITICAL").count(),
            items,
        })
    }

    async fn object_search(
        &self,
        term: &str,
        _schemas: &[String],
        _search_objects: bool,
        _search_columns: bool,
        _search_source: bool,
    ) -> Result<Vec<serde_json::Value>> {
        let t = term.replace('\'', "''").to_uppercase();
        let (_, rows) = self
            .query_raw(&format!("SELECT owner, object_name, object_type, status FROM all_objects WHERE UPPER(object_name) LIKE '%{}%' AND ROWNUM <= 200", t), 200)
            .await
            .unwrap_or_default();
        Ok(rows
            .into_iter()
            .map(|r| serde_json::json!({
                "match_in": "Object Name",
                "owner": r.first().cloned().unwrap_or_default(),
                "name": r.get(1).cloned().unwrap_or_default(),
                "object_type": r.get(2).cloned().unwrap_or_default(),
                "detail": r.get(3).cloned().unwrap_or_default(),
            }))
            .collect())
    }

    async fn compare_schemas(&self, source_schema: &str, target_schema: &str) -> Result<SchemaCompareResult> {
        self.schema_diff(source_schema, target_schema).await
    }

    async fn compare_data(
        &self,
        source_schema: &str,
        source_table: &str,
        target_schema: &str,
        target_table: &str,
    ) -> Result<DataCompareResult> {
        self.data_diff(source_schema, source_table, target_schema, target_table).await
    }

    async fn export_ddl(&self, schema: &str, object_types: &[String], object_names: &[String]) -> Result<String> {
        self.schema_ddl(schema, object_types, object_names).await
    }

    async fn utplsql_report(&self, path: &str) -> Result<String> {
        use oracle_rs::{BindParam, OracleType};
        anyhow::ensure!(!self.read_only, "utPLSQL requires a writable connection");
        let conn = self.conn.lock().await;
        let result = conn.execute_plsql(
            "DECLARE report CLOB; BEGIN
                 DBMS_LOB.CREATETEMPORARY(report, TRUE);
                 FOR line IN (SELECT COLUMN_VALUE AS text FROM TABLE(UT.RUN(:path, UT_JUNIT_REPORTER()))) LOOP
                     DBMS_LOB.WRITEAPPEND(report, LENGTH(line.text || CHR(10)), line.text || CHR(10));
                 END LOOP;
                 :report := report;
             END;",
            &[BindParam::input(Value::String(path.into())), BindParam::output(OracleType::Clob, 32767)],
        ).await?;
        let report = match result.get(0) {
            Some(Value::Lob(lob)) => match lob.as_locator() {
                Some(locator) => Some(conn.read_clob(locator).await?),
                None => lob.as_string()?,
            },
            Some(Value::String(report)) => Some(report.clone()),
            _ => None,
        };
        report.ok_or_else(|| anyhow!("Oracle returned no utPLSQL report"))
    }

    async fn debug_plsql(&self, sql: &str, schema: &str, points: Vec<super::debugger::Breakpoint>, session: super::debugger::Session) -> Result<()> {
        self.debug_block(sql, schema, points, session).await
    }

    async fn routine_parameters(&self, schema: &str, routine: &[String]) -> Result<Vec<crate::db::editor::RoutineParameter>> {
        let literal = |value: &str| super::sql_literal(&serde_json::json!(value));
        let filter = match routine {
            [name] => format!("owner={} AND package_name IS NULL AND object_name={}", literal(schema), literal(name)),
            [prefix, name] => format!(
                "((owner={} AND package_name={}) OR (owner={} AND package_name IS NULL)) AND object_name={}",
                literal(schema), literal(prefix), literal(prefix), literal(name)),
            [owner, package, name] => format!("owner={} AND package_name={} AND object_name={}",
                literal(owner), literal(package), literal(name)),
            _ => return Ok(Vec::new()),
        };
        let (_, rows) = self.complete_query(&format!(
            "SELECT owner || '.' || CASE WHEN package_name IS NOT NULL THEN package_name || '.' END ||
                    object_name || CASE WHEN overload IS NOT NULL THEN ' #' || overload END,
                    position, argument_name, COALESCE(data_type, type_name, 'UNKNOWN'), in_out, defaulted
               FROM all_arguments WHERE {filter} AND position > 0 AND data_level=0
              ORDER BY owner, package_name, object_name, subprogram_id, position"
        )).await?;
        Ok(rows.iter().filter_map(|row| Some(crate::db::editor::RoutineParameter {
            signature: row.first()?.as_str()?.into(),
            position: row.get(1)?.as_u64()?.try_into().ok()?,
            name: row.get(2)?.as_str()?.into(),
            data_type: row.get(3)?.as_str()?.into(),
            mode: row.get(4)?.as_str()?.into(),
            optional: row.get(5)?.as_str()? == "Y",
        })).collect())
    }

    async fn tune_sql(&self, sql_id: &str) -> Result<String> {
        use oracle_rs::{BindParam, OracleType};
        anyhow::ensure!(!self.read_only, "SQL Tuning Advisor requires a writable connection");
        anyhow::ensure!(sql_id.len() == 13 && sql_id.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()),
            "Enter a valid Oracle SQL ID");
        let (_, packs) = self.query_raw(
            "SELECT value FROM v$parameter WHERE name = 'control_management_pack_access'", 1,
        ).await.map_err(|error| anyhow!("Cannot verify Oracle Management Pack access: {error}"))?;
        let enabled = packs.first().and_then(|row| row.first())
            .and_then(serde_json::Value::as_str).unwrap_or_default();
        anyhow::ensure!(enabled == "DIAGNOSTIC+TUNING",
            "Oracle SQL Tuning Advisor requires CONTROL_MANAGEMENT_PACK_ACCESS=DIAGNOSTIC+TUNING (current: {enabled})");
        let task = format!("VOAD_{}", Uuid::new_v4().simple());
        let conn = self.conn.lock().await;
        conn.execute_plsql(
            "DECLARE task VARCHAR2(128); BEGIN task := DBMS_SQLTUNE.CREATE_TUNING_TASK(
                sql_id => :sql_id, task_name => :task_name, scope => DBMS_SQLTUNE.SCOPE_LIMITED, time_limit => 20); END;",
            &[BindParam::input(Value::String(sql_id.into())), BindParam::input(Value::String(task.clone()))],
        ).await?;
        let report = async {
            conn.execute_plsql(
                "BEGIN DBMS_SQLTUNE.EXECUTE_TUNING_TASK(:task_name); END;",
                &[BindParam::input(Value::String(task.clone()))],
            ).await?;
            let data = conn.execute_plsql(
                "BEGIN :report := DBMS_SQLTUNE.REPORT_TUNING_TASK(:task_name); END;",
                &[BindParam::output(OracleType::Clob, 32767), BindParam::input(Value::String(task.clone()))],
            ).await?;
            let text = match data.get(0) {
                Some(Value::Lob(lob)) => match lob.as_locator() {
                    Some(locator) => Some(conn.read_clob(locator).await?),
                    None => lob.as_string()?,
                },
                Some(Value::String(text)) => Some(text.clone()),
                _ => None,
            };
            text.ok_or_else(|| anyhow!("Oracle returned no SQL Tuning Advisor report"))
        }.await;
        let cleanup = conn.execute_plsql("BEGIN DBMS_SQLTUNE.DROP_TUNING_TASK(:task_name); END;",
            &[BindParam::input(Value::String(task.clone()))]).await;
        match (report, cleanup) {
            (Ok(report), Ok(_)) => Ok(report),
            (Err(error), Ok(_)) => Err(error),
            (Ok(report), Err(cleanup)) => Ok(format!("{report}\nOracle could not remove task {task}: {cleanup}")),
            (Err(error), Err(cleanup)) => Err(anyhow!("{error}; could not remove task {task}: {cleanup}")),
        }
    }

    async fn verify_statement(&self, sql: &str) -> Result<()> {
        let sql = super::editor::verifiable_sql(sql)?;
        let conn = self.conn.lock().await;
        conn.execute_plsql(
            "DECLARE c INTEGER := DBMS_SQL.OPEN_CURSOR; BEGIN
               DBMS_SQL.PARSE(c, :statement, DBMS_SQL.NATIVE);
               DBMS_SQL.CLOSE_CURSOR(c);
             EXCEPTION WHEN OTHERS THEN
               IF DBMS_SQL.IS_OPEN(c) THEN DBMS_SQL.CLOSE_CURSOR(c); END IF;
               RAISE;
             END;",
            &[oracle_rs::BindParam::input(Value::String(sql))],
        ).await?;
        Ok(())
    }

    async fn schema_catalog(&self, owner: &str) -> Result<super::catalog::Catalog> {
        use super::catalog::{Catalog, Column, ForeignKey};
        use anyhow::Context;
        let owner_sql = super::sql_literal(&serde_json::json!(owner));
        let (_, rows) = self.complete_query(&format!(
            "SELECT c.table_name, c.column_name, c.data_type,
                    CASE WHEN EXISTS (
                        SELECT 1 FROM all_constraints k JOIN all_cons_columns kc
                          ON kc.owner=k.owner AND kc.constraint_name=k.constraint_name
                         WHERE k.owner=c.owner AND k.table_name=c.table_name
                           AND k.constraint_type='P' AND kc.column_name=c.column_name
                    ) THEN 1 ELSE 0 END
               FROM all_tab_columns c JOIN all_tables t
                 ON t.owner=c.owner AND t.table_name=c.table_name
              WHERE c.owner={owner_sql} ORDER BY c.table_name, c.column_id"
        )).await?;
        let mut catalog = Catalog { owner: owner.into(), ..Catalog::default() };
        for row in rows {
            let table = row[0].as_str().context("Oracle returned an unnamed table")?;
            let column = row[1].as_str().context("Oracle returned an unnamed column")?;
            let data_type = row[2].as_str().context("Oracle returned a column without its type")?;
            catalog.tables.entry(table.into()).or_default().push(Column {
                name: column.into(), data_type: data_type.into(), primary: row[3].as_i64() == Some(1),
            });
        }
        let (_, rows) = self.complete_query(&format!(
            "SELECT fk.constraint_name, fk.table_name, pk.table_name, fc.column_name, pc.column_name
               FROM all_constraints fk JOIN all_constraints pk
                 ON pk.owner=fk.r_owner AND pk.constraint_name=fk.r_constraint_name
               JOIN all_cons_columns fc ON fc.owner=fk.owner AND fc.constraint_name=fk.constraint_name
               JOIN all_cons_columns pc ON pc.owner=pk.owner AND pc.constraint_name=pk.constraint_name
                                        AND pc.position=fc.position
              WHERE fk.owner={owner_sql} AND pk.owner={owner_sql} AND fk.constraint_type='R'
              ORDER BY fk.constraint_name, fc.position"
        )).await?;
        let mut relations = std::collections::BTreeMap::<String, ForeignKey>::new();
        for row in rows {
            let names = row.iter().map(|v| v.as_str().context("Oracle returned incomplete foreign key metadata"))
                .collect::<Result<Vec<_>>>()?;
            let [key, from, to, source_column, target_column] = names.as_slice() else { continue };
            if !catalog.tables.contains_key(*from) || !catalog.tables.contains_key(*to) { continue; }
            relations.entry((*key).into()).or_insert_with(|| ForeignKey {
                name: (*key).into(), from: (*from).into(), to: (*to).into(), columns: Vec::new(),
            }).columns.push(((*source_column).into(), (*target_column).into()));
        }
        catalog.relations = relations.into_values().collect();
        Ok(catalog)
    }

    async fn team_lock(&self, key: u32, operation: &str) -> Result<()> {
        anyhow::ensure!(!self.read_only, "Team Coding requires a writable Oracle connection");
        let (sql, args) = match operation {
            "checkout" => ("BEGIN :result := TO_CHAR(DBMS_LOCK.REQUEST(:lock_id, 6, 0, FALSE)); END;", 0),
            "verify" => ("BEGIN :result := TO_CHAR(DBMS_LOCK.REQUEST(:lock_id, 6, 0, FALSE)); END;", 4),
            "release" => ("BEGIN :result := TO_CHAR(DBMS_LOCK.RELEASE(:lock_id)); END;", 0),
            _ => return Err(anyhow!("Unknown Team Coding lock operation")),
        };
        let conn = self.conn.lock().await;
        let bind = || [oracle_rs::BindParam::output(oracle_rs::OracleType::Varchar, 16),
            oracle_rs::BindParam::input(Value::Integer(i64::from(key)))];
        let result = conn.execute_plsql(sql, &bind()).await?;
        let code = result.get_string(0).and_then(|code| code.parse::<i64>().ok()).ok_or_else(|| anyhow!("Oracle returned no Team Coding lock status"))?;
        if operation == "verify" && code == 0 {
            conn.execute_plsql("BEGIN :result := TO_CHAR(DBMS_LOCK.RELEASE(:lock_id)); END;", &bind()).await?;
        }
        anyhow::ensure!(code == args, "Team Coding {operation} rejected by Oracle (DBMS_LOCK status {code})");
        Ok(())
    }

    async fn close(&self) -> Result<()> {
        let _ = self.conn.lock().await.close().await;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_timestamps_have_sql_display_parts() {
        assert_eq!(
            format_date_parts(2026, 1, 2, 3, 4, 5),
            "2026-01-02 03:04:05"
        );
        assert_eq!(
            format_timestamp_parts(2026, 1, 2, 3, 4, 5, 1234, 5, 30),
            "2026-01-02 03:04:05.001234 +05:30"
        );
        assert_eq!(
            format_timestamp_parts(2026, 1, 2, 3, 4, 5, 0, 0, 0),
            "2026-01-02 03:04:05"
        );
    }

    #[test]
    fn negative_subhour_offsets_and_zero_fractions_avoid_malformed_display() {
        let date = format_date_parts(4, 2, 2, 0, 0, 0);
        assert_eq!(date, "0004-02-02 00:00:00");
        assert!(!date.contains("OracleDate"));
        let timestamp = format_timestamp_parts(2026, 12, 2, 12, 0, 0, 0, 0, -30);
        assert_eq!(timestamp, "2026-12-02 12:00:00 -00:30");
        assert!(!timestamp.contains(".000000"));
        assert_eq!(
            oracle_value_to_json(&Value::Float(72.5)),
            serde_json::json!(72.5)
        );
    }
}
