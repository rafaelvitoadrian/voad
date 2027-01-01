use super::*;
use voad_icons::{icon_btn, split_button, toolbar_button};

#[derive(serde::Serialize, serde::Deserialize)]
enum SavedWindow {
    Editor {
        title: String,
        sql: String,
        saved_sql: String,
        kind: DocumentKind,
        file: Option<String>,
        #[serde(default)]
        desktop: SavedEditorDesktop,
    },
    Tool(ActiveView),
    DatabaseTool(database_tools::SavedTool),
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct SavedEditorDesktop {
    pane: ResultsPane,
    dock: ResultsDock,
    panel_docks: HashMap<EditorBottomTab, ResultsDock>,
    pinned: bool,
    split: bool,
    navigator: bool,
    bottom_tab: Option<EditorBottomTab>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn saved_toolbar_workspace_round_trips_and_protects_unsaved_sql() -> anyhow::Result<()> {
        let ctx = egui::Context::default();
        let store = Arc::new(UserStore::from_connection(
            rusqlite::Connection::open_in_memory()?,
        )?);
        let sessions = Arc::new(SessionManager::new(store.clone()));
        let mut app =
            VoadApp::with_context(&ctx, tokio::runtime::Handle::current(), store, sessions);
        app.workspace
            .open_editor("Worksheet", "SELECT 17 FROM DUAL".into());
        let panels=&mut app.workspace.editor_tabs[1].tools.panel_docks;
        panels.insert(EditorBottomTab::Messages,ResultsDock::Bottom);
        panels.insert(EditorBottomTab::DataGrid,ResultsDock::Right);
        app.workspace.open_tool(ActiveView::SessionBrowser);
        app.workspace.open_tool(ActiveView::Tablespaces);
        app.login_req.password = "login-secret-fixture".into();
        app.save_toolbar_workspace(String::new(), "Oracle tools".into())?;
        assert!(!serde_json::to_string(&app.store.list_workspaces()?)?.contains("login-secret-fixture"));
        let saved = app.store.list_workspaces()?.into_iter().next().unwrap();
        assert!(saved.windows.iter().any(|v|v["session_layout"].is_object()));
        let mut saved=saved;
        let settings=saved.windows.iter_mut().find(|v|v["session_layout"].is_object()).unwrap();
        settings["session_layout"]["cursor_split"]=serde_json::json!(0.75);
        settings["session_layout"]["details_left"]=serde_json::json!(true);
        app.workspace.editor_tabs[0].sql = "unsaved".into();
        assert!(app.restore_toolbar_workspace(&ctx, saved.clone()).is_err());
        assert_eq!(app.workspace.editor_tabs[0].sql, "unsaved");
        app.workspace.editor_tabs[0].sql = app.workspace.editor_tabs[0].tools.saved_sql.clone();
        app.restore_toolbar_workspace(&ctx, saved)?;
        let layout=serde_json::to_value(app.workspace.session_browser.save_layout())?;
        assert_eq!(layout["cursor_split"],0.75);
        assert_eq!(layout["details_left"],true);
        assert!(layout.get("filters").is_none());
        assert_eq!(app.workspace.view(), Some(ActiveView::Tablespaces));
        assert_eq!(app.workspace.editor_tabs[1].sql, "SELECT 17 FROM DUAL");
        let tab=&mut app.workspace.editor_tabs[1];
        tab.reveal(EditorBottomTab::DataGrid);
        assert_eq!(tab.tools.results_dock,ResultsDock::Right);
        tab.reveal(EditorBottomTab::Messages);
        assert_eq!(tab.tools.results_dock,ResultsDock::Bottom);
        let invalid = crate::models::WorkspaceLayout {
            id: "invalid".into(),
            name: "Broken".into(),
            windows: vec![serde_json::Value::Null],
            updated_at: String::new(),
        };
        assert!(app.restore_toolbar_workspace(&ctx, invalid).is_err());
        assert_eq!(app.workspace.view(), Some(ActiveView::Tablespaces));
        Ok(())
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct WorkspaceWindow {
    #[serde(default,skip_serializing_if="Option::is_none")]
    session_layout: Option<session_browser::SavedLayout>,
    window: SavedWindow,
    active: bool,
}

impl VoadApp {
    pub(super) fn render_standard_toolbar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            for (icon, title, view) in [
                (voad_icons::EDITOR, "Editor", ActiveView::Editor),
                (
                    voad_icons::SCHEMA_BROWSER,
                    "Schema Browser",
                    ActiveView::SchemaBrowser,
                ),
            ] {
                if icon_btn(ui, icon, title).clicked() {
                    self.switch_view(ctx, view);
                }
            }
            theme::toolbar_separator(ui);
            if split_button(
                ui,
                voad_icons::NEW_CONN,
                "New Connection",
                !self.connecting,
                |ui| {
                    if ui.button("New Connection…").clicked() {
                        self.show_login_modal = true;
                        ui.close();
                    }
                    let mut recent: Vec<_> = self
                        .saved_connections
                        .iter()
                        .filter(|record| record.last_connect.is_some())
                        .collect();
                    recent.sort_by(|a, b| b.last_connect.cmp(&a.last_connect));
                    let picked = recent.into_iter().take(12).find_map(|record| {
                        ui.button(format!("{}@{}", record.user, record.database))
                            .clicked()
                            .then(|| record.id.clone())
                    });
                    if let Some(id) = picked {
                        self.select_login(&id);
                        if self.login_req.connection_id.as_deref() == Some(&id)
                            && !self.login_req.password.is_empty()
                        {
                            self.connect_request(ctx, self.login_req.clone());
                        } else {
                            self.show_login_modal = true;
                        }
                        ui.close();
                    }
                },
            )
            .clicked()
            {
                self.show_login_modal = true;
            }
            let connected = self.active_session_id.is_some();
            if split_button(
                ui,
                voad_icons::REFRESH,
                "Test Connection",
                connected,
                |ui| {
                    if ui.button("Test Current Connection").clicked() {
                        self.run_tx_op(ctx, "ping");
                        ui.close();
                    }
                    if ui.button("Refresh Schema List").clicked()
                        && let Some(id) = self.active_session_id.clone()
                    {
                        self.load_schemas(ctx, id);
                        ui.close();
                    }
                },
            )
            .clicked()
            {
                self.run_tx_op(ctx, "ping");
            }
            if split_button(
                ui,
                voad_icons::MAIN_DISCONNECT,
                "End Connection",
                connected,
                |ui| {
                    let picked = self.active_sessions.iter().find_map(|session| {
                        ui.button(format!("{}@{}", session.user, session.database))
                            .clicked()
                            .then(|| session.session_id.clone())
                    });
                    if let Some(id) = picked {
                        self.end_toolbar_connection(ctx, id);
                        ui.close();
                    }
                },
            )
            .clicked()
                && let Some(id) = self.active_session_id.clone()
            {
                self.end_toolbar_connection(ctx, id);
            }
            theme::toolbar_separator(ui);
            for (icon, title, view) in [
                (
                    voad_icons::SESSION_BROWSER,
                    "Session Browser",
                    ActiveView::SessionBrowser,
                ),
                (
                    voad_icons::DB_BROWSER,
                    "Database Browser",
                    ActiveView::DatabaseBrowser,
                ),
                (
                    voad_icons::QUERY_BUILDER,
                    "Query Builder",
                    ActiveView::QueryBuilder,
                ),
                (
                    voad_icons::OBJECT_SEARCH,
                    "Object Search",
                    ActiveView::ObjectSearch,
                ),
            ] {
                if icon_btn(ui, icon, title).clicked() {
                    self.switch_view(ctx, view);
                }
            }
            theme::toolbar_separator(ui);
            for (icon, title, command) in [
                (voad_icons::COMMIT, "Commit", "commit"),
                (voad_icons::ROLLBACK, "Rollback", "rollback"),
            ] {
                if toolbar_button(ui, icon, title, connected).clicked() {
                    self.run_tx_op(ctx, command);
                }
            }
            theme::toolbar_separator(ui);
            self.render_workspace_toolbar(ctx, ui);
            if split_button(ui, voad_icons::OPTIONS, "Options and Tools", true, |ui| {
                for (icon, title, view) in [
                    (voad_icons::OPTIONS, "Options", ActiveView::Options),
                    (
                        voad_icons::TABLESPACES,
                        "Tablespaces",
                        ActiveView::Tablespaces,
                    ),
                    (
                        voad_icons::HEALTH_CHECK,
                        "Database Health Check",
                        ActiveView::HealthCheck,
                    ),
                    (voad_icons::ER_DIAGRAM, "ER Diagram", ActiveView::ErDiagram),
                    (
                        voad_icons::CREATE_OBJ,
                        "Create Object",
                        ActiveView::CreateObject,
                    ),
                    (
                        voad_icons::COMPARE,
                        "Compare Schemas and Data",
                        ActiveView::Compare,
                    ),
                    (
                        voad_icons::IMPORT_GEN,
                        "Import and Export",
                        ActiveView::ImportExport,
                    ),
                    (voad_icons::DIAGNOSE, "Diagnose", ActiveView::Diagnose),
                    (
                        voad_icons::TEAM_CODING,
                        "Team Coding",
                        ActiveView::TeamCoding,
                    ),
                    (voad_icons::UTPLSQL, "utPLSQL", ActiveView::UnitTesting),
                    (
                        voad_icons::AUTOMATION,
                        "Automation Designer",
                        ActiveView::Automation,
                    ),
                ] {
                    if voad_icons::icon_text_btn(ui, icon, title, false).clicked() {
                        self.switch_view(ctx, view);
                        ui.close();
                    }
                }
            })
            .clicked()
            {
                self.switch_view(ctx, ActiveView::Options);
            }
        });
    }

    fn render_workspace_toolbar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let title = self
            .workspace
            .toolbar_layout
            .as_ref()
            .map_or("<No Workspace selected>", |(_, name)| name);
        egui::ComboBox::from_id_salt("toolbar_workspaces")
            .width(153.)
            .selected_text(title)
            .show_ui(ui, |ui| match self.store.list_workspaces() {
                Ok(layouts) => {
                    if layouts.is_empty() {
                        ui.label("No saved workspaces");
                    }
                    for layout in layouts {
                        if ui.button(&layout.name).clicked() {
                            self.workspace.status_text =
                                self.restore_toolbar_workspace(ctx, layout).map_or_else(
                                    |error| error.to_string(),
                                    |()| "Workspace opened.".into(),
                                );
                            ui.close();
                        }
                    }
                }
                Err(error) => {
                    ui.label(error.to_string());
                }
            });
        if split_button(
            ui,
            voad_icons::WORKSPACE_SAVE,
            "Save Workspace",
            !self.workspace.windows.is_empty(),
            |ui| {
                if ui.button("Save New Workspace…").clicked() {
                    self.workspace.toolbar_layout_dialog = true;
                    ui.close();
                }
            },
        )
        .clicked()
        {
            if let Some((id, name)) = self.workspace.toolbar_layout.clone() {
                self.workspace.status_text = self
                    .save_toolbar_workspace(id, name)
                    .map_or_else(|error| error.to_string(), |()| "Workspace saved.".into());
            } else {
                self.workspace.toolbar_layout_dialog = true;
            }
        }
    }

    pub(super) fn render_workspace_save_dialog(&mut self, ctx: &egui::Context) {
        if !self.workspace.toolbar_layout_dialog {
            return;
        }
        let mut close = false;
        let response = crate::native_ui::design::modal(ctx, egui::Id::unique("save-workspace"), |ui| {
            ui.heading("Save Workspace");
            ui.label("Name:");
            ui.add(
                theme::text_field(&mut self.workspace.toolbar_layout_name)
                    .desired_width(240.),
            );
            let name = self.workspace.toolbar_layout_name.trim().to_owned();
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(!name.is_empty(), theme::primary_button(ui,"Save"))
                    .clicked()
                {
                    self.workspace.status_text =
                        match self.save_toolbar_workspace(String::new(), name) {
                            Ok(()) => {
                                close = true;
                                "Workspace saved.".into()
                            }
                            Err(error) => error.to_string(),
                        };
                }
                if ui.button("Cancel").clicked() {
                    close = true;
                }
            });
        });
        self.workspace.toolbar_layout_dialog = !close && !response.should_close();
    }

    pub(super) fn save_toolbar_workspace(&mut self, id: String, name: String) -> anyhow::Result<()> {
        let workspace = &self.workspace;
        let windows = workspace
            .windows
            .iter()
            .filter_map(|&window| {
                let entry = match window {
                    WindowId::Editor(id) => {
                        let tab = workspace.editor_tabs.iter().find(|tab| tab.id == id)?;
                        SavedWindow::Editor {
                            title: tab.title.clone(),
                            sql: tab.sql.clone(),
                            saved_sql: tab.tools.saved_sql.clone(),
                            kind: tab.kind,
                            file: tab.tools.file_path.clone(),
                            desktop: SavedEditorDesktop {
                                pane: tab.tools.results_pane,
                                dock: tab.tools.results_dock,
                                panel_docks: tab.tools.panel_docks.clone(),
                                pinned: tab.tools.pin_results,
                                split: tab.tools.split_editor,
                                navigator: tab.tools.navigator_open,
                                bottom_tab: Some(tab.bottom_tab),
                            },
                        }
                    }
                    WindowId::Tool(view) => SavedWindow::Tool(view),
                    WindowId::DatabaseTool(id) => SavedWindow::DatabaseTool(workspace.database_tools.saved(id)?),
                };
                Some(serde_json::to_value(WorkspaceWindow {
                    session_layout:matches!(entry,SavedWindow::Tool(ActiveView::SessionBrowser)).then(||workspace.session_browser.save_layout()),
                    window: entry,
                    active: workspace.active_window == Some(window),
                }))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let item = self.store.save_workspace(crate::models::WorkspaceLayout {
            id,
            name,
            windows,
            updated_at: String::new(),
        })?;
        self.workspace.toolbar_layout = Some((item.id, item.name));
        self.workspace.toolbar_layout_name.clear();
        Ok(())
    }

    pub(super) fn restore_toolbar_workspace(
        &mut self,
        ctx: &egui::Context,
        layout: crate::models::WorkspaceLayout,
    ) -> anyhow::Result<()> {
        anyhow::ensure!(
            !self.workspace.busy && !self.workspace.database_tools.running()
                && self
                    .workspace
                    .editor_tabs
                    .iter()
                    .all(|tab| !self.workspace.query_viewer.is_running(tab.id)),
            "Wait for current database work before switching workspaces."
        );
        anyhow::ensure!(
            self.workspace
                .editor_tabs
                .iter()
                .all(|tab| tab.sql == tab.tools.saved_sql),
            "Save the modified editor tabs before switching workspaces."
        );
        let windows = layout
            .windows
            .into_iter()
            .map(serde_json::from_value::<WorkspaceWindow>)
            .collect::<Result<Vec<_>, _>>()?;
        anyhow::ensure!(
            !windows.is_empty(),
            "The selected workspace contains no windows."
        );
        for entry in &windows {
            anyhow::ensure!(!matches!(entry.window, SavedWindow::Tool(ActiveView::DatabaseTool)), "A database tool workspace entry requires a tool ID");
            if let SavedWindow::DatabaseTool(saved) = &entry.window {
                saved.validate()?;
            }
        }
        self.workspace.database_tools = Default::default();
        self.workspace.windows.clear();
        self.workspace.inactive_status.clear();
        self.workspace.session_browser.cancel_read();
        self.workspace.editor_tabs.clear();
        self.workspace.active_editor_idx = 0;
        self.workspace.active_window = None;
        self.workspace.pending_editor_saves.clear();
        let mut active = None;
        for entry in windows {
            let window = match entry.window {
                SavedWindow::Editor {
                    title,
                    sql,
                    saved_sql,
                    kind,
                    file,
                    desktop,
                } => {
                    self.workspace.open_editor("Editor", sql);
                    let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
                    tab.title = title;
                    tab.kind = kind;
                    tab.tools.file_path = file;
                    tab.tools.results_pane = desktop.pane;
                    tab.tools.results_dock = desktop.dock;
                    tab.tools.panel_docks=desktop.panel_docks;
                    tab.tools.pin_results = desktop.pinned;
                    tab.tools.split_editor = desktop.split;
                    tab.tools.navigator_open = desktop.navigator;
                    if let Some(bottom_tab) = desktop.bottom_tab { tab.bottom_tab = bottom_tab; }
                    tab.tools.saved_sql = saved_sql;
                    WindowId::Editor(tab.id)
                }
                SavedWindow::Tool(view) => {
                    if view==ActiveView::SessionBrowser && let Some(layout)=entry.session_layout{
                        self.workspace.session_browser.restore_layout(layout);
                    }
                    let migrated = match view {
                        ActiveView::Diagnose=>Some("TraceOptimization1"),
                        ActiveView::CreateObject=>Some("mTable"),
                        ActiveView::Compare=>Some("bbCompareMultipleSchemas"),
                        ActiveView::ImportExport=>Some("bbExportDDL"),
                        _=>None,
                    };
                    if let Some(id) = migrated {
                        self.open_database_tool(id);
                        WindowId::DatabaseTool(id)
                    } else {
                        self.workspace.open_tool(view);
                        WindowId::Tool(view)
                    }
                }
                SavedWindow::DatabaseTool(saved) => self.restore_database_tool(saved)?,
            };
            if entry.active {
                active = Some(window);
            }
        }
        if self.workspace.editor_tabs.is_empty() {
            self.workspace.open_editor("Editor", String::new());
        }
        if let Some(window) = active {
            self.workspace.activate(window);
        }
        if let Some(view) = self.workspace.view()
            && view != ActiveView::Editor
        {
            self.switch_view(ctx, view);
        }
        self.workspace.toolbar_layout = Some((layout.id, layout.name));
        Ok(())
    }

    pub(super) fn end_toolbar_connection(&mut self, ctx: &egui::Context, id: String) {
        // Interrupt workers before waiting for the backend to release its connection.
        let workspace = if self.active_session_id.as_ref() == Some(&id) {
            Some(&mut self.workspace)
        } else {
            self.inactive_workspaces.get_mut(&id)
        };
        if let Some(workspace) = workspace {
            workspace.query_viewer.cancel_all();
            workspace.session_browser.cancel_read();
        }
        let (sessions, tx, ctx) = (self.sessions.clone(), self.tx.clone(), ctx.clone());
        self.rt.spawn(async move {
            let _ = sessions.disconnect(&id).await;
            let _ = tx.send(AsyncMsg::Disconnected(id));
            ctx.request_repaint();
        });
    }
}
