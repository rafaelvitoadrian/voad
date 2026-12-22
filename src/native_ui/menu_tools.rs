use super::*;
use crate::db::monitor::CHECKS;
use serde_json::Value;
use tokio::sync::oneshot;

pub(super) struct Task<T> {
    rx: Option<oneshot::Receiver<Result<T, String>>>,
    pub error: Option<String>,
}
impl<T> Default for Task<T> {
    fn default() -> Self {
        Self {
            rx: None,
            error: None,
        }
    }
}
impl<T: Send + 'static> Task<T> {
    pub fn start(
        &mut self,
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
        f: impl std::future::Future<Output = Result<T, String>> + Send + 'static,
    ) {
        let (tx, rx) = oneshot::channel();
        self.rx = Some(rx);
        self.error = None;
        let ctx = ctx.clone();
        rt.spawn(async move {
            let _ = tx.send(f.await);
            ctx.request_repaint();
        });
    }
    pub fn running(&self) -> bool {
        self.rx.is_some()
    }
    pub fn poll(&mut self, ui: &mut egui::Ui) -> Option<T> {
        use oneshot::error::TryRecvError;
        if let Some(rx) = &mut self.rx {
            let result = match rx.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => {
                    ui.spinner();
                    return None;
                }
                Err(TryRecvError::Closed) => {
                    Err("Worker stopped. Verify the server state before retrying.".into())
                }
            };
            self.rx = None;
            match result {
                Ok(data) => return Some(data),
                Err(err) => self.error = Some(err),
            }
        }
        if let Some(err) = &self.error {
            theme::error_banner(ui, err);
        }
        None
    }
}
#[derive(Default)]
pub(super) struct Monitor {
    browser: Task<Value>,
    health: Task<HealthCheckRun>,
    pub space: Task<Value>,
    pub apply: Task<String>,
    pub preview: Option<String>,
    pub result: String,
    excluded: std::collections::BTreeSet<String>,
    filter: String,
    only_issues: bool,
    history: Vec<HealthCheckRun>,
}
impl Monitor {
    pub fn close(&mut self, w: WindowId) {
        match w {
            WindowId::Tool(ActiveView::HealthCheck) => self.health = Task::default(),
            WindowId::Tool(ActiveView::DatabaseBrowser) => self.browser = Task::default(),
            WindowId::Tool(ActiveView::Tablespaces) => {
                self.space = Task::default();
                self.preview = None;
            }
            _ => (),
        }
    }
}
#[derive(Default)]
pub(super) struct Review {
    pub previous: Option<ExplainPlanResult>,
    pub step: Option<usize>,
    pub mode: usize,
    pub severity: String,
    pub filter: String,
    pub source: String,
}
impl VoadApp {
    pub(super) fn load_db_browser(&mut self, ctx: &egui::Context) {
        let Some(id) = self.active_session_id.clone() else {
            return;
        };
        let sessions = self.sessions.clone();
        let spool = self.tool_spool();
        self.workspace
            .monitor
            .browser
            .start(&self.rt, ctx, async move {
                let live = sessions.get(&id).await.map_err(|e| e.to_string())?;
                spool
                    .observe(live.backend.get_database_browser())
                    .await
                    .map_err(|e| e.to_string())
            });
    }
    pub(super) fn load_tablespaces(&mut self, ctx: &egui::Context) {
        let Some(id) = self.active_session_id.clone() else {
            return;
        };
        self.workspace.monitor.preview = None;
        let sessions = self.sessions.clone();
        let spool = self.tool_spool();
        self.workspace
            .monitor
            .space
            .start(&self.rt, ctx, async move {
                let live = sessions.get(&id).await.map_err(|e| e.to_string())?;
                spool
                    .observe(live.backend.get_tablespaces())
                    .await
                    .map_err(|e| e.to_string())
            });
    }
    pub(super) fn render_browser(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        if let Some(data) = self.workspace.monitor.browser.poll(ui) {
            self.workspace.db_browser_data = Some(data);
        }
        let pending = self.workspace.monitor.browser.running();
        ui.horizontal_wrapped(|ui| {
            if pending {
                if ui
                    .button("Dismiss pending result")
                    .on_hover_text("Ignore the result. Work already sent to Oracle may continue.")
                    .clicked()
                {
                    self.workspace.monitor.browser = Task::default();
                }
            } else if toad_icons::icon_text_btn(
                ui,
                toad_icons::REFRESH,
                "Refresh Database Browser",
                false,
            )
            .clicked()
            {
                self.load_db_browser(ctx);
            }
            ui.add(
                theme::text_field(&mut self.workspace.db_browser_filter).hint_text("Filter rows"),
            );
        });
        let w = &mut self.workspace;
        let Some(map) = w.db_browser_data.as_ref().and_then(Value::as_object) else {
            return;
        };
        let mut keys = map
            .keys()
            .filter(|k| k.as_str() != "active_tab")
            .map(|k| (k.as_str(), prettify_tab_name(k)))
            .collect::<Vec<_>>();
        keys.sort_by_key(|(k, _)| {
            crate::db::monitor::SECTIONS
                .iter()
                .position(|(name, _)| name == k)
                .unwrap_or(999)
        });
        if !map.contains_key(&w.db_browser_tab) {
            w.db_browser_tab = map
                .get("active_tab")
                .and_then(Value::as_str)
                .filter(|k| map.contains_key(*k))
                .or_else(|| keys.first().map(|e| e.0))
                .unwrap_or_default()
                .into();
        }
        theme::object_tabs(
            ui,
            &keys
                .iter()
                .map(|(k, v)| (*k, v.as_str()))
                .collect::<Vec<_>>(),
            &mut w.db_browser_tab,
        );
        if let Some(section) = map.get(&w.db_browser_tab) {
            if let Some(err) = section.get("error").and_then(Value::as_str) {
                theme::error_banner(ui, err);
                return;
            }
            if section.get("truncated") == Some(&Value::Bool(true)) {
                ui.label("Showing the first 2,000 rows.");
            }
            if w.db_browser_tab == "sga"
                && let Some((cols, rows)) = extract_tabular(section)
            {
                let points = rows
                    .iter()
                    .filter_map(|r| {
                        Some((
                            r.first()?.as_str()?,
                            column_value(&cols, r, "MB")?.as_f64()?,
                        ))
                    })
                    .collect::<Vec<_>>();
                let max = points.iter().map(|p| p.1).fold(1., f64::max);
                for (name, mb) in points.into_iter().take(5) {
                    ui.add(
                        egui::ProgressBar::new((mb / max) as f32).text(format!("{name} · {mb} MB")),
                    );
                }
            }
            egui::ScrollArea::both()
                .id_salt(&w.db_browser_tab)
                .show(ui, |ui| {
                    render_any_section_as_grid(
                        ui,
                        &format!("dbb_{}", w.db_browser_tab),
                        section,
                        &w.db_browser_filter.to_lowercase(),
                        &mut w.grid_sorts,
                    )
                });
        }
    }
    pub(super) fn render_health(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let spool = self.tool_spool();
        let sandbox = self.active_session().is_some_and(|s| s.is_sandbox);
        let w = &mut self.workspace;
        let m = &mut w.monitor;
        if let Some(run) = m.health.poll(ui) {
            if let Err(e) = self.store.save_health_run(&run) {
                m.health.error = Some(format!("Save history failed. {e}"));
            }
            w.health_check_run = Some(run);
        }
        let available = CHECKS
            .iter()
            .filter(|c| {
                !sandbox
                    || matches!(
                        c.0,
                        "hc_invalid_objs" | "hc_ts_space" | "hc_blocking_locks" | "hc_archivelog"
                    )
            })
            .collect::<Vec<_>>();
        ui.collapsing("Checks", |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Select all").clicked() {
                    m.excluded.clear();
                }
                if ui.button("Clear selection").clicked() {
                    m.excluded.extend(available.iter().map(|c| c.0.to_string()));
                }
            });
            for c in &available {
                let mut on = !m.excluded.contains(c.0);
                if ui.checkbox(&mut on, c.2).changed() {
                    if on {
                        m.excluded.remove(c.0);
                    } else {
                        m.excluded.insert(c.0.into());
                    }
                }
            }
        });
        let ids = available
            .iter()
            .filter(|c| !m.excluded.contains(c.0))
            .map(|c| c.0.to_string())
            .collect::<Vec<_>>();
        ui.horizontal_wrapped(|ui| {
            if m.health.running() {
                if ui
                    .button("Dismiss pending result")
                    .on_hover_text("Ignore the result. Work already sent to Oracle may continue.")
                    .clicked()
                {
                    m.health = Task::default();
                }
            } else if ui
                .add_enabled(
                    !ids.is_empty(),
                    egui::Button::image_and_text(
                        toad_icons::img(toad_icons::HEALTH_CHECK, 16.),
                        format!("Run {} checks", ids.len()),
                    ),
                )
                .clicked()
                && let Some(id) = self.active_session_id.clone()
            {
                let sessions = self.sessions.clone();
                m.health.start(&self.rt, ctx, async move {
                    let live = sessions.get(&id).await.map_err(|e| e.to_string())?;
                    spool
                        .observe(live.backend.run_health_check(Some(ids)))
                        .await
                        .map_err(|e| e.to_string())
                });
            }
            if ui.button("Load local history").clicked() {
                match self.store.list_health_runs(50) {
                    Ok(list) => m.history = list,
                    Err(e) => m.health.error = Some(e.to_string()),
                }
            }
            if !m.history.is_empty() {
                egui::ComboBox::from_id_salt("health_history")
                    .selected_text("Previous reports")
                    .show_ui(ui, |ui| {
                        for r in &m.history {
                            if ui
                                .selectable_label(
                                    false,
                                    format!("{} · {}", r.database, r.timestamp),
                                )
                                .clicked()
                            {
                                w.health_check_run = Some(r.clone());
                            }
                        }
                    });
            }
        });
        let Some(run) = &w.health_check_run else {
            design::empty(
                ui,
                "No results yet",
                "Choose checks and run them on this connection.",
            );
            return;
        };
        ui.label(format!(
            "{} · {} · {} passed · {} warnings · {} critical · {} unavailable",
            run.database,
            run.timestamp,
            run.summary_ok,
            run.summary_warn,
            run.summary_crit,
            run.items
                .iter()
                .filter(|i| i.severity == "UNAVAILABLE")
                .count()
        ));
        let cols = [
            "Category",
            "Check",
            "Severity",
            "Observed",
            "Threshold",
            "Recommendation",
        ]
        .map(String::from);
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut m.only_issues, "Issues only");
            ui.add(theme::text_field(&mut m.filter).hint_text("Filter findings"));
        });
        let rows = filter_grid_rows(
            run.items
                .iter()
                .filter(|i| !m.only_issues || i.severity != "OK")
                .map(|i| {
                    [
                        &i.category,
                        &i.name,
                        &i.severity,
                        &i.observed,
                        &i.threshold,
                        &i.recommendation,
                    ]
                    .map(|s| Value::from(s.as_str()))
                    .to_vec()
                })
                .collect(),
            &m.filter,
        );
        if ui.button("Copy CSV").clicked() {
            ctx.copy_text(rows_to_csv(&cols, &rows));
        }
        egui::ScrollArea::both().show(ui, |ui| {
            render_toad_grid(ui, "hc_grid", &cols, &rows, &mut w.grid_sorts, None);
        });
    }
}

pub(super) fn select_sql(sql: &str) -> Result<&str, String> {
    let text = sql
        .trim()
        .strip_suffix(';')
        .unwrap_or(sql.trim())
        .trim_end();
    if !crate::db::editor::independent_read(text)
        || sql_engine::code_tokens(text).any(|m| {
            matches!(
                m.as_str().to_ascii_uppercase().as_str(),
                ";" | "INSERT"
                    | "DELETE"
                    | "UPDATE"
                    | "MERGE"
                    | "FUNCTION"
                    | "PROCEDURE"
                    | "INTO"
                    | "NEXTVAL"
            )
        })
    {
        return Err("Use one SELECT without locking or DML.".into());
    }
    Ok(text)
}

#[derive(Clone)]
pub(super) struct Spool {
    target: Option<(Arc<UserStore>, String, mpsc::UnboundedSender<AsyncMsg>)>,
}
impl VoadApp {
    pub(super) fn tool_spool(&self) -> Spool {
        Spool {
            target: (self.options.spool_sql_to_screen || self.options.spool_sql_to_file).then(
                || {
                    (
                        self.store.clone(),
                        self.active_session()
                            .map(|s| s.alias.clone())
                            .unwrap_or_default(),
                        self.tx.clone(),
                    )
                },
            ),
        }
    }
}
impl Spool {
    pub(super) async fn observe<T>(self, f: impl std::future::Future<Output = T>) -> T {
        use crate::db::monitor::TRACE;
        let Some((store, label, tx)) = self.target else {
            return f.await;
        };
        let (result, entries) = TRACE
            .scope(Default::default(), async move {
                let data = f.await;
                (data, TRACE.with(|l| l.take()))
            })
            .await;
        if !entries.is_empty() {
            let report = tx.clone();
            if let Err(e) = tokio::task::spawn_blocking(move || {
                let mut failure = None;
                for entry in entries {
                    if let Err(e) = store.add_spool(
                        &label,
                        &entry.sql,
                        entry.elapsed,
                        if entry.ok { "OK" } else { "ERROR" },
                        "Tool",
                    ) {
                        failure = Some(e.to_string());
                    }
                }
                if let Some(e) = failure {
                    let _ = report.send(AsyncMsg::ToolSpoolError(e));
                }
            })
            .await
            {
                let _ = tx.send(AsyncMsg::ToolSpoolError(e.to_string()));
            }
        }
        result
    }
}

impl EditorTab {
    pub(super) fn analyze(&mut self) {
        self.review.source.clone_from(&self.sql);
        self.last_analysis = Some(sql_engine::analyze_code(&self.sql));
        self.reveal(EditorBottomTab::CodeAnalysis);
    }
}

type Sorts = HashMap<String, (usize, bool)>;
pub(super) fn analysis_view(
    ui: &mut egui::Ui,
    tab: &mut EditorTab,
    sorts: &mut Sorts,
    id: egui::Id,
) {
    ui.horizontal_wrapped(|ui| {
        if toad_icons::icon_text_btn(ui, toad_icons::REFRESH, "Analyze again", false).clicked() {
            tab.analyze();
        }
        egui::ComboBox::from_id_salt("analysis-severity")
            .selected_text(if tab.review.severity.is_empty() {
                "All levels"
            } else {
                &tab.review.severity
            })
            .show_ui(ui, |ui| {
                for label in ["", "Error", "Warning", "Advisory"] {
                    ui.selectable_value(
                        &mut tab.review.severity,
                        label.into(),
                        if label.is_empty() {
                            "All levels"
                        } else {
                            label
                        },
                    );
                }
            });
        ui.add(theme::text_field(&mut tab.review.filter).hint_text("Rule, category or message"));
    });
    let Some(report) = &tab.last_analysis else {
        ui.weak("Analyze this document to review its SQL.");
        return;
    };
    let stale = tab.sql != tab.review.source;
    if stale {
        ui.label("SQL has changed. Analyze again before navigating.");
    }
    ui.label(format!(
        "{} lines · Complexity {} · Halstead volume {:.1} · Maintainability {:.1}",
        report.lines_of_code,
        report.cyclomatic_complexity,
        report.halstead_volume,
        report.maintainability_index
    ));
    let cols = ["Line", "Level", "Rule", "Category", "Message", "Suggestion"].map(String::from);
    let rows = filter_grid_rows(
        report
            .violations
            .iter()
            .filter(|v| tab.review.severity.is_empty() || v.severity == tab.review.severity)
            .map(|v| {
                vec![
                    Value::from(v.line),
                    Value::from(v.severity.as_str()),
                    Value::from(v.rule_id),
                    Value::from(v.category.as_str()),
                    Value::from(v.message.as_str()),
                    Value::from(v.tip.as_str()),
                ]
            })
            .collect(),
        &tab.review.filter,
    );
    if rows.is_empty() {
        ui.weak("No matching findings.");
        return;
    }
    if ui
        .button(format!("Copy {} findings as CSV", rows.len()))
        .clicked()
    {
        ui.ctx().copy_text(rows_to_csv(&cols, &rows));
    }
    if let Some(i) = render_toad_grid(ui, "ca_grid", &cols, &rows, sorts, None)
        && !stale
        && let Some(line) = rows.get(i).and_then(|r| r[0].as_u64())
        && let Some(pos) = editor_tools::goto_line(&tab.sql, line as usize)
    {
        editor_tools::set_cursor(ui.ctx(), id, pos..pos);
        ui.ctx().memory_mut(|m| m.request_focus(id));
    }
}
pub(super) fn compare_plans(
    ui: &mut egui::Ui,
    left: &ExplainPlanResult,
    right: &ExplainPlanResult,
) {
    egui::Grid::new("plan-comparison")
        .striped(true)
        .show(ui, |ui| {
            for h in [
                "Plan",
                "Steps",
                "Cost",
                "Est. rows",
                "Bytes",
                "CPU cost",
                "I/O cost",
            ] {
                ui.strong(h);
            }
            ui.end_row();
            for (label, p) in [("Original", left), ("New", right)] {
                ui.label(label);
                ui.label(p.nodes.len().to_string());
                if let Some(n) = p.nodes.first() {
                    for v in [n.cost, n.cardinality, n.bytes, n.cpu_cost, n.io_cost] {
                        ui.label(v.to_string());
                    }
                }
                ui.end_row();
            }
        });
    ui.weak("Optimizer estimates only. Compare results and runtime separately.");
    for (title, plan) in [("Original SQL and plan", left), ("New SQL and plan", right)] {
        ui.collapsing(title, |ui| {
            ui.code(&plan.sql);
            ui.code(&plan.dbms_xplan_text);
        });
    }
}
pub(super) fn plan_view(ui: &mut egui::Ui, tab: &mut EditorTab, sorts: &mut Sorts) {
    let Some(plan) = &tab.last_plan else {
        ui.weak("Use Explain Plan (Ctrl+E) to inspect a statement.");
        return;
    };
    theme::choice_tabs(
        ui,
        &[
            (0, "Tree"),
            (1, "DBMS_XPLAN"),
            (2, "Summary"),
            (3, "Compare"),
        ],
        &mut tab.review.mode,
        "Plan views",
    );
    ui.horizontal_wrapped(|ui| {
        ui.label(format!(
            "{} steps · {} ms",
            plan.nodes.len(),
            plan.elapsed_ms
        ));
        if ui.button("Copy plan").clicked() {
            ui.ctx().copy_text(plan.dbms_xplan_text.clone());
        }
        ui.collapsing("Statement", |ui| {
            ui.code(&plan.sql);
        });
    });
    match tab.review.mode {
        1 => {
            egui::ScrollArea::both().show(ui, |ui| {
                ui.code(&plan.dbms_xplan_text);
            });
        }
        2 => {
            egui::ScrollArea::vertical().show(ui, |ui| {
                for n in &plan.nodes {
                    ui.label(format!(
                        "{}  {} {} {} · {} estimated rows · cost {}",
                        n.id, n.operation, n.options, n.object_name, n.cardinality, n.cost
                    ));
                }
            });
        }
        3 => {
            if let Some(prior) = &tab.review.previous {
                egui::ScrollArea::both().show(ui, |ui| compare_plans(ui, prior, plan));
            } else {
                ui.weak("Generate another plan in this document to compare estimates.");
            }
        }
        _ => {
            if let Some(n) = tab.review.step.and_then(|i| plan.nodes.get(i)) {
                ui.label(format!(
                    "Step {} · {} {} · CPU {} · I/O {}",
                    n.id, n.object_type, n.optimizer, n.cpu_cost, n.io_cost
                ));
                if !n.access_predicates.is_empty() {
                    ui.label(format!("Access  {}", n.access_predicates));
                }
                if !n.filter_predicates.is_empty() {
                    ui.label(format!("Filter  {}", n.filter_predicates));
                }
            }
            let cols = [
                "ID",
                "Operation",
                "Options",
                "Owner",
                "Object",
                "Cost",
                "Rows",
                "Bytes",
                "Parent",
            ]
            .map(String::from);
            let rows = plan
                .nodes
                .iter()
                .map(|n| {
                    vec![
                        Value::from(n.id),
                        Value::from(format!("{}{}", "  ".repeat(n.depth), n.operation)),
                        Value::from(n.options.as_str()),
                        Value::from(n.object_owner.as_str()),
                        Value::from(n.object_name.as_str()),
                        Value::from(n.cost),
                        Value::from(n.cardinality),
                        Value::from(n.bytes),
                        Value::from(n.parent_id),
                    ]
                })
                .collect::<Vec<_>>();
            if let Some(row) =
                render_toad_grid(ui, "xplan_grid", &cols, &rows, sorts, tab.review.step)
            {
                tab.review.step = Some(row);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{make_app, oracle_request};
    use super::*;
    #[test]
    fn optimizer_and_builder_accept_only_one_query() {
        assert_eq!(
            select_sql(" /* review */ select ';' from dual; ").unwrap(),
            "/* review */ select ';' from dual"
        );
        for sql in [
            "select * from t for update",
            "delete from t",
            "select * from t; drop table t",
            "with f as (select 1 from dual) update t set x=1",
            "select seq.nextval from dual",
            "",
        ] {
            assert!(select_sql(sql).is_err(), "{sql}");
        }
    }
    #[test]
    fn analysis_scopes_predicates_and_preserves_source_lines() {
        let report = sql_engine::analyze_code(
            "-- select * from t\n/* DBMS_SQL */\nselect 'select * from t' from dual;\ndelete from t\nwhere id=1;\nupdate t set x=(select max(x) from s where a=1);\ndelete from t;\nselect * from t;",
        );
        let found = report
            .violations
            .iter()
            .map(|v| (v.rule_id, v.line))
            .collect::<Vec<_>>();
        assert_eq!(found, [(4202, 6), (4201, 7), (2104, 8)]);
    }
    #[tokio::test]
    async fn a_replaced_task_cannot_update_the_new_view() {
        let ctx = egui::Context::default();
        let mut task = Task::<usize>::default();
        let rt = tokio::runtime::Handle::current();
        task.start(&rt, &ctx, async { Ok(99) });
        task.start(&rt, &ctx, async { Err("denied".into()) });
        tokio::task::yield_now().await;
        let mut output = ctx.run_ui(Default::default(), |ui| {
            assert_eq!(task.poll(ui), None);
        });
        output.textures_delta.clear();
        assert_eq!(task.error.as_deref(), Some("denied"));
        task.start(&rt, &ctx, async { Ok(3) });
        tokio::task::yield_now().await;
        let mut data = None;
        let mut output = ctx.run_ui(Default::default(), |ui| {
            if let Some(value) = task.poll(ui) {
                data = Some(value);
            }
        });
        output.textures_delta.clear();
        assert_eq!(data, Some(3));
        assert!(task.error.is_none());
    }
    #[tokio::test]
    #[ignore = "Disposable XEPDB1 only. Requires VOAD_QA and VOAD_LIMITED with the QA fixture."]
    async fn oracle_ten47() -> anyhow::Result<()> {
        let (mut app, _ctx) = make_app();
        let mut req = oracle_request()?;
        assert_eq!(req.user, "VOAD_QA");
        assert_eq!(req.host, "127.0.0.1");
        assert_eq!(req.port, 11547);
        assert_eq!(req.service_name.to_uppercase(), "XEPDB1");
        req.read_only = false;
        let info = app.sessions.connect(req.clone()).await?;
        app.active_session_id = Some(info.session_id.clone());
        let live = app.sessions.get(&info.session_id).await?;
        let db = live.backend.as_ref();
        app.options.spool_sql_to_screen = true;
        app.store.save_options(&app.options)?;
        let snapshot = app.tool_spool().observe(db.get_database_browser()).await?;
        for (key, _) in crate::db::monitor::SECTIONS {
            anyhow::ensure!(
                snapshot[key]["rows"].is_array(),
                "{key} unavailable {}",
                snapshot[key]["error"]
            );
        }
        assert!(
            !snapshot["parameters"]["rows"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            app.store.list_spool()?.len(),
            crate::db::monitor::SECTIONS.len()
        );
        let checks = db.run_health_check(None).await?;
        for check in &checks.items {
            anyhow::ensure!(
                check.severity != "UNAVAILABLE",
                "{} {}",
                check.name,
                check.observed
            );
        }
        assert_eq!(checks.items.len(), CHECKS.len());
        assert_eq!(
            db.run_health_check(Some(vec!["hc_files".into()]))
                .await?
                .items
                .len(),
            1
        );
        assert!(db.run_health_check(Some(vec![])).await.is_err());
        req.user = std::env::var("VOAD_TEST_LIMITED_USER")?;
        req.password = std::env::var("VOAD_TEST_LIMITED_PASSWORD")?;
        let restricted = app.sessions.connect(req).await?;
        let low = app.sessions.get(&restricted.session_id).await?;
        let partial = low.backend.get_database_browser().await?;
        assert!(partial["parameters"]["error"].is_string());
        assert!(partial["nls"]["rows"].is_array());
        assert_eq!(
            low.backend
                .run_health_check(Some(vec!["hc_files".into()]))
                .await?
                .items[0]
                .severity,
            "UNAVAILABLE"
        );
        let id = uuid::Uuid::new_v4().simple().to_string()[..8].to_uppercase();
        let name = format!("VOAD_{id}");
        let file = format!("/opt/oracle/oradata/XE/XEPDB1/{name}.dbf");
        let extra = format!("/opt/oracle/oradata/XE/XEPDB1/{name}_2.dbf");
        db.execute_statement(
            &format!("CREATE SMALLFILE TABLESPACE {name} DATAFILE '{file}' SIZE 4M"),
            1,
        )
        .await?;
        let resized = tablespace_ddl(None, &file, 6, false).unwrap();
        let add = tablespace_ddl(Some(&name), &extra, 4, false).unwrap();
        let verified = async {
            for ddl in [resized, add] {
                db.execute_statement(ddl.trim_end_matches(';'), 1).await?;
            }
            let data = db.get_tablespaces().await?;
            let rows = data["files"]["rows"].as_array().unwrap();
            anyhow::ensure!(
                rows.iter()
                    .any(|r| r[2] == file && r[3].as_f64() == Some(6.0))
                    && rows
                        .iter()
                        .any(|r| r[2] == extra && r[3].as_f64() == Some(4.0)),
                "unexpected file state {:?}",
                rows.iter().filter(|r| r[0] == name).collect::<Vec<_>>()
            );
            anyhow::Ok(())
        }
        .await;
        db.execute_statement(
            &format!("DROP TABLESPACE {name} INCLUDING CONTENTS AND DATAFILES"),
            1,
        )
        .await?;
        verified?;
        super::super::schema_design::oracle_design_fixture(db, &id).await?;
        Ok(())
    }
}
