use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Exact connection methods matching Toad `TfrmLogin.pcDatabase` tabs (`tabTNS` active by default).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ConnectMethod {
    #[default]
    Tns,
    Direct,
    Ldap,
    Sandbox,
}

/// Exact `Connect as` privilege roles matching `TfrmLogin.cbConnectAs.Items`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ConnectAs {
    #[default]
    Normal,
    SysASM,
    SysBackup,
    SysDBA,
    SysDG,
    SysKM,
    SysOper,
}

impl ConnectAs {
    #[allow(dead_code)]
    pub fn as_str(&self) -> &'static str {
        match self {
            ConnectAs::Normal => "Normal",
            ConnectAs::SysASM => "SysASM",
            ConnectAs::SysBackup => "SysBackup",
            ConnectAs::SysDBA => "SysDBA",
            ConnectAs::SysDG => "SysDG",
            ConnectAs::SysKM => "SysKM",
            ConnectAs::SysOper => "SysOper",
        }
    }
}

/// Protocol selection on Direct tab (`TfrmLogin.cboProtocol`: TCP, TCPS).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DirectProtocol {
    #[default]
    TCP,
    TCPS,
}

/// Direct tab target type (`rbServiceName` checked by default, or `rbSID`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DirectTargetType {
    #[default]
    ServiceName,
    Sid,
}

/// Mirrors Toad's `TLoginRec` / `mConnections` grid columns in `TfrmLogin.dfm`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedConnection {
    pub id: String,
    pub user: String,
    pub database: String,
    pub alias: String,
    pub method: ConnectMethod,
    pub connect_as: ConnectAs,
    pub host: String,
    pub port: u16,
    pub target_type: DirectTargetType,
    pub service_name: String,
    pub sid: String,
    pub instance_name: String,
    pub protocol: DirectProtocol,
    pub ldap_descriptor: String,
    pub oracle_home: String,
    pub wallet_path: String,
    pub save_password: bool,
    #[serde(default)]
    pub password: String,
    pub encrypted_password: Option<String>,
    pub favorite: bool,
    pub auto_connect: bool,
    pub read_only: bool,
    pub color: String,
    pub last_connect: Option<String>,
    pub relative_position: i32,
    pub custom_notes: String,
}

impl Default for SavedConnection {
    fn default() -> Self {
        Self {
            id: String::new(),
            user: "HR".into(),
            database: "ORCL_SANDBOX".into(),
            alias: "Local Oracle Sandbox (HR)".into(),
            method: ConnectMethod::Tns,
            connect_as: ConnectAs::Normal,
            host: "localhost".into(),
            port: 1521,
            target_type: DirectTargetType::ServiceName,
            service_name: "FREEPDB1".into(),
            sid: "ORCL".into(),
            instance_name: String::new(),
            protocol: DirectProtocol::TCP,
            ldap_descriptor: String::new(),
            oracle_home: "Voad Pure-Rust Thin Client (No OCI Required)".into(),
            wallet_path: String::new(),
            save_password: true,
            password: String::new(),
            encrypted_password: None,
            favorite: false,
            auto_connect: false,
            read_only: false,
            color: "#2b6cb0".into(),
            last_connect: None,
            relative_position: 0,
            custom_notes: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectRequest {
    pub connection_id: Option<String>,
    pub user: String,
    pub password: String,
    pub database: String,
    pub method: ConnectMethod,
    #[serde(default)]
    pub connect_as: ConnectAs,
    #[serde(default)]
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default)]
    pub target_type: DirectTargetType,
    #[serde(default)]
    pub service_name: String,
    #[serde(default)]
    pub sid: String,
    #[serde(default)]
    pub instance_name: String,
    #[serde(default)]
    pub protocol: DirectProtocol,
    #[serde(default)]
    pub ldap_descriptor: String,
    #[serde(default)]
    pub oracle_home: String,
    #[serde(default)]
    pub wallet_path: String,
    #[serde(default)]
    pub save_password: bool,
    #[serde(default)]
    pub read_only: bool,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub auto_connect: bool,
    #[serde(default = "default_color")]
    pub color: String,
    #[serde(default)]
    pub alias: String,
}

fn default_port() -> u16 {
    1521
}

impl SavedConnection {
    pub(crate) fn is_builtin_sandbox(&self) -> bool {
        matches!(self.id.as_str(), "conn-sandbox-hr" | "conn-sandbox-sys")
            && self.method == ConnectMethod::Tns && self.database == "ORCL_SANDBOX"
    }
}

impl From<SavedConnection> for ConnectRequest {
    fn from(mut c: SavedConnection) -> Self {
        // ORCL1 is synthetic. It must never constrain a Direct login made
        // from the built-in sandbox form, even when More is collapsed.
        if c.is_builtin_sandbox() && c.instance_name == "ORCL1" {
            c.instance_name.clear();
        }
        Self {
            connection_id: Some(c.id), user: c.user, password: c.password,
            database: c.database, method: c.method, connect_as: c.connect_as,
            host: c.host, port: c.port, target_type: c.target_type,
            service_name: c.service_name, sid: c.sid, instance_name: c.instance_name,
            protocol: c.protocol, ldap_descriptor: c.ldap_descriptor,
            oracle_home: c.oracle_home, wallet_path: c.wallet_path, save_password: c.save_password,
            read_only: c.read_only, favorite: c.favorite, auto_connect: c.auto_connect,
            color: c.color, alias: c.alias,
        }
    }
}

impl ConnectRequest {
    pub fn direct_database(&self) -> String {
        let host = self.host.trim();
        let port = self.port;
        match self.target_type {
            DirectTargetType::ServiceName => format!("{host}:{port}/{}", self.service_name.trim()),
            DirectTargetType::Sid => format!("{host}:{port}:{}", self.sid.trim()),
        }
    }

    pub fn saved_record(&self) -> SavedConnection {
        let database = match self.method {
            ConnectMethod::Direct => self.direct_database(),
            ConnectMethod::Ldap => self.ldap_descriptor.trim().to_owned(),
            ConnectMethod::Sandbox => "ORCL_SANDBOX".into(),
            ConnectMethod::Tns => self.database.trim().to_owned(),
        };
        SavedConnection {
            id: self.connection_id.clone().unwrap_or_default(),
            user: self.user.trim().to_owned(), database, alias: self.alias.clone(),
            method: self.method, connect_as: self.connect_as, host: self.host.trim().to_owned(),
            port: self.port, target_type: self.target_type, service_name: self.service_name.trim().to_owned(),
            sid: self.sid.trim().to_owned(), instance_name: self.instance_name.clone(),
            protocol: self.protocol, ldap_descriptor: self.ldap_descriptor.trim().to_owned(),
            oracle_home: self.oracle_home.clone(), wallet_path: self.wallet_path.clone(),
            save_password: self.save_password, password: self.password.clone(), encrypted_password: None,
            favorite: self.favorite, auto_connect: self.auto_connect, read_only: self.read_only,
            color: self.color.clone(), last_connect: None, relative_position: 0, custom_notes: String::new(),
        }
    }
}

fn default_color() -> String {
    "#2b6cb0".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveSessionInfo {
    pub session_id: String,
    pub user: String,
    pub current_schema: String,
    pub database: String,
    pub alias: String,
    pub method: ConnectMethod,
    pub connect_as: ConnectAs,
    pub color: String,
    pub read_only: bool,
    pub secure: bool,
    pub is_sandbox: bool,
    pub server_version: String,
    pub instance_name: String,
    pub connected_at: String,
    pub uncommitted_changes: usize,
    pub auto_commit: bool,
    pub dbms_output_enabled: bool,
    pub auto_trace_enabled: bool,
    pub spool_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColumnMeta {
    pub name: String,
    pub data_type: String,
    pub nullable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryResult {
    pub columns: Vec<ColumnMeta>,
    pub rows: Vec<Vec<serde_json::Value>>,
    pub rows_affected: u64,
    pub elapsed_ms: u64,
    pub statement_type: String,
    pub message: String,
    pub dbms_output: Vec<String>,
    pub auto_trace: Vec<AutoTraceStat>,
    pub warnings: Vec<String>,
    pub editable_table: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptStatementResult {
    #[serde(default)]
    pub partial: bool,
    #[serde(default)]
    pub cancelled: bool,
    pub index: usize,
    pub sql: String,
    pub ok: bool,
    pub elapsed_ms: u64,
    pub message: String,
    pub rows_affected: u64,
    pub row_count: usize,
    pub columns: Vec<ColumnMeta>,
    pub rows: Vec<Vec<serde_json::Value>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptExecutionResult {
    #[serde(default,skip_serializing_if="std::collections::BTreeMap::is_empty")]
    pub environment: std::collections::BTreeMap<String,String>,
    pub statements: Vec<ScriptStatementResult>,
    pub script_output: String,
    pub dbms_output: Vec<String>,
    pub total_elapsed_ms: u64,
    pub error_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoTraceStat {
    pub name: String,
    pub value: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExplainPlanNode {
    pub id: i32,
    pub parent_id: Option<i32>,
    pub depth: usize,
    pub operation: String,
    pub options: String,
    pub object_owner: String,
    pub object_name: String,
    pub object_type: String,
    pub cost: i64,
    pub cardinality: i64,
    pub bytes: i64,
    pub cpu_cost: i64,
    pub io_cost: i64,
    pub access_predicates: String,
    pub filter_predicates: String,
    pub optimizer: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExplainPlanResult {
    pub sql: String,
    pub nodes: Vec<ExplainPlanNode>,
    pub dbms_xplan_text: String,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SchemaObjectSummary {
    pub owner: String,
    pub name: String,
    pub object_type: String,
    pub status: String,
    pub created: String,
    pub last_ddl: String,
    pub extra: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObjectDetailTab {
    pub tab_id: String,
    pub label: String,
    pub kind: String, // "grid" | "code" | "kv" | "text"
    pub columns: Vec<ColumnMeta>,
    pub rows: Vec<Vec<serde_json::Value>>,
    pub text: Option<String>,
    pub kv: Vec<(String, String)>,
}

impl ObjectDetailTab {
    pub(crate) fn set_script(&mut self, result: Result<String, String>) {
        let (kind, text) = match result {
            Ok(sql) => ("code", sql),
            Err(reason) => ("error", format!("Script · {reason}")),
        };
        self.kind = kind.into();
        self.text = Some(text);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObjectDetailResponse {
    pub owner: String,
    pub name: String,
    pub object_type: String,
    pub active_tab: String,
    pub tabs: Vec<ObjectDetailTab>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SqlRecallEntry {
    pub id: String,
    pub sql: String,
    pub name: Option<String>,
    pub connection_label: String,
    pub executed_at: String,
    pub elapsed_ms: u64,
    pub status: String,
    pub named: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodeSnippet {
    pub id: String,
    pub category: String,
    pub name: String,
    pub description: String,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpoolEntry {
    pub id: String,
    pub timestamp: String,
    pub session_label: String,
    pub sql: String,
    pub elapsed_ms: u64,
    pub status: String,
    pub rows_info: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodeAnalysisViolation {
    pub rule_id: u32,
    pub severity: String,
    pub category: String,
    pub line: usize,
    pub message: String,
    pub tip: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodeAnalysisReport {
    pub violations: Vec<CodeAnalysisViolation>,
    pub statements_count: usize,
    pub lines_of_code: usize,
    pub cyclomatic_complexity: usize,
    pub halstead_volume: f64,
    pub maintainability_index: f64,
    pub rating: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NavigatorNode {
    pub kind: String,
    pub name: String,
    pub line: usize,
    pub detail: String,
    pub children: Vec<NavigatorNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TnsEntry {
    pub alias: String,
    pub protocol: String,
    pub host: String,
    pub port: u16,
    pub service_name: String,
    pub sid: String,
    pub instance_name: String,
    pub raw_block: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TnsPingResult {
    pub target: String,
    pub host: String,
    pub port: u16,
    pub protocol: String,
    pub ok: bool,
    pub latency_ms: u64,
    pub message: String,
    pub raw_descriptor: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToadOptions {
    pub theme: String,
    pub font_family: String,
    pub font_size: u16,
    pub auto_commit: bool,
    pub fetch_limit: usize,
    pub null_display: String,
    pub show_row_numbers: bool,
    pub uppercase_keywords: bool,
    pub indent_spaces: usize,
    pub show_line_numbers: bool,
    pub highlight_current_line: bool,
    pub check_code_analysis_as_you_type: bool,
    pub schema_browser_style: String, // "dropdown" | "tabbed_multi" | "tabbed_single" | "treeview"
    pub default_editor_desktop: String, // "SQL" | "PLSQL"
    pub spool_sql_to_screen: bool,
    pub spool_sql_to_file: bool,
    pub spool_file_path: String,
    #[serde(default)]
    pub spool_rotate_mb:u32,
    #[serde(default)]
    pub spool_internal:bool,
    #[serde(default)]
    pub spool_bind_values:bool,
    #[serde(default)]
    pub spool_hide_elapsed:bool,
    #[serde(default)]
    pub spool_hide_rows:bool,
    pub confirm_before_commit: bool,
    pub save_passwords_default: bool,
    pub shortcuts: HashMap<String, String>,
}

impl Default for ToadOptions {
    fn default() -> Self {
        let mut shortcuts = HashMap::new();
        shortcuts.insert("execute_statement".into(), "F9".into());
        shortcuts.insert("execute_script".into(), "F5".into());
        shortcuts.insert("execute_snippet".into(), "Shift+F9".into());
        shortcuts.insert("explain_plan".into(), "Ctrl+E".into());
        shortcuts.insert("describe_object".into(), "F4".into());
        shortcuts.insert("sql_recall".into(), "F8".into());
        shortcuts.insert("format_code".into(), "Ctrl+Shift+F".into());
        shortcuts.insert("comment_block".into(), "Ctrl+B".into());
        shortcuts.insert("uncomment_block".into(), "Ctrl+Shift+B".into());
        shortcuts.insert("toggle_fullscreen".into(), "F2".into());
        shortcuts.insert("goto_line".into(), "Ctrl+G".into());
        shortcuts.insert("jump_search".into(), "Ctrl+J".into());
        shortcuts.insert("commit".into(), "F11".into());
        shortcuts.insert("rollback".into(), "F12".into());

        Self {
            theme: "classic".into(),
            font_family: "JetBrains Mono, Consolas, 'Courier New', monospace".into(),
            font_size: 13,
            auto_commit: false,
            fetch_limit: 500,
            null_display: "(null)".into(),
            show_row_numbers: true,
            uppercase_keywords: true,
            indent_spaces: 2,
            show_line_numbers: true,
            highlight_current_line: true,
            check_code_analysis_as_you_type: true,
            schema_browser_style: "dropdown".into(),
            default_editor_desktop: "SQL".into(),
            spool_rotate_mb:0,spool_internal:false,spool_bind_values:false,spool_hide_elapsed:false,spool_hide_rows:false,
            spool_sql_to_screen: true,
            spool_sql_to_file: false,
            spool_file_path: "~/.voad/spool.sql".into(),
            confirm_before_commit: false,
            save_passwords_default: true,
            shortcuts,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthCheckItem {
    pub id: String,
    pub category: String,
    pub name: String,
    pub severity: String, // "OK" | "WARNING" | "CRITICAL" | "INFO"
    pub observed: String,
    pub threshold: String,
    pub recommendation: String,
    pub checked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthCheckRun {
    pub run_id: String,
    pub timestamp: String,
    pub database: String,
    pub items: Vec<HealthCheckItem>,
    pub summary_ok: usize,
    pub summary_warn: usize,
    pub summary_crit: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SchemaDiffItem {
    pub object_type: String,
    pub object_name: String,
    pub diff_kind: String, // "SOURCE_ONLY" | "TARGET_ONLY" | "MODIFIED" | "IDENTICAL"
    pub detail: String,
    pub sync_sql: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SchemaCompareResult {
    pub source_schema: String,
    pub target_schema: String,
    pub summary: HashMap<String, usize>,
    pub items: Vec<SchemaDiffItem>,
    pub sync_script: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DataCompareResult {
    pub source_table: String,
    pub target_table: String,
    pub source_count: usize,
    pub target_count: usize,
    pub matches_count: usize,
    pub source_only: Vec<serde_json::Value>,
    pub target_only: Vec<serde_json::Value>,
    pub differences: Vec<serde_json::Value>,
    pub sync_script: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceLayout {
    pub id: String,
    pub name: String,
    pub windows: Vec<serde_json::Value>,
    pub updated_at: String,
}
