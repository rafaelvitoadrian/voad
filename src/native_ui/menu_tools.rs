#[path="tool_presets.rs"]
mod presets;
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
        let value=self.poll_task(ui);
        if let Some(err) = &self.error { theme::error_banner(ui,err); }
        value
    }
    pub(super) fn poll_task(&mut self, ui: &mut egui::Ui) -> Option<T> {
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
        None
    }
}
#[derive(Default)]
pub(super) struct Monitor {
    profiles: presets::Profiles,
    overview_kind:usize,
    pub browser: Task<Value>,
    overview:bool,
    instances:Task<Vec<Vec<Value>>>,
    instance_rows:Vec<Vec<Value>>,
    selected_instances:std::collections::BTreeSet<String>,
    browser_print: Option<super::grid_analysis::PrintPreview>,
    health_print: Option<super::grid_analysis::PrintPreview>,
    health: Task<HealthCheckRun>,
    differences: super::tool_files::Output,
    findings: super::tool_files::Output,
    pub growth: super::tablespaces::Growth,
    pub manager: super::space_manager::Manager,
    pub space: Task<Value>,
    pub apply: Task<String>,
    pub preview: Option<String>,
    pub result: String,
    excluded: std::collections::BTreeSet<String>,
    filter: String,
    pub graphs: bool,
    pub pdb: super::pdb::Pdb,
    health_page: usize,
    percent: u8,
    checked_only: bool,
    check_search: String,
    prior: Option<HealthCheckRun>,
    changes_only: bool,
    only_issues: bool,
    history: Vec<HealthCheckRun>,
}
impl Monitor {
    pub fn close(&mut self, w: WindowId) {
        match w {
            WindowId::Tool(ActiveView::HealthCheck) => self.health = Task::default(),
            WindowId::Tool(ActiveView::DatabaseBrowser) => {
                self.pdb.reset();
                self.instances=Task::default();
                self.instance_rows.clear();
                self.selected_instances.clear();
                self.overview=false;
                self.browser = Task::default();
            }
            WindowId::Tool(ActiveView::Tablespaces) => {
                self.space = Task::default();
                self.manager = Default::default();
                self.preview = None;
            }
            _ => (),
        }
    }
}
#[derive(Default)]
pub(super) struct Review {
    profiles: presets::Profiles,
    cursors:Task<Vec<Vec<Value>>>,
    children:Vec<Vec<Value>>,
    pub previous: Option<ExplainPlanResult>,
    print: Option<super::grid_analysis::PrintPreview>,
    include_sql: bool,
    cached: Task<ExplainPlanResult>,
    sql_id: String,
    child: u32,
    pub step: Option<usize>,
    pub mode: usize,
    pub severity: String,
    pub filter: String,
    pub source: String,
    pub plan: super::tool_files::PlanTools,
    muted: std::collections::BTreeSet<u32>,
    accepted: std::collections::BTreeSet<(u32, usize)>,
    focus: Option<(u32, usize)>,
    profile_message: String,
    report: super::tool_files::Output,
}
pub(super) const INSTANCE_SQL:&str="SELECT i.instance_name,i.host_name,i.version,i.status,d.name,d.open_mode,d.database_role FROM v$instance i CROSS JOIN v$database d";
const OVERVIEW:[(&str,&str,[&str;7]);3]=[
    ("Instance",INSTANCE_SQL,["Instance","Host","Version","Status","Database","Open mode","Role"]),
    ("Cluster","SELECT inst_id,instance_name,host_name,status,database_status,thread#,startup_time FROM gv$instance ORDER BY inst_id",["ID","Instance","Host","Status","DB status","Thread","Startup"]),
    ("Containers","SELECT con_id,name,open_mode,restricted,open_time,total_size,block_size FROM v$containers ORDER BY con_id",["ID","Container","Mode","Restricted","Opened","Bytes","Block size"])
];
fn cursor_query(id:&str)->anyhow::Result<String>{
    anyhow::ensure!(id.len()==13&&id.bytes().all(|b|b.is_ascii_lowercase()||b.is_ascii_digit()),"Use a 13-character SQL ID.");
    Ok(format!("SELECT child_number,plan_hash_value,executions,rows_processed,buffer_gets,elapsed_time FROM v$sql WHERE sql_id='{id}' ORDER BY child_number"))
}
fn print_button(ui:&mut egui::Ui, title:&str,cols:&[String],rows:&[Vec<Value>],slot:&mut Option<super::grid_analysis::PrintPreview>){
    if ui.add_enabled(!rows.is_empty(),egui::Button::new("Print preview…")).clicked(){
        *slot=Some(super::grid_analysis::PrintPreview::new(title,cols,rows.iter().map(Vec::as_slice)));
    }
}
impl VoadApp {
    pub(super) fn cached_plan_controls(&mut self,ui:&mut egui::Ui,index:usize){
        let Some(sid)=self.active_session_id.clone() else{return};
        if self.active_session().is_none_or(|s|s.is_sandbox){return;}
        let spool=self.tool_spool();
        let r=&mut self.workspace.editor_tabs[index].review;
        if let Some(rows)=r.cursors.poll(ui){r.children=rows;}
        if let Some(plan)=r.cached.poll(ui){
            r.plan.loaded=Some(plan); r.plan.imported=true; r.step=None;
        }
        ui.collapsing("Load cached plan",|ui|{
            ui.horizontal_wrapped(|ui|{
                let changed=ui.add(theme::text_field(&mut r.sql_id).hint_text("SQL ID").desired_width(150.)).changed();
                ui.label("Child");
                if ui.add(egui::DragValue::new(&mut r.child)).changed()||changed{r.cached=Task::default();}
                let id=r.sql_id.trim().to_ascii_lowercase();
                if changed{r.children.clear();r.cursors=Task::default();}
                let query=cursor_query(&id);
                if ui.add_enabled(query.is_ok()&&!r.cursors.running(),egui::Button::new("Find child cursors")).clicked() && let Ok(sql)=query{
                    r.children.clear();
                    let sessions=self.sessions.clone();
                    let key=sid.clone();
                    r.cursors.start(&self.rt,ui.ctx(),spool.clone().observe(async move{
                        let live=sessions.get(&key).await.map_err(|e|e.to_string())?;
                        let result=live.backend.execute_statement(&sql,10001).await.map_err(|e|e.to_string())?;
                        match result.rows.len(){0=>Err("No matching cursors on this instance.".into()),10001.. =>Err("More than 10,000 cursors. Enter the child number directly.".into()),_=>Ok(result.rows)}
                    }));
                }
                if !r.children.is_empty(){
                    egui::ComboBox::from_id_salt("cached-child").selected_text("Choose plan").show_ui(ui,|ui|{
                        for row in &r.children{
                            if row.len()==6 && let Some(child)=row[0].as_u64().and_then(|n|u32::try_from(n).ok()){
                                let label=format!("#{} · hash {} · {} executions · {} rows · {} buffers · {} µs",child,row[1],row[2],row[3],row[4],row[5]);
                                if ui.selectable_value(&mut r.child,child,label).changed(){r.cached=Task::default();}
                            }
                        }
                    });
                }
                let child=r.child;
                if ui.add_enabled(id.len()==13&&!r.cached.running(),egui::Button::new("Load cursor")).clicked(){
                    let sessions=self.sessions.clone();
                    r.cached.start(&self.rt,ui.ctx(),spool.observe(async move{
                        let live=sessions.get(&sid).await.map_err(|e|e.to_string())?;
                        live.backend.cached_plan(&id,child).await.map_err(|e|e.to_string())
                    }));
                }
            });
            ui.weak("Reads V$SQL_PLAN on this instance. Statement text is limited to the first 1,000 bytes.");
        });
    }
    pub(super) fn load_db_browser(&mut self, ctx: &egui::Context) {
        self.workspace.monitor.pdb.reset();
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
    fn render_instance_overview(&mut self,ctx:&egui::Context,ui:&mut egui::Ui){
        let spool=self.tool_spool();
        let m=&mut self.workspace.monitor;
        if let Some(rows)=m.instances.poll(ui){m.instance_rows=rows;}
        ui.add_enabled_ui(!m.instances.running(),|ui|{
            ui.horizontal_wrapped(|ui|{
                for (i,(name,_,_)) in OVERVIEW.iter().enumerate(){
                    if ui.selectable_value(&mut m.overview_kind,i,*name).changed(){m.instance_rows.clear();}
                }
            });
        });
        let (_,query,headers)=OVERVIEW[m.overview_kind];
        m.selected_instances.retain(|key|self.active_sessions.iter().any(|s|s.session_id==*key));
        ui.horizontal_wrapped(|ui|{
            for session in &self.active_sessions{
                if session.is_sandbox{continue;}
                let id=&session.session_id;
                let mut selected=m.selected_instances.contains(id);
                if ui.push_id(id,|ui|ui.add_enabled(!m.instances.running(),egui::Checkbox::new(&mut selected,format!("{} · {}@{}",session.alias,session.user,session.database)))).inner.changed(){
                    m.instance_rows.clear();
                    if selected{m.selected_instances.insert(id.clone());}else{m.selected_instances.remove(id);}
                }
            }
            if ui.add_enabled(!m.selected_instances.is_empty()&&!m.instances.running(),egui::Button::new("Refresh selected databases")).clicked(){
                let sessions=self.sessions.clone();
                let targets=self.active_sessions.iter().filter(|s|m.selected_instances.contains(&s.session_id)).cloned().collect::<Vec<_>>();
                m.instance_rows.clear();
                m.instances.start(&self.rt,ctx,async move{
                    let mut rows=vec![];
                    for target in targets{
                        let mut recorder=spool.clone();
                        if let Some((_,label,_))=&mut recorder.target{label.clone_from(&target.alias);}
                        let prefix=vec![target.alias.into(),target.database.into()];
                        let sample=recorder.observe(async{
                            let live=sessions.get(&target.session_id).await?;
                            let result=live.backend.execute_statement(query,10001).await?;
                            anyhow::ensure!(!result.rows.is_empty(),"No visible rows.");
                            anyhow::ensure!(result.rows.len()<=10000,"Over 10,000 rows.");
                            Ok::<_,anyhow::Error>(result.rows)
                        }).await;
                        match sample{
                            Ok(data)=>for v in data{let mut row=prefix.clone();row.extend(v);row.push("OK".into());rows.push(row);}
                            Err(e)=>{let mut row=prefix;row.resize(9,Value::Null);row.push(e.to_string().into());rows.push(row);}
                        }
                    }
                    Ok(rows)
                });
            }
        });
        if m.instance_rows.is_empty(){ui.weak("Select open Oracle connections to compare their current instance and database state.");return;}
        let cols=["Connection","Service"].into_iter().chain(headers).chain(["Result"]).map(String::from).collect::<Vec<_>>();
        print_button(ui,"Database overview",&cols,&m.instance_rows,&mut m.browser_print);
        if ui.button("Copy overview").clicked(){ctx.copy_text(rows_to_csv(&cols,&m.instance_rows));}
        egui::ScrollArea::both().show(ui,|ui|{render_voad_grid(ui,"database-overview",&cols,&m.instance_rows,&mut self.workspace.grid_sorts,None);});
    }
    pub(super) fn render_browser(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        super::grid_analysis::PrintPreview::show(ctx,ui.scope_id().with("browser-print"),&mut self.workspace.monitor.browser_print);
        if let Some(data) = self.workspace.monitor.browser.poll(ui) {
            self.workspace.db_browser_data = Some(data);
        }
        let pending = self.workspace.monitor.browser.running();
        ui.horizontal_wrapped(|ui| {
            let m=&mut self.workspace.monitor;
            if ui.selectable_label(!m.overview&&!m.graphs,"Grids").clicked(){m.graphs=false;m.overview=false;}
            if ui.selectable_label(!m.overview&&m.graphs,"Graphs").clicked(){m.graphs=true;m.overview=false;}
            ui.selectable_value(&mut m.overview,true,"Multiple databases");
            if voad_icons::icon_text_btn(ui, voad_icons::SESSION_BROWSER, "Session Browser", false)
                .clicked()
            {
                self.switch_view(ctx, ActiveView::SessionBrowser);
            }
            if voad_icons::icon_text_btn(ui, voad_icons::TABLESPACES, "Tablespaces", false)
                .clicked()
            {
                self.switch_view(ctx, ActiveView::Tablespaces);
            }
            if ui.button("Redo Log Manager").clicked() {
                self.open_database_tool("RedoLogManager1");
            }
            if ui.button("SGA Trace").clicked() {
                self.open_database_tool("TraceOptimization1");
            }
        });
        if self.workspace.monitor.overview{self.render_instance_overview(ctx,ui);return;}
        ui.horizontal_wrapped(|ui| {
            if pending {
                if ui
                    .button("Dismiss pending result")
                    .on_hover_text("Ignore the result. Work already sent to Oracle may continue.")
                    .clicked()
                {
                    self.workspace.monitor.browser = Task::default();
                }
            } else if voad_icons::icon_text_btn(
                ui,
                voad_icons::REFRESH,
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
        self.pdb_actions(ui, ctx);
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
        if w.monitor.graphs {
            egui::ScrollArea::vertical()
                .id_salt("browser-graphs")
                .show(ui, |ui| {
                    for (key, label, field) in [
                        ("sga", "NAME", "MB"),
                        ("pool_area", "NAME", "MB"),
                        ("space_usage", "TABLESPACE_NAME", "PCT_USED"),
                        ("top_sessions", "USERNAME", "CPU_TIME"),
                        ("datafile_io", "FILE_NAME", "TOTAL_IO"),
                        ("system_waits", "EVENT", "TIME_WAITED"),
                        ("log_switches", "LOG_DAY", "SWITCHES"),
                    ] {
                        let Some(section) = map.get(key) else {
                            continue;
                        };
                        ui.strong(format!("{} · {}", prettify_tab_name(key), field));
                        if let Some(e) = section["error"].as_str() {
                            theme::error_banner(ui, e);
                            continue;
                        }
                        if let Some((cols, rows)) = extract_tabular(section) {
                            let points = filter_grid_rows(rows, &w.db_browser_filter)
                                .into_iter()
                                .filter_map(|row| {
                                    Some((
                                        json_cell_to_string(column_value(&cols, &row, label)?),
                                        column_value(&cols, &row, field)?.as_f64()?,
                                    ))
                                })
                                .take(10)
                                .collect::<Vec<_>>();
                            let max = if field == "PCT_USED" {
                                100.0
                            } else {
                                points.iter().map(|p| p.1).fold(1., f64::max)
                            };
                            if points.is_empty() {
                                ui.weak("No matching data.");
                            }
                            for (label, value) in points {
                                ui.add(
                                    egui::ProgressBar::new((value / max).clamp(0., 1.) as f32)
                                        .text(format!("{label}   {value}")),
                                );
                            }
                        }
                        ui.separator();
                    }
                });
            return;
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
            if let Some((cols,rows))=extract_tabular(section){
                let filtered=filter_grid_rows(rows,&w.db_browser_filter);
                print_button(ui,&format!("Database Browser · {}",w.db_browser_tab),&cols,&filtered,&mut w.monitor.browser_print);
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
        let identity = self
            .active_session()
            .map(|s| format!("{} · {} · {}", s.alias, s.database, s.user))
            .unwrap_or_default();
        let sandbox = self.active_session().is_some_and(|s| s.is_sandbox);
        let w = &mut self.workspace;
        let m = &mut w.monitor;
        super::grid_analysis::PrintPreview::show(ctx,ui.scope_id().with("health-print"),&mut m.health_print);
        if let Some(mut run) = m.health.poll(ui) {
            run.database = format!("{} · {}", identity, run.database);
            m.prior = self
                .store
                .list_health_runs(1000)
                .unwrap_or_default()
                .into_iter()
                .find(|r| r.database == run.database);
            m.health_page = 0;
            m.history.clear();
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
        if m.percent == 0 || sandbox {
            m.percent = 90;
        }
        ui.collapsing("Checks and settings", |ui| {
            if !sandbox && let Some((excluded,percent))=m.profiles.show(ui,&self.store,"health-profiles",||(m.excluded.clone(),m.percent)){
                m.excluded=excluded;
                m.percent=percent.clamp(1,100);
            }
            if !sandbox {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Capacity threshold");
                    ui.add(
                        egui::DragValue::new(&mut m.percent)
                            .range(1..=100)
                            .suffix("%"),
                    );
                    ui.weak("Tablespaces, resources and extents");
                });
            }
            ui.horizontal_wrapped(|ui| {
                ui.add(theme::text_field(&mut m.check_search).hint_text("Filter checks"));
                ui.checkbox(&mut m.checked_only, "Show checked items only");
                if ui.button("Save settings").clicked() {
                    match self
                        .store
                        .save_tool_setting(&format!("health:{identity}"), &(&m.excluded, m.percent))
                    {
                        Ok(()) => w.status_text = "Check selection saved.".into(),
                        Err(e) => w.status_text = e.to_string(),
                    }
                }
                if ui.button("Load settings").clicked() {
                    let settings: Option<(std::collections::BTreeSet<String>, u8)> =
                        self.store.load_tool_setting(&format!("health:{identity}"));
                    if let Some((excluded, pct)) = settings {
                        m.excluded = excluded;
                        m.percent = if sandbox { 90 } else { pct.clamp(1, 100) };
                    } else {
                        w.status_text = "No saved settings on this connection.".into();
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                if ui.button("Select all").clicked() {
                    m.excluded.clear();
                }
                egui::ComboBox::from_id_salt("health-presets").selected_text("Select category").show_ui(ui,|ui|{
                    for group in available.iter().map(|c|c.1).collect::<std::collections::BTreeSet<_>>(){
                        if ui.button(group).clicked(){m.excluded=available.iter().filter(|c|c.1!=group).map(|c|c.0.to_string()).collect();ui.close();}
                    }
                });
                if ui.button("Clear selection").clicked() {
                    m.excluded.extend(available.iter().map(|c| c.0.to_string()));
                }
            });
            egui::ScrollArea::vertical()
                .max_height(160.)
                .id_salt("checks")
                .show(ui, |ui| {
                    for c in &available {
                        if (m.checked_only && m.excluded.contains(c.0))
                            || !format!("{} {}", c.1, c.2)
                                .to_lowercase()
                                .contains(&m.check_search.to_lowercase())
                        {
                            continue;
                        }
                        let mut on = !m.excluded.contains(c.0);
                        if ui
                            .checkbox(&mut on, c.2.replace("90%", &format!("{}%", m.percent)))
                            .changed()
                        {
                            if on {
                                m.excluded.remove(c.0);
                            } else {
                                m.excluded.insert(c.0.into());
                            }
                        }
                    }
                });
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
                        voad_icons::img(ui, voad_icons::HEALTH_CHECK, 16.),
                        format!("Run {} checks", ids.len()),
                    ),
                )
                .clicked()
                && let Some(id) = self.active_session_id.clone()
            {
                let sessions = self.sessions.clone();
                let pct = m.percent;
                m.health.start(&self.rt, ctx, async move {
                    let live = sessions.get(&id).await.map_err(|e| e.to_string())?;
                    spool
                        .observe(live.backend.run_health_threshold(Some(ids), pct))
                        .await
                        .map_err(|e| e.to_string())
                });
            }
            if ui.button("Load local history").clicked() {
                match self.store.list_health_runs(50) {
                    Ok(list) => {
                        m.history = list
                            .into_iter()
                            .filter(|r| r.database.starts_with(&format!("{identity} · ")))
                            .collect()
                    }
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
                                m.prior = m
                                    .history
                                    .iter()
                                    .find(|old| {
                                        old.database == r.database && old.timestamp < r.timestamp
                                    })
                                    .cloned();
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
        theme::choice_tabs(
            ui,
            &[(0, "Report Output"), (1, "Diffs Since Last Run")],
            &mut m.health_page,
            "Report",
        );
        if m.health_page == 1 {
            let Some(earlier) = &m.prior else {
                ui.weak("Run a second report on the same database to see differences.");
                return;
            };
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("Compared with {}", earlier.timestamp));
                ui.checkbox(&mut m.changes_only, "Show differences only");
            });
            let cols = [
                "Check",
                "Previous status",
                "Current status",
                "Previous value",
                "Current value",
                "Previous threshold",
                "Current threshold",
                "Previous recommendation",
                "Current recommendation",
            ]
            .map(String::from);
            let rows = health_delta(earlier, run, m.changes_only);
            if rows.is_empty() {
                ui.weak("No differences.");
            }
            print_button(ui,"Health Check · Differences",&cols,&rows,&mut m.health_print);
            if ui.button("Copy differences as CSV").clicked() {
                ctx.copy_text(rows_to_csv(&cols, &rows));
            }
            ui.collapsing("Save differences", |ui| {
                m.differences
                    .controls(ui, "csv", false, || Ok(rows_to_csv(&cols, &rows)));
            });
            render_voad_grid(ui, "health_delta", &cols, &rows, &mut w.grid_sorts, None);
            return;
        }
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
        print_button(ui,"Health Check",&cols,&rows,&mut m.health_print);
        ui.collapsing("Save report", |ui| {
            m.findings
                .controls(ui, "csv", false, || Ok(rows_to_csv(&cols, &rows)));
        });
        egui::ScrollArea::both().show(ui, |ui| {
            render_voad_grid(ui, "hc_grid", &cols, &rows, &mut w.grid_sorts, None);
        });
    }
}

fn health_delta(a: &HealthCheckRun, b: &HealthCheckRun, only: bool) -> Vec<Vec<Value>> {
    let mut pairs = std::collections::BTreeMap::new();
    for item in &a.items {
        pairs.entry(&item.id).or_insert((Some(item), None));
    }
    for item in &b.items {
        pairs
            .entry(&item.id)
            .or_insert((None, None))
            .1
            .get_or_insert(item);
    }
    pairs
        .into_values()
        .filter_map(|(before, after)| {
            let label = after.or(before)?.name.clone();
            let (s, v) = before.map_or(("Not checked", ""), |i| {
                (i.severity.as_str(), i.observed.as_str())
            });
            let (t, w) = after.map_or(("Not checked", ""), |i| {
                (i.severity.as_str(), i.observed.as_str())
            });
            let x = before.map_or("", |c| c.threshold.as_str());
            let y = after.map_or("", |c| c.threshold.as_str());
            let prev = before.map_or("", |c| c.recommendation.as_str());
            let now = after.map_or("", |c| c.recommendation.as_str());
            if only && (s, v, x, prev) == (t, w, y, now) {
                return None;
            }
            Some(vec![
                label.into(),
                s.into(),
                t.into(),
                v.into(),
                w.into(),
                x.into(),
                y.into(),
                prev.into(),
                now.into(),
            ])
        })
        .collect()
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
    pub(super) fn for_connection(mut self, alias: &str) -> Self {
        if let Some((_, label, _)) = &mut self.target {
            alias.clone_into(label);
        }
        self
    }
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
        if self.review.source != self.sql {
            self.review.accepted.clear();
            self.review.focus = None;
        }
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
    store: &UserStore,
) {
    let r = &mut tab.review;
    super::grid_analysis::PrintPreview::show(ui.ctx(),id.with("analysis-print"),&mut r.print);
    ui.collapsing("Rule sets", |ui| {
        if let Some(muted)=r.profiles.show(ui,store,"analysis-profiles",||r.muted.clone()){
            r.muted=muted;
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("Enable all").clicked() {
                r.muted.clear();
            }
            for (label, ids) in [
                ("DML safety", &[4201, 4202, 6102, 9005][..]),
                (
                    "Query review",
                    &[2104, 5809, 5812, 9001, 9002, 9003, 9004, 9007, 9008][..],
                ),
                ("PL/SQL", &[2006, 2110, 6102, 9005, 9006][..]),
            ] {
                if ui.button(label).clicked() {
                    r.muted = sql_engine::RULES
                        .iter()
                        .filter(|(id, _)| !ids.contains(id))
                        .map(|(id, _)| *id)
                        .collect();
                }
            }
            if ui.button("Save rule set").clicked() {
                r.profile_message = store
                    .save_tool_setting("analysis-rules", &r.muted)
                    .map_or_else(|e| e.to_string(), |_| "Saved locally.".into());
            }
            if ui.button("Load rule set").clicked() {
                r.muted = store.load_tool_setting("analysis-rules");
                r.profile_message.clear();
            }
            if ui.button("Restore accepted occurrences").clicked() {
                r.accepted.clear();
            }
            ui.label(&r.profile_message);
        });
        egui::ScrollArea::vertical()
            .id_salt("rules")
            .max_height(110.)
            .show(ui, |ui| {
                for (id, label) in sql_engine::RULES {
                    let mut on = !r.muted.contains(id);
                    if ui.checkbox(&mut on, format!("{id}  {label}")).changed() {
                        if on {
                            r.muted.remove(id);
                        } else {
                            r.muted.insert(*id);
                        }
                    }
                }
            });
    });
    ui.horizontal_wrapped(|ui| {
        if voad_icons::icon_text_btn(ui, voad_icons::REFRESH, "Analyze again", false).clicked() {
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
            .filter(|v| {
                !tab.review.muted.contains(&v.rule_id)
                    && !tab.review.accepted.contains(&(v.rule_id, v.line))
            })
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
    let current = tab
        .review
        .focus
        .and_then(|(rule, line)| rows.iter().position(|r| r[0] == line && r[2] == rule));
    ui.horizontal_wrapped(|ui| {
        if current.is_some()
            && !stale
            && let Some((rule, line)) = tab.review.focus
        {
            if ui.button("Accept occurrence").clicked() {
                tab.review.accepted.insert((rule, line));
            }
            if ui.button("Accept rule").clicked() {
                tab.review.muted.insert(rule);
            }
        }
        print_button(ui,"Code Analysis",&cols,&rows,&mut tab.review.print);
        ui.collapsing("Export report", |ui| {
            tab.review
                .report
                .controls(ui, "csv", false, || Ok(rows_to_csv(&cols, &rows)));
        });
    });
    if let Some(i) = render_voad_grid(ui, "ca_grid", &cols, &rows, sorts, current)
        && !stale
        && let Some(line) = rows.get(i).and_then(|r| r[0].as_u64())
        && let Some(pos) = editor_tools::goto_line(&tab.sql, line as usize)
    {
        tab.review.focus = Some((
            rows[i][2].as_u64().unwrap_or_default() as u32,
            line as usize,
        ));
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
    if let (Some(a), Some(b)) = (left.nodes.first(), right.nodes.first()) {
        let delta = |x: i64, y: i64| i128::from(y) - i128::from(x);
        let scans = |p: &ExplainPlanResult| {
            p.nodes
                .iter()
                .filter(|n| {
                    n.operation.eq_ignore_ascii_case("TABLE ACCESS")
                        && n.options.eq_ignore_ascii_case("FULL")
                })
                .count()
        };
        ui.label(format!(
            "Change in cost {:+}   Estimated rows {:+}   Full table scans {} → {}",
            delta(a.cost, b.cost),
            delta(a.cardinality, b.cardinality),
            scans(left),
            scans(right)
        ));
    }
    ui.weak("Optimizer estimates only. Compare results and runtime separately.");
    for (title, plan) in [("Original SQL and plan", left), ("New SQL and plan", right)] {
        ui.collapsing(title, |ui| {
            ui.code(&plan.sql);
            ui.code(&plan.dbms_xplan_text);
        });
    }
}
pub(super) fn plan_view(ui: &mut egui::Ui, tab: &mut EditorTab, sorts: &mut Sorts) {
    let r = &mut tab.review;
    super::grid_analysis::PrintPreview::show(ui.ctx(),ui.scope_id().with("plan-print"),&mut r.print);
    r.plan.select(ui, tab.last_plan.as_ref(), &mut r.step);
    let Some(plan) = (if r.plan.imported {
        r.plan.loaded.as_ref()
    } else {
        tab.last_plan.as_ref()
    }) else {
        ui.weak("Use Explain Plan (Ctrl+E) to inspect a statement.");
        return;
    };
    theme::choice_tabs(
        ui,
        &[
            (0, "Tree"),
            (1, "DBMS_XPLAN"),
            (2, "Plain English"),
            (4, "Graphic"),
            (5, "MS Graphic"),
            (3, "Compare"),
        ],
        &mut r.mode,
        "Plan views",
    );
    ui.horizontal_wrapped(|ui| {
        ui.label(format!(
            "{} steps · {} ms",
            plan.nodes.len(),
            plan.elapsed_ms
        ));
        ui.checkbox(&mut r.include_sql,"Include SQL");
        if ui.button("Print preview…").clicked(){
            let mut lines=vec![];
            if r.include_sql{lines.extend(plan.sql.lines());}
            lines.extend(plan.dbms_xplan_text.lines());
            r.print=Some(super::grid_analysis::PrintPreview::text("Explain Plan",lines));
        }
        if ui.button("Copy plan").clicked() {
            ui.ctx().copy_text(plan.dbms_xplan_text.clone());
        }
        ui.collapsing("Statement", |ui| {
            ui.code(&plan.sql);
        });
    });
    match r.mode {
        1 => {
            egui::ScrollArea::both().show(ui, |ui| {
                ui.code(&plan.dbms_xplan_text);
            });
        }
        2 => {
            egui::ScrollArea::vertical().show(ui, |ui| {
                for n in &plan.nodes {
                    let action = match n.operation.as_str() {
                        "TABLE ACCESS" if n.options.contains("FULL") => "Scan all blocks of",
                        "TABLE ACCESS" => "Read rows from",
                        "INDEX" => "Find matching keys in",
                        "HASH JOIN" => "Build a hash table and probe it with the other input",
                        "NESTED LOOPS" => "For each outer row, look up matching inner rows",
                        "SORT" => "Sort the input rows",
                        "FILTER" => "Keep rows meeting the filter",
                        "SELECT STATEMENT" => "Return the selected rows",
                        _ => &n.operation,
                    };
                    ui.label(format!(
                        "{}. {action} {} · estimated {} rows · cost {}",
                        n.id, n.object_name, n.cardinality, n.cost
                    ));
                    if !n.filter_predicates.is_empty() {
                        ui.code(&n.filter_predicates);
                    }
                }
            });
        }
        3 => {
            if let Some(prior) = if r.plan.imported {
                tab.last_plan.as_ref()
            } else {
                r.previous.as_ref()
            } {
                egui::ScrollArea::both().show(ui, |ui| compare_plans(ui, prior, plan));
            } else {
                ui.weak("Generate another plan in this document to compare estimates.");
            }
        }
        4 | 5 => {
            if let Some(n) = r.step.and_then(|i| plan.nodes.get(i)) {
                ui.label(format!(
                    "{} {} · {} · {}",
                    n.operation, n.options, n.access_predicates, n.filter_predicates
                ));
            }
            super::tool_files::PlanTools::graphic(
                &mut r.plan.svg,
                ui,
                plan,
                r.mode == 5,
                &mut r.step,
            );
        }
        _ => {
            if let Some(n) = r.step.and_then(|i| plan.nodes.get(i)) {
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
            if let Some(row) = render_voad_grid(ui, "xplan_grid", &cols, &rows, sorts, r.step) {
                r.step = Some(row);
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
    async fn changes_distinguish_unavailable_from_not_checked() {
        use crate::db::OracleBackend;
        let db = crate::db::sandbox::OracleSandbox::open("HR", false).unwrap();
        let first = db.run_health_check(None).await.unwrap();
        let mut second = first.clone();
        assert!(health_delta(&first, &second, true).is_empty());
        second.items[0].recommendation.push_str(" Review.");
        assert_eq!(health_delta(&first, &second, true)[0].len(), 9);
        second.items[0] = first.items[0].clone();
        second.items[0].threshold = "90%".into();
        assert_eq!(health_delta(&first, &second, true).len(), 1);
        second.items[0].severity = "UNAVAILABLE".into();
        second.items.remove(1);
        let changes = health_delta(&first, &second, true);
        assert_eq!(changes.len(), 2);
        assert!(changes.iter().any(|r| r[2] == "Not checked"));
        assert!(changes.iter().any(|r| r[2] == "UNAVAILABLE"));
    }
    #[test]
    fn additional_rules_respect_identifiers_and_literals() {
        let report = sql_engine::analyze_code(
            "select '= null' from dual;\nselect a from tab where a <> null;\ninsert into t values(1);",
        );
        assert_eq!(
            report
                .violations
                .iter()
                .map(|v| v.rule_id)
                .collect::<Vec<_>>(),
            [9001, 9003]
        );
    }
    #[tokio::test]
    #[ignore = "Disposable XEPDB1 only. Requires VOAD_QA and VOAD_LIMITED with the QA fixture."]
    async fn oracle_overview50()->anyhow::Result<()>{
        let (app,_)=make_app();
        let req=oracle_request()?;
        anyhow::ensure!(req.host=="127.0.0.1"&&req.port==11548&&req.user=="VOAD_QA","Fixture only");
        let info=app.sessions.connect(req).await?;
        let live=app.sessions.get(&info.session_id).await?;
        let db=live.backend.as_ref();
        for (name,sql,headers) in OVERVIEW{
            let r=db.execute_statement(sql,10001).await?;
            anyhow::ensure!(!r.rows.is_empty()&&r.rows[0].len()==headers.len(),"Unexpected {name} output");
        }
        db.execute_statement("SELECT /* VOAD_QA_50 */ 50 FROM dual",1).await?;
        let r=db.execute_statement("SELECT sql_id FROM v$sql WHERE sql_text LIKE 'SELECT /* VOAD_QA_50 */ 50%'",1).await?;
        let id=r.rows[0][0].as_str().unwrap();
        let r=db.execute_statement(&cursor_query(id)?,10).await?;
        assert_eq!(r.rows[0].len(),6);
        let child=r.rows[0][0].as_u64().unwrap() as u32;
        db.cached_plan(id,child).await?;
        Ok(())
    }
    #[test]
    fn reject_invalid_sql_id(){
        assert!(cursor_query("' OR 1=1 --  ").is_err());
        assert!(cursor_query("1234567890abc").is_ok());
    }
    #[tokio::test]
    #[ignore = "Disposable XEPDB1 only. Requires VOAD_QA and VOAD_LIMITED with the QA fixture."]
    async fn oracle_ten48() -> anyhow::Result<()> {
        let (mut app, _ctx) = make_app();
        let mut req = oracle_request()?;
        assert_eq!(req.user, "VOAD_QA");
        assert_eq!(req.host, "127.0.0.1");
        assert_eq!(req.port, 11548);
        assert_eq!(req.service_name.to_uppercase(), "XEPDB1");
        req.read_only = false;
        let info = app.sessions.connect(req.clone()).await?;
        app.active_session_id = Some(info.session_id.clone());
        let live = app.sessions.get(&info.session_id).await?;
        let db = live.backend.as_ref();
        app.options.spool_sql_to_screen = true;
        app.options.spool_internal = true;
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
        let saved = app.store.list_spool()?.len();
        let data = db.get_tablespaces().await?;
        anyhow::ensure!(
            data["errors"].as_object().is_some_and(|m| m.is_empty()),
            "catalog errors {}",
            data["errors"]
        );
        assert!(app.store.list_spool()?.len() > saved);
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
        assert!(db.run_health_threshold(None, 101).await.is_err());
        let custom = db
            .run_health_threshold(
                Some(vec![
                    "hc_ts_space".into(),
                    "hc_resources".into(),
                    "hc_segments".into(),
                ]),
                75,
            )
            .await?;
        assert_eq!(custom.items.len(), 3);
        assert!(
            custom
                .items
                .iter()
                .all(|c| c.threshold.contains("75%") && c.severity != "UNAVAILABLE")
        );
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
        for (prefix, create, kind, view) in [
            ("T", "SMALLFILE TEMPORARY", "TEMPFILE", "dba_temp_files"),
            ("B", "BIGFILE", "DATAFILE", "dba_data_files"),
        ] {
            let name = format!("{prefix}_{id}");
            let path = format!("/opt/oracle/oradata/XE/XEPDB1/{name}.dbf");
            let form = crate::db::database_tools::definition("mTablespace").unwrap();
            let mut values = form.defaults("VOAD_QA");
            for (key, v) in [
                ("name", name.as_str()),
                (
                    "space_file",
                    if prefix == "T" {
                        "SMALLFILE"
                    } else {
                        "BIGFILE"
                    },
                ),
                (
                    "space_type",
                    if prefix == "T" {
                        "TEMPORARY"
                    } else {
                        "PERMANENT"
                    },
                ),
                ("size", "8"),
                ("path", path.as_str()),
                ("extend", "OFF"),
            ] {
                values.insert(key.into(), v.into());
            }
            let sql = form.build(&values, "Create")?.preview();
            anyhow::ensure!(sql.contains(create) && sql.contains(kind), "Unexpected DDL");
            db.execute_statement(&sql, 1).await?;
            let check=async{
                let target=if prefix=="T"{format!("ALTER DATABASE TEMPFILE '{path}'")}else{format!("ALTER TABLESPACE \"{name}\"")};
                for command in ["RESIZE 12M","AUTOEXTEND ON NEXT 2M MAXSIZE 32M"]{
                    db.execute_statement(&format!("{target} {command}"),1).await?;
                }
                let r=db.execute_statement(&format!("SELECT bytes/1048576,autoextensible,maxbytes/1048576 FROM {view} WHERE tablespace_name='{name}'"),1).await?;
                anyhow::ensure!(r.rows.first().is_some_and(|r|r[0]==12&&r[1]=="YES"&&r[2]==32),"Unexpected growth state {:?}",r.rows);
                db.execute_statement(&format!("{target} AUTOEXTEND OFF"),1).await?;
                let data=db.get_tablespaces().await?;
                anyhow::ensure!(data["files"]["rows"].as_array().unwrap().iter().any(|r|r[0]==name&&r[5]=="NO"),"Autoextend not disabled");
                anyhow::Ok(())
            }.await;
            db.execute_statement(
                &format!("DROP TABLESPACE {name} INCLUDING CONTENTS AND DATAFILES"),
                1,
            )
            .await?;
            check?;
        }
        super::super::schema_design::oracle_design_fixture(db, &id).await?;
        Ok(())
    }
}
