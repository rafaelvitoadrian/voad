use super::{AsyncMsg, VoadApp, WorkspaceMsg, render_toad_grid, theme};
use crate::db::OracleBackend;
use crate::models::HealthCheckRun;
use anyhow::{Context, Result, anyhow, ensure};
use eframe::egui;
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
    Passed,
    Failed,
    Error,
    Skipped,
}

impl Verdict {
    fn label(self) -> &'static str {
        match self {
            Self::Passed => "PASS",
            Self::Failed => "FAIL",
            Self::Error => "ERROR",
            Self::Skipped => "SKIP",
        }
    }
}

pub(super) struct TestResult {
    name: String,
    verdict: Verdict,
    detail: String,
}

#[derive(Default)]
pub(super) struct Testing {
    suite_path: String,
    assertion: String,
    use_assertion: bool,
    running: bool,
    results: Vec<TestResult>,
    error: Option<String>,
}

#[derive(Clone, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub(super) struct Pipeline {
    health: bool,
    export: bool,
    stop_on_critical: bool,
}

impl Default for Pipeline {
    fn default() -> Self {
        Self {
            health: true,
            export: true,
            stop_on_critical: false,
        }
    }
}

#[derive(Default)]
pub(super) struct Automation {
    pub(super) pipeline: Pipeline,
    pub(super) running: bool,
    pub(super) output: Option<PipelineOutcome>,
}

#[derive(Default)]
pub(super) struct PipelineOutcome {
    pub(super) health: Option<HealthCheckRun>,
    pub(super) ddl: Option<String>,
    steps: Vec<(&'static str, Result<String, String>)>,
}

impl Pipeline {
    fn skip_export(&self, critical_count: Option<usize>) -> bool {
        self.health && self.export && self.stop_on_critical && critical_count != Some(0)
    }
}

async fn run_pipeline(
    backend: &dyn OracleBackend,
    schema: &str,
    pipeline: Pipeline,
) -> PipelineOutcome {
    let mut outcome = PipelineOutcome::default();
    if pipeline.health {
        let result = match backend.run_health_check(None).await {
            Ok(run) => {
                let info = format!(
                    "{} passed, {} warnings, {} critical",
                    run.summary_ok, run.summary_warn, run.summary_crit
                );
                outcome.health = Some(run);
                Ok(info)
            }
            Err(error) => Err(format!("{error:#}")),
        };
        outcome.steps.push(("Health Check", result));
        if pipeline.skip_export(outcome.health.as_ref().map(|run| run.summary_crit)) {
            outcome.steps.push((
                "Export DDL",
                Err("Skipped due to a failed or critical health check.".into()),
            ));
            return outcome;
        }
    }
    if pipeline.export {
        let result = match backend.export_ddl(schema, &[], &[]).await {
            Ok(ddl) => {
                let info = format!("{} bytes of DDL generated for {schema}", ddl.len());
                outcome.ddl = Some(ddl);
                Ok(info)
            }
            Err(error) => Err(format!("{error:#}")),
        };
        outcome.steps.push(("Export Schema DDL", result));
    }
    outcome
}

fn assertion_statement(sql: &str) -> Result<&str> {
    let sql = sql.trim().trim_end_matches(';').trim();
    let statements = crate::sql_engine::split_statements(sql);
    ensure!(
        statements.len() == 1
            && crate::sql_engine::strip_leading_comments(sql)
                .split_whitespace()
                .next()
                .is_some_and(|word| word.eq_ignore_ascii_case("SELECT")),
        "Enter one SELECT statement that returns 1 for pass or 0 for fail"
    );
    Ok(sql)
}

fn assertion_verdict(rows: &[Vec<Value>]) -> Result<Verdict> {
    match rows {
        [row] if row.len() == 1 && row[0].as_i64() == Some(1) => Ok(Verdict::Passed),
        [row] if row.len() == 1 && row[0].as_i64() == Some(0) => Ok(Verdict::Failed),
        _ => Err(anyhow!(
            "The assertion must return one numeric value, 1 for pass or 0 for fail"
        )),
    }
}

fn junit_cases(xml: &str) -> Result<Vec<TestResult>> {
    let report = roxmltree::Document::parse(xml).context("Read utPLSQL JUnit report")?;
    ensure!(
        report.root_element().has_tag_name("testsuites"),
        "utPLSQL returned an unexpected report"
    );
    let mut results = Vec::new();
    for test in report
        .descendants()
        .filter(|node| node.has_tag_name("testcase"))
    {
        let name = format!(
            "{}.{}",
            test.attribute("classname").unwrap_or("Suite"),
            test.attribute("name").unwrap_or("Test")
        );
        let failure = test.children().find(|node| {
            node.has_tag_name("failure")
                || node.has_tag_name("error")
                || node.has_tag_name("skipped")
        });
        let (verdict, detail) = match failure {
            Some(node) => {
                let verdict = match node.tag_name().name() {
                    "error" => Verdict::Error,
                    "skipped" => Verdict::Skipped,
                    _ => Verdict::Failed,
                };
                (
                    verdict,
                    node.children()
                        .filter_map(|child| child.text())
                        .collect::<Vec<_>>()
                        .join("\n"),
                )
            }
            None => (Verdict::Passed, String::new()),
        };
        results.push(TestResult {
            name,
            verdict,
            detail,
        });
    }
    let expected = report
        .root_element()
        .attribute("tests")
        .and_then(|value| value.parse().ok());
    ensure!(
        !results.is_empty() && expected == Some(results.len()),
        "utPLSQL did not return a complete report with test cases"
    );
    Ok(results)
}

async fn run_tests(
    backend: &dyn OracleBackend,
    input: &str,
    assertion: bool,
) -> Result<Vec<TestResult>> {
    if assertion {
        let sql = assertion_statement(input)?;
        let result = backend.execute_statement(sql, 2).await?;
        let verdict = assertion_verdict(&result.rows)?;
        return Ok(vec![TestResult {
            name: sql.into(),
            verdict,
            detail: result.message,
        }]);
    }
    let path = input.trim();
    ensure!(!path.is_empty(), "Enter a utPLSQL suite path");
    junit_cases(&backend.utplsql_report(path).await?)
}

impl Testing {
    pub(super) fn set_suite(&mut self, path: String) {
        if !self.running {
            self.suite_path = path;
            self.use_assertion = false;
            self.results.clear();
            self.error = None;
        }
    }

    pub(super) fn receive(&mut self, result: Result<Vec<TestResult>, String>) {
        self.running = false;
        match result {
            Ok(cases) => self.results = cases,
            Err(error) => self.error = Some(error),
        }
    }
}

impl VoadApp {
    pub(super) fn render_unit_testing(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let read_only = self
            .active_session()
            .is_some_and(|session| session.read_only);
        let testing = &mut self.workspace.testing;
        ui.heading("Unit Testing");
        let mut start = false;
        ui.add_enabled_ui(!testing.running, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut testing.use_assertion, false, "utPLSQL suite");
                ui.selectable_value(&mut testing.use_assertion, true, "SQL assertion");
            });
            let input = if testing.use_assertion {
                ui.label("Assertion SELECT");
                ui.add(
                    egui::TextEdit::multiline(&mut testing.assertion)
                        .code_editor()
                        .hint_text("SELECT CASE WHEN … THEN 1 ELSE 0 END FROM DUAL")
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                );
                &testing.assertion
            } else {
                ui.label("Suite path");
                ui.add(theme::text_field(&mut testing.suite_path).hint_text("SCHEMA.PACKAGE"));
                &testing.suite_path
            };
            start = ui
                .add_enabled(
                    !input.trim().is_empty() && (testing.use_assertion || !read_only),
                    egui::Button::new("Run tests"),
                )
                .clicked();
            if !testing.use_assertion && read_only {
                ui.label("utPLSQL suites require a writable connection.");
            }
        });
        if start && let Some(sid) = self.active_session_id.clone() {
            let assertion = testing.use_assertion;
            let input = if assertion {
                testing.assertion.clone()
            } else {
                testing.suite_path.clone()
            };
            testing.running = true;
            testing.error = None;
            testing.results.clear();
            let (sessions, tx, ctx) = (self.sessions.clone(), self.tx.clone(), ctx.clone());
            self.rt.spawn(async move {
                let result = async {
                    let live = sessions.get(&sid).await?;
                    ensure!(
                        assertion || !live.info.read().await.read_only,
                        "utPLSQL requires a writable connection"
                    );
                    run_tests(live.backend.as_ref(), &input, assertion).await
                }
                .await
                .map_err(|error| format!("{error:#}"));
                let _ = tx.send(AsyncMsg::Workspace(sid, WorkspaceMsg::TestsDone(result)));
                ctx.request_repaint();
            });
        }
        if testing.running {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Running tests…");
            });
        }
        if let Some(error) = &testing.error {
            theme::error_banner(ui, error);
        }
        if !testing.results.is_empty() {
            ui.separator();
            let rows = testing
                .results
                .iter()
                .map(|test| {
                    vec![
                        json!(test.verdict.label()),
                        json!(test.name),
                        json!(test.detail),
                    ]
                })
                .collect::<Vec<_>>();
            render_toad_grid(
                ui,
                "ut-results",
                &["Status".into(), "Test".into(), "Result".into()],
                &rows,
                &mut self.workspace.grid_sorts,
                None,
            );
        }
    }

    pub(super) fn render_automation(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let config = &mut self.workspace.automation;
        ui.heading("Automation Designer");
        let mut start = false;
        ui.add_enabled_ui(!config.running, |ui| {
            ui.checkbox(&mut config.pipeline.health, "Run DB Health Check");
            ui.checkbox(&mut config.pipeline.export, "Export current schema DDL");
            if config.pipeline.health && config.pipeline.export {
                ui.checkbox(
                    &mut config.pipeline.stop_on_critical,
                    "Skip export if the health check fails or reports a critical issue",
                );
            }
            ui.horizontal_wrapped(|ui| {
                start = ui
                    .add_enabled(
                        config.pipeline.health || config.pipeline.export,
                        egui::Button::new("Run pipeline"),
                    )
                    .clicked();
                if ui.button("Save steps").clicked() {
                    self.workspace.status_text = match self
                        .store
                        .save_tool_setting("automation_steps", &config.pipeline)
                    {
                        Ok(()) => "Automation steps saved.".into(),
                        Err(error) => format!("Save automation steps: {error}"),
                    };
                }
            });
        });
        if start && let Some(sid) = self.active_session_id.clone() {
            config.running = true;
            config.output = None;
            let pipeline = config.pipeline.clone();
            let schema = self.workspace.sb_schema.clone();
            let (sessions, tx, ctx) = (self.sessions.clone(), self.tx.clone(), ctx.clone());
            self.rt.spawn(async move {
                let result = match sessions.get(&sid).await {
                    Ok(live) => Ok(run_pipeline(live.backend.as_ref(), &schema, pipeline).await),
                    Err(error) => Err(error.to_string()),
                };
                let _ = tx.send(AsyncMsg::Workspace(sid, WorkspaceMsg::PipelineDone(result)));
                ctx.request_repaint();
            });
        }
        if config.running {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Running pipeline…");
            });
        }
        if let Some(outcome) = &config.output {
            ui.separator();
            let rows = outcome
                .steps
                .iter()
                .map(|(step, result)| {
                    let (status, detail) = match result {
                        Ok(text) => ("Complete", text),
                        Err(text) => ("Error", text),
                    };
                    vec![json!(step), json!(status), json!(detail)]
                })
                .collect::<Vec<_>>();
            render_toad_grid(
                ui,
                "pipeline-results",
                &["Action".into(), "Status".into(), "Result".into()],
                &rows,
                &mut self.workspace.grid_sorts,
                None,
            );
            if let Some(ddl) = &outcome.ddl
                && !ddl.is_empty()
                && ui.button("Open exported DDL in Editor").clicked()
            {
                let ddl = ddl.clone();
                self.workspace.open_editor("Automation DDL", ddl);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_assertion_uses_the_returned_value() {
        assert_eq!(
            assertion_verdict(&[vec![json!(1)]]).unwrap(),
            Verdict::Passed
        );
        assert_eq!(
            assertion_verdict(&[vec![json!(0)]]).unwrap(),
            Verdict::Failed
        );
        assert!(assertion_verdict(&[vec![json!(1)], vec![json!(0)]]).is_err());
        assert!(assertion_verdict(&[]).is_err());
        assert!(assertion_statement("SELECT 1 FROM dual; DELETE FROM T").is_err());
        assert!(assertion_statement("UPDATE T SET ID = 1").is_err());
    }

    #[test]
    fn junit_report_keeps_each_test_verdict_and_rejects_partial_reports() {
        let xml = r#"<testsuites tests="4"><testsuite><testcase name="pass"/><testcase name="fail"><failure>assertion &lt; 1</failure></testcase><testcase name="error"><error>ORA-00942</error></testcase><testcase name="skip"><skipped/></testcase></testsuite></testsuites>"#;
        let results = junit_cases(xml).unwrap();
        assert_eq!(
            results.iter().map(|test| test.verdict).collect::<Vec<_>>(),
            vec![
                Verdict::Passed,
                Verdict::Failed,
                Verdict::Error,
                Verdict::Skipped
            ]
        );
        assert_eq!(results[1].detail, "assertion < 1");
        assert!(junit_cases(&xml.replace("tests=\"4\"", "tests=\"5\"")).is_err());
        assert!(junit_cases("<testsuites>").is_err());
    }

    #[tokio::test]
    #[ignore = "requires disposable Oracle XE with utPLSQL and the VOAD_UT_PARITY suite"]
    async fn oracle_utplsql_reports_pass_failure_and_missing_suite() -> Result<()> {
        let get = |key| std::env::var(key);
        let owner = get("VOAD_TEST_ORACLE_USER")?;
        let db = crate::db::oracle_thin::OracleThinBackend::connect(
            &get("VOAD_TEST_ORACLE_HOST")?,
            get("VOAD_TEST_ORACLE_PORT")?.parse()?,
            &get("VOAD_TEST_ORACLE_SERVICE")?,
            "",
            false,
            false,
            "",
            &owner,
            &get("VOAD_TEST_ORACLE_PASSWORD")?,
            crate::models::ConnectAs::Normal,
            false,
            "",
        )
        .await?;
        let results = run_tests(&db, &format!("{owner}.VOAD_UT_PARITY"), false).await?;
        assert!(results.iter().any(|test| test.verdict == Verdict::Passed));
        assert!(results.iter().any(|test| test.verdict == Verdict::Failed));
        assert!(
            run_tests(&db, &format!("{owner}.VOAD_NOT_A_SUITE"), false)
                .await
                .is_err()
        );
        Ok(())
    }

    #[tokio::test]
    async fn pipeline_executes_selected_backend_steps() {
        let sandbox = crate::db::sandbox::OracleSandbox::open("HR", false).unwrap();
        let old: Pipeline = serde_json::from_str(r#"{"health":true,"export":true}"#).unwrap();
        assert!(!old.skip_export(Some(3)));
        let mut guarded = Pipeline { stop_on_critical: true, ..old };
        assert!(guarded.skip_export(None));
        assert!(guarded.skip_export(Some(1)));
        assert!(!guarded.skip_export(Some(0)));
        guarded.health = false;
        assert!(!guarded.skip_export(None));
        let health_only = run_pipeline(
            &sandbox,
            "HR",
            Pipeline {
                health: true,
                export: false,
                ..Default::default()
            },
        )
        .await;
        assert!(health_only.health.is_some());
        assert!(health_only.ddl.is_none());
        let export = run_pipeline(
            &sandbox,
            "HR",
            Pipeline {
                health: false,
                export: true,
                ..Default::default()
            },
        )
        .await;
        assert!(export.ddl.unwrap().contains("CREATE"));
        assert!(export.health.is_none());
    }
}
