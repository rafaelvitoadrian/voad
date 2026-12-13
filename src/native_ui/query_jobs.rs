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
    editor: usize,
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
    Done(Result<Outcome, String>),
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

    pub(super) fn blocking(&self) -> bool {
        self.foreground().is_some() || self.confirm_stop.is_some()
    }

    pub(super) fn escape(&mut self, editor: usize, policy: editor_prefs::EscapePolicy) {
        let Some(job) = self
            .jobs
            .iter_mut()
            .find(|job| job.editor == editor && job.status.active())
        else {
            return;
        };
        match policy {
            editor_prefs::EscapePolicy::Never => (),
            editor_prefs::EscapePolicy::Always => job.cancel(),
            editor_prefs::EscapePolicy::Prompt => self.confirm_stop = Some(job.id),
        }
    }

    pub(super) fn progress(&mut self, ctx: &egui::Context) {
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
                || escape
            {
                job.cancel();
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
        let tab = tabs.iter_mut().find(|tab| tab.id == job.editor);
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
                if job.status != Status::CancelPending {
                    job.status = Status::Fetching;
                }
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
                        if job.status != Status::CancelPending {
                            tab.reveal_query(true, job.trace);
                        }
                    }
                    tab.tools.grid_more = page.more;
                }
            }
            Event::Done(result) => {
                job.stopped = Some(Local::now());
                job.elapsed_ms = job.clock.elapsed().as_millis() as u64;
                let message = match result {
                    Ok(outcome) => {
                        job.status = if outcome.cancelled {
                            Status::Cancelled
                        } else {
                            Status::Finished
                        };
                        job.rows = job.rows.max(outcome.rows_affected);
                        if let Some(tab) = tab {
                            tab.tools.grid_more = false;
                            if let Some(result) = &mut tab.last_query {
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
                        outcome.message
                    }
                    Err(error) => {
                        job.status = Status::Error;
                        job.error = error.clone();
                        if let Some(tab) = tab {
                            tab.tools.grid_more = false;
                            tab.tools.grid_reload = None;
                            let source =
                                job.source.filter(|at| at.still_matches(&tab.sql, &job.sql));
                            tab.diagnostic("Execution", error.clone(), source);
                        }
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
                            .filter(|s| !s.ok)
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
        if viewer.is_running(editor) || viewer.foreground().is_some() {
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
        tab.tools.diagnostics.clear();
        tab.messages.clear();
        tab.last_query = None;
        tab.tools.dismiss_completion();

        tab.tools.grid_more = false;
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
            let (event,success)=match sessions.get(&sid).await {
                Ok(live) if script => {
                    let (report,cancelled)=crate::db::editor::run_script(live.backend.as_ref(),&sql,&settings,cancel).await;
                    let success=!cancelled && report.error_count==0;
                    (Event::Script(Ok(report),cancelled),success)
                }
                Ok(live)=> {
                    let result=live.backend.execute_editor(&statement,&settings,cancel,&mut |page|send(Event::Page(page))).await;
                    let success=result.as_ref().is_ok_and(|r|!r.cancelled);
                    (Event::Done(result.map_err(|error| crate::db::editor::execution_error(&error))),success)
                }
                Err(error)=>(Event::Done(Err(error.to_string())),false),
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
                store.add_spool(&label, &sql, start.elapsed().as_millis() as u64, spool_status, "")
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
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1440., 900.),
                )),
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
    async fn native_f9_renders_owner_after_hidden_collapsed_floating_and_fullscreen() {
        let (mut app, ctx) = sandbox().await;
        for threaded in [false, true] {
            app.workspace.query_viewer.threaded = threaded;
            for (dock, pane, full) in [
                (ResultsDock::Bottom, ResultsPane::Docked, false),
                (ResultsDock::Right, ResultsPane::Hidden, false),
                (ResultsDock::Bottom, ResultsPane::Collapsed, false),
                (ResultsDock::Floating, ResultsPane::Hidden, false),
                (ResultsDock::Bottom, ResultsPane::Docked, true),
            ] {
                let tab = &mut app.workspace.editor_tabs[0];
                tab.sql = "SELECT 73419 AS PROBE FROM DUAL".into();
                tab.bottom_tab = EditorBottomTab::Messages;
                tab.tools.results_dock = dock;
                tab.tools.results_pane = pane;
                tab.tools.fullscreen = full;
                frame(&mut app, &ctx, None);
                let serial = app.workspace.query_viewer.serial;
                frame(&mut app, &ctx, Some(egui::Key::F9));
                assert_eq!(app.workspace.query_viewer.serial, serial + 1);
                assert_eq!(app.workspace.query_viewer.foreground().is_none(), threaded);
                finish_job(&mut app, &ctx, 1).await;
                for _ in 0..2 {
                    frame(&mut app, &ctx, None);
                }
                let out = frame(&mut app, &ctx, None);
                let tab = &app.workspace.editor_tabs[0];
                assert_eq!(tab.bottom_tab, EditorBottomTab::DataGrid);
                assert_eq!(tab.tools.results_dock, dock);
                assert!(out.shapes.iter().any(|item| matches!(&item.shape, egui::Shape::Text(label)
                    if label.galley.text()=="73419" && item.clip_rect.contains(label.visual_bounding_rect().center()))),
                    "grid value invisible for {dock:?}, fullscreen {full}, threaded {threaded}");
            }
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
    async fn oracle_editor_owner_errors_empty_rows_and_recovery() -> anyhow::Result<()> {
        let (mut app, ctx) = super::super::tests::make_app();
        let mut req = login::blank_login(false);
        req.method = ConnectMethod::Direct;
        req.host = std::env::var("VOAD_TEST_ORACLE_HOST")?;
        req.port = std::env::var("VOAD_TEST_ORACLE_PORT")?.parse()?;
        req.service_name = std::env::var("VOAD_TEST_ORACLE_SERVICE")?;
        req.user = std::env::var("VOAD_TEST_ORACLE_USER")?;
        req.password = std::env::var("VOAD_TEST_ORACLE_PASSWORD")?;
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
            editable_table: None,
        });
        let mut tabs = vec![EditorTab::new(1, "Editor 1".into(), String::new())];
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
        assert_eq!(
            tabs[0].last_query.as_ref().unwrap().rows,
            vec![vec![json!(1)]]
        );
    }
}
