use super::*;
use crate::db::session_browser as db;
use db::{
    Condition, Operator, Preset, SavedFilter, SessionAction, SessionKey, SnapshotRequest,
    SqlInspection, TraceStats,
};
use eframe::egui::{Align, Id, Key};
use egui_extras::Column;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

mod layout;
mod long_ops;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Preferences {
    vertical: bool,
    details_left: bool,
    split: [f32;2],
    cursor_split: f32,
    wait_split: f32,
    #[serde(default="initial_splits")]
    internal_splits:[f32;3],
    detail_labels: BTreeMap<String,String>,
    group: String,
    hidden_columns: BTreeSet<String>,
    enabled_columns: BTreeSet<String>,
    detail_order: Vec<String>,
    hidden_details: BTreeSet<String>,
    auto_refresh: bool,
    seconds: u64,
    fetch_details: bool,
    format_sql: bool,
    exclude_background: bool,
    exclude_workers: bool,
    exclude_toad: bool,
    filters: Vec<SavedFilter>,
}
// Only layout data travels with a workspace, never predicates, auto-refresh or SQL.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub(super) struct SavedLayout {
    vertical: bool,
    details_left: bool,
    split: [f32;2],
    cursor_split: f32,
    wait_split: f32,
    #[serde(default="initial_splits")]
    internal_splits:[f32;3],
    detail_labels: BTreeMap<String,String>,
    detail_order: Vec<String>,
    hidden_details: BTreeSet<String>,
}
fn initial_splits()->[f32;3]{[0.5;3]}
impl State {
    pub(super) fn save_layout(&self) -> SavedLayout {
        let p=&self.prefs;
        SavedLayout {vertical:p.vertical,details_left:p.details_left,split:p.split,
            cursor_split:p.cursor_split,wait_split:p.wait_split,internal_splits:p.internal_splits,detail_labels:p.detail_labels.clone(),
            detail_order:p.detail_order.clone(),hidden_details:p.hidden_details.clone()}
    }

    pub(super) fn restore_layout(&mut self, layout:SavedLayout) {
        let p=&mut self.prefs;
        p.vertical=layout.vertical;
        p.details_left=layout.details_left;
        let clamp=|n:f32| n.clamp(0.05,0.95);
        p.split=layout.split.map(clamp);
        p.cursor_split=clamp(layout.cursor_split);
        p.wait_split=clamp(layout.wait_split);
        p.internal_splits=layout.internal_splits.map(clamp);
        let mut tabs=p.clone();
        tabs.detail_labels=layout.detail_labels;
        tabs.detail_order=layout.detail_order;
        tabs.hidden_details=layout.hidden_details;
        self.apply_tabs(tabs);
    }
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            vertical: false,
            details_left: false,
            split: [0.5;2],
            cursor_split: 0.5,
            wait_split: 0.5,
            internal_splits:initial_splits(),
            detail_labels: BTreeMap::new(),
            group: "PROGRAM".into(),
            hidden_columns: BTreeSet::new(),
            enabled_columns: [
                "SID",
                "USERNAME",
                "STATUS",
                "OSUSER",
                "MACHINE",
                "SERVER",
                "MODULE",
                "ACTION",
                "LOGON_TIME",
                "LAST_CALL_CALC",
                "SQL_ID",
                "CON_ID",
                "INST_ID",
            ]
            .map(str::to_owned)
            .into_iter()
            .collect(),
            detail_order: SESSION_DETAIL_TABS
                .iter()
                .map(|(id, _)| (*id).into())
                .collect(),
            hidden_details: BTreeSet::new(),
            auto_refresh: true,
            seconds: 120,
            fetch_details: true,
            format_sql: true,
            exclude_background: true,
            exclude_workers: false,
            exclude_toad: false,
            filters: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Refresh {
    None,
    Snapshot,
    Details,
}

type DetailResult = Vec<(SessionKey, Result<Value, String>)>;

pub(super) enum Message {
    Snapshot(u64, Result<Value, String>),
    Details(u64, String, DetailResult),
    Sql(u64, SessionKey, Result<SqlInspection, String>),
    Estimate(u64, Result<String, String>),
    Batch(Vec<(SessionKey, Result<String, String>)>),
    Probe(u64, Result<Value, String>),
}

#[derive(Clone, Copy, Eq, PartialEq, Default)]
enum WaitSummary {
    #[default]
    Recent,
    BySession,
    ByWait,
}
#[derive(Clone, Copy, Eq, PartialEq, Default)]
enum TimeUnit {
    Seconds,
    #[default]
    Hundredths,
    Milliseconds,
}
impl TimeUnit {
    fn label(self) -> &'static str {
        match self {
            Self::Seconds => "Seconds",
            Self::Hundredths => "Hundredths",
            Self::Milliseconds => "Milliseconds",
        }
    }
    fn convert(self, micros: f64) -> f64 {
        match self {
            Self::Seconds => micros / 1_000_000.,
            Self::Hundredths => micros / 10_000.,
            Self::Milliseconds => micros / 1_000.,
        }
    }
}
#[derive(Clone, Copy, Eq, PartialEq, Default)]
enum LockFilter {
    #[default]
    All,
    Blocking,
    Blocked,
}
impl LockFilter {
    fn label(self) -> &'static str {
        match self {
            Self::All => "Show All",
            Self::Blocking => "Blocking Only",
            Self::Blocked => "Blocked Only",
        }
    }
    fn matches(self, block: i64, request: i64) -> bool {
        match self {
            Self::All => true,
            Self::Blocking => block > 0,
            Self::Blocked => request > 0,
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq, Default)]
enum SqlTab {
    #[default]
    Statement,
    Plan,
    Information,
}

#[derive(Clone)]
struct PendingAction {
    action: SessionAction,
    targets: Vec<(SessionKey, Option<String>)>,
}
pub(super) struct State {
    prefs: Preferences,
    saved_prefs: String,
    pub(super) snapshot: Option<Value>,
    session_table: Option<Arc<(Vec<String>, db::Rows)>>,
    snapshot_id: u64,
    details_id: u64,
    sql_id: u64,
    probe_id: u64,
    snapshot_request: Option<SnapshotRequest>,
    long_ops_due: Option<Instant>,
    detail_running: bool,
    action_running: bool,
    refresh_at: Option<Instant>,
    snapshot_stale: bool,
    refresh_error: Option<String>,
    last_refresh: Option<String>,
    top: String,
    detail: String,
    selection: BTreeSet<SessionKey>,
    details: DetailResult,
    rac: bool,
    quick: String,
    quick_due: Option<Instant>,
    navigation_target: Option<SessionKey>,
    quick_field: String,
    preset: Preset,
    custom: Option<usize>,
    filter_editor: Option<SavedFilter>,
    filter_edit_index: Option<usize>,
    filter_window: bool,
    filter_probe: Option<Result<Value, String>>,
    filter_lookup: Option<String>,
    show_columns: bool,
    show_details: bool,
    detail_draft: Option<Preferences>,
    detail_row: String,
    collapsed: BTreeSet<String>,
    multi: bool,
    include_statistics: bool,
    stats_class: String,
    show_system: bool,
    show_detail_system: bool,
    lock_filter: LockFilter,
    focused_lock: [Option<SessionKey>;2],
    lower_pane:[bool;3],
    blocked_view: bool,
    wait_mode: WaitSummary,
    wait_unit: TimeUnit,
    exclude_idle: bool,
    wait_filter: Option<String>,
    wait_session: Option<SessionKey>,
    wait_window: db::WaitWindow,
    advice: Option<String>,
    cursor: Option<String>,
    cursor_session: Option<SessionKey>,
    cursor_full_grid: bool,
    cursor_sql: bool,
    total_waits: bool,
    sql_session: Option<SessionKey>,
    sql_running: bool,
    sql: Option<Result<SqlInspection, String>>,
    formatted_statement: Option<String>,
    formatted_options: Option<sql_engine::FormatterOptions>,
    sql_tab: SqlTab,
    estimated_plan: Option<Result<String, String>>,
    pending: Option<PendingAction>,
    action_results: Vec<(SessionKey, Result<String, String>)>,
    export: Option<(String, String)>,
    print_preview: Option<super::grid_analysis::PrintPreview>,
    tuning: Option<(String, Option<Result<String, String>>)>,
    confirm_tuning: Option<String>,
}
impl State {
    pub(super) fn receive_tuning(&mut self, sql_id: String, result: Result<String, String>) {
        if let Some((current, pending)) = &mut self.tuning && *current == sql_id {
            *pending = Some(result);
        }
    }
}

impl Default for State {
    fn default() -> Self {
        Self {
            prefs: Preferences::default(),
            saved_prefs: String::new(),
            snapshot: None,
            session_table: None,
            snapshot_id: 0,
            details_id: 0,
            sql_id: 0,
            probe_id: 0,
            snapshot_request: None,
            long_ops_due: None,
            detail_running: false,
            action_running: false,
            refresh_at: None,
            snapshot_stale: true,
            refresh_error: None,
            last_refresh: None,
            top: "sessions".into(),
            detail: "session_kv".into(),
            selection: BTreeSet::new(),
            details: vec![],
            rac: false,
            quick: String::new(),
            quick_due: None,
            navigation_target: None,
            quick_field: String::new(),
            preset: Preset::All,
            custom: None,
            filter_editor: None,
            filter_edit_index: None,
            filter_window: false,
            filter_probe: None,
            filter_lookup: None,
            show_columns: false,
            show_details: false,
            detail_draft: None,
            detail_row: String::new(),
            collapsed: BTreeSet::new(),
            multi: true,
            include_statistics: false,
            stats_class: String::new(),
            show_system: false,
            show_detail_system: false,
            lock_filter: LockFilter::default(),
            focused_lock: [None;2],
            lower_pane:[false;3],
            blocked_view: true,
            wait_mode: WaitSummary::default(),
            wait_unit: TimeUnit::default(),
            exclude_idle: false,
            wait_filter: None,
            wait_session: None,
            wait_window: db::WaitWindow::default(),
            advice: None,
            cursor: None,
            cursor_session: None,
            cursor_full_grid: false,
            cursor_sql: false,
            total_waits: false,
            sql: None,
            sql_session: None,
            sql_running: false,
            formatted_statement: None,
            formatted_options: None,
            sql_tab: SqlTab::default(),
            estimated_plan: None,
            pending: None,
            action_results: vec![],
            export: None,
            print_preview: None,
            tuning: None,
            confirm_tuning: None,
        }
    }
}

impl State {
    fn request(&self) -> SnapshotRequest {
        SnapshotRequest {
            rac: self.rac,
            top: self.top.clone(),
            preset: self.preset,
            quick: self.quick.clone(),
            quick_field: self.quick_field.clone(),
            exclude_background: self.prefs.exclude_background,
            exclude_workers: self.prefs.exclude_workers,
            exclude_toad_background: self.prefs.exclude_toad,
            custom: self
                .custom
                .and_then(|index| self.prefs.filters.get(index).cloned()),
            navigation_target: self.navigation_target,
        }
    }

    fn valid_selection(&self, key: SessionKey) -> bool {
        self.session_table.as_deref().is_some_and(|(cols, rows)| {
            rows.iter()
                .any(|row| SessionKey::read(cols, row) == Some(key))
        })
    }

    fn long_ops_wait(&self, now: Instant) -> Option<Duration> {
        if self.top != "sessions" || self.detail != "long_ops" || !self.prefs.auto_refresh
            || !self.prefs.fetch_details || self.detail_running || self.snapshot_request.is_some()
            || self.snapshot_stale || self.selection.len() != 1
        {
            return None;
        }
        self.long_ops_due.map(|due| due.saturating_duration_since(now))
    }

    fn reset_details(&mut self) {
        self.details_id += 1;
        self.detail_running = false;
        self.long_ops_due = None;
        self.details.clear();
        self.cursor_sql = false;
        self.cursor = None;
        self.cursor_session = None;
        self.clear_sql();
    }

    fn clear_sql(&mut self) {
        self.sql_id += 1;
        self.sql_session = None;
        self.sql = None;
        self.sql_running = false;
        self.formatted_statement = None;
        self.estimated_plan = None;
    }

    fn select(&mut self, keys: impl IntoIterator<Item = SessionKey>, additive: bool) {
        self.focused_lock[1]=None;
        if !additive {
            self.selection.clear();
        }
        let keys: Vec<_> = keys.into_iter().collect();
        let remove = additive && keys.iter().all(|key| self.selection.contains(key));
        for key in keys {
            if remove {
                self.selection.remove(&key);
            } else {
                self.selection.insert(key);
            }
        }
        self.reset_details();
        self.sql_tab = SqlTab::Statement;
    }

    pub(super) fn cancel_read(&mut self) {
        // Let Oracle finish the in-flight read. Ignore its result so the
        // shared socket stays synchronized for the next command.
        self.snapshot_id += 1;
        self.snapshot_request = None;
        self.reset_details();
        self.refresh_at = Some(Instant::now() + Duration::from_secs(self.prefs.seconds));
    }

    pub(super) fn receive(&mut self, message: Message, status: &mut String) -> Refresh {
        match message {
            Message::Snapshot(id, result) if id == self.snapshot_id => {
                self.snapshot_request = None;
                self.refresh_error = None;
                match result {
                    Ok(value) => {
                        if let Some(system) = value
                            .get("wait_system")
                            .or_else(|| value.get("wait_events"))
                        {
                            self.wait_window.record(Instant::now(), system);
                        }
                        self.session_table = db::read_table(&value["sessions"]).map(Arc::new);
                        let keys = self.session_table.as_deref()
                            .map(|(cols, rows)| {
                                rows.iter()
                                    .filter_map(|row| SessionKey::read(cols, row))
                                    .collect::<BTreeSet<_>>()
                            })
                            .unwrap_or_default();
                        let selected = self.selection.len();
                        self.selection.retain(|key| keys.contains(key));
                        if selected != self.selection.len() {
                            self.reset_details();
                        }
                        self.last_refresh =
                            Some(chrono::Local::now().format("%H:%M:%S").to_string());
                        self.snapshot = Some(value);
                        self.snapshot_stale = false;
                        *status = format!("Session Browser refreshed · {} session(s)", keys.len());
                        if self.prefs.fetch_details {
                            return Refresh::Details;
                        }
                    }
                    Err(error) => {
                        self.snapshot_stale = true;
                        self.pending = None;
                        self.refresh_error = Some(error.clone());
                        *status = format!("Session Browser: {error}");
                    }
                }
            }
            Message::Details(id, section, result)
                if id == self.details_id && section == self.detail && self.prefs.fetch_details =>
            {
                self.detail_running = false;
                // Never keep a previous inspection actionable after its exact
                // cursor disappeared, even if another session has the same SQL.
                if section == "open_cursors"
                    && let (Some(key), Some(id)) = (self.cursor_session, self.cursor.as_deref())
                    && !result.iter().any(|(session, data)| {
                        *session == key && data.as_ref().is_ok_and(|value| {
                            cursor_present(&value["open_cursors"], id)
                        })
                    })
                {
                    self.cursor = None;
                    self.cursor_session = None;
                    self.cursor_sql = false;
                    self.clear_sql();
                }
                if section == "long_ops" {
                    self.long_ops_due = result.iter().any(|(_, item)| {
                        item.as_ref().is_ok_and(|v| v["long_ops"]["rows"].is_array())
                    }).then(|| Instant::now() + Duration::from_secs(self.prefs.seconds.clamp(1, 3)));
                }
                self.details = result;
            }
            Message::Sql(id, key, result) if id == self.sql_id && self.prefs.fetch_details
                && self.selection.contains(&key) && self.sql_session == Some(key) => {
                self.formatted_statement = None;
                self.sql_running=false;
                self.sql = Some(result)
            }
            Message::Estimate(id, result) if id == self.sql_id && self.prefs.fetch_details => {
                self.estimated_plan = Some(result)
            }
            Message::Batch(result) => {
                self.action_running = false;
                let successes = result.iter().filter(|(_, r)| r.is_ok()).count();
                *status = format!(
                    "Session action: {successes} succeeded, {} failed",
                    result.len() - successes
                );
                self.action_results = result;
                return Refresh::Snapshot;
            }
            Message::Probe(id, result) if id == self.probe_id => self.filter_probe = Some(result),
            _ => {}
        }
        Refresh::None
    }

    fn action_targets(&self, action: SessionAction) -> Vec<(SessionKey, Option<String>)> {
        if self.snapshot_stale || self.snapshot_request.is_some() || self.action_running {
            return vec![];
        }
        let Some(data) = &self.snapshot else {
            return vec![];
        };
        let Some((cols, rows)) = self.session_table.as_deref() else {
            return vec![];
        };
        rows.iter()
            .filter_map(|row| {
                let key = SessionKey::read(cols, row)?;
                if !self.selection.contains(&key) {
                    return None;
                }
                if db::cell(cols, row, "QC_SID").is_some_and(|v| !v.is_null())
                    || db::cell(cols, row, "TYPE").is_some_and(|v| v == "BACKGROUND")
                {
                    return None;
                }
                let monitor = Some(key.sid) == data["monitor_sid"].as_i64()
                    && Some(key.instance) == data["local_instance"].as_i64();
                if monitor
                    && matches!(
                        action,
                        SessionAction::Kill
                            | SessionAction::Disconnect { .. }
                            | SessionAction::CancelSql
                    )
                {
                    return None;
                }
                let sql_id = db::cell(cols, row, "SQL_ID")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                if action == SessionAction::CancelSql && sql_id.is_none() {
                    return None;
                }
                Some((key, sql_id))
            })
            .collect()
    }
}

impl VoadApp {
    pub(super) fn load_session_browser_settings(&mut self) {
        let connection = self.store.conn.lock().unwrap();
        let raw = connection.query_row(
            "SELECT value FROM kv_settings WHERE key='session_browser'",
            [],
            |row| row.get::<_, String>(0),
        );
        if let Ok(raw) = raw
            && let Ok(mut prefs) = serde_json::from_str::<Preferences>(&raw)
        {
            prefs.normalize();
            let state=&mut self.workspace.session_browser;
            if prefs.hidden_details.contains(&state.detail) {
                state.detail=prefs.detail_order.iter().find(|id|!prefs.hidden_details.contains(*id)).unwrap().clone();
            }
            state.prefs=prefs;
            self.workspace.session_browser.saved_prefs = raw;
        }
    }

    fn save_session_browser_settings(&mut self) {
        let state = &mut self.workspace.session_browser;
        let Ok(encoded) = serde_json::to_string(&state.prefs) else {
            return;
        };
        if encoded == state.saved_prefs {
            return;
        }
        let result = self.store.conn.lock().unwrap().execute(
            "INSERT INTO kv_settings(key,value) VALUES ('session_browser',?1)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [&encoded],
        );
        if result.is_ok() {
            state.saved_prefs = encoded;
        } else {
            tracing::warn!("Could not persist Session Browser preferences");
        }
    }

    pub(super) fn load_sessions(&mut self, ctx: &egui::Context) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        let state = &mut self.workspace.session_browser;
        let request = state.request();
        state.quick_due = None;
        // Repeated F5 should not queue identical reads behind a slow Oracle call.
        // A different page, filter, RAC mode or navigation target still supersedes it.
        if state.snapshot_request.as_ref() == Some(&request) {
            return;
        }
        state.snapshot_id += 1;
        state.snapshot_request = Some(request.clone());
        let seconds = if state.top == "waits" && state.wait_mode == WaitSummary::Recent {
            state.prefs.seconds.clamp(1, 10)
        } else {
            state.prefs.seconds.max(1)
        };
        state.refresh_at = Some(Instant::now() + Duration::from_secs(seconds));
        let request_id = state.snapshot_id;
        let (manager, tx, ctx) = (self.sessions.clone(), self.tx.clone(), ctx.clone());
        self.rt.spawn(async move {
            let start=Instant::now();
            let result=match manager.get(&sid).await {Ok(live)=>live.backend.browser_snapshot(&request).await,Err(error)=>Err(error)};
            let count=result.as_ref().ok().and_then(|data|data["sessions"]["rows"].as_array()).map_or(0,Vec::len);
            let failed_views = result.as_ref().ok().and_then(Value::as_object).into_iter()
                .flatten().filter(|(_,view)| view.get("error").is_some()).map(|(name,_)|name.as_str()).collect::<Vec<_>>();
            tracing::info!(target:"voad::session_browser",tab=%request.top,elapsed_ms=start.elapsed().as_millis() as u64,rows=count,ok=result.is_ok(),?failed_views,"snapshot");
            let _=tx.send(AsyncMsg::Workspace(sid,WorkspaceMsg::SessionBrowser(Message::Snapshot(request_id,result.map_err(|error|error.to_string())))));
            ctx.request_repaint();
        });
    }

    pub(super) fn load_session_detail(&mut self, ctx: &egui::Context) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        let state = &mut self.workspace.session_browser;
        if !state.prefs.fetch_details || state.selection.is_empty() {
            return;
        }
        if state.detail == "current_statement" {
            if state.selection.len() == 1 {
                self.inspect_session_sql(ctx, None);
            }
            return;
        }
        state.details_id += 1;
        let generation = state.details_id;
        let (section, rac, with_stats) =
            (state.detail.clone(), state.rac, state.include_statistics);
        let full_cursor_grid = state.cursor_full_grid;
        let keys: Vec<_> = state
            .selection
            .iter()
            .filter(|&&key| state.valid_selection(key))
            .copied()
            .collect();
        if keys.is_empty() {
            return;
        }
        state.detail_running = true;
        let (manager, tx, ctx) = (self.sessions.clone(), self.tx.clone(), ctx.clone());
        self.rt.spawn(async move {
            let start=Instant::now();
            let mut result=Vec::with_capacity(keys.len());
            let live=manager.get(&sid).await;
            for key in keys {
                let data=match &live {
                    Ok(live)=>{
                        let detail_query = if section=="open_cursors" && full_cursor_grid { "open_cursors_full" } else { &section };
                        let mut result=live.backend.browser_details(key,rac,detail_query).await;
                        if detail_query=="open_cursors_full" && let Ok(value)=&mut result {
                            value["open_cursors"]=value["open_cursors_full"].take();
                        }
                        if with_stats && section=="session_kv" && let Ok(value)=&mut result {
                            match live.backend.browser_details(key,rac,"statistics").await {
                                Ok(stats)=>value["statistics"]=stats["statistics"].clone(),
                                Err(error)=>value["statistics"]=json!({"error":error.to_string()}),
                            }
                        }
                        result.map_err(|error|error.to_string())
                    }
                    Err(error)=>Err(error.to_string()),
                };
                result.push((key,data));
            }
            tracing::info!(target:"voad::session_browser",tab=%section,elapsed_ms=start.elapsed().as_millis() as u64,
                sessions=result.len(),failed=result.iter().filter(|(_,r)|r.is_err()).count(),"details");
            let _=tx.send(AsyncMsg::Workspace(sid,WorkspaceMsg::SessionBrowser(Message::Details(generation,section,result))));
            ctx.request_repaint();
        });
    }

    fn inspect_session_sql(&mut self, ctx: &egui::Context, cursor: Option<(SessionKey, String)>) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        let state = &mut self.workspace.session_browser;
        let Some(key) = cursor
            .as_ref()
            .map(|(key, _)| *key)
            .or_else(|| state.selection.first().copied())
        else {
            return;
        };
        if !state.valid_selection(key) {
            return;
        }
        // Selection and detail changes already clear the previous inspection.
        // Keep the last successful text in place only while refreshing that same target.
        let cursor_id = cursor.as_ref().map(|(_, id)| id.clone());
        let cursor_session = cursor.as_ref().map(|(key, _)| *key);
        if state.sql_session != Some(key) || state.cursor != cursor_id || state.cursor_session != cursor_session
            || !matches!(&state.sql, Some(Ok(data)) if !data.text.is_empty()) {
            state.clear_sql();
        } else {
            state.sql_id += 1;
            state.estimated_plan = None;
        }
        state.sql_session = Some(key);
        state.cursor = cursor_id;
        state.cursor_session = cursor_session;
        state.sql_running = true;
        let generation = state.sql_id;
        let rac = state.rac;
        let (manager, tx, ctx) = (self.sessions.clone(), self.tx.clone(), ctx.clone());
        self.rt.spawn(async move {
            let result=match manager.get(&sid).await {
                Ok(live)=>live.backend.browser_sql(key,rac,cursor.as_ref().map(|(_,id)|id.as_str())).await,
                Err(error)=>Err(error),
            };
            tracing::info!(target:"voad::session_browser",has_cursor=cursor.is_some(),ok=result.is_ok(),"SQL inspection");
            let _=tx.send(AsyncMsg::Workspace(sid,WorkspaceMsg::SessionBrowser(Message::Sql(generation,key,result.map_err(|error|error.to_string())))));
            ctx.request_repaint();
        });
    }

    fn estimate_session_sql(&mut self, ctx: &egui::Context, text: String) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        let generation = self.workspace.session_browser.sql_id;
        let (manager, tx, ctx) = (self.sessions.clone(), self.tx.clone(), ctx.clone());
        self.rt.spawn(async move {
            let result = match manager.get(&sid).await {
                Ok(live) => live
                    .backend
                    .explain_plan(&text)
                    .await
                    .map(|plan| plan.dbms_xplan_text),
                Err(error) => Err(error),
            };
            let _ = tx.send(AsyncMsg::Workspace(
                sid,
                WorkspaceMsg::SessionBrowser(Message::Estimate(
                    generation,
                    result.map_err(|error| error.to_string()),
                )),
            ));
            ctx.request_repaint();
        });
    }

    fn execute_session_batch(&mut self, ctx: &egui::Context, pending: PendingAction) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        let state = &mut self.workspace.session_browser;
        let current = state.action_targets(pending.action);
        if pending.targets.is_empty()
            || !pending
                .targets
                .iter()
                .all(|target| current.contains(target))
        {
            self.workspace.status_text =
                "Session selection changed. Refresh and confirm the action again.".into();
            return;
        }
        state.action_running = true;
        state.action_results.clear();
        let rac = state.rac;
        let (manager, tx, ctx) = (self.sessions.clone(), self.tx.clone(), ctx.clone());
        self.rt.spawn(async move {
            let action=pending.action;
            let live=manager.get(&sid).await;
            let mut result=Vec::new();
            for (key,sql) in pending.targets {
                let res=match &live {
                    Ok(live)=>live.backend.browser_action(key,rac,action,sql.as_deref()).await.map_err(|e|e.to_string()),
                    Err(e)=>Err(e.to_string()),
                };
                tracing::info!(target:"voad::session_browser",action=action.label(),instance=key.instance,sid=key.sid,serial=key.serial,ok=res.is_ok(),"session action");
                result.push((key,res));
            }
            let _=tx.send(AsyncMsg::Workspace(sid,WorkspaceMsg::SessionBrowser(Message::Batch(result))));
            ctx.request_repaint();
        });
    }

    fn preview_session_filter(&mut self, ctx: &egui::Context, filter: Option<SavedFilter>) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        let state = &mut self.workspace.session_browser;
        state.probe_id += 1;
        state.filter_probe = None;
        let generation = state.probe_id;
        let mut options = state.request();
        options.top = "sessions".into();
        options.preset = Preset::All;
        options.quick.clear();
        options.custom = filter;
        if let Some(lookup) = &state.filter_lookup {
            options.quick_field = lookup.clone();
            // A non-empty probe requests the optional I/O or process joins when necessary.
        }
        let (manager, tx, ctx) = (self.sessions.clone(), self.tx.clone(), ctx.clone());
        self.rt.spawn(async move {
            let result = match manager.get(&sid).await {
                Ok(live) => live.backend.browser_snapshot(&options).await,
                Err(error) => Err(error),
            };
            let _ = tx.send(AsyncMsg::Workspace(
                sid,
                WorkspaceMsg::SessionBrowser(Message::Probe(
                    generation,
                    result.map_err(|error| error.to_string()),
                )),
            ));
            ctx.request_repaint();
        });
    }

    fn session_pages(ui: &mut egui::Ui, state: &mut State, refresh: &mut bool) {
        ui.spacing_mut().item_spacing.x = 2.;
        let before = state.top.clone();
        theme::object_tabs(ui, SESSION_TOP_TABS, &mut state.top);
        *refresh |= before != state.top;
    }

    pub(super) fn render_session_browser(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let mut refresh = !self.workspace.session_browser.show_details && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, Key::F5));
        let details = !self.workspace.session_browser.show_details && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, Key::F6));
        let mut change_fetch = false;
        let short = ui.available_height() < 390.;
        let connection = self
            .active_session()
            .map(|session| format!("{}@{}", session.user, session.database));
        ui.horizontal_wrapped(|ui| {
            ui.menu_button(voad_icons::img(ui, voad_icons::ED_CONNECTION, 16.0), |ui| {
                let sessions: Vec<_> = self
                    .active_sessions
                    .iter()
                    .map(|s| {
                        (
                            s.session_id.clone(),
                            s.current_schema.clone(),
                            format!("{}@{}", s.user, s.database),
                        )
                    })
                    .collect();
                for (id, schema, label) in sessions {
                    if ui
                        .selectable_label(self.active_session_id.as_ref() == Some(&id), label)
                        .clicked()
                    {
                        self.select_connection(Some(id), &schema);
                        self.workspace.open_tool(ActiveView::SessionBrowser);
                        refresh = true;
                        ui.close();
                    }
                }
            })
            .response
            .on_hover_text(connection.as_deref().unwrap_or("Select connection"));
            if voad_icons::icon_btn(ui, voad_icons::REFRESH, "Refresh (F5)").clicked() {
                refresh = true;
            }
            let state = &mut self.workspace.session_browser;
            if ui
                .add_enabled(
                    state.snapshot_request.is_some() || state.detail_running || state.sql_running,
                    egui::Button::image(voad_icons::img(ui, voad_icons::SESSION_CANCEL, 16.0)),
                )
                .on_hover_text("Cancel refresh")
                .clicked()
            {
                state.cancel_read();
                self.workspace.status_text =
                    "Refresh stopped. In-flight reads may still finish.".into();
            }
            ui.separator();
            if state.top == "sessions" {
                if voad_icons::icon_btn(ui, voad_icons::SESSION_LAYOUT, "Flip form layout").clicked() {
                    state.prefs.vertical = !state.prefs.vertical;
                }
                state.prefs.dock_menu(ui);
            }
            let options = |ui: &mut egui::Ui| {
                ui.checkbox(&mut state.prefs.auto_refresh, "Auto Refresh")
                    .on_hover_text("Long Ops refreshes every 1–3 seconds for a single selected session.");
                ui.add(
                    egui::DragValue::new(&mut state.prefs.seconds)
                        .range(1..=3600)
                        .suffix(" s"),
                )
                .on_hover_text("Refresh interval");
                change_fetch = ui
                    .checkbox(&mut state.prefs.fetch_details, "Fetch details")
                    .changed();
                if ui.checkbox(&mut state.rac, "Use RAC views").changed() {
                    state.select([], false);
                    state.wait_window = db::WaitWindow::default();
                    refresh = true;
                }
            };
            if short {
                ui.menu_button("Options", options);
            } else {
                ui.horizontal_wrapped(options);
            }
            if short {
                ui.separator();
                Self::session_pages(ui, state, &mut refresh);
            }
        });
        if change_fetch {
            self.workspace.session_browser.reset_details();
        }
        let state = &mut self.workspace.session_browser;
        if !short {
            ui.horizontal_wrapped(|ui| Self::session_pages(ui, state, &mut refresh));
        }
        ui.separator();
        let recent = state.top == "waits" && state.wait_mode == WaitSummary::Recent;
        if (state.prefs.auto_refresh || recent)
            && state.snapshot_request.is_none()
            && self.active_session_id.is_some()
        {
            let wait = state.refresh_at.map_or(Duration::ZERO, |due| {
                due.saturating_duration_since(Instant::now())
            });
            if wait.is_zero() {
                refresh = true;
            } else {
                ctx.request_repaint_after(wait);
            }
        }
        if refresh {
            self.load_sessions(ctx);
        }
        let reading_detail = self.workspace.session_browser.detail_running
            || self.workspace.session_browser.sql_running;
        // Keep just the visible Long Ops panel fresh between full snapshots.
        let state = &self.workspace.session_browser;
        let poll_ops = state.long_ops_wait(Instant::now()).is_some_and(|delay| {
            if !delay.is_zero() { ctx.request_repaint_after(delay); }
            delay.is_zero()
        });
        if (details && !reading_detail) || change_fetch || poll_ops {
            self.load_session_detail(ctx);
        }
        let top = self.workspace.session_browser.top.clone();
        if top == "sessions" {
            self.session_split(ctx, ui);
        } else {
            match top.as_str() {
                "locks" => self.render_lock_view(ctx, ui, false),
                "rbs_usage" => self.render_rbs(ctx, ui),
                "waits" => self.render_waits_view(ctx, ui),
                _ => {}
            }
        }
        self.render_session_browser_dialogs(ctx);
        self.render_session_tuning(ctx);
        super::grid_analysis::PrintPreview::show(
            ctx,
            egui::Id::unique(("session-print", self.active_session_id.clone())),
            &mut self.workspace.session_browser.print_preview,
        );
        if !ctx.input(|i| i.pointer.any_down()) {
            self.save_session_browser_settings();
        }
    }

    fn render_sessions(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let read_only = self
            .active_session()
            .is_none_or(|session| session.read_only);
        let mut change_filter = false;
        let mut refresh_detail = false;
        let state = &mut self.workspace.session_browser;
        let low = ui.available_height() < 198.;
        let compact = ui.available_width() < 590. || ui.available_height() < 290.;
        let table = state.session_table.clone();
        let visible: Vec<usize> = table
            .as_deref()
            .map(|(cols, _)| {
                cols.iter()
                    .enumerate()
                    .filter_map(|(i, col)| {
                        (state.prefs.enabled_columns.contains(col)
                            && !state.prefs.hidden_columns.contains(col))
                        .then_some(i)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let controls = |ui: &mut egui::Ui| {
            let actions = |ui: &mut egui::Ui| {
                let trace = SessionAction::TraceOn {
                    waits: true,
                    binds: false,
                    plan_stats: TraceStats::First,
                };
                for (icon, action) in [
                    (
                        voad_icons::MAIN_DISCONNECT,
                        SessionAction::Disconnect { immediate: true },
                    ),
                    (voad_icons::SESSION_KILL, SessionAction::Kill),
                    (voad_icons::SESSION_CANCEL_SQL, SessionAction::CancelSql),
                    (voad_icons::SESSION_TRACE_ON, trace),
                    (voad_icons::SESSION_TRACE_OFF, SessionAction::TraceOff),
                ] {
                    let targets = state.action_targets(action);
                    if ui
                        .add_enabled(
                            !read_only && !targets.is_empty(),
                            egui::Button::image(voad_icons::img(ui, icon, 16.0)),
                        )
                        .on_hover_text(action.label())
                        .clicked()
                    {
                        state.pending = Some(PendingAction { action, targets });
                    }
                }
                ui.separator();
                if voad_icons::icon_btn(ui, voad_icons::SESSION_FILTER, "Session Browser Filters")
                    .clicked()
                {
                    state.filter_window = true;
                }
                ui.menu_button(voad_icons::img(ui, voad_icons::SESSION_GROUP, 16.0), |ui| {
                    for &(field, label) in db::GROUP_FIELDS {
                        if ui
                            .selectable_value(&mut state.prefs.group, field.into(), label)
                            .clicked()
                        {
                            state.collapsed.clear();
                            ui.close();
                        }
                    }
                    if ui.button("Expand All").clicked() {
                        state.collapsed.clear();
                        ui.close();
                    }
                    if ui.button("Collapse All").clicked() {
                        if let Some((cols, rows)) = table.as_deref() {
                            state.collapsed = rows
                                .iter()
                                .map(|row| group_value(cols, row, &state.prefs.group))
                                .collect();
                        }
                        ui.close();
                    }
                })
                .response
                .on_hover_text("Group by");
                if voad_icons::icon_btn(ui, voad_icons::SESSION_COLUMNS, "Visible columns").clicked() {
                    state.show_columns = true;
                }
                if voad_icons::icon_btn(ui, voad_icons::SESSION_DETAIL, "Refresh detail panel (F6)")
                    .clicked()
                {
                    refresh_detail = true;
                }
            };
            if compact {
                ui.menu_button("Actions", |ui| {
                    ui.set_width(320.);
                    ui.horizontal_wrapped(actions);
                });
            } else {
                ui.horizontal_wrapped(actions);
            }
            let filters = |ui: &mut egui::Ui| {
                let label = state
                    .custom
                    .and_then(|i| state.prefs.filters.get(i))
                    .map_or(state.preset.label(), |filter| filter.name.as_str())
                    .to_owned();
                egui::ComboBox::from_id_salt("session_preset")
                    .selected_text(label)
                    .show_ui(ui, |ui| {
                        for preset in Preset::ALL {
                            if ui
                                .selectable_label(
                                    state.custom.is_none() && state.preset == preset,
                                    preset.label(),
                                )
                                .clicked()
                            {
                                state.preset = preset;
                                state.custom = None;
                                change_filter = true;
                                ui.close();
                            }
                        }
                        for (i, filter) in state.prefs.filters.iter().enumerate() {
                            if ui
                                .selectable_label(state.custom == Some(i), &filter.name)
                                .clicked()
                            {
                                state.preset = Preset::All;
                                state.custom = Some(i);
                                change_filter = true;
                                ui.close();
                            }
                        }
                    });
                ui.menu_button("Exclude", |ui| {
                    change_filter |= ui
                        .checkbox(
                            &mut state.prefs.exclude_background,
                            "NULL and SYSTEM OS users",
                        )
                        .changed();
                    change_filter |= ui
                        .checkbox(&mut state.prefs.exclude_workers, "Parallel workers")
                        .changed();
                    change_filter |= ui
                        .checkbox(&mut state.prefs.exclude_toad, "Background Toad sessions")
                        .changed();
                });
                let label = db::FILTER_FIELDS
                    .iter()
                    .find(|(field, _)| *field == state.quick_field)
                    .map_or("Any column", |(_, label)| *label);
                egui::ComboBox::from_id_salt("quick_field")
                    .selected_text(label)
                    .show_ui(ui, |ui| {
                        for &(field, label) in db::FILTER_FIELDS {
                            change_filter |= ui
                                .selectable_value(&mut state.quick_field, field.into(), label)
                                .changed()
                                && !state.quick.is_empty();
                        }
                    });
                let response = ui.add(
                    theme::text_field(&mut state.quick)
                        .desired_width(190.0)
                        .hint_text("Enter text to search..."),
                );
                if response.changed() {
                    state.snapshot_stale = true;
                    state.select([], false);
                    state.quick_due = Some(Instant::now() + Duration::from_millis(300));
                }
                change_filter |= response.lost_focus() && ctx.input(|i| i.key_pressed(Key::Enter));
                change_filter |= ui.button("Search").clicked();
                if ui.small_button("Clear").clicked() {
                    state.quick.clear();
                    change_filter = true;
                }
            };
            if compact {
                ui.menu_button("Filter and search", |ui| {
                    ui.set_width(330.);
                    ui.horizontal_wrapped(filters);
                });
            } else {
                ui.horizontal_wrapped(filters);
            }
            if let Some((cols, rows)) = table.as_deref() {
                let count = rows.len();
                let last_refresh = state.last_refresh.as_deref().unwrap_or("—");
                let export = |ui: &mut egui::Ui| {
                    ui.label(format!(
                        "{count} session(s)  ·  {} selected  ·  Last refresh {last_refresh}",
                        state.selection.len()
                    ));
                    if state.navigation_target.is_some()
                        && ui.small_button("Clear linked session").clicked()
                    {
                        change_filter = true;
                        state.navigation_target = None;
                    }
                    if state
                        .snapshot
                        .as_ref()
                        .is_some_and(|s| s["truncated"] == true)
                    {
                        ui.label("First 2,000 matching sessions");
                    }
                    if ui.small_button("Copy CSV").clicked() {
                        ctx.copy_text(rows_to_csv(cols, rows));
                    }
                    if ui.small_button("Save to File…").clicked() {
                        state.export = Some(("sessions.csv".into(), rows_to_csv(cols, rows)));
                    }
                    if ui.small_button("Print Preview").clicked() {
                        let headers = visible
                            .iter()
                            .map(|&index| cols[index].clone())
                            .collect::<Vec<_>>();
                        let projected = rows
                            .iter()
                            .map(|row| {
                                visible
                                    .iter()
                                    .map(|&index| row[index].clone())
                                    .collect::<Vec<_>>()
                            })
                            .collect::<Vec<_>>();
                        state.print_preview = Some(super::grid_analysis::PrintPreview::new(
                            "Session Browser",
                            &headers,
                            projected.iter().map(Vec::as_slice),
                        ));
                    }
                };
                if compact {
                    ui.menu_button(format!("{count} sessions · Export"), export);
                } else {
                    ui.horizontal_wrapped(export);
                }
            }
        };
        if compact {
            ui.horizontal_wrapped(controls);
        } else {
            ui.vertical(controls);
        }
        if let Some(due) = state.quick_due {
            let delay = due.saturating_duration_since(Instant::now());
            if delay.is_zero() {
                change_filter = true;
            } else {
                ctx.request_repaint_after(delay);
            }
        }
        if change_filter {
            state.snapshot_stale = true;
            state.navigation_target = None;
            state.select([], false);
        }
        if let Some(error) = state.refresh_error.as_deref() {
            theme::error_banner(ui, error);
        } else if state.snapshot_request.is_some() && table.is_none() {
            ui.label("Refreshing Sessions…");
        }
        let mut select = None;
        let mut context_action = None;
        if let Some((cols, rows)) = table.as_deref() {
            let items = session_lines(cols, rows, &state.prefs.group, &state.collapsed);
            let monitor = state
                .snapshot
                .as_ref()
                .and_then(|s| s["monitor_sid"].as_i64());
            let local = state
                .snapshot
                .as_ref()
                .and_then(|s| s["local_instance"].as_i64());
            let mut toggle = None;
            let mut sorts = self.workspace.grid_sorts.clone();
            ui.separator();
            let mut items = items;
            if let Some((column, asc)) = sorts.get("session_tree").copied()
                && let Some(source) = visible.get(column).copied()
            {
                let mut start = 0;
                while start < items.len() {
                    if matches!(items[start], Line::Group(..)) {
                        start += 1;
                        continue;
                    }
                    let end = (start + 1..items.len())
                        .find(|&index| matches!(items[index], Line::Group(..)))
                        .unwrap_or(items.len());
                    if !items[start..end]
                        .iter()
                        .any(|line| matches!(line, Line::Row(_, true)))
                    {
                        items[start..end].sort_by(|a, b| {
                            let value = |item: &Line| match item {
                                Line::Row(i, _) => &rows[*i][source],
                                Line::Group(..) => &Value::Null,
                            };
                            let a = value(a);
                            let b = value(b);
                            let order = match (a.as_f64(), b.as_f64()) {
                                (Some(a), Some(b)) => a.total_cmp(&b),
                                _ => db::text(a).to_lowercase().cmp(&db::text(b).to_lowercase()),
                            };
                            if asc { order } else { order.reverse() }
                        });
                    }
                    start = end;
                }
            }
            egui::ScrollArea::horizontal().show(ui, |ui| {
                if low {
                    let margin = &mut ui.visuals_mut().table.cell_margin;
                    margin.top = 1;
                    margin.bottom = 1;
                    ui.spacing_mut().interact_size.y = 20.;
                    ui.spacing_mut().button_padding.y = 2.;
                }
                let mut table = design::table(ui)
                    .sense(egui::Sense::click())
                    .resizable(true)
                    .cell_layout(egui::Layout::left_to_right(Align::Center))
                    .id_salt("classic_session_tree")
                    .column(Column::initial(205.0).at_least(90.0));
                for &source in &visible {
                    let width = match cols[source].as_str() {
                        "LOGON_TIME" | "LAST_CALL_CALC" => 146.0,
                        "MACHINE" => 112.0,
                        "MODULE" | "ACTION" => 135.0,
                        _ => 84.0,
                    };
                    table = table.column(Column::initial(width).at_least(55.0));
                }
                table
                    .header(if low { 23. } else { 28. }, |mut header| {
                        header.col(|ui| {
                            ui.strong("Program / UserName");
                        });
                        for (column, &source) in visible.iter().enumerate() {
                            header.col(|ui| {
                                if ui.small_button(&cols[source]).clicked() {
                                    let asc = sorts
                                        .get("session_tree")
                                        .is_none_or(|(old, asc)| *old != column || !*asc);
                                    sorts.insert("session_tree".into(), (column, asc));
                                }
                            });
                        }
                    })
                    .body(|body| {
                        body.rows(
                            if low { 20. } else { 25. },
                            items.len(),
                            |mut row| match &items[row.index()] {
                                Line::Group(name, keys, open) => {
                                    row.col(|ui| {
                                        ui.horizontal(|ui| {
                                            if ui
                                                .small_button(if *open { "−" } else { "+" })
                                                .on_hover_text("Expand or collapse group")
                                                .clicked()
                                            {
                                                toggle = Some(name.clone());
                                            }
                                            if ui
                                                .selectable_label(
                                                    keys.iter()
                                                        .all(|key| state.selection.contains(key)),
                                                    format!("{name} ({})", keys.len()),
                                                )
                                                .clicked()
                                            {
                                                select = Some((
                                                    keys.clone(),
                                                    ctx.input(|i| {
                                                        i.modifiers.ctrl || i.modifiers.command
                                                    }),
                                                ));
                                            }
                                        });
                                    });
                                    for _ in &visible {
                                        row.col(|_| {});
                                    }
                                }
                                Line::Row(index, worker) => {
                                    let values = &rows[*index];
                                    let Some(key) = SessionKey::read(cols, values) else {
                                        return;
                                    };
                                    let selected = state.selection.contains(&key);
                                    row.set_selected(selected);
                                    let own =
                                        monitor == Some(key.sid) && local == Some(key.instance);
                                    let background = db::cell(cols, values, "TYPE")
                                        .is_some_and(|v| v == "BACKGROUND");
                                    let label = db::cell(cols, values, "USERNAME")
                                        .map(db::text)
                                        .filter(|s| !s.is_empty())
                                        .unwrap_or_else(|| {
                                            db::cell(cols, values, "PROGRAM")
                                                .map(db::text)
                                                .unwrap_or_default()
                                        });
                                    row.col(|ui| {
                                        ui.horizontal(|ui| {
                                            ui.add_space(if *worker { 30.0 } else { 16.0 });
                                            ui.add(voad_icons::img(ui, voad_icons::SESSION_USER, 16.0));
                                            let response = ui.selectable_label(
                                                selected,
                                                egui::RichText::new(label).color(if own {
                                                    ui.visuals().error_fg_color
                                                } else {
                                                    ui.visuals().text_color()
                                                }),
                                            );
                                            if response.clicked() {
                                                select = Some((
                                                    vec![key],
                                                    ctx.input(|i| {
                                                        i.modifiers.ctrl || i.modifiers.command
                                                    }),
                                                ));
                                            }
                                            response.context_menu(|ui| {
                                                for action in [
                                                    SessionAction::Kill,
                                                    SessionAction::Disconnect { immediate: true },
                                                    SessionAction::TraceOn {
                                                        waits: true,
                                                        binds: false,
                                                        plan_stats: TraceStats::First,
                                                    },
                                                    SessionAction::TraceOff,
                                                ] {
                                                    if ui
                                                        .add_enabled(
                                                            !read_only
                                                                && !state.snapshot_stale
                                                                && !background
                                                                && !*worker
                                                                && (!own
                                                                    || matches!(
                                                                    action,
                                                                    SessionAction::TraceOn { .. }
                                                                        | SessionAction::TraceOff
                                                                )),
                                                            egui::Button::new(action.label()),
                                                        )
                                                        .clicked()
                                                    {
                                                        context_action = Some((key, action));
                                                        ui.close();
                                                    }
                                                }
                                            });
                                        });
                                    });
                                    for &source in &visible {
                                        row.col(|ui| {
                                            if !ui.is_rect_visible(ui.max_rect()) {
                                                return;
                                            }
                                            let label = values
                                                .get(source)
                                                .map(db::text)
                                                .unwrap_or_default();
                                            let palette = theme::ThemeTokens::of(ui);
                                            let mut label = egui::RichText::new(&label);
                                            if cols[source].eq_ignore_ascii_case("STATUS") {
                                                let status = values
                                                    .get(source)
                                                    .and_then(serde_json::Value::as_str);
                                                label = label.color(match status {
                                                    Some("ACTIVE") => palette.success_text(),
                                                    Some("KILLED" | "SNIPED") => {
                                                        palette.warning_text()
                                                    }
                                                    _ => palette.text_muted,
                                                });
                                            }
                                            if ui
                                                .add(
                                                    egui::Label::new(label)
                                                        .truncate()
                                                        .sense(egui::Sense::click()),
                                                )
                                                .clicked()
                                            {
                                                select = Some((
                                                    vec![key],
                                                    ctx.input(|i| {
                                                        i.modifiers.ctrl || i.modifiers.command
                                                    }),
                                                ));
                                            }
                                        });
                                    }
                                    if row.response().clicked() {
                                        select = Some((vec![key], ctx.input(|i| {
                                            i.modifiers.ctrl || i.modifiers.command
                                        })));
                                    }
                                }
                            },
                        )
                    });
            });
            self.workspace.grid_sorts = sorts;
            if let Some(g) = toggle
                && !state.collapsed.remove(&g)
            {
                state.collapsed.insert(g);
            }
        } else if state.snapshot_request.is_none() && state.refresh_error.is_none() {
            ui.label("Connect to Oracle, then refresh Sessions.");
        }
        if let Some((keys, additive)) = select {
            state.select(keys, additive);
            refresh_detail = true;
        }
        if let Some((key, action)) = context_action {
            state.select([key], false);
            let targets = state.action_targets(action);
            if !targets.is_empty() {
                state.pending = Some(PendingAction { action, targets });
            }
            refresh_detail = true;
        }
        if change_filter {
            self.load_sessions(ctx);
        } else if refresh_detail {
            self.load_session_detail(ctx);
        }
    }

    fn go_to_session(&mut self, ctx: &egui::Context, key: SessionKey) {
        let state = &mut self.workspace.session_browser;
        state.top = "sessions".into();
        state.detail = "session_kv".into();
        state.collapsed.clear();
        if !state.valid_selection(key) {
            state.navigation_target = Some(key);
        }
        state.select([key], false);
        self.load_sessions(ctx);
    }

    fn render_lock_view(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, detail: bool) {
        let state = &mut self.workspace.session_browser;
        let mut jump = None;
        let combined = detail.then(|| {
            let data = successful_details(ui, &state.details);
            let mut combined = json!({});
            for section in ["locks", "system_locks", "links"] {
                let (cols, rows) = merge_details(&data, section, false);
                combined[section] =
                    db::table(&cols.iter().map(String::as_str).collect::<Vec<_>>(), rows);
            }
            combined
        });
        let source = if detail {
            combined.as_ref()
        } else {
            state.snapshot.as_ref()
        };
        let Some(value) = source else {
            return;
        };
        let system = if detail {
            &mut state.show_detail_system
        } else {
            &mut state.show_system
        };
        ui.horizontal(|ui| {
            ui.selectable_value(system, false, "User");
            ui.selectable_value(system, true, "System");
            if !*system {
                egui::ComboBox::from_id_salt("lock_filter")
                    .selected_text(state.lock_filter.label())
                    .show_ui(ui, |ui| {
                        for filter in [LockFilter::All, LockFilter::Blocking, LockFilter::Blocked] {
                            ui.selectable_value(&mut state.lock_filter, filter, filter.label());
                        }
                    });
            }
        });
        let grid = if *system { "system_locks" } else { "locks" };
        let pane = usize::from(detail);
        let id = if detail {
            "detail-locks-split"
        } else {
            "main-locks-split"
        };
        let (mut main, mut links) = if *system {
            (None, None)
        } else {
            let [top, bottom] = layout::detail_panes(
                ui,
                id,
                &mut state.prefs.internal_splits[pane],
                &mut state.lower_pane[pane],
                ["Locks", "Relationships"],
                |_| {},
            );
            (top, bottom)
        };
        if *system || main.is_some() {
            let ui = main.as_mut().unwrap_or(ui);
            if let Some((cols, mut rows)) = get_table(ui, &value[grid]) {
                if !*system {
                    rows.retain(|row| {
                        let block = db::cell(&cols, row, "BLOCK")
                            .and_then(Value::as_i64)
                            .unwrap_or(0);
                        let request = db::cell(&cols, row, "MODE_REQUESTED")
                            .and_then(Value::as_i64)
                            .unwrap_or(0);
                        state.lock_filter.matches(block, request)
                    });
                }
                translate_lock_modes(&cols, &mut rows);
                let id = if detail { "detail_locks" } else { "top_locks" };
                let selected = rows.iter().position(|row| {
                    SessionKey::read(&cols, row) == state.focused_lock[pane]
                        && state.focused_lock[pane].is_some()
                });
                if selected.is_none() {
                    state.focused_lock[pane] = None;
                }
                let height =
                    (ui.available_height() - theme::CONTROL_HEIGHT - ui.spacing().item_spacing.y)
                        .max(1.);
                if let Some(index) = standard_grid(
                    ui,
                    id,
                    &cols,
                    &rows,
                    &mut self.workspace.grid_sorts,
                    selected,
                    height,
                )
                .row
                {
                    state.focused_lock[pane] = SessionKey::read(&cols, &rows[index]);
                }
                if let Some(key) = state.focused_lock[pane]
                    && voad_icons::icon_btn(ui, voad_icons::SESSION_GO_TO, "Go to Session")
                        .clicked()
                {
                    jump = Some(key);
                }
            }
        }
        if let Some(ui) = links.as_mut() {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut state.blocked_view, true, "Blocked locks");
                ui.selectable_value(&mut state.blocked_view, false, "Blocking locks");
            });
            let counterpart = if state.blocked_view {
                "WAITER"
            } else {
                "BLOCKER"
            };
            let focus = if state.blocked_view {
                "BLOCKER"
            } else {
                "WAITER"
            };
            if let Some((cols, mut rows)) = get_table(ui, &value["links"]) {
                rows.retain(|row| {
                    let related = db::link_key(&cols, row, focus);
                    state.focused_lock[pane].map_or_else(
                        || !detail || related.is_some_and(|key| state.selection.contains(&key)),
                        |focused| related == Some(focused),
                    )
                });
                let mut seen = BTreeSet::new();
                rows.retain(|row| {
                    seen.insert((
                        db::link_key(&cols, row, "WAITER"),
                        db::link_key(&cols, row, "BLOCKER"),
                        db::cell(&cols, row, "LOCK_TYPE").map(db::text),
                    ))
                });
                let height = ui.available_height().max(1.);
                if let Some(i) = standard_grid(
                    ui,
                    if detail {
                        "detail-lock-links"
                    } else {
                        "lock_links"
                    },
                    &cols,
                    &rows,
                    &mut self.workspace.grid_sorts,
                    None,
                    height,
                )
                .row && let Some(key) = db::link_key(&cols, &rows[i], counterpart)
                {
                    jump = Some(key);
                }
            }
        }
        if let Some(key) = jump {
            self.go_to_session(ctx, key);
        }
    }

    fn render_rbs(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let state = &self.workspace.session_browser;
        let Some((cols, rows)) = state
            .snapshot
            .as_ref()
            .and_then(|data| get_table(ui, &data["rbs_usage"]))
        else {
            return;
        };
        if let Some(index) = standard_grid(
            ui,
            "rbs_top",
            &cols,
            &rows,
            &mut self.workspace.grid_sorts,
            None,
            ui.available_height() - 28.0,
        )
        .row && let Some(key) = SessionKey::read(&cols, &rows[index])
        {
            self.go_to_session(ctx, key);
        }
    }

    fn render_waits_view(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let state = &mut self.workspace.session_browser;
        let mut jump = None;
        let prior_mode = state.wait_mode;
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut state.wait_mode, WaitSummary::Recent, "Last 60 seconds");
            ui.selectable_value(&mut state.wait_mode, WaitSummary::BySession, "By Session");
            ui.selectable_value(&mut state.wait_mode, WaitSummary::ByWait, "By Wait");
            ui.checkbox(&mut state.exclude_idle, "Exclude Idle Events");
            unit_picker(ui, "wait_units", &mut state.wait_unit);
        });
        let Some(data) = &state.snapshot else {
            return;
        };
        if prior_mode != state.wait_mode {
            state.wait_filter = None;
            state.wait_session = None;
        }
        let [mut summary_ui, mut details_ui] = layout::detail_panes(
            ui,
            "main-waits-split",
            &mut state.prefs.internal_splits[2],
            &mut state.lower_pane[2],
            ["Summary", "Wait details"],
            |_| {},
        );
        if let Some(ui) = summary_ui.as_mut() {
            let summary = if state.wait_mode == WaitSummary::Recent {
                let summary = state.wait_window.summary(state.exclude_idle);
                if let Some((elapsed, summary)) = summary {
                    ui.label(format!(
                        "Measured over {:.0}s from Oracle wait counters",
                        elapsed.as_secs_f32()
                    ));
                    summary
                } else {
                    ui.label("Collecting the first two wait samples…");
                    Value::Null
                }
            } else {
                wait_summary(&data["wait_events"], state.wait_mode, state.exclude_idle)
            };
            if let Some((cols, mut rows)) = db::read_table(&summary) {
                let mut display = cols.clone();
                apply_wait_unit(&mut display, &mut rows, state.wait_unit);
                let height = ui.available_height().max(1.);
                if let Some(index) = standard_grid(
                    ui,
                    "wait_summary",
                    &display,
                    &rows,
                    &mut self.workspace.grid_sorts,
                    None,
                    height,
                )
                .row
                {
                    state.wait_filter = db::cell(&cols, &rows[index], "EVENT")
                        .and_then(Value::as_str)
                        .map(str::to_owned);
                    state.wait_session = SessionKey::read(&cols, &rows[index]);
                }
            }
        }
        if let Some(ui) = details_ui.as_mut() {
            ui.horizontal_wrapped(|ui| {
                ui.strong(if state.wait_mode == WaitSummary::Recent {
                    "Current Waits"
                } else {
                    "Wait Details"
                });
                if let Some(event) = &state.wait_filter {
                    ui.label(event);
                }
                if state.wait_filter.is_some() || state.wait_session.is_some() {
                    if ui.small_button("Clear").clicked() {
                        state.wait_filter = None;
                        state.wait_session = None;
                    }
                }
                if let Some(key) = state.wait_session
                    && voad_icons::icon_btn(ui, voad_icons::SESSION_GO_TO, "Go to Session")
                        .clicked()
                {
                    jump = Some(key);
                }
            });
            let table = if state.wait_mode == WaitSummary::Recent {
                "waits"
            } else {
                "wait_events"
            };
            if let Some((cols, mut rows)) = get_table(ui, &data[table]) {
                rows.retain(|row| {
                    !(state.exclude_idle
                        && db::cell(&cols, row, "WAIT_CLASS").is_some_and(|v| v == "Idle"))
                        && state.wait_filter.as_deref().is_none_or(|event| {
                            db::cell(&cols, row, "EVENT").and_then(Value::as_str) == Some(event)
                        })
                        && state
                            .wait_session
                            .is_none_or(|key| SessionKey::read(&cols, row) == Some(key))
                });
                let mut display = cols.clone();
                apply_wait_unit(&mut display, &mut rows, state.wait_unit);
                let height = ui.available_height().max(1.);
                egui::ScrollArea::horizontal().show(ui, |ui| {
                    let clicked = standard_grid(
                        ui,
                        "wait_details_top",
                        &display,
                        &rows,
                        &mut self.workspace.grid_sorts,
                        None,
                        height,
                    );
                    if let Some(i) = clicked.row {
                        state.wait_session = SessionKey::read(&cols, &rows[i]);
                        if clicked.double_click {
                            state.advice = db::cell(&cols, &rows[i], "EVENT").map(db::text);
                        }
                    }
                });
            }
        }
        if let Some(key) = jump {
            self.go_to_session(ctx, key);
        }
    }

    fn render_details(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let state = &mut self.workspace.session_browser;
        let previous=state.detail.clone();
        let choices: Vec<_> = state.prefs.detail_order.iter()
            .filter(|id|!state.prefs.hidden_details.contains(*id))
            .map(|id|(id.as_str(), state.prefs.caption(id))).collect();
        let mut configure=false;
        theme::tab_strip(ui, &mut state.detail, |ui, current| {
            ui.horizontal(|ui|{
                ui.spacing_mut().item_spacing.x=2.;
                let labels=choices.iter().map(|(_,label)|*label).collect::<Vec<_>>();
                let index=choices.iter().position(|(key,_)|*key==current).unwrap_or_default();
                for i in theme::fitting_tabs(ui,&labels,index,false) {
                    let (id,label)=choices[i];
                    let selected = current==id;
                    let tab=theme::modern_tab(ui,None,label,selected,None).0;
                    if let Some(target) = theme::tab_target(ui, &tab, i, choices.len()) {
                        *current = choices[target].0.into();
                    }
                    tab.context_menu(|ui| {
                        if ui.button("Configure…").clicked() {
                            configure=true;
                            ui.close();
                        }
                    });
                }
            });
        }, |ui,current| {
            theme::tab_menu(ui,"⌄","All detail tabs",|ui|{
                let items = choices.iter().map(|&(key,label)| (key,label.to_owned(),None,current==key));
                if let Some(key) = theme::pick_tab(ui, items) {
                    *current = key.into();
                }
            });
            if ui.small_button("⋯").on_hover_text("Configure detail tabs").clicked(){state.show_details=true;}
        });
        ui.separator();
        state.show_details |= configure;
        if previous != state.detail {
            state.reset_details();
            state.sql_tab = SqlTab::Statement;
            self.load_session_detail(ctx);
        }
        let state = &mut self.workspace.session_browser;
        if !state.prefs.fetch_details {
            ui.label("Fetch details is off.");
            return;
        }
        if state.selection.is_empty() {
            ui.label("Select one or more sessions.");
            return;
        }
        if state.detail_running && state.details.is_empty() {
            ui.spinner();
        }
        if state.detail == "locks" {
            self.render_lock_view(ctx, ui, true);
            return;
        }
        if state.detail == "current_statement" {
            if state.selection.len() != 1 {
                ui.label("Select a single session to view the current statement.");
            } else {
                self.render_sql_inspection(ctx, ui, false);
            }
            return;
        }
        if state.detail == "long_ops" {
            let selected = successful_details(ui, &state.details);
            let (columns, rows) = merge_details(&selected, "long_ops", true);
            ui.push_id(&state.selection, |ui| {
                if !state.prefs.auto_refresh || state.snapshot_stale {
                    ui.style_mut().animation_time = 0.;
                }
                long_ops::render(ui, &columns, rows, state.rac, &mut self.workspace.grid_sorts);
            });
            return;
        }
        let section = state.detail.as_str();
        if matches!(section, "session_kv" | "process_kv" | "io") {
            let mut reload = false;
            ui.horizontal(|ui| {
                ui.selectable_value(&mut state.multi, true, "Multi");
                ui.selectable_value(&mut state.multi, false, "Single");
                if section == "session_kv" {
                    reload = ui
                        .checkbox(&mut state.include_statistics, "Include V$Sesstat Data")
                        .changed();
                }
            });
            if reload {
                self.load_session_detail(ctx);
                return;
            }
        }
        let selected = successful_details(ui, &state.details);
        if selected.is_empty() {
            return;
        }
        if section == "open_cursors" {
            let (cols, rows) = merge_details(&selected, "open_cursors", true);
            let selected_row = state.cursor.as_deref().and_then(|cursor| {
                rows.iter().position(|row| {
                    cursor_key(&cols,row).as_deref()==Some(cursor)
                        && SessionKey::read(&cols, row) == state.cursor_session
                })
            });
            let mut reload = false;
            let [grid, sql] = layout::detail_panes(
                ui, "cursor-split", &mut state.prefs.cursor_split, &mut state.cursor_sql,
                ["Cursors", "SQL"], |ui| {
                    reload = ui.checkbox(&mut state.cursor_full_grid, "Full SQL in Grid")
                        .on_hover_text("Requires an extra join in the query. May be slower.")
                        .changed();
                },
            );
            if reload {
                self.load_session_detail(ctx);
                return;
            }
            if let Some(mut grid) = grid {
                // The selection belongs to the session and SQL ID, never a cached row number.
                editor_grid::prepare_table(&grid, "open_cursors", &cols, &rows, &[], selected_row.is_none());
                let height = editor_grid::pane_body_height(&grid);
                let clicked = standard_grid(
                    &mut grid, "open_cursors", &cols, &rows, &mut self.workspace.grid_sorts,
                    selected_row, height,
                );
                if let Some(index) = clicked.row
                    && let Some(key) = SessionKey::read(&cols, &rows[index])
                    && let Some(id) = cursor_key(&cols,&rows[index])
                {
                    state.cursor_sql = true;
                    self.inspect_session_sql(ctx, Some((key, id.to_owned())));
                }
            }
            if let Some(mut sql) = sql {
                self.render_sql_inspection(ctx, &mut sql, true);
            }
            return;
        }
        if section == "waits" {
            let mut unit = state.wait_unit;
            let panes = layout::detail_panes(
                ui, "wait-split", &mut state.prefs.wait_split, &mut state.total_waits,
                ["Current Waits", "Total Waits"], |ui| unit_picker(ui, "detail_wait_units", &mut unit),
            );
            state.wait_unit = unit;
            let split = panes.iter().all(Option::is_some);
            for (mut pane, (key, title, grid_id)) in panes.into_iter().zip([
                ("current_waits", "Current Waits", "current_wait"),
                ("waits", "Total Waits", "session_detail"),
            ]) {
                let Some(pane) = pane.as_mut() else { continue };
                if split {
                    pane.strong(title);
                }
                let (mut cols, mut rows) = merge_details(&selected, key, true);
                apply_wait_unit(&mut cols, &mut rows, unit);
                let height = editor_grid::pane_body_height(pane);
                if let Some(index) = standard_grid(
                    pane, grid_id, &cols, &rows, &mut self.workspace.grid_sorts, None, height,
                ).row && key == "current_waits" {
                    state.advice = db::cell(&cols, &rows[index], "EVENT").map(db::text);
                }
            }
            return;
        }
        let multi = state.multi;
        let include_stats = state.include_statistics;
        let section = section.to_owned();
        egui::ScrollArea::both().show(ui, |ui| {
            let max_height = (ui.available_height() - 23.).max(85.);
            if !multi && matches!(section.as_str(), "session_kv" | "process_kv" | "io") {
                render_single_details(ui, selected[0].1, &section, &mut self.workspace.grid_sorts);
            } else {
                let (cols, mut rows) = merge_details(&selected, &section, true);
                if section == "statistics" {
                    let class = cols.iter().position(|c| c == "CLASS");
                    let classes: BTreeSet<_> = class
                        .map(|i| rows.iter().filter_map(|r| r.get(i).map(db::text)).collect())
                        .unwrap_or_default();
                    ui.horizontal(|ui| {
                        ui.label("Class");
                        egui::ComboBox::from_id_salt("stat_class")
                            .selected_text(if state.stats_class.is_empty() {
                                "All"
                            } else {
                                &state.stats_class
                            })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut state.stats_class, String::new(), "All");
                                for class in classes {
                                    ui.selectable_value(
                                        &mut state.stats_class,
                                        class.clone(),
                                        class,
                                    );
                                }
                            });
                    });
                    if !state.stats_class.is_empty()
                        && let Some(i) = class
                    {
                        rows.retain(|row| db::text(&row[i]) == state.stats_class);
                    }
                }
                standard_grid(
                    ui,
                    "session_detail",
                    &cols,
                    &rows,
                    &mut self.workspace.grid_sorts,
                    None,
                    max_height,
                );
            }
            if section == "session_kv" && include_stats {
                ui.separator();
                ui.strong("Session Statistics");
                let (cols, rows) = merge_details(&selected, "statistics", true);
                standard_grid(
                    ui,
                    "session_extra_stats",
                    &cols,
                    &rows,
                    &mut self.workspace.grid_sorts,
                    None,
                    155.,
                );
            }
        });
    }

    fn render_sql_inspection(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, cursor: bool) {
        let can_tune = self
            .active_session()
            .is_some_and(|session| !session.read_only && !session.is_sandbox);
        let formatter = self.formatter_options.options().clone();
        let state = &mut self.workspace.session_browser;
        if state.formatted_options.as_ref() != Some(&formatter) {
            state.formatted_statement = None;
            state.formatted_options = Some(formatter.clone());
        }
        let pages = [
            (SqlTab::Statement, if cursor { "Full Statement" } else { "Statement" }),
            (SqlTab::Plan, "Explain Plan"),
            (SqlTab::Information, "Information"),
        ];
        let has_sql = matches!(&state.sql, Some(Ok(data)) if !data.text.is_empty());
        let compact = ui.available_width() < 920. || ui.available_height() < 205.;
        // Toad PageControl12 sits below the statement, PageControl4 above the cursor text.
        let area = ui.available_rect_before_wrap();
        let mut bar = area;
        let mut body = area;
        let gap = ui.spacing().item_spacing.y;
        let height = theme::CONTROL_HEIGHT.min(area.height());
        if cursor {
            bar.max.y = area.top() + height;
            body.min.y = (bar.bottom() + gap).min(area.bottom());
        } else {
            bar.min.y = area.bottom() - height;
            body.max.y = (bar.top() - gap).max(area.top());
        }
        ui.allocate_rect(area, egui::Sense::hover());
        let mut child = |id, rect| {
            let mut part = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(rect));
            part.set_clip_rect(ui.clip_rect().intersect(rect));
            part
        };
        let mut body = child("sql-body", body);
        let mut bar = child("sql-pages", bar);
        let reserve = if has_sql && (compact || state.sql_running) {
            theme::CONTROL_HEIGHT * 4.
        } else {
            0.
        };
        let mut tabs = bar.max_rect();
        tabs.max.x -= reserve;
        let mut tab_ui = bar.new_child(egui::UiBuilder::new().id_salt("choices").max_rect(tabs));
        theme::choice_tabs(&mut tab_ui, &pages, &mut state.sql_tab, "SQL tabs");
        let ui = &mut body;
        let inspection = match state.sql.as_ref() {
            Some(Ok(data)) => data,
            Some(Err(error)) => {
                egui::ScrollArea::vertical().min_scrolled_height(0.).show(ui, |ui| {
                    theme::error_banner(ui, error);
                });
                return;
            }
            None => {
                ui.label(if state.sql_running {
                    "Loading statement…"
                } else if cursor {
                    "Select an open cursor."
                } else {
                    "Refresh with F6 to load the current statement."
                });
                return;
            }
        };
        if inspection.text.is_empty() {
            let target = state.sql_session.map(|k| k.to_string()).unwrap_or_default();
            if inspection.sql_id.is_empty() {
                ui.label(format!("{target} · No current or previous SQL ID reported."));
            } else {
                ui.label(format!("{target} · SQL {} · Text unavailable in the shared pool. Press F6 to retry.", inspection.sql_id));
            }
            return;
        }
        let mut edit = false;
        let mut estimate = false;
        let mut quest = false;
        let mut copy = false;
        let mut more = |ui: &mut egui::Ui, tab: &mut SqlTab| {
            if !inspection.sql_id.is_empty() {
                ui.label(format!(
                    "{} {}  Child {}",
                    if inspection.previous { "Previous SQL" } else { "SQL" }, inspection.sql_id,
                    inspection.child.map_or("—".into(), |c| c.to_string())
                ));
            }
            copy = voad_icons::icon_btn(ui, voad_icons::SESSION_COPY_SQL, "Copy text to clipboard")
                .clicked();
            edit = voad_icons::icon_btn(ui, voad_icons::SESSION_EDITOR, "Load in Editor").clicked();
            if voad_icons::icon_btn(ui, voad_icons::SESSION_SGA, "Show SQL statistics in SGA").clicked()
            {
                *tab = SqlTab::Information;
            }
            quest = ui.button("Quest SQL Optimizer…").clicked();
            ui.checkbox(&mut state.prefs.format_sql, "Format Statement");
            if ui
                .add_enabled(
                    can_tune
                        && !inspection.sql_id.is_empty()
                        && state
                            .tuning
                            .as_ref()
                            .is_none_or(|(_, result)| result.is_some()),
                    egui::Button::new("SQL Tuning Advisor"),
                )
                .clicked()
            {
                state.confirm_tuning = Some(inspection.sql_id.clone());
            }
            if *tab == SqlTab::Plan {
                estimate = ui
                    .button("Explain as connected user")
                    .on_hover_text(
                        "Generate an estimated plan in the monitor connection's current schema",
                    )
                    .clicked();
            }
        };
        if state.sql_running || compact {
            let mut actions = bar.max_rect();
            actions.min.x = tabs.right() + gap;
            let mut tools = bar.new_child(egui::UiBuilder::new().id_salt("actions").max_rect(actions));
            if state.sql_running {
                tools.add_enabled(false, egui::Button::new("Refreshing…"))
                    .on_disabled_hover_text("Showing the last statement while Oracle responds");
            } else {
                tools.menu_button("SQL actions", |ui| {
                    ui.set_width(310.);
                    ui.horizontal_wrapped(|ui| more(ui, &mut state.sql_tab));
                });
            }
        } else {
            ui.horizontal_wrapped(|ui| more(ui, &mut state.sql_tab));
        }
        let text = &inspection.text;
        let shown = if state.prefs.format_sql && (copy || state.sql_tab == SqlTab::Statement) {
            state.formatted_statement.get_or_insert_with(|| {
                sql_engine::format_with_options(text, &formatter, false)
                    .unwrap_or_else(|_| text.clone())
            })
        } else {
            text
        };
        if copy {
            ctx.copy_text(shown.to_owned());
        }
        match state.sql_tab {
            SqlTab::Statement => {
                egui::ScrollArea::both()
                    .id_salt("statement-text")
                    .min_scrolled_height(0.)
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut shown.as_str())
                                .code_editor()
                                .desired_width(f32::INFINITY),
                        );
                    });
            }
            SqlTab::Plan => {
                egui::ScrollArea::both().id_salt("statement-plan").min_scrolled_height(0.).show(ui, |ui| {
                    ui.strong("Actual Cursor Plan");
                    if inspection.plan.is_empty() {
                        ui.label("No cursor plan available.");
                    } else {
                        ui.code(&inspection.plan);
                    }
                    if let Some(estimate) = &state.estimated_plan {
                        ui.separator();
                        ui.strong("Estimated Plan · Connected Schema");
                        ui.code(estimate.as_ref().unwrap_or_else(|e| e));
                    }
                });
            }
            SqlTab::Information => {
                if let Some((cols, rows)) = get_table(ui, &inspection.information) {
                    standard_grid(
                        ui,
                        "sql_information",
                        &cols,
                        &rows,
                        &mut self.workspace.grid_sorts,
                        None,
                        editor_grid::pane_body_height(ui),
                    );
                }
            }
        }
        if quest || edit || estimate {
            let original = text.clone();
            if quest {
                self.open_quest_handoff(original.clone());
            }
            if edit {
                self.workspace.open_editor("Editor", original.clone());
            }
            if estimate {
                self.estimate_session_sql(ctx, original);
            }
        }
    }

    fn render_session_tuning(&mut self, ctx: &egui::Context) {
        let state = &mut self.workspace.session_browser;
        if let Some(id) = state.confirm_tuning.clone() {
            let mut open = true;
            let mut approved = false;
            crate::native_ui::design::window("SQL Tuning Advisor").id(egui::Id::unique("tuning-confirm"))
                .open(&mut open).resizable(false).show(ctx, |ui| {
                    ui.label(format!("Analyze Oracle SQL ID {id}"));
                    ui.label("Requires Oracle Tuning Pack and the ADVISOR privilege.");
                    approved = ui.button("Run advisor").clicked();
                });
            if !open || approved { state.confirm_tuning = None; }
            if approved && let Some(sid) = self.active_session_id.clone() {
                state.tuning = Some((id.clone(), None));
                let (sessions, tx, ctx) = (self.sessions.clone(), self.tx.clone(), ctx.clone());
                self.rt.spawn(async move {
                    let result = match sessions.get(&sid).await {
                        Ok(live) => live.backend.tune_sql(&id).await.map_err(|error| format!("{error:#}")),
                        Err(error) => Err(error.to_string()),
                    };
                    let _ = tx.send(AsyncMsg::Workspace(sid, WorkspaceMsg::SessionTuningDone(id, result)));
                    ctx.request_repaint();
                });
            }
        }
        if let Some((id, result)) = &state.tuning {
            let mut open = true;
            crate::native_ui::design::window(format!("SQL Tuning Advisor · {id}")).id(egui::Id::unique("tuning-report"))
                .open(&mut open).default_size([660., 420.]).show(ctx, |ui| {
                    match result {
                        Some(Ok(report)) => {
                            if ui.button("Copy report").clicked() { ctx.copy_text(report.clone()); }
                            egui::ScrollArea::both().show(ui, |ui| ui.monospace(report));
                        }
                        Some(Err(error)) => theme::error_banner(ui, error),
                        None => { ui.spinner(); ui.label("Running SQL Tuning Advisor…"); }
                    }
                });
            if !open && result.is_some() { state.tuning = None; }
        }
    }

    fn render_session_browser_dialogs(&mut self, ctx: &egui::Context) {
        let mut run = None;
        let mut preview = None;
        let mut reload = false;
        let state = &mut self.workspace.session_browser;
        if let Some(mut pending) = state.pending.take() {
            let mut open = true;
            let mut clicked = false;
            crate::native_ui::design::window(pending.action.label())
                .id(Id::unique("session_batch_confirmation"))
                .open(&mut open)
                .collapsible(false)
                .show(ctx, |ui| {
                    if let SessionAction::Disconnect { immediate } = &mut pending.action {
                        ui.radio_value(immediate, true, "Immediate");
                        ui.radio_value(immediate, false, "Post Transaction");
                    }
                    if let SessionAction::TraceOn {
                        waits,
                        binds,
                        plan_stats,
                    } = &mut pending.action
                    {
                        ui.checkbox(waits, "Include Waits");
                        ui.checkbox(binds, "Include Binds");
                        egui::ComboBox::from_id_salt("trace_stats")
                            .selected_text(plan_stats.oracle())
                            .show_ui(ui, |ui| {
                                for mode in [TraceStats::Never, TraceStats::First, TraceStats::All]
                                {
                                    ui.selectable_value(plan_stats, mode, mode.oracle());
                                }
                            });
                    }
                    ui.label(format!("{} target session(s)", pending.targets.len()));
                    egui::ScrollArea::vertical()
                        .max_height(150.)
                        .show(ui, |ui| {
                            for (key, sql) in &pending.targets {
                                ui.monospace(if pending.action == SessionAction::CancelSql {
                                    format!("{key} / {}", sql.as_deref().unwrap_or("—"))
                                } else {
                                    key.to_string()
                                });
                            }
                        });
                    let button = match pending.action {
                        SessionAction::Kill => theme::destructive_button(ui, "Kill Session"),
                        SessionAction::Disconnect { .. } => theme::destructive_button(ui, "Disconnect Session"),
                        _ => theme::primary_button(ui, "Confirm"),
                    };
                    clicked = ui.add(button).clicked();
                });
            if clicked {
                run = Some(pending);
            } else if open {
                state.pending = Some(pending);
            }
        }
        if !state.action_results.is_empty() {
            let mut open = true;
            crate::native_ui::design::window("Session Action Results")
                .open(&mut open)
                .show(ctx, |ui| {
                    egui::ScrollArea::both().max_height(220.).show(ui, |ui| {
                        for (key, result) in &state.action_results {
                            match result {
                                Ok(message) => {
                                    ui.label(message);
                                }
                                Err(error) => {
                                    ui.colored_label(
                                        ui.visuals().error_fg_color,
                                        format!("{key}: {error}"),
                                    );
                                }
                            }
                        }
                    });
                });
            if !open {
                state.action_results.clear();
            }
        }
        if state.show_columns {
            let columns = state.session_table.as_deref()
                .map(|(cols, _)| cols.clone())
                .unwrap_or_default();
            crate::native_ui::design::window("Visible Columns")
                .open(&mut state.show_columns)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(430.)
                        .show(ui, |ui| {
                            for name in columns {
                                let mut visible = state.prefs.enabled_columns.contains(&name)
                                    && !state.prefs.hidden_columns.contains(&name);
                                if ui.checkbox(&mut visible, &name).changed() {
                                    if visible {
                                        state.prefs.enabled_columns.insert(name.clone());
                                        state.prefs.hidden_columns.remove(&name);
                                    } else {
                                        state.prefs.hidden_columns.insert(name);
                                    }
                                }
                            }
                        });
                });
        }
        let reload_tabs = state.configure_tabs(ctx);
        if state.filter_window {
            let mut open = true;
            crate::native_ui::design::window("Session Browser Filters")
                .open(&mut open)
                .default_width(640.)
                .show(ctx, |ui| {
                    if ui.button("Add…").clicked() {
                        state.filter_editor = Some(SavedFilter::default());
                        state.filter_edit_index = None;
                        state.filter_probe = None;
                        state.filter_lookup = None;
                    }
                    let mut remove = None;
                    for (index, filter) in state.prefs.filters.iter().enumerate() {
                        ui.horizontal(|ui| {
                            if ui
                                .selectable_label(state.custom == Some(index), &filter.name)
                                .clicked()
                            {
                                state.custom = Some(index);
                                state.preset = Preset::All;
                                reload = true;
                            }
                            if ui.small_button("Edit…").clicked() {
                                state.filter_editor = Some(filter.clone());
                                state.filter_edit_index = Some(index);
                                state.filter_probe = None;
                                state.filter_lookup = None;
                            }
                            if ui.small_button("Delete").clicked() {
                                remove = Some(index);
                            }
                        });
                    }
                    if let Some(index) = remove {
                        state.prefs.filters.remove(index);
                        state.custom = state.custom.and_then(|current| {
                            if current == index {
                                None
                            } else if current > index {
                                Some(current - 1)
                            } else {
                                Some(current)
                            }
                        });
                        reload = true;
                    }
                });
            state.filter_window = open;
        }
        if let Some(mut filter) = state.filter_editor.take() {
            let mut open = true;
            let mut save = false;
            let mut filter_error = None;
            crate::native_ui::design::window("Edit Session Filter")
                .open(&mut open)
                .default_width(680.)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Filter name");
                        ui.text_edit_singleline(&mut filter.name);
                        ui.radio_value(&mut filter.any, false, "All conditions (AND)");
                        ui.radio_value(&mut filter.any, true, "Any condition (OR)");
                    });
                    let mut remove = None;
                    let mut lookup = None;
                    for (index, condition) in filter.conditions.iter_mut().enumerate() {
                        ui.push_id(index, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                egui::ComboBox::from_id_salt("field")
                                    .selected_text(&condition.field)
                                    .show_ui(ui, |ui| {
                                        for &(field, label) in db::FILTER_FIELDS
                                            .iter()
                                            .filter(|(field, _)| !field.is_empty())
                                        {
                                            ui.selectable_value(
                                                &mut condition.field,
                                                field.into(),
                                                label,
                                            );
                                        }
                                    });
                                egui::ComboBox::from_id_salt("op")
                                    .selected_text(condition.operator.label())
                                    .show_ui(ui, |ui| {
                                        for op in Operator::ALL {
                                            ui.selectable_value(
                                                &mut condition.operator,
                                                op,
                                                op.label(),
                                            );
                                        }
                                    });
                                ui.add_enabled(
                                    !matches!(
                                        condition.operator,
                                        Operator::IsNull | Operator::IsNotNull
                                    ),
                                    theme::text_field(&mut condition.value)
                                        .desired_width(125.),
                                );
                                if ui.small_button("Lookup").clicked() {
                                    lookup = Some(condition.field.clone());
                                }
                                if ui.small_button("×").clicked() {
                                    remove = Some(index);
                                }
                            })
                        });
                    }
                    if let Some(index) = remove {
                        filter.conditions.remove(index);
                    }
                    if ui.button("+ Condition").clicked() {
                        filter.conditions.push(Condition::default());
                    }
                    let expressions = filter
                        .conditions
                        .iter()
                        .map(db::filter_expression)
                        .collect::<Result<Vec<_>>>();
                    match &expressions {
                        Ok(expressions) if !expressions.is_empty() => {
                            ui.code(expressions.join(if filter.any { " OR " } else { " AND " }));
                        }
                        Err(error) => {
                            filter_error = Some(error.to_string());
                        }
                        _ => {}
                    }
                    if let Some(error) = &filter_error {
                        theme::error_banner(ui, error);
                    }
                    ui.horizontal(|ui| {
                        let valid = !filter.conditions.is_empty() && expressions.is_ok();
                        if ui.add_enabled(valid, egui::Button::new("Test")).clicked() {
                            state.filter_lookup = None;
                            preview = Some(Some(filter.clone()));
                        }
                        save = ui
                            .add_enabled(
                                valid && !filter.name.trim().is_empty(),
                                egui::Button::new("Save"),
                            )
                            .clicked();
                    });
                    if let Some(field) = lookup {
                        state.filter_lookup = Some(field);
                        preview = Some(None);
                    }
                    if let Some(result) = &state.filter_probe {
                        match result {
                            Ok(data) => {
                                if let Some((cols, rows)) = db::read_table(&data["sessions"]) {
                                    if let Some(field) = &state.filter_lookup {
                                        let values: BTreeSet<_> = rows
                                            .iter()
                                            .filter_map(|row| db::cell(&cols, row, field))
                                            .map(db::text)
                                            .filter(|v| !v.is_empty())
                                            .collect();
                                        ui.label(format!("Lookup · {field}"));
                                        egui::ScrollArea::vertical().max_height(155.).show(
                                            ui,
                                            |ui| {
                                                for value in values {
                                                    if ui.selectable_label(false, &value).clicked()
                                                        && let Some(condition) = filter
                                                            .conditions
                                                            .iter_mut()
                                                            .find(|c| &c.field == field)
                                                    {
                                                        condition.value = value;
                                                    }
                                                }
                                            },
                                        );
                                    } else {
                                        ui.label(format!(
                                            "Filter Test · {} matching row(s)",
                                            rows.len()
                                        ));
                                        egui::ScrollArea::horizontal().show(ui, |ui| {
                                            standard_grid(
                                                ui,
                                                "filter_preview",
                                                &cols,
                                                &rows,
                                                &mut self.workspace.grid_sorts,
                                                None,
                                                160.,
                                            );
                                        });
                                    }
                                }
                            }
                            Err(error) => {
                                theme::error_banner(ui, error);
                            }
                        }
                    }
                });
            if save {
                if let Some(index) = state.filter_edit_index {
                    state.prefs.filters[index] = filter;
                    state.custom = Some(index);
                } else {
                    state.prefs.filters.push(filter);
                    state.custom = Some(state.prefs.filters.len() - 1);
                }
                state.preset = Preset::All;
                reload = true;
            } else if open {
                state.filter_editor = Some(filter);
            }
        }
        if let Some(event) = &state.advice {
            let mut open = true;
            crate::native_ui::design::window("Wait Event Advice")
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.strong(event);
                    ui.label(wait_advice(event));
                });
            if !open {
                state.advice = None;
            }
        }
        render_export_dialog(
            ctx,
            Id::unique("session_export"),
            &mut state.export,
            &mut self.workspace.status_text,
        );
        if reload_tabs { self.load_session_detail(ctx); }
        if let Some(pending) = run {
            self.execute_session_batch(ctx, pending);
        }
        if let Some(filter) = preview {
            self.preview_session_filter(ctx, filter);
        }
        if reload {
            self.workspace.session_browser.snapshot_stale = true;
            self.workspace.session_browser.select([], false);
            self.load_sessions(ctx);
        }
    }
}

fn get_table(ui: &mut egui::Ui, data: &Value) -> Option<(Vec<String>, db::Rows)> {
    if let Some(error) = data.get("error").and_then(Value::as_str) {
        theme::error_banner(ui, error);
        return None;
    }
    db::read_table(data)
}

fn unit_picker(ui: &mut egui::Ui, id: &str, unit: &mut TimeUnit) {
    egui::ComboBox::from_id_salt(id)
        .selected_text(unit.label())
        .show_ui(ui, |ui| {
            for value in [
                TimeUnit::Seconds,
                TimeUnit::Hundredths,
                TimeUnit::Milliseconds,
            ] {
                ui.selectable_value(unit, value, value.label());
            }
        });
}

fn apply_wait_unit(cols: &mut [String], rows: &mut [Vec<Value>], unit: TimeUnit) {
    for (i, name) in cols.iter_mut().enumerate() {
        let micros = matches!(name.as_str(), "TIME_WAITED_MICRO" | "WAIT_TIME_MICRO");
        if micros {
            *name = format!("{} ({})", name.trim_end_matches("_MICRO"), unit.label());
            for row in &mut *rows {
                if let Some(value) = row.get_mut(i)
                    && let Some(number) = value.as_f64()
                {
                    *value = json!((unit.convert(number) * 100.0).round() / 100.);
                }
            }
        }
    }
}

fn wait_summary(data: &Value, mode: WaitSummary, exclude_idle: bool) -> Value {
    let Some((cols, rows)) = db::read_table(data) else {
        return Value::Null;
    };
    type Group = (i64, i64, i64, i64, String, String);
    let mut groups = BTreeMap::<Group, (u64, u64, u64, BTreeSet<i64>)>::new();
    for row in rows {
        let integer = |field| {
            db::cell(&cols, &row, field)
                .and_then(Value::as_i64)
                .unwrap_or(0)
        };
        let field = |name| {
            db::cell(&cols, &row, name)
                .map(db::text)
                .unwrap_or_default()
        };
        let class = field("WAIT_CLASS");
        if exclude_idle && class == "Idle" {
            continue;
        }
        let (instance, container, sid) = (integer("INST_ID"), integer("CON_ID"), integer("SID"));
        let key = if mode == WaitSummary::BySession {
            (
                instance,
                container,
                sid,
                integer("SERIAL#"),
                field("USERNAME"),
                field("PROGRAM"),
            )
        } else {
            (instance, container, 0, 0, field("EVENT"), class)
        };
        let counters = groups.entry(key).or_default();
        counters.0 += integer("TOTAL_WAITS").max(0) as u64;
        counters.1 += integer("TOTAL_TIMEOUTS").max(0) as u64;
        counters.2 += integer("TIME_WAITED_MICRO").max(0) as u64;
        counters.3.insert(sid);
    }
    let mut rows: Vec<_> = groups
        .into_iter()
        .map(
            |((inst, con, sid, serial, name, kind), (count, timeouts, micros, sessions))| {
                if mode == WaitSummary::BySession {
                    vec![
                        json!(inst),
                        json!(sid),
                        json!(serial),
                        json!(con),
                        json!(name),
                        json!(kind),
                        json!(count),
                        json!(timeouts),
                        json!(micros),
                    ]
                } else {
                    vec![
                        json!(inst),
                        json!(con),
                        json!(name),
                        json!(kind),
                        json!(count),
                        json!(timeouts),
                        json!(micros),
                        json!(sessions.len()),
                    ]
                }
            },
        )
        .collect();
    let time_index = if mode == WaitSummary::BySession { 8 } else { 6 };
    rows.sort_by_key(|row| std::cmp::Reverse(row[time_index].as_u64().unwrap_or_default()));
    if mode == WaitSummary::BySession {
        db::table(
            &[
                "INST_ID",
                "SID",
                "SERIAL#",
                "CON_ID",
                "USERNAME",
                "PROGRAM",
                "WAIT_COUNT",
                "TIMEOUTS",
                "TIME_WAITED_MICRO",
            ],
            rows,
        )
    } else {
        db::table(
            &[
                "INST_ID",
                "CON_ID",
                "EVENT",
                "WAIT_CLASS",
                "WAIT_COUNT",
                "TIMEOUTS",
                "TIME_WAITED_MICRO",
                "SESSIONS",
            ],
            rows,
        )
    }
}

fn translate_lock_modes(cols: &[String], rows: &mut [Vec<Value>]) {
    for name in ["MODE_HELD", "MODE_REQUESTED"] {
        if let Some(i) = cols.iter().position(|col| col == name) {
            for row in &mut *rows {
                if let Some(cell) = row.get_mut(i)
                    && let Some(mode) = cell.as_u64()
                {
                    let label = [
                        "None",
                        "Null",
                        "Row-S",
                        "Row-X",
                        "Share",
                        "S/Row-X",
                        "Exclusive",
                    ]
                    .get(mode as usize)
                    .copied();
                    if let Some(label) = label {
                        *cell = json!(format!("{label} ({mode})"));
                    }
                }
            }
        }
    }
}

fn wait_advice(event: &str) -> &'static str {
    if event.starts_with("enq: TX") {
        "Inspect the blocking session, the affected object, and its open transaction in Locks. Confirm the transaction owner before taking action."
    } else if event.starts_with("enq: TM") {
        "Check the object and requested lock mode. Review DDL or concurrent DML touching the same table."
    } else if event == "db file sequential read" {
        "Review the cursor's actual plan and physical reads. Compare read latency with expected single-block I/O."
    } else if event == "log file sync" {
        "Compare commit frequency and redo write latency. Review log file parallel write alongside this event."
    } else if event == "SQL*Net message from client" {
        "This is normally an idle client wait. Use Exclude Idle Events to focus on database waits."
    } else {
        "Compare the wait class, time and P1/P2/P3 with Oracle's wait-event reference. Review the session SQL and blocking relationship."
    }
}

fn single_table(data: &Value, section: &str) -> Option<(Vec<String>, db::Rows)> {
    if let Some((cols, rows)) = db::read_table(&data[section]) {
        if cols == ["Parameter", "Value"] {
            return Some((cols, rows));
        }
        let row = rows.first()?;
        return Some((
            vec!["Parameter".into(), "Value".into()],
            cols.into_iter()
                .zip(row)
                .map(|(name, value)| vec![json!(name), value.clone()])
                .collect(),
        ));
    }
    let rows = data
        .get(section)?
        .as_array()?
        .iter()
        .filter_map(|row| row.as_array().cloned())
        .collect();
    Some((vec!["Parameter".into(), "Value".into()], rows))
}
fn render_single_details(
    ui: &mut egui::Ui,
    data: &Value,
    section: &str,
    sorts: &mut HashMap<String, (usize, bool)>,
) {
    if let Some((cols, rows)) = single_table(data, section) {
        standard_grid(
            ui,
            "single_detail",
            &cols,
            &rows,
            sorts,
            None,
            (ui.available_height() - 16.).max(90.),
        );
    } else if let Some(error) = data[section]["error"].as_str() {
        theme::error_banner(ui, error);
    } else {
        ui.label("No detail rows.");
    }
}

// A refresh may contain full SQL for hundreds of cursors. Validate the
// selection without copying the grid and all its statement text.
fn cursor_key(cols:&[String], row:&[Value])->Option<String>{
    let id=db::cell(cols,row,"SQL_ID")?.as_str()?;
    Some(match db::cell(cols,row,"CHILD_ADDRESS").and_then(Value::as_str).filter(|s|!s.is_empty()){
        Some(addr)=>format!("{id}@{addr}"),
        None=>id.to_owned(),
    })
}
fn cursor_present(table:&Value,id:&str)->bool{
    db::read_table(table).is_some_and(|(cols,rows)|rows.iter().any(|row|cursor_key(&cols,row).as_deref()==Some(id)))
}
#[test]
fn cursor_refresh_rejects_reused_parent(){
    let t=db::table(&["SQL_ID","CHILD_ADDRESS"],vec![vec![Value::from("abc"),Value::from("01020304")]]);
    assert!(cursor_present(&t,"abc@01020304"));
    assert!(!cursor_present(&t,"abc@01020305"));
}

fn successful_details<'a>(
    ui: &mut egui::Ui,
    details: &'a DetailResult,
) -> Vec<(SessionKey, &'a Value)> {
    details
        .iter()
        .filter_map(|(key, result)| match result {
            Ok(data) => {
                if let Some(tables) = data.as_object() {
                    for (section, table) in tables {
                        if let Some(error) = table["error"].as_str() {
                            ui.colored_label(
                                ui.visuals().error_fg_color,
                                format!("{key} · {section}: {error}"),
                            );
                        }
                    }
                }
                Some((*key, data))
            }
            Err(error) => {
                ui.colored_label(ui.visuals().error_fg_color, format!("{key}: {error}"));
                None
            }
        })
        .collect()
}

fn merge_details(
    details: &[(SessionKey, &Value)],
    section: &str,
    identity: bool,
) -> (Vec<String>, db::Rows) {
    let mut columns = Vec::new();
    let mut rows = Vec::new();
    for &(key, value) in details {
        let entry = if matches!(section, "session_kv" | "process_kv") {
            if let Some((cols, rows)) = single_table(value, section) {
                let mut names = Vec::new();
                let mut values = Vec::new();
                for row in rows {
                    if let [name, value] = row.as_slice() {
                        names.push(db::text(name));
                        values.push(value.clone());
                    }
                }
                if names.is_empty() {
                    (cols, vec![])
                } else {
                    (names, vec![values])
                }
            } else {
                continue;
            }
        } else if let Some(entry) = db::read_table(&value[section]) {
            entry
        } else {
            continue;
        };
        let (mut cols, mut entries) = entry;
        if identity {
            for (field, number) in [
                ("SID", key.sid),
                ("SERIAL#", key.serial),
                ("INST_ID", key.instance),
                ("CON_ID", key.container),
            ] {
                if !cols.iter().any(|col| col == field) {
                    cols.push(field.into());
                    for row in &mut entries {
                        row.push(json!(number));
                    }
                }
            }
        }
        if columns.is_empty() {
            columns = cols;
        }
        rows.extend(entries);
    }
    (columns, rows)
}

enum Line {
    Group(String, Vec<SessionKey>, bool),
    Row(usize, bool),
}
fn group_value(cols: &[String], row: &[Value], group: &str) -> String {
    let value = db::cell(
        cols,
        row,
        if group == "PROGRAM_NAME" {
            "PROGRAM"
        } else {
            group
        },
    )
    .map(db::text)
    .unwrap_or_default();
    if value.trim().is_empty() {
        return "(none)".into();
    }
    if group == "PROGRAM_NAME" {
        value
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(&value)
            .to_owned()
    } else {
        value
    }
}
fn session_lines(
    cols: &[String],
    rows: &db::Rows,
    group: &str,
    collapsed: &BTreeSet<String>,
) -> Vec<Line> {
    let mut groups = BTreeMap::<String, Vec<usize>>::new();
    let keys: BTreeMap<_, _> = rows
        .iter()
        .enumerate()
        .filter_map(|(i, row)| SessionKey::read(cols, row).map(|key| (key, i)))
        .collect();
    let mut workers = BTreeMap::<usize, Vec<usize>>::new();
    for (i, row) in rows.iter().enumerate() {
        let n = |name| db::cell(cols, row, name).and_then(Value::as_i64);
        let coordinator = n("QC_SID")
            .zip(n("QC_INST_ID"))
            .zip(n("QC_SERIAL"))
            .and_then(|((sid, inst), serial)| {
                keys.iter()
                    .find(|(key, _)| key.sid == sid && key.instance == inst && key.serial == serial)
                    .map(|(_, i)| *i)
            });
        if let Some(coordinator) = coordinator.filter(|owner| *owner != i) {
            workers.entry(coordinator).or_default().push(i);
        } else {
            groups
                .entry(group_value(cols, row, group))
                .or_default()
                .push(i);
        }
    }
    let mut lines = Vec::new();
    for (name, heads) in groups {
        let opened = !collapsed.contains(&name);
        if !group.is_empty() {
            let group_keys = heads
                .iter()
                .flat_map(|i| std::iter::once(i).chain(workers.get(i).into_iter().flatten()))
                .filter_map(|i| SessionKey::read(cols, &rows[*i]))
                .collect();
            lines.push(Line::Group(name, group_keys, opened));
        }
        if opened || group.is_empty() {
            for i in heads {
                lines.push(Line::Row(i, false));
                if let Some(workers) = workers.get(&i) {
                    lines.extend(workers.iter().map(|i| Line::Row(*i, true)));
                }
            }
        }
    }
    lines
}

fn standard_grid(
    ui: &mut egui::Ui,
    id: &str,
    columns: &[String],
    rows: &db::Rows,
    sorts: &mut HashMap<String, (usize, bool)>,
    selected: Option<usize>,
    height: f32,
) -> editor_grid::TableInteraction {
    if rows.is_empty() && !columns.is_empty() {
        ui.label("No matching rows.");
    }
    editor_grid::render_table(ui, id, columns, rows, sorts, selected, height)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aggregates_wait_counts_with_distinct_sessions_and_excludes_idle() {
        let columns = [
            "INST_ID",
            "CON_ID",
            "SID",
            "SERIAL#",
            "EVENT",
            "WAIT_CLASS",
            "TOTAL_WAITS",
            "TIME_WAITED_MICRO",
        ];
        let data = db::table(
            &columns,
            vec![
                vec![
                    json!(1),
                    json!(2),
                    json!(3),
                    json!(4),
                    json!("lock"),
                    json!("Application"),
                    json!(2),
                    json!(1000),
                ],
                vec![
                    json!(1),
                    json!(2),
                    json!(5),
                    json!(6),
                    json!("lock"),
                    json!("Application"),
                    json!(3),
                    json!(2000),
                ],
                vec![
                    json!(1),
                    json!(2),
                    json!(3),
                    json!(4),
                    json!("idle"),
                    json!("Idle"),
                    json!(10),
                    json!(3000),
                ],
            ],
        );
        let result = wait_summary(&data, WaitSummary::ByWait, true);
        assert_eq!(result["rows"].as_array().unwrap().len(), 1);
        assert_eq!(result["rows"][0][4], 5);
        assert_eq!(result["rows"][0][7], 2);
    }
    #[test]
    fn long_ops_timer_is_scoped_to_an_idle_visible_single_session() {
        let key = SessionKey { instance: 1, sid: 42, serial: 2, container: 3 };
        let now = Instant::now();
        let mut state = State {
            detail: "long_ops".into(), snapshot_stale: false, long_ops_due: Some(now),
            selection: BTreeSet::from([key]), ..State::default()
        };
        assert_eq!(state.long_ops_wait(now), Some(Duration::ZERO));
        state.prefs.auto_refresh = false;
        assert_eq!(state.long_ops_wait(now), None);
        state.prefs.auto_refresh = true;
        state.detail_running = true;
        assert_eq!(state.long_ops_wait(now), None);
        state.detail_running = false;
        state.top = "locks".into();
        assert_eq!(state.long_ops_wait(now), None);
        state.top = "sessions".into();
        state.select([SessionKey { serial: 3, ..key }], false);
        assert_eq!(state.long_ops_wait(now), None);
    }

    #[test]
    fn empty_statement_cannot_follow_selection_even_with_same_generation() {
        let a = SessionKey { instance: 1, sid: 42, serial: 2, container: 3 };
        let b = SessionKey { instance: 2, ..a };
        let mut state = State { detail: "current_statement".into(), ..State::default() };
        let mut status = String::new();
        state.select([a], false);
        state.sql_session = Some(a);
        let old = state.sql_id;
        state.receive(Message::Sql(old, a, Ok(SqlInspection::default())), &mut status);
        assert!(state.sql.as_ref().unwrap().as_ref().unwrap().text.is_empty());
        state.select([b], false);
        assert!(state.sql.is_none());
        state.sql_session = Some(b);
        state.sql_running = true;
        state.receive(Message::Sql(state.sql_id, a, Ok(SqlInspection::default())), &mut status);
        assert!(state.sql_running && state.sql.is_none());
        state.receive(Message::Sql(state.sql_id, b, Ok(SqlInspection {
            text: "SELECT 42 FROM DUAL".into(), ..Default::default()
        })), &mut status);
        state.receive(Message::Sql(old, a, Ok(SqlInspection::default())), &mut status);
        assert_eq!(state.sql.unwrap().unwrap().text, "SELECT 42 FROM DUAL");
    }

    #[test]
    fn refreshed_sessions_reject_reused_sid_and_late_sql() {
        let mut state = State::default();
        let data = |serial| {
            db::table(
                &["INST_ID", "CON_ID", "SID", "SERIAL#", "TYPE"],
                vec![vec![
                    json!(1),
                    json!(3),
                    json!(108),
                    json!(serial),
                    json!("USER"),
                ]],
            )
        };
        let key = SessionKey {
            instance: 1,
            container: 3,
            sid: 108,
            serial: 42,
        };
        let refresh = |id, serial| Message::Snapshot(id, Ok(json!({"sessions":data(serial)})));
        let mut status = String::new();
        state.receive(refresh(0, 42), &mut status);
        state.select([key], false);
        assert!(state.valid_selection(key));
        let old_sql = state.sql_id;
        state.snapshot_id += 1;
        state.receive(refresh(1, 43), &mut status);
        assert!(state.selection.is_empty());
        assert!(!state.valid_selection(key));
        state.receive(refresh(0, 42), &mut status);
        state.receive(Message::Sql(old_sql, key, Err("obsolete".into())), &mut status);
        assert!(!state.valid_selection(key));
        assert!(state.sql.is_none());
        assert!(state.action_targets(SessionAction::CancelSql).is_empty());
    }

    #[test]
    fn cursor_refresh_requires_original_session_and_sql_id() {
        let key = SessionKey { instance: 1, container: 3, sid: 108, serial: 42 };
        let other = SessionKey { serial: 43, ..key };
        let mut state = State {
            detail: "open_cursors".into(),
            cursor_session: Some(key),
            cursor: Some("abc".into()),
            cursor_sql: true,
            sql: Some(Ok(SqlInspection::default())),
            ..State::default()
        };
        let detail = |id| Ok(json!({"open_cursors":db::table(&["SQL_ID"],vec![vec![json!(id)]])}));
        let mut status = String::new();
        let old = state.sql_id;
        state.receive(Message::Details(0, "open_cursors".into(), vec![(key, detail("abc"))]), &mut status);
        assert!(state.sql.is_some() && state.cursor_sql);
        state.details_id += 1;
        state.receive(Message::Details(0, "open_cursors".into(), vec![]), &mut status);
        assert_eq!(state.cursor_session, Some(key));
        state.receive(Message::Details(1, "open_cursors".into(), vec![
            (other, detail("abc")), (key, detail("xyz")),
        ]), &mut status);
        state.receive(Message::Sql(old, key, Ok(SqlInspection::default())), &mut status);
        assert!(state.cursor_session.is_none() && state.cursor.is_none());
        assert!(state.sql.is_none() && !state.cursor_sql);
    }

    #[tokio::test]
    async fn locks_and_waits54_resize_between_refreshes() {
        let (mut app, ctx) = super::super::tests::make_app();
        app.show_login_modal = false;
        let key = SessionKey {
            instance: 1,
            container: 3,
            sid: 101,
            serial: 42,
        };
        let sample = json!({
            "locks":db::table(&["INST_ID","CON_ID","SID","SERIAL#","BLOCK"],vec![vec![1.into(),3.into(),101.into(),42.into(),1.into()]]),
            "links":db::table(db::LINK_COLUMNS,vec![vec![1.into(),202.into(),71.into(),3.into(),1.into(),101.into(),42.into(),3.into(),"HR".into(),"EMP".into(),"TX".into()]]),
            "wait_events":db::table(&["INST_ID","CON_ID","SID","SERIAL#","EVENT","WAIT_CLASS","TOTAL_WAITS","TIME_WAITED_MICRO"],vec![vec![1.into(),3.into(),101.into(),42.into(),"new_wait".into(),"Application".into(),5.into(),12.into()]])
        });
        for pane in 0..3 {
            for ratio in [0.1, 0.5, 0.9] {
                for (height, lower) in [(620., false), (182., false), (182., true), (620., true)] {
                    let state = &mut app.workspace.session_browser;
                    state.prefs.internal_splits[pane] = ratio;
                    state.lower_pane[pane] = lower;
                    state.select([key], false);
                    state.wait_mode = WaitSummary::ByWait;
                    let compact = height < 200.;
                    let mut frame = |data: Value| {
                        app.workspace.session_browser.snapshot = Some(data.clone());
                        app.workspace.session_browser.details = vec![(key, Ok(data))];
                        let raw = egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(960., height),
                            )),
                            ..Default::default()
                        };
                        ctx.run_ui(raw, |ui| {
                            if pane < 2 {
                                app.render_lock_view(&ctx, ui, pane == 1)
                            } else {
                                app.render_waits_view(&ctx, ui)
                            }
                        })
                    };
                    frame(json!({})).textures_delta.clear();
                    frame(sample.clone()).textures_delta.clear();
                    let mut out = frame(sample.clone());
                    out.textures_delta.clear();
                    let visible = |needle: &str| {
                        out.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().contains(needle)&&s.clip_rect.contains(t.visual_bounding_rect().center())))
                    };
                    let label = if pane < 2 {
                        if lower { "Blocked locks" } else { "101" }
                    } else if lower {
                        "Wait Details"
                    } else {
                        "new_wait"
                    };
                    assert!(visible(label), "{pane} {height} {ratio} {label}");
                    if !compact {
                        assert!(visible(if pane < 2 {
                            "Blocking locks"
                        } else {
                            "Wait Details"
                        }));
                    }
                    assert_eq!(
                        app.workspace.session_browser.prefs.internal_splits[pane],
                        ratio
                    );
                }
            }
        }
    }

    #[tokio::test]
    async fn detail_panes_keep_selected_cursor_and_both_waits_reachable() {
        let (mut app, ctx) = super::super::tests::make_app();
        app.show_login_modal = false;
        app.workspace.open_tool(ActiveView::SessionBrowser);
        let key = SessionKey { instance: 1, container: 3, sid: 108, serial: 42 };
        let state = &mut app.workspace.session_browser;
        state.prefs.auto_refresh = false;
        state.select([key], false);
        state.cursor = Some("abc".to_owned());
        state.cursor_session = Some(key);
        state.sql = Some(Ok(SqlInspection { text: "SELECT 8765 FROM dual".into(), ..Default::default() }));
        state.details = vec![(key,Ok(json!({
            "open_cursors":db::table(&["SQL_ID"],vec![vec![json!("abc")]]),
            "current_waits":db::table(&["EVENT"],vec![vec![json!("waiting_now")]]),
            "waits":db::table(&["EVENT"],vec![vec![json!("wait_total")]]),
        })))];
        for (detail, first, second) in [
            ("open_cursors", "abc", "8765"),
            ("waits", "waiting_now", "wait_total"),
        ] {
            app.workspace.session_browser.detail = detail.to_owned();
            for (stacked, size) in [(false,[680.,480.]), (true,[680.,480.]), (true,[1440.,900.])] {
                for ratio in [0., 0.5, 1.] {
                    for lower in [false, true] {
                        let state = &mut app.workspace.session_browser;
                        state.prefs.vertical = stacked;
                        state.prefs.cursor_split = ratio;
                        state.prefs.wait_split = ratio;
                        state.cursor_sql = lower;
                        state.total_waits = lower;
                        refresh_frame(&mut app, &ctx, size, 1., vec![]);
                        let frame = refresh_frame(&mut app, &ctx, size, 1., vec![]);
                        let compact = stacked && size[0] == 680.;
                        let visible = |needle: &str| frame.shapes.iter().any(|shape|
                            matches!(&shape.shape,egui::Shape::Text(t) if t.galley.text().contains(needle)
                                && shape.clip_rect.contains(t.visual_bounding_rect().center())));
                        for (check, label) in [(!compact || !lower,first), (!compact || lower,second)] {
                            if check {
                                assert!(visible(label), "{label}, {stacked}, {size:?}, {lower}, {ratio}");
                            }
                        }
                    }
                }
            }
        }
    }

fn refresh_frame(
    app: &mut VoadApp,
    ctx: &egui::Context,
    size: [f32; 2],
    scale: f32,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let mut raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size.into())),
        events,
        ..Default::default()
    };
    raw.viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .native_pixels_per_point = Some(scale);
    let mut out = ctx.run_ui(raw, |ui| app.render_ui(ui));
    out.textures_delta.clear();
    out
}

// Use the painted grip as the pointer target. Check the visible SQL, not just preferences.
fn drag_while_refreshing(app: &mut VoadApp, ctx: &egui::Context, scale: f32, needle: &str) {
    let small = [680., 480.];
    let mut render = |size, events| refresh_frame(app, ctx, size, scale, events);
    for _ in 0..2 {
        render(small, vec![]);
    }
    let out = render(small, vec![]);
    let point = out
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Rect(rect) if rect.rect.size() == egui::vec2(48., 3.) => {
                Some(rect.rect.center())
            }
            _ => None,
        })
        .expect("horizontal splitter");
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    render(
        small,
        vec![egui::Event::PointerMoved(point), button(point, true)],
    );
    let dest = point + egui::vec2(0., 110.);
    render(small, vec![egui::Event::PointerMoved(dest)]);
    render([900., 600.], vec![egui::Event::PointerMoved(dest)]);
    render(small, vec![egui::Event::PointerMoved(dest)]);
    render(small, vec![button(dest, false)]);
    let final_frame = render(small, vec![]);
    let state = &app.workspace.session_browser;
    assert!(state.prefs.split[1] > 0.51, "grip failed at {scale}x");
    assert!(state.snapshot_request.is_some() && state.sql_running);
    for text in [needle, "Current Statement", "Refreshing"] {
        assert!(final_frame.shapes.iter().any(|s| matches!(&s.shape,egui::Shape::Text(t)
                if t.galley.text().contains(text) && s.clip_rect.contains(t.visual_bounding_rect().center()))),"{text} at {scale}x");
    }
    println!(
        "Session Browser scale={scale} split={:.3} pending=true sql_visible=true",
        state.prefs.split[1]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires the disposable VOAD_TEST_ORACLE fixture"]
async fn oracle_session_resize_during_refresh() -> anyhow::Result<()> {
    use crate::db::editor;
    use tokio::time::{sleep, timeout};
    let (mut app, ctx) = super::super::tests::make_app();
    let request = super::super::tests::oracle_request;
    let monitor = app.sessions.connect(request()?).await?;
    let target = app.sessions.connect(request()?).await?;
    let reader = app.sessions.get(&monitor.session_id).await?;
    let source = app.sessions.get(&target.session_id).await?;
    let sid = source
        .backend
        .execute_statement(
            "SELECT TO_NUMBER(SYS_CONTEXT('USERENV','SID')) FROM dual",
            1,
        )
        .await?
        .rows[0][0]
        .as_i64()
        .unwrap();
    source
        .backend
        .execute_statement("SELECT 7623 AS probe FROM dual", 1)
        .await?;
    app.select_connection(Some(monitor.session_id.clone()), "VOAD_QA");
    app.active_sessions.push(monitor);
    app.show_login_modal = false;
    app.workspace.open_tool(ActiveView::SessionBrowser);
    let state = &mut app.workspace.session_browser;
    state.prefs.auto_refresh = false;
    state.prefs.vertical = true;
    state.prefs.fetch_details = true;
    state.detail = "current_statement".into();
    let snapshot = reader.backend.browser_snapshot(&state.request()).await?;
    state.receive(Message::Snapshot(0, Ok(snapshot)), &mut String::new());
    let (cols, rows) = state.session_table.as_deref().unwrap();
    let key = rows
        .iter()
        .filter_map(|r| SessionKey::read(cols, r))
        .find(|k| k.sid == sid)
        .unwrap();
    state.select([key], false);
    let initial = reader.backend.browser_sql(key, false, None).await?;
    assert!(initial.text.contains("7623"));
    state.sql_session = Some(key);
    state.sql = Some(Ok(initial));
    source
        .backend
        .execute_statement("SELECT 8642 AS probe FROM dual", 1)
        .await?;

    // Pause a read while it owns the monitor socket until both refresh commands
    // have run on the UI. No server-side lock or change to the monitored session.
    let (started, ready) = tokio::sync::oneshot::channel();
    let (release, wait) = std::sync::mpsc::channel();
    let hold = tokio::spawn(async move {
        let mut signal = Some(started);
        let (_tx, cancel) = tokio::sync::watch::channel(false);
        reader
            .backend
            .execute_editor(
                "SELECT 1 FROM dual",
                &editor::Settings::default(),
                cancel,
                &mut move |_| {
                    if let Some(signal) = signal.take() {
                        let _ = signal.send(());
                        let _ = wait.recv_timeout(Duration::from_secs(15));
                    }
                },
            )
            .await
    });
    timeout(Duration::from_secs(10), ready).await??;
    let key_event = |key| {
        [true, false]
            .map(|pressed| egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            })
            .to_vec()
    };
    let before = app.workspace.session_browser.sql_id;
    for _ in 0..2 {
        for key in [Key::F5, Key::F6] {
            refresh_frame(&mut app, &ctx, [680., 480.], 1., key_event(key));
        }
    }
    assert_eq!(app.workspace.session_browser.snapshot_id, 1);
    assert_eq!(app.workspace.session_browser.sql_id, before + 1);
    drag_while_refreshing(&mut app, &ctx, 1.25, "7623");
    release.send(())?;
    hold.await??;
    timeout(Duration::from_secs(25), async {
        loop {
            app.poll_async(&ctx);
            let state = &app.workspace.session_browser;
            if state.snapshot_request.is_none() && !state.sql_running {
                break;
            }
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await?;
    let state = &app.workspace.session_browser;
    assert!(state.refresh_error.is_none());
    assert_eq!(state.selection.first(), Some(&key));
    assert!(
        state
            .sql
            .as_ref()
            .unwrap()
            .as_ref()
            .unwrap()
            .text
            .contains("8642")
    );
    println!("XE refresh finished on the original session, new statement visible");

    let state = &mut app.workspace.session_browser;
    state.detail = "open_cursors".into();
    state.reset_details();
    for full in [false, true] {
        app.workspace.session_browser.cursor_full_grid = full;
        app.load_session_detail(&ctx);
        timeout(Duration::from_secs(20), async {
            while app.workspace.session_browser.detail_running {
                app.poll_async(&ctx);
                sleep(Duration::from_millis(5)).await;
            }
        }).await?;
        let state = &app.workspace.session_browser;
        let data = state.details.iter().find(|(session, _)| *session == key)
            .expect("selected session").1.as_ref().unwrap();
        let (cols, rows) = db::read_table(&data["open_cursors"]).unwrap();
        let id = rows.iter().find_map(|row| {
            if db::cell(&cols, row, "SQL_TEXT")?.as_str()?.contains("8642") {
                cursor_key(&cols,row)
            } else {
                None
            }
        }).expect("monitored cursor").to_owned();
        if !full {
            app.inspect_session_sql(&ctx, Some((key, id.clone())));
            timeout(Duration::from_secs(20), async {
                while app.workspace.session_browser.sql_running {
                    app.poll_async(&ctx);
                    sleep(Duration::from_millis(5)).await;
                }
            }).await?;
        }
        let state = &app.workspace.session_browser;
        assert_eq!(state.cursor_session, Some(key));
        assert_eq!(state.cursor.as_deref(), Some(id.as_str()));
        assert!(state.sql.as_ref().unwrap().as_ref().unwrap().text.contains("8642"));
        println!("XE Open Cursors, full={full}, selection and text retained");
    }
    Ok(())
}

    #[tokio::test]
    async fn native_compact_stacked_sessions_and_sql_remain_visible() {
        let (mut app, ctx) = super::super::tests::make_app();
        app.show_login_modal = false;
        app.workspace.open_tool(ActiveView::SessionBrowser);
        let state = &mut app.workspace.session_browser;
        state.prefs.auto_refresh = false;
        state.prefs.vertical = true;
        state.prefs.fetch_details = true;
        state.detail = "current_statement".into();
        let key = SessionKey {
            instance: 1,
            container: 3,
            sid: 108,
            serial: 42,
        };
        let data = db::table(
            &[
                "INST_ID", "CON_ID", "SID", "SERIAL#", "TYPE", "USERNAME", "PROGRAM",
            ],
            vec![vec![
                json!(1),
                json!(3),
                json!(108),
                json!(42),
                json!("USER"),
                json!("QA_USER"),
                json!("App"),
            ]],
        );
        state.receive(
            Message::Snapshot(0, Ok(json!({"sessions":data}))),
            &mut String::new(),
        );
        state.select([key], false);
        state.sql = Some(Ok(SqlInspection {
            sql_id: "sample".into(),
            previous: false,
            child: Some(0),
            text: "SELECT 704\nFROM DUAL\nWHERE 1=1".into(),
            plan: String::new(),
            information: Value::Null,
        }));
        for split in [0., 0.5, 1.] {
            app.workspace.session_browser.prefs.split[1] = split;
            for pass in 0..3 {
                let mut frame = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(680., 480.),
                        )),
                        ..Default::default()
                    },
                    |ui| app.render_ui(ui),
                );
                frame.textures_delta.clear();
                if pass < 2 {
                    continue;
                }
                for needle in ["QA_USER", "SQL actions", "704", "Current Statement"] {
                    let found=frame.shapes.iter().any(|shape| matches!(&shape.shape,egui::Shape::Text(text)
                        if text.galley.text().contains(needle) && shape.clip_rect.contains(text.visual_bounding_rect().center())));
                    assert!(found, "{needle} clipped at {split}");
                }
            }
        }
        for scale in [1., 1.25, 1.5, 2.] {
            let state = &mut app.workspace.session_browser;
            state.prefs.split[1] = 0.5;
            state.snapshot_request = Some(state.request());
            state.sql_running = true;
            drag_while_refreshing(&mut app, &ctx, scale, "704");
        }
    }

    #[test]
    fn stale_filters_and_monitor_identity_disable_actions() {
        let cols = ["INST_ID", "CON_ID", "SID", "SERIAL#", "TYPE"];
        let data = db::table(
            &cols,
            vec![
                vec![json!(1), json!(3), json!(4), json!(5), json!("USER")],
                vec![json!(1), json!(3), json!(8), json!(9), json!("USER")],
            ],
        );
        let mut state = State::default();
        state.receive(
            Message::Snapshot(
                0,
                Ok(json!({"sessions":data,"monitor_sid":4,"local_instance":1})),
            ),
            &mut String::new(),
        );
        state.select(
            [
                SessionKey {
                    instance: 1,
                    container: 3,
                    sid: 4,
                    serial: 5,
                },
                SessionKey {
                    instance: 1,
                    container: 3,
                    sid: 8,
                    serial: 9,
                },
            ],
            false,
        );
        assert_eq!(state.action_targets(SessionAction::Kill).len(), 1);
        state.receive(
            Message::Snapshot(0, Err("restricted".into())),
            &mut String::new(),
        );
        assert!(state.action_targets(SessionAction::Kill).is_empty());
    }
    #[test]
    fn locks_distinguish_held_requested_and_names() {
        assert!(LockFilter::Blocking.matches(1, 0));
        assert!(!LockFilter::Blocking.matches(0, 6));
        assert!(LockFilter::Blocked.matches(0, 6));
        let mut rows = vec![vec![json!(0), json!(6)]];
        translate_lock_modes(&["MODE_HELD".into(), "MODE_REQUESTED".into()], &mut rows);
        assert_eq!(rows[0][1], "Exclusive (6)");
    }
}
