use super::editor_grid::FetchState;
use super::*;
use crate::db::editor::{Outcome, Page, Settings};
use chrono::{DateTime, Local};
use tokio::sync::watch;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Status {
    Queued,
    Running,
    Fetching,
    CancelPending,
    Finished,
    Cancelled,
    Error,
}

impl Status {
    fn label(self) -> &'static str {
        match self {
            Self::Queued => "Queued",
            Self::Running => "Running",
            Self::Fetching => "Fetching",
            Self::CancelPending => "Cancel pending",
            Self::Finished => "Finished",
            Self::Cancelled => "Cancelled",
            Self::Error => "Error",
        }
    }
    fn active(self) -> bool {
        matches!(
            self,
            Self::Queued | Self::Running | Self::Fetching | Self::CancelPending
        )
    }
}

pub(super) struct Job {
    id: u64,
    pub(super) editor: usize,
    source: Option<diagnostics::Source>,
    independent: bool,
    trace: bool,
    database: String,
    sql: String,
    kind: &'static str,
    status: Status,
    started: DateTime<Local>,
    stopped: Option<DateTime<Local>>,
    clock: Instant,
    elapsed_ms: u64,
    rows: u64,
    error: String,
    cancel: watch::Sender<bool>,
    editable_table: Option<String>,
}

impl Job {
    fn cancel(&mut self) {
        if self.status.active() && self.status != Status::CancelPending {
            self.status = Status::CancelPending;
            self.cancel.send_replace(true);
        }
    }
    fn elapsed(&self) -> u64 {
        if self.status.active() {
            self.clock.elapsed().as_millis() as u64
        } else {
            self.elapsed_ms
        }
    }
}

pub(super) enum Event {
    Running,
    Page(Page),
    Done(anyhow::Result<Outcome>),
    Script(Result<ScriptExecutionResult, String>, bool),
}

pub(super) struct Viewer {
    pub(super) threaded: bool,
    transaction_queue: Arc<tokio::sync::Semaphore>,
    serial: u64,
    jobs: Vec<Job>,
    selected: Option<u64>,
    errors: bool,
    filter: String,
    active_only: bool,
    confirm_stop: Option<u64>,
}

impl Default for Viewer {
    fn default() -> Self {
        Self {
            threaded: false,
            transaction_queue: Arc::new(tokio::sync::Semaphore::new(1)),
            serial: 0,
            jobs: Vec::new(),
            selected: None,
            errors: false,
            filter: String::new(),
            active_only: false,
            confirm_stop: None,
        }
    }
}

impl Viewer {
    pub(super) fn foreground(&self) -> Option<&Job> {
        self.jobs
            .iter()
            .find(|j| !j.independent && j.status.active())
    }

    pub(super) fn reserve_transaction(&self) -> Option<tokio::sync::OwnedSemaphorePermit> {
        if self.blocking() {
            return None;
        }
        self.transaction_queue.clone().try_acquire_owned().ok()
    }

    pub(super) fn blocking(&self) -> bool {
        self.foreground().is_some() || self.confirm_stop.is_some()
    }

    pub(super) fn escape(&mut self, editor: usize, policy: editor_prefs::EscapePolicy) {
        let Some(job) = self
            .jobs
            .iter_mut()
            .find(|job| job.editor == editor && job.status.active() && job.status!=Status::CancelPending)
        else {
            return;
        };
        match policy {
            editor_prefs::EscapePolicy::Never => (),
            editor_prefs::EscapePolicy::Always => job.cancel(),
            editor_prefs::EscapePolicy::Prompt => self.confirm_stop = Some(job.id),
        }
    }

    pub(super) fn progress(&mut self, ctx: &egui::Context, policy: editor_prefs::EscapePolicy) {
        if let Some(id) = self.confirm_stop {
            self.confirm_stop = None;
            let Some(job) = self
                .jobs
                .iter_mut()
                .find(|job| job.id == id && job.status.active())
            else {
                return;
            };
            let escape = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
            egui::Modal::new(egui::Id::unique("confirm-query-stop")).show(ctx, |ui| {
                ui.strong(format!("Stop query #{id}?"));
                ui.horizontal(|ui| {
                    if ui.button("Stop query").clicked() {
                        job.cancel();
                    } else if !ui.button("Keep running").clicked() && !escape {
                        self.confirm_stop = Some(id);
                    }
                });
            });
            return;
        }
        let Some(job) = self
            .jobs
            .iter_mut()
            .find(|j| !j.independent && j.status.active())
        else {
            return;
        };
        let escape = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        egui::Modal::new(egui::Id::unique("foreground-query")).show(ctx, |ui| {
            ui.set_min_width(250.);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.strong(format!("{} · {}", job.kind, job.status.label()));
            });
            ui.label(format!(
                "{} rows   ·   {:.1} s",
                job.rows,
                job.elapsed() as f64 / 1000.
            ));
            if ui
                .add_enabled(
                    job.status != Status::CancelPending,
                    egui::Button::new("Stop"),
                )
                .clicked()
            {
                job.cancel();
            } else if escape && job.status != Status::CancelPending {
                match policy {
                    editor_prefs::EscapePolicy::Never => (),
                    editor_prefs::EscapePolicy::Always => job.cancel(),
                    editor_prefs::EscapePolicy::Prompt => self.confirm_stop = Some(job.id),
                }
            }
        });
        ctx.request_repaint_after(Duration::from_millis(100));
    }

    pub(super) fn is_running(&self, editor: usize) -> bool {
        self.jobs
            .iter()
            .any(|job| job.editor == editor && job.status.active())
    }

    pub(super) fn editor_status(&self, editor: usize) -> Option<(&'static str, u64)> {
        self.jobs
            .iter()
            .rev()
            .find(|j| j.editor == editor && j.status.active())
            .map(|j| (j.status.label(), j.elapsed()))
    }

    pub(super) fn cancel_all(&mut self) {
        self.confirm_stop = None;
        for job in &mut self.jobs {
            job.cancel();
        }
    }

    pub(super) fn cancel_editor(&mut self, editor: usize) {
        if let Some(job) = self
            .jobs
            .iter_mut()
            .rev()
            .find(|job| job.editor == editor && job.status.active())
        {
            job.cancel();
        }
    }

    pub(super) fn receive(
        &mut self,
        tabs: &mut [EditorTab],
        status_text: &mut String,
        id: u64,
        event: Event,
        visible: Option<usize>,
    ) -> Option<String> {
        let Some(job) = self
            .jobs
            .iter_mut()
            .find(|job| job.id == id && job.status.active())
        else {
            return None;
        };
        // Retain job history after close, but never deliver it to a replacement worksheet.
        let tab = tabs
            .iter_mut()
            .find(|tab| tab.id == job.editor && tab.tools.query_id == id);
        let mut reload = None;
        if matches!(event, Event::Done(_) | Event::Script(..)) && self.confirm_stop == Some(id) {
            self.confirm_stop = None;
        }
        match event {
            Event::Running => {
                if job.status == Status::Queued {
                    job.status = Status::Running;
                }
            }
            Event::Page(page) => {
                if job.status == Status::CancelPending {
                    return None;
                }
                job.status = Status::Fetching;
                job.rows += page.rows.len() as u64;
                if let Some(tab) = tab {
                    if let Some(query) = &mut tab.last_query {
                        query.rows.extend(page.rows);
                        query.rows_affected = job.rows;
                    } else {
                        tab.last_query = Some(QueryResult {
                            columns: page.columns,
                            rows: page.rows,
                            rows_affected: job.rows,
                            elapsed_ms: page.first_ms,
                            statement_type: "SELECT".into(),
                            message: String::new(),
                            dbms_output: vec![],
                            auto_trace: vec![],
                            warnings: vec![],
                            editable_table: job.editable_table.clone(),
                        });
                        tab.reveal_query(true, job.trace);
                    }
                    tab.tools.grid_fetch = if page.more {
                        FetchState::Fetching
                    } else {
                        FetchState::Complete
                    };
                }
            }
            Event::Done(result) => {
                job.stopped = Some(Local::now());
                job.elapsed_ms = job.clock.elapsed().as_millis() as u64;
                let message = match result {
                    Ok(outcome) => {
                        let completed_after_stop = job.status == Status::CancelPending
                            && !outcome.cancelled
                            && matches!(job.kind, "Statement" | "DDL" | "PL/SQL");
                        job.status = if outcome.cancelled {
                            Status::Cancelled
                        } else {
                            Status::Finished
                        };
                        job.rows = job.rows.max(outcome.rows_affected);
                        if let Some(tab) = tab {
                            if let Some(result) = &mut tab.last_query {
                                if tab.tools.grid_fetch == FetchState::Fetching {
                                    // Stop can race with a final page that the UI already discarded.
                                    tab.tools.grid_fetch = FetchState::Stopped;
                                    result.editable_table = None;
                                    tab.tools.grid_reload = None;
                                }
                                result.elapsed_ms = outcome.elapsed_ms;
                                result.message = outcome.message.clone();
                                result.dbms_output = outcome.dbms_output;
                                result.auto_trace = outcome.trace;
                            } else {
                                if !outcome.cancelled {
                                    tab.reveal_query(false, job.trace);
                                }
                                tab.last_query = Some(QueryResult {
                                    columns: vec![],
                                    rows: vec![],
                                    rows_affected: outcome.rows_affected,
                                    elapsed_ms: outcome.elapsed_ms,
                                    statement_type: job.kind.into(),
                                    message: outcome.message.clone(),
                                    dbms_output: outcome.dbms_output,
                                    auto_trace: outcome.trace,
                                    warnings: vec![],
                                    editable_table: None,
                                });
                            }
                            if let Some(sql) = tab.tools.grid_reload.take()
                                && visible == Some(job.editor)
                                && !outcome.cancelled
                            {
                                reload = Some(sql);
                            }
                        }
                        if completed_after_stop {
                            format!(
                                "{} · Stop arrived too late. Check the transaction.",
                                outcome.message
                            )
                        } else {
                            outcome.message
                        }
                    }
                    Err(error) => {
                        job.status = Status::Error;
                        let offset = if job.editable_table.is_none() {
                            crate::db::editor::statement_offset(&error)
                        } else {
                            None
                        };
                        let disconnected = crate::db::oracle_thin::session_lost(&error);
                        let mut error = crate::db::editor::execution_error(&error);
                        if let Some(tab) = tab {
                            tab.tools.grid_reload = None;
                            if tab.tools.grid_fetch == FetchState::Fetching {
                                tab.tools.grid_fetch = FetchState::Failed;
                                error =
                                    format!("Partial result · {} rows received. {error}", job.rows);
                                if let Some(result) = &mut tab.last_query {
                                    result.editable_table = None;
                                    result.elapsed_ms = job.elapsed_ms;
                                    result.message.clone_from(&error);
                                }
                                tab.diagnostic("Fetch", error.clone(), None);
                            } else if disconnected {
                                tab.diagnostic("Connection", error.clone(), None);
                            } else {
                                let source = job
                                    .source
                                    .filter(|at| at.still_matches(&tab.sql, &job.sql))
                                    .map(|at| at.with_offset(&tab.sql, &job.sql, offset));
                                tab.diagnostic("Execution", error.clone(), source);
                            }
                        }
                        job.error.clone_from(&error);
                        error
                    }
                };
                *status_text = message;
            }
            Event::Script(result, cancelled) => {
                job.stopped = Some(Local::now());
                job.elapsed_ms = job.clock.elapsed().as_millis() as u64;
                match result {
                    Ok(report) => {
                        job.rows = report.statements.iter().map(|row| row.rows_affected).sum();
                        job.status = if cancelled {
                            Status::Cancelled
                        } else if report.error_count == 0 {
                            Status::Finished
                        } else {
                            Status::Error
                        };
                        job.error = report
                            .statements
                            .iter()
                            .filter(|s| !s.ok && !s.cancelled)
                            .map(|s| s.message.as_str())
                            .collect::<Vec<_>>()
                            .join("\n");
                        if let Some(tab) = tab {
                            tab.last_script = Some(report);
                            tab.reveal(EditorBottomTab::ScriptOutput);
                        }
                    }
                    Err(error) => {
                        job.status = Status::Error;
                        job.error = error.clone();
                        if let Some(tab) = tab {
                            tab.diagnostic("Script", error, None);
                        }
                    }
                }
                *status_text = job.status.label().into();
            }
        }
        reload
    }

    pub(super) fn render(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) -> Option<usize> {
        ui.horizontal(|ui| {
            ui.add(
                theme::text_field(&mut self.filter)
                    .hint_text("SQL contains…")
                    .desired_width(180.),
            );
            ui.checkbox(&mut self.active_only, "Running only");
            if ui.button("Clear finished").clicked() {
                self.jobs.retain(|j| j.status.active());
            }
        });
        let needle = self.filter.to_lowercase();
        let cols = [
            "Database",
            "Status",
            "Start Time",
            "Stop Time",
            "Execution Time",
            "Type",
            "Rows Processed",
            "SQL",
        ];
        let widths = [185., 106., 100., 100., 93., 59., 90., 320.];
        egui::ScrollArea::horizontal().show(ui, |ui| {
            let visible: Vec<_> = self
                .jobs
                .iter()
                .enumerate()
                .filter(|(_, j)| {
                    (!self.active_only || j.status.active())
                        && j.sql.to_lowercase().contains(&needle)
                })
                .map(|(i, _)| i)
                .collect();
            let mut table = design::table(ui)
                .id_salt("editor_jobs")
                .resizable(true)
                .max_scroll_height(100.);
            for width in widths {
                table = table.column(egui_extras::Column::initial(width).clip(true));
            }
            table
                .header(28., |mut row| {
                    for col in cols {
                        row.col(|ui| {
                            ui.label(egui::RichText::new(col).font(theme::heading_font(11.5)));
                        });
                    }
                })
                .body(|body| {
                    body.rows(25., visible.len(), |mut row| {
                        let job = &self.jobs[visible[row.index()]];
                        row.set_selected(self.selected == Some(job.id));
                        for column in 0..cols.len() {
                            row.col(|ui| {
                                if !ui.is_rect_visible(ui.max_rect()) {
                                    return;
                                }
                                let value = match column {
                                    0 => job.database.clone(),
                                    1 => job.status.label().into(),
                                    2 => job.started.format("%H:%M:%S").to_string(),
                                    3 => job
                                        .stopped
                                        .map(|t| t.format("%H:%M:%S").to_string())
                                        .unwrap_or_default(),
                                    4 => format!("{} msecs", job.elapsed()),
                                    5 => job.kind.into(),
                                    6 => job.rows.to_string(),
                                    _ => job.sql.lines().next().unwrap_or_default().into(),
                                };
                                let mut label = egui::RichText::new(value);
                                if column == 1 {
                                    let palette = theme::ThemeTokens::of(ui);
                                    label = label.color(match job.status {
                                        Status::Finished => palette.success_text(),
                                        Status::Error => palette.destructive,
                                        Status::CancelPending | Status::Cancelled => {
                                            palette.warning_text()
                                        }
                                        Status::Running | Status::Fetching => palette.info,
                                        Status::Queued => palette.text_muted,
                                    });
                                }
                                let response = ui.add(
                                    egui::Label::new(label)
                                        .truncate()
                                        .sense(egui::Sense::click()),
                                );
                                if response.clicked() || response.secondary_clicked() {
                                    self.selected = Some(job.id);
                                }
                                response.context_menu(|ui| {
                                    if ui.button("Copy SQL").clicked() {
                                        ui.ctx().copy_text(job.sql.clone());
                                        ui.close();
                                    }
                                    if ui.button("Show SQL").clicked() {
                                        self.selected = Some(job.id);
                                        self.errors = false;
                                        ui.close();
                                    }
                                    if ui.button("Show Error").clicked() {
                                        self.selected = Some(job.id);
                                        self.errors = true;
                                        ui.close();
                                    }
                                });
                            });
                        }
                    })
                });
        });
        if self.jobs.iter().any(|j| j.status.active()) {
            ctx.request_repaint_after(Duration::from_millis(150));
        }
        let Some(job) = self
            .jobs
            .iter_mut()
            .find(|job| Some(job.id) == self.selected)
        else {
            return None;
        };
        let mut open = None;
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.errors, false, "SQL");
            ui.selectable_value(&mut self.errors, true, "Error");
            if ui
                .add_enabled(
                    job.status.active() && job.status != Status::CancelPending,
                    egui::Button::new("Cancel Query"),
                )
                .clicked()
            {
                job.cancel();
            }
            if ui.button("Go to Editor").clicked() {
                open = Some(job.editor);
            }
        });
        egui::ScrollArea::both()
            .id_salt("query_viewer_detail")
            .show(ui, |ui| {
                ui.monospace(if self.errors { &job.error } else { &job.sql });
            });
        open
    }
}

impl VoadApp {
    pub(super) fn launch_editor_job(
        &mut self,
        ctx: &egui::Context,
        sql: String,
        bindings: Vec<oracle_rs::Value>,
        script: bool,
        substitutions: std::collections::BTreeMap<String, String>,
    ) {
        let Some(sid) = self.active_session_id.clone() else {
            self.show_login_modal = true;
            return;
        };
        let label = self
            .active_session()
            .map(|s| s.alias.clone())
            .unwrap_or_default();
        let (statement, editable_table) = if script {
            (sql.clone(), None)
        } else {
            editor_grid::editable_sql(&sql, &self.workspace.editor_schema)
        };
        let caret = editor_tools::cursor_range(ctx, self.editor_id()).map_or(0, |r| r.start);
        let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
        let editor = tab.id;
        let viewer = &mut self.workspace.query_viewer;
        if viewer.is_running(editor) || viewer.blocking() {
            self.workspace.status_text = "Statement already running.".into();
            return;
        }
        let (sender, mut cancel) = watch::channel(false);
        viewer.serial += 1;
        let id = viewer.serial;
        if viewer.jobs.len() >= 200
            && let Some(index) = viewer.jobs.iter().position(|j| !j.status.active())
        {
            viewer.jobs.remove(index);
        }
        let kind = if script {
            "Script"
        } else {
            match sql_engine::strip_leading_comments(&sql)
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_uppercase()
                .as_str()
            {
                "SELECT" | "WITH" => "Select",
                "BEGIN" | "DECLARE" => "PL/SQL",
                "CREATE" | "ALTER" | "DROP" => "DDL",
                _ => "Statement",
            }
        };
        let independent = viewer.threaded
            && !script
            && editable_table.is_none()
            && kind == "Select"
            && crate::db::editor::independent_read(&statement);
        viewer.jobs.push(Job {
            source: if script {
                None
            } else {
                diagnostics::Source::locate(&tab.sql, &sql, caret)
            },
            independent,
            trace: tab.tools.trace_enabled,
            id,
            editor,
            database: label.clone(),
            sql: sql.clone(),
            kind,
            status: Status::Queued,
            started: Local::now(),
            stopped: None,
            clock: Instant::now(),
            elapsed_ms: 0,
            rows: 0,
            error: String::new(),
            cancel: sender,
            editable_table: editable_table.clone(),
        });
        tab.tools.grid_sql = if editable_table.is_some() {
            Some(sql.clone())
        } else {
            None
        };
        viewer.selected = Some(id);
        tab.tools.query_id = id;
        tab.tools.explain_request += 1;
        tab.tools.diagnostics.clear();
        tab.messages.clear();
        tab.last_query = None;
        tab.tools.dismiss_completion();

        tab.tools.grid_fetch = FetchState::Complete;
        tab.tools.grid_row = 0;
        tab.tools.grid_col = 0;
        tab.tools.grid_jump = None;
        tab.tools.grid_view = Default::default();
        tab.tools.grid_anchor = None;
        tab.tools.grid_analysis = Default::default();
        tab.tools.grid_print = None;
        tab.tools.grid_order = None;
        if script {
            tab.reveal(EditorBottomTab::ScriptOutput);
            tab.last_script = None;
        }
        self.workspace.status_text = "Statement processing…".into();
        let schema = self.workspace.editor_schema.clone();
        let queue = viewer.transaction_queue.clone();
        let settings = Settings {
            worker_schema: independent.then_some(schema),
            bindings,
            dbms_output: tab.tools.dbms_output_enabled,
            auto_trace: tab.tools.trace_enabled,
            auto_commit: self.options.auto_commit,
            substitutions,
            script_path: tab.tools.file_path.as_deref().map(std::path::PathBuf::from),
        };
        let (sessions, tx, store, ctx) = (
            self.sessions.clone(),
            self.tx.clone(),
            self.store.clone(),
            ctx.clone(),
        );
        let replace_binds=self.options.spool_bind_values&&!script;
        let spool_enabled = self.options.spool_sql_to_screen || self.options.spool_sql_to_file;
        self.rt.spawn(async move {
            let send=|event| {
                let _=tx.send(AsyncMsg::Workspace(sid.clone(),WorkspaceMsg::QueryJob(id,event)));
                ctx.request_repaint();
            };
            let _permit=if independent {None}else {
                tokio::select! {
                    permit=queue.acquire_owned()=>permit.ok(),
                    cancelled=async {cancel.wait_for(|flag|*flag).await.is_ok()}=>{
                        if cancelled {send(Event::Done(Ok(Outcome::cancelled())));}
                        return;
                    }
                }
            };
            if *cancel.borrow() {send(Event::Done(Ok(Outcome::cancelled())));return;}
            send(Event::Running);
            let start=Instant::now();
            let mut fetched=0usize;
            let (event,success)=match sessions.get(&sid).await {
                Ok(live) if script => {
                    let (report,cancelled)=crate::db::editor::run_script(live.backend.as_ref(),&sql,&settings,cancel).await;
                    let success=!cancelled && report.error_count==0;
                    (Event::Script(Ok(report),cancelled),success)
                }
                Ok(live)=> {
                    let result=live.backend.execute_editor(&statement,&settings,cancel,&mut |page|{fetched+=page.rows.len();send(Event::Page(page))}).await;
                    let success=result.as_ref().is_ok_and(|r|!r.cancelled);
                    (Event::Done(result),success)
                }
                Err(error)=>(Event::Done(Err(error)),false),
            };
            if success {let _=store.add_sql_recall(&sql,&label,start.elapsed().as_millis() as u64,"OK",None);}
            tracing::info!(target:"voad::editor",job=id,kind,success,elapsed_ms=start.elapsed().as_millis() as u64,"Editor execution ended");
            let spool_status = match &event {
                Event::Done(Ok(result)) if result.cancelled => "CANCELLED",
                Event::Script(_, true) => "CANCELLED",
                _ if success => "OK",
                _ => "ERROR",
            };
            let spool_error = if spool_enabled {
                let rows=match &event{
                    Event::Done(Ok(r))=>format!("{} rows",if fetched>0{fetched as u64}else{r.rows_affected}),
                    Event::Script(Ok(r),_)=>format!("{} rows",r.statements.iter().map(|s|s.row_count.max(s.rows_affected as usize)).sum::<usize>()),
                    _=>String::new()
                };
                let text=if replace_binds{crate::db::monitor::substitute(&sql,&settings.bindings)}else{sql.clone()};
                store.add_spool(&label, &text, start.elapsed().as_millis() as u64, spool_status, &rows)
                    .err()
            } else { None };
            send(event);
            if let Some(error) = spool_error {
                let _ = tx.send(AsyncMsg::Workspace(sid, WorkspaceMsg::SpoolError(editor, id, error.to_string())));
                ctx.request_repaint();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::oracle_request;
    use super::*;
    use serde_json::json;

    async fn finish_job(app: &mut VoadApp, ctx: &egui::Context, editor: usize) {
        tokio::time::timeout(Duration::from_secs(10), async {
            while app.workspace.query_viewer.is_running(editor) {
                tokio::time::sleep(Duration::from_millis(8)).await;
                app.poll_async(ctx);
            }
        })
        .await
        .unwrap();
    }

    fn frame(app: &mut VoadApp, ctx: &egui::Context, key: Option<egui::Key>) -> egui::FullOutput {
        sized_frame(app, ctx, key, egui::vec2(1440., 900.))
    }

    fn sized_frame(
        app: &mut VoadApp,
        ctx: &egui::Context,
        key: Option<egui::Key>,
        size: egui::Vec2,
    ) -> egui::FullOutput {
        let events = key
            .into_iter()
            .flat_map(|key| {
                [true, false].map(|pressed| egui::Event::Key {
                    key,
                    physical_key: Some(key),
                    pressed,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                })
            })
            .collect();
        let mut output = ctx.run_ui(
            egui::RawInput {
                events,
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            },
            |ui| app.render_ui(ui),
        );
        output.textures_delta.clear();
        output
    }

    async fn sandbox() -> (VoadApp, egui::Context) {
        let (mut app, ctx) = super::super::tests::make_app();
        let mut req = app.login_req.clone();
        req.method = ConnectMethod::Sandbox;
        let info = app.sessions.connect(req).await.unwrap();
        app.select_connection(Some(info.session_id.clone()), "HR");
        app.active_sessions.push(info);
        app.show_login_modal = false;
        frame(&mut app, &ctx, None);
        (app, ctx)
    }

    #[tokio::test]
    async fn native_connection_warning_wraps_without_a_sql_marker() {
        let (mut app, ctx) = sandbox().await;
        let sql = "COMMIT";
        app.workspace.editor_tabs[0].sql = sql.into();
        app.launch_editor_job(&ctx, sql.into(), vec![], false, Default::default());
        let w = &mut app.workspace;
        let id = w.editor_tabs[0].tools.query_id;
        let warning = "Execute statement: COMMIT timed out after 60 seconds. Connection closed. Transaction outcome unknown. Disconnect and reconnect, then verify the data before retrying.";
        let error = anyhow::Error::from(oracle_rs::Error::ConnectionClosed).context(warning);
        w.query_viewer.receive(
            &mut w.editor_tabs, &mut String::new(), id, Event::Done(Err(error)), Some(1),
        );
        let tab = &mut w.editor_tabs[0];
        assert_eq!(tab.bottom_tab, EditorBottomTab::Messages);
        let entry = &tab.tools.diagnostics[0];
        assert_eq!(entry.operation, "Connection");
        assert!(entry.source.is_none() && entry.message.contains(warning));
        let text = entry.message.clone();
        for size in [egui::vec2(1440., 900.), egui::vec2(680., 480.)] {
            for _ in 0..2 {
                sized_frame(&mut app, &ctx, None, size);
            }
            let output = sized_frame(&mut app, &ctx, None, size);
            assert!(output.shapes.iter().any(|s| {
                matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == text
                    && s.clip_rect.contains_rect(t.visual_bounding_rect()))
            }), "full transaction guidance clipped at {size:?}");
        }
    }

    const LATE_ERROR: &str = "WITH RECURSIVE t(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM t WHERE n < 700) SELECT CASE WHEN n = 620 THEN abs(-9223372036854775808) ELSE n END AS probe FROM t";

    #[tokio::test]
    async fn interrupted_fetch_marks_only_its_grid_until_a_fresh_run() {
        let (mut app, ctx) = sandbox().await;
        app.workspace.editor_tabs[0].sql = LATE_ERROR.into();
        frame(&mut app, &ctx, Some(egui::Key::F9));
        finish_job(&mut app, &ctx, 1).await;
        let tab = &mut app.workspace.editor_tabs[0];
        assert_eq!(tab.bottom_tab, EditorBottomTab::Messages);
        assert_eq!(tab.tools.diagnostics.len(), 1);
        assert_eq!(tab.last_query.as_ref().unwrap().rows.len(), 500);
        assert_eq!(tab.tools.diagnostics[0].operation, "Fetch");
        assert!(tab.tools.diagnostics[0].source.is_none());
        assert!(tab.tools.diagnostics[0].message.contains("500 rows"));
        tab.reveal(EditorBottomTab::DataGrid);
        let partial = |output: egui::FullOutput| {
            output.shapes.iter().any(|s| {
            matches!(&s.shape, egui::Shape::Text(t) if t.galley.text().contains("Partial") && s.clip_rect.contains_rect(t.visual_bounding_rect()))
        })
        };
        for _ in 0..2 {
            frame(&mut app, &ctx, None);
        }
        assert!(partial(sized_frame(
            &mut app,
            &ctx,
            None,
            egui::vec2(680., 480.)
        )));
        app.workspace.editor_tabs[0].sql = "SELECT 706 FROM DUAL".into();
        frame(&mut app, &ctx, Some(egui::Key::F9));
        finish_job(&mut app, &ctx, 1).await;
        assert!(!partial(frame(&mut app, &ctx, None)));
        let tab = &app.workspace.editor_tabs[0];
        assert_eq!(tab.last_query.as_ref().unwrap().rows[0][0], 706);
        assert!(tab.tools.diagnostics.is_empty());
    }

    #[tokio::test]
    async fn script_keeps_the_partial_grid_separate_from_the_next_select() {
        let (mut app, ctx) = sandbox().await;
        let tab = &mut app.workspace.editor_tabs[0];
        tab.sql = format!("{LATE_ERROR};\nSELECT 812 FROM dual;");
        tab.tools.results_dock = ResultsDock::Right;
        frame(&mut app, &ctx, Some(egui::Key::F5));
        finish_job(&mut app, &ctx, 1).await;
        let tab = &mut app.workspace.editor_tabs[0];
        assert_eq!(tab.bottom_tab, EditorBottomTab::ScriptOutput);
        let report = tab.last_script.as_ref().unwrap();
        assert_eq!(report.error_count, 1);
        assert_eq!(report.statements.len(), 2);
        let first = &report.statements[0];
        assert!(first.partial && !first.cancelled && !first.ok);
        assert_eq!(first.row_count, 500);
        assert!(!report.statements[1].partial && report.statements[1].ok);
        assert_eq!(report.statements[1].rows[0][0], 812);
        tab.tools.script_tab = "grids".into();
        for _ in 0..3 {
            sized_frame(&mut app, &ctx, None, egui::vec2(680., 480.));
        }
        let out = sized_frame(&mut app, &ctx, None, egui::vec2(680., 480.));
        for label in ["Grids", "Partial · Line 1 · 500 rows", "Line 2 · 1 row"] {
            assert!(
                out.shapes
                    .iter()
                    .any(|s| matches!(&s.shape,egui::Shape::Text(t)
                if t.galley.text()==label && s.clip_rect.contains_rect(t.visual_bounding_rect()))),
                "{label} not visible"
            );
        }
    }

    #[tokio::test]
    async fn compact_editor_preserves_sql_rows_and_restores_grid_split() {
        let (mut app, ctx) = sandbox().await;
        let small = egui::vec2(680., 480.);
        let large = egui::vec2(1440., 900.);
        for dock in [ResultsDock::Top, ResultsDock::Bottom] {
            let tab = &mut app.workspace.editor_tabs[0];
            tab.tools.results_dock = dock;
            tab.sql = format!(
                "SELECT 73419 AS PROBE FROM DUAL;\n{}",
                "-- long document\n".repeat(75)
            );
            frame(&mut app, &ctx, None);
            editor_tools::set_cursor(&ctx, app.editor_id(), 9..9);
            frame(&mut app, &ctx, Some(egui::Key::F9));
            finish_job(&mut app, &ctx, 1).await;
            let mut original = None;
            for size in [
                large,
                egui::vec2(900., 600.),
                small,
                egui::vec2(980., 640.),
                large,
            ] {
                for _ in 0..3 {
                    sized_frame(&mut app, &ctx, None, size);
                }
                let output = sized_frame(&mut app, &ctx, None, size);
                let mut sql = None;
                let mut grid = false;
                let mut footer = false;
                for shape in &output.shapes {
                    if let egui::Shape::Text(t) = &shape.shape {
                        let label = t.galley.text();
                        if label.contains("SELECT 73419") {
                            sql = Some(shape.clip_rect.height());
                        }
                        if shape.clip_rect.contains_rect(t.visual_bounding_rect()) {
                            grid |= label == "73419";
                            footer |= label == "Row 1 of 1";
                        }
                    }
                }
                let height = sql.expect("SQL visible");
                println!("Editor {dock:?} {size:?} sql={height} grid={grid} footer={footer}");
                assert!(
                    height >= 68. && grid && footer,
                    "{dock:?} {size:?} sql={height} grid={grid} footer={footer}"
                );
                if size == large {
                    assert_eq!(*original.get_or_insert(height), height);
                }
            }
        }
    }

    #[tokio::test]
    async fn native_f9_renders_owner_after_hidden_collapsed_floating_and_fullscreen() {
        let (mut app, ctx) = sandbox().await;
        for threaded in [false, true] {
            app.workspace.query_viewer.threaded = threaded;
            for dock in ResultsDock::ALL {
                for pane in [
                    ResultsPane::Docked,
                    ResultsPane::Hidden,
                    ResultsPane::Collapsed,
                ] {
                    for full in [false, true] {
                        let editor = app.editor_id();
                        let tab = &mut app.workspace.editor_tabs[0];
                        tab.sql = "SELECT 73419 AS PROBE FROM DUAL".into();
                        tab.bottom_tab = EditorBottomTab::Messages;
                        tab.tools.results_dock = dock;
                        tab.tools.results_pane = pane;
                        tab.tools.fullscreen = full;
                        frame(&mut app, &ctx, None);
                        editor_tools::set_cursor(&ctx, editor, 9..9);
                        let serial = app.workspace.query_viewer.serial;
                        frame(&mut app, &ctx, Some(egui::Key::F9));
                        assert_eq!(app.workspace.query_viewer.serial, serial + 1);
                        assert_eq!(app.workspace.query_viewer.foreground().is_none(), threaded);
                        tokio::time::timeout(Duration::from_secs(10), async {
                            while app.workspace.query_viewer.is_running(1) {
                                tokio::time::sleep(Duration::from_millis(4)).await;
                                frame(&mut app, &ctx, None);
                            }
                        })
                        .await
                        .unwrap();
                        for _ in 0..2 {
                            frame(&mut app, &ctx, None);
                        }
                        let out = frame(&mut app, &ctx, None);
                        let tab = &app.workspace.editor_tabs[0];
                        let job = app.workspace.query_viewer.jobs.last().unwrap();
                        assert_eq!(job.status, Status::Finished);
                        assert_eq!(job.rows, 1);
                        assert_eq!(tab.bottom_tab, EditorBottomTab::DataGrid);
                        assert_eq!(tab.tools.results_dock, dock);
                        assert_eq!(tab.tools.results_pane, ResultsPane::Docked);
                        assert!(!tab.tools.fullscreen);
                        assert!(out.shapes.iter().any(|item| matches!(&item.shape, egui::Shape::Text(label)
                            if label.galley.text()=="73419" && item.clip_rect.contains(label.visual_bounding_rect().center()))),
                            "grid value invisible for {dock:?}, fullscreen {full}, threaded {threaded}");
                        let footer = out.shapes.iter().find_map(|item| match &item.shape {
                            egui::Shape::Text(label) if label.galley.text() == "Row 1 of 1" => {
                                Some((item.clip_rect, label.visual_bounding_rect()))
                            }
                            _ => None,
                        });
                        let (clip, bounds) = footer.expect("missing grid row count");
                        assert!(
                            clip.contains_rect(bounds),
                            "clipped row count {dock:?} {pane:?} full={full} threaded={threaded}: {clip:?} {bounds:?}"
                        );
                        assert_eq!(editor_tools::cursor_range(&ctx, editor), Some(9..9));
                        assert!(
                            ctx.memory(|m| m.has_focus(editor)),
                            "focus {dock:?} {pane:?} full={full} threaded={threaded}"
                        );
                        println!(
                            "F9 job={} {dock:?} {pane:?} full={full} threaded={threaded} first_page={} finished grid=73419 focus=9 footer=visible",
                            job.id,
                            tab.last_query.as_ref().unwrap().rows[0][0]
                        );
                    }
                }
            }
        }
    }

    #[tokio::test]
    async fn verify54_never_overwrites_new_f9_or_another_document() {
        let (mut app, ctx) = sandbox().await;
        let sid = app.active_session_id.clone().unwrap();
        let tab = &mut app.workspace.editor_tabs[0];
        let owner = tab.id;
        tab.sql = "SELECT 1 WHERE 1=0;".into();
        tab.tools.verify_running = true;
        let request = tab.tools.explain_request;
        let original = tab.sql.clone();
        frame(&mut app, &ctx, Some(egui::Key::F9));
        finish_job(&mut app, &ctx, owner).await;
        let tab = &app.workspace.editor_tabs[0];
        assert_eq!(tab.bottom_tab, EditorBottomTab::DataGrid);
        let grid = tab.last_query.as_ref().unwrap();
        assert!(!grid.columns.is_empty() && grid.rows.is_empty());
        app.receive_workspace_msg(
            &ctx,
            &sid,
            WorkspaceMsg::VerifyDone(owner, request, original.clone(), Err("stale".into())),
        );
        let tab = &app.workspace.editor_tabs[0];
        assert!(!tab.tools.verify_running && tab.tools.diagnostics.is_empty());
        assert_eq!(tab.bottom_tab, EditorBottomTab::DataGrid);
        let current = tab.tools.explain_request;
        app.workspace.open_editor("Other", "SELECT 2".into());
        app.workspace.status_text = "Other document".into();
        app.receive_workspace_msg(
            &ctx,
            &sid,
            WorkspaceMsg::VerifyDone(
                owner,
                current,
                original,
                Err("ORA-00903: invalid table name".into()),
            ),
        );
        assert_eq!(app.workspace.status_text, "Other document");
        assert_eq!(
            app.workspace.editor_tabs[0].tools.diagnostics[0].operation,
            "Verify"
        );
        assert_eq!(
            app.workspace.editor_tabs[0].bottom_tab,
            EditorBottomTab::Messages
        );
    }

    #[tokio::test]
    async fn native_late_pages_preserve_manual_choice_and_reject_replaced_request() {
        let (mut app, ctx) = sandbox().await;
        let sid = app.active_session_id.clone().unwrap();
        app.workspace.query_viewer.threaded = true;
        app.workspace.editor_tabs[0].sql="WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<1001) SELECT i FROM n".into();
        frame(&mut app, &ctx, Some(egui::Key::F9));
        let id = app.workspace.query_viewer.serial;
        tokio::time::timeout(Duration::from_secs(5), async {
            while app.workspace.editor_tabs[0].last_query.is_none() {
                if let Ok(AsyncMsg::Workspace(session, event)) = app.rx.try_recv() {
                    app.receive_workspace_msg(&ctx, &session, event);
                } else {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            }
        })
        .await
        .unwrap();
        let tab = &mut app.workspace.editor_tabs[0];
        assert_eq!(tab.bottom_tab, EditorBottomTab::DataGrid);
        assert_eq!(tab.last_query.as_ref().unwrap().rows.len(), 500);
        tab.bottom_tab = EditorBottomTab::DbmsOutput;
        tab.tools.results_pane = ResultsPane::Collapsed;
        app.workspace
            .open_editor("Other", "select 222 from dual".into());
        let editor = app.editor_id();
        editor_tools::set_cursor(&ctx, editor, 7..10);
        finish_job(&mut app, &ctx, 1).await;
        frame(&mut app, &ctx, None);
        let tab = &app.workspace.editor_tabs[0];
        assert_eq!(tab.bottom_tab, EditorBottomTab::DbmsOutput);
        assert_eq!(tab.tools.results_pane, ResultsPane::Collapsed);
        assert_eq!(tab.last_query.as_ref().unwrap().rows[1000][0], 1001);
        assert!(ctx.memory(|m| m.has_focus(editor)));
        assert_eq!(editor_tools::cursor_range(&ctx, editor), Some(7..10));
        app.workspace.activate(WindowId::Editor(1));
        app.workspace.editor_tabs[0].sql = "SELECT 99 FROM DUAL".into();
        app.run_statement(&ctx);
        let tab = &mut app.workspace.editor_tabs[0];
        tab.tools.query_id = id + 2;
        tab.bottom_tab = EditorBottomTab::Messages;
        app.workspace.status_text = "New request".into();
        finish_job(&mut app, &ctx, 1).await;
        app.receive_workspace_msg(
            &ctx,
            &sid,
            WorkspaceMsg::SpoolError(1, id + 1, "old".into()),
        );
        let tab = &app.workspace.editor_tabs[0];
        assert!(tab.last_query.is_none() && tab.tools.diagnostics.is_empty());
        assert_eq!(tab.bottom_tab, EditorBottomTab::Messages);
        assert_eq!(app.workspace.status_text, "New request");
    }

    #[tokio::test]
    async fn native_disconnect_cancels_only_the_owner_and_reconnect_rejects_stale_events() {
        let (mut app, ctx) = sandbox().await;
        let first = app.active_session_id.clone().unwrap();
        app.workspace.query_viewer.threaded = true;
        app.workspace.editor_tabs[0].sql="SELECT sum(a.employee_id) FROM employees a, employees b, employees c, employees d, employees e, employees f, employees g".into();
        frame(&mut app, &ctx, Some(egui::Key::F9));
        let stop = app.workspace.query_viewer.jobs[0].cancel.subscribe();
        let mut req = app.login_req.clone();
        req.method = ConnectMethod::Sandbox;
        let second = app.sessions.connect(req.clone()).await.unwrap();
        app.select_connection(Some(second.session_id.clone()), "HR");
        app.active_sessions.push(second);
        app.workspace.editor_tabs[0].sql = "SELECT 77 FROM DUAL".into();
        app.run_statement(&ctx);
        app.end_toolbar_connection(&ctx, first.clone());
        assert!(*stop.borrow());
        finish_job(&mut app, &ctx, 1).await;
        assert_eq!(
            app.workspace.editor_tabs[0]
                .last_query
                .as_ref()
                .unwrap()
                .rows[0][0],
            77
        );
        tokio::time::timeout(Duration::from_secs(5), async {
            while app.inactive_workspaces.contains_key(&first) {
                tokio::time::sleep(Duration::from_millis(8)).await;
                app.poll_async(&ctx);
            }
        })
        .await
        .unwrap();
        let next = app.sessions.connect(req).await.unwrap();
        assert_ne!(first, next.session_id);
        app.select_connection(Some(next.session_id.clone()), "HR");
        app.active_sessions.push(next);
        app.workspace.editor_tabs[0].sql = "SELECT 88 FROM dual".into();
        app.run_statement(&ctx);
        app.receive_workspace_msg(
            &ctx,
            &first,
            WorkspaceMsg::QueryJob(1, Event::Done(Err(anyhow::anyhow!("old")))),
        );
        app.receive_workspace_msg(&ctx, &first, WorkspaceMsg::SpoolError(1, 1, "old".into()));
        finish_job(&mut app, &ctx, 1).await;
        let tab = &app.workspace.editor_tabs[0];
        assert!(tab.tools.diagnostics.is_empty());
        assert_eq!(tab.last_query.as_ref().unwrap().rows[0][0], 88);
    }

    #[tokio::test]
    async fn native_queued_cancel_and_transaction_status_stay_in_their_workspace() {
        let (mut app, ctx) = sandbox().await;
        let owner = app.active_session_id.clone().unwrap();
        let permit = app.workspace.query_viewer.reserve_transaction().unwrap();
        app.run_tx_op(&ctx, "rollback");
        assert!(app.workspace.status_text.contains("Wait"));
        app.workspace.editor_tabs[0].sql = "DELETE FROM employees".into();
        frame(&mut app, &ctx, Some(egui::Key::F9));
        assert_eq!(app.workspace.query_viewer.jobs[0].status, Status::Queued);
        app.editor_prefs.query_escape=editor_prefs::EscapePolicy::Never;
        frame(&mut app,&ctx,Some(egui::Key::Escape));
        assert_eq!(app.workspace.query_viewer.jobs[0].status,Status::Queued);
        app.editor_prefs.query_escape=editor_prefs::EscapePolicy::Prompt;
        frame(&mut app,&ctx,Some(egui::Key::Escape));
        assert!(app.workspace.query_viewer.confirm_stop.is_some());
        frame(&mut app,&ctx,Some(egui::Key::Escape));
        assert!(app.workspace.query_viewer.confirm_stop.is_none());
        assert_eq!(app.workspace.query_viewer.jobs[0].status,Status::Queued);
        assert!(app.workspace.query_viewer.reserve_transaction().is_none());
        app.editor_prefs.query_escape=editor_prefs::EscapePolicy::Always;
        frame(&mut app, &ctx, Some(egui::Key::Escape));
        finish_job(&mut app, &ctx, 1).await;
        assert_eq!(app.workspace.query_viewer.jobs[0].status, Status::Cancelled);
        drop(permit);
        app.workspace.editor_tabs[0].sql = "SELECT count(*) FROM employees".into();
        app.run_statement(&ctx);
        finish_job(&mut app, &ctx, 1).await;
        assert_eq!(
            app.workspace.editor_tabs[0]
                .last_query
                .as_ref()
                .unwrap()
                .rows[0][0],
            17
        );
        app.run_tx_op(&ctx, "commit");
        app.workspace.open_editor("Other", String::new());
        app.workspace.status_text = "untouched".into();
        tokio::time::timeout(Duration::from_secs(3), async {
            while !app.workspace.inactive_status[&WindowId::Editor(1)].contains("Commit complete") {
                tokio::time::sleep(Duration::from_millis(5)).await;
                app.poll_async(&ctx);
            }
        })
        .await
        .unwrap();
        assert_eq!(app.workspace.status_text, "untouched");
        app.workspace.activate(WindowId::Editor(1));
        app.receive_workspace_msg(
            &ctx,
            &owner,
            WorkspaceMsg::ExplainDone(1, 0, Err("stale".into())),
        );
        assert_eq!(
            app.workspace.editor_tabs[0].bottom_tab,
            EditorBottomTab::DataGrid
        );
        assert_eq!(app.workspace.status_text, "Commit complete.");
    }

    #[tokio::test]
    async fn native_query_viewer_trace_and_dml_choose_distinct_panels() {
        use EditorBottomTab::*;
        let (mut app, ctx) = sandbox().await;
        let read = "SELECT 3 FROM dual";
        let write = "UPDATE employees SET salary=salary WHERE 1=0";
        for (sql, start, trace, expected) in [
            (read, QueryViewer, false, QueryViewer),
            (read, QueryViewer, true, QueryViewer),
            (read, AutoTrace, true, AutoTrace),
            (read, Messages, true, DataGrid),
            (write, Messages, false, Messages),
            (write, DataGrid, true, AutoTrace),
            ("BEGIN NULL; END;", Messages, false, Messages),
            ("BEGIN NULL; END;", Messages, true, AutoTrace),
        ] {
            let tab = &mut app.workspace.editor_tabs[0];
            tab.sql = sql.into();
            tab.bottom_tab = start;
            tab.tools.trace_enabled = trace;
            frame(&mut app, &ctx, Some(egui::Key::F9));
            finish_job(&mut app, &ctx, 1).await;
            let tab = &app.workspace.editor_tabs[0];
            assert!(
                tab.tools.diagnostics.is_empty(),
                "{sql} {:?}",
                tab.tools.diagnostics
            );
            assert_eq!(tab.bottom_tab, expected, "{sql}");
            assert_eq!(
                tab.last_query.as_ref().unwrap().columns.is_empty(),
                sql != read
            );
        }
    }

    #[tokio::test]
    async fn native_busy_job_blocks_shortcuts_without_moving_worksheet_then_esc_recovers() {
        let (mut app, ctx) = sandbox().await;
        let y = |out: egui::FullOutput| {
            out.shapes
                .iter()
                .find_map(|item| match &item.shape {
                    egui::Shape::Text(label) if label.galley.text().starts_with("Editor 1") => {
                        Some(label.pos.y)
                    }
                    _ => None,
                })
                .expect("active worksheet")
        };
        app.workspace.editor_tabs[0].sql="SELECT sum(a.employee_id) FROM employees a, employees b, employees c, employees d, employees e, employees f, employees g".into();
        let before = y(frame(&mut app, &ctx, None));
        frame(&mut app, &ctx, Some(egui::Key::F9));
        let serial = app.workspace.query_viewer.serial;
        let busy = y(frame(&mut app, &ctx, Some(egui::Key::F9)));
        assert_eq!(app.workspace.query_viewer.serial, serial);
        assert_eq!(busy, before);
        app.editor_prefs.query_escape=editor_prefs::EscapePolicy::Always;
        frame(&mut app, &ctx, Some(egui::Key::Escape));
        finish_job(&mut app, &ctx, 1).await;
        assert_eq!(
            app.workspace.query_viewer.jobs.last().unwrap().status,
            Status::Cancelled
        );
        assert!(app.workspace.editor_tabs[0].tools.diagnostics.is_empty());
        app.workspace.editor_tabs[0].sql = "SELECT 5 FROM DUAL".into();
        frame(&mut app, &ctx, Some(egui::Key::F9));
        finish_job(&mut app, &ctx, 1).await;
        assert_eq!(
            app.workspace.editor_tabs[0]
                .last_query
                .as_ref()
                .unwrap()
                .rows[0][0],
            5
        );
    }

    #[tokio::test]
    #[ignore = "requires the disposable VOAD_TEST_ORACLE fixture"]
    async fn oracle_editor_escape_tracks_server_outcome_during_row_lock() -> anyhow::Result<()> {
        row_lock_outcome(true).await
    }

    #[tokio::test]
    #[ignore = "requires the disposable VOAD_TEST_ORACLE fixture"]
    async fn oracle_editor_stop_tracks_server_outcome_during_row_lock() -> anyhow::Result<()> {
        row_lock_outcome(false).await
    }

    async fn row_lock_outcome(escape: bool) -> anyhow::Result<()> {
        let (mut app, ctx) = super::super::tests::make_app();
        let a = app.sessions.connect(oracle_request()?).await?;
        let b = app.sessions.connect(oracle_request()?).await?;
        let locked = app.sessions.get(&a.session_id).await?;
        let waiting = app.sessions.get(&b.session_id).await?;
        let sid = waiting
            .backend
            .execute_statement("SELECT SYS_CONTEXT('USERENV', 'SID') FROM dual", 1)
            .await?
            .rows[0][0]
            .as_str()
            .unwrap()
            .parse::<u32>()?;
        app.select_connection(Some(b.session_id.clone()), "VOAD_QA");
        app.active_sessions.extend([a, b]);
        app.show_login_modal = false;
        app.options.auto_commit = false;
        locked
            .backend
            .execute_statement(
                "INSERT INTO voad_release_test(id,seq,name) VALUES (2104,1,'owner21')",
                1,
            )
            .await?;
        locked
            .backend
            .execute_statement(
                "UPDATE voad_release_test SET name='lock21' WHERE id=1 AND seq=1",
                1,
            )
            .await?;
        waiting
            .backend
            .execute_statement(
                "INSERT INTO voad_release_test(id,seq,name) VALUES (2103,1,'waiter21')",
                1,
            )
            .await?;
        app.workspace.editor_tabs[0].sql =
            "UPDATE voad_release_test SET name='conflict21' WHERE id=1 AND seq=1".into();
        frame(&mut app, &ctx, None);
        frame(&mut app, &ctx, Some(egui::Key::F9));
        let sql = format!(
            "SELECT count(*) FROM v$session WHERE sid={sid} AND blocking_session=TO_NUMBER(SYS_CONTEXT('USERENV','SID'))"
        );
        tokio::time::timeout(Duration::from_secs(8), async {
            loop {
                let count = locked.backend.execute_statement(&sql, 1).await?;
                if count.rows[0][0] == 1 {
                    return Ok::<_, anyhow::Error>(());
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await??;
        frame(&mut app, &ctx, Some(egui::Key::F9));
        assert_eq!(app.workspace.query_viewer.serial, 1);
        app.run_tx_op(&ctx, "commit");
        assert!(app.workspace.status_text.contains("Wait"));
        if escape {
            app.editor_prefs.query_escape = editor_prefs::EscapePolicy::Always;
            frame(&mut app, &ctx, Some(egui::Key::Escape));
        } else {
            // Exercise the same handler as the Editor Stop toolbar action.
            app.cancel_active_editor();
        }
        assert_eq!(
            app.workspace.query_viewer.jobs[0].status,
            Status::CancelPending
        );
        // XE can defer an in-band break until the blocker releases its row lock.
        // Verify the blocker first, then release the lock explicitly in this fixture.
        tokio::time::sleep(Duration::from_millis(500)).await;
        app.poll_async(&ctx);
        let pending = app.workspace.query_viewer.is_running(1);
        if pending {
            assert!(app.workspace.query_viewer.blocking());
            assert!(app.workspace.query_viewer.reserve_transaction().is_none());
        }
        let rows =
            "SELECT name FROM voad_release_test WHERE id IN (1,2103,2104) AND seq=1 ORDER BY id";
        let before = locked.backend.execute_statement(rows, 3).await?;
        assert_eq!(
            before.rows,
            vec![vec![json!("lock21")], vec![json!("owner21")]]
        );
        locked.backend.rollback().await?;
        finish_job(&mut app, &ctx, 1).await;
        let job = &app.workspace.query_viewer.jobs[0];
        eprintln!(
            "Still pending after 500ms={pending}, server outcome={:?} {}",
            job.status, job.error
        );
        assert!(app.workspace.editor_tabs[0].tools.diagnostics.is_empty());
        let owner = locked.backend.execute_statement(rows, 3).await?;
        let waiter = waiting.backend.execute_statement(rows, 3).await?;
        assert_eq!(owner.rows, vec![vec![json!("fixture")]]);
        let actual = match job.status {
            Status::Cancelled => "fixture",
            Status::Finished => {
                assert_eq!(job.rows, 1);
                assert!(app.workspace.status_text.contains("Stop arrived too late"));
                "conflict21"
            }
            status => panic!("Unexpected status {status:?}"),
        };
        assert_eq!(
            waiter.rows,
            vec![vec![json!(actual)], vec![json!("waiter21")]]
        );
        waiting.backend.rollback().await?;
        locked.backend.rollback().await?;
        assert_eq!(
            locked.backend.execute_statement(rows, 3).await?.rows,
            vec![vec![json!("fixture")]]
        );
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires the disposable VOAD_TEST_ORACLE fixture"]
    async fn oracle_editor_owner_errors_empty_rows_and_recovery() -> anyhow::Result<()> {
        let (mut app, ctx) = super::super::tests::make_app();
        let req = oracle_request()?;
        let info = app.sessions.connect(req).await?;
        let sid = info.session_id.clone();
        app.active_sessions.push(info);
        app.select_connection(Some(sid.clone()), "VOAD_QA");
        app.show_login_modal = false;
        for (sql, failed) in [
            ("/* format */\nSELECT * FROM", true),
            ("select 7 as N from dual where 1=0", false),
            ("/* header */\nSELECT * FROM", true),
        ] {
            let tab = &mut app.workspace.editor_tabs[0];
            tab.sql = sql.into();
            tab.tools.fullscreen = true;
            tab.tools.results_dock = ResultsDock::Right;
            tab.tools.results_pane = ResultsPane::Hidden;
            app.run_statement(&ctx);
            assert!(app.workspace.query_viewer.foreground().is_some());
            let serial = app.workspace.query_viewer.serial;
            app.run_statement(&ctx);
            assert_eq!(app.workspace.query_viewer.serial, serial);
            finish_job(&mut app, &ctx, 1).await;
            let tab = &app.workspace.editor_tabs[0];
            assert_eq!(tab.tools.results_dock, ResultsDock::Right);
            assert!(!tab.tools.fullscreen && tab.tools.results_pane == ResultsPane::Docked);
            assert!(tab.messages.is_empty());
            if failed {
                assert_eq!(tab.bottom_tab, EditorBottomTab::Messages);
                assert_eq!(tab.tools.diagnostics.len(), 1);
                let entry = &tab.tools.diagnostics[0];
                assert_eq!(entry.code, Some(903));
                assert!(entry.message.contains("ORA-00903"), "{}", entry.message);
                assert_eq!(entry.source.unwrap().line, 1);
            } else {
                assert_eq!(tab.bottom_tab, EditorBottomTab::DataGrid);
                assert!(tab.tools.diagnostics.is_empty());
                let grid = tab.last_query.as_ref().unwrap();
                assert!(grid.rows.is_empty());
                assert_eq!(grid.columns[0].name, "N");
            }
        }
        let prefix = "select 1 from dual;\n-- π\n  ";
        let selected = "/* 中文 */ SELECT 'é🥥',\n   nope21 FROM dual";
        let text = format!("{prefix}{selected};\nselect 2 from dual");
        app.workspace.editor_tabs[0].sql = text.clone();
        let start = prefix.chars().count();
        editor_tools::set_cursor(
            &ctx,
            app.editor_id(),
            start..start + selected.chars().count(),
        );
        app.run_statement(&ctx);
        finish_job(&mut app, &ctx, 1).await;
        let entry = &app.workspace.editor_tabs[0].tools.diagnostics[0];
        assert_eq!(entry.code, Some(904));
        let at = entry.source.unwrap();
        assert_eq!(at.line, 3);
        assert_eq!(
            at.character,
            text[..text.find("nope21").unwrap()].chars().count()
        );
        editor_tools::set_cursor(&ctx, app.editor_id(), 0..0);
        use EditorBottomTab::*;
        for (sql, initial, trace, target) in [
            ("select 7 from dual", QueryViewer, false, QueryViewer),
            ("select 8 from dual", AutoTrace, true, AutoTrace),
            ("select 9 from dual", Messages, true, DataGrid),
            (
                "update voad_release_test set name=name where 1=0",
                Messages,
                false,
                Messages,
            ),
            (
                "update voad_release_test set name=name where 1=0",
                DataGrid,
                true,
                AutoTrace,
            ),
            ("begin null; end;", DataGrid, true, AutoTrace),
            ("begin null; end;", Messages, false, Messages),
        ] {
            let tab = &mut app.workspace.editor_tabs[0];
            tab.sql = sql.into();
            tab.bottom_tab = initial;
            tab.tools.trace_enabled = trace;
            app.run_statement(&ctx);
            finish_job(&mut app, &ctx, 1).await;
            let tab = &app.workspace.editor_tabs[0];
            assert!(
                tab.tools.diagnostics.is_empty(),
                "{sql} {:?}",
                tab.tools.diagnostics
            );
            assert_eq!(tab.bottom_tab, target);
            assert_eq!(
                !tab.last_query.as_ref().unwrap().auto_trace.is_empty(),
                trace,
                "{sql}"
            );
        }
        app.workspace.query_viewer.threaded = true;
        app.workspace.editor_tabs[0].sql = "select 7 from dual".into();
        app.run_statement(&ctx);
        assert!(app.workspace.query_viewer.foreground().is_none());
        app.workspace
            .open_editor("Other", "select 8 from dual".into());
        app.workspace.status_text = "Other".into();
        finish_job(&mut app, &ctx, 1).await;
        assert_eq!(app.workspace.active_window, Some(WindowId::Editor(2)));
        assert_eq!(app.workspace.status_text, "Other");
        assert!(app.workspace.editor_tabs[1].last_query.is_none());
        assert_eq!(
            app.workspace.editor_tabs[0]
                .last_query
                .as_ref()
                .unwrap()
                .rows
                .len(),
            1
        );
        app.receive_workspace_msg(&ctx, &sid, WorkspaceMsg::SpoolError(1, 1, "stale".into()));
        assert!(app.workspace.editor_tabs[0].tools.diagnostics.is_empty());
        Ok(())
    }

    #[test]
    fn tracks_batches_cancel_and_rejects_late_or_unknown_operations() {
        let mut viewer = Viewer::default();
        let (cancel, watch) = watch::channel(false);
        viewer.jobs.push(Job {
            independent: false,
            trace: false,
            source: None,
            id: 7,
            editor: 1,
            database: "XE".into(),
            sql: "SELECT".into(),
            kind: "Select",
            status: Status::Queued,
            started: Local::now(),
            stopped: None,
            clock: Instant::now(),
            elapsed_ms: 0,
            rows: 0,
            error: String::new(),
            cancel,
            editable_table: Some("EMPLOYEES".into()),
        });
        let mut tabs = vec![EditorTab::new(1, "Editor 1".into(), String::new())];
        tabs[0].tools.query_id = 7;
        let mut status = String::new();
        viewer.receive(&mut tabs, &mut status, 8, Event::Running, Some(1));
        assert_eq!(viewer.jobs[0].status, Status::Queued);
        viewer.receive(&mut tabs, &mut status, 7, Event::Running, Some(1));
        viewer.receive(
            &mut tabs,
            &mut status,
            7,
            Event::Page(Page {
                columns: vec![crate::models::ColumnMeta {
                    name: "N".into(),
                    data_type: "NUMBER".into(),
                    nullable: false,
                }],
                rows: vec![vec![json!(1)]],
                first_ms: 1,
                more: true,
            }),
            Some(1),
        );
        viewer.escape(1, editor_prefs::EscapePolicy::Never);
        assert!(!*watch.borrow());
        viewer.escape(1, editor_prefs::EscapePolicy::Prompt);
        assert_eq!(viewer.confirm_stop, Some(7));
        assert!(!*watch.borrow());
        viewer.escape(1, editor_prefs::EscapePolicy::Always);
        assert!(*watch.borrow());
        assert_eq!(viewer.jobs[0].status, Status::CancelPending);
        viewer.receive(
            &mut tabs,
            &mut status,
            7,
            Event::Page(Page {
                columns: vec![],
                rows: vec![vec![json!(9)]],
                first_ms: 2,
                more: true,
            }),
            Some(1),
        );
        assert_eq!(viewer.jobs[0].rows, 1);
        viewer.receive(
            &mut tabs,
            &mut status,
            7,
            Event::Done(Ok(Outcome::cancelled())),
            Some(1),
        );
        viewer.receive(
            &mut tabs,
            &mut status,
            7,
            Event::Page(Page {
                columns: vec![],
                rows: vec![vec![json!(2)]],
                first_ms: 1,
                more: false,
            }),
            Some(1),
        );
        assert_eq!(viewer.confirm_stop, None);
        assert_eq!(viewer.jobs[0].status, Status::Cancelled);
        assert_eq!(tabs[0].tools.grid_fetch, FetchState::Stopped);
        assert!(tabs[0].tools.diagnostics.is_empty());
        assert!(
            tabs[0]
                .last_query
                .as_ref()
                .unwrap()
                .editable_table
                .is_none()
        );
        assert_eq!(
            tabs[0].last_query.as_ref().unwrap().rows,
            vec![vec![json!(1)]]
        );
    }
}
