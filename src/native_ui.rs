mod completion_scope;
mod data_exchange;
mod database_menu;
mod database_menu_data;
mod database_tools;
mod design;
mod desktop_io;
mod diagnostics;
mod editor;
mod editor_grid;
mod editor_prefs;
mod editor_tools;
mod find_replace;
mod formatter_options;
mod grid_analysis;
mod insight_options;
mod login;
mod plsql_debugger;
mod query_jobs;
mod quest_optimizer;
mod rman;
mod schema_actions;
mod schema_browser;
mod schema_privileges;
mod schema_batch;
mod schema_manage;
mod schema_browser_prefs;
mod schema_design;
mod session_browser;
mod tablespaces;
mod team_coding;
mod theme;
mod toolbar;
mod workflows;
mod worksheet;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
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
    DatabaseTool,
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
            Self::DatabaseTool => (toad_icons::DIAGNOSE, "Database Tool"),
            Self::TeamCoding => (toad_icons::TEAM_CODING, "Team Coding"),
            Self::UnitTesting => (toad_icons::UTPLSQL, "utPLSQL Unit Testing"),
            Self::Automation => (toad_icons::AUTOMATION, "Automation Designer"),
            Self::Options => (toad_icons::OPTIONS, "Options"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
enum EditorBottomTab {
    DataGrid,
    Messages,
    ExplainPlan,
    ScriptOutput,
    AutoTrace,
    DbmsOutput,
    CodeAnalysis,
    QueryViewer,
}

impl EditorBottomTab {
    const ALL: [Self; 8] = [Self::Messages, Self::DataGrid, Self::AutoTrace, Self::DbmsOutput,
        Self::QueryViewer, Self::ExplainPlan, Self::ScriptOutput, Self::CodeAnalysis];

    fn label(self) -> &'static str {
        match self {
            Self::Messages => "Messages",
            Self::DataGrid => "Data Grid",
            Self::AutoTrace => "Trace",
            Self::DbmsOutput => "DBMS Output",
            Self::QueryViewer => "Query Viewer",
            Self::ExplainPlan => "Explain Plan",
            Self::ScriptOutput => "Script Output",
            Self::CodeAnalysis => "Code Analysis",
        }
    }

    fn icon(self) -> (&'static str, &'static [u8]) {
        match self {
            Self::Messages => toad_icons::ED_MESSAGES,
            Self::DataGrid => toad_icons::ED_GRID,
            Self::AutoTrace => toad_icons::ED_TRACE,
            Self::DbmsOutput => toad_icons::ED_DBMS,
            Self::QueryViewer => toad_icons::ED_QUERY_VIEWER,
            Self::ExplainPlan => toad_icons::EXPLAIN_PLAN,
            Self::ScriptOutput => toad_icons::RUN_SCRIPT,
            Self::CodeAnalysis => toad_icons::ANALYZE,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum ResultsPane {
    #[default]
    Docked,
    Collapsed,
    Hidden,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum ResultsDock {
    #[default]
    Bottom,
    Top,
    Left,
    Right,
    Floating,
}

impl ResultsDock {
    const ALL: [Self; 5] = [Self::Bottom, Self::Top, Self::Left, Self::Right, Self::Floating];
    fn label(self) -> &'static str {
        match self { Self::Bottom => "Bottom", Self::Top => "Top", Self::Left => "Left",
            Self::Right => "Right", Self::Floating => "Floating" }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EditorLeftTab {
    Navigator,
    Snippets,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
enum DocumentKind { #[default] Sql, PlSql, Text, Hex, Rman }

impl DocumentKind {
    fn label(self)->&'static str {
        match self {Self::Sql=>"SQL",Self::PlSql=>"PL/SQL",Self::Text=>"Text",Self::Hex=>"Hex",Self::Rman=>"RMAN"}
    }

    fn icon(self) -> (&'static str, &'static [u8]) {
        match self {
            Self::Sql => toad_icons::ED_SQL,
            Self::PlSql => toad_icons::ED_NEW_PLSQL,
            Self::Text => toad_icons::ED_MESSAGES,
            Self::Hex => toad_icons::ED_GRID,
            Self::Rman => toad_icons::ED_SQL,
        }
    }

    fn executable(self)->bool { matches!(self,Self::Sql|Self::PlSql) }
}

struct EditorTab {
    id: usize,
    tools: EditorControls,
    kind: DocumentKind,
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
            kind: DocumentKind::Sql,
            tools: EditorControls {saved_sql:sql.clone(), ..EditorControls::default()},
            title,
            sql,
            bottom_tab: EditorBottomTab::DataGrid,
            last_query: None,
            last_script: None,
            last_plan: None,
            last_analysis: None,
            messages: Vec::new(),
        }
    }
}

#[derive(Default)]
struct EditorControls {
    diagnostics: Vec<diagnostics::Diagnostic>,
    errors_closed: bool,
    query_id: u64,
    explain_request: u64,
    outline: worksheet::Outline,
    file_job: Option<desktop_io::Pending>,
    find_open: bool,
    focus_after_find: bool,
    find: String,
    replace: String,
    find_state: find_replace::FindDialogState,
    find_selection: editor_tools::FindSelection,
    folded_lines: std::collections::BTreeSet<usize>,
    goto: Option<String>,
    save_name: Option<String>,
    fullscreen: bool,
    fullscreen_grid: bool,
    results_pane: ResultsPane,
    results_dock: ResultsDock,
    panel_docks: HashMap<EditorBottomTab, ResultsDock>,
    pin_results: bool,
    focus_results: bool,
    open_context_menu: bool,
    rename: Option<String>,
    reset_split: bool,
    split_editor: bool,
    secondary_focused: bool,
    verify_running: bool,
    rman_running: bool,
    rman_confirm: bool,
    completion: Option<editor_tools::Completion>,
    completion_token: usize,
    completion_loading: bool,
    completion_ignore_aliases: bool,
    describe: Option<ObjectDetailResponse>,
    quick_describe: Option<String>,
    bookmarks: [Option<usize>; 10],
    describe_tab: String,
    long_value: Option<String>,
    export_file: Option<(String, String)>,
    insert_target: String,
    grid_fetch: editor_grid::FetchState,
    grid_row: usize,
    grid_col: usize,
    grid_filter: String,
    grid_view: editor_grid::GridView,
    grid_anchor: Option<(usize, usize)>,
    grid_analysis: grid_analysis::Analysis,
    grid_print: Option<grid_analysis::PrintPreview>,
    grid_draft: Option<editor_grid::Draft>,
    grid_sql: Option<String>,
    grid_reload: Option<String>,
    caret_anchor: Option<egui::Pos2>,
    completion_due: Option<Instant>,
    parameter_call: Option<(Vec<String>, usize)>,
    parameters: Vec<crate::db::editor::RoutineParameter>,
    recall_preview: Option<(usize, String)>,
    navigator_open: bool,
    script_tab: String,
    saved_sql: String,
    file_path: Option<String>,
    file_dialog: Option<(bool,String)>,
    grid_order: Option<(usize, bool)>,
    grid_jump: Option<usize>,
    dbms_output_enabled: bool,
    trace_enabled: bool,
    bind_dialog: Option<(String, Vec<editor_tools::BindInput>)>,
    script_prompt: Option<(String, std::collections::BTreeMap<String,String>)>,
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

impl EditorControls {
    fn dismiss_completion(&mut self) {
        self.completion = None;
        self.completion_due = None;
        self.completion_loading = false;
        self.completion_token += 1;
    }
}

enum AsyncMsg {
    Connected(Result<ActiveSessionInfo, String>),
    LoginTestDone(Result<String, String>),
    Disconnected(String),
    TnsPingDone(String),
    Workspace(String, WorkspaceMsg),
}

enum WorkspaceMsg {
    SchemasLoaded(Vec<String>),
    StatementDone(usize, Result<QueryResult, String>),
    QueryJob(u64, query_jobs::Event),
    SpoolError(usize, u64, String),
    DatabaseTool(String,u64,Result<crate::db::database_tools::Output,String>),
    RmanDone(usize, Result<String, String>),
    DebuggerEvent(usize, crate::db::debugger::Event),
    DebuggerDone(usize, Result<(), String>),
    VerifyDone(usize, Result<(), String>),
    ExplainDone(usize, u64, Result<ExplainPlanResult, String>),
    TxMessage(Option<WindowId>, String),
    EditorCompletion(
        usize,
        String,
        usize,
        Result<Vec<crate::db::editor::Suggestion>, String>,
    ),
    EditorParameters(usize, Vec<String>, Vec<crate::db::editor::RoutineParameter>),
    EditorDescribe(usize, Result<ObjectDetailResponse, String>),
    ObjectsLoaded(usize, Result<Vec<SchemaObjectSummary>, String>),
    SchemaGridLoaded(usize, String, Result<crate::models::ObjectDetailTab, String>),
    SchemaScriptLoaded(usize, Result<String, String>),
    ObjectDetailLoaded(usize, Result<ObjectDetailResponse, String>),
    SchemaInspectionLoaded(usize, Result<QueryResult, String>),
    TableDataLoaded(usize, Result<(QueryResult, Vec<String>), String>),
    PrivilegesDone(Result<(),String>),
    SchemaChangeDone(usize, bool, Option<String>, Result<String, String>),
    CompileInvalidDone(Result<serde_json::Value, String>),
    SessionBrowser(session_browser::Message),
    SessionTuningDone(String, Result<String, String>),
    DbBrowserLoaded(Result<serde_json::Value, String>),
    TablespacesLoaded(Result<serde_json::Value, String>),
    HealthCheckDone(Result<HealthCheckRun, String>),
    ObjectSearchDone(Result<Vec<serde_json::Value>, String>),
    CompareSchemasDone(Result<SchemaCompareResult, String>),
    CompareDataDone(Result<DataCompareResult, String>),
    ExportDdlDone(Result<String, String>),
    TeamCodingDone(Result<team_coding::Response, String>),
    SchemaDesignDone(String, Result<crate::db::catalog::Catalog, String>),
    TestsDone(Result<Vec<workflows::TestResult>, String>),
    PipelineDone(Result<workflows::PipelineOutcome, String>),
}

struct ConnectionWorkspace {
    database_tools: database_tools::State,
    windows: Vec<WindowId>,
    active_window: Option<WindowId>,
    next_editor_id: usize,
    editor_schema: String,
    status_text: String,
    inactive_status: HashMap<WindowId, String>,
    busy: bool,
    grid_sorts: HashMap<String, (usize, bool)>,
    insight_cache: Arc<insight_options::Cache>,
    pending_editor_saves: std::collections::VecDeque<usize>,
    pending_editor_close: Vec<usize>,
    toolbar_layout: Option<(String, String)>,
    toolbar_layout_name: String,
    toolbar_layout_dialog: bool,
    schemas: Vec<String>,
    editor_tabs: Vec<EditorTab>,
    query_viewer: query_jobs::Viewer,
    debugger: plsql_debugger::Debugger,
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
    sb_detail: Option<Arc<ObjectDetailResponse>>,
    sb_detail_pending: Option<tokio::sync::oneshot::Sender<()>>,
    sb_detail_gate: Arc<tokio::sync::Mutex<()>>,
    sb_detail_error: Option<String>,
    sb_inspection: schema_browser::Inspection,
    sb_active_tab: String,
    sb_list_request: usize,
    sb_list_error: Option<String>,
    sb_rename: Option<String>,
    sb_manage: Option<schema_manage::Dialog>,
    sb_batch: schema_batch::Batch,
    sb_privileges: HashMap<String, schema_privileges::Draft>,
    sb_action_error: Option<String>,
    sb_object_request: usize,
    sb_data_request: usize,
    sb_data_pending: Option<tokio::sync::oneshot::Sender<()>>,
    sb_data_error: Option<String>,
    sb_where: String,
    sb_table_data: Option<(QueryResult, Vec<String>)>,
    sb_row: Option<usize>,
    sb_favorites_only: bool,
    sb_favorite_folder: String,
    sb_grid_pending: HashMap<String, tokio::sync::oneshot::Sender<()>>,
    sb_script_request: usize,
    sb_script_pending: Option<tokio::sync::oneshot::Sender<()>>,
    sb_show_ddl: bool,
    sb_describe: bool,
    sb_describe_tab: String,
    sb_confirmation: Option<(String, String)>,
    sb_row_edit: Option<RowEdit>,
    sb_export_file: Option<(String, String)>,
    sb_nav: schema_browser_prefs::SchemaNavHistory,
    sb_active_filter_name: Option<String>,
    sb_filter_dialog: bool,
    sb_filter_draft: schema_browser_prefs::SavedSchemaFilter,
    sb_legend_open: bool,
    sb_config_lhs_open: bool,
    sb_config_rhs_open: bool,
    sb_rhs_grid_filter: String,
    session_browser: session_browser::State,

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
    schema_design: schema_design::Design,
    co_type: String,
    co_schema: String,
    co_name: String,
    co_body: String,
    co_ddl: String,
    cmp_schemas: bool,
    exchange_mode: database_menu::ExchangeMode,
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
    import_delimiter: u8,
    export_object_types: String,
    export_object_names: String,
    datagen_rows: usize,
    team_coding: team_coding::TeamCoding,
    insight_alias_name: String,
    insight_alias_target: String,
    testing: workflows::Testing,
    automation: workflows::Automation,
}

pub struct VoadApp {
    rt: tokio::runtime::Handle,
    store: Arc<UserStore>,
    sessions: Arc<SessionManager>,
    tx: mpsc::UnboundedSender<AsyncMsg>,
    rx: mpsc::UnboundedReceiver<AsyncMsg>,
    dark_mode: bool,
    quest_preferences: quest_optimizer::Preferences,
    quest_handoff: Option<quest_optimizer::Handoff>,
    insight_options: insight_options::Options,
    insight_aliases: std::collections::BTreeMap<String, (String, String)>,
    window_title: String,
    jump_query: String,
    saved_connections: Vec<SavedConnection>,
    active_sessions: Vec<ActiveSessionInfo>,
    active_session_id: Option<String>,
    show_login_modal: bool,
    login_filter: String,
    login_req: ConnectRequest,
    login_status: String,
    login_ui: login::LoginUi,
    show_tns_editor: bool,
    tns_kind: String,
    tns_content: String,
    recall_items: Vec<SqlRecallEntry>,
    snippets: Vec<crate::models::CodeSnippet>,
    favorites: Vec<serde_json::Value>,
    options: ToadOptions,
    formatter_options: formatter_options::State,
    find_macros: Vec<find_replace::FindReplaceMacro>,
    sb_prefs: schema_browser_prefs::SchemaBrowserPrefs,
    sb_prefs_path: Option<std::path::PathBuf>,
    editor_prefs: editor_prefs::EditorPrefs,
    editor_prefs_path: Option<std::path::PathBuf>,
    recovery_path: Option<std::path::PathBuf>,
    pending_recovery: Vec<editor_prefs::RecoveryTabSnapshot>,
    show_recovery_modal: bool,
    show_lexer_modal: bool,
    lexer_selected_token: editor_prefs::TokenKind,
    files: desktop_io::Files,
    last_autosave: Instant,
    options_editor_open: bool,
    show_about: bool,
    database_menu: database_menu::State,
    workspace: ConnectionWorkspace,
    inactive_workspaces: HashMap<String, ConnectionWorkspace>,
    connecting: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum WindowId {
    Editor(usize),
    Tool(ActiveView),
    DatabaseTool(&'static str),
}

impl ConnectionWorkspace {
    fn new(schema: &str) -> Self {
        let mut workspace = Self {
            database_tools: Default::default(),
            windows: Vec::new(),
            active_window: None,
            next_editor_id: 1,
            editor_schema: schema.into(),
            status_text: "Ready".into(),
            inactive_status: HashMap::new(),
            busy: false,
            grid_sorts: HashMap::new(),
            insight_cache: Arc::default(),
            pending_editor_saves: Default::default(),
            pending_editor_close: Vec::new(),
            toolbar_layout: None,
            toolbar_layout_name: String::new(),
            toolbar_layout_dialog: false,
            schemas: vec![schema.into()],
            editor_tabs: Vec::new(),
            query_viewer: query_jobs::Viewer::default(),
            debugger: plsql_debugger::Debugger::default(),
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
            sb_detail_pending: None,
            sb_detail_gate: Arc::default(),
            sb_detail_error: None,
            sb_inspection: Default::default(),
            sb_active_tab: "columns".into(),
            sb_list_request: 0,
            sb_list_error: None,
            sb_rename: None,
            sb_manage:None,
            sb_batch: Default::default(),
            sb_privileges: Default::default(),
            sb_action_error: None,
            sb_object_request: 0,
            sb_data_request: 0,
            sb_data_pending: None,
            sb_data_error: None,
            sb_where: String::new(),
            sb_table_data: None,
            sb_row: None,
            sb_favorites_only: false,
            sb_favorite_folder: "Favorites".into(),
            sb_grid_pending: HashMap::new(),
            sb_script_request: 0,
            sb_script_pending: None,
            sb_show_ddl: false,
            sb_describe: false,
            sb_describe_tab: "columns".into(),
            sb_confirmation: None,
            sb_row_edit: None,
            sb_export_file: None,
            sb_nav: Default::default(),
            sb_active_filter_name: None,
            sb_filter_dialog: false,
            sb_filter_draft: Default::default(),
            sb_legend_open: false,
            sb_config_lhs_open: false,
            sb_config_rhs_open: false,
            sb_rhs_grid_filter: String::new(),
            session_browser: session_browser::State::default(),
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
            schema_design: schema_design::Design::default(),
            co_type: "TABLE".into(),
            co_schema: schema.into(),
            co_name: "NEW_TABLE".into(),
            co_body: "ID NUMBER PRIMARY KEY,\n  NAME VARCHAR2(100) NOT NULL,\n  CREATED_AT DATE DEFAULT SYSDATE".into(),
            co_ddl: String::new(),
            cmp_schemas: true,
            exchange_mode: database_menu::ExchangeMode::Export,
            cmp_src_schema: schema.into(),
            cmp_tgt_schema: "SCOTT".into(),
            cmp_src_table: "EMPLOYEES".into(),
            cmp_tgt_table: "EMPLOYEES".into(),
            cmp_schema_res: None,
            cmp_data_res: None,
            cmp_show_sync: false,
            export_ddl_text: String::new(),
            import_table: "EMPLOYEES".into(),
            import_csv: String::new(),
            import_generated_sql: String::new(),
            import_delimiter: b',',
            export_object_types: String::new(),
            export_object_names: String::new(),
            datagen_rows: 10,
            team_coding: team_coding::TeamCoding::default(),
            insight_alias_name: String::new(),
            insight_alias_target: String::new(),
            testing: workflows::Testing::default(),
            automation: workflows::Automation::default(),
        };
        workspace.open_editor("Editor", "SELECT * FROM DUAL;".into());
        workspace
    }

    fn reset_schema_data(&mut self) {
        self.sb_data_request += 1;
        self.sb_data_pending = None;
        self.sb_data_error = None;
        self.sb_table_data = None;
        self.sb_row = None;
    }

    fn clear_schema_selection(&mut self) {
        self.sb_inspection.clear();
        self.sb_object_request += 1;
        self.sb_detail_pending = None;
        self.sb_detail_error = None;
        self.reset_schema_data();
        self.sb_selected_name = None;
        self.sb_detail = None;
        self.sb_describe = false;
        self.sb_grid_pending.clear();
        self.sb_script_pending = None;
        self.sb_show_ddl = false;
        self.sb_where.clear();
        self.sb_row_edit = None;
        self.sb_confirmation = None;
        self.sb_action_error = None;
        self.sb_rename=None;
        self.sb_privileges.clear();
        self.sb_manage=None;
        self.sb_export_file = None;
    }

    fn view(&self) -> Option<ActiveView> {
        match self.active_window? {
            WindowId::Editor(_) => Some(ActiveView::Editor),
            WindowId::Tool(view) => Some(view),
            WindowId::DatabaseTool(_) => Some(ActiveView::DatabaseTool),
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

    fn open_worksheet(&mut self, kind: DocumentKind, sql: String) {
        let title = if kind == DocumentKind::Sql { "Editor" } else { kind.label() };
        self.open_editor(title, sql);
        self.editor_tabs[self.active_editor_idx].kind = kind;
    }

    fn open_tool(&mut self, view: ActiveView) -> bool {
        if view == ActiveView::DatabaseTool {return false;}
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
        if self.active_window != Some(window) {
            if self.active_window==Some(WindowId::Tool(ActiveView::SchemaBrowser)){
                // A delayed Script reply must not steal focus from the next tool.
                self.sb_show_ddl=false;
            }
            if let Some(old) = self.active_window {
                self.inactive_status.insert(old, std::mem::take(&mut self.status_text));
            }
            self.status_text = self.inactive_status.remove(&window).unwrap_or_else(|| "Ready".into());
            self.active_window = Some(window);
        }
    }

    fn window_status(&mut self, owner: WindowId, message: String) {
        if self.active_window == Some(owner) {
            self.status_text = message;
        } else if self.windows.contains(&owner) {
            self.inactive_status.insert(owner, message);
        }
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
        self.inactive_status.remove(&window);
        if window == WindowId::Tool(ActiveView::SessionBrowser) {
            self.session_browser.cancel_read();
        }
        if window == WindowId::Tool(ActiveView::SchemaBrowser) {
            if self.sb_detail_pending.is_some() || self.sb_data_pending.is_some() || self.sb_script_pending.is_some() || !self.sb_grid_pending.is_empty() || self.sb_show_ddl {
                self.clear_schema_selection();
            } else {
                self.sb_inspection.clear();
            }
        }
        if let WindowId::DatabaseTool(id) = window {
            self.database_tools.close(id);
        }
        let previous_editor = self
            .editor_tabs
            .get(self.active_editor_idx)
            .map(|tab| tab.id);
        if let WindowId::Editor(id) = window {
            self.query_viewer.cancel_editor(id);
            self.editor_tabs.retain(|tab| tab.id != id);
            self.active_editor_idx = self
                .editor_tabs
                .iter()
                .position(|tab| Some(tab.id) == previous_editor)
                .unwrap_or_default();
        }
        if self.active_window == Some(window) {
            self.active_window = None;
            self.status_text = "Ready".into();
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
        theme::install_fonts(ctx);

        let (tx, rx) = mpsc::unbounded_channel();
        let saved_connections = store.list_connections().unwrap_or_default();
        let snippets = store.list_snippets().unwrap_or_default();
        let quest_preferences = store.load_tool_setting("quest_optimizer");
        let insight_options = store.load_tool_setting("insight_options");
        let insight_aliases = store.load_tool_setting("insight_aliases");
        let options = store.get_options().unwrap_or_default();
        let dark_mode = design::is_dark(&options.theme, ctx.system_theme());
        theme::apply_preference(ctx, &options.theme, dark_mode);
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
            dark_mode,
            insight_aliases,
            insight_options,
            quest_preferences,
            quest_handoff: None,
            window_title: String::new(),
            jump_query: String::new(),
            saved_connections,
            active_sessions: Vec::new(),
            active_session_id: None,
            show_login_modal: true,
            login_filter: String::new(),
            login_req: default_req,
            login_status: String::new(),
            login_ui: Default::default(),
            show_tns_editor: false,
            tns_kind: "tnsnames".into(),
            tns_content: String::new(),
            recall_items,
            snippets,
            favorites: store.list_favorites().unwrap_or_default(),
            options,
            formatter_options: formatter_options::State::load(&store),
            find_macros: find_replace::load_macros_from(&find_replace::macros_file_path())
                .unwrap_or_default(),
            sb_prefs: schema_browser_prefs::load_prefs_from(&schema_browser_prefs::prefs_file_path())
                .unwrap_or_default(),
            sb_prefs_path: Some(schema_browser_prefs::prefs_file_path()),
            editor_prefs: editor_prefs::load_prefs_from(&editor_prefs::prefs_file_path())
                .unwrap_or_default(),
            editor_prefs_path: Some(editor_prefs::prefs_file_path()),
            recovery_path: Some(editor_prefs::recovery_file_path()),
            pending_recovery: editor_prefs::load_recovery_from(&editor_prefs::recovery_file_path())
                .unwrap_or_default(),
            show_recovery_modal: false,
            show_lexer_modal: false,
            lexer_selected_token: editor_prefs::TokenKind::Keyword,
            files: desktop_io::Files::new(ctx),
            last_autosave: Instant::now(),
            options_editor_open: false,
            show_about: false,
            database_menu: Default::default(),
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
            .unwrap_or_else(|| {
                let mut workspace = ConnectionWorkspace::new(schema);
                workspace.automation.pipeline = self.store.load_tool_setting("automation_steps");
                workspace.team_coding.repository = self.store.load_tool_setting("team_coding_repo");
                workspace
            });
        let old = std::mem::replace(&mut self.workspace, workspace);
        if let Some(previous) = std::mem::replace(&mut self.active_session_id, sid) {
            self.inactive_workspaces.insert(previous, old);
        }
    }

    fn switch_view(&mut self, ctx: &egui::Context, view: ActiveView) {
        let database_tool = match view {
            ActiveView::Diagnose => Some("TraceOptimization1"),
            ActiveView::CreateObject => Some(match self.workspace.co_type.as_str() {
                "VIEW"=>"mView", "INDEX"=>"mIndex", "SEQUENCE"=>"mSequence", "SYNONYM"=>"mSynonym", "TRIGGER"=>"mTrigger", "USER"=>"mUser", "ROLE"=>"mRole", "TABLESPACE"=>"mTablespace", _=>"mTable",
            }),
            ActiveView::Compare => Some(if self.workspace.cmp_schemas {"bbCompareMultipleSchemas"} else {"mDataCompare"}),
            ActiveView::ImportExport => Some(match self.workspace.exchange_mode {
                database_menu::ExchangeMode::Export=>"bbExportDDL", database_menu::ExchangeMode::Csv=>"ImportTableData", database_menu::ExchangeMode::Generate=>"bbGenerateData",
            }),
            _ => None,
        };
        if let Some(id) = database_tool {
            self.open_database_tool(id);
            return;
        }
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
        let started = Instant::now();
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                AsyncMsg::Connected(Ok(info)) => {
                    tracing::info!(user=%info.user, database=%info.database, sandbox=info.is_sandbox, read_only=info.read_only, "database login succeeded");
                    self.connecting = false;
                    let sid = info.session_id.clone();
                    let schema = info.current_schema.clone();
                    self.active_sessions.retain(|s| s.session_id != sid);
                    self.active_sessions.push(info.clone());
                    self.select_connection(Some(sid.clone()), &schema);
                    self.load_session_browser_settings();
                    self.regenerate_create_ddl();
                    self.show_login_modal = false;
                    self.set_login_status(format!("Connected: {}@{}", info.user, info.database), false);
                    self.workspace.status_text = format!(
                        "{}@{} | {} | Schema: {}",
                        info.user, info.database, info.server_version, info.current_schema
                    );
                    self.saved_connections = self.store.list_connections().unwrap_or_default();
                    self.login_ui.invalidate();
                    self.login_ui.dismiss();
                    self.sort_login_connections();
                    self.load_schemas(ctx, sid);
                }
                AsyncMsg::Connected(Err(e)) => {
                    tracing::warn!("database login failed");
                    self.connecting = false;
                    self.set_login_status(format!("Connection failed: {e}"), true);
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
                    self.set_login_status(m.clone(), false);
                    self.workspace.status_text = m;
                }
                AsyncMsg::LoginTestDone(message) => {
                    self.login_ui.testing = false;
                    match message {
                        Ok(message) => self.set_login_status(message, false),
                        Err(message) => self.set_login_status(message, true),
                    }
                }
            }
            ctx.request_repaint();
            if started.elapsed() >= Duration::from_millis(4) {
                break;
            }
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
        if !matches!(&msg, WorkspaceMsg::TableDataLoaded(..) | WorkspaceMsg::SchemaGridLoaded(..) | WorkspaceMsg::SchemaScriptLoaded(..) | WorkspaceMsg::ObjectDetailLoaded(..) | WorkspaceMsg::SchemaInspectionLoaded(..) | WorkspaceMsg::TxMessage(..) | WorkspaceMsg::ExplainDone(..) | WorkspaceMsg::SessionBrowser(_) | WorkspaceMsg::QueryJob(..) | WorkspaceMsg::SpoolError(..) | WorkspaceMsg::SchemasLoaded(_) | WorkspaceMsg::TestsDone(_) | WorkspaceMsg::PipelineDone(_) | WorkspaceMsg::TeamCodingDone(_) | WorkspaceMsg::SchemaDesignDone(..) | WorkspaceMsg::VerifyDone(..) | WorkspaceMsg::EditorParameters(..) | WorkspaceMsg::RmanDone(..) | WorkspaceMsg::SessionTuningDone(..) | WorkspaceMsg::DebuggerEvent(..) | WorkspaceMsg::DebuggerDone(..)) {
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
                            tab.tools.grid_view = Default::default();
                            tab.tools.grid_jump = None;
                            tab.tools.grid_col = 0;
                            tab.tools.grid_row = 0;
                            tab.tools.grid_order = None;
                            tab.last_query = Some(qr);
                            self.recall_items =
                                self.store.list_sql_recall(false, None).unwrap_or_default();
                        }
                        Err(e) => {
                            tab.messages.push(format!("[{ts}] ERROR: {e}"));
                            tab.reveal(EditorBottomTab::Messages);
                            workspace.status_text = format!("SQL Error: {e}");
                        }
                    }
                }
            }
            WorkspaceMsg::DatabaseTool(id,request,result) => {
                workspace.database_tools.receive(&id,request,result);
            }
            WorkspaceMsg::SpoolError(editor, job, error) => {
                if let Some(tab) = workspace.editor_tabs.iter_mut().find(|tab| tab.id == editor && tab.tools.query_id == job) {
                    tab.diagnostic("SQL spool", error.clone(), None);
                    workspace.window_status(WindowId::Editor(editor), format!("SQL spool failed. {error}"));
                }
            }
            WorkspaceMsg::QueryJob(id, event) => {
                let editor = match workspace.active_window {
                    Some(WindowId::Editor(id)) => Some(id),
                    _ => None,
                };
                let mut status = String::new();
                let reload = workspace.query_viewer.receive(
                    &mut workspace.editor_tabs, &mut status, id, event, editor,
                );
                if !status.is_empty()
                    && let Some(tab) = workspace.editor_tabs.iter().find(|tab| tab.tools.query_id == id)
                {
                    workspace.window_status(WindowId::Editor(tab.id), status);
                }
                if active && let Some(sql)=reload {
                    self.launch_editor_job(ctx,sql,vec![],false,Default::default());
                }
            }
            WorkspaceMsg::RmanDone(id, result) => {
                if let Some(tab) = workspace.editor_tabs.iter_mut().find(|tab| tab.id == id) {
                    tab.tools.rman_running = false;
                    let (caption, output) = match result {
                        Ok(output) => ("RMAN finished.", output),
                        Err(error) => ("RMAN ERROR", error),
                    };
                    tab.messages.push(format!("{caption}\n{output}"));
                    tab.reveal(EditorBottomTab::Messages);
                    tab.tools.results_pane = ResultsPane::Docked;
                    tab.tools.fullscreen = false;
                    workspace.status_text = caption.into();
                }
            }
            WorkspaceMsg::DebuggerEvent(editor, event) => workspace.debugger.receive(editor, event),
            WorkspaceMsg::DebuggerDone(editor, result) => workspace.debugger.finish(editor, result),
            WorkspaceMsg::VerifyDone(id, result) => {
                if let Some(tab) = workspace.editor_tabs.iter_mut().find(|tab| tab.id == id) {
                    tab.tools.verify_running = false;
                    let message = match result {
                        Ok(()) => "Statement verified without execution.".into(),
                        Err(error) => format!("Verify ERROR: {error}"),
                    };
                    tab.messages.push(message.clone());
                    tab.reveal(EditorBottomTab::Messages);
                    tab.tools.results_pane = ResultsPane::Docked;
                    tab.tools.fullscreen = false;
                    workspace.status_text = message;
                }
            }
            WorkspaceMsg::ExplainDone(idx, request, res) => {
                if let Some(tab) = workspace.editor_tabs.iter_mut()
                    .find(|tab| tab.id == idx && tab.tools.explain_request == request)
                {
                    let ts = chrono::Local::now().format("%H:%M:%S");
                    match res {
                        Ok(ep) => {
                            tab.messages.push(format!(
                                "[{ts}] Explain Plan generated ({} steps, {} ms)",
                                ep.nodes.len(),
                                ep.elapsed_ms
                            ));
                            tab.last_plan = Some(ep);
                            tab.reveal(EditorBottomTab::ExplainPlan);
                            workspace.window_status(WindowId::Editor(idx), "Explain plan generated.".into());
                        }
                        Err(e) => {
                            tab.messages.push(format!("[{ts}] Explain Plan ERROR: {e}"));
                            tab.reveal(EditorBottomTab::Messages);
                            workspace.window_status(WindowId::Editor(idx), format!("Explain plan failed. {e}"));
                        }
                    }
                }
            }
            WorkspaceMsg::EditorCompletion(id, revision, token, result) => {
                if let Some(tab) = workspace.editor_tabs.iter_mut().find(|tab| {
                    tab.id == id && tab.tools.completion_token == token && tab.sql == revision
                }) {
                    tab.tools.completion_loading = false;
                    if let Some(popup) = &mut tab.tools.completion {
                        match result {
                            Ok(entries) => {
                                let previous = popup.entries.get(popup.selected);
                                popup.selected = previous
                                    .and_then(|item| entries.iter().position(|entry| entry == item))
                                    .unwrap_or(0);
                                popup.entries = entries;
                                popup.reveal_selection = true;
                            }
                            Err(error) => workspace.status_text = format!("Code Insight: {error}"),
                        }
                    }
                }
            }
            WorkspaceMsg::EditorParameters(editor, routine, parameters) => {
                if let Some(tab) = workspace.editor_tabs.iter_mut().find(|tab| tab.id == editor)
                    && tab.tools.parameter_call.as_ref().is_some_and(|(current, _)| current == &routine)
                { tab.tools.parameters = parameters; }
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
            WorkspaceMsg::TxMessage(owner, message) => {
                if let Some(owner) = owner {
                    workspace.window_status(owner, message);
                } else if workspace.active_window.is_none() {
                    workspace.status_text = message;
                }
            }
            WorkspaceMsg::ObjectsLoaded(request, result) => {
                if request == workspace.sb_list_request {
                    match result {
                        Ok(objects) => workspace.sb_objects = objects,
                        Err(error) => {
                            workspace.sb_objects.clear();
                            workspace.sb_list_error=Some(error.clone());
                            workspace.status_text = format!("Schema Browser error: {error}")
                        }
                    }
                }
            }
            WorkspaceMsg::SchemaGridLoaded(request, page, result) => {
                workspace.finish_schema_grid(request, &page, result);
            }
            WorkspaceMsg::SchemaScriptLoaded(request,result) => {
                workspace.finish_schema_script(request,result);
            }
            WorkspaceMsg::ObjectDetailLoaded(request, result) => {
                if request == workspace.sb_object_request && workspace.sb_detail_pending.take().is_some() {
                    match result {
                        Ok(detail) => {
                            if !detail.tabs.iter().any(|tab|tab.kind=="lazy_script")
                                && std::mem::take(&mut workspace.sb_show_ddl) {
                                let ddl = detail.tabs.iter().find(|tab| tab.tab_id == "script" && tab.kind != "error")
                                    .and_then(|tab| tab.text.as_ref()).filter(|text| !text.trim_start().starts_with("--"));
                                if let Some(ddl) = ddl {
                                    workspace.open_editor("Object DDL", ddl.clone());
                                } else {
                                    workspace.status_text = "DDL is unavailable for this object.".into();
                                }
                            }
                            if workspace.sb_inspection.label_is_absent()
                                && !detail.tabs.iter().any(|t| t.tab_id == workspace.sb_active_tab)
                            {
                                workspace.sb_active_tab = detail.active_tab.clone();
                            }
                            workspace.sb_detail = Some(Arc::new(detail));
                        }
                        Err(error) => {
                            workspace.sb_detail_error = Some(error);
                        }
                    }
                }
            }
            WorkspaceMsg::SchemaInspectionLoaded(request, result) => {
                workspace.sb_inspection.receive(request, result);
            }
            WorkspaceMsg::TableDataLoaded(request, result) => {
                if request == workspace.sb_data_request && workspace.sb_data_pending.take().is_some() {
                    match result {
                        Ok(data) => {
                            workspace.sb_row = None;
                            workspace.sb_table_data = Some(data);
                        }
                        Err(error) => {
                            workspace.sb_data_error = Some(error);
                        }
                    }
                }
            }
            WorkspaceMsg::PrivilegesDone(result) => {
                workspace.status_text = workspace.sb_batch.finish(result);
            }
            WorkspaceMsg::SchemaChangeDone(request, dropped, renamed, result) => match result {
                Ok(message) => {
                    workspace.status_text = message;
                    if request == workspace.sb_object_request {
                        workspace.sb_manage=None;
                        if dropped || renamed.is_some() {
                            workspace.clear_schema_selection();
                            workspace.sb_objects.clear();
                            workspace.sb_selected_name.clone_from(&renamed);
                        } else {
                            workspace.reset_schema_data();
                        }
                        refresh_schema = Some((dropped,renamed));
                    }
                }
                Err(error) => {
                    if request==workspace.sb_object_request {
                        if let Some(form)=workspace.sb_manage.as_mut(){form.submitted=false;}
                        workspace.sb_action_error=Some(error.clone());
                    }
                    workspace.status_text=format!("Schema action failed: {error}");
                }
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
            WorkspaceMsg::SessionTuningDone(id, result) => workspace.session_browser.receive_tuning(id, result),
            WorkspaceMsg::SessionBrowser(message) => {
                let mut status = String::new();
                let outcome = workspace.session_browser.receive(message, &mut status);
                if !status.is_empty() {
                    workspace.window_status(WindowId::Tool(ActiveView::SessionBrowser), status);
                }
                refresh_sessions = outcome == session_browser::Refresh::Snapshot;
                refresh_detail = outcome == session_browser::Refresh::Details;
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
            WorkspaceMsg::SchemaDesignDone(owner, result) => workspace.schema_design.receive(owner, result),
            WorkspaceMsg::TeamCodingDone(result) => workspace.team_coding.receive(result),
            WorkspaceMsg::TestsDone(result) => workspace.testing.receive(result),
            WorkspaceMsg::PipelineDone(result) => {
                workspace.automation.running = false;
                match result {
                    Ok(output) => {
                        if let Some(health) = &output.health {
                            workspace.health_check_run = Some(health.clone());
                            if let Err(error) = self.store.save_health_run(health) {
                                workspace.status_text = format!("Save health report: {error}");
                            }
                        }
                        workspace.automation.output = Some(output);
                    }
                    Err(error) => workspace.status_text = format!("Automation error: {error}"),
                }
            }
        }
        if let Some((dropped,renamed)) = refresh_schema
            && active
        {
            if let Some(name)=renamed {
                self.refresh_schema_objects(ctx);
                self.load_object_detail(ctx,name);
            } else if dropped {
                self.refresh_schema_objects(ctx);
            } else {
                self.refresh_sb_rhs_only(ctx);
            }
        }
        if refresh_sessions && active && self.workspace.view()==Some(ActiveView::SessionBrowser) {
            self.load_sessions(ctx);
        }
        if refresh_detail && active && self.workspace.view()==Some(ActiveView::SessionBrowser) {
            self.load_session_detail(ctx);
        }
    }

    fn connect_request(&mut self, ctx: &egui::Context, req: ConnectRequest) {
        if self.connecting {
            return;
        }
        let action = match self.login_action(&req) {
            Ok(action) => action,
            Err(e) => {
                self.set_login_status(format!("Cannot load login action. {e}"), true);
                return;
            }
        };
        self.connecting = true;
        self.set_login_status(format!("Connecting to {}@{}...", req.user, req.database), false);
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let res = sessions.connect(req).await.map_err(|e| e.to_string());
            let sid = res.as_ref().ok().map(|info| info.session_id.clone());
            let _ = tx.send(AsyncMsg::Connected(res));
            ctx.request_repaint();
            if let (Some(action), Some(sid)) = (action, sid)
                && let Ok(session) = sessions.get(&sid).await
            {
                let message = action.run(session.backend.as_ref()).await;
                let _ = tx.send(AsyncMsg::Workspace(sid, WorkspaceMsg::TxMessage(Some(WindowId::Editor(1)), message)));
                ctx.request_repaint();
            }
        });
    }

    fn load_schemas(&mut self, ctx: &egui::Context, sid: String) {
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let only_with_objects = self.sb_prefs.only_schemas_with_objects;
        self.rt.spawn(async move {
            if let Ok(live) = sessions.get(&sid).await {
                if let Ok(list) = live.backend.list_schemas(only_with_objects).await {
                    let _ = tx.send(AsyncMsg::Workspace(sid, WorkspaceMsg::SchemasLoaded(list)));
                    ctx.request_repaint();
                }
            }
        });
    }

    fn run_statement(&mut self, ctx: &egui::Context) {
        let Some(tab)=self.workspace.editor_tabs.get(self.workspace.active_editor_idx) else {return;};
        if !tab.kind.executable(){return;}
        let sql=editor_tools::statement_at_cursor(&tab.sql,editor_tools::cursor_range(ctx,self.editor_id()));
        if sql_engine::strip_leading_comments(&sql).trim().is_empty() {
            self.workspace.status_text="Enter a SQL statement first.".into();
            return;
        }
        if sql_engine::statement_ranges(&sql).len() > 1 {
            self.workspace.status_text = "Run accepts one statement. Use Run Script (F5) for a worksheet.".into();
            return;
        }
        let bindings=editor_tools::bind_inputs(&sql);
        if bindings.is_empty() {self.launch_editor_job(ctx,sql,vec![],false,Default::default());}
        else {self.workspace.editor_tabs[self.workspace.active_editor_idx].tools.bind_dialog=Some((sql,bindings));}
    }

    fn run_script(&mut self, ctx: &egui::Context) {
        let Some(tab)=self.workspace.editor_tabs.get(self.workspace.active_editor_idx) else {return;};
        if tab.kind == DocumentKind::Rman {
            self.run_rman(ctx);
            return;
        }
        if !tab.kind.executable(){return;}
        let sql=tab.sql.clone();
        if sql_engine::strip_leading_comments(&sql).trim().is_empty() {
            self.workspace.status_text="Enter a SQL script first.".into();
            return;
        }
        let names=crate::db::editor::substitution_names(&sql);
        if names.is_empty(){self.launch_editor_job(ctx,sql,vec![],true,Default::default());}
        else {self.workspace.editor_tabs[self.workspace.active_editor_idx].tools.script_prompt=Some(
            (sql,names.into_iter().map(|name|(name,String::new())).collect())
        );}
    }

    fn verify_editor_statement(&mut self, ctx: &egui::Context) {
        let (Some(sid), Some(tab)) = (
            self.active_session_id.clone(),
            self.workspace.editor_tabs.get(self.workspace.active_editor_idx),
        ) else { return };
        if !tab.kind.executable() || tab.tools.verify_running { return; }
        let sql = editor_tools::statement_at_cursor(&tab.sql, editor_tools::cursor_range(ctx, self.editor_id()));
        let id = tab.id;
        self.workspace.editor_tabs[self.workspace.active_editor_idx].tools.verify_running = true;
        self.workspace.status_text = "Verifying statement…".into();
        let (sessions, tx, ctx) = (self.sessions.clone(), self.tx.clone(), ctx.clone());
        self.rt.spawn(async move {
            let result = match sessions.get(&sid).await {
                Ok(live) => live.backend.verify_statement(&sql).await.map_err(|error| format!("{error:#}")),
                Err(error) => Err(error.to_string()),
            };
            let _ = tx.send(AsyncMsg::Workspace(sid, WorkspaceMsg::VerifyDone(id, result)));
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
        if self.workspace.query_viewer.is_running(idx) {
            self.workspace.status_text = "Wait for the current statement to finish.".into();
            return;
        }
        let cursor = editor_tools::cursor_range(ctx, self.editor_id());
        let sql = editor_tools::statement_at_cursor(&tab.sql, cursor);
        if sql_engine::strip_leading_comments(&sql).is_empty() {
            self.workspace.status_text = "Enter a SQL statement first.".into();
            return;
        }
        let tools = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx].tools;
        tools.explain_request += 1;
        let request = tools.explain_request;
        self.workspace.status_text = "Generating explain plan…".into();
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
                WorkspaceMsg::ExplainDone(idx, request, res),
            ));
            ctx.request_repaint();
        });
    }

    fn run_tx_op(&mut self, ctx: &egui::Context, op: &'static str) {
        let Some(permit) = self.workspace.query_viewer.reserve_transaction() else {
            self.workspace.status_text = "Wait for the current statement to finish.".into();
            return;
        };
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        let owner = self.workspace.active_window;
        self.workspace.status_text = format!("Running {op}…");
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let _permit = permit;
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
            let _ = tx.send(AsyncMsg::Workspace(sid, WorkspaceMsg::TxMessage(owner, msg)));
            ctx.request_repaint();
        });
    }

    fn refresh_schema_objects(&mut self, ctx: &egui::Context) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        self.workspace.sb_list_error=None;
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
            let warm = res.as_ref().ok().and_then(|list| list.first())
                .filter(|item| item.object_type == "TABLE")
                .map(|item| (item.owner.clone(),item.name.clone()));
            let _ = tx.send(AsyncMsg::Workspace(
                sid.clone(),
                WorkspaceMsg::ObjectsLoaded(request, res),
            ));
            ctx.request_repaint();
            if let Some((owner, name)) = warm && let Ok(live) = sessions.get(&sid).await {
                live.backend.prepare_table_keys(&owner, &name).await;
            }
        });
    }

    fn load_object_detail(&mut self, ctx: &egui::Context, name: String) {
        self.workspace.clear_schema_selection();
        self.workspace.sb_selected_name = Some(name.clone());
        let Some(sid) = self.active_session_id.clone() else {
            self.workspace.sb_detail_error = Some("Connect to load object details.".into());
            return;
        };
        let request = self.workspace.sb_object_request;
        let schema = self.workspace.sb_schema.clone();
        let obj_type = self
            .workspace
            .sb_objects
            .iter()
            .find(|object| object.name == name && object.owner == schema)
            .map(|object| object.object_type.clone())
            .unwrap_or_else(|| self.workspace.sb_object_type.clone());
        self.workspace.sb_active_tab.clear();
        let gate = self.workspace.sb_detail_gate.clone();
        let (pending, mut cancelled) = tokio::sync::oneshot::channel();
        self.workspace.sb_detail_pending = Some(pending);
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            // Drop superseded requests in the queue. A read that already owns
            // the Oracle connection must drain its reply before releasing it.
            let _guard = tokio::select! {
                biased;
                _ = &mut cancelled => return,
                guard = gate.lock() => guard,
            };
            let res = match sessions.get(&sid).await {
                Ok(live) => live
                    .backend
                    .get_browser_detail(&schema, &obj_type, &name)
                    .await
                    .map_err(|e| format!("{e:#}")),
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(AsyncMsg::Workspace(
                sid,
                WorkspaceMsg::ObjectDetailLoaded(request, res),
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

    fn theme_picker(&mut self, ui:&mut egui::Ui, t:design::Surface) {
        use egui::{vec2,Sense};
        use design::{self as d,Glyph};
            let (track, _) = ui.allocate_exact_size(vec2(112., 38.), Sense::hover());
            ui.painter().rect_filled(track, 13, t.track);
            let mut switch = d::area(ui, "theme", track.shrink(3.));
            switch.spacing_mut().item_spacing.x = 5.;
            switch.horizontal(|ui| {
                for (choice, glyph, label) in [
                    ("system", Glyph::Monitor, "Use system theme"),
                    ("light", Glyph::Sun, "Light theme"),
                    ("dark", Glyph::Moon, "Dark theme"),
                ] {
                    let active = if matches!(self.options.theme.as_str(), "light" | "dark") {
                        self.options.theme.as_str()
                    } else {
                        "system"
                    };
                    if t.icon_button(ui, glyph, label, choice == active).clicked()
                        && choice != active
                    {
                        self.options.theme = choice.into();
                        self.dark_mode = d::is_dark(choice, ui.ctx().system_theme());
                        theme::apply_preference(ui.ctx(), choice, self.dark_mode);
                        ui.ctx().request_discard("redraw current frame with new theme");
                        if let Err(e) = self.store.save_options(&self.options) {
                            self.workspace.status_text = format!("Unable to save theme. {e}");
                            self.set_login_status(self.workspace.status_text.clone(), true);
                        }
                        ui.ctx().request_repaint();
                    }
                }
            });
    }

    fn render_menu_bar(&mut self, ctx: &egui::Context, root_ui: &mut egui::Ui) {
        let narrow = root_ui.available_width() < 975.;
        let t = design::Surface::new(self.dark_mode);
        let edge = if narrow { 3 } else { 10 };
        design::Surface::paint_canvas(root_ui);
        let frame = egui::Frame::new()
            .fill(t.base)
            .stroke(egui::Stroke::new(1., t.line))
            .corner_radius(design::RADIUS)
            .outer_margin(egui::Margin::symmetric(edge,5))
            .inner_margin(egui::Margin::symmetric(if narrow { 8 } else { 14 },if narrow { 5 } else { 6 }));
        egui::Panel::top("menu_bar").frame(frame).show(root_ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                if narrow {
                    ui.spacing_mut().button_padding.x = 2.;
                    ui.spacing_mut().item_spacing.x = 2.;
                }
                if !narrow {
                    let (mark,_) = ui.allocate_exact_size(egui::vec2(40.,38.),egui::Sense::hover());
                    design::draw(ui.painter(),mark.center(),design::Glyph::Logo,t.ink);
                    ui.label(egui::RichText::new("VOAD").font(design::title(17.)));
                    theme::toolbar_separator(ui);
                }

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
                        self.workspace.open_worksheet(
                            DocumentKind::PlSql,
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
                    if ui.add_enabled(
                        self.workspace.editor_tabs.get(self.workspace.active_editor_idx)
                            .is_some_and(|tab| tab.kind.executable()),
                        egui::Button::new("Format SQL"),
                    ).clicked() {
                        self.format_active_document(ctx, false);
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
                    if ui.button("Connect Sandbox (HR)").clicked() {
                        let mut req = login::blank_login(false);
                        req.method = ConnectMethod::Sandbox;
                        req.user = "HR".into();
                        req.password = "hr".into();
                        req.database = "ORCL_SANDBOX".into();
                        self.connect_request(ctx, req);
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
                    ui.checkbox(&mut self.workspace.query_viewer.threaded,"Execute read queries in threads");
                    ui.menu_button("Escape during threaded query", |ui| {
                        use editor_prefs::EscapePolicy::*;
                        for (mode,label) in [(Prompt,"Prompt"),(Always,"Always cancel"),(Never,"Never cancel")] {
                            if ui.radio_value(&mut self.editor_prefs.query_escape,mode,label).changed() {
                                self.save_editor_prefs();
                                ui.close();
                            }
                        }
                    });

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
                        tab.reveal(EditorBottomTab::CodeAnalysis);
                        tab.tools.results_pane = ResultsPane::Docked;
                        ui.close();
                    }
                    if self.workspace.view() == Some(ActiveView::Editor) {
                        self.editor_desktop_menu(ui);
                    }
                    if ui.button("SQL Recall (F8)").clicked() {
                        self.recall_items = self.store.list_sql_recall(false, None).unwrap_or_default();
                        self.workspace.show_recall_modal = true;
                        ui.close();
                    }
                    if self.workspace.view() == Some(ActiveView::Editor)
                        && ui.button("Save Named SQL…").clicked()
                    {
                        self.workspace.editor_tabs[self.workspace.active_editor_idx].tools.save_name = Some(String::new());
                        ui.close();
                    }
                });

                self.render_database_menu(ctx, ui);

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

                ui.menu_button("Window", |ui| {
                    if ui.button("Minimize").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        ui.close();
                    }
                });
                ui.menu_button("Help", |ui| {
                    if ui.button("About Voad Native").clicked() {
                        self.show_about = true;
                        ui.close();
                    }
                });

                theme::toolbar_separator(ui);
                let jump_width = (ui.available_width() - if narrow { 42. } else { 124. }).clamp(44., 220.);
                let jump_resp = ui.add(theme::text_field(&mut self.jump_query)
                    .desired_width(jump_width).hint_text(if narrow { "Jump" } else { "Jump Search    Ctrl+J" }));
                if !self.workspace.database_tools.has_modal() && ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::J)) {
                    jump_resp.request_focus();
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if narrow {
                        let glyph = if self.dark_mode { design::Glyph::Moon } else { design::Glyph::Sun };
                        let button = t.icon_button(ui, glyph, "Choose a theme", false);
                        egui::Popup::menu(&button).show(|ui| self.theme_picker(ui,t));
                    } else {
                        self.theme_picker(ui,t);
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
                        ui.weak("Jump to:");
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
        let compact = root_ui.available_height() < 555. || root_ui.available_width() < 790.;
        let panel = theme::sheet(root_ui,compact).fill(theme::ThemeTokens::of(root_ui).bg_sidebar)
            .inner_margin(egui::Margin::symmetric(if compact { 6 } else { 12 }, if compact { 2 } else { 5 }));
        egui::Panel::top("main_toolbar").frame(panel).show(root_ui, |ui| {
            if self.editor_prefs.standard_toolbar && !compact {
            let toolbar_frame = egui::Frame::new()
                .fill(theme::ThemeTokens::of(ui).bg_sidebar)
                .inner_margin(egui::Margin::symmetric(1, 1));
            toolbar_frame.show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                self.render_standard_toolbar(ctx, ui);
            });
            ui.add(egui::Separator::default().spacing(1.));

            }
            let with_tools = self.workspace.windows.iter().any(|w| !matches!(w, WindowId::Editor(_)));
            let inline = with_tools && compact && ui.available_width() >= 620.;
            let connection_width = if inline {
                (ui.available_width() * 0.48).clamp(285., 420.)
            } else {
                ui.available_width()
            };
            ui.horizontal(|ui| {
                let start_x = ui.cursor().left();
                ui.menu_button("Toolbars", |ui| {
                    let mut changed = ui.checkbox(&mut self.editor_prefs.standard_toolbar, "Standard").changed();
                    changed |= ui.checkbox(&mut self.editor_prefs.file_toolbar, "Editor files").changed();
                    if ui.button("Reset toolbars").clicked() {
                        self.editor_prefs.standard_toolbar = false;
                        self.editor_prefs.file_toolbar = false;
                        changed = true;
                    }
                    if changed { self.save_editor_prefs(); }
                    ui.separator();
                    ui.set_max_width(410.);
                    self.render_standard_toolbar(ctx, ui);
                });
                if self.active_sessions.is_empty() {
                    let palette = theme::ThemeTokens::of(ui);
                    let (dot, _) = ui.allocate_exact_size(egui::vec2(8., 16.), egui::Sense::hover());
                    ui.painter().circle_filled(dot.center(), 3., palette.destructive);
                    theme::status_label(ui, "Disconnected");
                } else {
                    let mut to_select = None;
                    let mut to_disconnect = None;
                    let multiple = self.active_sessions.len() > 1;
                    let available = connection_width - (ui.cursor().left() - start_x);
                    let tabs_width = (available - if multiple { 38. } else { 0. }).max(80.);
                    egui::ScrollArea::horizontal()
                        .id_salt("connections").scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .max_width(tabs_width)
                        .show(ui, |ui| ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.;
                    let reveal = theme::tab_selection_changed(ui, self.active_sessions.iter().position(|s| self.active_session_id.as_ref()==Some(&s.session_id)));
                    for s in &self.active_sessions {
                        let is_cur = self.active_session_id.as_deref() == Some(s.session_id.as_str());
                        let label = format!("{}@{}", s.user, s.database);
                        ui.push_id(&s.session_id, |ui| {
                            if is_cur {
                                let (dot, _) = ui.allocate_exact_size(egui::vec2(8., 16.), egui::Sense::hover());
                                ui.painter().circle_filled(dot.center(), 3., theme::ThemeTokens::of(ui).success);
                            }
                            let (tab, close) = theme::modern_tab(ui, None, &label, is_cur, Some("Disconnect"));
                            if reveal && is_cur { tab.scroll_to_me(None); }
                            if tab.clicked() {
                                to_select = Some(s.session_id.clone());
                            }
                            if close {
                                to_disconnect = Some(s.session_id.clone());
                            }
                        });
                    }
                        }));
                    if multiple {
                        theme::tab_menu(ui, "⌄", "Switch connection", |ui| {
                            let choices = self.active_sessions.iter().map(|session| {
                                let active = self.active_session_id.as_ref() == Some(&session.session_id);
                                (&session.session_id, format!("{}@{}", session.user, session.database), None, active)
                            });
                            if let Some(sid) = theme::pick_tab(ui, choices) {
                                to_select = Some(sid.clone());
                            }
                        });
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
                            && self.workspace.session_browser.snapshot.is_none()
                        {
                            self.load_sessions(ctx);
                        }
                    }
                    if let Some(sid) = to_disconnect {
                        self.end_toolbar_connection(ctx, sid);
                    }
                }
                if inline {
                    theme::toolbar_separator(ui);
                    self.window_tabs(ctx, ui);
                }
            });
            if !inline && (with_tools || self.workspace.windows.is_empty()) {
                ui.add(egui::Separator::default().spacing(1.));
                self.window_tabs(ctx, ui);
            }
        });
    }

    fn window_tabs(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        theme::tab_strip(
            ui,
            self,
            |ui, app| {
                egui::ScrollArea::horizontal()
                    .id_salt("window_bar")
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.;
                            let current = app.workspace.active_window;
                            let reveal = theme::tab_selection_changed(ui, current);
                            let mut activate = None;
                            let mut close = None;
                            let mut shown_editor = false;
                            for mut window in app.workspace.windows.clone() {
                                let (icon, title) = if matches!(window, WindowId::Editor(_)) {
                                    if shown_editor {
                                        continue;
                                    }
                                    shown_editor = true;
                                    if let Some(tab) = app
                                        .workspace
                                        .editor_tabs
                                        .get(app.workspace.active_editor_idx)
                                    {
                                        window = WindowId::Editor(tab.id);
                                    }
                                    (Some(toad_icons::EDITOR), "Editor".to_owned())
                                } else {
                                    app.window_caption(window)
                                };
                                ui.push_id(format!("{window:?}"), |ui| {
                                    let selected = current == Some(window);
                                    let (tab, closed) = theme::modern_tab(
                                        ui,
                                        icon,
                                        &title,
                                        selected,
                                        (!matches!(window, WindowId::Editor(_)))
                                            .then_some("Close window"),
                                    );
                                    if selected && reveal {
                                        tab.scroll_to_me(None);
                                    }
                                    if tab.clicked() {
                                        activate = Some(window);
                                    }
                                    if closed {
                                        close = Some(window);
                                    }
                                    if let WindowId::Editor(id) = window {
                                        tab.context_menu(|ui| app.editor_tab_menu(ui, id));
                                    }
                                });
                            }
                            if let Some(window) = activate {
                                app.workspace.activate(window);
                            }
                            if let Some(window) = close {
                                match window {
                                    WindowId::Editor(id) => app.request_editor_close(ctx, vec![id]),
                                    WindowId::Tool(_) | WindowId::DatabaseTool(_) => {
                                        app.workspace.close(window)
                                    }
                                }
                            }
                        });
                    });
            },
            |ui, app| {
                theme::tab_menu(ui, "+", "New worksheet", |ui| app.editor_new_tab_menu(ui));
                theme::tab_menu(ui, "⌄", "Open windows", |ui| {
                    let choices = app.workspace.windows.iter().map(|&window| {
                        let (icon, title) = app.window_caption(window);
                        (window, title, icon, app.workspace.active_window == Some(window))
                    });
                    if let Some(window) = theme::pick_tab(ui, choices) {
                        app.workspace.activate(window);
                    }
                });
            },
        );
    }

    fn window_caption(&self, window: WindowId) -> (Option<toad_icons::Icon>, String) {
        match window {
            WindowId::Editor(id) => {
                let tab = self.workspace.editor_tabs.iter().find(|tab| tab.id == id)
                    .expect("editor window has a document");
                let title = if tab.sql != tab.tools.saved_sql { format!("{} *", tab.title) } else { tab.title.clone() };
                (Some(tab.kind.icon()), title)
            }
            WindowId::Tool(view) => {
                let (icon, title) = view.window_label();
                (Some(icon), title.to_owned())
            }
            WindowId::DatabaseTool(id) => {
                let title = crate::db::database_tools::definition(id).map_or(id, |definition| definition.title);
                let icon = toad_icons::windows::icon(id).or_else(|| toad_icons::database::menu_icon(id));
                (icon, title.into())
            }
        }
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
                        theme::text_field(&mut self.workspace.db_browser_filter)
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
                    ui.weak("Click Refresh Database Browser to load live Oracle instance, database & parameter grids.");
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
                    let columns = ["Category", "Check", "Severity", "Observed", "Recommendation"].map(String::from);
                    let rows = run.items.iter().map(|item| {
                        [&item.category, &item.name, &item.severity, &item.observed, &item.recommendation]
                            .into_iter().map(|value| serde_json::Value::from(value.as_str())).collect()
                    }).collect::<Vec<_>>();
                    render_toad_grid(ui, "hc_grid", &columns, &rows, &mut self.workspace.grid_sorts, None);
                } else if self.workspace.busy {
                    ui.spinner();
                } else {
                    design::empty(ui, "No results yet", "Run DB Health Check to see findings and recommendations.");
                }
            }
            ActiveView::ObjectSearch => {
                ui.horizontal(|ui| {
                    ui.label("Search term:");
                    ui.add(theme::text_field(&mut self.workspace.search_term).desired_width(180.));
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
                        ui.weak("Enter a search term and click Search.");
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
            ActiveView::QueryBuilder => self.render_schema_design(ctx, ui, false),
            ActiveView::ErDiagram => self.render_schema_design(ctx, ui, true),
            ActiveView::CreateObject => {
                egui::ScrollArea::vertical().id_salt("create-object").show(ui, |ui| {
                ui.heading("Create Object");
                let width = (ui.available_width() - 136.).clamp(140., 460.);
                let mut changed = false;
                egui::Grid::new("co_grid").min_col_width(110.).spacing([10., 10.]).show(ui, |ui| {
                    ui.label("Object Type:");
                    egui::ComboBox::from_id_salt("co_type_cb")
                        .selected_text(&self.workspace.co_type)
                        .width(width)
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
                    changed |= ui.add(theme::text_field(&mut self.workspace.co_schema).desired_width(width))
                        .changed();
                    ui.end_row();
                    ui.label("Name:");
                    changed |= ui.add(theme::text_field(&mut self.workspace.co_name).desired_width(width))
                        .changed();
                    ui.end_row();
                    ui.label("Columns / Body:");
                    changed |= ui.add(egui::TextEdit::multiline(&mut self.workspace.co_body).desired_width(width).desired_rows(3))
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
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                );
                if ui.add(theme::primary_button(ui, "Send DDL to Editor")).clicked() {
                    self.workspace
                        .open_editor("Editor", self.workspace.co_ddl.clone());
                }
                });
            }
            ActiveView::Compare => {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.workspace.cmp_schemas, true, "Schemas");
                    ui.selectable_value(&mut self.workspace.cmp_schemas, false, "Data");
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("Source Schema:");
                    ui.add(
                        theme::text_field(&mut self.workspace.cmp_src_schema).desired_width(115.),
                    );
                    ui.label("Target Schema:");
                    ui.add(
                        theme::text_field(&mut self.workspace.cmp_tgt_schema).desired_width(115.),
                    );
                    if self.workspace.cmp_schemas
                        && toad_icons::icon_text_btn(
                            ui,
                            toad_icons::COMPARE,
                            "Compare Schemas",
                            false,
                        )
                        .clicked()
                    {
                        if let Some(sid) = self.active_session_id.clone() {
                            let s1 = self.workspace.cmp_src_schema.clone();
                            let s2 = self.workspace.cmp_tgt_schema.clone();
                            self.workspace.cmp_schema_res = None;
                            let sessions = self.sessions.clone();
                            let tx = self.tx.clone();
                            let ctx = ctx.clone();
                            self.workspace.busy = true;
                            self.rt.spawn(async move {
                                let res = match sessions.get(&sid).await {
                                    Ok(live) => live
                                        .backend
                                        .compare_schemas(&s1, &s2)
                                        .await
                                        .map_err(|e| e.to_string()),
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
                if !self.workspace.cmp_schemas {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Source Table:");
                        ui.add(
                            theme::text_field(&mut self.workspace.cmp_src_table)
                                .desired_width(115.),
                        );
                        ui.label("Target Table:");
                        ui.add(
                            theme::text_field(&mut self.workspace.cmp_tgt_table)
                                .desired_width(115.),
                        );
                        if ui.button("Compare Data").clicked() {
                            if let Some(sid) = self.active_session_id.clone() {
                                let s1 = self.workspace.cmp_src_schema.clone();
                                let t1 = self.workspace.cmp_src_table.clone();
                                let s2 = self.workspace.cmp_tgt_schema.clone();
                                let t2 = self.workspace.cmp_tgt_table.clone();
                                self.workspace.cmp_data_res = None;
                                let sessions = self.sessions.clone();
                                let tx = self.tx.clone();
                                let ctx = ctx.clone();
                                self.workspace.busy = true;
                                self.rt.spawn(async move {
                                    let res = match sessions.get(&sid).await {
                                        Ok(live) => live
                                            .backend
                                            .compare_data(&s1, &t1, &s2, &t2)
                                            .await
                                            .map_err(|e| e.to_string()),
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
                    });
                }
                let has_script = self
                    .workspace
                    .cmp_schema_res
                    .as_ref()
                    .is_some_and(|r| !r.sync_script.is_empty())
                    || self
                        .workspace
                        .cmp_data_res
                        .as_ref()
                        .is_some_and(|r| !r.sync_script.is_empty());
                if has_script {
                    ui.checkbox(&mut self.workspace.cmp_show_sync, "Show Sync Script");
                }
                ui.separator();
                egui::ScrollArea::both().show(ui, |ui| {
                    if self.workspace.cmp_schemas
                        && let Some(res) = &self.workspace.cmp_schema_res
                    {
                        ui.strong(format!(
                            "Schema Compare ({} vs {}): {} item(s)",
                            res.source_schema,
                            res.target_schema,
                            res.items.len()
                        ));
                        let columns =
                            ["Diff Kind", "Object Type", "Object Name", "Detail"].map(String::from);
                        let rows = res
                            .items
                            .iter()
                            .map(|item| {
                                [
                                    &item.diff_kind,
                                    &item.object_type,
                                    &item.object_name,
                                    &item.detail,
                                ]
                                .into_iter()
                                .map(|value| serde_json::Value::from(value.as_str()))
                                .collect()
                            })
                            .collect::<Vec<_>>();
                        render_toad_grid(
                            ui,
                            "cmp_schema_grid",
                            &columns,
                            &rows,
                            &mut self.workspace.grid_sorts,
                            None,
                        );
                        if self.workspace.cmp_show_sync && !res.sync_script.is_empty() {
                            ui.separator();
                            ui.strong("Sync Script:");
                            ui.code(&res.sync_script);
                        }
                    }
                    if !self.workspace.cmp_schemas
                        && let Some(res) = &self.workspace.cmp_data_res
                    {
                        ui.separator();
                        ui.strong(format!(
                            "{} ({} rows) / {} ({} rows) · {} matching",
                            res.source_table,
                            res.source_count,
                            res.target_table,
                            res.target_count,
                            res.matches_count
                        ));
                        data_exchange::compare_data_grid(ui, res, &mut self.workspace.grid_sorts);
                        if self.workspace.cmp_show_sync && !res.sync_script.is_empty() {
                            ui.code(&res.sync_script);
                        }
                    }
                });
            }
            ActiveView::ImportExport => {
                use database_menu::ExchangeMode;
                ui.horizontal(|ui| {
                    ui.selectable_value(
                        &mut self.workspace.exchange_mode,
                        ExchangeMode::Export,
                        "Export DDL",
                    );
                    ui.selectable_value(
                        &mut self.workspace.exchange_mode,
                        ExchangeMode::Csv,
                        "Import Table Data",
                    );
                    ui.selectable_value(
                        &mut self.workspace.exchange_mode,
                        ExchangeMode::Generate,
                        "Generate Data",
                    );
                });
                if self.workspace.exchange_mode == ExchangeMode::Export {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Object types");
                        ui.add(
                            theme::text_field(&mut self.workspace.export_object_types)
                                .desired_width(180.)
                                .hint_text("All supported types"),
                        );
                        ui.label("Object names");
                        ui.add(
                            theme::text_field(&mut self.workspace.export_object_names)
                                .desired_width(160.)
                                .hint_text("All objects"),
                        );
                        if toad_icons::icon_text_btn(
                            ui,
                            toad_icons::EXPORT_DDL,
                            "Export Schema DDL",
                            false,
                        )
                        .clicked()
                        {
                            if let Some(sid) = self.active_session_id.clone() {
                                let schema = self.workspace.sb_schema.clone();
                                let kinds = self
                                    .workspace
                                    .export_object_types
                                    .split(',')
                                    .map(str::trim)
                                    .filter(|item| !item.is_empty())
                                    .map(str::to_owned)
                                    .collect::<Vec<_>>();
                                let names = self
                                    .workspace
                                    .export_object_names
                                    .split(',')
                                    .map(str::trim)
                                    .filter(|item| !item.is_empty())
                                    .map(str::to_owned)
                                    .collect::<Vec<_>>();
                                self.workspace.export_ddl_text.clear();
                                let sessions = self.sessions.clone();
                                let tx = self.tx.clone();
                                let ctx = ctx.clone();
                                self.workspace.busy = true;
                                self.rt.spawn(async move {
                                    let res = match sessions.get(&sid).await {
                                        Ok(live) => live
                                            .backend
                                            .export_ddl(&schema, &kinds, &names)
                                            .await
                                            .map_err(|e| e.to_string()),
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
                    });
                }
                ui.separator();
                if self.workspace.exchange_mode != ExchangeMode::Export {
                    ui.horizontal_wrapped(|ui| {
                    ui.label("Target table");
                    ui.add(theme::text_field(&mut self.workspace.import_table).desired_width(150.));
                    if self.workspace.exchange_mode == ExchangeMode::Csv { egui::ComboBox::from_id_salt("csv-delimiter")
                        .selected_text(match self.workspace.import_delimiter { b';' => "Semicolon", b'\t' => "Tab", _ => "Comma" })
                        .show_ui(ui, |ui| {
                            for (separator, label) in [(b',', "Comma"), (b';', "Semicolon"), (b'\t', "Tab")] {
                                ui.selectable_value(&mut self.workspace.import_delimiter, separator, label);
                            }
                        }); }
                    if self.workspace.exchange_mode == ExchangeMode::Csv && ui.button("Generate INSERTs from CSV").clicked() {
                        self.workspace.export_ddl_text.clear();
                        self.workspace.import_generated_sql.clear();
                        match data_exchange::csv_insert_sql(&self.workspace.sb_schema,
                            &self.workspace.import_table, &self.workspace.import_csv, self.workspace.import_delimiter) {
                            Ok((count, sql)) => {
                                self.workspace.import_generated_sql = sql;
                                self.workspace.status_text = format!("{count} INSERT statements generated.");
                            }
                            Err(error) => self.workspace.status_text = format!("CSV import error: {error:#}"),
                        }
                    }
                    if self.workspace.exchange_mode == ExchangeMode::Generate {
                        ui.label("Rows");
                        ui.add(egui::DragValue::new(&mut self.workspace.datagen_rows).range(1..=100_000));
                    }
                    if self.workspace.exchange_mode == ExchangeMode::Generate && ui.button("Generate Synthetic Data").clicked() {
                        match data_exchange::destination(&self.workspace.sb_schema, &self.workspace.import_table) {
                            Ok(table) => {
                                let mut out = String::new();
                                use std::fmt::Write;
                                for i in 1..=self.workspace.datagen_rows {
                                    let _ = writeln!(out, "INSERT INTO {table} (ID, NAME) VALUES ({i}, 'Sample_{i}');");
                                }
                                self.workspace.export_ddl_text.clear();
                                self.workspace.import_generated_sql = out;
                            }
                            Err(error) => self.workspace.status_text = format!("Invalid target table: {error}"),
                        }
                    }
                });
                }
                ui.separator();
                if self.workspace.exchange_mode == ExchangeMode::Csv {
                    ui.label("CSV Input:");
                    ui.add(
                        egui::TextEdit::multiline(&mut self.workspace.import_csv)
                            .code_editor()
                            .desired_rows(4)
                            .desired_width(f32::INFINITY),
                    );
                }
                let display = if self.workspace.exchange_mode == ExchangeMode::Export {
                    &mut self.workspace.export_ddl_text
                } else {
                    &mut self.workspace.import_generated_sql
                };
                let mut open_editor = false;
                ui.horizontal_wrapped(|ui| {
                    ui.strong("SQL output");
                    open_editor = ui
                        .add_enabled(!display.is_empty(), egui::Button::new("Open in Editor"))
                        .clicked();
                    if ui
                        .add_enabled(!display.is_empty(), egui::Button::new("Copy SQL"))
                        .clicked()
                    {
                        ui.ctx().copy_text(display.clone());
                    }
                });
                egui::ScrollArea::vertical()
                    .id_salt("import-export-output")
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(display)
                                .code_editor()
                                .desired_rows(10)
                                .desired_width(f32::INFINITY),
                        );
                    });
                if open_editor {
                    let sql = display.clone();
                    self.workspace.open_editor("Editor", sql);
                }
            }
            ActiveView::Diagnose => {
                ui.label("Database tools");
                for id in ["TraceOptimization1", "mAlertLogViewer", "mLogSwitchFrequencyMap", "ASMManager1", "NLSParameters1", "bbAWRBrowser", "ProfilerAnalysis1"] {
                    if let Some(definition) = crate::db::database_tools::definition(id)
                        && ui.button(definition.title).clicked() {self.open_database_tool(id);}
                }
            }
            ActiveView::DatabaseTool => {}
            ActiveView::TeamCoding => self.render_team_coding(ctx, ui),
            ActiveView::UnitTesting => self.render_unit_testing(ctx, ui),
            ActiveView::Automation => self.render_automation(ctx, ui),
            ActiveView::Options => {
                egui::ScrollArea::vertical().id_salt("full-options").show(ui, |ui| {
                ui.heading("Options");
                ui.horizontal(|ui| {
                    if ui.selectable_label(!self.formatter_options.open && !self.options_editor_open, "General").clicked() {
                        self.formatter_options.open = false;
                        self.options_editor_open = false;
                    }
                    if ui.selectable_label(self.options_editor_open && !self.formatter_options.open, "Editor (Behavior / Display / Lexers)").clicked() {
                        self.formatter_options.open = false;
                        self.options_editor_open = true;
                    }
                    if ui.selectable_label(self.formatter_options.open, "Formatter").clicked() {
                        self.formatter_options.open = true;
                        self.options_editor_open = false;
                    }
                });
                if self.formatter_options.open {
                    if self.formatter_options.render(ui, &self.store, &mut self.workspace.status_text) {
                        if let Some(tab) = self.workspace.editor_tabs.get(self.workspace.active_editor_idx) {
                            self.workspace.activate(WindowId::Editor(tab.id));
                        } else {
                            self.switch_view(ctx, ActiveView::Editor);
                        }
                    }
                    return;
                }
                if self.options_editor_open {
                    self.render_editor_options_panel(ui);
                    return;
                }
                let palette = theme::ThemeTokens::of(ui);
                egui::Frame::new().fill(palette.bg_sidebar).corner_radius(6)
                    .stroke(egui::Stroke::new(1., palette.border_hairline)).inner_margin(12)
                    .show(ui, |ui| {
                        egui::Grid::new("query_options").min_col_width(112.).spacing([10., 10.]).show(ui, |ui| {
                            ui.label("Transactions");
                            ui.checkbox(&mut self.options.auto_commit, "Auto-commit after DML");
                            ui.end_row();
                            ui.label("SQL output");
                            if ui.selectable_label(self.options.spool_sql_to_file, "Spool SQL to file…").clicked() {
                                self.dispatch_database_menu(ctx, "ToFile");
                            }
                            ui.end_row();
                            let label = ui.label("Fetch limit");
                            ui.add(egui::DragValue::new(&mut self.options.fetch_limit).range(10..=50000))
                                .labelled_by(label.id);
                            ui.end_row();
                        });
                        ui.add_space(8.);
                        if ui.add(theme::primary_button(ui, "Save Options")).clicked() {
                            let _ = self.store.save_options(&self.options);
                            self.workspace.status_text = "Options saved.".into();
                        }
                    });
                ui.separator();
                ui.strong("Code Insight");
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut self.insight_options.columns, "Columns");
                    ui.checkbox(&mut self.insight_options.objects, "Objects");
                    ui.checkbox(&mut self.insight_options.routines, "Routines");
                    ui.checkbox(&mut self.insight_options.keywords, "Keywords");
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("Auto-popup delay");
                    ui.add(egui::DragValue::new(&mut self.insight_options.delay_ms).range(0..=5000).suffix(" ms"))
                        .on_hover_text("0 disables automatic popups. Manual completion remains available.");
                    ui.label("Catalog cache");
                    ui.add(egui::DragValue::new(&mut self.insight_options.cache_seconds).range(0..=300).suffix(" s"))
                        .on_hover_text("0 disables caching. Metadata is retained per connection.");
                    if ui.button("Save Code Insight").clicked() {
                        self.workspace.status_text = match self.store.save_tool_setting("insight_options", &self.insight_options) {
                            Ok(()) => "Code Insight settings saved.".into(),
                            Err(error) => format!("Save Code Insight settings: {error:#}"),
                        };
                    }
                    if ui.button("Clear cache").clicked() { self.workspace.insight_cache = Arc::default(); }
                });
                ui.separator();
                ui.strong("Code Insight aliases");
                ui.horizontal_wrapped(|ui| {
                    ui.add(theme::text_field(&mut self.workspace.insight_alias_name).hint_text("Alias").desired_width(100.));
                    ui.add(theme::text_field(&mut self.workspace.insight_alias_target).hint_text("SCHEMA.TABLE").desired_width(180.));
                    if ui.button("Save alias").clicked() {
                        let name = self.workspace.insight_alias_name.trim().to_uppercase();
                        let target = self.workspace.insight_alias_target.trim();
                        let valid = |input: &str| !input.is_empty() && input.chars()
                            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '$' | '#'));
                        self.workspace.status_text = match target.split_once('.') {
                            Some((owner, table)) if valid(&name) && valid(owner) && valid(table) => {
                                let mut aliases = self.insight_aliases.clone();
                                aliases.insert(name, (owner.to_uppercase(), table.to_uppercase()));
                                match self.store.save_tool_setting("insight_aliases", &aliases) {
                                    Ok(()) => { self.insight_aliases = aliases; "Code Insight alias saved.".into() }
                                    Err(error) => format!("Save alias: {error}"),
                                }
                            }
                            _ => "Enter an alias and a target in SCHEMA.TABLE format.".into(),
                        };
                    }
                });
                let mut remove = None;
                for (alias, (owner, table)) in &self.insight_aliases {
                    ui.horizontal(|ui| {
                        ui.monospace(format!("{alias} → {owner}.{table}"));
                        if ui.small_button("Remove").clicked() { remove = Some(alias.clone()); }
                    });
                }
                if let Some(alias) = remove {
                    let mut aliases = self.insight_aliases.clone();
                    aliases.remove(&alias);
                    match self.store.save_tool_setting("insight_aliases", &aliases) {
                        Ok(()) => self.insight_aliases = aliases,
                        Err(error) => self.workspace.status_text = format!("Remove alias: {error}"),
                    }
                }
                ui.separator();
                self.render_quest_options(ui);
                });
            }
            ActiveView::Editor | ActiveView::SchemaBrowser | ActiveView::SessionBrowser => {}
        }
    }

    fn render_network_editor(&mut self, ctx: &egui::Context) {
        if self.show_tns_editor {
            let mut open = self.show_tns_editor;
            crate::native_ui::design::window("Oracle Network File Editor")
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
                            let message = match tns::write_network_file(&self.tns_kind, &self.tns_content) {
                                Ok(_) => {
                                    self.refresh_logins();
                                    format!("Saved {}.ora", self.tns_kind)
                                }
                                Err(e) => format!("Could not save {}.ora. {e}", self.tns_kind),
                            };
                            self.login_status.clone_from(&message);
                            self.workspace.status_text = message;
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

    }

    fn render_modals(&mut self, ctx: &egui::Context) {
        self.render_database_menu_windows(ctx);
        self.render_workspace_save_dialog(ctx);
        self.render_editor_close_dialog(ctx);
        self.render_network_editor(ctx);

        if self.workspace.show_recall_modal {
            let mut open = self.workspace.show_recall_modal;
            let mut close_now = false;
            crate::native_ui::design::window("SQL Recall (F8)")
                .open(&mut open)
                .default_width(640.0)
                .show(ctx, |ui| {
                    ui.add(
                        theme::text_field(&mut self.workspace.recall_filter)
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
            crate::native_ui::design::window("About VOAD").open(&mut open).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.add(toad_icons::img(toad_icons::LOGO, 48.0));
                    ui.vertical(|ui| {
                        ui.heading(format!("VOAD for Oracle  {}", env!("CARGO_PKG_VERSION")));
                        ui.label("SQL and PL/SQL development for Oracle databases");
                        ui.label(format!("Runtime mode: {}", crate::paths::runtime_mode_label()));
                        ui.label(format!("Data folder: {}", crate::paths::voad_data_dir().display()));
                    });
                });
            });
            self.show_about = open;
        }
    }
}

impl eframe::App for VoadApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.render_ui(ui);
    }
}

impl VoadApp {
    fn render_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let previous = self.workspace.query_viewer.foreground()
            .filter(|job| self.workspace.active_window == Some(WindowId::Editor(job.editor)))
            .map(|_| self.editor_id());
        self.poll_async(&ctx);
        self.files.poll(&mut self.workspace);
        let dark = design::is_dark(&self.options.theme, ctx.system_theme());
        if dark != self.dark_mode {
            self.dark_mode = dark;
            theme::apply_preference(&ctx, &self.options.theme, dark);
        }
        self.process_auto_login(&ctx);
        if self.show_login_modal {
            self.render_database_login(ui);
            self.render_network_editor(&ctx);
            return;
        }
        let blocked = self.workspace.query_viewer.blocking();
        if blocked {
            self.workspace.query_viewer.progress(&ctx, self.editor_prefs.query_escape);
            ui.disable();
            // The keyboard shortcuts read raw events even on a disabled Ui.
            ctx.input_mut(|input| input.events.retain(|event| !matches!(event,
                egui::Event::Key {..} | egui::Event::Text(_) | egui::Event::Paste(_) | egui::Event::Cut)));
        } else if !self.workspace.session_browser.configuring_tabs() {
            self.mdi_window_shortcuts(&ctx);
        }
        if ui.available_size().y < 600. {
            ui.spacing_mut().item_spacing.y = 2.;
        }
        self.render_menu_bar(&ctx, ui);
        self.render_toolbar_and_conn_bar(&ctx, ui);
        let target=self.active_session().map(|s|(s.user.as_str(),s.database.as_str()));
        let window=self.workspace.active_window.and_then(|window|match window {
            WindowId::Editor(id)=>self.workspace.editor_tabs.iter().find(|tab|tab.id==id).map(|tab|tab.title.as_str()),
            WindowId::Tool(view)=>Some(view.window_label().1),
            WindowId::DatabaseTool(id)=>Some(crate::db::database_tools::definition(id).map_or(id, |definition|definition.title)),
        });
        let title=native_title(target,window);
        if title!=self.window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.window_title=title;
        }

        let status_frame = egui::Frame::side_top_panel(ui.style()).fill(theme::ThemeTokens::of(ui).bg_sidebar)
            .inner_margin(egui::Margin::symmetric(8, 0));
        egui::Panel::bottom("status_bar").exact_size(24.).frame(status_frame).show(ui, |ui| {
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                if let Some(session) = self.active_session() {
                    let transaction = if session.read_only {
                        "Read-only"
                    } else if self.options.auto_commit {
                        "Auto-commit"
                    } else {
                        "Manual commit"
                    };
                    let palette = theme::ThemeTokens::of(ui);
                    let (dot, _) = ui.allocate_exact_size(egui::vec2(7., 16.), egui::Sense::hover());
                    ui.painter().circle_filled(dot.center(), 3., palette.success);
                    let connection = format!("{}@{}", session.user, session.database);
                    ui.scope(|ui| {
                        ui.set_max_width(145.);
                        theme::status_label(ui, &connection);
                    });
                    theme::toolbar_separator(ui);
                    theme::status_label(ui, transaction);
                    theme::toolbar_separator(ui);
                }
                if self.workspace.view() == Some(ActiveView::Editor)
                    && let Some(tab) = self.workspace.editor_tabs.get(self.workspace.active_editor_idx)
                {
                    let cursor = egui::TextEdit::load_state(&ctx, self.editor_id())
                        .and_then(|state| state.cursor.char_range())
                        .map_or(0, |range| range.primary.index.0);
                    let (line, column) = tab.sql.chars().take(cursor).fold((1, 1), |(line, column), ch| {
                        if ch == '\n' { (line + 1, 1) } else { (line, column + 1) }
                    });
                    theme::status_label(ui, &format!("Ln {line}, Col {column}"));
                    theme::toolbar_separator(ui);
                    if let Some((status, elapsed)) = self.workspace.query_viewer.editor_status(tab.id) {
                        ui.add(egui::Spinner::new().size(13.));
                        let count = tab.last_query.as_ref().map_or(0, |result| result.rows.len());
                        theme::status_label(ui, &format!("{status} · {count} rows · {:.1} s", elapsed as f64 / 1000.));
                        ctx.request_repaint_after(Duration::from_millis(100));
                        return;
                    }
                    if let Some(result) = &tab.last_query {
                        theme::status_label(ui, &format!("{} rows · {} ms", result.rows.len(), result.elapsed_ms));
                        theme::toolbar_separator(ui);
                    }
                }
                if self.connecting || self.workspace.busy || self.workspace.editor_tabs.iter().any(|tab|tab.tools.file_job.is_some()) {
                    ui.add(egui::Spinner::new().size(13.));
                }
                theme::status_label(ui, &self.workspace.status_text);
            });
        });

        let scope = (
            self.active_session_id.clone(),
            format!("{:?}", self.workspace.active_window),
        );
        egui::CentralPanel::default().frame(theme::sheet(ui,ui.available_height()<380.)).show(ui, |ui| {
            ui.push_id(scope, |ui| match self.workspace.view() {
                Some(ActiveView::Editor) => self.render_editor_view(&ctx, ui),
                Some(ActiveView::SchemaBrowser) => self.render_schema_browser(&ctx, ui),
                Some(ActiveView::SessionBrowser) => self.render_session_browser(&ctx, ui),
                Some(ActiveView::DatabaseTool) => {
                    if let Some(WindowId::DatabaseTool(id)) = self.workspace.active_window {
                        let height = ui.available_height();
                        egui::ScrollArea::vertical().id_salt("database-tool-content").auto_shrink([false,false]).show(ui, |ui| {
                            ui.set_max_height(height);
                            self.render_database_tool(&ctx, ui, id);
                        });
                    }
                }
                Some(_) => self.render_secondary_views(&ctx, ui),
                None => {
                    design::empty(ui,"No active window","Open an editor or a database tool from the toolbar.");
                }
            });
        });

        if blocked { return; }
        // The previous modal can still suppress TextEdit focus during this pass.
        // Only return focus to the same worksheet on the same connection.
        if let Some(id) = previous
            && self.workspace.view() == Some(ActiveView::Editor)
            && self.editor_id() == id
        {
            ctx.memory_mut(|m| m.request_focus(id));
        }
        self.render_floating_results(&ctx);
        self.render_debugger_window(&ctx);
        self.render_rman_confirmation(&ctx);
        self.render_quest_handoff(&ctx);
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
                ui.add(theme::text_field(target).hint_text("Target table"));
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
    crate::native_ui::design::window("Export Data Grid")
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
) -> (bool, Option<String>) {
    let mut cancelled = None;
    let mut open = true;
    crate::native_ui::design::window(format!("Describe {}.{}", detail.owner, detail.name))
        .id(id)
        .open(&mut open)
        .default_width(680.0)
        .show(ctx, |ui| {
            let entries=detail.tabs.iter().map(|tab|(tab.tab_id.as_str(),tab.label.as_str())).collect::<Vec<_>>();
            theme::object_tabs(ui,&entries,selected);
            if let Some(tab) = detail.tabs.iter().find(|tab| &tab.tab_id == selected) {
                if tab.kind == "lazy_grid" {
                    if schema_browser::grid_loading(ui, &tab.label) {
                        cancelled = Some(tab.tab_id.clone());
                    }
                    return;
                }
                egui::ScrollArea::both()
                    .max_height(450.0)
                    .show(ui, |ui| render_object_detail(ui, tab, sorts));
            }
        });
    (open, cancelled)
}

fn render_object_detail(
    ui: &mut egui::Ui,
    tab: &crate::models::ObjectDetailTab,
    sorts: &mut HashMap<String, (usize, bool)>,
) {
    if tab.kind == "lazy_script" {
        schema_browser::script_loading(ui);
    } else if tab.kind == "lazy_data" {
        ui.label("Open the Data tab in Schema Browser to fetch rows.");
    } else if tab.kind=="error" {
        theme::error_banner(ui,tab.text.as_deref().unwrap_or("Unable to load object details."));
    } else if let Some(text) = &tab.text {
        ui.add(
            egui::TextEdit::multiline(&mut text.as_str())
                .code_editor()
                .desired_width(f32::INFINITY),
        );
    } else if !tab.kv.is_empty() {
        let rows = tab.kv.iter().map(|(key, value)| vec![serde_json::json!(key), serde_json::json!(value)]).collect::<Vec<_>>();
        render_toad_grid(ui, &format!("detail_kv_{}", tab.tab_id), &["Property".into(), "Value".into()], &rows, sorts, None);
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
        | "FUNCTION" | "PACKAGE" | "PACKAGE BODY" | "TRIGGER" | "TYPE" | "TYPE BODY"
        | "HIERARCHY" | "ATTRIBUTE DIMENSION" | "ANALYTIC VIEW" | "DIMENSION" | "LIBRARY"
        | "JAVA SOURCE" | "JAVA CLASS" | "JAVA RESOURCE" | "OPERATOR" | "INDEXTYPE" | "DIRECTORY"
        | "PROFILE" | "CONTEXT" | "CLUSTER" | "EDITION" => kind,
        "ROLE"|"USER" if !matches!(qualified.to_uppercase().as_str(),"\"SYS\""|"\"SYSTEM\""|"\"PUBLIC\""|"\"DBA\"") && !qualified.to_uppercase().starts_with("\"C##")=>kind,
        "UNIFIED AUDIT POLICY" if !qualified.to_uppercase().starts_with("\"ORA_")=>return Some(format!("DROP AUDIT POLICY {qualified}")),
        "SQL TRANSLATION PROFILE"|"REFRESH GROUP"=>{
            let method=if kind=="REFRESH GROUP"{"DBMS_REFRESH.DESTROY"}else{"DBMS_SQL_TRANSLATOR.DROP_PROFILE"};
            let target=crate::db::sql_literal(&serde_json::Value::String(qualified.into()));
            return Some(format!("BEGIN {method}({target}); END;"));
        }
        "MATERIALIZED VIEW LOG"=>return Some(format!("DROP MATERIALIZED VIEW LOG ON {qualified}")),
        "QUEUE"|"QUEUE TABLE"|"RULE"|"RULE SET"|"EVALUATION CONTEXT"|"SCHEDULER GROUP"=>{
            let package=match kind{"QUEUE"|"QUEUE TABLE"=>"DBMS_AQADM","SCHEDULER GROUP"=>"DBMS_SCHEDULER",_=>"DBMS_RULE_ADM"};
            let suffix=if kind=="SCHEDULER GROUP"{"GROUP".into()}else{kind.replace(' ',"_")};
            let target=crate::db::sql_literal(&serde_json::Value::String(qualified.into()));
            return Some(format!("BEGIN {package}.DROP_{suffix}({target}); END;"));
        }
        "PROGRAM" | "SCHEDULE" | "SCHEDULER JOB" | "WINDOW" | "WINDOW GROUP" | "JOB CLASS" => {
            let suffix=if kind=="SCHEDULER JOB" {"JOB".to_string()}else{kind.replace(' ',"_")};
            let target=crate::db::sql_literal(&serde_json::Value::String(qualified.into()));
            return Some(format!("BEGIN DBMS_SCHEDULER.DROP_{suffix}({target}); END;"));
        }
        _ => return None,
    };
    Some(format!("DROP {verb} {qualified}"))
}

fn filter_grid_rows(rows: Vec<Vec<serde_json::Value>>, filter: &str) -> Vec<Vec<serde_json::Value>> {
    let filter=filter.trim().to_lowercase();
    if filter.is_empty(){return rows;}
    rows.into_iter().filter(|row|row.iter().any(|value|json_cell_to_string(value).to_lowercase().contains(&filter))).collect()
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
            ui.weak("(No data available — requires DBA privileges or empty view)");
        } else {
            ui.horizontal(|ui| {
                ui.weak(format!("{} row(s)", filtered.len()));
                if ui.small_button("Copy CSV").clicked() {
                    ui.ctx().copy_text(rows_to_csv(&cols, &filtered));
                }
            });
            render_toad_grid(ui, id, &cols, &filtered, sorts, None);
        }
    } else if let Some(obj) = val.as_object() {
        let rows: Vec<_> = obj.iter().filter_map(|(key, value)| {
            let key = prettify_tab_name(key);
            let rendered = json_cell_to_string(value);
            (filter.is_empty() || key.to_lowercase().contains(filter) || rendered.to_lowercase().contains(filter))
                .then(|| vec![serde_json::json!(key), value.clone()])
        }).collect();
        render_toad_grid(ui, id, &["Metric / Property".into(), "Value".into()], &rows, sorts, None);
    } else if let Some(arr) = val.as_array() {
        if arr.is_empty() {
            ui.weak("(Empty)");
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

fn render_toad_grid(
    ui: &mut egui::Ui,
    id: &str,
    columns: &[String],
    rows: &[Vec<serde_json::Value>],
    sorts: &mut HashMap<String, (usize, bool)>,
    selected_row: Option<usize>,
) -> Option<usize> {
    let height = ui.available_height() - 25.;
    editor_grid::render_table(ui, id, columns, rows, sorts, selected_row, height).row
}

fn native_title(connection:Option<(&str,&str)>,window:Option<&str>)->String {
    let mut title=connection.map_or_else(||"Voad for Oracle".into(),|(user,database)|format!("{user}@{database} - Voad for Oracle"));
    if let Some(window)=window{
        title.push_str(&format!(" - [{window}]"));
    }
    title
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
        .with_title("Voad for Oracle")
        .with_minimize_button(true)
        .with_inner_size([1440.0, 900.0])
        .with_min_inner_size([680.0, 460.0]);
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
        "Voad for Oracle",
        native_options,
        Box::new(move |cc| Ok(Box::new(VoadApp::new(cc, rt_handle, store, sessions)))),
    )
    .map_err(|e| anyhow::anyhow!("Native GUI error: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    pub(super) fn oracle_request() -> anyhow::Result<ConnectRequest> {
        let mut req = login::blank_login(false);
        req.method = ConnectMethod::Direct;
        req.host = std::env::var("VOAD_TEST_ORACLE_HOST")?;
        req.port = std::env::var("VOAD_TEST_ORACLE_PORT")?.parse()?;
        req.service_name = std::env::var("VOAD_TEST_ORACLE_SERVICE")?;
        req.user = std::env::var("VOAD_TEST_ORACLE_USER")?;
        req.password = std::env::var("VOAD_TEST_ORACLE_PASSWORD")?;
        Ok(req)
    }

    pub(super) fn make_app() -> (VoadApp, egui::Context) {
        let ctx = egui::Context::default();
        let store = Arc::new(
            UserStore::from_connection(rusqlite::Connection::open_in_memory().unwrap()).unwrap(),
        );
        let sessions = Arc::new(SessionManager::new(store.clone()));
        let mut app = VoadApp::with_context(&ctx, tokio::runtime::Handle::current(), store, sessions);
        app.sb_prefs = schema_browser_prefs::SchemaBrowserPrefs::default();
        app.sb_prefs_path = None;
        app.editor_prefs = editor_prefs::EditorPrefs::default();
        app.editor_prefs_path = None;
        app.recovery_path = None;
        app.pending_recovery.clear();
        app.find_macros.clear();
        (app, ctx)
    }

    fn editor_key(
        app: &mut VoadApp,
        ctx: &egui::Context,
        key: egui::Key,
        modifiers: egui::Modifiers,
        text: Option<&str>,
    ) {
        let mut events = vec![egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers,
        }];
        if let Some(text) = text {
            events.push(egui::Event::Text(text.into()));
        }
        let mut frame = ctx.run_ui(
            egui::RawInput { events, ..Default::default() },
            |ui| app.render_editor_view(ctx, ui),
        );
        frame.textures_delta.clear();
    }

    #[tokio::test]
    async fn split_shortcut_renders_both_panes_with_one_document() {
        let (mut app, ctx) = make_app();
        app.show_login_modal = false;
        let sql = "SELECT 'two panes' FROM DUAL;";
        app.workspace.editor_tabs[0].sql = sql.into();
        let primary = app.editor_id();
        editor_tools::set_cursor(&ctx, primary, 0..0);
        editor_key(&mut app, &ctx, egui::Key::F2, egui::Modifiers::CTRL, None);
        assert!(app.workspace.editor_tabs[0].tools.split_editor);
        editor_tools::set_cursor(&ctx, primary.with("secondary"), 5..5);
        let mut frame = ctx.run_ui(egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1050., 800.))),
            ..Default::default()
        }, |ui| app.render_editor_view(&ctx, ui));
        frame.textures_delta.clear();
        let top = ctx.read_response(primary).unwrap().rect;
        let bottom = ctx.read_response(primary.with("secondary")).unwrap().rect;
        assert!(top.bottom() <= bottom.top());
        assert_eq!(app.workspace.editor_tabs.len(), 1);
        assert_eq!(app.workspace.editor_tabs[0].sql, sql);
    }

    #[tokio::test]
    async fn highlight_shortcut_selects_sql_and_shift_variant_leaves_text_and_caret_intact() {
        let (mut app, ctx) = make_app();
        app.show_login_modal = false;
        let sql = "SELECT 'é' FROM dual;\nSELECT 22 FROM dual;";
        app.workspace.editor_tabs[0].sql = sql.into();
        let id = app.editor_id();
        let position = sql.chars().position(|ch| ch == '2').unwrap();
        editor_tools::set_cursor(&ctx, id, position..position);
        editor_key(&mut app, &ctx, egui::Key::H, egui::Modifiers::CTRL | egui::Modifiers::SHIFT, None);
        assert_eq!(app.workspace.editor_tabs[0].sql, sql);
        assert_eq!(editor_tools::cursor_range(&ctx, id), Some(position..position));

        editor_key(&mut app, &ctx, egui::Key::H, egui::Modifiers::CTRL, None);
        let chosen = editor_tools::cursor_range(&ctx, id).unwrap();
        assert_eq!(sql.chars().skip(chosen.start).take(chosen.len()).collect::<String>(), "SELECT 22 FROM dual");
        assert_eq!(app.workspace.editor_tabs[0].sql, sql);

        app.workspace.editor_tabs[0].kind = DocumentKind::Text;
        editor_tools::set_cursor(&ctx, id, position..position);
        editor_key(&mut app, &ctx, egui::Key::H, egui::Modifiers::CTRL, None);
        assert_eq!(app.workspace.editor_tabs[0].sql, sql);
        assert_eq!(editor_tools::cursor_range(&ctx, id), Some(position..position));
    }

    #[tokio::test]
    async fn highlight_then_format_preserves_the_other_statements_and_supports_undo() {
        let (mut app, ctx) = make_app();
        app.show_login_modal = false;
        let prefix = "select 'café' from dual;\n\n";
        let snippet = "select a, b from t where a=1 and b=2";
        let suffix = ";\n\nwhere ;\nselect 'after' from dual;";
        let sql = format!("{prefix}{snippet}{suffix}");
        app.workspace.editor_tabs[0].sql.clone_from(&sql);
        let id = app.editor_id();
        let position = prefix.chars().count() + 10;
        editor_tools::set_cursor(&ctx, id, position..position);
        editor_key(&mut app, &ctx, egui::Key::H, egui::Modifiers::CTRL, None);
        let original_selection = editor_tools::cursor_range(&ctx, id);
        let messages = app.workspace.editor_tabs[0].messages.clone();
        assert_eq!(original_selection, Some(prefix.chars().count()..prefix.chars().count() + snippet.len()));
        editor_key(&mut app, &ctx, egui::Key::F, egui::Modifiers::CTRL | egui::Modifiers::SHIFT, None);
        let formatted = "SELECT\n    a,\n    b\nFROM t\nWHERE a = 1\n    AND b = 2";
        assert_eq!(app.workspace.editor_tabs[0].sql, format!("{prefix}{formatted}{suffix}"));
        assert_eq!(editor_tools::cursor_range(&ctx, id), Some(prefix.chars().count()..prefix.chars().count() + formatted.len()));
        assert_eq!(app.workspace.editor_tabs[0].messages, messages);
        editor_key(&mut app, &ctx, egui::Key::Z, egui::Modifiers::CTRL | egui::Modifiers::COMMAND, None);
        assert_eq!(app.workspace.editor_tabs[0].sql, sql);
        assert_eq!(editor_tools::cursor_range(&ctx, id), original_selection);
    }

    #[tokio::test]
    async fn run_rejects_a_selected_script_and_format_ignores_text_worksheets() {
        let (mut app, ctx) = make_app();
        app.show_login_modal = false;
        let sql = "select 1 from dual; select 2 from dual;";
        let id = app.editor_id();
        app.workspace.editor_tabs[0].sql = sql.into();
        editor_tools::set_cursor(&ctx, id, 0..sql.len());
        editor_key(&mut app, &ctx, egui::Key::F9, egui::Modifiers::NONE, None);
        assert!(app.workspace.status_text.contains("one statement"));
        assert!(!app.show_login_modal);

        app.workspace.editor_tabs[0].kind = DocumentKind::Text;
        editor_key(&mut app, &ctx, egui::Key::F, egui::Modifiers::CTRL | egui::Modifiers::SHIFT, None);
        assert_eq!(app.workspace.editor_tabs[0].sql, sql);
    }

    #[tokio::test]
    async fn sql_recall_arrows_restore_draft_and_do_not_cross_the_end_of_history() {
        let (mut app, ctx) = make_app();
        app.show_login_modal = false;
        let id = app.editor_id();
        app.workspace.editor_tabs[0].sql = "draft".into();
        editor_tools::set_cursor(&ctx, id, 0..0);
        editor_key(&mut app, &ctx, egui::Key::ArrowUp, egui::Modifiers::ALT, None);
        assert_eq!(app.workspace.editor_tabs[0].sql, "draft");
        app.store.add_sql_recall("SELECT 1 FROM DUAL", "test", 0, "OK", None).unwrap();
        editor_key(&mut app, &ctx, egui::Key::ArrowUp, egui::Modifiers::ALT, None);
        assert_eq!(app.workspace.editor_tabs[0].sql, "SELECT 1 FROM DUAL");
        editor_key(&mut app, &ctx, egui::Key::ArrowUp, egui::Modifiers::ALT, None);
        assert_eq!(app.workspace.editor_tabs[0].sql, "SELECT 1 FROM DUAL");
        editor_key(&mut app, &ctx, egui::Key::ArrowDown, egui::Modifiers::ALT, None);
        assert_eq!(app.workspace.editor_tabs[0].sql, "draft");
    }

    #[tokio::test]
    async fn code_insight_tab_extends_common_prefix_then_period_opens_child_list() {
        use crate::db::editor::{Scope, Suggestion, SuggestionKind};
        let (mut app, ctx) = make_app();
        app.show_login_modal = false;
        let id = app.editor_id();
        let tab = &mut app.workspace.editor_tabs[0];
        tab.sql = "SELECT EM FROM EMPLOYEES".into();
        let caret = "SELECT EM".len();
        let table = |name: &str| Suggestion { name: name.into(), kind: SuggestionKind::Table, detail: "HR".into() };
        tab.tools.completion = Some(editor_tools::Completion {
            range: caret - 2..caret,
            caret,
            scope: Scope::Any,
            entries: vec![table("EMPLOYEES"), table("EMPLOYERS")],
            selected: 0,
            reveal_selection: false,
        });
        editor_tools::set_cursor(&ctx, id, caret..caret);
        editor_key(&mut app, &ctx, egui::Key::Tab, egui::Modifiers::NONE, None);
        assert_eq!(app.workspace.editor_tabs[0].sql, "SELECT EMPLOYE FROM EMPLOYEES");
        let popup = app.workspace.editor_tabs[0].tools.completion.as_ref().unwrap();
        assert_eq!(popup.entries.len(), 2);
        assert_eq!(editor_tools::caret_position(&ctx, id), Some(popup.caret));
        assert!(ctx.memory(|memory| memory.has_focus(id)));
        editor_key(&mut app, &ctx, egui::Key::Period, egui::Modifiers::NONE, Some("."));
        let tab = &app.workspace.editor_tabs[0];
        assert_eq!(tab.sql, "SELECT EMPLOYEES. FROM EMPLOYEES");
        assert_eq!(tab.tools.completion.as_ref().unwrap().scope, Scope::Columns { owner: "HR".into(), table: "EMPLOYEES".into() });

        let before = tab.sql.clone();
        editor_key(&mut app, &ctx, egui::Key::Escape, egui::Modifiers::NONE, None);
        assert!(app.workspace.editor_tabs[0].tools.completion.is_none());
        assert_eq!(app.workspace.editor_tabs[0].sql, before);
    }

    #[tokio::test]
    async fn sandbox_pick_list_uses_column_names_and_accepts_only_the_identifier_prefix() {
        let (mut app, ctx) = make_app();
        let mut request = app.login_req.clone();
        request.method = ConnectMethod::Sandbox;
        app.connect_request(&ctx, request);
        tokio::time::timeout(Duration::from_secs(5), async {
            while app.active_session_id.is_none() {
                tokio::time::sleep(Duration::from_millis(10)).await;
                app.poll_async(&ctx);
            }
        }).await.unwrap();

        let sql = "SELECT e.dep FROM employees e";
        let caret = "SELECT e.dep".len();
        app.workspace.editor_tabs[0].sql = sql.into();
        let id = app.editor_id();
        editor_tools::set_cursor(&ctx, id, caret..caret);
        editor_key(&mut app, &ctx, egui::Key::T, egui::Modifiers::CTRL, None);
        tokio::time::timeout(Duration::from_secs(5), async {
            while app.workspace.editor_tabs[0].tools.completion_loading {
                tokio::time::sleep(Duration::from_millis(10)).await;
                app.poll_async(&ctx);
            }
        }).await.unwrap();
        let popup = app.workspace.editor_tabs[0].tools.completion.as_ref().unwrap();
        let names: Vec<_> = popup.entries.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, ["DEPARTMENT_ID"]);
        editor_key(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE, None);
        assert_eq!(app.workspace.editor_tabs[0].sql, "SELECT e.DEPARTMENT_ID FROM employees e");
    }

    #[tokio::test]
    async fn bookmarks_set_jump_and_clear_without_mutating_the_worksheet() {
        let (mut app, ctx) = make_app();
        app.show_login_modal = false;
        let sql = "select 1;\nselect 2;";
        app.workspace.editor_tabs[0].sql = sql.into();
        let id = app.editor_id();
        editor_tools::set_cursor(&ctx, id, 12..12);
        editor_key(&mut app, &ctx, egui::Key::Num1, egui::Modifiers::CTRL | egui::Modifiers::SHIFT, None);
        assert_eq!(app.workspace.editor_tabs[0].tools.bookmarks[1], Some(10));
        editor_tools::set_cursor(&ctx, id, 0..0);
        editor_key(&mut app, &ctx, egui::Key::Num1, egui::Modifiers::CTRL, None);
        assert_eq!(editor_tools::cursor_range(&ctx, id), Some(10..10));
        editor_key(&mut app, &ctx, egui::Key::Num1, egui::Modifiers::CTRL | egui::Modifiers::SHIFT, None);
        editor_tools::set_cursor(&ctx, id, 0..0);
        editor_key(&mut app, &ctx, egui::Key::Num1, egui::Modifiers::CTRL, None);
        assert_eq!(editor_tools::cursor_range(&ctx, id), Some(0..0));
        assert_eq!(app.workspace.editor_tabs[0].sql, sql);
    }

    #[tokio::test]
    async fn dismissed_or_stale_catalog_results_cannot_replace_the_current_pick_list() {
        use crate::db::editor::{Scope, Suggestion, SuggestionKind};
        let (mut app, ctx) = make_app();
        app.select_connection(Some("first".into()), "HR");
        let tab = &mut app.workspace.editor_tabs[0];
        tab.sql = "EMP".into();
        tab.tools.completion_token = 2;
        tab.tools.completion_loading = true;
        tab.tools.completion = Some(editor_tools::Completion {
            range: 0..3, caret: 3, scope: Scope::Objects, entries: Vec::new(),
            selected: 0, reveal_selection: false,
        });
        let id = tab.id;
        let entries = vec![Suggestion { name: "EMPLOYEES".into(), kind: SuggestionKind::Table, detail: "HR".into() }];
        app.receive_workspace_msg(&ctx, "first", WorkspaceMsg::EditorCompletion(id, "OLD".into(), 2, Ok(entries.clone())));
        assert!(app.workspace.editor_tabs[0].tools.completion.as_ref().unwrap().entries.is_empty());
        app.receive_workspace_msg(&ctx, "first", WorkspaceMsg::EditorCompletion(id, "EMP".into(), 2, Ok(entries.clone())));
        assert_eq!(app.workspace.editor_tabs[0].tools.completion.as_ref().unwrap().entries, entries);
        app.workspace.editor_tabs[0].tools.dismiss_completion();
        app.receive_workspace_msg(&ctx, "first", WorkspaceMsg::EditorCompletion(id, "EMP".into(), 2, Ok(entries)));
        assert!(app.workspace.editor_tabs[0].tools.completion.is_none());
    }

    #[tokio::test]
    async fn closing_tab_preserves_other_windows_and_requests_approval_for_dirty_documents() {
        let (mut app, ctx) = make_app();
        app.workspace.open_editor("Editor", String::new());
        let clean = app.workspace.editor_tabs[1].id;
        app.workspace.editor_tabs[0].sql = "unsaved".into();
        let dirty = app.workspace.editor_tabs[0].id;
        app.request_editor_close(&ctx, vec![clean]);
        assert_eq!(app.workspace.windows, [WindowId::Editor(dirty)]);
        app.request_editor_close(&ctx, vec![dirty]);
        assert_eq!(app.workspace.pending_editor_close, [dirty]);
        assert_eq!(app.workspace.editor_tabs[0].sql, "unsaved");
    }

    #[tokio::test]
    async fn primary_views_render_in_both_themes_at_desktop_and_minimum_sizes() {
        let (mut app, ctx) = make_app();
        let mut request = app.login_req.clone();
        request.method = ConnectMethod::Sandbox;
        app.connect_request(&ctx, request);
        tokio::time::timeout(Duration::from_secs(5), async {
            while app.active_session_id.is_none() {
                tokio::time::sleep(Duration::from_millis(10)).await;
                app.poll_async(&ctx);
            }
        }).await.unwrap();

        let views = [
            ActiveView::Editor, ActiveView::SchemaBrowser, ActiveView::SessionBrowser,
            ActiveView::DatabaseBrowser, ActiveView::Tablespaces, ActiveView::HealthCheck,
            ActiveView::ObjectSearch, ActiveView::QueryBuilder, ActiveView::ErDiagram,
            ActiveView::CreateObject, ActiveView::Compare, ActiveView::ImportExport,
            ActiveView::Options, ActiveView::Diagnose,
        ];
        for dark in [true, false] {
            theme::apply_theme(&ctx, dark);
            app.dark_mode = dark;
            app.options.theme = if dark { "dark" } else { "light" }.into();
            for size in [egui::vec2(680., 480.), egui::vec2(1440., 900.)] {
                for view in views {
                    app.switch_view(&ctx, view);
                    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
                    let mut output = ctx.run_ui(
                        egui::RawInput { screen_rect: Some(screen), ..Default::default() },
                        |ui| app.render_ui(ui),
                    );
                    output.textures_delta.clear();
                    match view {
                        ActiveView::CreateObject => assert_eq!(app.workspace.active_window, Some(WindowId::DatabaseTool("mTable"))),
                        ActiveView::Compare => assert_eq!(app.workspace.active_window, Some(WindowId::DatabaseTool("bbCompareMultipleSchemas"))),
                        ActiveView::ImportExport => assert_eq!(app.workspace.active_window, Some(WindowId::DatabaseTool("bbExportDDL"))),
                        ActiveView::Diagnose => assert_eq!(app.workspace.active_window, Some(WindowId::DatabaseTool("TraceOptimization1"))),
                        _ => assert_eq!(app.workspace.view(), Some(view)),
                    }
                    assert!(!output.shapes.is_empty(), "{view:?} at {size:?}");
                    assert!(output.shapes.iter().all(|shape| shape.clip_rect.is_finite()));
                }
                app.show_login_modal = true;
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        ..Default::default()
                    },
                    |ui| app.render_ui(ui),
                );
                output.textures_delta.clear();
                assert!(app.show_login_modal);
                assert!(!output.shapes.is_empty());
                app.show_login_modal = false;
            }
        }
    }

    #[test]
    fn inactive_status_returns_only_to_the_original_window() {
        let mut ws = ConnectionWorkspace::new("HR");
        let editor = WindowId::Editor(1);
        let browser = WindowId::Tool(ActiveView::SessionBrowser);
        ws.status_text = "Executing".into();
        ws.open_tool(ActiveView::SessionBrowser);
        ws.window_status(browser, "5 sessions".into());
        ws.window_status(editor, "3 rows".into());
        assert_eq!(ws.status_text, "5 sessions");
        ws.activate(editor);
        assert_eq!(ws.status_text, "3 rows");
        ws.close(browser);
        ws.window_status(browser, "Late refresh".into());
        ws.open_tool(ActiveView::SessionBrowser);
        assert_eq!(ws.status_text, "Ready");
        ws.close(browser);
        assert_eq!(ws.status_text, "3 rows");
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
        chord(&mut app, egui::Key::R, egui::Modifiers::CTRL);
        assert!(app.workspace.editor_tabs[0].tools.find_open);
        app.workspace.editor_tabs[0].tools.find_open = false;
        chord(&mut app, egui::Key::S, egui::Modifiers::CTRL | egui::Modifiers::SHIFT);
        assert_eq!(app.workspace.editor_tabs[0].tools.file_dialog, Some((true, String::new())));
        app.workspace.editor_tabs[0].tools.file_dialog = None;
        let tools = &mut app.workspace.editor_tabs[0].tools;
        tools.results_pane = ResultsPane::Collapsed;
        chord(&mut app, egui::Key::PageDown, egui::Modifiers::CTRL | egui::Modifiers::ALT);
        assert!(app.workspace.editor_tabs[0].tools.results_pane == ResultsPane::Docked);
        assert_eq!(app.workspace.editor_tabs[0].bottom_tab, EditorBottomTab::AutoTrace);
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
