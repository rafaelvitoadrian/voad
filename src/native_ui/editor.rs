use super::*;

impl VoadApp {
    pub(super) fn editor_id(&self) -> egui::Id {
        let editor = self
            .workspace
            .editor_tabs
            .get(self.workspace.active_editor_idx)
            .map(|tab| tab.id);
        egui::Id::unique(("sql_editor", self.active_session_id.as_deref(), editor))
    }

    fn editor_completion(&mut self, ctx: &egui::Context) {
        let idx = self.workspace.active_editor_idx;
        let tab = &self.workspace.editor_tabs[idx];
        let id = tab.id;
        let sql = tab.sql.clone();
        let cursor = editor_tools::cursor_range(ctx, self.editor_id())
            .map_or(sql.chars().count(), |r| r.end);
        let range = editor_tools::word_range(&sql, cursor, false);
        let prefix = sql[editor_tools::char_to_byte(&sql, range.start)
            ..editor_tools::char_to_byte(&sql, cursor)]
            .to_uppercase();
        let keywords: Vec<_> = sql_engine::ORACLE_KEYWORDS
            .iter()
            .filter(|word| word.starts_with(&prefix))
            .map(|word| (*word).to_string())
            .collect();
        let Some(sid) = self.active_session_id.clone() else {
            self.workspace.editor_tabs[idx].tools.completion = Some((range, keywords));
            return;
        };
        let schema = self.workspace.editor_schema.clone();
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let mut matches = keywords;
            if let Ok(live) = sessions.get(&sid).await {
                for object_type in [
                    "TABLE",
                    "VIEW",
                    "MATERIALIZED VIEW",
                    "SYNONYM",
                    "SEQUENCE",
                    "PACKAGE",
                    "FUNCTION",
                    "PROCEDURE",
                    "TYPE",
                ] {
                    match live
                        .backend
                        .list_objects(&schema, object_type, Some(&prefix))
                        .await
                    {
                        Ok(items) => matches.extend(
                            items
                                .into_iter()
                                .map(|object| object.name)
                                .filter(|name| name.to_uppercase().starts_with(&prefix)),
                        ),
                        Err(error) => {
                            let _ = tx.send(AsyncMsg::Workspace(
                                sid,
                                WorkspaceMsg::EditorCompletion(
                                    id,
                                    sql,
                                    range,
                                    Err(error.to_string()),
                                ),
                            ));
                            ctx.request_repaint();
                            return;
                        }
                    }
                }
            }
            matches.sort_unstable();
            matches.dedup();
            let _ = tx.send(AsyncMsg::Workspace(
                sid,
                WorkspaceMsg::EditorCompletion(id, sql, range, Ok(matches)),
            ));
            ctx.request_repaint();
        });
    }

    fn describe_object(
        &mut self,
        ctx: &egui::Context,
        editor: usize,
        owner: String,
        name: String,
        kind: Option<String>,
    ) {
        let Some(sid) = self.active_session_id.clone() else {
            self.show_login_modal = true;
            return;
        };
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let result = async {
                let live = sessions.get(&sid).await?;
                if let Some(kind) = kind {
                    return live.backend.get_object_detail(&owner, &kind, &name).await;
                }
                for kind in [
                    "TABLE",
                    "VIEW",
                    "MATERIALIZED VIEW",
                    "INDEX",
                    "SYNONYM",
                    "PROCEDURE",
                    "FUNCTION",
                    "PACKAGE",
                    "SEQUENCE",
                ] {
                    if live
                        .backend
                        .list_objects(&owner, kind, Some(&name))
                        .await?
                        .iter()
                        .any(|object| object.name.eq_ignore_ascii_case(&name))
                    {
                        return live.backend.get_object_detail(&owner, kind, &name).await;
                    }
                }
                anyhow::bail!("Object {owner}.{name} does not exist or is not accessible");
            }
            .await
            .map_err(|error| error.to_string());
            let _ = tx.send(AsyncMsg::Workspace(
                sid,
                WorkspaceMsg::EditorDescribe(editor, result),
            ));
            ctx.request_repaint();
        });
    }

    fn describe_editor_selection(&mut self, ctx: &egui::Context) {
        let tab = &self.workspace.editor_tabs[self.workspace.active_editor_idx];
        let caret = editor_tools::cursor_range(ctx, self.editor_id()).unwrap_or(0..0);
        let range = if caret.is_empty() {
            editor_tools::word_range(&tab.sql, caret.start, true)
        } else {
            caret
        };
        let name = tab.sql[editor_tools::char_to_byte(&tab.sql, range.start)
            ..editor_tools::char_to_byte(&tab.sql, range.end)]
            .trim();
        if name.is_empty() {
            self.workspace.status_text = "Select an object name or place the caret on it.".into();
            return;
        }
        let (owner, name) = name
            .split_once('.')
            .unwrap_or((&self.workspace.editor_schema, name));
        self.describe_object(
            ctx,
            tab.id,
            owner.trim_matches('"').to_string(),
            name.trim_matches('"').to_string(),
            None,
        );
    }

    fn editor_shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, Modifiers};
        if self.show_login_modal || self.workspace.show_recall_modal {
            return;
        }
        let key = |modifiers, key| {
            ctx.input_mut(|input| {
                input.consume_shortcut(&egui::KeyboardShortcut::new(modifiers, key))
            })
        };
        let index = self.workspace.active_editor_idx;
        if key(Modifiers::NONE, Key::F9) || key(Modifiers::CTRL, Key::Enter) {
            self.run_statement(ctx);
        }
        if key(Modifiers::NONE, Key::F5) {
            self.run_script(ctx);
        }
        if key(Modifiers::CTRL, Key::E) {
            self.run_explain(ctx);
        }
        if key(Modifiers::NONE, Key::F4) {
            self.describe_editor_selection(ctx);
        }
        if key(Modifiers::CTRL, Key::Space) {
            self.editor_completion(ctx);
        }
        if key(Modifiers::NONE, Key::F8) {
            self.recall_items = self.store.list_sql_recall(false, None).unwrap_or_default();
            self.workspace.show_recall_modal = true;
        }
        if key(Modifiers::CTRL, Key::N) {
            self.workspace.open_editor("Editor", String::new());
            ctx.memory_mut(|memory| memory.request_focus(self.editor_id()));
            return;
        }
        let editor_id = self.editor_id();
        let tab = &mut self.workspace.editor_tabs[index];
        if key(Modifiers::NONE, Key::F2) {
            tab.tools.fullscreen = !tab.tools.fullscreen;
        }
        if key(Modifiers::CTRL, Key::G) {
            tab.tools.goto = Some(String::new());
        }
        if key(Modifiers::CTRL, Key::S) {
            tab.tools.save_name = Some(String::new());
        }
        if key(Modifiers::CTRL | Modifiers::SHIFT, Key::F) {
            tab.sql = sql_engine::format_sql(&tab.sql, true, false);
        } else if key(Modifiers::CTRL, Key::F) {
            tab.tools.find_open = !tab.tools.find_open;
        }
        for (shortcut, case) in [(Key::U, "upper"), (Key::L, "lower")] {
            if key(Modifiers::CTRL, shortcut) {
                if let Some(range) =
                    editor_tools::cursor_range(ctx, editor_id).filter(|range| !range.is_empty())
                {
                    let selected = &tab.sql[editor_tools::char_to_byte(&tab.sql, range.start)
                        ..editor_tools::char_to_byte(&tab.sql, range.end)];
                    let replacement = sql_engine::transform_case(selected, case);
                    let start = range.start;
                    let end = editor_tools::replace_selection(&mut tab.sql, range, &replacement);
                    editor_tools::set_cursor(ctx, editor_id, start..end);
                } else {
                    tab.sql = sql_engine::transform_case(&tab.sql, case);
                }
            }
        }
    }

    fn render_editor_find(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let editor_id = self.editor_id();
        let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
        if !tab.tools.find_open {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::TextEdit::singleline(&mut tab.tools.find).hint_text("Find"));
            ui.add(egui::TextEdit::singleline(&mut tab.tools.replace).hint_text("Replace with"));
            ui.checkbox(&mut tab.tools.match_case, "Case Sensitive");
            let pattern = editor_tools::find_pattern(&tab.tools.find, tab.tools.match_case);
            let cursor = editor_tools::cursor_range(ctx, editor_id).unwrap_or_default();
            if ui.button("Find Next").clicked()
                && let Some(pattern) = &pattern
            {
                if let Some(range) = editor_tools::find_next(&tab.sql, pattern, cursor.end) {
                    editor_tools::set_cursor(ctx, editor_id, range);
                } else {
                    self.workspace.status_text = "No matches found.".into();
                }
            }
            if ui.button("Replace").clicked()
                && let Some(pattern) = &pattern
            {
                let range = editor_tools::find_next(&tab.sql, pattern, cursor.start);
                if let Some(range) = range {
                    let end =
                        editor_tools::replace_selection(&mut tab.sql, range, &tab.tools.replace);
                    editor_tools::set_cursor(ctx, editor_id, end..end);
                }
            }
            if ui.button("Replace All").clicked()
                && let Some(pattern) = pattern
            {
                let count = pattern.find_iter(&tab.sql).count();
                tab.sql = pattern
                    .replace_all(&tab.sql, regex::NoExpand(&tab.tools.replace))
                    .into_owned();
                self.workspace.status_text = format!("{count} match(es) replaced.");
            }
            if ui.small_button("×").clicked() {
                tab.tools.find_open = false;
            }
        });
    }

    pub(super) fn render_editor_view(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        self.editor_shortcuts(ctx);
        let fullscreen = self.workspace.editor_tabs[self.workspace.active_editor_idx]
            .tools
            .fullscreen;
        // Editor Action Toolbar with real Toad icons
        ui.horizontal_wrapped(|ui| {
            if toad_icons::icon_text_btn(ui, toad_icons::RUN_STMT, "Run (F9)", false).clicked() {
                self.run_statement(ctx);
            }
            if toad_icons::icon_text_btn(ui, toad_icons::RUN_SCRIPT, "Script (F5)", false).clicked()
            {
                self.run_script(ctx);
            }
            if toad_icons::icon_text_btn(ui, toad_icons::EXPLAIN_PLAN, "Explain Plan", false)
                .clicked()
            {
                self.run_explain(ctx);
            }
            if toad_icons::icon_text_btn(ui, toad_icons::ANALYZE, "Analyze", false).clicked() {
                let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
                tab.last_analysis = Some(sql_engine::analyze_code(&tab.sql));
                tab.bottom_tab = EditorBottomTab::CodeAnalysis;
            }
            if toad_icons::icon_text_btn(ui, toad_icons::FORMAT, "Format", false).clicked() {
                let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
                tab.sql = sql_engine::format_sql(&tab.sql, true, false);
            }
            if ui.button("Describe (F4)").clicked() {
                self.describe_editor_selection(ctx);
            }
            if ui.button("New SQL Tab").clicked() {
                self.workspace.open_editor("Editor", String::new());
            }
            if toad_icons::icon_text_btn(ui, toad_icons::RECALL, "Recall (F8)", false).clicked() {
                self.recall_items = self.store.list_sql_recall(false, None).unwrap_or_default();
                self.workspace.show_recall_modal = true;
            }
            ui.separator();
            ui.label("Schema:");
            let mut selected_schema = self.workspace.editor_schema.clone();
            egui::ComboBox::from_id_salt("editor_schema_cb")
                .selected_text(&selected_schema)
                .show_ui(ui, |ui| {
                    for sc in &self.workspace.schemas {
                        ui.selectable_value(&mut selected_schema, sc.clone(), sc);
                    }
                });
            if selected_schema != self.workspace.editor_schema {
                self.workspace.editor_schema = selected_schema.clone();
                if let Some(sid) = self.active_session_id.clone() {
                    let sessions = self.sessions.clone();
                    let tx = self.tx.clone();
                    let ctx = ctx.clone();
                    self.rt.spawn(async move {
                        if let Ok(live) = sessions.get(&sid).await {
                            let r = live.backend.set_current_schema(&selected_schema).await;
                            let msg = match r {
                                Ok(_) => {
                                    live.info.write().await.current_schema =
                                        selected_schema.clone();
                                    format!("Current schema set to {selected_schema}")
                                }
                                Err(e) => format!("Failed setting schema: {e}"),
                            };
                            let _ = tx.send(AsyncMsg::Workspace(sid, WorkspaceMsg::TxMessage(msg)));
                            ctx.request_repaint();
                        }
                    });
                }
            }
        });

        ui.separator();

        self.render_editor_find(ctx, ui);
        let avail_h = ui.available_height();
        if !fullscreen {
            egui::Panel::left("editor_nav_panel")
                .resizable(true)
                .default_size(190.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.selectable_value(
                            &mut self.workspace.editor_left_tab,
                            EditorLeftTab::Navigator,
                            "Navigator",
                        );
                        ui.selectable_value(
                            &mut self.workspace.editor_left_tab,
                            EditorLeftTab::Snippets,
                            "Snippets",
                        );
                    });
                    ui.separator();
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        match self.workspace.editor_left_tab {
                            EditorLeftTab::Navigator => {
                                let sql = &self.workspace.editor_tabs
                                    [self.workspace.active_editor_idx]
                                    .sql;
                                let nav = sql_engine::build_navigator_tree(sql);
                                if nav.is_empty() {
                                    ui.colored_label(
                                        egui::Color32::GRAY,
                                        "No objects detected yet.",
                                    );
                                } else {
                                    for n in nav {
                                        ui.label(format!("[{}] {} (L{})", n.kind, n.name, n.line));
                                    }
                                }
                            }
                            EditorLeftTab::Snippets => self.render_snippets(ctx, ui),
                        }
                    });
                });
        }

        egui::CentralPanel::default().show(ui, |ui| {
            let editor_id = self.editor_id();
            let editor_h = if fullscreen { avail_h } else { (avail_h * 0.44).max(160.0) };
            egui::ScrollArea::vertical()
                .id_salt("sql_editor_scroll")
                .max_height(editor_h)
                .show(ui, |ui| {
                    let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
                    ui.add_sized(
                        [ui.available_width(), editor_h - 8.0],
                        egui::TextEdit::multiline(&mut tab.sql)
                            .id(editor_id)
                            .code_editor()
                            .lock_focus(true)
                            .hint_text("Type SQL or PL/SQL here... (Press F9 to execute)"),
                    );
                });

            if fullscreen { return; }
            ui.separator();

            let tab_idx = self.workspace.active_editor_idx;
            ui.horizontal_wrapped(|ui| {
                let tab = &mut self.workspace.editor_tabs[tab_idx];
                ui.selectable_value(&mut tab.bottom_tab, EditorBottomTab::DataGrid, "Data Grid");
                ui.selectable_value(&mut tab.bottom_tab, EditorBottomTab::Messages, "Messages");
                ui.selectable_value(&mut tab.bottom_tab, EditorBottomTab::ExplainPlan, "Explain Plan");
                ui.selectable_value(&mut tab.bottom_tab, EditorBottomTab::ScriptOutput, "Script Output");
                ui.selectable_value(&mut tab.bottom_tab, EditorBottomTab::AutoTrace, "Auto Trace");
                ui.selectable_value(&mut tab.bottom_tab, EditorBottomTab::DbmsOutput, "DBMS Output");
                ui.selectable_value(&mut tab.bottom_tab, EditorBottomTab::CodeAnalysis, "Code Analysis");

                if tab.bottom_tab == EditorBottomTab::DataGrid && let Some(qr) = &tab.last_query && !qr.columns.is_empty() {
                    let columns: Vec<_> = qr.columns.iter().map(|c| c.name.clone()).collect();
                    render_export_buttons(ui, &columns, &qr.rows, &mut tab.tools.insert_target, &mut tab.tools.export_file);
                }
            });
            ui.separator();

            let active_bottom = self.workspace.editor_tabs[tab_idx].bottom_tab;
            egui::ScrollArea::both()
                .id_salt("editor_bottom_scroll")
                .show(ui, |ui| match active_bottom {
                    EditorBottomTab::DataGrid => {
                        if let Some(qr) = self.workspace.editor_tabs[tab_idx].last_query.clone() {
                            if qr.columns.is_empty() {
                                ui.label(&qr.message);
                            } else {
                                let cols: Vec<String> = qr.columns.iter().map(|c| c.name.clone()).collect();
                                if let Some(index) = render_toad_grid(ui, "editor_data_grid", &cols, &qr.rows, &mut self.workspace.grid_sorts, None) {
                                    let values = cols.iter().zip(&qr.rows[index])
                                        .filter(|(_, value)| value.as_str().is_some_and(|text| text.chars().count() > 80 || text.contains('\n')))
                                        .map(|(column, value)| format!("{column}\n{}", json_cell_to_string(value)))
                                        .collect::<Vec<_>>();
                                    if !values.is_empty() {
                                        self.workspace.editor_tabs[tab_idx].tools.long_value = Some(values.join("\n\n"));
                                    }
                                }
                            }
                        } else {
                            ui.colored_label(egui::Color32::GRAY, "Run a SELECT statement (F9) to view results.");
                        }
                    }
                    EditorBottomTab::Messages => {
                        for m in &self.workspace.editor_tabs[tab_idx].messages {
                            let color = if m.contains("ERROR") {
                                egui::Color32::from_rgb(190, 30, 30)
                            } else {
                                ui.visuals().text_color()
                            };
                            ui.colored_label(color, egui::RichText::new(m).monospace());
                        }
                    }
                    EditorBottomTab::ExplainPlan => {
                        if let Some(ep) = &self.workspace.editor_tabs[tab_idx].last_plan {
                            ui.strong(format!("Explain Plan ({} ms):", ep.elapsed_ms));
                            ui.code(&ep.dbms_xplan_text);
                            egui::Grid::new("xplan_grid").striped(true).show(ui, |ui| {
                                for h in ["ID", "Operation", "Options", "Object", "Cost", "Rows"] {
                                    ui.strong(h);
                                }
                                ui.end_row();
                                for n in &ep.nodes {
                                    ui.label(n.id.to_string());
                                    ui.label(format!("{}{}", "  ".repeat(n.depth), n.operation));
                                    ui.label(&n.options);
                                    ui.label(&n.object_name);
                                    ui.label(n.cost.to_string());
                                    ui.label(n.cardinality.to_string());
                                    ui.end_row();
                                }
                            });
                        } else {
                            ui.colored_label(egui::Color32::GRAY, "Click Explain Plan (Ctrl+E) to inspect query plan.");
                        }
                    }
                    EditorBottomTab::ScriptOutput => {
                        if let Some(sr) = &self.workspace.editor_tabs[tab_idx].last_script {
                            ui.code(&sr.script_output);
                        } else {
                            ui.colored_label(egui::Color32::GRAY, "Run Script (F5) to view script output.");
                        }
                    }
                    EditorBottomTab::AutoTrace => {
                        if let Some(qr) = &self.workspace.editor_tabs[tab_idx].last_query {
                            egui::Grid::new("autotrace_grid").striped(true).show(ui, |ui| {
                                ui.strong("Statistic");
                                ui.strong("Value");
                                ui.end_row();
                                for st in &qr.auto_trace {
                                    ui.label(&st.name);
                                    ui.label(st.value.to_string());
                                    ui.end_row();
                                }
                            });
                        } else {
                            ui.colored_label(egui::Color32::GRAY, "No Auto Trace stats yet.");
                        }
                    }
                    EditorBottomTab::DbmsOutput => {
                        if let Some(qr) = &self.workspace.editor_tabs[tab_idx].last_query {
                            if qr.dbms_output.is_empty() {
                                ui.colored_label(egui::Color32::GRAY, "(No DBMS_OUTPUT lines)");
                            } else {
                                for line in &qr.dbms_output {
                                    ui.monospace(line);
                                }
                            }
                        } else {
                            ui.colored_label(egui::Color32::GRAY, "(No DBMS_OUTPUT lines)");
                        }
                    }
                    EditorBottomTab::CodeAnalysis => {
                        if let Some(rep) = &self.workspace.editor_tabs[tab_idx].last_analysis {
                            ui.label(format!(
                                "Lines: {} | Cyclomatic Complexity: {} | Halstead Volume: {:.1} | Maintainability Index: {:.1}",
                                rep.lines_of_code,
                                rep.cyclomatic_complexity,
                                rep.halstead_volume,
                                rep.maintainability_index
                            ));
                            ui.separator();
                            egui::Grid::new("ca_grid").striped(true).show(ui, |ui| {
                                for h in ["Rule", "Severity", "Line", "Message"] {
                                    ui.strong(h);
                                }
                                ui.end_row();
                                for v in &rep.violations {
                                    ui.label(v.rule_id.to_string());
                                    ui.label(&v.severity);
                                    ui.label(v.line.to_string());
                                    ui.label(&v.message);
                                    ui.end_row();
                                }
                            });
                        } else {
                            ui.colored_label(egui::Color32::GRAY, "Click Analyze Code to run Rule Universe checks.");
                        }
                    }
                });
        });
    }

    fn render_snippets(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        ui.add(
            egui::TextEdit::singleline(&mut self.workspace.snippet_filter)
                .hint_text("Filter snippets"),
        );
        if ui.button("+ Add Snippet").clicked() {
            self.workspace.snippet_draft = Some(crate::models::CodeSnippet {
                id: String::new(),
                category: "User".into(),
                name: String::new(),
                description: String::new(),
                body: String::new(),
            });
        }
        if ui
            .add_enabled(
                self.workspace.snippet_selected.is_some(),
                egui::Button::new("Delete Snippet"),
            )
            .clicked()
            && let Some(id) = self.workspace.snippet_selected.clone()
        {
            match self.store.delete_snippet(&id) {
                Ok(()) => {
                    self.workspace.snippet_selected = None;
                    self.snippets = self.store.list_snippets().unwrap_or_default();
                }
                Err(error) => {
                    self.workspace.status_text = format!("Delete snippet failed: {error}")
                }
            }
        }
        let filter = self.workspace.snippet_filter.to_lowercase();
        let editor_id = self.editor_id();
        for snippet in &self.snippets {
            if ![&snippet.name, &snippet.category, &snippet.body]
                .iter()
                .any(|text| text.to_lowercase().contains(&filter))
            {
                continue;
            }
            let selected = self.workspace.snippet_selected.as_deref() == Some(&snippet.id);
            if ui
                .selectable_label(selected, &snippet.name)
                .on_hover_text(&snippet.body)
                .clicked()
            {
                self.workspace.snippet_selected = Some(snippet.id.clone());
                let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
                let cursor = editor_tools::cursor_range(ctx, editor_id).unwrap_or_else(|| {
                    let end = tab.sql.chars().count();
                    end..end
                });
                let end = editor_tools::replace_selection(&mut tab.sql, cursor, &snippet.body);
                editor_tools::set_cursor(ctx, editor_id, end..end);
            }
        }
    }

    pub(super) fn render_editor_modals(&mut self, ctx: &egui::Context) {
        if self.workspace.view() != Some(ActiveView::Editor) || self.show_login_modal {
            return;
        }
        let editor_id = self.editor_id();
        let label = self
            .active_session()
            .map(|session| format!("{}@{}", session.user, session.database))
            .unwrap_or_default();
        let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
        if let Some(mut line) = tab.tools.goto.take() {
            let mut open = true;
            let mut submit = false;
            egui::Window::new("Goto Line")
                .id(editor_id.with("goto"))
                .open(&mut open)
                .collapsible(false)
                .show(ctx, |ui| {
                    let response =
                        ui.add(egui::TextEdit::singleline(&mut line).hint_text("Line number"));
                    submit = ui.button("Go").clicked()
                        || (response.lost_focus()
                            && ui.input(|input| input.key_pressed(egui::Key::Enter)));
                    if line.is_empty() {
                        response.request_focus();
                    }
                });
            if submit {
                if let Some(position) = line
                    .parse()
                    .ok()
                    .and_then(|line| editor_tools::goto_line(&tab.sql, line))
                {
                    editor_tools::set_cursor(ctx, editor_id, position..position);
                } else {
                    self.workspace.status_text = "Line number is outside the document.".into();
                    tab.tools.goto = Some(line);
                }
            } else if open {
                tab.tools.goto = Some(line);
            }
        }
        if let Some(mut name) = tab.tools.save_name.take() {
            let mut open = true;
            let mut save = false;
            egui::Window::new("Save Named SQL")
                .id(editor_id.with("save"))
                .open(&mut open)
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.add(egui::TextEdit::singleline(&mut name).hint_text("SQL name"));
                    save = ui
                        .add_enabled(
                            !name.trim().is_empty() && !tab.sql.trim().is_empty(),
                            egui::Button::new("Save"),
                        )
                        .clicked();
                });
            if save {
                match self.store.add_sql_recall(
                    &tab.sql,
                    &label,
                    0,
                    "SAVED",
                    Some(name.trim().to_owned()),
                ) {
                    Ok(_) => self.workspace.status_text = format!("Saved SQL: {}", name.trim()),
                    Err(error) => {
                        self.workspace.status_text = format!("Could not save SQL: {error}")
                    }
                }
            } else if open {
                tab.tools.save_name = Some(name);
            }
        }
        if let Some((range, matches)) = tab.tools.completion.take() {
            let mut open = true;
            let mut chosen = None;
            egui::Window::new("SQL Autocomplete")
                .id(editor_id.with("completion"))
                .open(&mut open)
                .collapsible(false)
                .show(ctx, |ui| {
                    if matches.is_empty() {
                        ui.label("No matching objects or keywords.");
                    }
                    egui::ScrollArea::vertical()
                        .max_height(260.0)
                        .show(ui, |ui| {
                            for item in &matches {
                                if ui.selectable_label(false, item).clicked() {
                                    chosen = Some(item);
                                }
                            }
                        });
                });
            if let Some(text) = chosen {
                let position = editor_tools::replace_selection(&mut tab.sql, range, text);
                editor_tools::set_cursor(ctx, editor_id, position..position);
            } else if open {
                tab.tools.completion = Some((range, matches));
            }
        }
        if let Some(detail) = tab.tools.describe.as_ref()
            && !render_description(
                ctx,
                editor_id.with("describe"),
                detail,
                &mut tab.tools.describe_tab,
                &mut self.workspace.grid_sorts,
            )
        {
            tab.tools.describe = None;
        }
        if let Some(value) = tab.tools.long_value.as_ref() {
            let mut open = true;
            egui::Window::new("Long Text / CLOB")
                .id(editor_id.with("cell"))
                .open(&mut open)
                .default_width(640.0)
                .show(ctx, |ui| {
                    if ui.button("Copy").clicked() {
                        ctx.copy_text(value.clone());
                    }
                    egui::ScrollArea::both().max_height(420.0).show(ui, |ui| {
                        ui.add(egui::TextEdit::multiline(&mut value.as_str()).code_editor());
                    });
                });
            if !open {
                tab.tools.long_value = None;
            }
        }
        render_export_dialog(
            ctx,
            editor_id.with("export"),
            &mut tab.tools.export_file,
            &mut self.workspace.status_text,
        );
        if let Some(mut snippet) = self.workspace.snippet_draft.take() {
            let mut open = true;
            let mut save = false;
            egui::Window::new("Add Snippet")
                .open(&mut open)
                .default_width(420.0)
                .show(ctx, |ui| {
                    ui.add(egui::TextEdit::singleline(&mut snippet.name).hint_text("Name"));
                    ui.add(egui::TextEdit::singleline(&mut snippet.category).hint_text("Category"));
                    ui.add(
                        egui::TextEdit::multiline(&mut snippet.body)
                            .code_editor()
                            .hint_text("SQL"),
                    );
                    save = ui
                        .add_enabled(
                            !snippet.name.trim().is_empty() && !snippet.body.trim().is_empty(),
                            egui::Button::new("Save"),
                        )
                        .clicked();
                });
            if save {
                match self.store.upsert_snippet(snippet) {
                    Ok(entry) => {
                        self.workspace.snippet_selected = Some(entry.id);
                        self.snippets = self.store.list_snippets().unwrap_or_default();
                    }
                    Err(error) => {
                        self.workspace.status_text = format!("Could not save snippet: {error}")
                    }
                }
            } else if open {
                self.workspace.snippet_draft = Some(snippet);
            }
        }
    }
}
