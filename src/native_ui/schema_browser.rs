use super::*;

#[derive(Default)]
pub(super) struct Inspection {
    request: usize,
    label: Option<&'static str>,
    sql: String,
    running: bool,
    result: Option<Result<QueryResult, String>>,
}

impl Inspection {
    pub(super) fn label_is_absent(&self) -> bool { self.label.is_none() }

    pub(super) fn clear(&mut self) {
        self.request += 1;
        self.label = None;
        self.sql.clear();
        self.running = false;
        self.result = None;
    }

    fn start(&mut self, label: &'static str, sql: String) -> usize {
        self.clear();
        self.label = Some(label);
        self.sql = sql;
        self.running = true;
        self.request
    }

    pub(super) fn receive(&mut self, request: usize, result: Result<QueryResult, String>) {
        if self.request == request && self.label.is_some() {
            self.running = false;
            self.result = Some(result);
        }
    }
}

enum BrowserAction {
    Describe,
    Ddl,
    Favorites,
    CompareData,
    TestPackage,
    Editor(String),
    Inspect(&'static str, String),
    Confirm(String, String),
}

fn schema_object_menu(response: &egui::Response, object: (&str, &str, &str), writable: bool) -> Option<BrowserAction> {
    let (owner, kind, name) = object;
    let mut action = None;
    response.context_menu(|ui| {
        let qualified = qualified_name(owner, name);
        if ui.button("Describe").clicked() { action = Some(BrowserAction::Describe); }
        if ui.button("Open DDL in Editor").clicked() { action = Some(BrowserAction::Ddl); }
        if ui.button("Copy Qualified Name").clicked() { ui.ctx().copy_text(qualified.clone()); ui.close(); }
        if ui.button("Add to Favorite Folder").clicked() { action = Some(BrowserAction::Favorites); }
        if matches!(kind, "TABLE" | "VIEW" | "MATERIALIZED VIEW")
            && ui.button("Compare Data…").clicked()
        { action = Some(BrowserAction::CompareData); }
        if kind == "PACKAGE" && ui.button("Run Unit Tests…").clicked() {
            action = Some(BrowserAction::TestPackage);
        }
        if matches!(kind, "TABLE" | "VIEW" | "MATERIALIZED VIEW" | "SYNONYM") {
            if ui.button("Select rows in Editor").clicked() {
                action = Some(BrowserAction::Editor(format!("SELECT * FROM {qualified};")));
            }
            if ui.button("Count rows in Editor").clicked() {
                action = Some(BrowserAction::Editor(format!("SELECT COUNT(*) FROM {qualified};")));
            }
        }
        ui.menu_button("Inspect", |ui| {
            for command in super::schema_actions::object_actions(owner, kind, name) {
                if let super::schema_actions::Action::Query(label, sql) = command
                    && ui.button(label).clicked()
                {
                    action = Some(BrowserAction::Inspect(label, sql));
                    ui.close();
                }
            }
        });
        for command in super::schema_actions::object_actions(owner, kind, name) {
            if let super::schema_actions::Action::Execute(label, sql) = command
                && ui.add_enabled(writable, egui::Button::new(label)).clicked()
            {
                action = Some(BrowserAction::Confirm(sql, qualified.clone()));
            }
        }
        let compilation = match kind {
            "PACKAGE BODY" => Some(format!("ALTER PACKAGE {qualified} COMPILE BODY")),
            "TYPE BODY" => Some(format!("ALTER TYPE {qualified} COMPILE BODY")),
            "PACKAGE" | "TYPE" | "TRIGGER" | "PROCEDURE" | "FUNCTION" | "VIEW" => Some(format!("ALTER {kind} {qualified} COMPILE")),
            _ => None,
        };
        if let Some(sql) = compilation && ui.add_enabled(writable, egui::Button::new("Compile")).clicked() {
            action = Some(BrowserAction::Confirm(sql, qualified.clone()));
        }
        if kind == "TABLE" && ui.add_enabled(writable, theme::destructive_button(ui, "Truncate")).clicked() {
            action = Some(BrowserAction::Confirm(format!("TRUNCATE TABLE {qualified}"), qualified.clone()));
        }
        if let Some(ddl) = drop_object_ddl(kind, &qualified)
            && ui.add_enabled(writable, theme::destructive_button(ui, "Drop")).clicked()
        {
            action = Some(BrowserAction::Confirm(ddl, qualified));
        }
        if action.is_some() { ui.close(); }
    });
    action
}

impl VoadApp {
    pub(super) fn render_schema_browser(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let writable = self.active_session().is_some_and(|session| !session.read_only);
        ui.horizontal_wrapped(|ui| {
            ui.label("Schema:");
            let mut sc = self.workspace.sb_schema.clone();
            egui::ComboBox::from_id_salt("sb_schema_cb")
                .selected_text(&sc)
                .show_ui(ui, |ui| {
                    for s in &self.workspace.schemas {
                        ui.selectable_value(&mut sc, s.clone(), s);
                    }
                });
            if sc != self.workspace.sb_schema {
                self.workspace.sb_schema = sc;
                self.workspace.clear_schema_selection();
                self.workspace.sb_objects.clear();
                self.refresh_schema_objects(ctx);
            }

            ui.label("Object Type (55):");
            let mut ot = self.workspace.sb_object_type.clone();
            egui::ComboBox::from_id_salt("sb_type_cb")
                .selected_text(&ot)
                .show_ui(ui, |ui| {
                    for t in ALL_55_OBJECT_TYPES {
                        ui.selectable_value(&mut ot, (*t).to_string(), *t);
                    }
                });
            if ot != self.workspace.sb_object_type {
                self.workspace.sb_object_type = ot;
                self.workspace.clear_schema_selection();
                self.workspace.sb_objects.clear();
                self.refresh_schema_objects(ctx);
            }

            if ui
                .add(
                    theme::text_field(&mut self.workspace.sb_filter)
                        .desired_width(150.0)
                        .hint_text("Quick Filter"),
                )
                .changed()
            {
                self.refresh_schema_objects(ctx);
            }
            if ui
                .checkbox(&mut self.workspace.sb_favorites_only, "Favorites")
                .changed()
                && !self.workspace.sb_favorites_only
            {
                self.workspace.sb_objects.clear();
                self.refresh_schema_objects(ctx);
            }
            if toad_icons::icon_text_btn(ui, toad_icons::REFRESH, "Refresh", false).clicked() {
                self.refresh_schema_objects(ctx);
            }
            if ui
                .add_enabled(
                    !self
                        .active_session()
                        .is_some_and(|session| session.read_only),
                    egui::Button::new("Compile Invalid"),
                )
                .clicked()
            {
                if let Some(sid) = self.active_session_id.clone() {
                    let schema = self.workspace.sb_schema.clone();
                    let sessions = self.sessions.clone();
                    let tx = self.tx.clone();
                    let ctx = ctx.clone();
                    self.workspace.busy = true;
                    self.rt.spawn(async move {
                        let res = match sessions.get(&sid).await {
                            Ok(live) => live
                                .backend
                                .compile_invalid_objects(&schema)
                                .await
                                .map_err(|e| e.to_string()),
                            Err(e) => Err(e.to_string()),
                        };
                        let _ = tx.send(AsyncMsg::Workspace(
                            sid,
                            WorkspaceMsg::CompileInvalidDone(res),
                        ));
                        ctx.request_repaint();
                    });
                }
            }
        });
        ui.separator();

        let sidebar = egui::Frame::side_top_panel(ui.style()).fill(theme::ThemeTokens::of(ui).bg_sidebar);
        egui::Panel::left("sb_lhs").frame(sidebar)
            .resizable(true)
            .default_size((ui.available_width() * 0.23).min(250.))
            .size_range(120.0..=(ui.available_width() * 0.42).max(120.))
            .show(ui, |ui| {
                ui.heading(format!(
                    "{} ({})",
                    self.workspace.sb_object_type,
                    self.workspace.sb_objects.len()
                ));
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let mut clicked = None;
                    let mut action = None;
                    let mut item = |ui: &mut egui::Ui, owner: &str, kind: &str, name: &str, label: &str| {
                        let selected = self.workspace.sb_selected_name.as_deref() == Some(name)
                            && self.workspace.sb_schema == owner && self.workspace.sb_object_type == kind;
                        let response = ui.add(egui::Button::selectable(selected, label).truncate()).on_hover_text(label);
                        let object_action = schema_object_menu(&response, (owner, kind, name), writable);
                        if response.clicked() || object_action.is_some() {
                            clicked = Some((owner.to_owned(), kind.to_owned(), name.to_owned()));
                            action = object_action;
                        }
                    };
                    if self.workspace.sb_favorites_only {
                        let filter = self.workspace.sb_filter.to_lowercase();
                        let mut folders = std::collections::BTreeMap::<&str, Vec<_>>::new();
                        for favorite in &self.favorites {
                            let folder = favorite["folder"].as_str().unwrap_or("Favorites");
                            let owner = favorite["schema"].as_str().unwrap_or_default();
                            let kind = favorite["object_type"].as_str().unwrap_or_default();
                            let name = favorite["object_name"].as_str().unwrap_or_default();
                            let label = format!("{owner}.{name} ({kind})");
                            if label.to_lowercase().contains(&filter) || folder.to_lowercase().contains(&filter) {
                                folders.entry(folder).or_default().push((owner, kind, name, label));
                            }
                        }
                        for (folder, entries) in folders {
                            egui::CollapsingHeader::new(folder).default_open(true).show(ui, |ui| {
                                for (owner, kind, name, label) in entries { item(ui, owner, kind, name, &label); }
                            });
                        }
                    } else {
                        for object in &self.workspace.sb_objects {
                            let label = if object.status.eq_ignore_ascii_case("INVALID") {
                                format!("{} [INVALID]", object.name)
                            } else { object.name.clone() };
                            item(ui, &object.owner, &object.object_type, &object.name, &label);
                        }
                    }
                    if let Some((owner, kind, name)) = clicked {
                        self.workspace.sb_schema.clone_from(&owner);
                        self.workspace.sb_object_type.clone_from(&kind);
                        if matches!(&action, Some(BrowserAction::Inspect(..))) {
                            self.workspace.clear_schema_selection();
                            self.workspace.sb_selected_name = Some(name.clone());
                        } else {
                            self.load_object_detail(ctx, name.clone());
                        }
                        match action {
                            Some(BrowserAction::Describe) => {
                                self.workspace.sb_describe_tab = String::new();
                                self.workspace.sb_describe = true;
                            }
                            Some(BrowserAction::Ddl) => self.workspace.sb_show_ddl = true,
                            Some(BrowserAction::Favorites) => {
                                let folder = self.workspace.sb_favorite_folder.trim();
                                if folder.is_empty() {
                                    self.workspace.status_text = "Enter a favorite folder name in the object details.".into();
                                } else if self.favorites.iter().any(|item| item["folder"] == folder
                                    && item["schema"] == owner && item["object_type"] == kind && item["object_name"] == name)
                                {
                                    self.workspace.status_text = format!("Already in {folder}.");
                                } else {
                                    match self.store.add_favorite(folder, &owner, &kind, &name)
                                        .and_then(|_| self.store.list_favorites())
                                    {
                                        Ok(favorites) => {
                                            self.favorites = favorites;
                                            self.workspace.status_text = format!("Added to {folder}.");
                                        }
                                        Err(error) => self.workspace.status_text = format!("Add favorite: {error:#}"),
                                    }
                                }
                            }
                            Some(BrowserAction::CompareData) => {
                                self.open_database_tool_for_object("mDataCompare", owner, name);
                            }
                            Some(BrowserAction::TestPackage) => {
                                self.workspace.testing.set_suite(format!("{owner}.{name}"));
                                self.switch_view(ctx, ActiveView::UnitTesting);
                            }
                            Some(BrowserAction::Editor(sql)) => self.workspace.open_editor("Editor", sql),
                            Some(BrowserAction::Inspect(label, sql)) => self.inspect_schema_object(ctx, label, sql),
                            Some(BrowserAction::Confirm(sql, title)) => self.workspace.sb_confirmation = Some((sql, title)),
                            None => {}
                        }
                    }
                });
            });

        egui::CentralPanel::default().frame(theme::content_frame(ui)).show(ui, |ui| {
            if let Some(detail) = self.workspace.sb_detail.clone() {
                let qualified = qualified_name(&detail.owner, &detail.name);
                let readonly = self
                    .active_session()
                    .is_some_and(|session| session.read_only);
                let is_table = detail.object_type == "TABLE";
                let selectable = matches!(
                    detail.object_type.as_str(),
                    "TABLE" | "VIEW" | "MATERIALIZED VIEW" | "SYNONYM"
                );
                let script = detail
                    .tabs
                    .iter()
                    .find(|tab| tab.tab_id == "script")
                    .and_then(|tab| tab.text.as_ref())
                    .filter(|sql| !sql.trim_start().starts_with("--"));
                let favorite = self
                    .favorites
                    .iter()
                    .find(|item| {
                        item["schema"] == detail.owner
                            && item["object_type"] == detail.object_type
                            && item["object_name"] == detail.name
                    })
                    .and_then(|item| item["id"].as_str())
                    .map(str::to_owned);
                ui.horizontal_wrapped(|ui| {
                    ui.label("Favorite folder");
                    ui.add(theme::text_field(&mut self.workspace.sb_favorite_folder)
                        .hint_text("Folder name").desired_width(140.));
                    if let Some(id) = &favorite
                        && ui.add_enabled(!self.workspace.sb_favorite_folder.trim().is_empty(), egui::Button::new("Move favorite")).clicked()
                    {
                        let result = self.store.move_favorite(id, self.workspace.sb_favorite_folder.trim())
                            .and_then(|()| self.store.list_favorites());
                        match result {
                            Ok(items) => self.favorites = items,
                            Err(error) => self.workspace.status_text = format!("Move favorite: {error}"),
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.strong(format!(
                        "{}.{} ({})",
                        detail.owner, detail.name, detail.object_type
                    ));
                    if ui
                        .add_enabled(favorite.is_some() || !self.workspace.sb_favorite_folder.trim().is_empty(),
                            egui::Button::new(if favorite.is_some() { "Remove Favorite" } else { "Add Favorite" }))
                        .clicked()
                    {
                        let result = if let Some(id) = &favorite {
                            self.store.delete_favorite(id)
                        } else {
                            self.store
                                .add_favorite(
                                    self.workspace.sb_favorite_folder.trim(),
                                    &detail.owner,
                                    &detail.object_type,
                                    &detail.name,
                                )
                                .map(|_| ())
                        };
                        match result.and_then(|()| self.store.list_favorites()) {
                            Ok(items) => self.favorites = items,
                            Err(error) => {
                                self.workspace.status_text = format!("Favorites error: {error}")
                            }
                        }
                    }
                    if ui
                        .add_enabled(selectable, egui::Button::new("Select * in Editor"))
                        .clicked()
                    {
                        self.workspace
                            .open_editor("Editor", format!("SELECT * FROM {qualified};"));
                    }
                    if ui
                        .add_enabled(script.is_some(), egui::Button::new("Send Script to Editor"))
                        .clicked()
                        && let Some(sql) = script
                    {
                        self.workspace.open_editor("Editor", sql.clone());
                    }
                    if ui.button("Describe").clicked() {
                        self.workspace.sb_describe_tab = detail.active_tab.clone();
                        self.workspace.sb_describe = true;
                    }
                    if let Some(drop) = drop_object_ddl(&detail.object_type, &qualified)
                        && ui
                            .add_enabled(!readonly, theme::destructive_button(ui, "Drop"))
                            .clicked()
                    {
                        self.workspace.sb_confirmation = Some((drop, qualified.clone()));
                    }
                    if ui
                        .add_enabled(is_table && !readonly, theme::destructive_button(ui, "Truncate"))
                        .clicked()
                    {
                        self.workspace.sb_confirmation =
                            Some((format!("TRUNCATE TABLE {qualified}"), qualified.clone()));
                    }
                });
                if let Some((sql, title)) = self.workspace.sb_confirmation.clone() {
                    let mut open = true;
                    egui::Window::new(format!("Confirm {title}"))
                        .id(ui.scope_id().with("ddl"))
                        .open(&mut open)
                        .show(ctx, |ui| {
                            ui.code(&sql);
                            if ui.button("Confirm").clicked() {
                                self.workspace.sb_confirmation = None;
                                self.run_schema_change(ctx, &detail, Some(sql.clone()), None);
                            }
                            if ui.button("Cancel").clicked() {
                                self.workspace.sb_confirmation = None;
                            }
                        });
                    if !open {
                        self.workspace.sb_confirmation = None;
                    }
                }
                egui::ScrollArea::horizontal().id_salt("schema-detail-tabs").show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.;
                        for tab in &detail.tabs {
                            let selected = self.workspace.sb_active_tab == tab.tab_id;
                            if theme::modern_tab(ui, None, &tab.label, selected, None).0.clicked() {
                                self.workspace.sb_active_tab.clone_from(&tab.tab_id);
                            }
                        }
                        if let Some(label) = self.workspace.sb_inspection.label
                            && theme::modern_tab(ui, None, label, self.workspace.sb_active_tab == "inspection", None).0.clicked()
                        {
                            self.workspace.sb_active_tab = "inspection".into();
                        }
                    });
                });
                ui.separator();
                if self.workspace.sb_active_tab == "inspection" {
                    self.render_schema_inspection(ctx, ui);
                } else if self.workspace.sb_active_tab == "data" {
                    self.render_schema_data(ctx, ui, &detail, readonly);
                } else if let Some(tab) = detail
                    .tabs
                    .iter()
                    .find(|tab| tab.tab_id == self.workspace.sb_active_tab)
                {
                    egui::ScrollArea::both().show(ui, |ui| {
                        render_object_detail(ui, tab, &mut self.workspace.grid_sorts)
                    });
                }
                let scope = egui::Id::unique(("schema_window", &self.active_session_id));
                if self.workspace.sb_describe {
                    self.workspace.sb_describe = render_description(
                        ctx,
                        scope.with("describe"),
                        &detail,
                        &mut self.workspace.sb_describe_tab,
                        &mut self.workspace.grid_sorts,
                    );
                }

                render_export_dialog(
                    ctx,
                    scope.with("export"),
                    &mut self.workspace.sb_export_file,
                    &mut self.workspace.status_text,
                );
            } else if !self.workspace.sb_inspection.label_is_absent() {
                self.render_schema_inspection(ctx, ui);
            } else {
                ui.label("Select a schema object to inspect it.");
            }
        });
    }

    fn inspect_schema_object(&mut self, ctx: &egui::Context, label: &'static str, sql: String) {
        let Some(sid) = self.active_session_id.clone() else { return; };
        let request = self.workspace.sb_inspection.start(label, sql.clone());
        self.workspace.sb_active_tab = "inspection".into();
        let (sessions, tx, ctx) = (self.sessions.clone(), self.tx.clone(), ctx.clone());
        self.rt.spawn(async move {
            let result = match sessions.get(&sid).await {
                Ok(live) => live.backend.execute_statement(&sql, 500).await.map_err(|e| format!("{e:#}")),
                Err(error) => Err(format!("{error:#}")),
            };
            let _ = tx.send(AsyncMsg::Workspace(sid, WorkspaceMsg::SchemaInspectionLoaded(request, result)));
            ctx.request_repaint();
        });
    }

    fn render_schema_inspection(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let inspection = &self.workspace.sb_inspection;
        let Some(label) = inspection.label else { return; };
        let running = inspection.running;
        let sql = inspection.sql.clone();
        let mut refresh = false;
        let mut close = false;
        ui.strong(format!("{}.{} — {label}", self.workspace.sb_schema,
            self.workspace.sb_selected_name.as_deref().unwrap_or_default()));
        ui.horizontal(|ui| {
            refresh = ui.add_enabled(!running, egui::Button::new("Refresh")).clicked();
            close = ui.button("Close inspection").clicked();
            if running { ui.spinner(); theme::status_label(ui, "Reading object metadata…"); }
        });
        if let Some(result) = &inspection.result {
            match result {
                Ok(grid) => {
                    theme::status_label(ui, &format!("{} row(s) · {} ms · maximum 500 rows", grid.rows.len(), grid.elapsed_ms));
                    for warning in &grid.warnings { ui.label(warning); }
                    let columns = grid.columns.iter().map(|column| column.name.clone()).collect::<Vec<_>>();
                    render_toad_grid(ui, "schema-inspection", &columns, &grid.rows, &mut self.workspace.grid_sorts, None);
                }
                Err(error) => { theme::error_banner(ui, format!("{label} — {}.{}: {error}", self.workspace.sb_schema,
                    self.workspace.sb_selected_name.as_deref().unwrap_or_default())); }
            }
        }
        if close {
            self.workspace.sb_inspection.clear();
            self.workspace.sb_active_tab = self.workspace.sb_detail.as_ref().map(|detail| detail.active_tab.clone()).unwrap_or_default();
        } else if refresh {
            self.inspect_schema_object(ctx, label, sql);
        }
    }

    pub(super) fn load_schema_data(&mut self, ctx: &egui::Context) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        let Some(object) = self.workspace.sb_detail.as_ref() else {
            return;
        };
        let owner = object.owner.clone();
        let name = object.name.clone();
        let table = object.object_type == "TABLE";
        let filter = self.workspace.sb_where.trim();
        let mut sql = format!("SELECT * FROM {}", qualified_name(&owner, &name));
        if !filter.is_empty() {
            sql.push_str(&format!(" WHERE ({filter})"));
        }
        let max_rows = self.options.fetch_limit.max(100);
        sql.push_str(&format!(" FETCH FIRST {max_rows} ROWS ONLY"));
        self.workspace.sb_data_request += 1;
        self.workspace.sb_data_started = true;
        let request = self.workspace.sb_data_request;
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.workspace.busy = true;
        self.rt.spawn(async move {
            let result = async {
                let live = sessions.get(&sid).await?;
                let query = live.backend.execute_statement(&sql, max_rows).await?;
                let keys = if table {
                    live.backend.primary_key_columns(&owner, &name).await?
                } else {
                    vec![]
                };
                Ok::<_, anyhow::Error>((query, keys))
            }
            .await
            .map_err(|error| error.to_string());
            let _ = tx.send(AsyncMsg::Workspace(
                sid,
                WorkspaceMsg::TableDataLoaded(request, result),
            ));
            ctx.request_repaint();
        });
    }

    fn render_schema_data(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        object: &ObjectDetailResponse,
        readonly: bool,
    ) {
        let mut refresh = false;
        let mut edit = None;
        ui.horizontal_wrapped(|ui| {
            ui.label("WHERE");
            let filter = ui.text_edit_singleline(&mut self.workspace.sb_where);
            refresh = ui.button("Refresh").clicked()
                || (filter.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)));
            let has_keys = self
                .workspace
                .sb_table_data
                .as_ref()
                .is_some_and(|(_, keys)| !keys.is_empty());
            let writable = !readonly
                && object.object_type == "TABLE"
                && self.workspace.sb_table_data.is_some();
            for (label, action) in [
                ("Insert Row", "insert"),
                ("Update Row", "update"),
                ("Delete Row", "delete"),
            ] {
                let available = writable
                    && (action == "insert" || (has_keys && self.workspace.sb_row.is_some()));
                if ui
                    .add_enabled(available, egui::Button::new(label))
                    .clicked()
                {
                    edit = Some(action);
                }
            }
        });
        if refresh || !self.workspace.sb_data_started {
            self.load_schema_data(ctx);
        }
        if let Some((query, keys)) = self.workspace.sb_table_data.as_ref() {
            let columns: Vec<_> = query
                .columns
                .iter()
                .map(|column| column.name.clone())
                .collect();
            let mut target = format!("{}.{}", object.owner, object.name);
            ui.horizontal(|ui| {
                ui.label(format!("{} row(s)", query.rows.len()));
                render_export_buttons(
                    ui,
                    &columns,
                    &query.rows,
                    &mut target,
                    &mut self.workspace.sb_export_file,
                );
            });
            egui::ScrollArea::both().show(ui, |ui| {
                if let Some(row) = render_toad_grid(
                    ui,
                    "schema_data_rows",
                    &columns,
                    &query.rows,
                    &mut self.workspace.grid_sorts,
                    self.workspace.sb_row,
                ) {
                    self.workspace.sb_row = Some(row);
                }
            });
            if let Some(action) = edit {
                let row = self
                    .workspace
                    .sb_row
                    .and_then(|index| query.rows.get(index));
                let fields = query
                    .columns
                    .iter()
                    .enumerate()
                    .map(|(index, column)| {
                        let original = if action == "insert" {
                            None
                        } else {
                            row.and_then(|values| values.get(index)).cloned()
                        };
                        let input = original
                            .as_ref()
                            .filter(|value| !value.is_null())
                            .map(json_cell_to_string)
                            .unwrap_or_default();
                        let null = original.as_ref().is_some_and(|value| value.is_null());
                        let numeric = original.as_ref().is_some_and(|value| value.is_number())
                            || ["NUMBER", "FLOAT", "INTEGER", "REAL", "DOUBLE"]
                                .iter()
                                .any(|kind| column.data_type.to_uppercase().contains(kind));
                        RowField {
                            column: column.name.clone(),
                            original,
                            input,
                            selected: action == "update",
                            null,
                            numeric,
                        }
                    })
                    .collect();
                let keys = row
                    .map(|values| {
                        keys.iter()
                            .filter_map(|key| {
                                Some((key.clone(), column_value(&columns, values, key)?.clone()))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                self.workspace.sb_row_edit = Some(RowEdit {
                    action,
                    keys,
                    fields,
                });
            }
        }
        if let Some(mut draft) = self.workspace.sb_row_edit.take() {
            let mut open = true;
            let mut apply = false;
            egui::Window::new(format!("{} row in {}", draft.action, object.name))
                .id(egui::Id::unique(("schema_edit", &self.active_session_id)))
                .open(&mut open)
                .show(ctx, |ui| {
                    if draft.action == "delete" {
                        ui.label("Delete the selected row?");
                    } else {
                        egui::ScrollArea::vertical()
                            .max_height(420.0)
                            .show(ui, |ui| {
                                for field in &mut draft.fields {
                                    ui.horizontal(|ui| {
                                        ui.checkbox(&mut field.selected, &field.column);
                                        ui.add_enabled_ui(field.selected, |ui| {
                                            ui.checkbox(&mut field.null, "NULL");
                                            ui.add_enabled(
                                                !field.null,
                                                theme::text_field(&mut field.input),
                                            );
                                        });
                                    });
                                }
                            });
                    }
                    apply = ui.button("Apply").clicked();
                });
            if apply {
                match draft.values() {
                    Ok(values) if !values.is_empty() || draft.action == "delete" => {
                        self.run_schema_change(
                            ctx,
                            object,
                            None,
                            Some((draft.action, draft.keys, values)),
                        );
                    }
                    Ok(_) => {
                        self.workspace.status_text = "Supply at least one changed value.".into();
                        self.workspace.sb_row_edit = Some(draft);
                    }
                    Err(error) => {
                        self.workspace.status_text = error.to_string();
                        self.workspace.sb_row_edit = Some(draft);
                    }
                }
            } else if open {
                self.workspace.sb_row_edit = Some(draft);
            }
        }
    }

    fn run_schema_change(
        &mut self,
        ctx: &egui::Context,
        object: &ObjectDetailResponse,
        ddl: Option<String>,
        edit: Option<(&'static str, RowValues, RowValues)>,
    ) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        let owner = object.owner.clone();
        let name = object.name.clone();
        let request = self.workspace.sb_object_request;
        let dropped = ddl.as_ref().is_some_and(|sql| sql.starts_with("DROP "));
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.workspace.busy = true;
        self.rt.spawn(async move {
            let result = async {
                let live = sessions.get(&sid).await?;
                if let Some(sql) = ddl {
                    return Ok(live.backend.execute_statement(&sql, 1).await?.message);
                }
                let (action, keys, values) =
                    edit.ok_or_else(|| anyhow::anyhow!("No row action selected"))?;
                live.backend
                    .edit_table_row(&owner, &name, action, &keys, &values)
                    .await
            }
            .await
            .map_err(|error| error.to_string());
            let _ = tx.send(AsyncMsg::Workspace(
                sid,
                WorkspaceMsg::SchemaChangeDone(request, dropped, result),
            ));
            ctx.request_repaint();
        });
    }
}

#[cfg(test)]
mod inspection_tests {
    use super::*;

    #[test]
    fn inspection_keeps_error_locally_and_rejects_replaced_or_closed_requests() {
        let mut state = Inspection::default();
        let first = state.start("Columns", "SELECT 1 FROM DUAL".into());
        let second = state.start("Constraints", "SELECT 2 FROM DUAL".into());
        state.receive(first, Err("old response".into()));
        assert!(state.running);
        assert!(state.result.is_none());
        state.receive(second, Err("ORA-00942: table or view does not exist".into()));
        assert!(!state.running);
        assert_eq!(state.label, Some("Constraints"));
        assert!(state.result.as_ref().unwrap().as_ref().unwrap_err().contains("ORA-00942"));
        state.clear();
        state.receive(second, Err("late response".into()));
        assert!(state.label_is_absent());
        assert!(state.result.is_none());
    }

    #[test]
    fn changing_object_clears_inspection_without_modifying_worksheet() {
        let mut workspace = ConnectionWorkspace::new("HR");
        workspace.editor_tabs[0].sql = "SELECT 'keep draft' FROM DUAL".into();
        let first = workspace.sb_inspection.start("Columns", "SELECT 1 FROM DUAL".into());
        workspace.clear_schema_selection();
        workspace.sb_inspection.receive(first, Err("late response".into()));
        assert!(workspace.sb_inspection.result.is_none());
        assert_eq!(workspace.editor_tabs.len(), 1);
        assert_eq!(workspace.editor_tabs[0].sql, "SELECT 'keep draft' FROM DUAL");
        workspace.open_tool(ActiveView::SchemaBrowser);
        let request = workspace.sb_inspection.start("Columns", "SELECT 1 FROM DUAL".into());
        workspace.close(WindowId::Tool(ActiveView::SchemaBrowser));
        workspace.sb_inspection.receive(request, Err("closed response".into()));
        assert!(workspace.sb_inspection.result.is_none());
    }

    #[tokio::test]
    #[ignore = "requires the disposable VOAD_MENU Oracle XE fixture"]
    async fn oracle_schema_inspection_routes_result_and_error_without_editor_execution() -> Result<()> {
        let (mut app, ctx) = super::super::tests::make_app();
        let mut request = login::blank_login(false);
        request.method = ConnectMethod::Direct;
        request.host = "127.0.0.1".into();
        request.port = 11521;
        request.service_name = "XEPDB1".into();
        request.user = "SYSTEM".into();
        request.password = std::env::var("VOAD_MENU_ORACLE_PASSWORD")?;
        let info = app.sessions.connect(request).await?;
        app.active_sessions.push(info.clone());
        app.select_connection(Some(info.session_id.clone()), "SYSTEM");
        app.workspace.sb_selected_name = Some("AQ$_QUEUES".into());
        let original = app.workspace.editor_tabs[0].sql.clone();
        let sql = super::super::schema_actions::object_actions("SYSTEM", "TABLE", "AQ$_QUEUES")
            .into_iter().find_map(|action| match action {
                super::super::schema_actions::Action::Query("Columns", sql) => Some(sql), _ => None,
            }).unwrap();
        app.inspect_schema_object(&ctx, "Columns", sql);
        app.select_connection(Some("other-workspace".into()), "HR");
        tokio::time::timeout(Duration::from_secs(15), async {
            loop {
                app.poll_async(&ctx);
                if !app.inactive_workspaces[&info.session_id].sb_inspection.running { break; }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        }).await?;
        assert!(app.workspace.sb_inspection.result.is_none());
        app.select_connection(Some(info.session_id.clone()), "SYSTEM");
        let grid = app.workspace.sb_inspection.result.as_ref().unwrap().as_ref().map_err(|e| anyhow::anyhow!("{e}"))?;
        let column = grid.columns.iter().position(|column| column.name == "COLUMN_NAME").unwrap();
        assert!(grid.rows.iter().any(|row| row[column].as_str() == Some("NAME")));
        app.inspect_schema_object(&ctx, "Catalog properties", "SELECT * FROM VOAD_ABSENT_CATALOG_FIXTURE".into());
        tokio::time::timeout(Duration::from_secs(15), async {
            while app.workspace.sb_inspection.running {
                app.poll_async(&ctx);
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        }).await?;
        assert!(app.workspace.sb_inspection.result.as_ref().unwrap().as_ref().unwrap_err().contains("ORA-00942"));
        assert_eq!(app.workspace.editor_tabs.len(), 1);
        assert_eq!(app.workspace.editor_tabs[0].sql, original);
        assert!(app.workspace.editor_tabs[0].last_query.is_none());
        app.sessions.get(&info.session_id).await?.backend.execute_statement("SELECT 1 FROM DUAL", 1).await?;
        app.sessions.disconnect(&info.session_id).await?;
        Ok(())
    }
}
