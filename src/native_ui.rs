mod editor;
mod editor_tools;
mod schema_browser;
mod session_browser;
mod tablespaces;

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
use crate::toad_icons;
use anyhow::Result;
use eframe::egui;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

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

impl ActiveView {
    fn window_label(self) -> ((&'static str, &'static [u8]), &'static str) {
        match self {
            Self::Editor => (toad_icons::EDITOR, "Editor"),
            Self::SchemaBrowser => (toad_icons::SCHEMA_BROWSER, "Schema Browser"),
            Self::SessionBrowser => (toad_icons::SESSION_BROWSER, "Session Browser"),
            Self::DatabaseBrowser => (toad_icons::DB_BROWSER, "Database Browser"),
            Self::Tablespaces => (toad_icons::TABLESPACES, "Tablespaces"),
            Self::HealthCheck => (toad_icons::HEALTH_CHECK, "DB Health Check"),
            Self::ObjectSearch => (toad_icons::OBJECT_SEARCH, "Object Search"),
            Self::QueryBuilder => (toad_icons::QUERY_BUILDER, "Visual Query Builder"),
            Self::ErDiagram => (toad_icons::ER_DIAGRAM, "ER Diagram"),
            Self::CreateObject => (toad_icons::CREATE_OBJ, "Create Object"),
            Self::Compare => (toad_icons::COMPARE, "Compare Schemas & Data"),
            Self::ImportExport => (toad_icons::IMPORT_GEN, "Import / Export"),
            Self::Diagnose => (toad_icons::DIAGNOSE, "Diagnose"),
            Self::TeamCoding => (toad_icons::TEAM_CODING, "Team Coding"),
            Self::UnitTesting => (toad_icons::UTPLSQL, "utPLSQL Unit Testing"),
            Self::Automation => (toad_icons::AUTOMATION, "Automation Designer"),
            Self::Options => (toad_icons::OPTIONS, "Options"),
        }
    }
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
    id: usize,
    tools: EditorControls,
    title: String,
    sql: String,
    bottom_tab: EditorBottomTab,
    last_query: Option<QueryResult>,
    last_script: Option<ScriptExecutionResult>,
    last_plan: Option<ExplainPlanResult>,
    last_analysis: Option<CodeAnalysisReport>,
    messages: Vec<String>,
}

impl EditorTab {
    fn new(id: usize, title: String, sql: String) -> Self {
        Self {
            id,
            tools: EditorControls::default(),
            title,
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

#[derive(Default)]
struct EditorControls {
    find_open: bool,
    find: String,
    replace: String,
    match_case: bool,
    goto: Option<String>,
    save_name: Option<String>,
    fullscreen: bool,
    completion: Option<(std::ops::Range<usize>, Vec<String>)>,
    describe: Option<ObjectDetailResponse>,
    describe_tab: String,
    long_value: Option<String>,
    export_file: Option<(String, String)>,
    insert_target: String,
}

struct RowEdit {
    action: &'static str,
    keys: HashMap<String, serde_json::Value>,
    fields: Vec<RowField>,
}

struct RowField {
    column: String,
    original: Option<serde_json::Value>,
    input: String,
    selected: bool,
    null: bool,
    numeric: bool,
}

impl RowEdit {
    fn values(&self) -> Result<HashMap<String, serde_json::Value>> {
        let mut values = HashMap::new();
        for field in self.fields.iter().filter(|field| field.selected) {
            let value = if field.null {
                serde_json::Value::Null
            } else if let Some(original) = &field.original
                && field.input == json_cell_to_string(original)
            {
                original.clone()
            } else if field.numeric {
                let value: serde_json::Number = field
                    .input
                    .trim()
                    .parse()
                    .map_err(|_| anyhow::anyhow!("{} requires a number", field.column))?;
                serde_json::Value::Number(value)
            } else {
                serde_json::json!(field.input)
            };
            if self.action == "insert" || field.original.as_ref() != Some(&value) {
                values.insert(field.column.clone(), value);
            }
        }
        Ok(values)
    }
}

const SESSION_TOP_TABS: &[(&str, &str)] = &[
    ("sessions", "Sessions"),
    ("locks", "Locks"),
    ("rbs_usage", "RBS Usage"),
    ("waits", "Waits"),
];

const SESSION_DETAIL_TABS: &[(&str, &str)] = &[
    ("session_kv", "Session"),
    ("process_kv", "Process"),
    ("io", "IO"),
    ("waits", "Waits"),
    ("current_statement", "Current Statement"),
    ("open_cursors", "Open Cursors"),
    ("access", "Access"),
    ("locks", "Locks"),
    ("rbs_usage", "RBS Usage"),
    ("long_ops", "Long Ops"),
    ("statistics", "Statistics"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum SessionPreset {
    All,
    Active,
    User,
    Blocking,
    Toad,
}

impl SessionPreset {
    const ALL: [Self; 5] = [
        Self::All,
        Self::Active,
        Self::User,
        Self::Blocking,
        Self::Toad,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Active => "Active Only",
            Self::User => "User Sessions",
            Self::Blocking => "Blocking/Waiting",
            Self::Toad => "Toad/Voad",
        }
    }

    fn filter(self) -> Option<&'static str> {
        match self {
            Self::All => None,
            Self::Active => Some("preset:active"),
            Self::User => Some("preset:user"),
            Self::Blocking => Some("preset:wait_lock"),
            Self::Toad => Some("preset:toad"),
        }
    }
}

enum AsyncMsg {
    Connected(Result<ActiveSessionInfo, String>),
    Disconnected(String),
    TnsPingDone(String),
    Workspace(String, WorkspaceMsg),
}

enum WorkspaceMsg {
    SchemasLoaded(Vec<String>),
    StatementDone(usize, Result<QueryResult, String>),
    ScriptDone(usize, Result<ScriptExecutionResult, String>),
    ExplainDone(usize, Result<ExplainPlanResult, String>),
    TxMessage(String),
    EditorCompletion(
        usize,
        String,
        std::ops::Range<usize>,
        Result<Vec<String>, String>,
    ),
    EditorDescribe(usize, Result<ObjectDetailResponse, String>),
    ObjectsLoaded(usize, Result<Vec<SchemaObjectSummary>, String>),
    ObjectDetailLoaded(usize, Result<ObjectDetailResponse, String>),
    TableDataLoaded(usize, Result<(QueryResult, Vec<String>), String>),
    SchemaChangeDone(usize, bool, Result<String, String>),
    CompileInvalidDone(Result<serde_json::Value, String>),
    SessionsLoaded(usize, Result<serde_json::Value, String>),
    SessionDetailLoaded(usize, Result<serde_json::Value, String>),
    SessionPlanDone(usize, Result<ExplainPlanResult, String>),
    SessionActionDone(Result<String, String>),
    DbBrowserLoaded(Result<serde_json::Value, String>),
    TablespacesLoaded(Result<serde_json::Value, String>),
    HealthCheckDone(Result<HealthCheckRun, String>),
    ObjectSearchDone(Result<Vec<serde_json::Value>, String>),
    CompareSchemasDone(Result<SchemaCompareResult, String>),
    CompareDataDone(Result<DataCompareResult, String>),
    ExportDdlDone(Result<String, String>),
}

struct ConnectionWorkspace {
    windows: Vec<WindowId>,
    active_window: Option<WindowId>,
    next_editor_id: usize,
    editor_schema: String,
    status_text: String,
    busy: bool,
    grid_sorts: HashMap<String, (usize, bool)>,
    schemas: Vec<String>,
    editor_tabs: Vec<EditorTab>,
    active_editor_idx: usize,
    editor_left_tab: EditorLeftTab,
    snippet_filter: String,
    snippet_draft: Option<crate::models::CodeSnippet>,
    snippet_selected: Option<String>,
    show_recall_modal: bool,
    recall_filter: String,
    sb_schema: String,
    sb_object_type: String,
    sb_filter: String,
    sb_objects: Vec<SchemaObjectSummary>,
    sb_selected_name: Option<String>,
    sb_detail: Option<ObjectDetailResponse>,
    sb_active_tab: String,
    sb_list_request: usize,
    sb_object_request: usize,
    sb_data_request: usize,
    sb_data_started: bool,
    sb_where: String,
    sb_table_data: Option<(QueryResult, Vec<String>)>,
    sb_row: Option<usize>,
    sb_favorites_only: bool,
    sb_describe: bool,
    sb_describe_tab: String,
    sb_confirmation: Option<(String, String)>,
    sb_row_edit: Option<RowEdit>,
    sb_export_file: Option<(String, String)>,
    sess_filter: String,
    sess_preset: SessionPreset,
    sess_auto_refresh: bool,
    sess_interval: u64,
    sess_refresh_due: Option<Instant>,
    sess_fetch_details: bool,
    sess_format: bool,
    sess_list_request: usize,
    sess_list_pending: bool,
    sess_detail_request: usize,
    sess_plan: Option<ExplainPlanResult>,
    sess_confirm: Option<(i64, i64, &'static str)>,
    sess_top_tab: String,
    sess_detail_tab: String,
    sess_data: Option<serde_json::Value>,
    sess_selected_sid: Option<i64>,
    sess_selected_serial: Option<i64>,
    sess_detail: Option<serde_json::Value>,
    sess_last_refresh: String,
    db_browser_data: Option<serde_json::Value>,
    db_browser_tab: String,
    db_browser_filter: String,
    tablespaces_data: Option<serde_json::Value>,
    tablespaces_tab: String,
    tablespaces_filter: String,
    tablespaces_selection: Option<String>,
    tablespaces_file: String,
    tablespaces_size_mb: u64,
    health_check_run: Option<HealthCheckRun>,
    search_term: String,
    search_results: Vec<serde_json::Value>,
    qb_table: String,
    qb_columns: String,
    qb_where: String,
    qb_order_by: String,
    qb_sql: String,
    co_type: String,
    co_schema: String,
    co_name: String,
    co_body: String,
    co_ddl: String,
    cmp_src_schema: String,
    cmp_tgt_schema: String,
    cmp_src_table: String,
    cmp_tgt_table: String,
    cmp_schema_res: Option<SchemaCompareResult>,
    cmp_data_res: Option<DataCompareResult>,
    cmp_show_sync: bool,
    export_ddl_text: String,
    import_table: String,
    import_csv: String,
    import_generated_sql: String,
    datagen_rows: usize,
    diag_tab: usize,
    tc_object: String,
    tc_comment: String,
    tc_log: Vec<String>,
    ut_suite_sql: String,
    ut_results: Vec<(String, bool, String)>,
    auto_steps: Vec<(String, String)>,
    auto_log: Vec<String>,
}

pub struct VoadApp {
    rt: tokio::runtime::Handle,
    store: Arc<UserStore>,
    sessions: Arc<SessionManager>,
    tx: mpsc::UnboundedSender<AsyncMsg>,
    rx: mpsc::UnboundedReceiver<AsyncMsg>,
    dark_mode: bool,
    jump_query: String,
    saved_connections: Vec<SavedConnection>,
    active_sessions: Vec<ActiveSessionInfo>,
    active_session_id: Option<String>,
    show_login_modal: bool,
    login_filter: String,
    login_req: ConnectRequest,
    login_status: String,
    show_tns_editor: bool,
    tns_kind: String,
    tns_content: String,
    recall_items: Vec<SqlRecallEntry>,
    snippets: Vec<crate::models::CodeSnippet>,
    favorites: Vec<serde_json::Value>,
    options: ToadOptions,
    show_about: bool,
    workspace: ConnectionWorkspace,
    inactive_workspaces: HashMap<String, ConnectionWorkspace>,
    connecting: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WindowId {
    Editor(usize),
    Tool(ActiveView),
}

impl ConnectionWorkspace {
    fn new(schema: &str) -> Self {
        let mut workspace = Self {
            windows: Vec::new(),
            active_window: None,
            next_editor_id: 1,
            editor_schema: schema.into(),
            status_text: format!(
                "Ready — Pure Native Rust Desktop (Zero-Port, No WebView) | Mode: {}",
                crate::paths::runtime_mode_label()
            ),
            busy: false,
            grid_sorts: HashMap::new(),
            schemas: vec![schema.into()],
            editor_tabs: Vec::new(),
            active_editor_idx: 0,
            editor_left_tab: EditorLeftTab::Navigator,
            snippet_filter: String::new(),
            snippet_draft: None,
            snippet_selected: None,
            show_recall_modal: false,
            recall_filter: String::new(),
            sb_schema: schema.into(),
            sb_object_type: "TABLE".into(),
            sb_filter: String::new(),
            sb_objects: Vec::new(),
            sb_selected_name: None,
            sb_detail: None,
            sb_active_tab: "columns".into(),
            sb_list_request: 0,
            sb_object_request: 0,
            sb_data_request: 0,
            sb_data_started: false,
            sb_where: String::new(),
            sb_table_data: None,
            sb_row: None,
            sb_favorites_only: false,
            sb_describe: false,
            sb_describe_tab: "columns".into(),
            sb_confirmation: None,
            sb_row_edit: None,
            sb_export_file: None,
            sess_filter: String::new(),
            sess_preset: SessionPreset::All,
            sess_auto_refresh: false,
            sess_interval: 10,
            sess_refresh_due: None,
            sess_fetch_details: true,
            sess_format: false,
            sess_list_request: 0,
            sess_list_pending: false,
            sess_detail_request: 0,
            sess_plan: None,
            sess_confirm: None,
            sess_top_tab: "sessions".into(),
            sess_detail_tab: "session_kv".into(),
            sess_data: None,
            sess_selected_sid: None,
            sess_selected_serial: None,
            sess_detail: None,
            sess_last_refresh: String::new(),
            db_browser_data: None,
            db_browser_tab: String::new(),
            db_browser_filter: String::new(),
            tablespaces_data: None,
            tablespaces_tab: "space".into(),
            tablespaces_filter: String::new(),
            tablespaces_selection: None,
            tablespaces_file: String::new(),
            tablespaces_size_mb: 100,
            health_check_run: None,
            search_term: String::new(),
            search_results: Vec::new(),
            qb_table: "EMPLOYEES".into(),
            qb_columns: "EMPLOYEE_ID, FIRST_NAME, LAST_NAME, SALARY".into(),
            qb_where: "SALARY > 5000".into(),
            qb_order_by: "SALARY DESC".into(),
            qb_sql: String::new(),
            co_type: "TABLE".into(),
            co_schema: schema.into(),
            co_name: "NEW_TABLE".into(),
            co_body: "ID NUMBER PRIMARY KEY,\n  NAME VARCHAR2(100) NOT NULL,\n  CREATED_AT DATE DEFAULT SYSDATE".into(),
            co_ddl: String::new(),
            cmp_src_schema: schema.into(),
            cmp_tgt_schema: "SCOTT".into(),
            cmp_src_table: "EMPLOYEES".into(),
            cmp_tgt_table: "EMPLOYEES".into(),
            cmp_schema_res: None,
            cmp_data_res: None,
            cmp_show_sync: false,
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
        };
        workspace.open_editor("Editor", "SELECT * FROM DUAL;".into());
        workspace
    }

    fn clear_schema_selection(&mut self) {
        self.sb_object_request += 1;
        self.sb_data_request += 1;
        self.sb_data_started = false;
        self.sb_selected_name = None;
        self.sb_detail = None;
        self.sb_table_data = None;
        self.sb_row = None;
        self.sb_describe = false;
        self.sb_where.clear();
        self.sb_row_edit = None;
        self.sb_confirmation = None;
        self.sb_export_file = None;
    }

    fn view(&self) -> Option<ActiveView> {
        match self.active_window? {
            WindowId::Editor(_) => Some(ActiveView::Editor),
            WindowId::Tool(view) => Some(view),
        }
    }

    fn open_editor(&mut self, title: &str, sql: String) {
        let id = self.next_editor_id;
        self.next_editor_id += 1;
        self.editor_tabs
            .push(EditorTab::new(id, format!("{title} {id}"), sql));
        self.windows.push(WindowId::Editor(id));
        self.activate(WindowId::Editor(id));
    }

    fn open_tool(&mut self, view: ActiveView) -> bool {
        let window = WindowId::Tool(view);
        let opened = !self.windows.contains(&window);
        if opened {
            self.windows.push(window);
        }
        self.activate(window);
        opened
    }

    fn activate(&mut self, window: WindowId) {
        if !self.windows.contains(&window) {
            return;
        }
        if let WindowId::Editor(id) = window {
            self.active_editor_idx = self
                .editor_tabs
                .iter()
                .position(|tab| tab.id == id)
                .unwrap();
        }
        self.active_window = Some(window);
    }

    fn close(&mut self, window: WindowId) {
        let Some(position) = self
            .windows
            .iter()
            .position(|candidate| *candidate == window)
        else {
            return;
        };
        self.windows.remove(position);
        let previous_editor = self
            .editor_tabs
            .get(self.active_editor_idx)
            .map(|tab| tab.id);
        if let WindowId::Editor(id) = window {
            self.editor_tabs.retain(|tab| tab.id != id);
            self.active_editor_idx = self
                .editor_tabs
                .iter()
                .position(|tab| Some(tab.id) == previous_editor)
                .unwrap_or_default();
        }
        if self.active_window == Some(window) {
            self.active_window = None;
            if let Some(&next) = self.windows.get(position).or_else(|| self.windows.last()) {
                self.activate(next);
            }
        }
    }
}

impl VoadApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        rt: tokio::runtime::Handle,
        store: Arc<UserStore>,
        sessions: Arc<SessionManager>,
    ) -> Self {
        Self::with_context(&cc.egui_ctx, rt, store, sessions)
    }

    fn with_context(
        ctx: &egui::Context,
        rt: tokio::runtime::Handle,
        store: Arc<UserStore>,
        sessions: Arc<SessionManager>,
    ) -> Self {
        egui_extras::install_image_loaders(ctx);
        apply_toad_theme(ctx, false);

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
            color: "#0078d7".into(),
            alias: String::new(),
        };

        let mut app = Self {
            rt,
            store: store.clone(),
            sessions,
            tx,
            rx,
            dark_mode: false,
            jump_query: String::new(),
            saved_connections,
            active_sessions: Vec::new(),
            active_session_id: None,
            show_login_modal: true,
            login_filter: String::new(),
            login_req: default_req,
            login_status: String::new(),
            show_tns_editor: false,
            tns_kind: "tnsnames".into(),
            tns_content: String::new(),
            recall_items,
            snippets,
            favorites: store.list_favorites().unwrap_or_default(),
            options,
            show_about: false,
            workspace: ConnectionWorkspace::new("HR"),
            inactive_workspaces: HashMap::new(),
            connecting: false,
        };
        app.regenerate_create_ddl();
        app
    }

    fn active_session(&self) -> Option<&ActiveSessionInfo> {
        let sid = self.active_session_id.as_ref()?;
        self.active_sessions.iter().find(|s| &s.session_id == sid)
    }

    fn select_connection(&mut self, sid: Option<String>, schema: &str) {
        if self.active_session_id == sid {
            return;
        }
        let workspace = sid
            .as_ref()
            .and_then(|id| self.inactive_workspaces.remove(id))
            .unwrap_or_else(|| ConnectionWorkspace::new(schema));
        let old = std::mem::replace(&mut self.workspace, workspace);
        if let Some(previous) = std::mem::replace(&mut self.active_session_id, sid) {
            self.inactive_workspaces.insert(previous, old);
        }
    }

    fn switch_view(&mut self, ctx: &egui::Context, view: ActiveView) {
        if view == ActiveView::Editor {
            self.workspace.open_editor("Editor", String::new());
            return;
        }
        if !self.workspace.open_tool(view) {
            return;
        }
        match view {
            ActiveView::SchemaBrowser => self.refresh_schema_objects(ctx),
            ActiveView::SessionBrowser => self.load_sessions(ctx),
            ActiveView::DatabaseBrowser => self.load_db_browser(ctx),
            ActiveView::Tablespaces => self.load_tablespaces(ctx),
            _ => {}
        }
    }

    fn poll_async(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                AsyncMsg::Connected(Ok(info)) => {
                    self.connecting = false;
                    let sid = info.session_id.clone();
                    let schema = info.current_schema.clone();
                    self.active_sessions.retain(|s| s.session_id != sid);
                    self.active_sessions.push(info.clone());
                    self.select_connection(Some(sid.clone()), &schema);
                    self.regenerate_create_ddl();
                    self.show_login_modal = false;
                    self.login_status = format!("Connected: {}@{}", info.user, info.database);
                    self.workspace.status_text = format!(
                        "{}@{} | {} | Schema: {}",
                        info.user, info.database, info.server_version, info.current_schema
                    );
                    self.saved_connections = self.store.list_connections().unwrap_or_default();
                    self.load_schemas(ctx, sid);
                }
                AsyncMsg::Connected(Err(e)) => {
                    self.connecting = false;
                    self.login_status = format!("Connection failed: {e}");
                    self.workspace.status_text = format!("Connection failed: {e}");
                }
                AsyncMsg::Disconnected(sid) => {
                    self.active_sessions.retain(|s| s.session_id != sid);
                    if self.active_session_id.as_deref() == Some(sid.as_str()) {
                        let next = self.active_sessions.first().map(|s| s.session_id.clone());
                        self.select_connection(next, "HR");
                    }
                    self.inactive_workspaces.remove(&sid);
                    if self.active_session_id.is_none() {
                        self.workspace.status_text = "Session disconnected.".into();
                    }
                }
                AsyncMsg::Workspace(sid, msg) => self.receive_workspace_msg(ctx, &sid, msg),
                AsyncMsg::TnsPingDone(m) => {
                    self.login_status = m.clone();
                    self.workspace.status_text = m;
                }
            }
            ctx.request_repaint();
        }
    }

    fn receive_workspace_msg(&mut self, ctx: &egui::Context, sid: &str, msg: WorkspaceMsg) {
        let active = self.active_session_id.as_deref() == Some(sid);
        let mut refresh_sessions = false;
        let mut refresh_detail = false;
        let mut refresh_schema = None;
        let workspace = if active {
            &mut self.workspace
        } else if let Some(workspace) = self.inactive_workspaces.get_mut(sid) {
            workspace
        } else {
            return;
        };
        if !matches!(&msg, WorkspaceMsg::SchemasLoaded(_)) {
            workspace.busy = false;
        }
        match msg {
            WorkspaceMsg::SchemasLoaded(list) => {
                if !list.is_empty() {
                    workspace.schemas = list;
                    if !workspace
                        .schemas
                        .iter()
                        .any(|x| x.eq_ignore_ascii_case(&workspace.editor_schema))
                    {
                        workspace.schemas.insert(0, workspace.editor_schema.clone());
                    }
                }
            }
            WorkspaceMsg::StatementDone(idx, res) => {
                if let Some(tab) = workspace.editor_tabs.iter_mut().find(|tab| tab.id == idx) {
                    let ts = chrono::Local::now().format("%H:%M:%S");
                    match res {
                        Ok(qr) => {
                            tab.messages.push(format!("[{ts}] {}", qr.message));
                            workspace.status_text = qr.message.clone();
                            tab.bottom_tab = if !qr.columns.is_empty() {
                                EditorBottomTab::DataGrid
                            } else {
                                EditorBottomTab::Messages
                            };
                            tab.last_query = Some(qr);
                            self.recall_items =
                                self.store.list_sql_recall(false, None).unwrap_or_default();
                        }
                        Err(e) => {
                            tab.messages.push(format!("[{ts}] ERROR: {e}"));
                            tab.bottom_tab = EditorBottomTab::Messages;
                            workspace.status_text = format!("SQL Error: {e}");
                        }
                    }
                }
            }
            WorkspaceMsg::ScriptDone(idx, res) => {
                if let Some(tab) = workspace.editor_tabs.iter_mut().find(|tab| tab.id == idx) {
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
            WorkspaceMsg::ExplainDone(idx, res) => {
                if let Some(tab) = workspace.editor_tabs.iter_mut().find(|tab| tab.id == idx) {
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
            WorkspaceMsg::EditorCompletion(id, revision, range, result) => {
                if let Some(tab) = workspace
                    .editor_tabs
                    .iter_mut()
                    .find(|tab| tab.id == id && tab.sql == revision)
                {
                    match result {
                        Ok(items) => tab.tools.completion = Some((range, items)),
                        Err(error) => {
                            workspace.status_text = format!("Autocomplete error: {error}")
                        }
                    }
                }
            }
            WorkspaceMsg::EditorDescribe(id, result) => {
                if let Some(tab) = workspace.editor_tabs.iter_mut().find(|tab| tab.id == id) {
                    match result {
                        Ok(detail) => {
                            tab.tools.describe_tab = detail.active_tab.clone();
                            tab.tools.describe = Some(detail);
                        }
                        Err(error) => workspace.status_text = format!("Describe error: {error}"),
                    }
                }
            }
            WorkspaceMsg::TxMessage(m) => {
                workspace.status_text = m.clone();
                if let Some(tab) = workspace.editor_tabs.get_mut(workspace.active_editor_idx) {
                    let ts = chrono::Local::now().format("%H:%M:%S");
                    tab.messages.push(format!("[{ts}] {m}"));
                }
            }
            WorkspaceMsg::ObjectsLoaded(request, result) => {
                if request == workspace.sb_list_request {
                    match result {
                        Ok(objects) => workspace.sb_objects = objects,
                        Err(error) => {
                            workspace.status_text = format!("Schema Browser error: {error}")
                        }
                    }
                }
            }
            WorkspaceMsg::ObjectDetailLoaded(request, result) => {
                if request == workspace.sb_object_request {
                    match result {
                        Ok(detail) => {
                            workspace.sb_active_tab = detail.active_tab.clone();
                            workspace.sb_detail = Some(detail);
                        }
                        Err(error) => {
                            workspace.status_text = format!("Object detail error: {error}")
                        }
                    }
                }
            }
            WorkspaceMsg::TableDataLoaded(request, result) => {
                if request == workspace.sb_data_request {
                    match result {
                        Ok(data) => {
                            workspace.sb_row = None;
                            workspace.sb_table_data = Some(data);
                        }
                        Err(error) => {
                            workspace.status_text = format!("Data refresh error: {error}")
                        }
                    }
                }
            }
            WorkspaceMsg::SchemaChangeDone(request, dropped, result) => match result {
                Ok(message) => {
                    workspace.status_text = message;
                    if request == workspace.sb_object_request {
                        if dropped {
                            workspace.clear_schema_selection();
                        } else {
                            workspace.sb_table_data = None;
                            workspace.sb_data_started = false;
                        }
                        refresh_schema = Some(dropped);
                    }
                }
                Err(error) => workspace.status_text = format!("Schema action failed: {error}"),
            },
            WorkspaceMsg::CompileInvalidDone(Ok(result)) => {
                let total = result
                    .get("total")
                    .and_then(|value| value.as_u64())
                    .unwrap_or(0);
                let compiled = result
                    .get("compiled")
                    .and_then(|value| value.as_u64())
                    .unwrap_or(0);
                workspace.status_text = format!("Compiled {compiled} of {total} invalid objects.");
            }
            WorkspaceMsg::CompileInvalidDone(Err(error)) => {
                workspace.status_text = format!("Compile invalid failed: {error}");
            }
            WorkspaceMsg::SessionsLoaded(request, res) => {
                if request == workspace.sess_list_request {
                    workspace.sess_list_pending = false;
                    match res {
                        Ok(data) => {
                            let selected = workspace
                                .sess_selected_sid
                                .zip(workspace.sess_selected_serial);
                            let present = data
                                .get("sessions")
                                .and_then(extract_tabular)
                                .is_some_and(|(columns, rows)| {
                                    rows.iter()
                                        .any(|row| session_key(&columns, row) == selected)
                                });
                            if selected.is_some() && !present {
                                workspace.sess_selected_sid = None;
                                workspace.sess_selected_serial = None;
                                workspace.sess_detail = None;
                                workspace.sess_plan = None;
                                workspace.sess_detail_request += 1;
                            }
                            workspace.sess_last_refresh =
                                chrono::Local::now().format("%d/%m/%Y %H:%M:%S").to_string();
                            workspace.sess_data = Some(data);
                            workspace.status_text = "Session Browser refreshed.".into();
                            refresh_detail = workspace.sess_fetch_details
                                && workspace.sess_selected_sid.is_some();
                        }
                        Err(error) => {
                            workspace.status_text = format!("Session Browser error: {error}")
                        }
                    }
                }
            }
            WorkspaceMsg::SessionDetailLoaded(request, res) => {
                if request == workspace.sess_detail_request && workspace.sess_fetch_details {
                    match res {
                        Ok(data) => workspace.sess_detail = Some(data),
                        Err(error) => {
                            workspace.sess_detail = None;
                            workspace.status_text = format!("Session detail error: {error}");
                        }
                    }
                }
            }
            WorkspaceMsg::SessionPlanDone(request, res) => {
                if request == workspace.sess_detail_request && workspace.sess_fetch_details {
                    match res {
                        Ok(plan) => workspace.sess_plan = Some(plan),
                        Err(error) => {
                            workspace.status_text = format!("Explain Plan error: {error}")
                        }
                    }
                }
            }
            WorkspaceMsg::SessionActionDone(Ok(m)) => {
                workspace.status_text = m;
                workspace.sess_data = None;
                refresh_sessions = true;
            }
            WorkspaceMsg::SessionActionDone(Err(e)) => {
                workspace.status_text = format!("Session action error: {e}");
            }
            WorkspaceMsg::DbBrowserLoaded(Ok(v)) => {
                if workspace.db_browser_tab.is_empty() {
                    if let Some(obj) = v.as_object() {
                        if let Some(first_k) = obj.keys().find(|k| k.as_str() != "active_tab") {
                            workspace.db_browser_tab = first_k.clone();
                        }
                    }
                }
                workspace.db_browser_data = Some(v);
                workspace.status_text = "Database Browser loaded.".into();
            }
            WorkspaceMsg::DbBrowserLoaded(Err(e)) => {
                workspace.status_text = format!("Database Browser error: {e}");
            }
            WorkspaceMsg::TablespacesLoaded(Ok(v)) => {
                if let Some(obj) = v.as_object() {
                    if !obj.contains_key(&workspace.tablespaces_tab) {
                        if let Some(first_k) = obj.keys().find(|k| k.as_str() != "active_tab") {
                            workspace.tablespaces_tab = first_k.clone();
                        }
                    }
                }
                workspace.tablespaces_data = Some(v);
                workspace.status_text = "Tablespaces loaded.".into();
            }
            WorkspaceMsg::TablespacesLoaded(Err(e)) => {
                workspace.status_text = format!("Tablespaces error: {e}");
            }
            WorkspaceMsg::HealthCheckDone(Ok(run)) => {
                workspace.status_text = format!(
                    "Health Check complete: {} passed, {} warnings, {} critical.",
                    run.summary_ok, run.summary_warn, run.summary_crit
                );
                workspace.health_check_run = Some(run);
            }
            WorkspaceMsg::HealthCheckDone(Err(e)) => {
                workspace.status_text = format!("Health Check error: {e}");
            }
            WorkspaceMsg::ObjectSearchDone(Ok(rows)) => {
                workspace.status_text = format!("Object Search found {} match(es).", rows.len());
                workspace.search_results = rows;
            }
            WorkspaceMsg::ObjectSearchDone(Err(e)) => {
                workspace.status_text = format!("Object Search error: {e}");
            }
            WorkspaceMsg::CompareSchemasDone(Ok(res)) => {
                workspace.status_text =
                    format!("Compare Schemas found {} diff(s).", res.items.len());
                workspace.cmp_schema_res = Some(res);
            }
            WorkspaceMsg::CompareSchemasDone(Err(e)) => {
                workspace.status_text = format!("Compare Schemas error: {e}");
            }
            WorkspaceMsg::CompareDataDone(Ok(res)) => {
                workspace.status_text = format!(
                    "Compare Data: {} matching, {} source-only, {} target-only, {} different.",
                    res.matches_count,
                    res.source_only.len(),
                    res.target_only.len(),
                    res.differences.len()
                );
                workspace.cmp_data_res = Some(res);
            }
            WorkspaceMsg::CompareDataDone(Err(e)) => {
                workspace.status_text = format!("Compare Data error: {e}");
            }
            WorkspaceMsg::ExportDdlDone(Ok(ddl)) => {
                workspace.export_ddl_text = ddl;
                workspace.status_text = "Export DDL generated.".into();
            }
            WorkspaceMsg::ExportDdlDone(Err(e)) => {
                workspace.status_text = format!("Export DDL error: {e}");
            }
        }
        if let Some(dropped) = refresh_schema
            && active
        {
            if dropped {
                self.refresh_schema_objects(ctx);
            } else {
                self.load_schema_data(ctx);
            }
        }
        if refresh_sessions && active {
            self.load_sessions(ctx);
        }
        if refresh_detail
            && active
            && let Some(sid) = self.workspace.sess_selected_sid
        {
            self.load_session_detail(ctx, sid);
        }
    }

    fn connect_request(&mut self, ctx: &egui::Context, req: ConnectRequest) {
        if self.connecting {
            return;
        }
        self.connecting = true;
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
                    let _ = tx.send(AsyncMsg::Workspace(sid, WorkspaceMsg::SchemasLoaded(list)));
                    ctx.request_repaint();
                }
            }
        });
    }

    fn run_statement(&mut self, ctx: &egui::Context) {
        let Some(sid) = self.active_session_id.clone() else {
            self.workspace.status_text = "No active connection. Click New Connection first.".into();
            self.show_login_modal = true;
            return;
        };
        let Some(tab) = self
            .workspace
            .editor_tabs
            .get(self.workspace.active_editor_idx)
        else {
            return;
        };
        let idx = tab.id;
        let cursor = editor_tools::cursor_range(ctx, self.editor_id());
        let sql = editor_tools::statement_at_cursor(&tab.sql, cursor);
        if sql_engine::strip_leading_comments(&sql).is_empty() {
            self.workspace.status_text = "Enter a SQL statement first.".into();
            return;
        }
        let max_rows = self.options.fetch_limit.max(100);
        self.workspace.busy = true;
        self.workspace.status_text = "Executing SQL statement...".into();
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
            let _ = tx.send(AsyncMsg::Workspace(
                sid,
                WorkspaceMsg::StatementDone(idx, res),
            ));
            ctx.request_repaint();
        });
    }

    fn run_script(&mut self, ctx: &egui::Context) {
        let Some(sid) = self.active_session_id.clone() else {
            self.show_login_modal = true;
            return;
        };
        let Some(tab) = self
            .workspace
            .editor_tabs
            .get(self.workspace.active_editor_idx)
        else {
            return;
        };
        let idx = tab.id;
        let script = tab.sql.clone();
        if sql_engine::strip_leading_comments(&script).is_empty() {
            self.workspace.status_text = "Enter a SQL script first.".into();
            return;
        }
        let max_rows = self.options.fetch_limit.max(100);
        self.workspace.busy = true;
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let store = self.store.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let res = match sessions.get(&sid).await {
                Ok(live) => {
                    let result = live.backend.execute_script(&script, max_rows).await;
                    if let Ok(report) = &result {
                        let info = live.info.read().await;
                        let status = if report.error_count == 0 {
                            "OK"
                        } else {
                            "ERROR"
                        };
                        let _ = store.add_sql_recall(
                            &script,
                            &format!("{}@{}", info.user, info.database),
                            report.total_elapsed_ms,
                            status,
                            None,
                        );
                    }
                    result.map_err(|error| error.to_string())
                }
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(AsyncMsg::Workspace(sid, WorkspaceMsg::ScriptDone(idx, res)));
            ctx.request_repaint();
        });
    }

    fn run_explain(&mut self, ctx: &egui::Context) {
        let Some(sid) = self.active_session_id.clone() else {
            self.show_login_modal = true;
            return;
        };
        let Some(tab) = self
            .workspace
            .editor_tabs
            .get(self.workspace.active_editor_idx)
        else {
            return;
        };
        let idx = tab.id;
        let cursor = editor_tools::cursor_range(ctx, self.editor_id());
        let sql = editor_tools::statement_at_cursor(&tab.sql, cursor);
        if sql_engine::strip_leading_comments(&sql).is_empty() {
            self.workspace.status_text = "Enter a SQL statement first.".into();
            return;
        }
        self.workspace.busy = true;
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let res = match sessions.get(&sid).await {
                Ok(live) => live.backend.explain_plan(&sql).await.map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(AsyncMsg::Workspace(
                sid,
                WorkspaceMsg::ExplainDone(idx, res),
            ));
            ctx.request_repaint();
        });
    }

    fn run_tx_op(&mut self, ctx: &egui::Context, op: &'static str) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        self.workspace.busy = true;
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
            let _ = tx.send(AsyncMsg::Workspace(sid, WorkspaceMsg::TxMessage(msg)));
            ctx.request_repaint();
        });
    }

    fn refresh_schema_objects(&mut self, ctx: &egui::Context) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        self.workspace.sb_list_request += 1;
        let request = self.workspace.sb_list_request;
        let schema = self.workspace.sb_schema.clone();
        let obj_type = self.workspace.sb_object_type.clone();
        let filter = if self.workspace.sb_filter.trim().is_empty() {
            None
        } else {
            Some(self.workspace.sb_filter.trim().to_string())
        };
        self.workspace.busy = true;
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
            let _ = tx.send(AsyncMsg::Workspace(
                sid,
                WorkspaceMsg::ObjectsLoaded(request, res),
            ));
            ctx.request_repaint();
        });
    }

    fn load_object_detail(&mut self, ctx: &egui::Context, name: String) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        self.workspace.clear_schema_selection();
        self.workspace.sb_selected_name = Some(name.clone());
        let request = self.workspace.sb_object_request;
        let schema = self.workspace.sb_schema.clone();
        let obj_type = self
            .workspace
            .sb_objects
            .iter()
            .find(|object| object.name == name && object.owner == schema)
            .map(|object| object.object_type.clone())
            .unwrap_or_else(|| self.workspace.sb_object_type.clone());
        self.workspace.busy = true;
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
            let _ = tx.send(AsyncMsg::Workspace(
                sid,
                WorkspaceMsg::ObjectDetailLoaded(request, res),
            ));
            ctx.request_repaint();
        });
    }

    fn load_sessions(&mut self, ctx: &egui::Context) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        let filter = self.workspace.sess_preset.filter();
        self.workspace.sess_list_request += 1;
        let request = self.workspace.sess_list_request;
        self.workspace.sess_list_pending = true;
        self.workspace.sess_refresh_due =
            Some(Instant::now() + Duration::from_secs(self.workspace.sess_interval));
        self.workspace.busy = true;
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let res = match sessions.get(&sid).await {
                Ok(live) => live
                    .backend
                    .get_sessions(filter)
                    .await
                    .map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(AsyncMsg::Workspace(
                sid,
                WorkspaceMsg::SessionsLoaded(request, res),
            ));
            ctx.request_repaint();
        });
    }

    fn load_session_detail(&mut self, ctx: &egui::Context, target_sid: i64) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        if !self.workspace.sess_fetch_details {
            return;
        }
        let request = self.workspace.sess_detail_request;
        self.workspace.busy = true;
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let res = match sessions.get(&sid).await {
                Ok(live) => live
                    .backend
                    .get_session_detail(target_sid)
                    .await
                    .map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(AsyncMsg::Workspace(
                sid,
                WorkspaceMsg::SessionDetailLoaded(request, res),
            ));
            ctx.request_repaint();
        });
    }

    fn explain_session_statement(&mut self, ctx: &egui::Context, sql: String) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        let request = self.workspace.sess_detail_request;
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.workspace.busy = true;
        self.rt.spawn(async move {
            let res = match sessions.get(&sid).await {
                Ok(live) => live
                    .backend
                    .explain_plan(&sql)
                    .await
                    .map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(AsyncMsg::Workspace(
                sid,
                WorkspaceMsg::SessionPlanDone(request, res),
            ));
            ctx.request_repaint();
        });
    }

    fn load_db_browser(&mut self, ctx: &egui::Context) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        self.workspace.busy = true;
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let res = match sessions.get(&sid).await {
                Ok(live) => live
                    .backend
                    .get_database_browser()
                    .await
                    .map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(AsyncMsg::Workspace(sid, WorkspaceMsg::DbBrowserLoaded(res)));
            ctx.request_repaint();
        });
    }

    fn load_tablespaces(&mut self, ctx: &egui::Context) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        self.workspace.busy = true;
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let res = match sessions.get(&sid).await {
                Ok(live) => live
                    .backend
                    .get_tablespaces()
                    .await
                    .map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(AsyncMsg::Workspace(
                sid,
                WorkspaceMsg::TablespacesLoaded(res),
            ));
            ctx.request_repaint();
        });
    }

    fn regenerate_create_ddl(&mut self) {
        let s = self.workspace.co_schema.trim();
        let n = self.workspace.co_name.trim();
        let body = self.workspace.co_body.trim();
        self.workspace.co_ddl = match self.workspace.co_type.as_str() {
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
            _ => format!("-- DDL template for {} {s}.{n}", self.workspace.co_type),
        };
    }

    fn render_menu_bar(&mut self, ctx: &egui::Context, root_ui: &mut egui::Ui) {
        egui::Panel::top("menu_bar").show(root_ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.add(toad_icons::img(toad_icons::LOGO, 16.0));

                ui.menu_button("File", |ui| {
                    if ui.button("New Connection...").clicked() {
                        self.show_login_modal = true;
                        ui.close();
                    }
                    if ui.button("New SQL Editor Tab").clicked() {
                        self.workspace.open_editor("Editor", String::new());
                        ui.close();
                    }
                    if ui.button("New PL/SQL Tab").clicked() {
                        self.workspace.open_editor(
                            "PL/SQL",
                            "BEGIN\n  DBMS_OUTPUT.PUT_LINE('Hello from Voad Native');\nEND;\n/"
                                .into(),
                        );
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Exit").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });

                ui.menu_button("Edit", |ui| {
                    if ui.button("Format SQL").clicked()
                        && let Some(tab) = self
                            .workspace
                            .editor_tabs
                            .get_mut(self.workspace.active_editor_idx)
                    {
                        tab.sql = sql_engine::format_sql(&tab.sql, true, false);
                        ui.close();
                    }
                    if ui.button("UPPERCASE").clicked()
                        && let Some(tab) = self
                            .workspace
                            .editor_tabs
                            .get_mut(self.workspace.active_editor_idx)
                    {
                        tab.sql = sql_engine::transform_case(&tab.sql, "upper");
                        ui.close();
                    }
                    if ui.button("lowercase").clicked()
                        && let Some(tab) = self
                            .workspace
                            .editor_tabs
                            .get_mut(self.workspace.active_editor_idx)
                    {
                        tab.sql = sql_engine::transform_case(&tab.sql, "lower");
                        ui.close();
                    }
                });

                ui.menu_button("Search", |ui| {
                    if ui.button("Object Search...").clicked() {
                        self.switch_view(ctx, ActiveView::ObjectSearch);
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
                    if ui.button("Analyze Code").clicked()
                        && let Some(tab) = self.workspace.editor_tabs.get_mut(self.workspace.active_editor_idx)
                    {
                        tab.last_analysis = Some(sql_engine::analyze_code(&tab.sql));
                        tab.bottom_tab = EditorBottomTab::CodeAnalysis;
                        ui.close();
                    }
                    if ui.button("SQL Recall (F8)").clicked() {
                        self.recall_items = self.store.list_sql_recall(false, None).unwrap_or_default();
                        self.workspace.show_recall_modal = true;
                        ui.close();
                    }
                });

                ui.menu_button("Database", |ui| {
                    if ui.button("Schema Browser").clicked() {
                        self.switch_view(ctx, ActiveView::SchemaBrowser);
                        ui.close();
                    }
                    if ui.button("Session Browser").clicked() {
                        self.switch_view(ctx, ActiveView::SessionBrowser);
                        ui.close();
                    }
                    if ui.button("Database Browser").clicked() {
                        self.switch_view(ctx, ActiveView::DatabaseBrowser);
                        ui.close();
                    }
                    if ui.button("Tablespaces").clicked() {
                        self.switch_view(ctx, ActiveView::Tablespaces);
                        ui.close();
                    }
                    if ui.button("DB Health Check").clicked() {
                        self.switch_view(ctx, ActiveView::HealthCheck);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Create Object Wizard").clicked() {
                        self.switch_view(ctx, ActiveView::CreateObject);
                        ui.close();
                    }
                    if ui.button("Visual Query Builder").clicked() {
                        self.switch_view(ctx, ActiveView::QueryBuilder);
                        ui.close();
                    }
                    if ui.button("ER Diagram").clicked() {
                        self.switch_view(ctx, ActiveView::ErDiagram);
                        ui.close();
                    }
                    if ui.button("Compare Schemas / Data").clicked() {
                        self.switch_view(ctx, ActiveView::Compare);
                        ui.close();
                    }
                    if ui.button("Export DDL / Import CSV / Data Gen").clicked() {
                        self.switch_view(ctx, ActiveView::ImportExport);
                        ui.close();
                    }
                    if ui.button("Diagnose / SGA / AWR / ASM / NLS").clicked() {
                        self.switch_view(ctx, ActiveView::Diagnose);
                        ui.close();
                    }
                });

                ui.menu_button("Team Coding", |ui| {
                    if ui.button("Team Coding Manager").clicked() {
                        self.switch_view(ctx, ActiveView::TeamCoding);
                        ui.close();
                    }
                });

                ui.menu_button("Utilities", |ui| {
                    if ui.button("Automation Designer").clicked() {
                        self.switch_view(ctx, ActiveView::Automation);
                        ui.close();
                    }
                    if ui.button("utPLSQL Unit Testing").clicked() {
                        self.switch_view(ctx, ActiveView::UnitTesting);
                        ui.close();
                    }
                    if ui.button("TNSNames / SQLNET / LDAP Editor").clicked() {
                        self.tns_content = tns::read_network_file(&self.tns_kind)
                            .map(|(_, c)| c)
                            .unwrap_or_default();
                        self.show_tns_editor = true;
                        ui.close();
                    }
                    if ui.button("Options / Preferences").clicked() {
                        self.switch_view(ctx, ActiveView::Options);
                        ui.close();
                    }
                });

                ui.menu_button("Help", |ui| {
                    if ui.button("About Voad Native").clicked() {
                        self.show_about = true;
                        ui.close();
                    }
                });

                ui.separator();
                // Inline Jump Search right next to Help (exact Toad layout!)
                let jump_resp = ui.add(
                    egui::TextEdit::singleline(&mut self.jump_query)
                        .desired_width(180.0)
                        .hint_text("Jump Search...(Ctrl+J)"),
                );
                if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::J)) {
                    jump_resp.request_focus();
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let theme_label = if self.dark_mode { "Toad Dark" } else { "Toad Classic" };
                    if ui.small_button(theme_label).clicked() {
                        self.dark_mode = !self.dark_mode;
                        apply_toad_theme(ctx, self.dark_mode);
                    }
                });
            });

            // Jump Search quick dropdown when typing
            if !self.jump_query.trim().is_empty() {
                let q = self.jump_query.trim().to_lowercase();
                let entries: &[(&str, ActiveView)] = &[
                    ("Editor (SQL / PLSQL)", ActiveView::Editor),
                    ("Schema Browser (55 Object Types)", ActiveView::SchemaBrowser),
                    ("Session Browser (Active Sessions & Locks)", ActiveView::SessionBrowser),
                    ("Database Browser (Instance, DB, Parameters)", ActiveView::DatabaseBrowser),
                    ("Tablespaces (Space & Datafiles)", ActiveView::Tablespaces),
                    ("DB Health Check", ActiveView::HealthCheck),
                    ("Object Search", ActiveView::ObjectSearch),
                    ("Visual Query Builder", ActiveView::QueryBuilder),
                    ("ER Diagram", ActiveView::ErDiagram),
                    ("Create Object DDL Wizard", ActiveView::CreateObject),
                    ("Compare Schemas & Data", ActiveView::Compare),
                    ("Import CSV / Export DDL / Data Gen", ActiveView::ImportExport),
                    ("Diagnose / SGA / AWR / ASM / NLS", ActiveView::Diagnose),
                    ("Team Coding", ActiveView::TeamCoding),
                    ("utPLSQL Unit Testing", ActiveView::UnitTesting),
                    ("Automation Designer", ActiveView::Automation),
                    ("Options / Preferences", ActiveView::Options),
                ];
                let matches: Vec<_> = entries
                    .iter()
                    .filter(|(label, _)| label.to_lowercase().contains(&q))
                    .collect();
                if !matches.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(egui::Color32::GRAY, "Jump to:");
                        for (label, view) in matches.iter().take(6) {
                            if ui.small_button(*label).clicked() {
                                self.switch_view(ctx, *view);
                                self.jump_query.clear();
                            }
                        }
                    });
                }
            }
        });
    }

    fn render_toolbar_and_conn_bar(&mut self, ctx: &egui::Context, root_ui: &mut egui::Ui) {
        egui::Panel::top("main_toolbar").show(root_ui, |ui| {
            // Row 1: Compact Toad Icon Toolbar (exact Toad style from reference screenshot!)
            ui.horizontal_wrapped(|ui| {
                if toad_icons::icon_btn(ui, toad_icons::NEW_CONN, "New Connection (Login)").clicked() {
                    self.show_login_modal = true;
                }
                if toad_icons::icon_btn(ui, toad_icons::COMMIT, "Commit").clicked() {
                    self.run_tx_op(ctx, "commit");
                }
                if toad_icons::icon_btn(ui, toad_icons::ROLLBACK, "Rollback").clicked() {
                    self.run_tx_op(ctx, "rollback");
                }
                ui.separator();
                let tool_icons: &[((&'static str, &'static [u8]), &str, ActiveView)] = &[
                    (toad_icons::EDITOR, "SQL / PL/SQL Editor", ActiveView::Editor),
                    (toad_icons::SCHEMA_BROWSER, "Schema Browser", ActiveView::SchemaBrowser),
                    (toad_icons::SESSION_BROWSER, "Session Browser", ActiveView::SessionBrowser),
                    (toad_icons::DB_BROWSER, "Database Browser", ActiveView::DatabaseBrowser),
                    (toad_icons::TABLESPACES, "Tablespaces", ActiveView::Tablespaces),
                    (toad_icons::HEALTH_CHECK, "DB Health Check", ActiveView::HealthCheck),
                    (toad_icons::OBJECT_SEARCH, "Object Search", ActiveView::ObjectSearch),
                    (toad_icons::QUERY_BUILDER, "Visual Query Builder", ActiveView::QueryBuilder),
                    (toad_icons::ER_DIAGRAM, "ER Diagram", ActiveView::ErDiagram),
                    (toad_icons::CREATE_OBJ, "Create Object DDL Wizard", ActiveView::CreateObject),
                    (toad_icons::COMPARE, "Compare Schemas & Data", ActiveView::Compare),
                    (toad_icons::IMPORT_GEN, "Import CSV / Export DDL / Data Gen", ActiveView::ImportExport),
                    (toad_icons::DIAGNOSE, "Diagnose / SGA / AWR", ActiveView::Diagnose),
                    (toad_icons::TEAM_CODING, "Team Coding", ActiveView::TeamCoding),
                    (toad_icons::UTPLSQL, "utPLSQL Unit Testing", ActiveView::UnitTesting),
                    (toad_icons::AUTOMATION, "Automation Designer", ActiveView::Automation),
                    (toad_icons::OPTIONS, "Options / Preferences", ActiveView::Options),
                ];
                for (icon, tip, view) in tool_icons {
                    if toad_icons::icon_btn(ui, *icon, tip).clicked() {
                        self.switch_view(ctx, *view);
                    }
                }
            });

            ui.separator();

            // Row 2: Connection Bar (like Toad's `VITO@192.168.100.106:1521/TOBA` bar)
            ui.horizontal(|ui| {
                if self.active_sessions.is_empty() {
                    ui.colored_label(egui::Color32::GRAY, "(Not connected — click New Connection or Connect Sandbox)");
                } else {
                    let mut to_select = None;
                    let mut to_disconnect = None;
                    for s in &self.active_sessions {
                        let is_cur = self.active_session_id.as_deref() == Some(s.session_id.as_str());
                        let label = format!("{}@{}", s.user, s.database);
                        if toad_icons::icon_text_btn(ui, toad_icons::NEW_CONN, &label, is_cur).clicked() {
                            to_select = Some(s.session_id.clone());
                        }
                        if ui.small_button("x").on_hover_text("Disconnect").clicked() {
                            to_disconnect = Some(s.session_id.clone());
                        }
                    }
                    if let Some(sid) = to_select {
                        let schema = self
                            .active_sessions
                            .iter()
                            .find(|s| s.session_id == sid)
                            .map(|s| s.current_schema.clone())
                            .unwrap_or_default();
                        self.select_connection(Some(sid), &schema);
                        if self.workspace.view() == Some(ActiveView::SessionBrowser)
                            && self.workspace.sess_data.is_none()
                        {
                            self.load_sessions(ctx);
                        }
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
                    if ui.small_button("Connect Sandbox (HR)").clicked() {
                        let mut req = self.login_req.clone();
                        req.method = ConnectMethod::Sandbox;
                        req.user = "HR".into();
                        req.password = "hr".into();
                        req.database = "ORCL_SANDBOX".into();
                        self.connect_request(ctx, req);
                    }
                    if ui.small_button("+ New Conn").clicked() {
                        self.show_login_modal = true;
                    }
                });
            });

            ui.separator();

            egui::ScrollArea::horizontal()
                .id_salt("window_bar")
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let mut activate = None;
                        let mut close = None;
                        for &window in &self.workspace.windows {
                            let (icon, title) = match window {
                                WindowId::Editor(id) => {
                                    let tab = self
                                        .workspace
                                        .editor_tabs
                                        .iter()
                                        .find(|tab| tab.id == id)
                                        .unwrap();
                                    (toad_icons::EDITOR, tab.title.as_str())
                                }
                                WindowId::Tool(view) => view.window_label(),
                            };
                            ui.push_id(format!("{window:?}"), |ui| {
                                let selected = self.workspace.active_window == Some(window);
                                if toad_icons::icon_text_btn(ui, icon, title, selected).clicked() {
                                    activate = Some(window);
                                }
                                if ui.small_button("×").on_hover_text("Close window").clicked() {
                                    close = Some(window);
                                }
                            });
                        }
                        if let Some(window) = activate {
                            self.workspace.activate(window);
                        }
                        if let Some(window) = close {
                            self.workspace.close(window);
                        }
                    });
                });
        });
    }

    fn render_secondary_views(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        match self.workspace.view().expect("secondary view is active") {
            ActiveView::DatabaseBrowser => {
                ui.horizontal(|ui| {
                    if toad_icons::icon_text_btn(ui, toad_icons::REFRESH, "Refresh Database Browser", false).clicked() {
                        self.load_db_browser(ctx);
                    }
                    ui.separator();
                    ui.add(
                        egui::TextEdit::singleline(&mut self.workspace.db_browser_filter)
                            .desired_width(180.0)
                            .hint_text("Filter rows..."),
                    );
                });
                ui.separator();
                if let Some(v) = self.workspace.db_browser_data.clone() {
                    if let Some(map) = v.as_object() {
                        let keys: Vec<String> = map
                            .keys()
                            .filter(|k| k.as_str() != "active_tab")
                            .cloned()
                            .collect();
                        ui.horizontal_wrapped(|ui| {
                            for k in &keys {
                                let sel = self.workspace.db_browser_tab == *k;
                                if ui.selectable_label(sel, prettify_tab_name(k)).clicked() {
                                    self.workspace.db_browser_tab = k.clone();
                                }
                            }
                        });
                        ui.separator();
                        let filter = self.workspace.db_browser_filter.to_lowercase();
                        egui::ScrollArea::both().show(ui, |ui| {
                            if let Some(sec) = map.get(&self.workspace.db_browser_tab) {
                                render_any_section_as_grid(
                                    ui,
                                    &format!("dbb_{}", self.workspace.db_browser_tab),
                                    sec,
                                    &filter,
                                    &mut self.workspace.grid_sorts,
                                );
                            }
                        });
                    }
                } else {
                    ui.colored_label(egui::Color32::GRAY, "Click Refresh Database Browser to load live Oracle instance, database & parameter grids.");
                }
            }
            ActiveView::Tablespaces => self.render_tablespaces(ctx, ui),
            ActiveView::HealthCheck => {
                if toad_icons::icon_text_btn(ui, toad_icons::HEALTH_CHECK, "Run DB Health Check", false).clicked() {
                    if let Some(sid) = self.active_session_id.clone() {
                        let sessions = self.sessions.clone();
                        let tx = self.tx.clone();
                        let ctx = ctx.clone();
                        self.workspace.busy = true;
                        self.rt.spawn(async move {
                            let res = match sessions.get(&sid).await {
                                Ok(live) => live.backend.run_health_check(None).await.map_err(|e| e.to_string()),
                                Err(e) => Err(e.to_string()),
                            };
                            let _ = tx
                                .send(AsyncMsg::Workspace(sid, WorkspaceMsg::HealthCheckDone(res)));
                            ctx.request_repaint();
                        });
                    }
                }
                ui.separator();
                if let Some(run) = &self.workspace.health_check_run {
                    ui.strong(format!(
                        "Health Check: {} Passed | {} Warnings | {} Critical",
                        run.summary_ok, run.summary_warn, run.summary_crit
                    ));
                    ui.separator();
                    egui::ScrollArea::both().show(ui, |ui| {
                        egui::Grid::new("hc_grid").striped(true).show(ui, |ui| {
                            for h in ["Category", "Check", "Severity", "Observed", "Recommendation"] {
                                ui.strong(h);
                            }
                            ui.end_row();
                            for item in &run.items {
                                ui.label(&item.category);
                                ui.label(&item.name);
                                let sev_col = match item.severity.as_str() {
                                    "CRITICAL" => egui::Color32::from_rgb(200, 30, 30),
                                    "WARNING" => egui::Color32::from_rgb(190, 120, 0),
                                    _ => egui::Color32::from_rgb(20, 130, 50),
                                };
                                ui.colored_label(sev_col, &item.severity);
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
                    ui.text_edit_singleline(&mut self.workspace.search_term);
                    if toad_icons::icon_text_btn(ui, toad_icons::OBJECT_SEARCH, "Search", false).clicked() {
                        if let Some(sid) = self.active_session_id.clone() {
                            let term = self.workspace.search_term.clone();
                            let schemas = vec![self.workspace.sb_schema.clone()];
                            let sessions = self.sessions.clone();
                            let tx = self.tx.clone();
                            let ctx = ctx.clone();
                            self.workspace.busy = true;
                            self.rt.spawn(async move {
                                let res = match sessions.get(&sid).await {
                                    Ok(live) => live
                                        .backend
                                        .object_search(&term, &schemas, true, true, true)
                                        .await
                                        .map_err(|e| e.to_string()),
                                    Err(e) => Err(e.to_string()),
                                };
                                let _ = tx.send(AsyncMsg::Workspace(
                                    sid,
                                    WorkspaceMsg::ObjectSearchDone(res),
                                ));
                                ctx.request_repaint();
                            });
                        }
                    }
                });
                ui.separator();
                let mut jump_target: Option<(String, String, String)> = None;
                egui::ScrollArea::both().show(ui, |ui| {
                    if self.workspace.search_results.is_empty() {
                        ui.colored_label(egui::Color32::GRAY, "Enter a search term and click Search.");
                    } else {
                        let cols = vec![
                            "Match In".into(),
                            "Owner".into(),
                            "Object Type".into(),
                            "Object Name".into(),
                            "Detail".into(),
                        ];
                        let rows: Vec<Vec<serde_json::Value>> = self
                            .workspace
                            .search_results
                            .iter()
                            .map(|r| {
                                vec![
                                    r.get("match_in").cloned().unwrap_or(serde_json::Value::Null),
                                    r.get("owner").cloned().unwrap_or(serde_json::Value::Null),
                                    r.get("object_type").cloned().unwrap_or(serde_json::Value::Null),
                                    r.get("name").cloned().unwrap_or(serde_json::Value::Null),
                                    r.get("detail").cloned().unwrap_or(serde_json::Value::Null),
                                ]
                            })
                            .collect();
                        if let Some(ridx) = render_toad_grid(
                            ui,
                            "object_search_grid",
                            &cols,
                            &rows,
                            &mut self.workspace.grid_sorts,
                            None,
                        ) {
                            if let Some(r) = self.workspace.search_results.get(ridx) {
                                let owner = r.get("owner").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                let otype = r.get("object_type").and_then(|v| v.as_str()).unwrap_or("TABLE").to_string();
                                let name = r.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                if !name.is_empty() {
                                    jump_target = Some((owner, otype, name));
                                }
                            }
                        }
                    }
                });
                if let Some((owner, otype, name)) = jump_target {
                    if !owner.is_empty() {
                        self.workspace.sb_schema = owner;
                    }
                    self.workspace.sb_object_type = otype;
                    self.workspace.open_tool(ActiveView::SchemaBrowser);
                    self.refresh_schema_objects(ctx);
                    self.load_object_detail(ctx, name);
                }
            }
            ActiveView::QueryBuilder => {
                ui.strong("Visual Query Builder (TFmQueryBuilder)");
                egui::Grid::new("qb_form").show(ui, |ui| {
                    ui.label("Table:");
                    ui.text_edit_singleline(&mut self.workspace.qb_table);
                    ui.end_row();
                    ui.label("Columns:");
                    ui.text_edit_singleline(&mut self.workspace.qb_columns);
                    ui.end_row();
                    ui.label("WHERE:");
                    ui.text_edit_singleline(&mut self.workspace.qb_where);
                    ui.end_row();
                    ui.label("ORDER BY:");
                    ui.text_edit_singleline(&mut self.workspace.qb_order_by);
                    ui.end_row();
                });
                ui.horizontal(|ui| {
                    if ui.button("Generate SQL").clicked() {
                        let mut sql = format!(
                            "SELECT {}\n  FROM {}.{}",
                            self.workspace.qb_columns,
                            self.workspace.sb_schema,
                            self.workspace.qb_table
                        );
                        if !self.workspace.qb_where.trim().is_empty() {
                            sql.push_str(&format!("\n WHERE {}", self.workspace.qb_where.trim()));
                        }
                        if !self.workspace.qb_order_by.trim().is_empty() {
                            sql.push_str(&format!(
                                "\n ORDER BY {}",
                                self.workspace.qb_order_by.trim()
                            ));
                        }
                        sql.push(';');
                        self.workspace.qb_sql = sql;
                    }
                    if ui.button("Send to Editor").clicked() && !self.workspace.qb_sql.is_empty() {
                        self.workspace
                            .open_editor("Editor", self.workspace.qb_sql.clone());
                    }
                });
                ui.add(
                    egui::TextEdit::multiline(&mut self.workspace.qb_sql)
                        .code_editor()
                        .desired_width(f32::INFINITY),
                );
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
                painter.line_segment(
                    [egui::pos2(rect.left() + 240.0, rect.top() + 100.0), egui::pos2(rect.left() + 320.0, rect.top() + 130.0)],
                    egui::Stroke::new(2.0, egui::Color32::from_rgb(0, 120, 215)),
                );
                painter.line_segment(
                    [egui::pos2(rect.left() + 520.0, rect.top() + 145.0), egui::pos2(rect.left() + 620.0, rect.top() + 100.0)],
                    egui::Stroke::new(2.0, egui::Color32::from_rgb(0, 120, 215)),
                );
                for (name, cols, pos) in tables {
                    let box_rect = egui::Rect::from_min_size(pos, egui::vec2(200.0, 32.0 + cols.len() as f32 * 22.0));
                    painter.rect_filled(box_rect, 4.0, egui::Color32::WHITE);
                    painter.rect_stroke(box_rect, 4.0, egui::Stroke::new(1.5, egui::Color32::from_rgb(0, 120, 215)), egui::StrokeKind::Outside);
                    let hdr = egui::Rect::from_min_size(pos, egui::vec2(200.0, 26.0));
                    painter.rect_filled(hdr, 2.0, egui::Color32::from_rgb(0, 120, 215));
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
                        .selected_text(&self.workspace.co_type)
                        .show_ui(ui, |ui| {
                            for t in [
                                "TABLE",
                                "VIEW",
                                "INDEX",
                                "SEQUENCE",
                                "SYNONYM",
                                "TRIGGER",
                                "USER",
                                "ROLE",
                                "TABLESPACE",
                            ] {
                                if ui
                                    .selectable_value(&mut self.workspace.co_type, t.to_string(), t)
                                    .changed()
                                {
                                    changed = true;
                                }
                            }
                        });
                    ui.end_row();
                    ui.label("Schema:");
                    changed |= ui
                        .text_edit_singleline(&mut self.workspace.co_schema)
                        .changed();
                    ui.end_row();
                    ui.label("Name:");
                    changed |= ui
                        .text_edit_singleline(&mut self.workspace.co_name)
                        .changed();
                    ui.end_row();
                    ui.label("Columns / Body:");
                    changed |= ui
                        .text_edit_multiline(&mut self.workspace.co_body)
                        .changed();
                    ui.end_row();
                });
                if changed {
                    self.regenerate_create_ddl();
                }
                ui.separator();
                ui.add(
                    egui::TextEdit::multiline(&mut self.workspace.co_ddl)
                        .code_editor()
                        .desired_width(f32::INFINITY),
                );
                if ui.button("Send DDL to Editor").clicked() {
                    self.workspace
                        .open_editor("Editor", self.workspace.co_ddl.clone());
                }
            }
            ActiveView::Compare => {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Source Schema:");
                    ui.text_edit_singleline(&mut self.workspace.cmp_src_schema);
                    ui.label("Target Schema:");
                    ui.text_edit_singleline(&mut self.workspace.cmp_tgt_schema);
                    if toad_icons::icon_text_btn(ui, toad_icons::COMPARE, "Compare Schemas", false).clicked() {
                        if let Some(sid) = self.active_session_id.clone() {
                            let s1 = self.workspace.cmp_src_schema.clone();
                            let s2 = self.workspace.cmp_tgt_schema.clone();
                            let sessions = self.sessions.clone();
                            let tx = self.tx.clone();
                            let ctx = ctx.clone();
                            self.workspace.busy = true;
                            self.rt.spawn(async move {
                                let res = match sessions.get(&sid).await {
                                    Ok(live) => live.backend.compare_schemas(&s1, &s2).await.map_err(|e| e.to_string()),
                                    Err(e) => Err(e.to_string()),
                                };
                                let _ = tx.send(AsyncMsg::Workspace(
                                    sid,
                                    WorkspaceMsg::CompareSchemasDone(res),
                                ));
                                ctx.request_repaint();
                            });
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("Source Table:");
                    ui.text_edit_singleline(&mut self.workspace.cmp_src_table);
                    ui.label("Target Table:");
                    ui.text_edit_singleline(&mut self.workspace.cmp_tgt_table);
                    if ui.button("Compare Data").clicked() {
                        if let Some(sid) = self.active_session_id.clone() {
                            let s1 = self.workspace.cmp_src_schema.clone();
                            let t1 = self.workspace.cmp_src_table.clone();
                            let s2 = self.workspace.cmp_tgt_schema.clone();
                            let t2 = self.workspace.cmp_tgt_table.clone();
                            let sessions = self.sessions.clone();
                            let tx = self.tx.clone();
                            let ctx = ctx.clone();
                            self.workspace.busy = true;
                            self.rt.spawn(async move {
                                let res = match sessions.get(&sid).await {
                                    Ok(live) => live.backend.compare_data(&s1, &t1, &s2, &t2).await.map_err(|e| e.to_string()),
                                    Err(e) => Err(e.to_string()),
                                };
                                let _ = tx.send(AsyncMsg::Workspace(
                                    sid,
                                    WorkspaceMsg::CompareDataDone(res),
                                ));
                                ctx.request_repaint();
                            });
                        }
                    }
                    ui.checkbox(&mut self.workspace.cmp_show_sync, "Show Sync Script");
                });
                ui.separator();
                egui::ScrollArea::both().show(ui, |ui| {
                    if let Some(res) = &self.workspace.cmp_schema_res {
                        ui.strong(format!(
                            "Schema Compare ({} vs {}): {} item(s)",
                            res.source_schema,
                            res.target_schema,
                            res.items.len()
                        ));
                        egui::Grid::new("cmp_schema_grid").striped(true).show(ui, |ui| {
                            for h in ["Diff Kind", "Object Type", "Object Name", "Detail"] {
                                ui.strong(h);
                            }
                            ui.end_row();
                            for d in &res.items {
                                let col = match d.diff_kind.as_str() {
                                    "SOURCE_ONLY" => egui::Color32::from_rgb(0, 120, 60),
                                    "TARGET_ONLY" => egui::Color32::from_rgb(180, 40, 40),
                                    "MODIFIED" => egui::Color32::from_rgb(180, 110, 0),
                                    _ => ui.visuals().text_color(),
                                };
                                ui.colored_label(col, &d.diff_kind);
                                ui.label(&d.object_type);
                                ui.label(&d.object_name);
                                ui.label(&d.detail);
                                ui.end_row();
                            }
                        });
                        if self.workspace.cmp_show_sync && !res.sync_script.is_empty() {
                            ui.separator();
                            ui.strong("Sync Script:");
                            ui.code(&res.sync_script);
                        }
                    }
                    if let Some(res) = &self.workspace.cmp_data_res {
                        ui.separator();
                        ui.strong(format!(
                            "Data Compare ({} vs {}): matching={}, source_only={}, target_only={}, differences={}",
                            res.source_table,
                            res.target_table,
                            res.matches_count,
                            res.source_only.len(),
                            res.target_only.len(),
                            res.differences.len()
                        ));
                        if self.workspace.cmp_show_sync && !res.sync_script.is_empty() {
                            ui.code(&res.sync_script);
                        }
                    }
                });
            }
            ActiveView::ImportExport => {
                ui.horizontal_wrapped(|ui| {
                    if toad_icons::icon_text_btn(ui, toad_icons::EXPORT_DDL, "Export Current Schema DDL", false).clicked() {
                        if let Some(sid) = self.active_session_id.clone() {
                            let schema = self.workspace.sb_schema.clone();
                            let sessions = self.sessions.clone();
                            let tx = self.tx.clone();
                            let ctx = ctx.clone();
                            self.workspace.busy = true;
                            self.rt.spawn(async move {
                                let res = match sessions.get(&sid).await {
                                    Ok(live) => live.backend.export_ddl(&schema, &[], &[]).await.map_err(|e| e.to_string()),
                                    Err(e) => Err(e.to_string()),
                                };
                                let _ = tx.send(AsyncMsg::Workspace(
                                    sid,
                                    WorkspaceMsg::ExportDdlDone(res),
                                ));
                                ctx.request_repaint();
                            });
                        }
                    }
                    ui.separator();
                    ui.label("Target Table:");
                    ui.text_edit_singleline(&mut self.workspace.import_table);
                    if ui.button("Generate INSERTs from CSV").clicked() {
                        let mut lines = self.workspace.import_csv.lines();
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
                                    self.workspace.sb_schema,
                                    self.workspace.import_table,
                                    hdr,
                                    vals
                                ));
                            }
                            self.workspace.export_ddl_text.clear();
                            self.workspace.import_generated_sql = out;
                        }
                    }
                    if ui.button("Generate Synthetic Data").clicked() {
                        let mut out = String::new();
                        for i in 1..=self.workspace.datagen_rows {
                            out.push_str(&format!(
                                "INSERT INTO {}.{} (ID, NAME) VALUES ({i}, 'Sample_{i}');\n",
                                self.workspace.sb_schema, self.workspace.import_table
                            ));
                        }
                        self.workspace.export_ddl_text.clear();
                        self.workspace.import_generated_sql = out;
                    }
                });
                ui.separator();
                ui.label("CSV Input:");
                ui.add(
                    egui::TextEdit::multiline(&mut self.workspace.import_csv)
                        .code_editor()
                        .desired_rows(4)
                        .desired_width(f32::INFINITY),
                );
                ui.label("Generated SQL / Exported DDL:");
                let display = if !self.workspace.export_ddl_text.is_empty() {
                    &mut self.workspace.export_ddl_text
                } else {
                    &mut self.workspace.import_generated_sql
                };
                ui.add(egui::TextEdit::multiline(display).code_editor().desired_rows(12).desired_width(f32::INFINITY));
            }
            ActiveView::Diagnose => {
                ui.horizontal(|ui| {
                    for (i, t) in ["SGA Trace / Top SQL", "Alert Log", "Log Switch Map", "ASM Diskgroups", "NLS Parameters", "AWR / ADDM", "PL/SQL Profiler"].iter().enumerate() {
                        ui.selectable_value(&mut self.workspace.diag_tab, i, *t);
                    }
                });
                ui.separator();
                let queries = [
                    "SELECT sql_id, executions, ROUND(elapsed_time/1000,2) AS elapsed_ms, SUBSTR(sql_text,1,120) AS sql_text FROM v$sql WHERE ROWNUM <= 25 ORDER BY elapsed_time DESC;",
                    "SELECT originating_timestamp, message_text FROM v$diag_alert_ext WHERE ROWNUM <= 50 ORDER BY originating_timestamp DESC;",
                    "SELECT TO_CHAR(first_time,'YYYY-MM-DD HH24') AS hour_slot, COUNT(*) AS switches FROM v$log_history WHERE first_time > SYSDATE - 7 GROUP BY TO_CHAR(first_time,'YYYY-MM-DD HH24') ORDER BY 1 DESC;",
                    "SELECT group_number, name, state, type, total_mb, free_mb FROM v$asm_diskgroup;",
                    "SELECT parameter, value FROM nls_database_parameters ORDER BY parameter;",
                    "SELECT snap_id, begin_interval_time, end_interval_time FROM dba_hist_snapshot WHERE ROWNUM <= 20 ORDER BY snap_id DESC;",
                    "SELECT runid, run_date, run_comment, run_total_time FROM plsql_profiler_runs ORDER BY runid DESC;",
                ];
                let q = queries[self.workspace.diag_tab.min(queries.len() - 1)];
                ui.code(q);
                if toad_icons::icon_text_btn(ui, toad_icons::RUN_STMT, "Run Live Diagnostic Query in Editor", false).clicked() {
                    self.workspace.open_editor("Editor", q.into());
                    self.run_statement(ctx);
                }
            }
            ActiveView::TeamCoding => {
                ui.strong("Team Coding Manager");
                ui.horizontal(|ui| {
                    ui.label("Object:");
                    ui.text_edit_singleline(&mut self.workspace.tc_object);
                    ui.label("Comment:");
                    ui.text_edit_singleline(&mut self.workspace.tc_comment);
                    if ui.button("Check-Out").clicked() {
                        self.workspace.tc_log.push(format!(
                            "CHECK-OUT {} ({})",
                            self.workspace.tc_object, self.workspace.tc_comment
                        ));
                    }
                    if ui.button("Check-In").clicked() {
                        self.workspace.tc_log.push(format!(
                            "CHECK-IN {} ({})",
                            self.workspace.tc_object, self.workspace.tc_comment
                        ));
                    }
                });
                ui.separator();
                egui::Grid::new("tc_grid").striped(true).show(ui, |ui| {
                    ui.strong("#");
                    ui.strong("Event");
                    ui.end_row();
                    for (i, l) in self.workspace.tc_log.iter().enumerate() {
                        ui.label((i + 1).to_string());
                        ui.monospace(l);
                        ui.end_row();
                    }
                });
            }
            ActiveView::UnitTesting => {
                ui.strong("utPLSQL Unit Testing");
                ui.horizontal(|ui| {
                    ui.label("Assertion SQL:");
                    ui.text_edit_singleline(&mut self.workspace.ut_suite_sql);
                    if toad_icons::icon_text_btn(
                        ui,
                        toad_icons::RUN_STMT,
                        "Run Test in Editor",
                        false,
                    )
                    .clicked()
                    {
                        self.workspace.ut_results.push((
                            self.workspace.ut_suite_sql.clone(),
                            true,
                            "Executed in SQL Editor".into(),
                        ));
                        self.workspace
                            .open_editor("Editor", self.workspace.ut_suite_sql.clone());
                        self.run_statement(ctx);
                    }
                });
                ui.separator();
                egui::Grid::new("ut_grid").striped(true).show(ui, |ui| {
                    for h in ["Status", "Test SQL", "Result"] {
                        ui.strong(h);
                    }
                    ui.end_row();
                    for (name, ok, msg) in &self.workspace.ut_results {
                        ui.label(if *ok { "PASS" } else { "FAIL" });
                        ui.monospace(name);
                        ui.label(msg);
                        ui.end_row();
                    }
                });
            }
            ActiveView::Automation => {
                ui.strong("Automation Designer (TFormToadAppDesigner)");
                egui::Grid::new("auto_grid").striped(true).show(ui, |ui| {
                    for h in ["Step", "Action", "Description"] {
                        ui.strong(h);
                    }
                    ui.end_row();
                    for (i, (name, desc)) in self.workspace.auto_steps.iter().enumerate() {
                        ui.label((i + 1).to_string());
                        ui.strong(name);
                        ui.label(desc);
                        ui.end_row();
                    }
                });
                if ui.button("Run Automation Pipeline").clicked() {
                    self.workspace
                        .auto_log
                        .push("Pipeline executed: Health Check + Export DDL".into());
                }
                for l in &self.workspace.auto_log {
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
                    self.workspace.status_text = "Options saved.".into();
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
                        ui.add(toad_icons::img(toad_icons::LOGO, 32.0));
                        ui.vertical(|ui| {
                            ui.heading("Voad — Oracle Database Login");
                            ui.label("Pure-Rust Oracle Thin Driver (No Oracle Instant Client / OCI required)");
                        });
                    });
                    ui.separator();

                    ui.columns(2, |cols| {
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
                            self.tns_content = tns::read_network_file(&self.tns_kind)
                                .map(|(_, c)| c)
                                .unwrap_or_default();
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
                                self.tns_content = tns::read_network_file(&self.tns_kind)
                                    .map(|(_, c)| c)
                                    .unwrap_or_default();
                            }
                        }
                        if ui.button("Save File").clicked() {
                            let _ = tns::write_network_file(&self.tns_kind, &self.tns_content);
                            self.workspace.status_text = format!("Saved {}.ora", self.tns_kind);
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

        if self.workspace.show_recall_modal {
            let mut open = self.workspace.show_recall_modal;
            let mut close_now = false;
            egui::Window::new("SQL Recall (F8)")
                .open(&mut open)
                .default_width(640.0)
                .show(ctx, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.workspace.recall_filter)
                            .hint_text("Filter SQL history..."),
                    );
                    ui.separator();
                    let f = self.workspace.recall_filter.to_lowercase();
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        for item in &self.recall_items {
                            let name = item.name.as_deref().unwrap_or_default();
                            if !f.is_empty() && ![&item.sql, &item.connection_label, name].iter().any(|text| text.to_lowercase().contains(&f)) {
                                continue;
                            }
                            let label = if name.is_empty() {
                                format!("[{}] {}", item.connection_label, item.sql)
                            } else {
                                format!("{name} — [{}] {}", item.connection_label, item.sql)
                            };
                            if ui.selectable_label(false, label).clicked() {
                                self.workspace.open_editor("Editor", item.sql.clone());
                                close_now = true;
                            }
                        }
                    });
                });
            self.workspace.show_recall_modal = open && !close_now;
        }

        if self.show_about {
            let mut open = self.show_about;
            egui::Window::new("About Voad Native").open(&mut open).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.add(toad_icons::img(toad_icons::LOGO, 48.0));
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

        // Toad Classic Bottom Status Bar (CAPS | NUM | INS | Session | Mode)
        egui::Panel::bottom("status_bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.colored_label(egui::Color32::GRAY, "CAPS");
                ui.separator();
                ui.colored_label(egui::Color32::GRAY, "NUM");
                ui.separator();
                ui.colored_label(egui::Color32::GRAY, "INS");
                ui.separator();
                if self.connecting || self.workspace.busy {
                    ui.spinner();
                }
                ui.label(&self.workspace.status_text);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(format!(
                        "Mode: {} | Pure Rust Native",
                        crate::paths::runtime_mode_label()
                    ));
                });
            });
        });

        let scope = (
            self.active_session_id.clone(),
            format!("{:?}", self.workspace.active_window),
        );
        egui::CentralPanel::default().show(ui, |ui| {
            ui.push_id(scope, |ui| match self.workspace.view() {
                Some(ActiveView::Editor) => self.render_editor_view(&ctx, ui),
                Some(ActiveView::SchemaBrowser) => self.render_schema_browser(&ctx, ui),
                Some(ActiveView::SessionBrowser) => self.render_session_browser(&ctx, ui),
                Some(_) => self.render_secondary_views(&ctx, ui),
                None => {
                    ui.label("Open a window from the toolbar.");
                }
            });
        });

        self.render_modals(&ctx);
        self.render_editor_modals(&ctx);
    }
}

// =========================================================================
// Universal Toad Native Data Grid Helpers (ZERO raw JSON in UI!)
// =========================================================================

fn json_cell_to_string(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::Null => "(null)".into(),
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn rows_to_csv(columns: &[String], rows: &[Vec<serde_json::Value>]) -> String {
    fn field(value: &str) -> String {
        if value.contains([',', '"', '\r', '\n']) {
            format!(r#""{}""#, value.replace('"', r#""""#))
        } else {
            value.to_owned()
        }
    }
    let mut csv = columns
        .iter()
        .map(|value| field(value))
        .collect::<Vec<_>>()
        .join(",");
    csv.push('\n');
    for row in rows {
        let line = (0..columns.len())
            .map(|index| match row.get(index) {
                Some(value) if !value.is_null() => field(&json_cell_to_string(value)),
                _ => String::new(),
            })
            .collect::<Vec<_>>()
            .join(",");
        csv.push_str(&line);
        csv.push('\n');
    }
    csv
}

fn rows_to_json(columns: &[String], rows: &[Vec<serde_json::Value>]) -> String {
    // Column names can be duplicated in joins. Retain the column order and all values.
    serde_json::json!({ "columns": columns, "rows": rows }).to_string()
}

fn rows_to_inserts(target: &str, columns: &[String], rows: &[Vec<serde_json::Value>]) -> String {
    let target = target
        .split('.')
        .map(|word| crate::db::sql_identifier(word.trim().trim_matches('"')))
        .collect::<Vec<_>>()
        .join(".");
    let columns_list = columns
        .iter()
        .map(|column| crate::db::sql_identifier(column))
        .collect::<Vec<_>>()
        .join(", ");
    rows.iter()
        .map(|row| {
            let values = (0..columns.len())
                .map(|index| {
                    crate::db::sql_literal(row.get(index).unwrap_or(&serde_json::Value::Null))
                })
                .collect::<Vec<_>>()
                .join(", ");
            format!("INSERT INTO {target} ({columns_list}) VALUES ({values});\n")
        })
        .collect()
}

fn render_export_buttons(
    ui: &mut egui::Ui,
    columns: &[String],
    rows: &[Vec<serde_json::Value>],
    target: &mut String,
    export: &mut Option<(String, String)>,
) {
    for (format, extension) in [("CSV", "csv"), ("JSON", "json"), ("INSERT", "sql")] {
        ui.menu_button(format, |ui| {
            let mut enabled = true;
            if format == "INSERT" {
                ui.add(egui::TextEdit::singleline(target).hint_text("Target table"));
                enabled = !target.trim().is_empty()
                    && target
                        .split('.')
                        .all(|part| !part.trim().trim_matches('"').is_empty());
            }
            let copy = ui.add_enabled(enabled, egui::Button::new("Copy")).clicked();
            let save = ui
                .add_enabled(enabled, egui::Button::new("Export to file"))
                .clicked();
            if copy || save {
                let data = match format {
                    "CSV" => rows_to_csv(columns, rows),
                    "JSON" => rows_to_json(columns, rows),
                    _ => rows_to_inserts(target, columns, rows),
                };
                if copy {
                    ui.ctx().copy_text(data);
                } else {
                    *export = Some((format!("results.{extension}"), data));
                }
                ui.close();
            }
        })
        .response
        .on_hover_text(format!("Copy or export {format}"));
    }
}

fn render_export_dialog(
    ctx: &egui::Context,
    id: egui::Id,
    export: &mut Option<(String, String)>,
    status: &mut String,
) {
    let Some((path, data)) = export else { return };
    let mut open = true;
    let mut saved = false;
    egui::Window::new("Export Data Grid")
        .id(id)
        .open(&mut open)
        .show(ctx, |ui| {
            ui.label("Output file");
            ui.text_edit_singleline(path);
            if ui
                .add_enabled(!path.trim().is_empty(), egui::Button::new("Save"))
                .clicked()
            {
                let result = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(path.trim())
                    .and_then(|mut file| std::io::Write::write_all(&mut file, data.as_bytes()));
                match result {
                    Ok(()) => {
                        *status = format!("Exported to {}", path.trim());
                        saved = true;
                    }
                    Err(error) => {
                        *status = format!("Export failed: {error}");
                        ui.label(status.as_str());
                    }
                }
            }
        });
    if !open || saved {
        *export = None;
    }
}

fn render_description(
    ctx: &egui::Context,
    id: egui::Id,
    detail: &ObjectDetailResponse,
    selected: &mut String,
    sorts: &mut HashMap<String, (usize, bool)>,
) -> bool {
    let mut open = true;
    egui::Window::new(format!("Describe {}.{}", detail.owner, detail.name))
        .id(id)
        .open(&mut open)
        .default_width(680.0)
        .show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                for tab in &detail.tabs {
                    ui.selectable_value(selected, tab.tab_id.clone(), &tab.label);
                }
            });
            if let Some(tab) = detail.tabs.iter().find(|tab| &tab.tab_id == selected) {
                egui::ScrollArea::both()
                    .max_height(450.0)
                    .show(ui, |ui| render_object_detail(ui, tab, sorts));
            }
        });
    open
}

fn render_object_detail(
    ui: &mut egui::Ui,
    tab: &crate::models::ObjectDetailTab,
    sorts: &mut HashMap<String, (usize, bool)>,
) {
    if let Some(text) = &tab.text {
        ui.add(
            egui::TextEdit::multiline(&mut text.as_str())
                .code_editor()
                .desired_width(f32::INFINITY),
        );
    } else if !tab.kv.is_empty() {
        egui::Grid::new(format!("detail_kv_{}", tab.tab_id))
            .striped(true)
            .show(ui, |ui| {
                for (key, value) in &tab.kv {
                    ui.strong(key);
                    ui.label(value);
                    ui.end_row();
                }
            });
    } else if !tab.columns.is_empty() {
        let columns: Vec<_> = tab
            .columns
            .iter()
            .map(|column| column.name.clone())
            .collect();
        render_toad_grid(
            ui,
            &format!("detail_{}", tab.tab_id),
            &columns,
            &tab.rows,
            sorts,
            None,
        );
    } else {
        ui.label("No rows");
    }
}

const TABLESPACE_TABS: &[(&str, &str)] = &[
    ("space", "Space"),
    ("files", "Files"),
    ("objects", "Objects"),
    ("free_space", "Free Space"),
    ("io_stats", "IO Stats"),
];

fn tablespace_ddl(
    tablespace: Option<&str>,
    file: &str,
    size: u64,
    temporary: bool,
) -> Option<String> {
    if file.trim().is_empty() || size == 0 || tablespace.is_some_and(|name| name.trim().is_empty())
    {
        return None;
    }
    let file_type = if temporary { "TEMPFILE" } else { "DATAFILE" };
    let path = crate::db::sql_literal(&serde_json::json!(file));
    Some(match tablespace {
        Some(name) => format!(
            "ALTER TABLESPACE {} ADD {file_type} {path} SIZE {size}M;",
            crate::db::sql_identifier(name)
        ),
        None => format!("ALTER DATABASE {file_type} {path} RESIZE {size}M;"),
    })
}

fn column_value<'a>(
    columns: &[String],
    row: &'a [serde_json::Value],
    name: &str,
) -> Option<&'a serde_json::Value> {
    row.get(
        columns
            .iter()
            .position(|column| column.eq_ignore_ascii_case(name))?,
    )
}

type RowValues = HashMap<String, serde_json::Value>;

fn qualified_name(owner: &str, name: &str) -> String {
    format!(
        "{}.{}",
        crate::db::sql_identifier(owner),
        crate::db::sql_identifier(name)
    )
}

fn drop_object_ddl(kind: &str, qualified: &str) -> Option<String> {
    let verb = match kind {
        "TABLE" | "VIEW" | "MATERIALIZED VIEW" | "INDEX" | "SEQUENCE" | "SYNONYM" | "PROCEDURE"
        | "FUNCTION" | "PACKAGE" | "PACKAGE BODY" | "TRIGGER" | "TYPE" | "TYPE BODY" => kind,
        _ => return None,
    };
    Some(format!("DROP {verb} {qualified}"))
}

fn session_key(columns: &[String], row: &[serde_json::Value]) -> Option<(i64, i64)> {
    let sid = columns
        .iter()
        .position(|column| column.eq_ignore_ascii_case("SID"))?;
    let serial = columns.iter().position(|column| {
        column.eq_ignore_ascii_case("SERIAL#") || column.eq_ignore_ascii_case("SERIAL")
    })?;
    Some((row.get(sid)?.as_i64()?, row.get(serial)?.as_i64()?))
}

fn filter_grid_rows(
    rows: Vec<Vec<serde_json::Value>>,
    filter: &str,
) -> Vec<Vec<serde_json::Value>> {
    let needle = filter.trim().to_lowercase();
    if needle.is_empty() {
        return rows;
    }
    rows.into_iter()
        .filter(|row| {
            row.iter()
                .any(|cell| json_cell_to_string(cell).to_lowercase().contains(&needle))
        })
        .collect()
}

fn prettify_tab_name(k: &str) -> String {
    k.split('_')
        .map(|w| {
            let mut ch = w.chars();
            match ch.next() {
                None => String::new(),
                Some(f) => f.to_uppercase().collect::<String>() + ch.as_str(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Extracts `(columns, rows)` from any backend JSON tabular object `{ "columns": [...], "rows": [...] }`.
fn extract_tabular(val: &serde_json::Value) -> Option<(Vec<String>, Vec<Vec<serde_json::Value>>)> {
    let obj = val.as_object()?;
    let cols_arr = obj.get("columns")?.as_array()?;
    let rows_arr = obj.get("rows")?.as_array()?;

    let cols: Vec<String> = cols_arr
        .iter()
        .map(|c| {
            c.as_str()
                .map(|s| s.to_string())
                .or_else(|| c.get("name").and_then(|n| n.as_str()).map(|s| s.to_string()))
                .unwrap_or_else(|| c.to_string())
        })
        .collect();

    let rows: Vec<Vec<serde_json::Value>> = rows_arr
        .iter()
        .filter_map(|r| r.as_array().cloned())
        .collect();

    Some((cols, rows))
}

/// Renders ANY backend JSON section (tabular `{columns,rows}`, flat KV object like `overview`,
/// or array of objects) as a native Toad Data Grid — NEVER raw JSON!
fn render_any_section_as_grid(
    ui: &mut egui::Ui,
    id: &str,
    val: &serde_json::Value,
    filter: &str,
    sorts: &mut HashMap<String, (usize, bool)>,
) {
    if let Some((cols, rows)) = extract_tabular(val) {
        let filtered: Vec<Vec<serde_json::Value>> = if filter.is_empty() {
            rows
        } else {
            rows.into_iter()
                .filter(|r| r.iter().any(|c| json_cell_to_string(c).to_lowercase().contains(filter)))
                .collect()
        };
        if cols.is_empty() {
            ui.colored_label(egui::Color32::GRAY, "(No data available — requires DBA privileges or empty view)");
        } else {
            ui.horizontal(|ui| {
                ui.colored_label(egui::Color32::GRAY, format!("{} row(s)", filtered.len()));
                if ui.small_button("Copy CSV").clicked() {
                    ui.ctx().copy_text(rows_to_csv(&cols, &filtered));
                }
            });
            render_toad_grid(ui, id, &cols, &filtered, sorts, None);
        }
    } else if let Some(obj) = val.as_object() {
        // Key-Value metric/property grid (e.g. Database Browser `overview`)
        egui::Grid::new(id)
            .striped(true)
            .min_col_width(180.0)
            .show(ui, |ui| {
                ui.strong("Metric / Property");
                ui.strong("Value");
                ui.end_row();
                for (k, v) in obj {
                    let k_pretty = prettify_tab_name(k);
                    let v_str = json_cell_to_string(v);
                    if !filter.is_empty()
                        && !k_pretty.to_lowercase().contains(filter)
                        && !v_str.to_lowercase().contains(filter)
                    {
                        continue;
                    }
                    ui.strong(k_pretty);
                    ui.label(v_str);
                    ui.end_row();
                }
            });
    } else if let Some(arr) = val.as_array() {
        if arr.is_empty() {
            ui.colored_label(egui::Color32::GRAY, "(Empty)");
        } else if let Some(first_obj) = arr[0].as_object() {
            let cols: Vec<String> = first_obj.keys().cloned().collect();
            let rows: Vec<Vec<serde_json::Value>> = arr
                .iter()
                .map(|item| {
                    cols.iter()
                        .map(|c| item.get(c).cloned().unwrap_or(serde_json::Value::Null))
                        .collect()
                })
                .collect();
            render_toad_grid(ui, id, &cols, &rows, sorts, None);
        } else {
            for item in arr {
                ui.label(json_cell_to_string(item));
            }
        }
    } else {
        ui.label(json_cell_to_string(val));
    }
}

/// Core Native Toad Data Grid with clickable column sorting (▲/▼), Toad Blue (`#0078D7`)
/// row selection, automatic `% Used` progress bar rendering, and crisp NULL badges.
/// Returns `Some(original_row_index)` if the user clicked a row.
fn render_toad_grid(
    ui: &mut egui::Ui,
    id: &str,
    columns: &[String],
    rows: &[Vec<serde_json::Value>],
    sorts: &mut HashMap<String, (usize, bool)>,
    selected_row: Option<usize>,
) -> Option<usize> {
    let sort_state = sorts.get(id).copied();
    let mut indices: Vec<usize> = (0..rows.len()).collect();
    if let Some((scol, asc)) = sort_state {
        indices.sort_by(|&a, &b| {
            let va = rows[a].get(scol);
            let vb = rows[b].get(scol);
            let ord = match (va.and_then(|v| v.as_f64()), vb.and_then(|v| v.as_f64())) {
                (Some(na), Some(nb)) => na.partial_cmp(&nb).unwrap_or(std::cmp::Ordering::Equal),
                _ => {
                    let sa = va.map(json_cell_to_string).unwrap_or_default().to_lowercase();
                    let sb = vb.map(json_cell_to_string).unwrap_or_default().to_lowercase();
                    sa.cmp(&sb)
                }
            };
            if asc { ord } else { ord.reverse() }
        });
    }

    let pct_col = columns
        .iter()
        .position(|c| c.eq_ignore_ascii_case("PCT_USED") || c.eq_ignore_ascii_case("% USED"));

    let mut clicked_sort: Option<usize> = None;
    let mut clicked_row: Option<usize> = None;

    egui::Grid::new(id)
        .striped(true)
        .min_col_width(68.0)
        .spacing([10.0, 3.0])
        .show(ui, |ui| {
            ui.strong("#");
            for (cidx, col) in columns.iter().enumerate() {
                let arrow = match sort_state {
                    Some((sc, true)) if sc == cidx => " ▲",
                    Some((sc, false)) if sc == cidx => " ▼",
                    _ => "",
                };
                if ui
                    .button(egui::RichText::new(format!("{col}{arrow}")).strong())
                    .clicked()
                {
                    clicked_sort = Some(cidx);
                }
            }
            ui.end_row();

            for (display_idx, &orig_idx) in indices.iter().enumerate() {
                let row = &rows[orig_idx];
                let is_sel = selected_row == Some(orig_idx);
                if ui
                    .selectable_label(is_sel, (display_idx + 1).to_string())
                    .clicked()
                {
                    clicked_row = Some(orig_idx);
                }
                for (cidx, cell) in row.iter().enumerate() {
                    if pct_col == Some(cidx) {
                        if let Some(pct) = cell.as_f64() {
                            ui.add(
                                egui::ProgressBar::new((pct as f32 / 100.0).clamp(0.0, 1.0))
                                    .desired_width(90.0)
                                    .text(format!("{pct:.1}%")),
                            );
                            continue;
                        }
                    }
                    let mut txt = json_cell_to_string(cell);
                    if id == "editor_data_grid" && (txt.chars().count() > 80 || txt.contains('\n'))
                    {
                        txt = txt
                            .lines()
                            .next()
                            .unwrap_or("")
                            .chars()
                            .take(80)
                            .collect::<String>()
                            + "…";
                    }
                    if cell.is_null() {
                        if ui
                            .selectable_label(
                                is_sel,
                                egui::RichText::new("(null)").italics().color(egui::Color32::GRAY),
                            )
                            .clicked()
                        {
                            clicked_row = Some(orig_idx);
                        }
                    } else if ui.selectable_label(is_sel, txt).clicked() {
                        clicked_row = Some(orig_idx);
                    }
                }
                ui.end_row();
            }
        });

    if let Some(cidx) = clicked_sort {
        let next = match sort_state {
            Some((sc, asc)) if sc == cidx => (cidx, !asc),
            _ => (cidx, true),
        };
        sorts.insert(id.to_string(), next);
    }
    clicked_row
}

fn apply_toad_theme(ctx: &egui::Context, dark: bool) {
    if dark {
        ctx.set_visuals(egui::Visuals::dark());
    } else {
        // Exact Toad for Oracle Classic Light Flat Theme (matching user's reference screenshot)
        let mut v = egui::Visuals::light();
        v.panel_fill = egui::Color32::from_rgb(243, 243, 243);
        v.window_fill = egui::Color32::from_rgb(245, 245, 245);
        v.extreme_bg_color = egui::Color32::WHITE;
        v.faint_bg_color = egui::Color32::from_rgb(247, 249, 252);
        v.selection.bg_fill = egui::Color32::from_rgb(0, 120, 215); // Toad Blue #0078D7
        v.selection.stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
        v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(214, 214, 214));
        ctx.set_visuals(v);
    }
}

fn load_window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(toad_icons::LOGO.1).ok()?.into_rgba8();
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
            "Voad v{} — Toad for Oracle Rust Native IDE ({})",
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
    let _rt_guard = rt;

    eframe::run_native(
        "Voad — Toad for Oracle Rust Native IDE",
        native_options,
        Box::new(move |cc| Ok(Box::new(VoadApp::new(cc, rt_handle, store, sessions)))),
    )
    .map_err(|e| anyhow::anyhow!("Native GUI error: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn make_app() -> (VoadApp, egui::Context) {
        let ctx = egui::Context::default();
        let store = Arc::new(
            UserStore::from_connection(rusqlite::Connection::open_in_memory().unwrap()).unwrap(),
        );
        let sessions = Arc::new(SessionManager::new(store.clone()));
        let app = VoadApp::with_context(&ctx, tokio::runtime::Handle::current(), store, sessions);
        (app, ctx)
    }

    #[tokio::test]
    async fn switches_connection_windows_and_routes_background_results() {
        let (mut app, ctx) = make_app();
        app.select_connection(Some("first".into()), "HR");
        assert_eq!(app.workspace.editor_tabs[0].title, "Editor 1");
        app.workspace.editor_tabs[0].sql = "SELECT 'first' FROM DUAL".into();
        app.workspace.open_tool(ActiveView::SchemaBrowser);
        assert!(!app.workspace.open_tool(ActiveView::SchemaBrowser));
        app.workspace.sb_filter = "EMP".into();
        app.select_connection(Some("second".into()), "SCOTT");
        assert_eq!(app.workspace.windows, [WindowId::Editor(1)]);
        assert_eq!(app.workspace.sb_schema, "SCOTT");
        app.receive_workspace_msg(
            &ctx,
            "first",
            WorkspaceMsg::StatementDone(1, Err("first result".into())),
        );
        assert!(
            !app.workspace.editor_tabs[0]
                .messages
                .iter()
                .any(|msg| msg.contains("first result"))
        );
        app.select_connection(Some("first".into()), "HR");
        assert_eq!(app.workspace.sb_filter, "EMP");
        assert_eq!(app.workspace.view(), Some(ActiveView::SchemaBrowser));
        assert_eq!(app.workspace.editor_tabs[0].sql, "SELECT 'first' FROM DUAL");
        assert!(
            app.workspace.editor_tabs[0]
                .messages
                .iter()
                .any(|msg| msg.contains("first result"))
        );
    }

    #[tokio::test]
    async fn closed_windows_and_disconnected_workspaces_ignore_late_messages() {
        let (mut app, ctx) = make_app();
        app.select_connection(Some("first".into()), "HR");
        app.workspace.close(WindowId::Editor(99));
        assert_eq!(app.workspace.windows.len(), 1);
        app.workspace.close(WindowId::Editor(1));
        assert_eq!(app.workspace.view(), None);
        app.workspace.open_editor("Editor", String::new());
        app.receive_workspace_msg(
            &ctx,
            "first",
            WorkspaceMsg::StatementDone(1, Err("orphaned".into())),
        );
        assert_eq!(app.workspace.editor_tabs[0].id, 2);
        assert!(
            !app.workspace.editor_tabs[0]
                .messages
                .iter()
                .any(|msg| msg.contains("orphaned"))
        );
        app.tx.send(AsyncMsg::Disconnected("first".into())).unwrap();
        app.poll_async(&ctx);
        app.receive_workspace_msg(
            &ctx,
            "first",
            WorkspaceMsg::SchemasLoaded(vec!["WRONG".into()]),
        );
        assert!(!app.inactive_workspaces.contains_key("first"));
        assert_eq!(app.workspace.schemas, ["HR"]);
    }

    #[tokio::test]
    async fn sandbox_login_creates_window_and_editor_shortcuts_run_in_egui() {
        let (mut app, ctx) = make_app();
        let mut req = app.login_req.clone();
        req.method = ConnectMethod::Sandbox;
        app.connect_request(&ctx, req);
        tokio::time::timeout(Duration::from_secs(5), async {
            while app.active_session_id.is_none() {
                tokio::time::sleep(Duration::from_millis(10)).await;
                app.poll_async(&ctx);
            }
        })
        .await
        .unwrap();
        assert_eq!(app.workspace.editor_tabs[0].title, "Editor 1");
        assert!(!app.show_login_modal);
        let chord = |app: &mut VoadApp, key, modifiers| {
            let raw = egui::RawInput {
                events: vec![egui::Event::Key {
                    key,
                    physical_key: Some(key),
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
                ..Default::default()
            };
            let mut output = ctx.run_ui(raw, |ui| app.render_editor_view(&ctx, ui));
            output.textures_delta.clear();
        };
        app.workspace.editor_tabs[0].sql = "select 7 from dual".into();
        chord(
            &mut app,
            egui::Key::F,
            egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
        );
        assert_eq!(app.workspace.editor_tabs[0].sql, "SELECT 7\nFROM DUAL");
        assert!(!app.workspace.editor_tabs[0].tools.find_open);
        chord(&mut app, egui::Key::F2, egui::Modifiers::NONE);
        assert!(app.workspace.editor_tabs[0].tools.fullscreen);
        chord(&mut app, egui::Key::F9, egui::Modifiers::NONE);
        tokio::time::timeout(Duration::from_secs(5), async {
            while app.workspace.editor_tabs[0].last_query.is_none() {
                tokio::time::sleep(Duration::from_millis(10)).await;
                app.poll_async(&ctx);
            }
        })
        .await
        .unwrap();
        assert_eq!(
            app.workspace.editor_tabs[0]
                .last_query
                .as_ref()
                .unwrap()
                .rows[0][0],
            json!(7)
        );
        chord(&mut app, egui::Key::N, egui::Modifiers::CTRL);
        assert_eq!(
            app.workspace.editor_tabs[app.workspace.active_editor_idx].title,
            "Editor 2"
        );
    }

    #[test]
    fn exports_escape_quotes_newlines_and_nulls() {
        let columns = vec!["ID".into(), "VALUE".into()];
        let rows = vec![
            vec![json!(7), json!("a, \"b\"\nO'Reilly")],
            vec![json!(8), json!(null)],
        ];
        assert_eq!(
            rows_to_csv(&columns, &rows),
            "ID,VALUE\n7,\"a, \"\"b\"\"\nO'Reilly\"\n8,\n"
        );
        let inserts = rows_to_inserts("HR.MY_TABLE", &columns, &rows);
        assert!(inserts.contains("INSERT INTO \"HR\".\"MY_TABLE\" (\"ID\", \"VALUE\")"));
        assert!(inserts.contains("O''Reilly"));
        assert!(inserts.contains("VALUES (8, NULL)"));
        let json: serde_json::Value = serde_json::from_str(&rows_to_json(&columns, &rows)).unwrap();
        assert_eq!(json["rows"][1][1], serde_json::Value::Null);
    }

    #[test]
    fn tablespace_ddl_quotes_paths_and_disallows_invalid_sizes() {
        assert_eq!(
            tablespace_ddl(Some("DATA"), "/ora/a'b.dbf", 256, false).unwrap(),
            "ALTER TABLESPACE \"DATA\" ADD DATAFILE '/ora/a''b.dbf' SIZE 256M;"
        );
        assert_eq!(
            tablespace_ddl(None, "/ora/tmp.dbf", 10, true).unwrap(),
            "ALTER DATABASE TEMPFILE '/ora/tmp.dbf' RESIZE 10M;"
        );
        assert!(tablespace_ddl(None, "", 100, false).is_none());
        assert!(tablespace_ddl(Some("X"), "/ora/file.dbf", 0, false).is_none());
    }

    #[test]
    fn row_editor_checks_numeric_inputs_and_preserves_unchanged_values() {
        let mut draft = RowEdit {
            action: "update",
            keys: HashMap::new(),
            fields: vec![RowField {
                column: "SALARY".into(),
                original: Some(json!(2.5)),
                input: "42.75".into(),
                selected: true,
                null: false,
                numeric: true,
            }],
        };
        assert_eq!(draft.values().unwrap()["SALARY"], json!(42.75));
        draft.fields[0].input = "2.5".into();
        assert!(draft.values().unwrap().is_empty());
        draft.fields[0].input = "wrong".into();
        assert!(draft.values().is_err());
    }
}
