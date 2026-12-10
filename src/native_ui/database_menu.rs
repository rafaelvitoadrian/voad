use super::database_menu_data::DATABASE;
use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Action {
    Branch,
    View(ActiveView),
    Compare(bool),
    Create(&'static str),
    Exchange(ExchangeMode),
    Diagnostic(usize),
    Analyze,
    Quest,
    Explain,
    SpoolScreen,
    SpoolFile,
    Workflow(&'static str),
}

pub(super) struct Entry {
    pub id: &'static str,
    pub label: &'static str,
    pub path: &'static str,
    pub begin_group: bool,
    pub action: Action,
    pub coverage: &'static str,
    pub children: &'static [Entry],
}

impl Entry {
    fn needs_connection(&self) -> bool {
        !matches!(
            self.action,
            Action::SpoolScreen
                | Action::SpoolFile
                | Action::Analyze
                | Action::Quest
                | Action::View(ActiveView::Editor)
        )
    }

    pub(super) fn enabled(&self, connected: bool) -> bool {
        connected || !self.needs_connection()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ExchangeMode {
    Export,
    Csv,
    Generate,
}

#[derive(Default)]
pub(super) struct State {
    screen: bool,
    file_dialog: bool,
    file_path: String,
    file_error: Option<String>,
}

fn draw(
    ui: &mut egui::Ui,
    entries: &[Entry],
    connected: bool,
    screen: bool,
    file: bool,
) -> Option<&'static str> {
    let mut picked = None;
    for entry in entries {
        if entry.begin_group {
            ui.separator();
        }
        if entry.action == Action::Branch {
            ui.menu_button(entry.label, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(entry.id)
                    .max_height((ui.ctx().content_rect().height() - 80.).clamp(120., 500.))
                    .show(ui, |ui| {
                        picked = draw(ui, entry.children, connected, screen, file);
                    });
            });
            continue;
        }
        if leaf_button(ui, entry, connected, screen, file).clicked() {
            picked = Some(entry.id);
            ui.close();
        }
    }
    picked
}

fn leaf_button(
    ui: &mut egui::Ui,
    entry: &Entry,
    connected: bool,
    screen: bool,
    file: bool,
) -> egui::Response {
    let checked = match entry.action {
        Action::SpoolScreen => screen,
        Action::SpoolFile => file,
        _ => false,
    };
    let label = egui::RichText::new(entry.label);
    let button = match entry.action {
        Action::View(ActiveView::Editor) => {
            egui::Button::image_and_text(toad_icons::img(toad_icons::EDITOR, 16.), label)
        }
        Action::View(ActiveView::SchemaBrowser) => {
            egui::Button::image_and_text(toad_icons::img(toad_icons::SCHEMA_BROWSER, 16.), label)
        }
        _ => egui::Button::new(label),
    }
    .selected(checked);
    let reason = if !entry.enabled(connected) {
        "Connect to a database first."
    } else {
        entry.coverage
    };
    ui.add_enabled(entry.enabled(connected), button)
        .on_hover_text(format!("{}\n{reason}", entry.path))
}

fn find(entries: &'static [Entry], id: &str) -> Option<&'static Entry> {
    entries.iter().find_map(|entry| {
        if entry.id == id {
            Some(entry)
        } else {
            find(entry.children, id)
        }
    })
}

impl VoadApp {
    pub(super) fn render_database_menu(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let connected = self.active_session_id.is_some();
        let mut picked = None;
        ui.menu_button(DATABASE.label, |ui| {
            picked = draw(
                ui,
                DATABASE.children,
                connected,
                self.options.spool_sql_to_screen,
                self.options.spool_sql_to_file,
            );
        });
        if let Some(id) = picked {
            self.dispatch_database_menu(ctx, id);
        }
    }

    pub(super) fn dispatch_database_menu(&mut self, ctx: &egui::Context, id: &str) {
        let Some(entry) = find(DATABASE.children, id) else {
            return;
        };
        if !entry.enabled(self.active_session_id.is_some()) {
            self.workspace.status_text = "Connect to a database first.".into();
            return;
        }
        match entry.action {
            Action::View(view) => self.switch_view(ctx, view),
            Action::Create(kind) => {
                self.workspace.co_type = kind.into();
                self.workspace.co_schema = self.workspace.editor_schema.clone();
                self.regenerate_create_ddl();
                self.switch_view(ctx, ActiveView::CreateObject);
            }
            Action::Compare(schemas) => {
                self.workspace.cmp_schemas = schemas;
                self.switch_view(ctx, ActiveView::Compare);
                self.workspace.status_text = if schemas {
                    "Compare Schemas"
                } else {
                    "Compare Data"
                }
                .into();
            }
            Action::Exchange(mode) => {
                self.workspace.exchange_mode = mode;
                self.switch_view(ctx, ActiveView::ImportExport);
            }
            Action::Diagnostic(index) => {
                self.workspace.diag_tab = index;
                self.switch_view(ctx, ActiveView::Diagnose);
            }
            Action::Analyze => {
                let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
                tab.last_analysis = Some(sql_engine::analyze_code(&tab.sql));
                tab.bottom_tab = EditorBottomTab::CodeAnalysis;
                tab.tools.results_pane = ResultsPane::Docked;
                let id = tab.id;
                self.workspace.activate(WindowId::Editor(id));
            }
            Action::Quest => self.open_quest_for_editor(ctx),
            Action::Explain => {
                let id = self.workspace.editor_tabs[self.workspace.active_editor_idx].id;
                self.workspace.activate(WindowId::Editor(id));
                self.run_explain(ctx);
            }
            Action::SpoolScreen => {
                let mut options = self.options.clone();
                options.spool_sql_to_screen = !options.spool_sql_to_screen;
                match self.store.save_options(&options) {
                    Ok(()) => {
                        self.options = options;
                        self.database_menu.screen = self.options.spool_sql_to_screen;
                    }
                    Err(error) => {
                        self.workspace.status_text = format!("Save spool settings failed. {error}")
                    }
                }
            }
            Action::SpoolFile => {
                if self.options.spool_sql_to_file {
                    let mut options = self.options.clone();
                    options.spool_sql_to_file = false;
                    match self.store.save_options(&options) {
                        Ok(()) => self.options = options,
                        Err(error) => {
                            self.workspace.status_text =
                                format!("Save spool settings failed. {error}")
                        }
                    }
                } else {
                    self.database_menu.file_path = self.options.spool_file_path.clone();
                    self.database_menu.file_error = None;
                    self.database_menu.file_dialog = true;
                }
            }
            Action::Workflow(id) => self.open_database_tool(id),
            Action::Branch => {}
        }
    }

    pub(super) fn render_database_menu_windows(&mut self, ctx: &egui::Context) {
        if self.database_menu.file_dialog {
            let mut open = true;
            let mut enable = false;
            egui::Window::new("Spool SQL to File")
                .open(&mut open)
                .resizable(true)
                .show(ctx, |ui| {
                    ui.label("Record SQL submitted by the Editor to this file.");
                    ui.label("File path");
                    ui.add(
                        theme::text_field(&mut self.database_menu.file_path).desired_width(420.),
                    );
                    if let Some(error) = &self.database_menu.file_error {
                        theme::error_banner(ui, error);
                    }
                    enable = ui
                        .add_enabled(
                            !self.database_menu.file_path.trim().is_empty(),
                            egui::Button::new("Enable"),
                        )
                        .clicked();
                });
            if enable {
                let path = spool_path(&self.database_menu.file_path);
                let result = path.and_then(|path| {
                    std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(path)?;
                    let mut options = self.options.clone();
                    options.spool_file_path = self.database_menu.file_path.trim().into();
                    options.spool_sql_to_file = true;
                    self.store.save_options(&options)?;
                    self.options = options;
                    Ok(())
                });
                match result {
                    Ok(()) => open = false,
                    Err(error) => self.database_menu.file_error = Some(error.to_string()),
                }
            }
            self.database_menu.file_dialog = open;
        }
        if self.database_menu.screen {
            let mut open = true;
            egui::Window::new("Spool SQL")
                .open(&mut open)
                .default_size([680., 400.])
                .show(ctx, |ui| {
                    ui.label("Editor statements and script executions");
                    match self.store.list_spool() {
                        Ok(entries) => {
                            egui::ScrollArea::both().show(ui, |ui| {
                                for entry in entries {
                                    ui.weak(format!(
                                        "{} · {} · {} · {} ms",
                                        entry.timestamp,
                                        entry.session_label,
                                        entry.status,
                                        entry.elapsed_ms
                                    ));
                                    ui.code(&entry.sql);
                                    ui.separator();
                                }
                            });
                        }
                        Err(error) => theme::error_banner(ui, error.to_string()),
                    }
                });
            self.database_menu.screen = open;
        }
    }
}

pub(super) fn spool_path(input: &str) -> anyhow::Result<std::path::PathBuf> {
    let input = input.trim();
    anyhow::ensure!(!input.is_empty(), "Enter a file path.");
    if let Some(rest) = input
        .strip_prefix("~/")
        .or_else(|| input.strip_prefix("~\\"))
    {
        return Ok(dirs::home_dir()
            .ok_or_else(|| anyhow::anyhow!("Home directory is unavailable."))?
            .join(rest));
    }
    Ok(input.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flatten<'a>(entries: &'a [Entry], output: &mut Vec<&'a Entry>) {
        for entry in entries {
            output.push(entry);
            flatten(entry.children, output);
        }
    }

    #[test]
    fn database_menu_matches_all_dfm_rows_and_separator_positions() {
        let mut entries = vec![&DATABASE];
        flatten(DATABASE.children, &mut entries);
        let inventory = include_str!("../../docs/toad_database_menu_inventory.tsv");
        let rows: Vec<_> = inventory.lines().skip(1).collect();
        assert_eq!(rows.len(), 144);
        assert_eq!(entries.len(), rows.len());
        let mut ids = std::collections::HashSet::new();
        for (entry, row) in entries.into_iter().zip(rows) {
            let fields: Vec<_> = row.split('\t').collect();
            assert_eq!(entry.path, fields[0]);
            assert_eq!(entry.id, fields[2]);
            assert_eq!(entry.label, fields[3]);
            assert_eq!(entry.begin_group, fields[7] == "true");
            assert_eq!(entry.children.is_empty(), fields[8] != "submenu");
            assert!(ids.insert(entry.id));
        }
        assert_eq!(
            DATABASE
                .children
                .iter()
                .map(|entry| entry.label)
                .collect::<Vec<_>>(),
            [
                "Editor",
                "Schema Browser",
                "Administer",
                "Compare",
                "Create",
                "Diagnose",
                "Export",
                "Import",
                "Monitor",
                "Optimize",
                "Report",
                "Spool SQL"
            ]
        );
    }

    async fn exercise_command(id: &str) {
        let (mut app, ctx) = super::super::tests::make_app();
        app.show_login_modal = false;
        let entry = find(DATABASE.children, id).unwrap();
        assert!(entry.children.is_empty());
        let original_sql = app.workspace.editor_tabs[0].sql.clone();
        let windows = app.workspace.windows.clone();
        app.dispatch_database_menu(&ctx, id);
        if !entry.enabled(false) {
            assert_eq!(app.workspace.windows, windows);
            assert_eq!(app.workspace.editor_tabs[0].sql, original_sql);
            assert!(app.workspace.status_text.contains("Connect"));
        }
        let mut request = app.login_req.clone();
        request.method = ConnectMethod::Sandbox;
        app.connect_request(&ctx, request);
        tokio::time::timeout(Duration::from_secs(5), async {
            while app.active_session_id.is_none() {
                tokio::time::sleep(Duration::from_millis(5)).await;
                app.poll_async(&ctx);
            }
        })
        .await
        .unwrap();
        app.dispatch_database_menu(&ctx, id);
        match entry.action {
            Action::View(view) => assert_eq!(app.workspace.view(), Some(view)),
            Action::Compare(schemas) => {
                assert_eq!(app.workspace.view(), Some(ActiveView::Compare));
                assert_eq!(app.workspace.cmp_schemas, schemas);
            }
            Action::Create(kind) => {
                assert_eq!(app.workspace.view(), Some(ActiveView::CreateObject));
                assert_eq!(app.workspace.co_type, kind);
                assert!(app.workspace.co_ddl.contains("CREATE"));
            }
            Action::Exchange(mode) => {
                assert_eq!(app.workspace.exchange_mode, mode);
                assert_eq!(app.workspace.view(), Some(ActiveView::ImportExport));
            }
            Action::Diagnostic(index) => {
                assert_eq!(app.workspace.diag_tab, index);
                assert_eq!(app.workspace.view(), Some(ActiveView::Diagnose));
            }
            Action::Analyze => assert!(app.workspace.editor_tabs[0].last_analysis.is_some()),
            Action::Quest => assert!(app.quest_handoff.is_some()),
            Action::SpoolFile => assert!(app.database_menu.file_dialog),
            Action::SpoolScreen => assert_eq!(
                app.store.get_options().unwrap().spool_sql_to_screen,
                app.options.spool_sql_to_screen
            ),
            Action::Explain => {}
            Action::Workflow(id) => assert!(crate::db::database_tools::definition(id).is_some()),
            Action::Branch => unreachable!(),
        }
        assert_eq!(app.workspace.editor_tabs[0].sql, original_sql);
    }

    #[test]
    fn every_leaf_button_respects_pointer_input_and_connection_state() {
        let mut entries = Vec::new();
        flatten(DATABASE.children, &mut entries);
        for entry in entries
            .into_iter()
            .filter(|entry| entry.children.is_empty())
        {
            for dark in [true, false] {
                for connected in [true, false] {
                    let ctx = egui::Context::default();
                    theme::apply_theme(&ctx, dark);
                    let mut rect = egui::Rect::NOTHING;
                    let mut clicked = false;
                    let mut frame = |events| {
                        let mut output = ctx.run_ui(
                            egui::RawInput {
                                screen_rect: Some(egui::Rect::from_min_size(
                                    egui::Pos2::ZERO,
                                    egui::vec2(680., 480.),
                                )),
                                events,
                                ..Default::default()
                            },
                            |ui| {
                                let response = leaf_button(ui, entry, connected, false, false);
                                rect = response.rect;
                                clicked = response.clicked();
                            },
                        );
                        output.textures_delta.clear();
                        assert!(
                            output
                                .shapes
                                .iter()
                                .all(|shape| shape.clip_rect.is_finite())
                        );
                        (rect, clicked)
                    };
                    let (rect, _) = frame(vec![]);
                    let pos = rect.center();
                    let pointer = |pressed| egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    };
                    frame(vec![egui::Event::PointerMoved(pos), pointer(true)]);
                    let (_, clicked) = frame(vec![pointer(false)]);
                    assert_eq!(clicked, entry.enabled(connected), "{}", entry.path);
                }
            }
        }
    }

    #[tokio::test]
    async fn editor_jobs_record_spool_and_errors_stay_with_the_source_editor() {
        let (mut app, ctx) = super::super::tests::make_app();
        app.show_login_modal = false;
        let mut request = app.login_req.clone();
        request.method = ConnectMethod::Sandbox;
        app.connect_request(&ctx, request);
        tokio::time::timeout(Duration::from_secs(5), async {
            while app.active_session_id.is_none() {
                tokio::time::sleep(Duration::from_millis(5)).await;
                app.poll_async(&ctx);
            }
        })
        .await
        .unwrap();
        app.options.spool_sql_to_screen = true;
        app.options.spool_sql_to_file = false;
        app.store.save_options(&app.options).unwrap();
        let id = app.workspace.editor_tabs[0].id;
        app.workspace.editor_tabs[0].sql = "SELECT 7 FROM DUAL".into();
        app.launch_editor_job(
            &ctx,
            "SELECT 7 FROM DUAL".into(),
            vec![],
            false,
            Default::default(),
        );
        tokio::time::timeout(Duration::from_secs(5), async {
            while app.store.list_spool().unwrap().is_empty() {
                tokio::time::sleep(Duration::from_millis(5)).await;
                app.poll_async(&ctx);
            }
        })
        .await
        .unwrap();
        let entries = app.store.list_spool().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].sql, "SELECT 7 FROM DUAL");
        assert_eq!(entries[0].status, "OK");
        app.workspace.open_editor("Editor", "other".into());
        let session = app.active_session_id.clone().unwrap();
        app.receive_workspace_msg(
            &ctx,
            &session,
            WorkspaceMsg::SpoolError(id, "Access denied".into()),
        );
        assert!(
            app.workspace.editor_tabs[0]
                .messages
                .iter()
                .any(|message| message.contains("Access denied"))
        );
        assert!(
            !app.workspace.editor_tabs[1]
                .messages
                .iter()
                .any(|message| message.contains("Access denied"))
        );
    }

    #[tokio::test]
    async fn unknown_action_does_not_change_the_workspace() {
        let (mut app, ctx) = super::super::tests::make_app();
        let sql = app.workspace.editor_tabs[0].sql.clone();
        let status = app.workspace.status_text.clone();
        app.dispatch_database_menu(&ctx, "unknown-command");
        assert_eq!(app.workspace.editor_tabs[0].sql, sql);
        assert_eq!(app.workspace.status_text, status);
    }

    #[test]
    fn spool_preserves_sql_and_reports_file_failure() -> anyhow::Result<()> {
        let store = UserStore::from_connection(rusqlite::Connection::open_in_memory()?)?;
        let mut options = store.get_options()?;
        options.spool_sql_to_file = false;
        store.save_options(&options)?;
        store.add_spool("test", "select 'a;b' from dual", 10, "OK", "1")?;
        assert_eq!(store.list_spool()?[0].sql, "select 'a;b' from dual");
        let directory =
            std::env::temp_dir().join(format!("voad-menu-spool-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&directory)?;
        options.spool_file_path = directory.join("spool.sql").to_string_lossy().into();
        options.spool_sql_to_file = true;
        store.save_options(&options)?;
        let sql = "BEGIN\n  NULL;\nEND;\n/";
        store.add_spool("test", sql, 1, "OK", "")?;
        let written = std::fs::read_to_string(&options.spool_file_path)?;
        assert!(written.contains(sql));
        assert!(!written.contains("/;"));
        options.spool_file_path = directory.to_string_lossy().into();
        store.save_options(&options)?;
        assert!(store.add_spool("test", "select 1", 1, "OK", "").is_err());
        assert!(spool_path("  ").is_err());
        assert_eq!(spool_path("a~b.sql")?, std::path::PathBuf::from("a~b.sql"));
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }
    #[tokio::test]
    async fn command_mprocedureeditor() {
        exercise_command("mProcedureEditor").await;
    }

    #[tokio::test]
    async fn command_objects1() {
        exercise_command("Objects1").await;
    }

    #[tokio::test]
    async fn command_asmmanager1() {
        exercise_command("ASMManager1").await;
    }

    #[tokio::test]
    async fn command_auditobjects1() {
        exercise_command("AuditObjects1").await;
    }

    #[tokio::test]
    async fn command_auditsql1() {
        exercise_command("AuditSQL1").await;
    }

    #[tokio::test]
    async fn command_mmultipleobjectprivs() {
        exercise_command("mMultipleObjectPrivs").await;
    }

    #[tokio::test]
    async fn command_nlsparameters1() {
        exercise_command("NLSParameters1").await;
    }

    #[tokio::test]
    async fn command_oracleparameters1() {
        exercise_command("OracleParameters1").await;
    }

    #[tokio::test]
    async fn command_redologmanager1() {
        exercise_command("RedoLogManager1").await;
    }

    #[tokio::test]
    async fn command_tablespaces1() {
        exercise_command("TableSpaces1").await;
    }

    #[tokio::test]
    async fn command_mdatacompare() {
        exercise_command("mDataCompare").await;
    }

    #[tokio::test]
    async fn command_mcomparemultipletables() {
        exercise_command("mCompareMultipleTables").await;
    }

    #[tokio::test]
    async fn command_mcomparedatabases() {
        exercise_command("mCompareDatabases").await;
    }

    #[tokio::test]
    async fn command_tableduplicates1() {
        exercise_command("TableDuplicates1").await;
    }

    #[tokio::test]
    async fn command_bbcomparemultipleschemas() {
        exercise_command("bbCompareMultipleSchemas").await;
    }

    #[tokio::test]
    async fn command_msingleobjectcompare() {
        exercise_command("mSingleObjectCompare").await;
    }

    #[tokio::test]
    async fn command_mconstraint() {
        exercise_command("mConstraint").await;
    }

    #[tokio::test]
    async fn command_mdblink() {
        exercise_command("mDBLink").await;
    }

    #[tokio::test]
    async fn command_mindex() {
        exercise_command("mIndex").await;
    }

    #[tokio::test]
    async fn command_mtable() {
        exercise_command("mTable").await;
    }

    #[tokio::test]
    async fn command_mtablespace() {
        exercise_command("mTablespace").await;
    }

    #[tokio::test]
    async fn command_muser() {
        exercise_command("mUser").await;
    }

    #[tokio::test]
    async fn command_mview() {
        exercise_command("mView").await;
    }

    #[tokio::test]
    async fn command_mschedulerchains() {
        exercise_command("mSchedulerChains").await;
    }

    #[tokio::test]
    async fn command_job1() {
        exercise_command("Job1").await;
    }

    #[tokio::test]
    async fn command_mschedulerjobs() {
        exercise_command("mSchedulerJobs").await;
    }

    #[tokio::test]
    async fn command_mschedulerjobclasses() {
        exercise_command("mSchedulerJobClasses").await;
    }

    #[tokio::test]
    async fn command_mschedulerprograms() {
        exercise_command("mSchedulerPrograms").await;
    }

    #[tokio::test]
    async fn command_mschedulerschedules() {
        exercise_command("mSchedulerSchedules").await;
    }

    #[tokio::test]
    async fn command_mschedulerwindows() {
        exercise_command("mSchedulerWindows").await;
    }

    #[tokio::test]
    async fn command_mschedulerwindowgroups() {
        exercise_command("mSchedulerWindowGroups").await;
    }

    #[tokio::test]
    async fn command_manalyticview() {
        exercise_command("mAnalyticView").await;
    }

    #[tokio::test]
    async fn command_mattributedimension() {
        exercise_command("mAttributeDimension").await;
    }

    #[tokio::test]
    async fn command_mauditpolicy() {
        exercise_command("mAuditPolicy").await;
    }

    #[tokio::test]
    async fn command_mcluster() {
        exercise_command("mCluster").await;
    }

    #[tokio::test]
    async fn command_collection1() {
        exercise_command("Collection1").await;
    }

    #[tokio::test]
    async fn command_mcontext() {
        exercise_command("mContext").await;
    }

    #[tokio::test]
    async fn command_mdimension() {
        exercise_command("mDimension").await;
    }

    #[tokio::test]
    async fn command_mhierarchy() {
        exercise_command("mHierarchy").await;
    }

    #[tokio::test]
    async fn command_minmemoryjoingroup() {
        exercise_command("mInMemoryJoinGroup").await;
    }

    #[tokio::test]
    async fn command_mmaterializedview() {
        exercise_command("mMaterializedView").await;
    }

    #[tokio::test]
    async fn command_msnapshotlog() {
        exercise_command("mSnapshotLog").await;
    }

    #[tokio::test]
    async fn command_object1() {
        exercise_command("Object1").await;
    }

    #[tokio::test]
    async fn command_mpolicy() {
        exercise_command("mPolicy").await;
    }

    #[tokio::test]
    async fn command_mpolicygroup() {
        exercise_command("mPolicyGroup").await;
    }

    #[tokio::test]
    async fn command_mqueue() {
        exercise_command("mQueue").await;
    }

    #[tokio::test]
    async fn command_mqueuetable() {
        exercise_command("mQueueTable").await;
    }

    #[tokio::test]
    async fn command_mrefreshgroup() {
        exercise_command("mRefreshGroup").await;
    }

    #[tokio::test]
    async fn command_mredactionpolicy() {
        exercise_command("mRedactionPolicy").await;
    }

    #[tokio::test]
    async fn command_msequence() {
        exercise_command("mSequence").await;
    }

    #[tokio::test]
    async fn command_msynonym() {
        exercise_command("mSynonym").await;
    }

    #[tokio::test]
    async fn command_mtransformation() {
        exercise_command("mTransformation").await;
    }

    #[tokio::test]
    async fn command_mtrigger() {
        exercise_command("mTrigger").await;
    }

    #[tokio::test]
    async fn command_mzonemaps() {
        exercise_command("mZoneMaps").await;
    }

    #[tokio::test]
    async fn command_mcdbresourceplan() {
        exercise_command("mCDBResourcePlan").await;
    }

    #[tokio::test]
    async fn command_mcredential() {
        exercise_command("mCredential").await;
    }

    #[tokio::test]
    async fn command_mdirectory() {
        exercise_command("mDirectory").await;
    }

    #[tokio::test]
    async fn command_medition() {
        exercise_command("mEdition").await;
    }

    #[tokio::test]
    async fn command_mflashbackarchive() {
        exercise_command("mFlashbackArchive").await;
    }

    #[tokio::test]
    async fn command_mlibrary() {
        exercise_command("mLibrary").await;
    }

    #[tokio::test]
    async fn command_bbcreatepluggabledatabase() {
        exercise_command("bbCreatePluggableDatabase").await;
    }

    #[tokio::test]
    async fn command_mprofile() {
        exercise_command("mProfile").await;
    }

    #[tokio::test]
    async fn command_mresourcegroup() {
        exercise_command("mResourceGroup").await;
    }

    #[tokio::test]
    async fn command_mresourceplan() {
        exercise_command("mResourcePlan").await;
    }

    #[tokio::test]
    async fn command_mrole() {
        exercise_command("mRole").await;
    }

    #[tokio::test]
    async fn command_mrollbacksegment() {
        exercise_command("mRollbackSegment").await;
    }

    #[tokio::test]
    async fn command_munifiedauditpolicy() {
        exercise_command("mUnifiedAuditPolicy").await;
    }

    #[tokio::test]
    async fn command_malertlogviewer() {
        exercise_command("mAlertLogViewer").await;
    }

    #[tokio::test]
    async fn command_miruncodexpert() {
        exercise_command("miRunCodeXpert").await;
    }

    #[tokio::test]
    async fn command_healthcheck1() {
        exercise_command("HealthCheck1").await;
    }

    #[tokio::test]
    async fn command_mlogminer() {
        exercise_command("mLogMiner").await;
    }

    #[tokio::test]
    async fn command_mlogswitchfrequencymap() {
        exercise_command("mLogSwitchFrequencyMap").await;
    }

    #[tokio::test]
    async fn command_msegmentadvisor() {
        exercise_command("mSegmentAdvisor").await;
    }

    #[tokio::test]
    async fn command_dxbbprojectlucy() {
        exercise_command("dxbbProjectLucy").await;
    }

    #[tokio::test]
    async fn command_tablespacemap1() {
        exercise_command("TablespaceMap1").await;
    }

    #[tokio::test]
    async fn command_dxbarbutton3() {
        exercise_command("dxBarButton3").await;
    }

    #[tokio::test]
    async fn command_bbtracefilebrowser() {
        exercise_command("bbTraceFileBrowser").await;
    }

    #[tokio::test]
    async fn command_mundoadvisor() {
        exercise_command("mUndoAdvisor").await;
    }

    #[tokio::test]
    async fn command_dxbarbutton17() {
        exercise_command("dxBarButton17").await;
    }

    #[tokio::test]
    async fn command_mdatasubsetwizard() {
        exercise_command("mDataSubsetWizard").await;
    }

    #[tokio::test]
    async fn command_bbexportddl() {
        exercise_command("bbExportDDL").await;
    }

    #[tokio::test]
    async fn command_dxexportfilebrowser() {
        exercise_command("dxExportFileBrowser").await;
    }

    #[tokio::test]
    async fn command_mexportwizard() {
        exercise_command("mExportWizard").await;
    }

    #[tokio::test]
    async fn command_mgeneratedatabasescript() {
        exercise_command("mGenerateDatabaseScript").await;
    }

    #[tokio::test]
    async fn command_mgenerateschemascript() {
        exercise_command("mGenerateSchemaScript").await;
    }

    #[tokio::test]
    async fn command_exporttableasflatfile1() {
        exercise_command("ExportTableasFlatFile1").await;
    }

    #[tokio::test]
    async fn command_dxbarbutton18() {
        exercise_command("dxBarButton18").await;
    }

    #[tokio::test]
    async fn command_bbgeneratedata() {
        exercise_command("bbGenerateData").await;
    }

    #[tokio::test]
    async fn command_importtabledata() {
        exercise_command("ImportTableData").await;
    }

    #[tokio::test]
    async fn command_importutilitywizard1() {
        exercise_command("ImportUtilityWizard1").await;
    }

    #[tokio::test]
    async fn command_msqlloaderinterface() {
        exercise_command("mSQLLoaderInterface").await;
    }

    #[tokio::test]
    async fn command_datapumpmanager() {
        exercise_command("DataPumpManager").await;
    }

    #[tokio::test]
    async fn command_addmreport1() {
        exercise_command("AddmReport1").await;
    }

    #[tokio::test]
    async fn command_bbashbrowser() {
        exercise_command("bbASHBrowser").await;
    }

    #[tokio::test]
    async fn command_bbawrbrowser() {
        exercise_command("bbAWRBrowser").await;
    }

    #[tokio::test]
    async fn command_dxbarbutton8() {
        exercise_command("dxBarButton8").await;
    }

    #[tokio::test]
    async fn command_instancemonitor1() {
        exercise_command("InstanceMonitor1").await;
    }

    #[tokio::test]
    async fn command_dxbarbutton10() {
        exercise_command("dxBarButton10").await;
    }

    #[tokio::test]
    async fn command_mindexmonitoring() {
        exercise_command("mIndexMonitoring").await;
    }

    #[tokio::test]
    async fn command_databasemonitor1() {
        exercise_command("DatabaseMonitor1").await;
    }

    #[tokio::test]
    async fn command_dxbarbutton14() {
        exercise_command("dxBarButton14").await;
    }

    #[tokio::test]
    async fn command_traceoptimization1() {
        exercise_command("TraceOptimization1").await;
    }

    #[tokio::test]
    async fn command_dxbbstatspackbrowser() {
        exercise_command("dxbbStatsPackBrowser").await;
    }

    #[tokio::test]
    async fn command_dxbarbutton21() {
        exercise_command("dxBarButton21").await;
    }

    #[tokio::test]
    async fn command_mtopsessionfinder() {
        exercise_command("mTopSessionFinder").await;
    }

    #[tokio::test]
    async fn command_dxbarbutton24() {
        exercise_command("dxBarButton24").await;
    }

    #[tokio::test]
    async fn command_bbanalyzeobjects() {
        exercise_command("bbAnalyzeObjects").await;
    }

    #[tokio::test]
    async fn command_bbsinglestatementtuner() {
        exercise_command("bbSingleStatementTuner").await;
    }

    #[tokio::test]
    async fn command_bbautoindex() {
        exercise_command("bbAutoIndex").await;
    }

    #[tokio::test]
    async fn command_dxbarbutton19() {
        exercise_command("dxBarButton19").await;
    }

    #[tokio::test]
    async fn command_estimatetablesize1() {
        exercise_command("EstimateTableSize1").await;
    }

    #[tokio::test]
    async fn command_explainplanwindow1() {
        exercise_command("ExplainPlanWindow1").await;
    }

    #[tokio::test]
    async fn command_bboracletuningadvisor() {
        exercise_command("bbOracleTuningAdvisor").await;
    }

    #[tokio::test]
    async fn command_pinnedcode1() {
        exercise_command("PinnedCode1").await;
    }

    #[tokio::test]
    async fn command_profileranalysis1() {
        exercise_command("ProfilerAnalysis1").await;
    }

    #[tokio::test]
    async fn command_mrebuildmultipleindexes() {
        exercise_command("mRebuildMultipleIndexes").await;
    }

    #[tokio::test]
    async fn command_rebuildtable1() {
        exercise_command("RebuildTable1").await;
    }

    #[tokio::test]
    async fn command_manalyzechainedrows() {
        exercise_command("mAnalyzeChainedRows").await;
    }

    #[tokio::test]
    async fn command_dxbarbutton15() {
        exercise_command("dxBarButton15").await;
    }

    #[tokio::test]
    async fn command_coderoadmap() {
        exercise_command("CodeRoadMap").await;
    }

    #[tokio::test]
    async fn command_erdiagram() {
        exercise_command("ERDiagram").await;
    }

    #[tokio::test]
    async fn command_bbcxmetricshistory() {
        exercise_command("bbCXMetricsHistory").await;
    }

    #[tokio::test]
    async fn command_dxbarbutton4() {
        exercise_command("dxBarButton4").await;
    }

    #[tokio::test]
    async fn command_dxbarbutton1() {
        exercise_command("dxBarButton1").await;
    }

    #[tokio::test]
    async fn command_databrowser1() {
        exercise_command("DataBrowser1").await;
    }

    #[tokio::test]
    async fn command_sqlbuilder1() {
        exercise_command("SQLBuilder1").await;
    }

    #[tokio::test]
    async fn command_dxbarbutton20() {
        exercise_command("dxBarButton20").await;
    }

    #[tokio::test]
    async fn command_dxbarbutton29() {
        exercise_command("dxBarButton29").await;
    }

    #[tokio::test]
    async fn command_toscreen() {
        exercise_command("ToScreen").await;
    }

    #[tokio::test]
    async fn command_tofile() {
        exercise_command("ToFile").await;
    }
}
