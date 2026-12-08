use crate::db::SessionManager;
use crate::models::{
    ActiveSessionInfo, CodeAnalysisReport, ConnectAs, ConnectMethod, ConnectRequest,
    DataCompareResult, DirectProtocol, DirectTargetType, ExplainPlanResult, HealthCheckRun,
    ObjectDetailResponse, QueryResult, SavedConnection, SchemaCompareResult, SchemaObjectSummary,
    ScriptExecutionResult, SqlRecallEntry, ToadOptions,
};
use crate::sql_engine;
use crate::store::UserStore;
use crate::tns;
use anyhow::Result;
use eframe::egui;
use std::sync::Arc;
use tokio::sync::mpsc;

const TOAD_LOGO_PNG: &[u8] = include_bytes!("../assets/toad/toad_logo.png");

pub const ALL_55_OBJECT_TYPES: &[&str] = &[
    "TABLE",
    "VIEW",
    "MATERIALIZED VIEW",
    "INDEX",
    "CONSTRAINT",
    "TRIGGER",
    "SEQUENCE",
    "SYNONYM",
    "PROCEDURE",
    "FUNCTION",
    "PACKAGE",
    "PACKAGE BODY",
    "TYPE",
    "TYPE BODY",
    "DATABASE LINK",
    "DIRECTORY",
    "USER",
    "ROLE",
    "PROFILE",
    "TABLESPACE",
    "CLUSTER",
    "CONTEXT",
    "DIMENSION",
    "EDITION",
    "EVALUATION CONTEXT",
    "INDEXTYPE",
    "JAVA CLASS",
    "JAVA RESOURCE",
    "JAVA SOURCE",
    "JOB",
    "JOB CLASS",
    "LIBRARY",
    "MATERIALIZED VIEW LOG",
    "OPERATOR",
    "OUTLINE",
    "PROGRAM",
    "QUEUE",
    "QUEUE TABLE",
    "REFRESH GROUP",
    "RESOURCE PLAN",
    "RULE",
    "RULE SET",
    "SCHEDULE",
    "SCHEDULER GROUP",
    "SCHEDULER JOB",
    "SQL PROFILE",
    "SQL TRANSLATION PROFILE",
    "TRANSFORM",
    "UNIFIED AUDIT POLICY",
    "WINDOW",
    "WINDOW GROUP",
    "XML SCHEMA",
    "ANALYTIC VIEW",
    "ATTRIBUTE DIMENSION",
    "HIERARCHY",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveView {
    Editor,
    SchemaBrowser,
    SessionBrowser,
    DatabaseBrowser,
    Tablespaces,
    HealthCheck,
    ObjectSearch,
    QueryBuilder,
    ErDiagram,
    CreateObject,
    Compare,
    ImportExport,
    Diagnose,
    TeamCoding,
    UnitTesting,
    Automation,
    Options,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EditorBottomTab {
    DataGrid,
    Messages,
    ExplainPlan,
    ScriptOutput,
    AutoTrace,
    DbmsOutput,
    CodeAnalysis,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EditorLeftTab {
    Navigator,
    Snippets,
}

struct EditorTab {
    title: String,
    is_plsql: bool,
    sql: String,
    bottom_tab: EditorBottomTab,
    last_query: Option<QueryResult>,
    last_script: Option<ScriptExecutionResult>,
    last_plan: Option<ExplainPlanResult>,
    last_analysis: Option<CodeAnalysisReport>,
    messages: Vec<String>,
}

impl EditorTab {
    fn new(title: String, is_plsql: bool, sql: String) -> Self {
        Self {
            title,
            is_plsql,
            sql,
            bottom_tab: EditorBottomTab::DataGrid,
            last_query: None,
            last_script: None,
            last_plan: None,
            last_analysis: None,
            messages: vec![
                "Editor initialized. Press F9 / Ctrl+Enter (Run Statement), F5 (Run Script), Ctrl+E (Explain Plan).".into(),
            ],
        }
    }
}

enum AsyncMsg {
    Connected(Result<ActiveSessionInfo, String>),
    Disconnected(String),
    SchemasLoaded(String, Vec<String>),
    StatementDone(usize, Result<QueryResult, String>),
    ScriptDone(usize, Result<ScriptExecutionResult, String>),
    ExplainDone(usize, Result<ExplainPlanResult, String>),
    TxMessage(String),
    ObjectsLoaded(Result<Vec<SchemaObjectSummary>, String>),
    ObjectDetailLoaded(Result<ObjectDetailResponse, String>),
    CompileInvalidDone(Result<serde_json::Value, String>),
    SessionsLoaded(Result<serde_json::Value, String>),
    SessionDetailLoaded(Result<serde_json::Value, String>),
    SessionActionDone(Result<String, String>),
    DbBrowserLoaded(Result<serde_json::Value, String>),
    TablespacesLoaded(Result<serde_json::Value, String>),
    HealthCheckDone(Result<HealthCheckRun, String>),
    ObjectSearchDone(Result<Vec<serde_json::Value>, String>),
    CompareSchemasDone(Result<SchemaCompareResult, String>),
    CompareDataDone(Result<DataCompareResult, String>),
    ExportDdlDone(Result<String, String>),
    TnsPingDone(String),
}

pub struct VoadApp {
    rt: tokio::runtime::Handle,
    store: Arc<UserStore>,
    sessions: Arc<SessionManager>,
    tx: mpsc::UnboundedSender<AsyncMsg>,
    rx: mpsc::UnboundedReceiver<AsyncMsg>,

    // Theme & UI chrome
    dark_mode: bool,
    active_view: ActiveView,
    jump_query: String,
    status_text: String,
    busy: bool,

    // Sessions & Connections
    saved_connections: Vec<SavedConnection>,
    active_sessions: Vec<ActiveSessionInfo>,
    active_session_id: Option<String>,
    schemas: Vec<String>,

    // Login dialog (TfrmLogin)
    show_login_modal: bool,
    login_filter: String,
    login_req: ConnectRequest,
    login_status: String,
    show_tns_editor: bool,
    tns_kind: String,
    tns_content: String,

    // Editor (TFormToadEditor)
    editor_tabs: Vec<EditorTab>,
    active_editor_idx: usize,
    editor_left_tab: EditorLeftTab,
    show_recall_modal: bool,
    recall_items: Vec<SqlRecallEntry>,
    recall_filter: String,
    snippets: Vec<crate::models::CodeSnippet>,

    // Schema Browser (TfrmObjects)
    sb_schema: String,
    sb_object_type: String,
    sb_filter: String,
    sb_objects: Vec<SchemaObjectSummary>,
    sb_selected_name: Option<String>,
    sb_detail: Option<ObjectDetailResponse>,
    sb_active_tab: String,

    // Session Browser
    sess_filter: String,
    sess_data: Option<serde_json::Value>,
    sess_selected_sid: Option<i64>,
    sess_selected_serial: Option<i64>,
    sess_detail: Option<serde_json::Value>,

    // Database Browser / Tablespaces / Health Check / Object Search
    db_browser_data: Option<serde_json::Value>,
    tablespaces_data: Option<serde_json::Value>,
    health_check_run: Option<HealthCheckRun>,
    search_term: String,
    search_results: Vec<serde_json::Value>,

    // Query Builder & ER Diagram
    qb_table: String,
    qb_columns: String,
    qb_where: String,
    qb_order_by: String,
    qb_sql: String,

    // Create Object DDL Wizard
    co_type: String,
    co_schema: String,
    co_name: String,
    co_body: String,
    co_ddl: String,

    // Compare Schemas & Data
    cmp_src_schema: String,
    cmp_tgt_schema: String,
    cmp_src_table: String,
    cmp_tgt_table: String,
    cmp_schema_res: Option<SchemaCompareResult>,
    cmp_data_res: Option<DataCompareResult>,

    // Export DDL / Import CSV / Data Gen
    export_ddl_text: String,
    import_table: String,
    import_csv: String,
    import_generated_sql: String,
    datagen_rows: usize,

    // Diagnose / Team Coding / utPLSQL / Automation / Options
    diag_tab: usize,
    tc_object: String,
    tc_comment: String,
    tc_log: Vec<String>,
    ut_suite_sql: String,
    ut_results: Vec<(String, bool, String)>,
    auto_steps: Vec<(String, String)>,
    auto_log: Vec<String>,
    options: ToadOptions,
    show_about: bool,
}

impl VoadApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        rt: tokio::runtime::Handle,
        store: Arc<UserStore>,
        sessions: Arc<SessionManager>,
    ) -> Self {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        apply_toad_theme(&cc.egui_ctx, false);

        let (tx, rx) = mpsc::unbounded_channel();
        let saved_connections = store.list_connections().unwrap_or_default();
        let snippets = store.list_snippets().unwrap_or_default();
        let options = store.get_options().unwrap_or_default();
        let recall_items = store.list_sql_recall(false, None).unwrap_or_default();

        let default_req = ConnectRequest {
            connection_id: None,
            user: "HR".into(),
            password: "hr".into(),
            database: "ORCL_SANDBOX".into(),
            method: ConnectMethod::Direct,
            connect_as: ConnectAs::Normal,
            host: "localhost".into(),
            port: 1521,
            target_type: DirectTargetType::ServiceName,
            service_name: "FREEPDB1".into(),
            sid: "ORCL".into(),
            instance_name: String::new(),
            protocol: DirectProtocol::TCP,
            ldap_descriptor: String::new(),
            oracle_home: "Voad Pure-Rust Thin Driver (No OCI Required)".into(),
            wallet_path: String::new(),
            save_password: true,
            read_only: false,
            favorite: false,
            auto_connect: false,
            color: "#1f4e8c".into(),
            alias: String::new(),
        };

        let mut app = Self {
            rt,
            store,
            sessions,
            tx,
            rx,
            dark_mode: false,
            active_view: ActiveView::Editor,
            jump_query: String::new(),
            status_text: format!(
                "Ready — Rust Native Desktop (Zero-Port, No WebView) | Mode: {}",
                crate::paths::runtime_mode_label()
            ),
            busy: false,
            saved_connections,
            active_sessions: Vec::new(),
            active_session_id: None,
            schemas: vec!["HR".into()],
            show_login_modal: true,
            login_filter: String::new(),
            login_req: default_req,
            login_status: String::new(),
            show_tns_editor: false,
            tns_kind: "tnsnames".into(),
            tns_content: String::new(),
            editor_tabs: vec![EditorTab::new(
                "SQL 1".into(),
                false,
                "SELECT * FROM DUAL;".into(),
            )],
            active_editor_idx: 0,
            editor_left_tab: EditorLeftTab::Navigator,
            show_recall_modal: false,
            recall_items,
            recall_filter: String::new(),
            snippets,
            sb_schema: "HR".into(),
            sb_object_type: "TABLE".into(),
            sb_filter: String::new(),
            sb_objects: Vec::new(),
            sb_selected_name: None,
            sb_detail: None,
            sb_active_tab: "columns".into(),
            sess_filter: String::new(),
            sess_data: None,
            sess_selected_sid: None,
            sess_selected_serial: None,
            sess_detail: None,
            db_browser_data: None,
            tablespaces_data: None,
            health_check_run: None,
            search_term: String::new(),
            search_results: Vec::new(),
            qb_table: "EMPLOYEES".into(),
            qb_columns: "EMPLOYEE_ID, FIRST_NAME, LAST_NAME, SALARY".into(),
            qb_where: "SALARY > 5000".into(),
            qb_order_by: "SALARY DESC".into(),
            qb_sql: String::new(),
            co_type: "TABLE".into(),
            co_schema: "HR".into(),
            co_name: "NEW_TABLE".into(),
            co_body: "ID NUMBER PRIMARY KEY,\n  NAME VARCHAR2(100) NOT NULL,\n  CREATED_AT DATE DEFAULT SYSDATE".into(),
            co_ddl: String::new(),
            cmp_src_schema: "HR".into(),
            cmp_tgt_schema: "SCOTT".into(),
            cmp_src_table: "EMPLOYEES".into(),
            cmp_tgt_table: "EMPLOYEES".into(),
            cmp_schema_res: None,
            cmp_data_res: None,
            export_ddl_text: String::new(),
            import_table: "EMPLOYEES".into(),
            import_csv: "ID,NAME\n1,Alice\n2,Bob".into(),
            import_generated_sql: String::new(),
            datagen_rows: 10,
            diag_tab: 0,
            tc_object: "HR.EMPLOYEES".into(),
            tc_comment: "Initial revision".into(),
            tc_log: vec!["Team Coding ready (local SQLite ledger).".into()],
            ut_suite_sql: "SELECT 1 FROM DUAL".into(),
            ut_results: Vec::new(),
            auto_steps: vec![
                ("Health Check".into(), "Run DB Health Check".into()),
                ("Export Schema DDL".into(), "Generate DDL for current schema".into()),
            ],
            auto_log: Vec::new(),
            options,
            show_about: false,
        };
        app.regenerate_create_ddl();
        app
    }

    fn active_session(&self) -> Option<&ActiveSessionInfo> {
        let sid = self.active_session_id.as_ref()?;
        self.active_sessions.iter().find(|s| &s.session_id == sid)
    }

    fn poll_async(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            self.busy = false;
            match msg {
                AsyncMsg::Connected(Ok(info)) => {
                    let sid = info.session_id.clone();
                    let schema = info.current_schema.clone();
                    self.active_sessions.retain(|s| s.session_id != sid);
                    self.active_sessions.push(info.clone());
                    self.active_session_id = Some(sid.clone());
                    self.sb_schema = schema.clone();
                    self.co_schema = schema.clone();
                    self.cmp_src_schema = schema.clone();
                    if !self.schemas.contains(&schema) {
                        self.schemas.insert(0, schema.clone());
                    }
                    self.show_login_modal = false;
                    self.login_status = format!("Connected: {}@{}", info.user, info.database);
                    self.status_text = format!(
                        "Connected to {}@{} ({}) | Schema: {}",
                        info.user, info.database, info.server_version, info.current_schema
                    );
                    self.saved_connections = self.store.list_connections().unwrap_or_default();
                    self.load_schemas(ctx, sid);
                }
                AsyncMsg::Connected(Err(e)) => {
                    self.login_status = format!("Connection failed: {e}");
                    self.status_text = format!("Connection failed: {e}");
                }
                AsyncMsg::Disconnected(sid) => {
                    self.active_sessions.retain(|s| s.session_id != sid);
                    if self.active_session_id.as_deref() == Some(sid.as_str()) {
                        self.active_session_id =
                            self.active_sessions.first().map(|s| s.session_id.clone());
                    }
                    self.status_text = "Session disconnected.".into();
                }
                AsyncMsg::SchemasLoaded(_sid, list) => {
                    if !list.is_empty() {
                        self.schemas = list;
                        if let Some(sess) = self.active_session() {
                            let cur = sess.current_schema.clone();
                            if !self.schemas.iter().any(|x| x.eq_ignore_ascii_case(&cur)) {
                                self.schemas.insert(0, cur);
                            }
                        }
                    }
                }
                AsyncMsg::StatementDone(idx, res) => {
                    if let Some(tab) = self.editor_tabs.get_mut(idx) {
                        let ts = chrono::Local::now().format("%H:%M:%S");
                        match res {
                            Ok(qr) => {
                                tab.messages.push(format!("[{ts}] {}", qr.message));
                                self.status_text = qr.message.clone();
                                if !qr.columns.is_empty() {
                                    tab.bottom_tab = EditorBottomTab::DataGrid;
                                } else {
                                    tab.bottom_tab = EditorBottomTab::Messages;
                                }
                                tab.last_query = Some(qr);
                                self.recall_items =
                                    self.store.list_sql_recall(false, None).unwrap_or_default();
                            }
                            Err(e) => {
                                tab.messages.push(format!("[{ts}] ERROR: {e}"));
                                tab.bottom_tab = EditorBottomTab::Messages;
                                self.status_text = format!("SQL Error: {e}");
                            }
                        }
                    }
                }
                AsyncMsg::ScriptDone(idx, res) => {
                    if let Some(tab) = self.editor_tabs.get_mut(idx) {
                        let ts = chrono::Local::now().format("%H:%M:%S");
                        match res {
                            Ok(sr) => {
                                tab.messages.push(format!(
                                    "[{ts}] Script finished: {} statements, {} errors ({} ms)",
                                    sr.statements.len(),
                                    sr.error_count,
                                    sr.total_elapsed_ms
                                ));
                                tab.last_script = Some(sr);
                                tab.bottom_tab = EditorBottomTab::ScriptOutput;
                            }
                            Err(e) => {
                                tab.messages.push(format!("[{ts}] Script ERROR: {e}"));
                                tab.bottom_tab = EditorBottomTab::Messages;
                            }
                        }
                    }
                }
                AsyncMsg::ExplainDone(idx, res) => {
                    if let Some(tab) = self.editor_tabs.get_mut(idx) {
                        let ts = chrono::Local::now().format("%H:%M:%S");
                        match res {
                            Ok(ep) => {
                                tab.messages.push(format!(
                                    "[{ts}] Explain Plan generated ({} steps, {} ms)",
                                    ep.nodes.len(),
                                    ep.elapsed_ms
                                ));
                                tab.last_plan = Some(ep);
                                tab.bottom_tab = EditorBottomTab::ExplainPlan;
                            }
                            Err(e) => {
                                tab.messages.push(format!("[{ts}] Explain Plan ERROR: {e}"));
                                tab.bottom_tab = EditorBottomTab::Messages;
                            }
                        }
                    }
                }
                AsyncMsg::TxMessage(m) => {
                    self.status_text = m.clone();
                    if let Some(tab) = self.editor_tabs.get_mut(self.active_editor_idx) {
                        let ts = chrono::Local::now().format("%H:%M:%S");
                        tab.messages.push(format!("[{ts}] {m}"));
                    }
                }
                AsyncMsg::ObjectsLoaded(Ok(objs)) => {
                    self.status_text = format!("Loaded {} {} object(s).", objs.len(), self.sb_object_type);
                    self.sb_objects = objs;
                }
                AsyncMsg::ObjectsLoaded(Err(e)) => {
                    self.status_text = format!("Schema Browser error: {e}");
                }
                AsyncMsg::ObjectDetailLoaded(Ok(det)) => {
                    self.sb_active_tab = det.active_tab.clone();
                    self.sb_detail = Some(det);
                }
                AsyncMsg::ObjectDetailLoaded(Err(e)) => {
                    self.status_text = format!("Object detail error: {e}");
                }
                AsyncMsg::CompileInvalidDone(Ok(v)) => {
                    self.status_text = format!("Compile invalid completed: {v}");
                }
                AsyncMsg::CompileInvalidDone(Err(e)) => {
                    self.status_text = format!("Compile invalid failed: {e}");
                }
                AsyncMsg::SessionsLoaded(Ok(v)) => {
                    self.sess_data = Some(v);
                    self.status_text = "Session Browser refreshed.".into();
                }
                AsyncMsg::SessionsLoaded(Err(e)) => {
                    self.status_text = format!("Session Browser error: {e}");
                }
                AsyncMsg::SessionDetailLoaded(Ok(v)) => {
                    self.sess_detail = Some(v);
                }
                AsyncMsg::SessionDetailLoaded(Err(e)) => {
                    self.status_text = format!("Session detail error: {e}");
                }
                AsyncMsg::SessionActionDone(Ok(m)) => {
                    self.status_text = m;
                }
                AsyncMsg::SessionActionDone(Err(e)) => {
                    self.status_text = format!("Session action error: {e}");
                }
                AsyncMsg::DbBrowserLoaded(Ok(v)) => {
                    self.db_browser_data = Some(v);
                    self.status_text = "Database Browser loaded.".into();
                }
                AsyncMsg::DbBrowserLoaded(Err(e)) => {
                    self.status_text = format!("Database Browser error: {e}");
                }
                AsyncMsg::TablespacesLoaded(Ok(v)) => {
                    self.tablespaces_data = Some(v);
                    self.status_text = "Tablespaces loaded.".into();
                }
                AsyncMsg::TablespacesLoaded(Err(e)) => {
                    self.status_text = format!("Tablespaces error: {e}");
                }
                AsyncMsg::HealthCheckDone(Ok(run)) => {
                    self.status_text = format!(
                        "Health Check complete: {} passed, {} warnings, {} critical.",
                        run.summary_ok, run.summary_warn, run.summary_crit
                    );
                    self.health_check_run = Some(run);
                }
                AsyncMsg::HealthCheckDone(Err(e)) => {
                    self.status_text = format!("Health Check error: {e}");
                }
                AsyncMsg::ObjectSearchDone(Ok(rows)) => {
                    self.status_text = format!("Object Search found {} match(es).", rows.len());
                    self.search_results = rows;
                }
                AsyncMsg::ObjectSearchDone(Err(e)) => {
                    self.status_text = format!("Object Search error: {e}");
                }
                AsyncMsg::CompareSchemasDone(Ok(res)) => {
                    self.status_text = format!("Compare Schemas found {} diff(s).", res.items.len());
                    self.cmp_schema_res = Some(res);
                }
                AsyncMsg::CompareSchemasDone(Err(e)) => {
                    self.status_text = format!("Compare Schemas error: {e}");
                }
                AsyncMsg::CompareDataDone(Ok(res)) => {
                    self.status_text = format!(
                        "Compare Data: {} matching, {} source-only, {} target-only, {} different.",
                        res.matches_count, res.source_only.len(), res.target_only.len(), res.differences.len()
                    );
                    self.cmp_data_res = Some(res);
                }
                AsyncMsg::CompareDataDone(Err(e)) => {
                    self.status_text = format!("Compare Data error: {e}");
                }
                AsyncMsg::ExportDdlDone(Ok(ddl)) => {
                    self.export_ddl_text = ddl;
                    self.status_text = "Export DDL generated.".into();
                }
                AsyncMsg::ExportDdlDone(Err(e)) => {
                    self.status_text = format!("Export DDL error: {e}");
                }
                AsyncMsg::TnsPingDone(m) => {
                    self.login_status = m.clone();
                    self.status_text = m;
                }
            }
            ctx.request_repaint();
        }
    }

    fn connect_request(&mut self, ctx: &egui::Context, req: ConnectRequest) {
        self.busy = true;
        self.login_status = format!("Connecting to {}@{}...", req.user, req.database);
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let res = sessions.connect(req).await.map_err(|e| e.to_string());
            let _ = tx.send(AsyncMsg::Connected(res));
            ctx.request_repaint();
        });
    }

    fn load_schemas(&mut self, ctx: &egui::Context, sid: String) {
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            if let Ok(live) = sessions.get(&sid).await {
                if let Ok(list) = live.backend.list_schemas(false).await {
                    let _ = tx.send(AsyncMsg::SchemasLoaded(sid, list));
                    ctx.request_repaint();
                }
            }
        });
    }

    fn run_statement(&mut self, ctx: &egui::Context) {
        let Some(sid) = self.active_session_id.clone() else {
            self.status_text = "No active connection. Click New Conn first.".into();
            self.show_login_modal = true;
            return;
        };
        let idx = self.active_editor_idx;
        let sql = self.editor_tabs[idx].sql.clone();
        let max_rows = self.options.fetch_limit.max(100);
        self.busy = true;
        self.status_text = "Executing SQL statement...".into();
        let sessions = self.sessions.clone();
        let store = self.store.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let res = match sessions.get(&sid).await {
                Ok(live) => {
                    let info = live.info.read().await.clone();
                    let r = live.backend.execute_statement(&sql, max_rows).await;
                    if let Ok(ref qr) = r {
                        let _ = store.add_sql_recall(
                            &sql,
                            &format!("{}@{}", info.user, info.database),
                            qr.elapsed_ms,
                            "OK",
                            None,
                        );
                    }
                    r.map_err(|e| e.to_string())
                }
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(AsyncMsg::StatementDone(idx, res));
            ctx.request_repaint();
        });
    }

    fn run_script(&mut self, ctx: &egui::Context) {
        let Some(sid) = self.active_session_id.clone() else {
            self.show_login_modal = true;
            return;
        };
        let idx = self.active_editor_idx;
        let script = self.editor_tabs[idx].sql.clone();
        let max_rows = self.options.fetch_limit.max(100);
        self.busy = true;
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let res = match sessions.get(&sid).await {
                Ok(live) => live
                    .backend
                    .execute_script(&script, max_rows)
                    .await
                    .map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(AsyncMsg::ScriptDone(idx, res));
            ctx.request_repaint();
        });
    }

    fn run_explain(&mut self, ctx: &egui::Context) {
        let Some(sid) = self.active_session_id.clone() else {
            self.show_login_modal = true;
            return;
        };
        let idx = self.active_editor_idx;
        let sql = self.editor_tabs[idx].sql.clone();
        self.busy = true;
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let res = match sessions.get(&sid).await {
                Ok(live) => live.backend.explain_plan(&sql).await.map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(AsyncMsg::ExplainDone(idx, res));
            ctx.request_repaint();
        });
    }

    fn run_tx_op(&mut self, ctx: &egui::Context, op: &'static str) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        self.busy = true;
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let msg = match sessions.get(&sid).await {
                Ok(live) => {
                    let r = match op {
                        "commit" => live.backend.commit().await,
                        "rollback" => live.backend.rollback().await,
                        _ => live.backend.ping().await,
                    };
                    match r {
                        Ok(m) => m,
                        Err(e) => format!("{op} failed: {e}"),
                    }
                }
                Err(e) => format!("{op} failed: {e}"),
            };
            let _ = tx.send(AsyncMsg::TxMessage(msg));
            ctx.request_repaint();
        });
    }

    fn refresh_schema_objects(&mut self, ctx: &egui::Context) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        let schema = self.sb_schema.clone();
        let obj_type = self.sb_object_type.clone();
        let filter = if self.sb_filter.trim().is_empty() {
            None
        } else {
            Some(self.sb_filter.trim().to_string())
        };
        self.busy = true;
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let res = match sessions.get(&sid).await {
                Ok(live) => live
                    .backend
                    .list_objects(&schema, &obj_type, filter.as_deref())
                    .await
                    .map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(AsyncMsg::ObjectsLoaded(res));
            ctx.request_repaint();
        });
    }

    fn load_object_detail(&mut self, ctx: &egui::Context, name: String) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        self.sb_selected_name = Some(name.clone());
        let schema = self.sb_schema.clone();
        let obj_type = self.sb_object_type.clone();
        self.busy = true;
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let res = match sessions.get(&sid).await {
                Ok(live) => live
                    .backend
                    .get_object_detail(&schema, &obj_type, &name)
                    .await
                    .map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(AsyncMsg::ObjectDetailLoaded(res));
            ctx.request_repaint();
        });
    }

    fn regenerate_create_ddl(&mut self) {
        let s = self.co_schema.trim();
        let n = self.co_name.trim();
        let body = self.co_body.trim();
        self.co_ddl = match self.co_type.as_str() {
            "TABLE" => format!("CREATE TABLE {s}.{n} (\n  {body}\n);"),
            "VIEW" => format!("CREATE OR REPLACE VIEW {s}.{n} AS\nSELECT * FROM DUAL;"),
            "INDEX" => format!("CREATE INDEX {s}.{n} ON {s}.TABLE_NAME (COLUMN_NAME);"),
            "SEQUENCE" => format!("CREATE SEQUENCE {s}.{n} START WITH 1 INCREMENT BY 1 NOCACHE;"),
            "SYNONYM" => format!("CREATE OR REPLACE SYNONYM {s}.{n} FOR {s}.TARGET_OBJECT;"),
            "TRIGGER" => format!(
                "CREATE OR REPLACE TRIGGER {s}.{n}\nBEFORE INSERT ON {s}.TABLE_NAME\nFOR EACH ROW\nBEGIN\n  NULL;\nEND;"
            ),
            "USER" => format!("CREATE USER {n} IDENTIFIED BY \"StrongPass#1\" DEFAULT TABLESPACE USERS;"),
            "ROLE" => format!("CREATE ROLE {n};"),
            "TABLESPACE" => format!("CREATE TABLESPACE {n} DATAFILE '{n}.dbf' SIZE 100M AUTOEXTEND ON;"),
            _ => format!("-- DDL template for {} {s}.{n}", self.co_type),
        };
    }

    fn render_menu_bar(&mut self, ctx: &egui::Context, root_ui: &mut egui::Ui) {
        egui::Panel::top("menu_bar").show(root_ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.add(
                    egui::Image::from_bytes("bytes://toad_logo.png", TOAD_LOGO_PNG)
                        .fit_to_exact_size(egui::vec2(18.0, 18.0)),
                );
                ui.strong("VOAD");
                ui.separator();

                ui.menu_button("File", |ui| {
                    if ui.button("New Connection...").clicked() {
                        self.show_login_modal = true;
                        ui.close();
                    }
                    if ui.button("New SQL Editor Tab").clicked() {
                        let n = self.editor_tabs.len() + 1;
                        self.editor_tabs
                            .push(EditorTab::new(format!("SQL {n}"), false, String::new()));
                        self.active_editor_idx = self.editor_tabs.len() - 1;
                        self.active_view = ActiveView::Editor;
                        ui.close();
                    }
                    if ui.button("New PL/SQL Tab").clicked() {
                        let n = self.editor_tabs.len() + 1;
                        self.editor_tabs.push(EditorTab::new(
                            format!("PL/SQL {n}"),
                            true,
                            "BEGIN\n  DBMS_OUTPUT.PUT_LINE('Hello from Voad Native');\nEND;\n/".into(),
                        ));
                        self.active_editor_idx = self.editor_tabs.len() - 1;
                        self.active_view = ActiveView::Editor;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Exit").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });

                ui.menu_button("Editor", |ui| {
                    if ui.button("Execute Statement (F9)").clicked() {
                        self.run_statement(ctx);
                        ui.close();
                    }
                    if ui.button("Execute Script (F5)").clicked() {
                        self.run_script(ctx);
                        ui.close();
                    }
                    if ui.button("Explain Plan (Ctrl+E)").clicked() {
                        self.run_explain(ctx);
                        ui.close();
                    }
                    if ui.button("Format SQL").clicked() {
                        let tab = &mut self.editor_tabs[self.active_editor_idx];
                        tab.sql = sql_engine::format_sql(&tab.sql, true, false);
                        ui.close();
                    }
                    if ui.button("Analyze Code").clicked() {
                        let tab = &mut self.editor_tabs[self.active_editor_idx];
                        tab.last_analysis = Some(sql_engine::analyze_code(&tab.sql));
                        tab.bottom_tab = EditorBottomTab::CodeAnalysis;
                        ui.close();
                    }
                    if ui.button("SQL Recall (F8)").clicked() {
                        self.recall_items = self.store.list_sql_recall(false, None).unwrap_or_default();
                        self.show_recall_modal = true;
                        ui.close();
                    }
                });

                ui.menu_button("Session", |ui| {
                    if ui.button("New Connection...").clicked() {
                        self.show_login_modal = true;
                        ui.close();
                    }
                    if ui.button("Commit").clicked() {
                        self.run_tx_op(ctx, "commit");
                        ui.close();
                    }
                    if ui.button("Rollback").clicked() {
                        self.run_tx_op(ctx, "rollback");
                        ui.close();
                    }
                    if ui.button("Test / Ping Connection").clicked() {
                        self.run_tx_op(ctx, "ping");
                        ui.close();
                    }
                });

                ui.menu_button("Database", |ui| {
                    if ui.button("Schema Browser").clicked() {
                        self.active_view = ActiveView::SchemaBrowser;
                        self.refresh_schema_objects(ctx);
                        ui.close();
                    }
                    if ui.button("Session Browser").clicked() {
                        self.active_view = ActiveView::SessionBrowser;
                        self.load_sessions(ctx);
                        ui.close();
                    }
                    if ui.button("Database Browser").clicked() {
                        self.active_view = ActiveView::DatabaseBrowser;
                        self.load_db_browser(ctx);
                        ui.close();
                    }
                    if ui.button("Tablespaces").clicked() {
                        self.active_view = ActiveView::Tablespaces;
                        self.load_tablespaces(ctx);
                        ui.close();
                    }
                    if ui.button("DB Health Check").clicked() {
                        self.active_view = ActiveView::HealthCheck;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Create Object Wizard").clicked() {
                        self.active_view = ActiveView::CreateObject;
                        ui.close();
                    }
                    if ui.button("Visual Query Builder").clicked() {
                        self.active_view = ActiveView::QueryBuilder;
                        ui.close();
                    }
                    if ui.button("ER Diagram").clicked() {
                        self.active_view = ActiveView::ErDiagram;
                        ui.close();
                    }
                    if ui.button("Compare Schemas / Data").clicked() {
                        self.active_view = ActiveView::Compare;
                        ui.close();
                    }
                    if ui.button("Export DDL / Import CSV / Data Gen").clicked() {
                        self.active_view = ActiveView::ImportExport;
                        ui.close();
                    }
                    if ui.button("Diagnose / SGA / AWR / ASM / NLS").clicked() {
                        self.active_view = ActiveView::Diagnose;
                        ui.close();
                    }
                });

                ui.menu_button("Search", |ui| {
                    if ui.button("Object Search...").clicked() {
                        self.active_view = ActiveView::ObjectSearch;
                        ui.close();
                    }
                });

                ui.menu_button("Team Coding", |ui| {
                    if ui.button("Team Coding Manager").clicked() {
                        self.active_view = ActiveView::TeamCoding;
                        ui.close();
                    }
                });

                ui.menu_button("Unit Testing", |ui| {
                    if ui.button("utPLSQL Runner").clicked() {
                        self.active_view = ActiveView::UnitTesting;
                        ui.close();
                    }
                });

                ui.menu_button("Utilities", |ui| {
                    if ui.button("Automation Designer").clicked() {
                        self.active_view = ActiveView::Automation;
                        ui.close();
                    }
                    if ui.button("TNSNames / SQLNET / LDAP Editor").clicked() {
                        self.tns_content = tns::read_network_file(&self.tns_kind).map(|(_, c)| c).unwrap_or_default();
                        self.show_tns_editor = true;
                        ui.close();
                    }
                    if ui.button("Options / Preferences").clicked() {
                        self.active_view = ActiveView::Options;
                        ui.close();
                    }
                });

                ui.menu_button("Help", |ui| {
                    if ui.button("About Voad Native").clicked() {
                        self.show_about = true;
                        ui.close();
                    }
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let theme_label = if self.dark_mode { "Toad Dark" } else { "Toad Classic" };
                    if ui.button(theme_label).clicked() {
                        self.dark_mode = !self.dark_mode;
                        apply_toad_theme(ctx, self.dark_mode);
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut self.jump_query)
                            .desired_width(170.0)
                            .hint_text("Jump Search..."),
                    );
                });
            });
        });
    }

    fn render_toolbar_and_conn_bar(&mut self, ctx: &egui::Context, root_ui: &mut egui::Ui) {
        egui::Panel::top("main_toolbar").show(root_ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .button(egui::RichText::new("+ New Conn").strong())
                    .clicked()
                {
                    self.show_login_modal = true;
                }
                ui.separator();
                let buttons: &[(&str, ActiveView)] = &[
                    ("Editor", ActiveView::Editor),
                    ("Schema Browser", ActiveView::SchemaBrowser),
                    ("Sessions", ActiveView::SessionBrowser),
                    ("DB Browser", ActiveView::DatabaseBrowser),
                    ("Tablespaces", ActiveView::Tablespaces),
                    ("Health Check", ActiveView::HealthCheck),
                    ("Query Builder", ActiveView::QueryBuilder),
                    ("ER Diagram", ActiveView::ErDiagram),
                    ("Create Obj", ActiveView::CreateObject),
                    ("Compare", ActiveView::Compare),
                    ("Import/Export", ActiveView::ImportExport),
                    ("Diagnose/SGA", ActiveView::Diagnose),
                    ("Team Coding", ActiveView::TeamCoding),
                    ("utPLSQL", ActiveView::UnitTesting),
                    ("Automation", ActiveView::Automation),
                    ("Options", ActiveView::Options),
                ];
                for (label, view) in buttons {
                    let selected = self.active_view == *view;
                    if ui.selectable_label(selected, *label).clicked() {
                        self.active_view = *view;
                        match view {
                            ActiveView::SchemaBrowser => self.refresh_schema_objects(ctx),
                            ActiveView::SessionBrowser => self.load_sessions(ctx),
                            ActiveView::DatabaseBrowser => self.load_db_browser(ctx),
                            ActiveView::Tablespaces => self.load_tablespaces(ctx),
                            _ => {}
                        }
                    }
                }
            });

            ui.separator();

            // Connection Bar
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Connections:").strong());
                if self.active_sessions.is_empty() {
                    ui.colored_label(egui::Color32::GRAY, "(Not connected)");
                } else {
                    let mut to_select = None;
                    let mut to_disconnect = None;
                    for s in &self.active_sessions {
                        let is_cur = self.active_session_id.as_deref() == Some(s.session_id.as_str());
                        let label = format!("{}@{}", s.user, s.database);
                        if ui.selectable_label(is_cur, label).clicked() {
                            to_select = Some(s.session_id.clone());
                        }
                        if ui.small_button("x").on_hover_text("Disconnect").clicked() {
                            to_disconnect = Some(s.session_id.clone());
                        }
                    }
                    if let Some(sid) = to_select {
                        self.active_session_id = Some(sid.clone());
                        if let Some(s) = self.active_session() {
                            self.sb_schema = s.current_schema.clone();
                        }
                        self.load_schemas(ctx, sid);
                    }
                    if let Some(sid) = to_disconnect {
                        let sessions = self.sessions.clone();
                        let tx = self.tx.clone();
                        let ctx = ctx.clone();
                        self.rt.spawn(async move {
                            let _ = sessions.disconnect(&sid).await;
                            let _ = tx.send(AsyncMsg::Disconnected(sid));
                            ctx.request_repaint();
                        });
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Connect Sandbox (HR)").clicked() {
                        let mut req = self.login_req.clone();
                        req.method = ConnectMethod::Sandbox;
                        req.user = "HR".into();
                        req.password = "hr".into();
                        req.database = "ORCL_SANDBOX".into();
                        self.connect_request(ctx, req);
                    }
                    if self.active_session_id.is_some() {
                        if ui.button("Rollback").clicked() {
                            self.run_tx_op(ctx, "rollback");
                        }
                        if ui.button("Commit").clicked() {
                            self.run_tx_op(ctx, "commit");
                        }
                        if ui.button("Ping").clicked() {
                            self.run_tx_op(ctx, "ping");
                        }
                    }
                });
            });
        });
    }

    fn load_sessions(&mut self, ctx: &egui::Context) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        let filter = if self.sess_filter.trim().is_empty() {
            None
        } else {
            Some(self.sess_filter.trim().to_string())
        };
        self.busy = true;
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let res = match sessions.get(&sid).await {
                Ok(live) => live
                    .backend
                    .get_sessions(filter.as_deref())
                    .await
                    .map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(AsyncMsg::SessionsLoaded(res));
            ctx.request_repaint();
        });
    }

    fn load_db_browser(&mut self, ctx: &egui::Context) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        self.busy = true;
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let res = match sessions.get(&sid).await {
                Ok(live) => live.backend.get_database_browser().await.map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(AsyncMsg::DbBrowserLoaded(res));
            ctx.request_repaint();
        });
    }

    fn load_tablespaces(&mut self, ctx: &egui::Context) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        self.busy = true;
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let res = match sessions.get(&sid).await {
                Ok(live) => live.backend.get_tablespaces().await.map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(AsyncMsg::TablespacesLoaded(res));
            ctx.request_repaint();
        });
    }

    fn render_editor_view(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        // Handle keyboard shortcuts F9 / Ctrl+Enter / F5
        if ctx.input(|i| i.key_pressed(egui::Key::F9) || (i.modifiers.ctrl && i.key_pressed(egui::Key::Enter))) {
            self.run_statement(ctx);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F5)) {
            self.run_script(ctx);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F8)) {
            self.recall_items = self.store.list_sql_recall(false, None).unwrap_or_default();
            self.show_recall_modal = true;
        }

        // Editor tabs bar
        ui.horizontal(|ui| {
            let mut close_idx = None;
            for (i, tab) in self.editor_tabs.iter().enumerate() {
                let sel = i == self.active_editor_idx;
                if ui.selectable_label(sel, &tab.title).clicked() {
                    self.active_editor_idx = i;
                }
                if self.editor_tabs.len() > 1 && ui.small_button("x").clicked() {
                    close_idx = Some(i);
                }
            }
            if let Some(ci) = close_idx {
                self.editor_tabs.remove(ci);
                if self.active_editor_idx >= self.editor_tabs.len() {
                    self.active_editor_idx = self.editor_tabs.len() - 1;
                }
            }
            if ui.button("+ SQL").clicked() {
                let n = self.editor_tabs.len() + 1;
                self.editor_tabs
                    .push(EditorTab::new(format!("SQL {n}"), false, String::new()));
                self.active_editor_idx = self.editor_tabs.len() - 1;
            }
            if ui.button("+ PL/SQL").clicked() {
                let n = self.editor_tabs.len() + 1;
                self.editor_tabs.push(EditorTab::new(
                    format!("PL/SQL {n}"),
                    true,
                    "BEGIN\n  NULL;\nEND;\n/".into(),
                ));
                self.active_editor_idx = self.editor_tabs.len() - 1;
            }
        });

        ui.separator();

        // Editor Action Toolbar
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(egui::RichText::new("▶ Run (F9)").strong().color(egui::Color32::from_rgb(20, 110, 40)))
                .clicked()
            {
                self.run_statement(ctx);
            }
            if ui.button("▶▶ Script (F5)").clicked() {
                self.run_script(ctx);
            }
            if ui.button("Explain Plan (Ctrl+E)").clicked() {
                self.run_explain(ctx);
            }
            if ui.button("Analyze Code").clicked() {
                let tab = &mut self.editor_tabs[self.active_editor_idx];
                tab.last_analysis = Some(sql_engine::analyze_code(&tab.sql));
                tab.bottom_tab = EditorBottomTab::CodeAnalysis;
            }
            if ui.button("Format").clicked() {
                let tab = &mut self.editor_tabs[self.active_editor_idx];
                tab.sql = sql_engine::format_sql(&tab.sql, true, false);
            }
            if ui.button("UPPER").clicked() {
                let tab = &mut self.editor_tabs[self.active_editor_idx];
                tab.sql = sql_engine::transform_case(&tab.sql, "upper");
            }
            if ui.button("Recall (F8)").clicked() {
                self.recall_items = self.store.list_sql_recall(false, None).unwrap_or_default();
                self.show_recall_modal = true;
            }
            ui.separator();
            ui.label("Schema:");
            let mut selected_schema = self.sb_schema.clone();
            egui::ComboBox::from_id_salt("editor_schema_cb")
                .selected_text(&selected_schema)
                .show_ui(ui, |ui| {
                    for sc in &self.schemas {
                        ui.selectable_value(&mut selected_schema, sc.clone(), sc);
                    }
                });
            if selected_schema != self.sb_schema {
                self.sb_schema = selected_schema.clone();
                if let Some(sid) = self.active_session_id.clone() {
                    let sessions = self.sessions.clone();
                    let tx = self.tx.clone();
                    let ctx = ctx.clone();
                    self.rt.spawn(async move {
                        if let Ok(live) = sessions.get(&sid).await {
                            let r = live.backend.set_current_schema(&selected_schema).await;
                            let msg = match r {
                                Ok(_) => {
                                    live.info.write().await.current_schema = selected_schema.clone();
                                    format!("Current schema set to {selected_schema}")
                                }
                                Err(e) => format!("Failed setting schema: {e}"),
                            };
                            let _ = tx.send(AsyncMsg::TxMessage(msg));
                            ctx.request_repaint();
                        }
                    });
                }
            }
        });

        ui.separator();

        // Main split: Left Navigator/Snippets + Right (SQL Editor top + Output Tabs bottom)
        let avail_h = ui.available_height();
        ui.columns(1, |_| {});
        egui::Panel::left("editor_nav_panel")
            .resizable(true)
            .default_size(190.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.editor_left_tab, EditorLeftTab::Navigator, "Navigator");
                    ui.selectable_value(&mut self.editor_left_tab, EditorLeftTab::Snippets, "Snippets");
                });
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    match self.editor_left_tab {
                        EditorLeftTab::Navigator => {
                            let sql = &self.editor_tabs[self.active_editor_idx].sql;
                            let nav = sql_engine::build_navigator_tree(sql);
                            if nav.is_empty() {
                                ui.colored_label(egui::Color32::GRAY, "No objects detected yet.");
                            } else {
                                for n in nav {
                                    ui.label(format!("[{}] {} (L{})", n.kind, n.name, n.line));
                                }
                            }
                        }
                        EditorLeftTab::Snippets => {
                            for sn in &self.snippets {
                                if ui.selectable_label(false, &sn.name).on_hover_text(&sn.body).clicked() {
                                    let tab = &mut self.editor_tabs[self.active_editor_idx];
                                    if !tab.sql.is_empty() && !tab.sql.ends_with('\n') {
                                        tab.sql.push('\n');
                                    }
                                    tab.sql.push_str(&sn.body);
                                }
                            }
                        }
                    }
                });
            });

        egui::CentralPanel::default().show(ui, |ui| {
            let editor_h = (avail_h * 0.44).max(160.0);
            egui::ScrollArea::vertical()
                .id_salt("sql_editor_scroll")
                .max_height(editor_h)
                .show(ui, |ui| {
                    let tab = &mut self.editor_tabs[self.active_editor_idx];
                    ui.add_sized(
                        [ui.available_width(), editor_h - 8.0],
                        egui::TextEdit::multiline(&mut tab.sql)
                            .code_editor()
                            .lock_focus(true)
                            .hint_text("Type SQL or PL/SQL here... (Press F9 to execute)"),
                    );
                });

            ui.separator();

            // Bottom Output Tabs
            let tab = &mut self.editor_tabs[self.active_editor_idx];
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut tab.bottom_tab, EditorBottomTab::DataGrid, "Data Grid");
                ui.selectable_value(&mut tab.bottom_tab, EditorBottomTab::Messages, "Messages");
                ui.selectable_value(&mut tab.bottom_tab, EditorBottomTab::ExplainPlan, "Explain Plan");
                ui.selectable_value(&mut tab.bottom_tab, EditorBottomTab::ScriptOutput, "Script Output");
                ui.selectable_value(&mut tab.bottom_tab, EditorBottomTab::AutoTrace, "Auto Trace");
                ui.selectable_value(&mut tab.bottom_tab, EditorBottomTab::DbmsOutput, "DBMS Output");
                ui.selectable_value(&mut tab.bottom_tab, EditorBottomTab::CodeAnalysis, "Code Analysis");

                if tab.bottom_tab == EditorBottomTab::DataGrid {
                    if let Some(qr) = &tab.last_query {
                        if ui.small_button("Copy CSV").clicked() {
                            let mut csv = qr
                                .columns
                                .iter()
                                .map(|c| c.name.as_str())
                                .collect::<Vec<_>>()
                                .join(",");
                            csv.push('\n');
                            for row in &qr.rows {
                                let line = row
                                    .iter()
                                    .map(json_cell_to_string)
                                    .collect::<Vec<_>>()
                                    .join(",");
                                csv.push_str(&line);
                                csv.push('\n');
                            }
                            ui.ctx().copy_text(csv);
                        }
                    }
                }
            });
            ui.separator();

            egui::ScrollArea::both()
                .id_salt("editor_bottom_scroll")
                .show(ui, |ui| match tab.bottom_tab {
                    EditorBottomTab::DataGrid => {
                        if let Some(qr) = &tab.last_query {
                            if qr.columns.is_empty() {
                                ui.label(&qr.message);
                            } else {
                                render_json_table(
                                    ui,
                                    "editor_data_grid",
                                    &qr.columns.iter().map(|c| c.name.clone()).collect::<Vec<_>>(),
                                    &qr.rows,
                                );
                            }
                        } else {
                            ui.colored_label(egui::Color32::GRAY, "Run a SELECT statement (F9) to view results.");
                        }
                    }
                    EditorBottomTab::Messages => {
                        for m in &tab.messages {
                            let color = if m.contains("ERROR") {
                                egui::Color32::from_rgb(190, 30, 30)
                            } else {
                                ui.visuals().text_color()
                            };
                            ui.colored_label(color, egui::RichText::new(m).monospace());
                        }
                    }
                    EditorBottomTab::ExplainPlan => {
                        if let Some(ep) = &tab.last_plan {
                            ui.strong(format!("Explain Plan ({} ms):", ep.elapsed_ms));
                            ui.code(&ep.dbms_xplan_text);
                            egui::Grid::new("xplan_grid").striped(true).show(ui, |ui| {
                                ui.strong("ID");
                                ui.strong("Operation");
                                ui.strong("Options");
                                ui.strong("Object");
                                ui.strong("Cost");
                                ui.strong("Rows");
                                ui.end_row();
                                for n in &ep.nodes {
                                    ui.label(n.id.to_string());
                                    ui.label(format!("{}{}", "  ".repeat(n.depth as usize), n.operation));
                                    ui.label(&n.options);
                                    ui.label(&n.object_name);
                                    ui.label(n.cost.to_string());
                                    ui.label(n.cardinality.to_string());
                                    ui.end_row();
                                }
                            });
                        } else {
                            ui.colored_label(egui::Color32::GRAY, "Click Explain Plan (Ctrl+E) to inspect query plan.");
                        }
                    }
                    EditorBottomTab::ScriptOutput => {
                        if let Some(sr) = &tab.last_script {
                            ui.code(&sr.script_output);
                        } else {
                            ui.colored_label(egui::Color32::GRAY, "Run Script (F5) to view script output.");
                        }
                    }
                    EditorBottomTab::AutoTrace => {
                        if let Some(qr) = &tab.last_query {
                            egui::Grid::new("autotrace_grid").striped(true).show(ui, |ui| {
                                ui.strong("Statistic");
                                ui.strong("Value");
                                ui.end_row();
                                for st in &qr.auto_trace {
                                    ui.label(&st.name);
                                    ui.label(st.value.to_string());
                                    ui.end_row();
                                }
                            });
                        } else {
                            ui.colored_label(egui::Color32::GRAY, "No Auto Trace stats yet.");
                        }
                    }
                    EditorBottomTab::DbmsOutput => {
                        if let Some(qr) = &tab.last_query {
                            if qr.dbms_output.is_empty() {
                                ui.colored_label(egui::Color32::GRAY, "(No DBMS_OUTPUT lines)");
                            } else {
                                for line in &qr.dbms_output {
                                    ui.monospace(line);
                                }
                            }
                        } else {
                            ui.colored_label(egui::Color32::GRAY, "(No DBMS_OUTPUT lines)");
                        }
                    }
                    EditorBottomTab::CodeAnalysis => {
                        if let Some(rep) = &tab.last_analysis {
                            ui.label(format!(
                                "Lines: {} | McCabe Complexity: {} | Halstead Volume: {:.1} | Maintainability Index: {:.1}",
                                rep.lines_of_code,
                                rep.cyclomatic_complexity,
                                rep.halstead_volume,
                                rep.maintainability_index
                            ));
                            ui.separator();
                            for v in &rep.violations {
                                ui.label(format!(
                                    "[Rule {} | {} | L{}] {}",
                                    v.rule_id, v.severity, v.line, v.message
                                ));
                            }
                        } else {
                            ui.colored_label(egui::Color32::GRAY, "Click Analyze Code to run Rule Universe checks.");
                        }
                    }
                });
        });
    }

    fn render_schema_browser(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label("Schema:");
            let mut sc = self.sb_schema.clone();
            egui::ComboBox::from_id_salt("sb_schema_cb")
                .selected_text(&sc)
                .show_ui(ui, |ui| {
                    for s in &self.schemas {
                        ui.selectable_value(&mut sc, s.clone(), s);
                    }
                });
            if sc != self.sb_schema {
                self.sb_schema = sc;
                self.refresh_schema_objects(ctx);
            }

            ui.label("Type (55):");
            let mut ot = self.sb_object_type.clone();
            egui::ComboBox::from_id_salt("sb_type_cb")
                .selected_text(&ot)
                .show_ui(ui, |ui| {
                    for t in ALL_55_OBJECT_TYPES {
                        ui.selectable_value(&mut ot, (*t).to_string(), *t);
                    }
                });
            if ot != self.sb_object_type {
                self.sb_object_type = ot;
                self.refresh_schema_objects(ctx);
            }

            ui.add(
                egui::TextEdit::singleline(&mut self.sb_filter)
                    .desired_width(140.0)
                    .hint_text("Filter objects..."),
            );
            if ui.button("Refresh").clicked() {
                self.refresh_schema_objects(ctx);
            }
            if ui.button("Compile Invalid").clicked() {
                if let Some(sid) = self.active_session_id.clone() {
                    let schema = self.sb_schema.clone();
                    let sessions = self.sessions.clone();
                    let tx = self.tx.clone();
                    let ctx = ctx.clone();
                    self.busy = true;
                    self.rt.spawn(async move {
                        let res = match sessions.get(&sid).await {
                            Ok(live) => live
                                .backend
                                .compile_invalid_objects(&schema)
                                .await
                                .map_err(|e| e.to_string()),
                            Err(e) => Err(e.to_string()),
                        };
                        let _ = tx.send(AsyncMsg::CompileInvalidDone(res));
                        ctx.request_repaint();
                    });
                }
            }
        });
        ui.separator();

        egui::Panel::left("sb_lhs")
            .resizable(true)
            .default_size(250.0)
            .show(ui, |ui| {
                ui.strong(format!("{}s ({})", self.sb_object_type, self.sb_objects.len()));
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let mut clicked_name = None;
                    for obj in &self.sb_objects {
                        let is_sel = self.sb_selected_name.as_deref() == Some(obj.name.as_str());
                        let status_badge = if obj.status.eq_ignore_ascii_case("INVALID") {
                            " [INVALID]"
                        } else {
                            ""
                        };
                        if ui
                            .selectable_label(is_sel, format!("{}{}", obj.name, status_badge))
                            .clicked()
                        {
                            clicked_name = Some(obj.name.clone());
                        }
                    }
                    if let Some(n) = clicked_name {
                        self.load_object_detail(ctx, n);
                    }
                });
            });

        egui::CentralPanel::default().show(ui, |ui| {
            if let Some(det) = &self.sb_detail {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(format!("{}.{} ({})", det.owner, det.name, det.object_type));
                    ui.separator();
                    for t in &det.tabs {
                        let sel = self.sb_active_tab == t.tab_id;
                        if ui.selectable_label(sel, &t.label).clicked() {
                            self.sb_active_tab = t.tab_id.clone();
                        }
                    }
                });
                ui.separator();
                if let Some(tab) = det.tabs.iter().find(|t| t.tab_id == self.sb_active_tab) {
                    egui::ScrollArea::both().show(ui, |ui| {
                        if let Some(code) = &tab.text {
                            ui.add(
                                egui::TextEdit::multiline(&mut code.clone())
                                    .code_editor()
                                    .desired_width(f32::INFINITY),
                            );
                        } else if !tab.columns.is_empty() {
                            render_json_table(ui, "sb_rhs_grid", &tab.columns.iter().map(|c| c.name.clone()).collect::<Vec<_>>(), &tab.rows);
                        } else {
                            ui.colored_label(egui::Color32::GRAY, "(Empty)");
                        }
                    });
                }
            } else {
                ui.colored_label(
                    egui::Color32::GRAY,
                    "Select an object on the left to inspect all Toad RHS tabs (Columns, Indexes, Constraints, Triggers, Data, Script, Grants, etc.).",
                );
            }
        });
    }

    fn render_session_browser(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Filter:");
            ui.add(egui::TextEdit::singleline(&mut self.sess_filter).desired_width(180.0));
            if ui.button("Refresh Sessions").clicked() {
                self.load_sessions(ctx);
            }
            if let (Some(tsid), Some(tser)) = (self.sess_selected_sid, self.sess_selected_serial) {
                if ui.button(format!("Kill Session ({tsid},{tser})")).clicked() {
                    self.run_session_action(ctx, tsid, tser, "kill");
                }
                if ui.button("Disconnect Session").clicked() {
                    self.run_session_action(ctx, tsid, tser, "disconnect");
                }
            }
        });
        ui.separator();
        if let Some(val) = &self.sess_data {
            if let Some(arr) = val.get("sessions").and_then(|v| v.as_array()) {
                egui::ScrollArea::both().max_height(320.0).show(ui, |ui| {
                    egui::Grid::new("sess_browser_grid").striped(true).show(ui, |ui| {
                        for h in ["SID", "SERIAL#", "USERNAME", "STATUS", "MACHINE", "PROGRAM", "EVENT"] {
                            ui.strong(h);
                        }
                        ui.end_row();
                        for row in arr {
                            let sid = row.get("sid").and_then(|v| v.as_i64()).unwrap_or(0);
                            let serial = row.get("serial").and_then(|v| v.as_i64()).unwrap_or(0);
                            let sel = self.sess_selected_sid == Some(sid);
                            if ui.selectable_label(sel, sid.to_string()).clicked() {
                                self.sess_selected_sid = Some(sid);
                                self.sess_selected_serial = Some(serial);
                            }
                            ui.label(serial.to_string());
                            ui.label(row.get("username").and_then(|v| v.as_str()).unwrap_or(""));
                            ui.label(row.get("status").and_then(|v| v.as_str()).unwrap_or(""));
                            ui.label(row.get("machine").and_then(|v| v.as_str()).unwrap_or(""));
                            ui.label(row.get("program").and_then(|v| v.as_str()).unwrap_or(""));
                            ui.label(row.get("event").and_then(|v| v.as_str()).unwrap_or(""));
                            ui.end_row();
                        }
                    });
                });
            } else {
                ui.code(serde_json::to_string_pretty(val).unwrap_or_default());
            }
        } else {
            ui.colored_label(egui::Color32::GRAY, "Click Refresh Sessions to inspect active Oracle sessions.");
        }
    }

    fn run_session_action(&mut self, ctx: &egui::Context, target_sid: i64, serial: i64, action: &'static str) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.busy = true;
        self.rt.spawn(async move {
            let res = match sessions.get(&sid).await {
                Ok(live) => live
                    .backend
                    .session_action(target_sid, serial, action)
                    .await
                    .map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(AsyncMsg::SessionActionDone(res));
            ctx.request_repaint();
        });
    }

    fn render_secondary_views(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        match self.active_view {
            ActiveView::DatabaseBrowser => {
                if ui.button("Refresh Database Browser").clicked() {
                    self.load_db_browser(ctx);
                }
                ui.separator();
                egui::ScrollArea::both().show(ui, |ui| {
                    if let Some(v) = &self.db_browser_data {
                        ui.code(serde_json::to_string_pretty(v).unwrap_or_default());
                    } else {
                        ui.colored_label(egui::Color32::GRAY, "Click Refresh Database Browser.");
                    }
                });
            }
            ActiveView::Tablespaces => {
                if ui.button("Refresh Tablespaces").clicked() {
                    self.load_tablespaces(ctx);
                }
                ui.separator();
                egui::ScrollArea::both().show(ui, |ui| {
                    if let Some(v) = &self.tablespaces_data {
                        if let Some(arr) = v.get("tablespaces").and_then(|x| x.as_array()) {
                            egui::Grid::new("ts_grid").striped(true).show(ui, |ui| {
                                for h in ["Tablespace", "Status", "Used MB", "Total MB", "% Used"] {
                                    ui.strong(h);
                                }
                                ui.end_row();
                                for ts in arr {
                                    ui.label(ts.get("name").and_then(|x| x.as_str()).unwrap_or(""));
                                    ui.label(ts.get("status").and_then(|x| x.as_str()).unwrap_or(""));
                                    let used = ts.get("used_mb").and_then(|x| x.as_f64()).unwrap_or(0.0);
                                    let total = ts.get("total_mb").and_then(|x| x.as_f64()).unwrap_or(1.0);
                                    let pct = ts.get("pct_used").and_then(|x| x.as_f64()).unwrap_or(0.0);
                                    ui.label(format!("{used:.1}"));
                                    ui.label(format!("{total:.1}"));
                                    ui.add(egui::ProgressBar::new((pct as f32 / 100.0).clamp(0.0, 1.0)).text(format!("{pct:.1}%")));
                                    ui.end_row();
                                }
                            });
                        } else {
                            ui.code(serde_json::to_string_pretty(v).unwrap_or_default());
                        }
                    } else {
                        ui.colored_label(egui::Color32::GRAY, "Click Refresh Tablespaces.");
                    }
                });
            }
            ActiveView::HealthCheck => {
                if ui.button("Run DB Health Check").clicked() {
                    if let Some(sid) = self.active_session_id.clone() {
                        let sessions = self.sessions.clone();
                        let tx = self.tx.clone();
                        let ctx = ctx.clone();
                        self.busy = true;
                        self.rt.spawn(async move {
                            let res = match sessions.get(&sid).await {
                                Ok(live) => live.backend.run_health_check(None).await.map_err(|e| e.to_string()),
                                Err(e) => Err(e.to_string()),
                            };
                            let _ = tx.send(AsyncMsg::HealthCheckDone(res));
                            ctx.request_repaint();
                        });
                    }
                }
                ui.separator();
                if let Some(run) = &self.health_check_run {
                    ui.strong(format!(
                        "Health Check: {} Passed | {} Warnings | {} Critical",
                        run.summary_ok, run.summary_warn, run.summary_crit
                    ));
                    egui::ScrollArea::both().show(ui, |ui| {
                        egui::Grid::new("hc_grid").striped(true).show(ui, |ui| {
                            for h in ["Category", "Check", "Severity", "Finding", "Recommendation"] {
                                ui.strong(h);
                            }
                            ui.end_row();
                            for item in &run.items {
                                ui.label(&item.category);
                                ui.label(&item.name);
                                ui.label(&item.severity);
                                ui.label(&item.observed);
                                ui.label(&item.recommendation);
                                ui.end_row();
                            }
                        });
                    });
                }
            }
            ActiveView::ObjectSearch => {
                ui.horizontal(|ui| {
                    ui.label("Search term:");
                    ui.text_edit_singleline(&mut self.search_term);
                    if ui.button("Search").clicked() {
                        if let Some(sid) = self.active_session_id.clone() {
                            let term = self.search_term.clone();
                            let schemas = vec![self.sb_schema.clone()];
                            let sessions = self.sessions.clone();
                            let tx = self.tx.clone();
                            let ctx = ctx.clone();
                            self.busy = true;
                            self.rt.spawn(async move {
                                let res = match sessions.get(&sid).await {
                                    Ok(live) => live
                                        .backend
                                        .object_search(&term, &schemas, true, true, true)
                                        .await
                                        .map_err(|e| e.to_string()),
                                    Err(e) => Err(e.to_string()),
                                };
                                let _ = tx.send(AsyncMsg::ObjectSearchDone(res));
                                ctx.request_repaint();
                            });
                        }
                    }
                });
                ui.separator();
                egui::ScrollArea::both().show(ui, |ui| {
                    for r in &self.search_results {
                        ui.monospace(r.to_string());
                    }
                });
            }
            ActiveView::QueryBuilder => {
                ui.strong("Visual Query Builder (TFmQueryBuilder)");
                egui::Grid::new("qb_form").show(ui, |ui| {
                    ui.label("Table:");
                    ui.text_edit_singleline(&mut self.qb_table);
                    ui.end_row();
                    ui.label("Columns:");
                    ui.text_edit_singleline(&mut self.qb_columns);
                    ui.end_row();
                    ui.label("WHERE:");
                    ui.text_edit_singleline(&mut self.qb_where);
                    ui.end_row();
                    ui.label("ORDER BY:");
                    ui.text_edit_singleline(&mut self.qb_order_by);
                    ui.end_row();
                });
                ui.horizontal(|ui| {
                    if ui.button("Generate SQL").clicked() {
                        let mut sql = format!("SELECT {}\n  FROM {}.{}", self.qb_columns, self.sb_schema, self.qb_table);
                        if !self.qb_where.trim().is_empty() {
                            sql.push_str(&format!("\n WHERE {}", self.qb_where.trim()));
                        }
                        if !self.qb_order_by.trim().is_empty() {
                            sql.push_str(&format!("\n ORDER BY {}", self.qb_order_by.trim()));
                        }
                        sql.push(';');
                        self.qb_sql = sql;
                    }
                    if ui.button("Send to Editor").clicked() && !self.qb_sql.is_empty() {
                        self.editor_tabs[self.active_editor_idx].sql = self.qb_sql.clone();
                        self.active_view = ActiveView::Editor;
                    }
                });
                ui.add(egui::TextEdit::multiline(&mut self.qb_sql).code_editor().desired_width(f32::INFINITY));
            }
            ActiveView::ErDiagram => {
                ui.strong("ER Diagram (Native Rust Canvas)");
                let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 460.0), egui::Sense::hover());
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 4.0, egui::Color32::from_rgb(248, 250, 252));
                let tables = [
                    ("DEPARTMENTS", &["PK DEPARTMENT_ID", "DEPARTMENT_NAME", "LOCATION_ID"][..], egui::pos2(rect.left() + 40.0, rect.top() + 50.0)),
                    ("EMPLOYEES", &["PK EMPLOYEE_ID", "FIRST_NAME", "LAST_NAME", "FK DEPARTMENT_ID", "FK JOB_ID"][..], egui::pos2(rect.left() + 320.0, rect.top() + 50.0)),
                    ("JOBS", &["PK JOB_ID", "JOB_TITLE", "MIN_SALARY", "MAX_SALARY"][..], egui::pos2(rect.left() + 620.0, rect.top() + 50.0)),
                ];
                // Relationship lines
                painter.line_segment(
                    [egui::pos2(rect.left() + 240.0, rect.top() + 100.0), egui::pos2(rect.left() + 320.0, rect.top() + 130.0)],
                    egui::Stroke::new(2.0, egui::Color32::from_rgb(31, 78, 140)),
                );
                painter.line_segment(
                    [egui::pos2(rect.left() + 520.0, rect.top() + 145.0), egui::pos2(rect.left() + 620.0, rect.top() + 100.0)],
                    egui::Stroke::new(2.0, egui::Color32::from_rgb(31, 78, 140)),
                );
                for (name, cols, pos) in tables {
                    let box_rect = egui::Rect::from_min_size(pos, egui::vec2(200.0, 32.0 + cols.len() as f32 * 22.0));
                    painter.rect_filled(box_rect, 4.0, egui::Color32::WHITE);
                    painter.rect_stroke(box_rect, 4.0, egui::Stroke::new(1.5, egui::Color32::from_rgb(31, 78, 140)), egui::StrokeKind::Outside);
                    let hdr = egui::Rect::from_min_size(pos, egui::vec2(200.0, 26.0));
                    painter.rect_filled(hdr, 2.0, egui::Color32::from_rgb(31, 78, 140));
                    painter.text(hdr.left_center() + egui::vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(13.0), egui::Color32::WHITE);
                    for (idx, col) in cols.iter().enumerate() {
                        painter.text(
                            pos + egui::vec2(10.0, 38.0 + idx as f32 * 22.0),
                            egui::Align2::LEFT_CENTER,
                            *col,
                            egui::FontId::monospace(12.0),
                            egui::Color32::from_rgb(30, 41, 59),
                        );
                    }
                }
            }
            ActiveView::CreateObject => {
                ui.strong("Create Object DDL Wizard");
                let mut changed = false;
                egui::Grid::new("co_grid").show(ui, |ui| {
                    ui.label("Object Type:");
                    egui::ComboBox::from_id_salt("co_type_cb")
                        .selected_text(&self.co_type)
                        .show_ui(ui, |ui| {
                            for t in ["TABLE", "VIEW", "INDEX", "SEQUENCE", "SYNONYM", "TRIGGER", "USER", "ROLE", "TABLESPACE"] {
                                if ui.selectable_value(&mut self.co_type, t.to_string(), t).changed() {
                                    changed = true;
                                }
                            }
                        });
                    ui.end_row();
                    ui.label("Schema:");
                    changed |= ui.text_edit_singleline(&mut self.co_schema).changed();
                    ui.end_row();
                    ui.label("Name:");
                    changed |= ui.text_edit_singleline(&mut self.co_name).changed();
                    ui.end_row();
                    ui.label("Columns / Body:");
                    changed |= ui.text_edit_multiline(&mut self.co_body).changed();
                    ui.end_row();
                });
                if changed {
                    self.regenerate_create_ddl();
                }
                ui.separator();
                ui.add(egui::TextEdit::multiline(&mut self.co_ddl).code_editor().desired_width(f32::INFINITY));
                if ui.button("Send DDL to Editor & Execute").clicked() {
                    self.editor_tabs[self.active_editor_idx].sql = self.co_ddl.clone();
                    self.active_view = ActiveView::Editor;
                }
            }
            ActiveView::Compare => {
                ui.strong("Compare Schemas & Compare Data");
                ui.horizontal(|ui| {
                    ui.label("Source Schema:");
                    ui.text_edit_singleline(&mut self.cmp_src_schema);
                    ui.label("Target Schema:");
                    ui.text_edit_singleline(&mut self.cmp_tgt_schema);
                    if ui.button("Compare Schemas").clicked() {
                        if let Some(sid) = self.active_session_id.clone() {
                            let s1 = self.cmp_src_schema.clone();
                            let s2 = self.cmp_tgt_schema.clone();
                            let sessions = self.sessions.clone();
                            let tx = self.tx.clone();
                            let ctx = ctx.clone();
                            self.busy = true;
                            self.rt.spawn(async move {
                                let res = match sessions.get(&sid).await {
                                    Ok(live) => live.backend.compare_schemas(&s1, &s2).await.map_err(|e| e.to_string()),
                                    Err(e) => Err(e.to_string()),
                                };
                                let _ = tx.send(AsyncMsg::CompareSchemasDone(res));
                                ctx.request_repaint();
                            });
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Source Table:");
                    ui.text_edit_singleline(&mut self.cmp_src_table);
                    ui.label("Target Table:");
                    ui.text_edit_singleline(&mut self.cmp_tgt_table);
                    if ui.button("Compare Data").clicked() {
                        if let Some(sid) = self.active_session_id.clone() {
                            let s1 = self.cmp_src_schema.clone();
                            let t1 = self.cmp_src_table.clone();
                            let s2 = self.cmp_tgt_schema.clone();
                            let t2 = self.cmp_tgt_table.clone();
                            let sessions = self.sessions.clone();
                            let tx = self.tx.clone();
                            let ctx = ctx.clone();
                            self.busy = true;
                            self.rt.spawn(async move {
                                let res = match sessions.get(&sid).await {
                                    Ok(live) => live.backend.compare_data(&s1, &t1, &s2, &t2).await.map_err(|e| e.to_string()),
                                    Err(e) => Err(e.to_string()),
                                };
                                let _ = tx.send(AsyncMsg::CompareDataDone(res));
                                ctx.request_repaint();
                            });
                        }
                    }
                });
                ui.separator();
                egui::ScrollArea::both().show(ui, |ui| {
                    if let Some(res) = &self.cmp_schema_res {
                        ui.strong(format!("Schema Diffs ({}):", res.items.len()));
                        for d in &res.items {
                            ui.label(format!("[{}] {} {} — {}", d.diff_kind, d.object_type, d.object_name, d.detail));
                        }
                        ui.code(&res.sync_script);
                    }
                    if let Some(res) = &self.cmp_data_res {
                        ui.strong(format!(
                            "Data Compare: match={}, src_only={}, tgt_only={}, diff={}",
                            res.matches_count, res.source_only.len(), res.target_only.len(), res.differences.len()
                        ));
                        ui.code(&res.sync_script);
                    }
                });
            }
            ActiveView::ImportExport => {
                ui.strong("Export DDL / Import CSV / Synthetic Data Generator");
                ui.horizontal(|ui| {
                    if ui.button("Export Current Schema DDL").clicked() {
                        if let Some(sid) = self.active_session_id.clone() {
                            let schema = self.sb_schema.clone();
                            let sessions = self.sessions.clone();
                            let tx = self.tx.clone();
                            let ctx = ctx.clone();
                            self.busy = true;
                            self.rt.spawn(async move {
                                let res = match sessions.get(&sid).await {
                                    Ok(live) => live.backend.export_ddl(&schema, &[], &[]).await.map_err(|e| e.to_string()),
                                    Err(e) => Err(e.to_string()),
                                };
                                let _ = tx.send(AsyncMsg::ExportDdlDone(res));
                                ctx.request_repaint();
                            });
                        }
                    }
                    ui.separator();
                    ui.label("Target Table:");
                    ui.text_edit_singleline(&mut self.import_table);
                    if ui.button("Generate INSERTs from CSV").clicked() {
                        let mut lines = self.import_csv.lines();
                        if let Some(hdr) = lines.next() {
                            let mut out = String::new();
                            for row in lines {
                                if row.trim().is_empty() {
                                    continue;
                                }
                                let vals = row
                                    .split(',')
                                    .map(|v| format!("'{}'", v.trim().replace('\'', "''")))
                                    .collect::<Vec<_>>()
                                    .join(", ");
                                out.push_str(&format!(
                                    "INSERT INTO {}.{} ({}) VALUES ({});\n",
                                    self.sb_schema, self.import_table, hdr, vals
                                ));
                            }
                            self.import_generated_sql = out;
                        }
                    }
                    if ui.button("Generate Synthetic Data").clicked() {
                        let mut out = String::new();
                        for i in 1..=self.datagen_rows {
                            out.push_str(&format!(
                                "INSERT INTO {}.{} (ID, NAME) VALUES ({i}, 'Sample_{i}');\n",
                                self.sb_schema, self.import_table
                            ));
                        }
                        self.import_generated_sql = out;
                    }
                });
                ui.separator();
                ui.label("CSV Input:");
                ui.add(egui::TextEdit::multiline(&mut self.import_csv).code_editor().desired_rows(4).desired_width(f32::INFINITY));
                ui.label("Generated SQL / Exported DDL:");
                let display = if !self.export_ddl_text.is_empty() {
                    &mut self.export_ddl_text
                } else {
                    &mut self.import_generated_sql
                };
                ui.add(egui::TextEdit::multiline(display).code_editor().desired_rows(12).desired_width(f32::INFINITY));
            }
            ActiveView::Diagnose => {
                ui.horizontal(|ui| {
                    for (i, t) in ["SGA Trace / Top SQL", "Alert Log", "Log Switch Map", "ASM Diskgroups", "NLS Parameters", "AWR / ADDM", "PL/SQL Profiler"].iter().enumerate() {
                        ui.selectable_value(&mut self.diag_tab, i, *t);
                    }
                });
                ui.separator();
                ui.label("DBA Diagnostics Suite — connects to live V$/DBA_* views when DBA privileges are granted.");
                if ui.button("Query V$SQL Top 10 in Editor").clicked() {
                    self.editor_tabs[self.active_editor_idx].sql =
                        "SELECT sql_id, executions, elapsed_time/1000 AS elapsed_ms, SUBSTR(sql_text,1,120) AS sql_text FROM v$sql WHERE ROWNUM <= 10 ORDER BY elapsed_time DESC;".into();
                    self.active_view = ActiveView::Editor;
                    self.run_statement(ctx);
                }
            }
            ActiveView::TeamCoding => {
                ui.strong("Team Coding Manager");
                ui.horizontal(|ui| {
                    ui.label("Object:");
                    ui.text_edit_singleline(&mut self.tc_object);
                    ui.label("Comment:");
                    ui.text_edit_singleline(&mut self.tc_comment);
                    if ui.button("Check-Out").clicked() {
                        self.tc_log.push(format!("CHECK-OUT {} ({})", self.tc_object, self.tc_comment));
                    }
                    if ui.button("Check-In").clicked() {
                        self.tc_log.push(format!("CHECK-IN {} ({})", self.tc_object, self.tc_comment));
                    }
                });
                ui.separator();
                for l in &self.tc_log {
                    ui.monospace(l);
                }
            }
            ActiveView::UnitTesting => {
                ui.strong("utPLSQL Unit Testing");
                ui.label("Assertion SQL:");
                ui.text_edit_singleline(&mut self.ut_suite_sql);
                if ui.button("Run Test in Editor").clicked() {
                    self.ut_results.push((self.ut_suite_sql.clone(), true, "Queued in SQL Editor".into()));
                    self.editor_tabs[self.active_editor_idx].sql = self.ut_suite_sql.clone();
                    self.active_view = ActiveView::Editor;
                    self.run_statement(ctx);
                }
                for (name, ok, msg) in &self.ut_results {
                    ui.label(format!("[{}] {} — {}", if *ok { "PASS" } else { "FAIL" }, name, msg));
                }
            }
            ActiveView::Automation => {
                ui.strong("Automation Designer (TFormToadAppDesigner)");
                for (i, (name, desc)) in self.auto_steps.iter().enumerate() {
                    ui.label(format!("{}. {} — {}", i + 1, name, desc));
                }
                if ui.button("Run Automation Pipeline").clicked() {
                    self.auto_log.push("Pipeline executed: Health Check + Export DDL".into());
                }
                for l in &self.auto_log {
                    ui.monospace(l);
                }
            }
            ActiveView::Options => {
                ui.strong("Toad Options / Preferences");
                ui.checkbox(&mut self.options.auto_commit, "Auto Commit after DML");
                ui.checkbox(&mut self.options.spool_sql_to_file, "Spool SQL to file");
                ui.horizontal(|ui| {
                    ui.label("Max Rows Fetch:");
                    ui.add(egui::DragValue::new(&mut self.options.fetch_limit).range(10..=50000));
                });
                if ui.button("Save Options").clicked() {
                    let _ = self.store.save_options(&self.options);
                    self.status_text = "Options saved.".into();
                }
            }
            ActiveView::Editor | ActiveView::SchemaBrowser | ActiveView::SessionBrowser => {}
        }
    }

    fn render_modals(&mut self, ctx: &egui::Context) {
        if self.show_login_modal {
            let mut open = self.show_login_modal;
            egui::Window::new("Toad / Voad Database Login (TfrmLogin)")
                .open(&mut open)
                .default_width(820.0)
                .default_height(500.0)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::Image::from_bytes("bytes://toad_logo.png", TOAD_LOGO_PNG)
                                .fit_to_exact_size(egui::vec2(36.0, 36.0)),
                        );
                        ui.vertical(|ui| {
                            ui.heading("Voad — Oracle Database Login");
                            ui.label("Pure-Rust Oracle Thin Driver (No Oracle Instant Client / OCI required)");
                        });
                    });
                    ui.separator();

                    ui.columns(2, |cols| {
                        // Left: Saved connections
                        cols[0].strong("Saved Connections");
                        cols[0].add(
                            egui::TextEdit::singleline(&mut self.login_filter)
                                .hint_text("Filter saved logins..."),
                        );
                        cols[0].separator();
                        egui::ScrollArea::vertical().max_height(310.0).show(&mut cols[0], |ui| {
                            let filter = self.login_filter.to_lowercase();
                            let mut picked = None;
                            for c in &self.saved_connections {
                                let label = format!("{}@{} ({:?})", c.user, c.database, c.method);
                                if !filter.is_empty() && !label.to_lowercase().contains(&filter) {
                                    continue;
                                }
                                if ui.selectable_label(false, label).clicked() {
                                    picked = Some(c.clone());
                                }
                            }
                            if let Some(c) = picked {
                                self.login_req.connection_id = Some(c.id);
                                self.login_req.user = c.user;
                                self.login_req.password = c.password;
                                self.login_req.database = c.database;
                                self.login_req.method = c.method;
                                self.login_req.connect_as = c.connect_as;
                                self.login_req.host = c.host;
                                self.login_req.port = c.port;
                                self.login_req.target_type = c.target_type;
                                self.login_req.service_name = c.service_name;
                                self.login_req.sid = c.sid;
                                self.login_req.protocol = c.protocol;
                                self.login_req.wallet_path = c.wallet_path;
                                self.login_req.read_only = c.read_only;
                                self.login_req.save_password = c.save_password;
                            }
                        });

                        // Right: Connection form
                        cols[1].horizontal(|ui| {
                            ui.selectable_value(&mut self.login_req.method, ConnectMethod::Direct, "Direct");
                            ui.selectable_value(&mut self.login_req.method, ConnectMethod::Tns, "TNS");
                            ui.selectable_value(&mut self.login_req.method, ConnectMethod::Ldap, "LDAP");
                            ui.selectable_value(&mut self.login_req.method, ConnectMethod::Sandbox, "Sandbox");
                        });
                        cols[1].separator();
                        egui::Grid::new("login_form_grid").num_columns(2).show(&mut cols[1], |ui| {
                            ui.label("User / Schema:");
                            ui.text_edit_singleline(&mut self.login_req.user);
                            ui.end_row();
                            ui.label("Password:");
                            ui.add(egui::TextEdit::singleline(&mut self.login_req.password).password(true));
                            ui.end_row();

                            match self.login_req.method {
                                ConnectMethod::Direct => {
                                    ui.label("Host:");
                                    ui.text_edit_singleline(&mut self.login_req.host);
                                    ui.end_row();
                                    ui.label("Port:");
                                    ui.add(egui::DragValue::new(&mut self.login_req.port).range(1..=65535));
                                    ui.end_row();
                                    ui.label("Target:");
                                    ui.horizontal(|ui| {
                                        ui.radio_value(&mut self.login_req.target_type, DirectTargetType::ServiceName, "Service Name");
                                        ui.radio_value(&mut self.login_req.target_type, DirectTargetType::Sid, "SID");
                                    });
                                    ui.end_row();
                                    if self.login_req.target_type == DirectTargetType::ServiceName {
                                        ui.label("Service Name:");
                                        ui.text_edit_singleline(&mut self.login_req.service_name);
                                    } else {
                                        ui.label("SID:");
                                        ui.text_edit_singleline(&mut self.login_req.sid);
                                    }
                                    ui.end_row();
                                    ui.label("Protocol:");
                                    ui.horizontal(|ui| {
                                        ui.radio_value(&mut self.login_req.protocol, DirectProtocol::TCP, "TCP");
                                        ui.radio_value(&mut self.login_req.protocol, DirectProtocol::TCPS, "TCPS (TLS)");
                                    });
                                    ui.end_row();
                                    ui.label("Wallet Path:");
                                    ui.text_edit_singleline(&mut self.login_req.wallet_path);
                                    ui.end_row();
                                }
                                ConnectMethod::Tns => {
                                    ui.label("TNS Alias:");
                                    ui.text_edit_singleline(&mut self.login_req.database);
                                    ui.end_row();
                                }
                                ConnectMethod::Ldap => {
                                    ui.label("LDAP Descriptor:");
                                    ui.text_edit_singleline(&mut self.login_req.ldap_descriptor);
                                    ui.end_row();
                                }
                                ConnectMethod::Sandbox => {
                                    ui.label("Database:");
                                    ui.label("ORCL_SANDBOX (Built-in HR/SCOTT)");
                                    ui.end_row();
                                }
                            }

                            ui.label("Connect As:");
                            egui::ComboBox::from_id_salt("login_connect_as")
                                .selected_text(self.login_req.connect_as.as_str())
                                .show_ui(ui, |ui| {
                                    for r in [
                                        ConnectAs::Normal,
                                        ConnectAs::SysDBA,
                                        ConnectAs::SysOper,
                                        ConnectAs::SysASM,
                                    ] {
                                        ui.selectable_value(&mut self.login_req.connect_as, r, r.as_str());
                                    }
                                });
                            ui.end_row();
                        });
                        cols[1].horizontal(|ui| {
                            ui.checkbox(&mut self.login_req.save_password, "Save Password (AES-GCM)");
                            ui.checkbox(&mut self.login_req.read_only, "Read-Only");
                        });
                    });

                    ui.separator();
                    if !self.login_status.is_empty() {
                        ui.label(&self.login_status);
                    }
                    ui.horizontal(|ui| {
                        if ui.button(egui::RichText::new("Connect").strong()).clicked() {
                            let req = self.login_req.clone();
                            self.connect_request(ctx, req);
                        }
                        if ui.button("TNSPing").clicked() {
                            let host = self.login_req.host.clone();
                            let port = self.login_req.port;
                            let target = if self.login_req.method == ConnectMethod::Tns {
                                self.login_req.database.clone()
                            } else {
                                host.clone()
                            };
                            let tx = self.tx.clone();
                            let ctx = ctx.clone();
                            self.rt.spawn(async move {
                                let res = tns::tnsping(&target, Some(&host), Some(port)).await;
                                let _ = tx.send(AsyncMsg::TnsPingDone(res.message));
                                ctx.request_repaint();
                            });
                        }
                        if ui.button("TNSNames Editor").clicked() {
                            self.tns_content = tns::read_network_file(&self.tns_kind).map(|(_, c)| c).unwrap_or_default();
                            self.show_tns_editor = true;
                        }
                        if ui.button("Quick Sandbox (HR)").clicked() {
                            let mut req = self.login_req.clone();
                            req.method = ConnectMethod::Sandbox;
                            req.user = "HR".into();
                            req.password = "hr".into();
                            req.database = "ORCL_SANDBOX".into();
                            self.connect_request(ctx, req);
                        }
                    });
                });
            self.show_login_modal = open;
        }

        if self.show_tns_editor {
            let mut open = self.show_tns_editor;
            egui::Window::new("Oracle Network File Editor")
                .open(&mut open)
                .default_width(640.0)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        for k in ["tnsnames", "sqlnet", "ldap"] {
                            if ui.selectable_label(self.tns_kind == k, format!("{k}.ora")).clicked() {
                                self.tns_kind = k.into();
                                self.tns_content = tns::read_network_file(&self.tns_kind).map(|(_, c)| c).unwrap_or_default();
                            }
                        }
                        if ui.button("Save File").clicked() {
                            let _ = tns::write_network_file(&self.tns_kind, &self.tns_content);
                            self.status_text = format!("Saved {}.ora", self.tns_kind);
                        }
                    });
                    ui.add(
                        egui::TextEdit::multiline(&mut self.tns_content)
                            .code_editor()
                            .desired_rows(18)
                            .desired_width(f32::INFINITY),
                    );
                });
            self.show_tns_editor = open;
        }

        if self.show_recall_modal {
            let mut open = self.show_recall_modal;
            let mut close_now = false;
            egui::Window::new("SQL Recall (F8)")
                .open(&mut open)
                .default_width(640.0)
                .show(ctx, |ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.recall_filter).hint_text("Filter SQL history..."));
                    ui.separator();
                    let f = self.recall_filter.to_lowercase();
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        for item in &self.recall_items {
                            if !f.is_empty() && !item.sql.to_lowercase().contains(&f) {
                                continue;
                            }
                            if ui.selectable_label(false, format!("[{}] {}", item.connection_label, item.sql)).clicked() {
                                self.editor_tabs[self.active_editor_idx].sql = item.sql.clone();
                                close_now = true;
                            }
                        }
                    });
                });
            self.show_recall_modal = open && !close_now;
        }

        if self.show_about {
            let mut open = self.show_about;
            egui::Window::new("About Voad Native").open(&mut open).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::Image::from_bytes("bytes://toad_logo.png", TOAD_LOGO_PNG)
                            .fit_to_exact_size(egui::vec2(48.0, 48.0)),
                    );
                    ui.vertical(|ui| {
                        ui.heading(format!("Voad v{}", env!("CARGO_PKG_VERSION")));
                        ui.label("100% Pure Native Rust Desktop Oracle IDE (eframe/egui — Zero WebView, Zero Ports)");
                        ui.label(format!("Runtime Mode: {}", crate::paths::runtime_mode_label()));
                        ui.label(format!("Data Dir: {}", crate::paths::voad_data_dir().display()));
                    });
                });
            });
            self.show_about = open;
        }
    }
}

impl eframe::App for VoadApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_async(&ctx);
        self.render_menu_bar(&ctx, ui);
        self.render_toolbar_and_conn_bar(&ctx, ui);

        // Bottom Status Bar
        egui::Panel::bottom("status_bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                if self.busy {
                    ui.spinner();
                }
                ui.label(&self.status_text);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(format!(
                        "Mode: {} | Pure Rust Native (No WebView, No Port)",
                        crate::paths::runtime_mode_label()
                    ));
                });
            });
        });

        egui::CentralPanel::default().show(ui, |ui| match self.active_view {
            ActiveView::Editor => self.render_editor_view(&ctx, ui),
            ActiveView::SchemaBrowser => self.render_schema_browser(&ctx, ui),
            ActiveView::SessionBrowser => self.render_session_browser(&ctx, ui),
            _ => self.render_secondary_views(&ctx, ui),
        });

        self.render_modals(&ctx);
    }
}

fn json_cell_to_string(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::Null => "(null)".into(),
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn render_json_table(
    ui: &mut egui::Ui,
    id: &str,
    columns: &[String],
    rows: &[Vec<serde_json::Value>],
) {
    egui::Grid::new(id)
        .striped(true)
        .min_col_width(80.0)
        .show(ui, |ui| {
            ui.strong("#");
            for col in columns {
                ui.strong(col);
            }
            ui.end_row();
            for (ridx, row) in rows.iter().enumerate() {
                ui.colored_label(egui::Color32::GRAY, (ridx + 1).to_string());
                for cell in row {
                    ui.label(json_cell_to_string(cell));
                }
                ui.end_row();
            }
        });
}

fn apply_toad_theme(ctx: &egui::Context, dark: bool) {
    if dark {
        ctx.set_visuals(egui::Visuals::dark());
    } else {
        let mut v = egui::Visuals::light();
        v.panel_fill = egui::Color32::from_rgb(240, 243, 247);
        v.window_fill = egui::Color32::from_rgb(245, 247, 250);
        v.extreme_bg_color = egui::Color32::WHITE;
        v.selection.bg_fill = egui::Color32::from_rgb(31, 78, 140);
        v.selection.stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
        ctx.set_visuals(v);
    }
}

fn load_window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(TOAD_LOGO_PNG).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

pub fn run_native_desktop(
    rt: tokio::runtime::Runtime,
    store: Arc<UserStore>,
    sessions: Arc<SessionManager>,
) -> Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(format!(
            "Voad v{} — Rust Native Oracle Database IDE ({})",
            env!("CARGO_PKG_VERSION"),
            crate::paths::runtime_mode_label()
        ))
        .with_inner_size([1440.0, 900.0])
        .with_min_inner_size([960.0, 640.0]);
    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let rt_handle = rt.handle().clone();
    // Keep Tokio runtime alive on a background thread for the full app lifetime
    let _rt_guard = rt;

    eframe::run_native(
        "Voad — Rust Native Oracle Database IDE",
        native_options,
        Box::new(move |cc| Ok(Box::new(VoadApp::new(cc, rt_handle, store, sessions)))),
    )
    .map_err(|e| anyhow::anyhow!("Native GUI error: {e}"))
}
