#[path="optimizer_search.rs"] mod search;
use super::{VoadApp, editor_tools, theme};
use anyhow::{Context, Result, ensure};
use eframe::egui;
use std::{io::Write, path::Path, process::Command};

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Preferences {
    executable: String,
    pass_file: bool,
}

type Plans = (
    crate::models::ExplainPlanResult,
    crate::models::ExplainPlanResult,
);
fn hinted(sql: &str, hint: &str) -> Option<String> {
    super::menu_tools::select_sql(sql).ok()?;
    let mut depth=0usize;
    let head=crate::sql_engine::code_tokens(sql).find(|t|{
        match t.as_str(){
            "("=>depth+=1,
            ")"=>depth=depth.saturating_sub(1),
            _=>{}
        }
        depth==0&&t.as_str().eq_ignore_ascii_case("SELECT")
    })?;
    let rest = &sql[head.end()..];
    if !head.as_str().eq_ignore_ascii_case("SELECT")
        || rest.trim_start().starts_with("/*+")
        || rest.trim_start().starts_with("--+")
    {
        return None;
    }
    Some(format!("{} /*+ {hint} */{rest}", &sql[..head.end()]))
}
#[derive(Default)]
struct Execution {
    ranking:super::menu_tools::Task<Vec<Trial>>,
    results:Vec<Trial>,
    confirm_batch:bool,
    faster_only:bool,
    pending: super::menu_tools::Task<Samples>,
    sample: Option<Samples>,
    confirm: bool,
}
struct Trial{sql:String,label:String,elapsed:Option<u64>,matched:bool,detail:String}
async fn trials(db:&dyn crate::db::OracleBackend,original:String,alternatives:Vec<String>)->std::result::Result<Vec<Trial>,String>{
    let base=db.execute_statement(super::menu_tools::select_sql(&original)?,500).await.map_err(|e|format!("Original failed. {e}"))?;
    let mut rows=vec![Trial{sql:original,label:"Original".into(),elapsed:Some(base.elapsed_ms),matched:true,detail:format!("{} rows",base.rows.len())}];
    for (i,sql) in alternatives.into_iter().enumerate(){
        let label=format!("Alternative {}",i+1);
        let result=match super::menu_tools::select_sql(&sql){
            Ok(s)=>db.execute_statement(s,500).await.map_err(|e|e.to_string()),
            Err(msg)=>Err(msg)
        };
        let trial=match result{
            Ok(r)=>{
                let sample=Samples::compare(base.clone(),r);
                Trial{sql,label,elapsed:Some(sample.alternative),matched:sample.equal,detail:if sample.equal{"Sample matches".into()}else{"Different sample".into()}}
            },
            Err(detail)=>Trial{sql,label,elapsed:None,matched:false,detail}
        };
        rows.push(trial);
    }
    Ok(rows)
}
struct Samples {
    original: u64,
    alternative: u64,
    rows: [usize; 2],
    equal: bool,
}
impl Samples {
    fn compare(a: crate::models::QueryResult, b: crate::models::QueryResult) -> Self {
        let equal = a.columns.len() == b.columns.len()
            && a.columns
                .iter()
                .zip(&b.columns)
                .all(|(l, r)| l.name == r.name && l.data_type == r.data_type)
            && a.rows == b.rows;
        Self {
            original: a.elapsed_ms,
            alternative: b.elapsed_ms,
            rows: [a.rows.len(), b.rows.len()],
            equal,
        }
    }
}
pub(super) struct Handoff {
    search:search::Search,
    execution: Execution,
    alternatives: Vec<String>,
    alternative_file: super::tool_files::Output,
    candidate: String,
    compare: super::menu_tools::Task<Plans>,
    plans: Option<Plans>,
    use_candidate: bool,
    pending: Option<String>,
    sql: String,
    file: String,
    status: Option<Result<String, String>>,
}

fn save_sql(path: &Path, sql: &str) -> Result<()> {
    ensure!(
        path.extension()
            .is_some_and(|name| name.eq_ignore_ascii_case("sql")),
        "Choose a .sql output file"
    );
    let mut output = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .with_context(|| format!("Create {}", path.display()))?;
    if let Err(error) = output.write_all(sql.as_bytes()) {
        drop(output);
        let _ = std::fs::remove_file(path);
        return Err(error.into());
    }
    Ok(())
}

fn launch(pref: &Preferences, sql_file: Option<&Path>) -> Result<std::process::Child> {
    let exe = Path::new(pref.executable.trim());
    ensure!(
        exe.is_absolute() && exe.is_file(),
        "Select the full path to the installed Quest SQL Optimizer executable"
    );
    let mut command = Command::new(exe);
    if let Some(file) = sql_file {
        command.arg(file);
    }
    command.spawn().context("Open Quest SQL Optimizer")
}

impl VoadApp {
    pub(super) fn render_quest_options(&mut self, ui: &mut egui::Ui) {
        ui.strong("Quest SQL Optimizer");
        ui.label("Installed optimizer executable");
        ui.add(
            theme::text_field(&mut self.quest_preferences.executable)
                .desired_width(ui.available_width().min(520.)),
        );
        ui.checkbox(
            &mut self.quest_preferences.pass_file,
            "Pass the SQL file path to the configured launcher",
        )
        .on_hover_text("Enable when this launcher accepts a SQL file as its first argument.");
        if ui.button("Save optimizer settings").clicked() {
            self.workspace.status_text = match self
                .store
                .save_tool_setting("quest_optimizer", &self.quest_preferences)
            {
                Ok(()) => "Optimizer settings saved.".into(),
                Err(error) => format!("Save optimizer settings: {error:#}"),
            };
        }
    }

    pub(super) fn open_quest_for_editor(&mut self, ctx: &egui::Context) {
        let tab = &self.workspace.editor_tabs[self.workspace.active_editor_idx];
        if tab.kind.executable() {
            let sql = editor_tools::statement_at_cursor(
                &tab.sql,
                editor_tools::cursor_range(ctx, self.editor_id()),
            );
            self.open_quest_handoff(sql);
        }
    }

    pub(super) fn open_quest_handoff(&mut self, sql: String) {
        if crate::sql_engine::strip_leading_comments(&sql)
            .trim()
            .is_empty()
        {
            self.workspace.status_text = "Select a SQL statement to send to the optimizer.".into();
            return;
        }
        self.workspace
            .open_tool(super::ActiveView::AdvancedOptimizer);
        if let Some(h) = &mut self.workspace.quest_handoff {
            if h.sql != sql {
                h.pending = Some(sql);
            }
            return;
        }
        self.workspace.quest_handoff = Some(Handoff {
            candidate: sql.clone(),
            search:Default::default(),
            execution: Default::default(),
            alternatives: vec![],
            alternative_file: Default::default(),
            compare: Default::default(),
            plans: None,
            use_candidate: false,
            pending: None,
            sql,
            file: String::new(),
            status: None,
        });
    }

    pub(super) fn render_quest_handoff(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let spool = self.tool_spool();
        let oracle = self.active_session().is_some_and(|s| !s.is_sandbox);
        let writable=self.active_session().is_some_and(|s|!s.read_only);
        let Some(handoff) = &mut self.workspace.quest_handoff else {
            ui.weak("Select a statement in the Editor or Session Browser to start a comparison.");
            return;
        };
        let preferences = &self.quest_preferences;
        egui::ScrollArea::vertical()
            .id_salt("optimizer")
            .show(ui, |ui| {
                if let Some(next) = handoff.pending.clone() {
                    ui.label("Another statement was selected. Replace this comparison?");
                    ui.code(&next);
                    ui.horizontal(|ui| {
                        if ui.button("Replace").clicked() {
                            handoff.execution=Default::default();handoff.search=Default::default();handoff.alternatives.clear();
                            handoff.sql = next.clone();
                            handoff.candidate = next;
                            handoff.plans = None;
                            handoff.compare = Default::default();
                            handoff.pending = None;
                            handoff.status = None;
                            handoff.file.clear();
                            handoff.use_candidate = false;
                        }
                        if ui.button("Keep current").clicked() {
                            handoff.pending = None;
                        }
                    });
                }
                ui.strong("Original SQL");
                ui.code(&handoff.sql);
                ui.strong("Alternative");
                let mut changed = ui
                    .add(
                        egui::TextEdit::multiline(&mut handoff.candidate)
                            .code_editor()
                            .desired_rows(5)
                            .desired_width(f32::INFINITY),
                    )
                    .changed();
                ui.horizontal_wrapped(|ui| {
                    for hint in ["ALL_ROWS", "FIRST_ROWS(10)", "NO_PARALLEL", "NO_QUERY_TRANSFORMATION"] {
                        let sql = hinted(&handoff.sql, hint);
                        if ui
                            .add_enabled(sql.is_some(), egui::Button::new(hint))
                            .clicked()
                            && let Some(text) = sql
                        {
                            handoff.candidate = text;
                            changed = true;
                        }
                    }
                    if ui.button("Reset").clicked() {
                        handoff.candidate.clone_from(&handoff.sql);
                        changed = true;
                    }
                });
                ui.horizontal_wrapped(|ui|{
                    if ui.add_enabled(!handoff.candidate.trim().is_empty()&&!handoff.alternatives.contains(&handoff.candidate),egui::Button::new("Keep alternative")).clicked(){handoff.alternatives.push(handoff.candidate.clone());changed=true;}
                    let mut remove=None;
                    for (i,text) in handoff.alternatives.iter().enumerate(){
                        if ui.selectable_label(*text==handoff.candidate,format!("Alternative {}",i+1)).on_hover_text(text).clicked(){
                            handoff.candidate.clone_from(text);changed=true;
                        }
                        if ui.small_button("×").on_hover_text("Remove alternative").clicked(){remove=Some(i);}
                    }
                    if let Some(i)=remove{handoff.alternatives.remove(i);changed=true;}
                });
                ui.collapsing("Alternative SQL file",|ui|{
                    if let Some(text)=handoff.alternative_file.controls(ui,"sql",true,||Ok(handoff.candidate.clone())){
                        handoff.candidate=text;changed=true;
                    }
                });
                let can_search=oracle&&writable&&!handoff.execution.pending.running()&&!handoff.execution.ranking.running()&&!handoff.compare.running();
                let (updated,request)=handoff.search.render(ui,&handoff.sql,can_search,&mut handoff.alternatives,&mut handoff.candidate);
                changed|=updated;
                if let Some(stop)=request && let Some(id)=self.active_session_id.clone(){
                    let sql=handoff.sql.clone();
                    let limit=handoff.search.limit;
                    let sessions=self.sessions.clone();
                    handoff.execution.confirm=false;
                    handoff.execution.confirm_batch=false;
                    handoff.search.task.start(&self.rt,ctx,spool.clone().observe(async move{
                        let choices=search::candidates(&sql,limit);
                        if choices.is_empty(){return Err("Select one read-only query without an existing outer hint.".into());}
                        let live=sessions.get(&id).await.map_err(|e|e.to_string())?;
                        let items=std::iter::once(("Original".into(),sql)).chain(choices).collect();
                        search::estimate(live.backend.as_ref(),items,stop).await
                    }));
                }
                let oracle=oracle&&!handoff.search.running();
                if changed {
                    handoff.execution=Default::default();
                    handoff.compare = Default::default();
                    handoff.plans = None;
                    handoff.status = None;
                }
                let pair = super::menu_tools::select_sql(&handoff.sql).and_then(|a| {
                    super::menu_tools::select_sql(&handoff.candidate)
                        .map(|b| (a.to_owned(), b.to_owned()))
                });
                if !oracle && !handoff.search.running() {
                    ui.weak("Connect to Oracle to estimate execution plans.");
                }
                if oracle&&!writable{ui.weak("Estimating plans needs a writable PLAN_TABLE.");}
                if let Err(e) = &pair {
                    ui.label(e);
                }
                if ui
                    .add_enabled(
                        oracle && writable && pair.is_ok() && !handoff.compare.running()&&!handoff.execution.pending.running()&&!handoff.execution.ranking.running(),
                        egui::Button::new("Compare estimated plans"),
                    )
                    .clicked()
                    && let Ok((a, b)) = pair.clone()
                    && let Some(sid) = self.active_session_id.clone()
                {
                    let sessions = self.sessions.clone();
                    handoff.plans = None;
                    handoff.compare.start(
                        &self.rt,
                        ctx,
                        spool.clone().observe(async move {
                            let live = sessions.get(&sid).await.map_err(|e| e.to_string())?;
                            let l = live
                                .backend
                                .explain_plan(&a)
                                .await
                                .map_err(|e| format!("Original SQL — {e}"))?;
                            let r = live
                                .backend
                                .explain_plan(&b)
                                .await
                                .map_err(|e| format!("Alternative — {e}"))?;
                            Ok((l, r))
                        }),
                    );
                }
                if let Some(pair) = handoff.compare.poll(ui) {
                    handoff.plans = Some(pair);
                }
                if let Some((a, b)) = &handoff.plans {
                    egui::ScrollArea::horizontal()
                        .show(ui, |ui| super::menu_tools::compare_plans(ui, a, b));
                }
                let e=&mut handoff.execution;
                if let Some(stats)=e.pending.poll(ui){e.sample=Some(stats);}
                if let Some(rows)=e.ranking.poll(ui){e.results=rows;}
                if ui.add_enabled(oracle&&!e.ranking.running()&&!e.pending.running()&&!handoff.compare.running()&&!handoff.alternatives.is_empty(),egui::Button::image_and_text(crate::toad_icons::img(crate::toad_icons::database::indexed(703).unwrap(),16.),"Benchmark saved alternatives…")).clicked(){
                    e.confirm_batch=true;e.confirm=false;
                }
                if e.confirm_batch{
                    ui.label(format!("Run the original and {} saved alternatives once each? SELECT functions may have side effects. Only the first 500 rows are compared in order.",handoff.alternatives.len()));
                    if ui.button("Run benchmark").clicked()&&let Some(id)=self.active_session_id.clone(){
                        e.confirm_batch=false;e.results.clear();
                        let sessions=self.sessions.clone();let original=handoff.sql.clone();let alternatives=handoff.alternatives.clone();
                        e.ranking.start(&self.rt,ctx,spool.clone().observe(async move{
                            let live=sessions.get(&id).await.map_err(|e|e.to_string())?;
                            trials(live.backend.as_ref(),original,alternatives).await
                        }));
                    }
                    if ui.button("Cancel benchmark").clicked(){e.confirm_batch=false;}
                }
                if let Some(base)=e.results.first(){
                    ui.checkbox(&mut e.faster_only,"Show faster matching samples only");
                    let fastest=e.results.iter().filter(|t|t.matched).filter_map(|t|t.elapsed).min();
                    for t in &e.results{
                        if e.faster_only&&(!t.matched||t.elapsed>=base.elapsed){continue;}
                        ui.horizontal_wrapped(|ui|{
                            ui.label(&t.label).on_hover_text(&t.sql);
                            if let Some(ms)=t.elapsed{ui.label(format!("{ms} ms"));if t.matched&&Some(ms)==fastest{ui.strong("Fastest sample");}}
                            ui.label(&t.detail);
                            if ui.button("Copy SQL").clicked(){ctx.copy_text(t.sql.clone());}
                        });
                    }
                }
                if ui.add_enabled(oracle&&pair.is_ok()&&!handoff.compare.running()&&!e.pending.running()&&!e.ranking.running()&&!e.confirm_batch,egui::Button::new("Compare execution statistics…")).clicked(){e.confirm=true;}
                if e.confirm{
                    ui.label("Run both SELECT statements on this connection? Functions can have side effects. The comparison uses up to 500 rows in returned order.");
                    ui.horizontal(|ui|{
                        if ui.button("Run both").clicked() && let Ok((a,b))=pair && let Some(sid)=self.active_session_id.clone(){
                            e.confirm=false;e.sample=None;
                            let sessions=self.sessions.clone();
                            e.pending.start(&self.rt,ctx,spool.observe(async move{
                                let live=sessions.get(&sid).await.map_err(|err|err.to_string())?;
                                let left=live.backend.execute_statement(&a,500).await.map_err(|err|format!("Original failed. {err}"))?;
                                let right=live.backend.execute_statement(&b,500).await.map_err(|err|format!("Original completed. Alternative failed. {err}"))?;
                                Ok(Samples::compare(left,right))
                            }));
                        }
                        if ui.button("Cancel").clicked(){e.confirm=false;}
                    });
                }
                if let Some(stats)=&e.sample{
                    ui.label(format!("Original  {} ms · {} rows     Alternative  {} ms · {} rows",stats.original,stats.rows[0],stats.alternative,stats.rows[1]));
                    ui.label(if stats.equal{"Sampled rows and columns match. This does not prove equivalence."}else{"The sampled rows or column metadata differ."});
                }
                ui.separator();
                ui.strong("Quest SQL Optimizer");
                if ui
                    .checkbox(
                        &mut handoff.use_candidate,
                        "Send the alternative instead of the original",
                    )
                    .changed()
                {
                    handoff.status = None;
                }
                let chosen = if handoff.use_candidate {
                    &handoff.candidate
                } else {
                    &handoff.sql
                };
                ui.label("SQL file path");
                ui.add(
                    theme::text_field(&mut handoff.file)
                        .hint_text("Absolute path ending in .sql")
                        .desired_width(f32::INFINITY),
                );
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Copy SQL").clicked() {
                        ctx.copy_text(chosen.clone());
                        handoff.status = Some(Ok("SQL copied.".into()));
                    }
                    if ui
                        .add_enabled(
                            !handoff.file.trim().is_empty(),
                            egui::Button::new("Save SQL File"),
                        )
                        .clicked()
                    {
                        let path = Path::new(handoff.file.trim());
                        handoff.status = Some(
                            save_sql(path, chosen)
                                .map(|()| format!("SQL saved to {}.", path.display()))
                                .map_err(|error| format!("{error:#}")),
                        );
                    }
                    if ui
                        .add_enabled(
                            !preferences.executable.trim().is_empty(),
                            egui::Button::new("Open Quest SQL Optimizer"),
                        )
                        .clicked()
                    {
                        let file = preferences
                            .pass_file
                            .then(|| Path::new(handoff.file.trim()));
                        handoff.status = Some(
                            (|| {
                                if let Some(file) = file {
                                    ensure!(
                                        file.is_absolute() && file.is_file(),
                                        "Save the SQL to an absolute path first"
                                    );
                                    ensure!(
                                        std::fs::read_to_string(file)? == *chosen,
                                        "The chosen file does not contain the selected statement"
                                    );
                                }
                                let mut child = launch(preferences, file)?;
                                std::thread::spawn(move || {
                                    let _ = child.wait();
                                });
                                ctx.copy_text(chosen.clone());
                                Ok::<_, anyhow::Error>(
                                    "Optimizer launched. SQL also copied to the clipboard.".into(),
                                )
                            })()
                            .map_err(|error| format!("{error:#}")),
                        );
                    }
                });
                if preferences.executable.trim().is_empty() {
                    ui.weak("Set the installed optimizer executable in Options to launch it here.");
                }
                match &handoff.status {
                    Some(Ok(text)) => {
                        ui.label(text);
                    }
                    Some(Err(error)) => theme::error_banner(ui, error),
                    None => {}
                }
            });
    }
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    async fn execution_samples_detect_changed_values_or_metadata() {
        use crate::db::OracleBackend;
        let db = crate::db::sandbox::OracleSandbox::open("HR", false).unwrap();
        let result = db
            .execute_statement("SELECT EMPLOYEE_ID FROM EMPLOYEES ORDER BY EMPLOYEE_ID", 2)
            .await
            .unwrap();
        let sql="SELECT EMPLOYEE_ID FROM EMPLOYEES ORDER BY EMPLOYEE_ID";
        let bench=super::trials(&db,sql.into(),vec![sql.into(),"DELETE FROM EMPLOYEES".into(),"SELECT EMPLOYEE_ID FROM EMPLOYEES ORDER BY EMPLOYEE_ID DESC".into()]).await.unwrap();
        assert!(bench[1].matched&&bench[2].elapsed.is_none()&&!bench[3].matched);
        let mut other = result.clone();
        assert!(super::Samples::compare(result.clone(), other.clone()).equal);
        other.columns[0].name = "OTHER".into();
        assert!(!super::Samples::compare(result.clone(), other).equal);
        let mut other = result.clone();
        other.rows.reverse();
        assert_eq!(other.rows.len(), 2);
        assert!(!super::Samples::compare(result, other).equal);
    }

    #[test]
    fn hints_preserve_leading_comments_and_do_not_override_existing_hints() {
        assert_eq!(
            super::hinted("/* note */ SeLeCt 1 from dual", "ALL_ROWS").unwrap(),
            "/* note */ SeLeCt /*+ ALL_ROWS */ 1 from dual"
        );
        assert!(super::hinted("select /*+ INDEX(t) */ * from t", "ALL_ROWS").is_none());
        assert!(super::hinted("update t set a=1", "ALL_ROWS").is_none());
        let cte="WITH x AS (SELECT 1 n FROM dual) SELECT n FROM x";
        assert_eq!(super::hinted(cte,"ALL_ROWS").unwrap(),"WITH x AS (SELECT 1 n FROM dual) SELECT /*+ ALL_ROWS */ n FROM x");
        assert!(super::hinted("WITH x AS (SELECT 1 FROM dual) SELECT /*+ NO_MERGE */ * FROM x","ALL_ROWS").is_none());
    }

    use super::*;
    #[cfg(unix)]
    #[test]
    fn forwards_the_sql_path_as_one_launcher_argument() -> Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("voad-quest-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir)?;
        let result = (|| {
            let executable = dir.join("fixture launcher");
            std::fs::write(&executable, "#!/bin/sh\nprintf '%s' \"$1\" > \"$0.args\"\n")?;
            std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o700))?;
            let sql = dir.join("selected statement.sql");
            save_sql(&sql, "SELECT 1 FROM DUAL;")?;
            let preferences = Preferences {
                executable: executable.to_string_lossy().into(),
                pass_file: true,
            };
            assert!(launch(&preferences, Some(&sql))?.wait()?.success());
            assert_eq!(
                std::fs::read_to_string(dir.join("fixture launcher.args"))?,
                sql.to_string_lossy()
            );
            Ok(())
        })();
        std::fs::remove_dir_all(dir)?;
        result
    }

    #[test]
    fn saves_only_the_selected_sql_and_protects_existing_files() {
        let dir = std::env::temp_dir().join(format!("voad-quest-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("selected.sql");
        save_sql(&file, "SELECT 'Jakarta' FROM DUAL;").unwrap();
        assert!(save_sql(&file, "different").is_err());
        assert_eq!(
            std::fs::read_to_string(file).unwrap(),
            "SELECT 'Jakarta' FROM DUAL;"
        );
        assert!(launch(&Preferences::default(), None).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
