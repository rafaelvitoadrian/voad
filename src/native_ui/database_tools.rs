use super::*;
use crate::db::database_tools::{self as tools, FieldKind, Output, Plan, Values};
use std::collections::BTreeMap;
mod parameters;

#[derive(Default)]
pub(super) struct State {
    forms: BTreeMap<String, Form>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct SavedTool {
    pub id: String,
    values: Values,
    operation: String,
}

impl SavedTool {
    pub(super) fn validate(&self) -> Result<()> {
        anyhow::ensure!(
            database_menu::entry(&self.id).is_some(),
            "Unknown database tool"
        );
        let definition =
            tools::definition(&self.id).ok_or_else(|| anyhow::anyhow!("Unknown database tool"))?;
        anyhow::ensure!(
            definition.operations.contains(&self.operation.as_str()),
            "Unknown tool operation"
        );
        Ok(())
    }
}

struct Form {
    values: Values,
    operation: String,
    pending: Option<Plan>,
    request: u64,
    running: bool,
    cancel: Option<tokio::sync::watch::Sender<bool>>,
    result: Option<Result<Output, String>>,
    save_path: String,
    save_status: Option<String>,
    refresh: bool,
    grid: usize,
    selected_row: Option<usize>,
    history: BTreeMap<String, QueryResult>,
    collapse_parameters: bool,
    parameters: parameters::State,
}

impl Form {
    fn new(definition: &tools::Definition, schema: &str) -> Self {
        Self {
            values: definition.defaults(schema),
            operation: definition.operations[0].into(),
            pending: None,
            request: 0,
            running: false,
            cancel: None,
            result: None,
            save_path: String::new(),
            save_status: None,
            refresh: tools::is_diagnostic(definition.id) || parameters::is_tool(definition.id),
            grid: 0,
            selected_row: None,
            history: BTreeMap::new(),
            collapse_parameters: false,
            parameters: parameters::State::default(),
        }
    }
}

impl State {
    pub(super) fn close(&mut self, id: &str) {
        if let Some(form) = self.forms.remove(id)
            && let Some(cancel) = form.cancel
        {
            cancel.send_replace(true);
        }
    }

    pub(super) fn running(&self) -> bool {
        self.forms.values().any(|form| form.running)
    }

    pub(super) fn has_modal(&self) -> bool {
        self.forms.values().any(|form| form.parameters.edit.is_some())
    }

    pub(super) fn saved(&self, id: &str) -> Option<SavedTool> {
        let form = self.forms.get(id)?;
        let definition = tools::definition(id)?;
        let mut values = form.values.clone();
        for field in &definition.fields {
            if matches!(field.kind, FieldKind::Password) {
                values.remove(field.key);
            }
        }
        Some(SavedTool {
            id: id.into(),
            values,
            operation: form.operation.clone(),
        })
    }

    pub(super) fn receive(&mut self, id: &str, request: u64, mut result: Result<Output, String>) {
        if let Some(form) = self.forms.get_mut(id)
            && form.request == request
        {
            if id == "AuditSQL1" && let Ok(output) = &mut result {
                for ((caption, _), label) in output.grids.iter_mut().zip(["SQL Statement Auditing", "System Privilege Auditing"]) {
                    *caption = label.into();
                }
            }
            if id == "ASMManager1"
                && matches!(form.operation.as_str(), "Space History" | "IO History")
                && let Ok(output) = &mut result
                && let Some((_, grid)) = output.grids.first_mut()
            {
                if let Some(history) = form.history.get(&form.operation) {
                    let mut rows = history.rows.clone();
                    rows.append(&mut grid.rows);
                    grid.rows = rows.into_iter().rev().take(1000).collect::<Vec<_>>();
                    grid.rows.reverse();
                }
                form.history.insert(form.operation.clone(), grid.clone());
                output.text = "Samples captured by this tab while open.".into();
            }
            form.running = false;
            form.cancel = None;
            if parameters::is_tool(id) {
                form.parameters.receive(&result);
                if form.parameters.refresh_after_save {
                    form.refresh = true;
                    form.parameters.refresh_after_save = false;
                }
            }
            form.grid = 0;
            if id != "ASMManager1" {
                form.selected_row = None;
            }
            form.result = Some(result);
        }
    }
}

impl VoadApp {
    pub(super) fn mdi_window_shortcuts(&mut self, ctx: &egui::Context) {
        if self.show_login_modal || self.workspace.database_tools.has_modal() {return;}
        let Some(window) = self.workspace.active_window else {
            return;
        };
        if ctx.input_mut(|input| input.consume_key(egui::Modifiers::CTRL, egui::Key::F4)) {
            match window {
                WindowId::Editor(id) => self.request_editor_close(ctx, vec![id]),
                _ => self.workspace.close(window),
            }
            return;
        }
        let direction = ctx.input_mut(|input| {
            if input.consume_key(
                egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
                egui::Key::Tab,
            ) {
                -1
            } else if input.consume_key(egui::Modifiers::CTRL, egui::Key::Tab) {
                1
            } else {
                0
            }
        });
        if direction != 0
            && let Some(index) = self
                .workspace
                .windows
                .iter()
                .position(|candidate| *candidate == window)
        {
            let index = (index as isize + direction)
                .rem_euclid(self.workspace.windows.len() as isize) as usize;
            self.workspace.activate(self.workspace.windows[index]);
        }
    }
    pub(super) fn open_database_tool(&mut self, id: &str) {
        let Some(entry) = database_menu::entry(id) else {
            return;
        };
        let Some(definition) = tools::definition(id) else {
            return;
        };
        self.workspace
            .database_tools
            .forms
            .entry(id.into())
            .or_insert_with(|| Form::new(&definition, &self.workspace.editor_schema));
        let window = WindowId::DatabaseTool(entry.id);
        if !self.workspace.windows.contains(&window) {
            self.workspace.windows.push(window);
        }
        self.workspace.activate(window);
    }

    pub(super) fn open_database_tool_for_object(&mut self, id: &str, owner: String, name: String) {
        self.open_database_tool(id);
        if let Some(form) = self.workspace.database_tools.forms.get_mut(id) {
            if form.running {
                self.workspace.status_text =
                    "Wait for the current tool operation before changing its object.".into();
                return;
            }
            form.values.insert("schema".into(), owner.clone());
            form.values.insert("name".into(), name.clone());
            if id == "mDataCompare" {
                form.values.insert("target_schema".into(), owner);
                form.values.insert("target".into(), name);
            }
            form.pending = None;
            form.result = None;
        }
    }

    pub(super) fn restore_database_tool(&mut self, saved: SavedTool) -> Result<WindowId> {
        saved.validate()?;
        let entry = database_menu::entry(&saved.id)
            .ok_or_else(|| anyhow::anyhow!("Unknown database tool {}", saved.id))?;
        let definition = tools::definition(entry.id)
            .ok_or_else(|| anyhow::anyhow!("Unknown database tool {}", saved.id))?;
        anyhow::ensure!(
            definition.operations.contains(&saved.operation.as_str()),
            "Unknown tool operation"
        );
        self.open_database_tool(entry.id);
        let form = self
            .workspace
            .database_tools
            .forms
            .get_mut(entry.id)
            .unwrap();
        for field in &definition.fields {
            if !matches!(field.kind, FieldKind::Password)
                && let Some(value) = saved.values.get(field.key)
            {
                form.values.insert(field.key.into(), value.clone());
            }
        }
        if let Some(target) = saved.values.get("target_session") {
            form.values.insert("target_session".into(), target.clone());
        }
        if parameters::is_tool(entry.id) {
            for key in ["filter", "instance", "hidden"] {
                if let Some(value) = saved.values.get(key) {
                    form.values.insert(key.into(), value.clone());
                }
            }
        }
        form.operation = saved.operation;
        Ok(WindowId::DatabaseTool(entry.id))
    }

    pub(super) fn render_database_tool(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        id: &'static str,
    ) {
        if parameters::is_tool(id) {
            self.render_parameter_tool(ctx, ui, id);
            return;
        }
        let Some(definition) = tools::definition(id) else {
            return;
        };
        let connected = self.active_session_id.clone();
        let available = self.active_sessions.clone();
        let read_only = self
            .active_session()
            .is_none_or(|session| session.read_only);
        let Some(form) = self.workspace.database_tools.forms.get_mut(id) else {
            return;
        };
        let diagnostic = tools::is_diagnostic(id);
        let mut start = None;
        let mut edited = false;
        ui.horizontal_wrapped(|ui| {
            ui.heading(definition.title);
            theme::toolbar_separator(ui);
            let primary = if diagnostic || matches!(form.operation.as_str(), "Inspect" | "Refresh")
            {
                "Refresh"
            } else {
                form.operation.as_str()
            };
            let clicked = ui
                .add_enabled(
                    !form.running && connected.is_some(),
                    theme::primary_button(ui, primary),
                )
                .clicked();
            if clicked
                || (diagnostic || matches!(form.operation.as_str(), "Inspect" | "Refresh"))
                    && ctx
                        .input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::F5))
            {
                form.refresh = !form.running && connected.is_some();
            }
            if form.running {
                design::Surface::new(ui.visuals().dark_mode).message(ui,"Running…",false,true);
                if ui.button("Cancel").clicked()
                    && let Some(cancel) = &form.cancel
                {
                    cancel.send_replace(true);
                }
            }
        });
        ui.separator();
        ui.add_enabled_ui(!form.running, |ui| {
            if diagnostic {
                ui.horizontal_wrapped(|ui| {
                    let pages: &[&str] = if id == "ASMManager1" {&["Disk Groups", "Clients", "Space History", "IO History"]} else {definition.operations};
                    for operation in pages {
                        let selected = form.operation == *operation || id == "ASMManager1" && *operation == "Disk Groups" && !matches!(form.operation.as_str(), "Clients" | "Space History" | "IO History");
                        if ui.selectable_label(selected, *operation).clicked() && !selected {
                            form.operation = (*operation).into();
                            edited = true;
                            form.refresh = true;
                        }
                    }
                });
                ui.separator();
            } else if definition.operations.len() > 1 {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Operation");
                    egui::ComboBox::from_id_salt("operation").selected_text(&form.operation).show_ui(ui, |ui| {
                        for operation in definition.operations {
                            edited |= ui.selectable_value(&mut form.operation, (*operation).into(), *operation).changed();
                        }
                    });
                });
            }
            if !definition.fields.is_empty() || id == "mCompareDatabases" {
                egui::CollapsingHeader::new("Parameters").open(if std::mem::take(&mut form.collapse_parameters) {Some(false)} else {None}).default_open(!diagnostic).show(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("tool-parameters").max_height(180.).show(ui, |ui| {
                        let input_width = (ui.available_width() - 190.).clamp(100., 560.);
                        egui::Grid::new("parameters").num_columns(2).spacing([12., 10.]).show(ui, |ui| {
                            for field in &definition.fields {
                                ui.add_sized([160., 28.], egui::Label::new(field.label).wrap());
                                let value = form.values.entry(field.key.into()).or_default();
                                match field.kind {
                                    FieldKind::Choice(choices) => {
                                        egui::ComboBox::from_id_salt(field.key).selected_text(value.as_str()).show_ui(ui, |ui| {
                                            for choice in choices {edited |= ui.selectable_value(value, (*choice).into(), *choice).changed();}
                                        });
                                    }
                                    FieldKind::Sql => {edited |= ui.add(egui::TextEdit::multiline(value).code_editor().desired_rows(3).desired_width(input_width)).changed();}
                                    FieldKind::Password => {edited |= ui.add(theme::text_field(value).password(true).desired_width(input_width)).changed();}
                                    FieldKind::Text => {edited |= ui.add(theme::text_field(value).desired_width(input_width)).changed();}
                                }
                                ui.end_row();
                            }
                            if id == "mCompareDatabases" {
                                ui.label("Target connection");
                                let selected = form.values.entry("target_session".into()).or_default();
                                let label = available.iter().find(|session| &session.session_id == selected)
                                    .map(|session| format!("{}@{}", session.user, session.database)).unwrap_or_else(|| "Choose a connection".into());
                                egui::ComboBox::from_id_salt("target-session").selected_text(label).show_ui(ui, |ui| {
                                    for session in &available {
                                        if Some(&session.session_id) != connected.as_ref() {
                                            edited |= ui.selectable_value(selected, session.session_id.clone(), format!("{}@{}",session.user,session.database)).changed();
                                        }
                                    }
                                });
                                ui.end_row();
                            }
                        });
                    });
                });
            }
            if edited {form.pending = None; form.result = None; form.save_status = None; form.selected_row = None;}
            if form.refresh && connected.is_some() && !form.running {
                form.refresh = false;
                match definition.build(&form.values, &form.operation) {
                    Ok(plan) if read_only && plan.mutates() => form.result = Some(Err("This operation requires a writable connection.".into())),
                    Ok(plan) if plan.mutates() => {form.result = None; form.pending = Some(plan); form.collapse_parameters = true;}
                    Ok(plan) => start = Some(plan),
                    Err(error) => form.result = Some(Err(error.to_string())),
                }
            }
            if let Some(plan) = &form.pending {
                ui.separator();
                ui.strong("Review database changes");
                ui.label("Oracle DDL can commit the current transaction. Multi-step operations can complete partially.");
                egui::ScrollArea::vertical().id_salt("review-sql").max_height(140.).show(ui, |ui| {
                    let mut preview = plan.preview();
                    for field in &definition.fields {
                        if matches!(field.kind, FieldKind::Password) && let Some(secret) = form.values.get(field.key) && !secret.is_empty() {
                            for encoded in [secret.clone(), secret.replace('\'', "''"), secret.replace('"', "\"\"")] {
                                preview = preview.replace(&encoded, "[redacted]");
                            }
                        }
                    }
                    ui.code(preview);
                });
                let mut confirm = false;
                let mut cancel = false;
                ui.horizontal(|ui| {confirm = ui.button("Confirm and execute").clicked(); cancel = ui.button("Cancel").clicked();});
                if confirm {start = form.pending.take();}
                if cancel {form.pending = None;}
            }
        });
        ui.separator();
        if let Some(result) = &form.result {
            match result {
                Err(error) => theme::error_banner(ui, error),
                Ok(output) => {
                    if id == "dxbbProjectLucy" && ui.button("Open Spotlight Cloud").clicked() {
                        ctx.open_url(egui::OpenUrl::new_tab(output.text.clone()));
                    }
                    if !output.text.is_empty() {
                        egui::ScrollArea::vertical()
                            .id_salt("tool-output")
                            .max_height(if output.grids.is_empty() {
                                (ui.available_height() - 60.).max(40.)
                            } else {
                                60.
                            })
                            .show(ui, |ui| {
                                ui.monospace(&output.text);
                            });
                    }
                    if let Some(document) = &output.document {
                        ui.horizontal_wrapped(|ui| {
                            ui.add(
                                theme::text_field(&mut form.save_path)
                                    .hint_text("Output file path")
                                    .desired_width(300.),
                            );
                            if ui
                                .add_enabled(
                                    !form.save_path.trim().is_empty(),
                                    egui::Button::new("Save new file"),
                                )
                                .clicked()
                            {
                                form.save_status = Some(
                                    match tools::save_new(&form.save_path, document.as_bytes()) {
                                        Ok(()) => "File saved.".into(),
                                        Err(error) => error.to_string(),
                                    },
                                );
                            }
                            if ui.button("Copy").clicked() {
                                ctx.copy_text(document.clone());
                            }
                        });
                        if let Some(status) = &form.save_status {
                            ui.label(status);
                        }
                    }
                    let asm_details = id == "ASMManager1" && output.grids.len() == 2;
                    if asm_details {
                        let grid = &output.grids[0].1;
                        let columns = grid
                            .columns
                            .iter()
                            .map(|column| column.name.clone())
                            .collect::<Vec<_>>();
                        let height = (ui.available_height() * 0.4).clamp(70., 200.);
                        if let Some(row) = editor_grid::render_table(
                            ui,
                            "asm-disk-groups",
                            &columns,
                            &grid.rows,
                            &mut self.workspace.grid_sorts,
                            form.selected_row,
                            height,
                        )
                        .row
                        {
                            form.selected_row = Some(row);
                            if let Some(group) = grid.rows.get(row).and_then(|row| row.first()) {
                                form.values
                                    .insert("group".into(), json_cell_to_string(group));
                                form.refresh = true;
                            }
                        }
                        ui.separator();
                        ui.horizontal_wrapped(|ui| {
                            for operation in &definition.operations[1..8] {
                                let selected = form.operation == *operation
                                    || form.operation == "Disk Groups" && *operation == "Disks";
                                if ui.selectable_label(selected, *operation).clicked() && !selected
                                {
                                    form.operation = (*operation).into();
                                    form.refresh = true;
                                }
                            }
                        });
                        form.grid = 1;
                    } else if output.grids.len() > 1 {
                        ui.horizontal_wrapped(|ui| {
                            for (index, (caption, _)) in output.grids.iter().enumerate() {
                                if ui
                                    .selectable_value(&mut form.grid, index, caption)
                                    .changed()
                                {
                                    form.selected_row = None;
                                }
                            }
                        });
                    }
                    if let Some((caption, grid)) = output.grids.get(form.grid) {
                        theme::status_label(
                            ui,
                            &format!(
                                "{caption} · {} rows · {} ms",
                                grid.rows.len(),
                                grid.elapsed_ms
                            ),
                        );
                        let columns = grid
                            .columns
                            .iter()
                            .map(|column| column.name.clone())
                            .collect::<Vec<_>>();
                        if let Some(row) = render_toad_grid(
                            ui,
                            &format!("database-{id}-{}", form.grid),
                            &columns,
                            &grid.rows,
                            &mut self.workspace.grid_sorts,
                            if asm_details { None } else { form.selected_row },
                        ) {
                            if !asm_details {
                                form.selected_row = Some(row);
                            }
                            for (column, field) in [
                                ("GROUP_NUMBER", "group"),
                                ("SQL_ID", "sql_id"),
                                ("RUNID", "run_id"),
                            ] {
                                if let Some(index) = columns
                                    .iter()
                                    .position(|name| name.eq_ignore_ascii_case(column))
                                    && let Some(value) =
                                        grid.rows.get(row).and_then(|row| row.get(index))
                                {
                                    form.values.insert(field.into(), json_cell_to_string(value));
                                }
                            }
                        }
                    }
                }
            }
        } else if !form.running && form.pending.is_none() {
            theme::status_label(ui, "Choose parameters and an operation from the toolbar.");
        }
        if let Some(plan) = start {
            self.start_database_tool(ctx, id, plan);
        }
    }

    fn start_database_tool(&mut self, ctx: &egui::Context, id: &str, plan: Plan) {
        let connected = self.active_session_id.clone();
        if connected.is_none() {return;}
        let Some(form) = self.workspace.database_tools.forms.get_mut(id) else {return;};
        let (id, request, target, plan, cancel) = {
            static REQUEST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
            form.request = REQUEST.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            form.running = true;
            form.parameters.saving = parameters::is_tool(id) && plan.mutates();
            form.collapse_parameters = true;
            form.result = None;
            let (sender, cancel) = tokio::sync::watch::channel(false);
            form.cancel = Some(sender);
            (
                id.to_owned(),
                form.request,
                form.values.get("target_session").cloned(),
                plan,
                cancel,
            )
        };
        if let Some(sid) = connected {
            let (sessions, tx, ctx) = (self.sessions.clone(), self.tx.clone(), ctx.clone());
            let store = self.store.clone();
            self.rt.spawn(async move {
                let result = tools::with_cancel(cancel, async {
                    let source = sessions.get(&sid).await?;
                    let read_only = source.info.read().await.read_only;
                    let mut result = if let Plan::CompareDatabases(kinds) = plan {
                        let target =
                            target.ok_or_else(|| anyhow::anyhow!("Select a target connection"))?;
                        anyhow::ensure!(target != sid, "Select two different connections");
                        let target = sessions.get(&target).await?;
                        tools::compare_databases(
                            source.backend.as_ref(),
                            target.backend.as_ref(),
                            &kinds,
                        )
                        .await?
                    } else {
                        tools::run(source.backend.as_ref(), plan, read_only).await?
                    };
                    if id == "bbCXMetricsHistory"
                        && let Some((_, grid)) = result.grids.first_mut()
                    {
                        let mut history: Vec<Vec<serde_json::Value>> =
                            store.load_tool_setting("code_metrics_history");
                        history.extend(grid.rows.clone());
                        if history.len() > 1000 {
                            history = history.split_off(history.len() - 1000);
                        }
                        store.save_tool_setting("code_metrics_history", &history)?;
                        grid.rows = history;
                    }
                    Ok::<_, anyhow::Error>(result)
                })
                .await
                .map_err(|error| format!("{error:#}"));
                let _ = tx.send(AsyncMsg::Workspace(
                    sid,
                    WorkspaceMsg::DatabaseTool(id, request, result),
                ));
                ctx.request_repaint();
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool_ids() -> Vec<&'static str> {
        fn collect(entry: &'static database_menu::Entry, ids: &mut Vec<&'static str>) {
            if let database_menu::Action::Workflow(id) = entry.action {
                ids.push(id);
            }
            for child in entry.children {
                collect(child, ids);
            }
        }
        let mut ids = Vec::new();
        collect(&super::super::database_menu_data::DATABASE, &mut ids);
        ids
    }

    #[tokio::test]
    async fn all_database_tools_open_in_mdi_and_render_without_floating_windows() {
        let ids = tool_ids();
        assert_eq!(ids.len(), 117);
        let (mut app, ctx) = super::super::tests::make_app();
        app.show_login_modal = false;
        let editor_count = app.workspace.editor_tabs.len();
        let sql = app.workspace.editor_tabs[0].sql.clone();
        for id in &ids {
            app.open_database_tool(id);
            app.open_database_tool(id);
            assert_eq!(
                app.workspace
                    .windows
                    .iter()
                    .filter(|window| **window == WindowId::DatabaseTool(id))
                    .count(),
                1
            );
            assert_eq!(
                app.workspace.active_window,
                Some(WindowId::DatabaseTool(id))
            );
            assert!(!app.window_caption(WindowId::DatabaseTool(id)).1.is_empty());
            assert_eq!(app.workspace.editor_tabs.len(), editor_count);
        }
        for dark in [true, false] {
            theme::apply_theme(&ctx, dark);
            for id in &ids {
                app.workspace.activate(WindowId::DatabaseTool(id));
                for size in [egui::vec2(680., 480.), egui::vec2(1440., 900.)] {
                    let mut output = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                            ..Default::default()
                        },
                        |ui| {
                            let frame_ctx = ui.ctx().clone();
                            app.render_database_tool(&frame_ctx, ui, id);
                        },
                    );
                    output.textures_delta.clear();
                    assert!(!output.shapes.is_empty(), "{id}");
                    assert!(
                        ctx.memory(|memory| memory
                            .areas()
                            .visible_layer_ids()
                            .iter()
                            .all(|layer| layer.order != egui::Order::Middle)),
                        "Floating window for {id}"
                    );
                    assert!(
                        !app.workspace.database_tools.forms[*id].running,
                        "Disconnected tool must not start a job"
                    );
                }
            }
        }
        assert_eq!(app.workspace.editor_tabs[0].sql, sql);
    }

    #[tokio::test]
    async fn tab_close_cancels_work_and_reopen_rejects_late_result() {
        let (mut app, _) = super::super::tests::make_app();
        app.open_database_tool("mSchedulerJobs");
        let form = app
            .workspace
            .database_tools
            .forms
            .get_mut("mSchedulerJobs")
            .unwrap();
        form.request = 42;
        form.running = true;
        let (sender, receiver) = tokio::sync::watch::channel(false);
        form.cancel = Some(sender);
        app.workspace
            .close(WindowId::DatabaseTool("mSchedulerJobs"));
        assert!(*receiver.borrow());
        assert!(
            !app.workspace
                .database_tools
                .forms
                .contains_key("mSchedulerJobs")
        );
        app.open_database_tool("mSchedulerJobs");
        app.workspace
            .database_tools
            .receive("mSchedulerJobs", 42, Err("late result".into()));
        assert!(
            app.workspace.database_tools.forms["mSchedulerJobs"]
                .result
                .is_none()
        );
    }

    #[tokio::test]
    async fn different_tool_tabs_connections_and_saved_workspaces_keep_separate_parameters()
    -> Result<()> {
        let (mut app, ctx) = super::super::tests::make_app();
        app.open_database_tool("mTable");
        app.workspace
            .database_tools
            .forms
            .get_mut("mTable")
            .unwrap()
            .values
            .insert("name".into(), "FIRST_TABLE".into());
        app.open_database_tool("mView");
        app.workspace
            .database_tools
            .forms
            .get_mut("mView")
            .unwrap()
            .values
            .insert("name".into(), "FIRST_VIEW".into());
        app.open_database_tool("mUser");
        app.workspace
            .database_tools
            .forms
            .get_mut("mUser")
            .unwrap()
            .values
            .insert("password".into(), "do-not-persist".into());
        app.save_toolbar_workspace(String::new(), "Tool tabs".into())?;
        let layout = app.store.list_workspaces()?.into_iter().next().unwrap();
        assert!(!serde_json::to_string(&layout)?.contains("do-not-persist"));
        app.restore_toolbar_workspace(&ctx, layout)?;
        assert_eq!(
            app.workspace.database_tools.forms["mTable"].values["name"],
            "FIRST_TABLE"
        );
        assert_eq!(
            app.workspace.database_tools.forms["mView"].values["name"],
            "FIRST_VIEW"
        );
        assert!(app.workspace.database_tools.forms["mUser"].values["password"].is_empty());
        let before = app.workspace.active_window;
        let invalid = SavedTool {
            id: "not-a-tool".into(),
            values: Values::new(),
            operation: "Inspect".into(),
        };
        assert!(app.restore_database_tool(invalid).is_err());
        assert_eq!(app.workspace.active_window, before);
        let old = app.workspace.database_tools.saved("mTable").unwrap();
        let mut other = ConnectionWorkspace::new("SCOTT");
        std::mem::swap(&mut app.workspace, &mut other);
        app.open_database_tool("mTable");
        assert_eq!(
            app.workspace.database_tools.forms["mTable"].values["schema"],
            "SCOTT"
        );
        assert_ne!(
            app.workspace.database_tools.forms["mTable"].values["name"],
            old.values["name"]
        );
        Ok(())
    }

    #[tokio::test]
    async fn tool_shortcuts_close_and_cycle_without_modifying_editor_sql() {
        let (mut app, ctx) = super::super::tests::make_app();
        app.show_login_modal = false;
        let sql = app.workspace.editor_tabs[0].sql.clone();
        app.open_database_tool("NLSParameters1");
        app.open_database_tool("mTable");
        let mut output = ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Tab,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::CTRL,
                }],
                ..Default::default()
            },
            |ui| app.mdi_window_shortcuts(ui.ctx()),
        );
        output.textures_delta.clear();
        assert!(matches!(
            app.workspace.active_window,
            Some(WindowId::Editor(_))
        ));
        app.workspace.activate(WindowId::DatabaseTool("mTable"));
        let mut output = ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::F4,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::CTRL,
                }],
                ..Default::default()
            },
            |ui| app.mdi_window_shortcuts(ui.ctx()),
        );
        output.textures_delta.clear();
        assert!(
            !app.workspace
                .windows
                .contains(&WindowId::DatabaseTool("mTable"))
        );
        assert_eq!(app.workspace.editor_tabs[0].sql, sql);
        let active = app.workspace.active_window;
        app.show_login_modal = true;
        let mut output = ctx.run_ui(egui::RawInput {events:vec![egui::Event::Key {key:egui::Key::F4,physical_key:None,pressed:true,repeat:false,modifiers:egui::Modifiers::CTRL}],..Default::default()}, |ui|app.mdi_window_shortcuts(ui.ctx()));
        output.textures_delta.clear();
        assert_eq!(app.workspace.active_window, active);
    }
    #[tokio::test]
    #[ignore = "requires the disposable VOAD_MENU Oracle XE fixture"]
    async fn oracle_tool_refresh_returns_to_its_tab_without_executing_editor() -> Result<()> {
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
        app.show_login_modal = false;
        let editor = app.workspace.editor_tabs[0].sql.clone();
        app.open_database_tool("NLSParameters1");
        for operation in ["Session", "Instance", "Database"] {
            let form = app
                .workspace
                .database_tools
                .forms
                .get_mut("NLSParameters1")
                .unwrap();
            form.operation = operation.into();
            form.refresh = false;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events: vec![egui::Event::Key {
                        key: egui::Key::F5,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    }],
                    ..Default::default()
                },
                |ui| {
                    let frame = ui.ctx().clone();
                    app.render_database_tool(&frame, ui, "NLSParameters1");
                },
            );
            output.textures_delta.clear();
            app.open_database_tool("mTable");
            tokio::time::timeout(Duration::from_secs(15), async {
                while app.workspace.database_tools.forms["NLSParameters1"].running {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                    app.poll_async(&ctx);
                }
            })
            .await?;
            let result = app.workspace.database_tools.forms["NLSParameters1"]
                .result
                .as_ref()
                .unwrap();
            let output = result
                .as_ref()
                .map_err(|error| anyhow::anyhow!("{error}"))?;
            assert!(!output.grids[0].1.rows.is_empty());
            assert_eq!(
                app.workspace.active_window,
                Some(WindowId::DatabaseTool("mTable"))
            );
            assert_eq!(app.workspace.editor_tabs.len(), 1);
            assert_eq!(app.workspace.editor_tabs[0].sql, editor);
            assert!(app.workspace.editor_tabs[0].last_query.is_none());
            app.workspace
                .activate(WindowId::DatabaseTool("NLSParameters1"));
        }
        Ok(())
    }

    #[tokio::test]
    async fn background_tool_result_stays_with_inactive_connection() {
        let (mut app, ctx) = super::super::tests::make_app();
        app.active_session_id = Some("source".into());
        app.open_database_tool("NLSParameters1");
        app.workspace
            .database_tools
            .forms
            .get_mut("NLSParameters1")
            .unwrap()
            .request = 77;
        app.select_connection(Some("target".into()), "SCOTT");
        app.open_database_tool("NLSParameters1");
        app.receive_workspace_msg(
            &ctx,
            "source",
            WorkspaceMsg::DatabaseTool(
                "NLSParameters1".into(),
                77,
                Err("source-only result".into()),
            ),
        );
        assert!(
            app.workspace.database_tools.forms["NLSParameters1"]
                .result
                .is_none()
        );
        let source = &app.inactive_workspaces["source"].database_tools.forms["NLSParameters1"];
        assert_eq!(
            source.result.as_ref().unwrap().as_ref().err().unwrap(),
            "source-only result"
        );
        assert_eq!(app.active_session_id.as_deref(), Some("target"));
    }
}
