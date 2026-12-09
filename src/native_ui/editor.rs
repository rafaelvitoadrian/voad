use super::*;

enum SqlMenuAction {
    Execute,
    Script,
    Explain,
    Describe,
}

fn desktop_menu(ui: &mut egui::Ui, tab: &mut EditorTab) {
    ui.menu_button("Desktop", |ui| {
        for pane in EditorBottomTab::ALL {
            if ui.selectable_label(
                tab.tools.results_pane == ResultsPane::Docked && tab.bottom_tab == pane,
                pane.label(),
            ).clicked() {
                tab.bottom_tab = pane;
                tab.tools.results_pane = ResultsPane::Docked;
                tab.tools.fullscreen = false;
                ui.close();
            }
        }
        ui.separator();
        if ui.checkbox(&mut tab.tools.navigator_open, "Navigator").changed() {
            tab.tools.fullscreen = false;
            ui.close();
        }
        if ui.button("Reset Desktop Layout").clicked() {
            tab.tools.results_pane = ResultsPane::Docked;
            tab.tools.fullscreen = false;
            tab.tools.fullscreen_grid = false;
            tab.tools.navigator_open = false;
            tab.tools.reset_split = true;
            ui.close();
        }
    });
}

fn pane_rail(ui: &mut egui::Ui, icon: (&'static str, &'static [u8]), label: &str, tooltip: &str) -> bool {
    let color = ui.visuals().text_color();
    let text = ui.painter().layout_no_wrap(label.to_owned(), egui::FontId::proportional(12.), color);
    let response = ui.add_sized([22., text.size().x + 30.], egui::Button::new(""));
    let center = response.rect.center();
    ui.put(egui::Rect::from_center_size(egui::pos2(center.x, response.rect.top() + 11.),
        egui::vec2(16., 16.)), toad_icons::img(icon, 16.));
    let pos = egui::pos2(center.x + text.size().y * 0.5, response.rect.top() + 24.);
    ui.painter().add(egui::epaint::TextShape::new(pos, text, color)
        .with_angle(std::f32::consts::FRAC_PI_2));
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    response.on_hover_text(tooltip).clicked()
}

fn editor_context_menu(
    ui: &mut egui::Ui,
    response: &egui::Response,
    tab: &mut EditorTab,
    editor: egui::Id,
) -> Option<SqlMenuAction> {
    let mut request = None;
    let menu_id = editor.with("sql-context");
    let mut popup = egui::Popup::context_menu(response).id(menu_id);
    if std::mem::take(&mut tab.tools.open_context_menu) {
        let position = tab.tools.caret_anchor.unwrap_or(response.rect.left_top())
            .clamp(ui.clip_rect().min, ui.clip_rect().max);
        ui.data_mut(|data| data.insert_temp(menu_id, position));
        popup = popup.open_memory(Some(true.into()));
    } else if response.secondary_clicked() {
        ui.data_mut(|data| data.remove::<egui::Pos2>(menu_id));
    }
    if let Some(position) = ui.data(|data| data.get_temp::<egui::Pos2>(menu_id)) {
        popup = popup.at_position(position);
    }
    popup.show(|ui| {
        let selection = editor_tools::cursor_range(ui.ctx(), editor).filter(|r| !r.is_empty());
        for (label, cut) in [("Cut", true), ("Copy", false)] {
            if ui.add_enabled(selection.is_some(), egui::Button::new(label)).clicked()
                && let Some(range) = selection.clone()
            {
                let text = &tab.sql[editor_tools::char_to_byte(&tab.sql, range.start)
                    ..editor_tools::char_to_byte(&tab.sql, range.end)];
                ui.ctx().copy_text(text.to_owned());
                if cut {
                    let start = editor_tools::replace_selection(&mut tab.sql, range, "");
                    editor_tools::set_cursor(ui.ctx(), editor, start..start);
                }
                response.request_focus();
                ui.close();
            }
        }
        if ui.button("Paste").clicked() {
            response.request_focus();
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            ui.close();
        }
        if ui.button("Select All").clicked() {
            editor_tools::set_cursor(ui.ctx(), editor, 0..tab.sql.chars().count());
            response.request_focus();
            ui.close();
        }
        ui.separator();
        for label in ["Find…", "Find and Replace…"] {
            if ui.button(label).clicked() {
                tab.tools.find_open = true;
                ui.ctx().memory_mut(|memory| memory.request_focus(editor.with("find")));
                ui.close();
            }
        }
        if ui.button("Go to Line…").clicked() {
            tab.tools.goto = Some(String::new());
            ui.close();
        }
        if tab.kind.executable() {
            ui.separator();
            if ui.button("Format Code").clicked() {
                tab.sql = sql_engine::format_sql(&tab.sql, true, false);
                ui.close();
            }
            ui.menu_button("Refactor", |ui| {
                for (label, uncomment) in [("Comment Block", false), ("Uncomment Block", true)] {
                    if ui.button(label).clicked() {
                        let cursor = editor_tools::cursor_range(ui.ctx(), editor).unwrap_or_default();
                        let range = editor_tools::comment_lines(&mut tab.sql, cursor, uncomment);
                        editor_tools::set_cursor(ui.ctx(), editor, range);
                        response.request_focus();
                        ui.close();
                    }
                }
            });
            for (label, action) in [
                ("Describe Object", SqlMenuAction::Describe),
                ("Execute Statement", SqlMenuAction::Execute),
                ("Execute as Script", SqlMenuAction::Script),
                ("Explain Plan", SqlMenuAction::Explain),
            ] {
                if ui.button(label).clicked() {
                    request = Some(action);
                    ui.close();
                }
            }
            ui.separator();
            desktop_menu(ui, tab);
        }
    });
    request
}

impl VoadApp {
    pub(super) fn editor_desktop_menu(&mut self, ui: &mut egui::Ui) {
        desktop_menu(ui, &mut self.workspace.editor_tabs[self.workspace.active_editor_idx]);
    }

    pub(super) fn request_editor_close(&mut self, ctx: &egui::Context, ids: Vec<usize>) {
        if self.workspace.editor_tabs.iter().any(|tab| {
            ids.contains(&tab.id) && tab.sql != tab.tools.saved_sql
        }) {
            self.workspace.pending_editor_close = ids;
        } else {
            for id in ids {
                self.workspace.close(WindowId::Editor(id));
            }
        }
        ctx.request_repaint();
    }

    pub(super) fn render_editor_close_dialog(&mut self, ctx: &egui::Context) {
        if self.workspace.pending_editor_close.is_empty() {
            return;
        }
        let mut discard = false;
        let mut cancel = false;
        let response = egui::Modal::new(egui::Id::unique("confirm-close-editor")).show(ctx, |ui| {
            ui.heading("Close modified worksheet?");
            ui.label("Closing discards unsaved changes in the selected worksheets.");
            ui.horizontal(|ui| {
                discard = ui.button("Discard and Close").clicked();
                cancel = ui.button("Cancel").clicked();
            });
        });
        if discard {
            for id in std::mem::take(&mut self.workspace.pending_editor_close) {
                self.workspace.close(WindowId::Editor(id));
            }
            ctx.request_repaint();
        } else if cancel || response.should_close() {
            self.workspace.pending_editor_close.clear();
        }
    }

    fn editor_new_tab_menu(&mut self, ui: &mut egui::Ui) {
        for kind in [DocumentKind::Sql, DocumentKind::PlSql, DocumentKind::Text, DocumentKind::Hex] {
            if ui.button(format!("New {} tab", kind.label())).clicked() {
                self.workspace.open_editor("Editor", String::new());
                self.workspace.editor_tabs[self.workspace.active_editor_idx].kind = kind;
                ui.close();
            }
        }
    }

    fn editor_tab_menu(&mut self, ui: &mut egui::Ui, id: usize) {
        ui.menu_button("New Tab", |ui| self.editor_new_tab_menu(ui));
        ui.separator();
        for (label, include) in [
            ("Close Tab", Some(true)),
            ("Close All Tabs", None),
            ("Close All Other Tabs", Some(false)),
        ] {
            let targets: Vec<_> = self.workspace.editor_tabs.iter().filter(|tab| {
                include.is_none_or(|selected| (tab.id == id) == selected)
            }).map(|tab| tab.id).collect();
            if ui.add_enabled(!targets.is_empty(), egui::Button::new(label)).clicked() {
                self.request_editor_close(ui.ctx(), targets);
                ui.close();
                return;
            }
        }
        ui.separator();
        if ui.button("Rename Tab…").clicked()
            && let Some(tab) = self.workspace.editor_tabs.iter_mut().find(|tab| tab.id == id)
        {
            tab.tools.rename = Some(tab.title.clone());
            self.workspace.activate(WindowId::Editor(id));
            ui.close();
        }
    }

    fn render_results_header(&mut self, ui: &mut egui::Ui, index: usize) -> bool {
        let tab = &mut self.workspace.editor_tabs[index];
        let fill = theme::Palette::of(ui).chrome;
        egui::Frame::new().fill(fill).inner_margin(egui::Margin::symmetric(5, 0))
            .show(ui, |ui| ui.horizontal(|ui| {
                ui.add(egui::Label::new(egui::RichText::new(tab.bottom_tab.label()).font(theme::heading_font(12.)))
                    .sense(egui::Sense::click()))
                    .context_menu(|ui| desktop_menu(ui, tab));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("×").on_hover_text("Close Results").clicked() {
                        tab.tools.results_pane = ResultsPane::Hidden;
                        tab.tools.fullscreen_grid = false;
                        ui.ctx().request_repaint();
                    }
                    if ui.small_button("−").on_hover_text("Minimize Results").clicked() {
                        tab.tools.results_pane = ResultsPane::Collapsed;
                        tab.tools.fullscreen_grid = false;
                        ui.ctx().request_repaint();
                    }
                });
            }));
        tab.tools.results_pane != ResultsPane::Docked && !tab.tools.fullscreen_grid
    }
    pub(super) fn editor_id(&self) -> egui::Id {
        let editor = self
            .workspace
            .editor_tabs
            .get(self.workspace.active_editor_idx)
            .map(|tab| tab.id);
        egui::Id::unique(("sql_editor", self.active_session_id.as_deref(), editor))
    }

    fn editor_completion(&mut self, ctx: &egui::Context) {
        use crate::db::editor::{Scope, Suggestion, SuggestionKind};
        let index = self.workspace.active_editor_idx;
        let editor_id = self.editor_id();
        let schema = self.workspace.editor_schema.clone();
        let tab = &mut self.workspace.editor_tabs[index];
        let sql = tab.sql.clone();
        let caret =
            editor_tools::cursor_range(ctx, editor_id).map_or(sql.chars().count(), |r| r.end);
        let Some((range, prefix, scope)) = editor_tools::completion_request(&sql, caret, &schema)
        else {
            return;
        };
        let mut entries = if scope == Scope::Any {
            sql_engine::ORACLE_KEYWORDS
                .iter()
                .filter(|name| name.starts_with(&prefix))
                .map(|name| Suggestion {
                    name: (*name).into(),
                    kind: SuggestionKind::Keyword,
                    detail: "SQL".into(),
                })
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        tab.tools.completion_due = None;
        tab.tools.completion_token += 1;
        let token = tab.tools.completion_token;
        let Some(sid) = self.active_session_id.clone() else {
            tab.tools.completion = Some(editor_tools::Completion {
                range,
                entries,
                selected: 0,
            });
            return;
        };
        tab.tools.completion_loading = true;
        tab.tools.completion = Some(editor_tools::Completion {
            range: range.clone(),
            entries: entries.clone(),
            selected: 0,
        });
        let id = tab.id;
        let (sessions, tx, ctx) = (self.sessions.clone(), self.tx.clone(), ctx.clone());
        self.rt.spawn(async move {
            let result = async {
                let live = sessions.get(&sid).await?;
                entries.extend(
                    live.backend
                        .editor_suggestions(&schema, &prefix, &scope)
                        .await?,
                );
                entries.sort_by(|a, b| a.name.cmp(&b.name).then(a.kind.cmp(&b.kind)));
                entries.dedup_by(|a, b| a.name == b.name);
                Ok::<_, anyhow::Error>(entries)
            }
            .await
            .map_err(|error| error.to_string());
            let _ = tx.send(AsyncMsg::Workspace(
                sid,
                WorkspaceMsg::EditorCompletion(id, sql, range, token, result),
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

    pub(super) fn cancel_active_editor(&mut self) {
        let id = self.workspace.editor_tabs[self.workspace.active_editor_idx].id;
        self.workspace.query_viewer.cancel_editor(id);
        self.workspace.status_text = "Cancel pending, please wait…".into();
    }

    fn editor_save_file(&mut self) {
        let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
        if let Some(path) = &tab.tools.file_path {
            match editor_tools::save_document(path, &tab.sql, tab.kind == DocumentKind::Hex) {
                Ok(()) => {
                    tab.tools.saved_sql = tab.sql.clone();
                    self.workspace.status_text = "SQL file saved.".into();
                }
                Err(e) => self.workspace.status_text = e.to_string(),
            }
        } else {
            tab.tools.file_dialog = Some((true, String::new()));
        }
    }

    fn editor_save_all(&mut self) {
        let workspace = &mut self.workspace;
        workspace.pending_editor_saves.clear();
        for tab in &mut workspace.editor_tabs {
            if tab.sql == tab.tools.saved_sql { continue; }
            if let Some(path) = &tab.tools.file_path {
                match editor_tools::save_document(path, &tab.sql, tab.kind == DocumentKind::Hex) {
                    Ok(()) => tab.tools.saved_sql.clone_from(&tab.sql),
                    Err(error) => workspace.status_text = format!("Could not save {path}. {error}"),
                }
            } else {
                workspace.pending_editor_saves.push_back(tab.id);
            }
        }
    }

    fn editor_shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, Modifiers};
        if self.show_login_modal || self.workspace.show_recall_modal
            || !self.workspace.pending_editor_close.is_empty() {
            return;
        }
        let key = |modifiers, key| {
            ctx.input_mut(|input| {
                let before = input.events.len();
                input.events.retain(|event| !matches!(event, egui::Event::Key {
                    key: pressed, pressed: true, modifiers: actual, ..
                } if *pressed == key && actual.matches_exact(modifiers)));
                input.events.len() < before
            })
        };
        let index = self.workspace.active_editor_idx;
        let editor_id = self.editor_id();
        let tab = &mut self.workspace.editor_tabs[index];
        if let Some(popup) = &mut tab.tools.completion {
            if !popup.entries.is_empty() {
                let count = popup.entries.len();
                if key(Modifiers::NONE, Key::ArrowDown) {
                    popup.selected = (popup.selected + 1).min(count - 1);
                }
                if key(Modifiers::NONE, Key::ArrowUp) {
                    popup.selected = popup.selected.saturating_sub(1);
                }
                if key(Modifiers::NONE, Key::PageDown) {
                    popup.selected = (popup.selected + 12).min(count - 1);
                }
                if key(Modifiers::NONE, Key::PageUp) {
                    popup.selected = popup.selected.saturating_sub(12);
                }
                if key(Modifiers::NONE, Key::Enter) || key(Modifiers::NONE, Key::Tab) {
                    let item = &popup.entries[popup.selected];
                    let value = completion_insert(item);
                    let pos =
                        editor_tools::replace_selection(&mut tab.sql, popup.range.clone(), &value);
                    tab.tools.completion = None;
                    tab.tools.completion_token += 1;
                    editor_tools::set_cursor(ctx, editor_id, pos..pos);
                    return;
                }
            }
        }
        if key(Modifiers::NONE, Key::F9) {
            self.run_statement(ctx);
        }
        if key(Modifiers::CTRL, Key::Enter) || key(Modifiers::SHIFT, Key::F9) {
            let tab = &self.workspace.editor_tabs[index];
            if tab.kind.executable() {
                let sql = editor_tools::snippet_at_cursor(
                    &tab.sql,
                    editor_tools::cursor_range(ctx, self.editor_id()),
                );
                if !sql.trim().is_empty() {
                    let bindings = editor_tools::bind_inputs(&sql);
                    if bindings.is_empty() {
                        self.launch_editor_job(ctx, sql, vec![], false, Default::default());
                    } else {
                        self.workspace.editor_tabs[index].tools.bind_dialog = Some((sql, bindings));
                    }
                }
            }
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
        if key(Modifiers::CTRL, Key::Space) || key(Modifiers::CTRL, Key::T)
            || key(Modifiers::CTRL, Key::Period) {
            self.editor_completion(ctx);
        }
        if key(Modifiers::NONE, Key::Escape) {
            let tab = &mut self.workspace.editor_tabs[index];
            if tab.tools.completion.take().is_some() {
                tab.tools.completion_due = None;
                tab.tools.completion_token += 1;
                tab.tools.completion_loading = false;
            } else if self.workspace.query_viewer.is_running(tab.id) {
                self.cancel_active_editor();
            }
        }
        if key(Modifiers::CTRL, Key::S) {
            self.editor_save_file();
        }
        if key(Modifiers::CTRL, Key::O) {
            self.workspace.editor_tabs[index].tools.file_dialog = Some((false, String::new()));
        }
        if key(Modifiers::CTRL | Modifiers::SHIFT, Key::S) {
            let tools = &mut self.workspace.editor_tabs[index].tools;
            tools.file_dialog = Some((true, tools.file_path.clone().unwrap_or_default()));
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
        let previous_editor = key(Modifiers::CTRL | Modifiers::SHIFT, Key::Tab);
        if previous_editor || key(Modifiers::CTRL, Key::Tab) {
            let tabs = &self.workspace.editor_tabs;
            let offset = if previous_editor { tabs.len() - 1 } else { 1 };
            let id = tabs[(index + offset) % tabs.len()].id;
            self.workspace.activate(WindowId::Editor(id));
            ctx.memory_mut(|memory| memory.request_focus(self.editor_id()));
            return;
        }
        let editor_id = self.editor_id();
        let tab = &mut self.workspace.editor_tabs[index];
        if key(Modifiers::SHIFT, Key::F2) {
            tab.tools.fullscreen_grid = !tab.tools.fullscreen_grid;
            tab.tools.fullscreen = false;
        }
        if key(Modifiers::NONE, Key::F2) {
            tab.tools.fullscreen = !tab.tools.fullscreen;
            tab.tools.fullscreen_grid = false;
        }
        if key(Modifiers::NONE, Key::F6) {
            if ctx.memory(|memory| memory.has_focus(editor_id)) {
                if tab.kind.executable() {
                    tab.tools.results_pane = ResultsPane::Docked;
                    tab.tools.fullscreen = false;
                    tab.tools.focus_results = true;
                }
            } else {
                tab.tools.fullscreen_grid = false;
                ctx.memory_mut(|memory| memory.request_focus(editor_id));
            }
        }
        if key(Modifiers::CTRL, Key::G) {
            tab.tools.goto = Some(String::new());
        }
        let uncomment = key(Modifiers::CTRL | Modifiers::SHIFT, Key::B);
        if tab.kind.executable() && (uncomment || key(Modifiers::CTRL, Key::B)) {
            let cursor = editor_tools::cursor_range(ctx, editor_id).unwrap_or_default();
            let range = editor_tools::comment_lines(&mut tab.sql, cursor, uncomment);
            editor_tools::set_cursor(ctx, editor_id, range);
        }
        if tab.kind.executable() && key(Modifiers::CTRL, Key::M) {
            tab.sql = sql_engine::make_code(&tab.sql, "plsql");
        }
        if tab.kind.executable() && key(Modifiers::CTRL, Key::P) {
            tab.sql = sql_engine::strip_code(&tab.sql);
        }

        if key(Modifiers::CTRL | Modifiers::SHIFT, Key::F) {
            tab.sql = sql_engine::format_sql(&tab.sql, true, false);
        } else if key(Modifiers::CTRL, Key::F) || key(Modifiers::CTRL, Key::R) {
            tab.tools.find_open = true;
            ctx.memory_mut(|memory| memory.request_focus(editor_id.with("find")));
        }
        let backwards = key(Modifiers::SHIFT, Key::F3);
        if backwards || key(Modifiers::NONE, Key::F3) {
            if let Some(pattern) = editor_tools::find_pattern(&tab.tools.find, tab.tools.match_case)
            {
                let cursor = editor_tools::cursor_range(ctx, editor_id).unwrap_or_default();
                let found = if backwards {
                    editor_tools::find_previous(&tab.sql, &pattern, cursor.start)
                } else {
                    editor_tools::find_next(&tab.sql, &pattern, cursor.end)
                };
                if let Some(range) = found {
                    editor_tools::set_cursor(ctx, editor_id, range);
                } else {
                    self.workspace.status_text = "No matches found.".into();
                }
            } else {
                tab.tools.find_open = true;
                ctx.memory_mut(|memory| memory.request_focus(editor_id.with("find")));
            }
        }
        if key(Modifiers::NONE, Key::F10) && ctx.memory(|memory| memory.has_focus(editor_id)) {
            tab.tools.open_context_menu = true;
        }
        let previous_result = key(Modifiers::CTRL | Modifiers::ALT, Key::PageUp);
        if tab.kind.executable()
            && (previous_result || key(Modifiers::CTRL | Modifiers::ALT, Key::PageDown))
        {
            let choices = EditorBottomTab::ALL;
            let index = choices.iter().position(|&pane| pane == tab.bottom_tab).unwrap_or_default();
            let offset = if previous_result { choices.len() - 1 } else { 1 };
            tab.bottom_tab = choices[(index + offset) % choices.len()];
            tab.tools.results_pane = ResultsPane::Docked;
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
            ui.add(egui::TextEdit::singleline(&mut tab.tools.find)
                .id(editor_id.with("find")).desired_width(128.).hint_text("Find"));
            ui.add(egui::TextEdit::singleline(&mut tab.tools.replace)
                .desired_width(128.).hint_text("Replace with"));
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
            if ui.button("Find Previous").clicked()
                && let Some(range) = pattern.as_ref().and_then(|pattern| {
                    editor_tools::find_previous(&tab.sql, pattern, cursor.start)
                })
            {
                editor_tools::set_cursor(ctx, editor_id, range);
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
        let tab_idx = self.workspace.active_editor_idx;
        let has_sql = self.workspace.editor_tabs[tab_idx].kind.executable();
        let running = self
            .workspace
            .query_viewer
            .is_running(self.workspace.editor_tabs[tab_idx].id);
        let mut close_tab = None;
        let mut next_connection = None;
        let compact = ui.available_width() < 740.;
        egui::ScrollArea::horizontal().id_salt("editor-file-actions").show(ui, |ui| ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            if toad_icons::split_button(ui, toad_icons::ED_CONNECTION, "Connection", true, |ui| {
                let picked = self.active_sessions.iter().find_map(|session| {
                    ui.selectable_label(self.active_session_id.as_deref() == Some(&session.session_id),
                        format!("{}@{}", session.user, session.database)).clicked()
                        .then(|| (session.session_id.clone(), session.current_schema.clone()))
                });
                if picked.is_some() {
                    next_connection = picked;
                    ui.close();
                }
            }).clicked() {
                self.show_login_modal = true;
            }
            ui.separator();
            if toad_icons::split_button(ui, toad_icons::ED_SQL, "New SQL Tab (Ctrl+N)", true, |ui| {
                self.editor_new_tab_menu(ui);
            }).clicked() {
                self.workspace.open_editor("Editor", String::new());
            }
            if toad_icons::icon_btn(ui, toad_icons::ED_NEW_PLSQL, "New PL/SQL Tab").clicked() {
                self.workspace.open_editor("Editor", String::new());
                self.workspace.editor_tabs[self.workspace.active_editor_idx].kind = DocumentKind::PlSql;
            }
            let tab = &self.workspace.editor_tabs[self.workspace.active_editor_idx];
            let tab_idle = !self.workspace.query_viewer.is_running(tab.id);
            if toad_icons::toolbar_button(ui, toad_icons::ED_CLOSE_TAB, "Close Tab", tab_idle).clicked() {
                close_tab = Some(tab.id);
            }
            ui.separator();
            if toad_icons::split_button(ui, toad_icons::ED_OPEN, "Open File", true, |ui| {
                if ui.button("Open File…").clicked() {
                    self.workspace.editor_tabs[self.workspace.active_editor_idx].tools.file_dialog = Some((false, String::new()));
                    ui.close();
                }
                let mut activate = None;
                for tab in &self.workspace.editor_tabs {
                    if let Some(path) = &tab.tools.file_path && ui.button(path).clicked() {
                        activate = Some(tab.id);
                        ui.close();
                    }
                }
                if let Some(id) = activate { self.workspace.activate(WindowId::Editor(id)); }
            }).clicked() {
                self.workspace.editor_tabs[self.workspace.active_editor_idx]
                    .tools
                    .file_dialog = Some((false, String::new()));
            }
            if toad_icons::icon_btn(ui, toad_icons::ED_SAVE, "Save SQL file (Ctrl+S)").clicked() {
                self.editor_save_file();
            }
            if toad_icons::icon_btn(ui, toad_icons::ED_SAVE_AS, "Save As").clicked() {
                let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
                tab.tools.file_dialog = Some((true, tab.tools.file_path.clone().unwrap_or_default()));
            }
            let dirty = self.workspace.editor_tabs.iter().any(|tab| tab.sql != tab.tools.saved_sql);
            if toad_icons::toolbar_button(ui, toad_icons::ED_SAVE_ALL, "Save All", dirty).clicked() {
                self.editor_save_all();
            }
            ui.separator();
            let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
            let can_reload = tab.tools.file_path.is_some() && tab.sql == tab.tools.saved_sql;
            if toad_icons::toolbar_button(ui, toad_icons::ED_RELOAD_FILE, "Reload File", can_reload).clicked()
                && let Some(path) = &tab.tools.file_path
            {
                self.workspace.status_text = match editor_tools::load_document(path, tab.kind == DocumentKind::Hex) {
                    Ok(sql) => {
                        tab.tools.saved_sql = sql.clone();
                        tab.sql = sql;
                        "File reloaded.".into()
                    }
                    Err(error) => error.to_string(),
                };
            }
            ui.separator();
            if toad_icons::split_button(ui, toad_icons::FORMAT, "Format SQL (Ctrl+Shift+F)", has_sql, |ui| {
                for (label, case) in [("UPPERCASE", "upper"), ("lowercase", "lower")] {
                    if ui.button(label).clicked() {
                        let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
                        tab.sql = sql_engine::transform_case(&tab.sql, case);
                        ui.close();
                    }
                }
            }).clicked() {
                let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
                tab.sql = sql_engine::format_sql(&tab.sql, true, false);
            }
            if toad_icons::split_button(ui, toad_icons::ED_MAKE_CODE, "Make Code Statement", has_sql, |ui| {
                for language in ["PLSQL", "Python", "Rust", "Java"] {
                    if ui.button(language).clicked() {
                        let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
                        tab.sql = sql_engine::make_code(&tab.sql, language);
                        ui.close();
                    }
                }
            }).clicked() {
                let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
                tab.sql = sql_engine::make_code(&tab.sql, "plsql");
            }
            if toad_icons::toolbar_button(ui, toad_icons::ED_STRIP_CODE, "Strip Code Statement", has_sql).clicked() {
                let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
                tab.sql = sql_engine::strip_code(&tab.sql);
            }
            if toad_icons::icon_btn(ui, toad_icons::RECALL, "SQL Recall (F8)").clicked() {
                self.recall_items = self.store.list_sql_recall(false, None).unwrap_or_default();
                self.workspace.show_recall_modal = true;
            }
            if toad_icons::icon_btn(ui, toad_icons::ANALYZE, "Analyze Code").clicked() {
                let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
                tab.last_analysis = Some(sql_engine::analyze_code(&tab.sql));
                tab.bottom_tab = EditorBottomTab::CodeAnalysis;
                tab.tools.results_pane = ResultsPane::Docked;
                tab.tools.fullscreen = false;
            }
            egui::ComboBox::from_id_salt("editor_recent_sql")
                .selected_text("Top 20")
                .width(if compact { 76. } else { 95. })
                .show_ui(ui, |ui| {
                    let recent = self.store.list_sql_recall(false, None).unwrap_or_default();
                    if recent.is_empty() {
                        ui.label("No SQL in history.");
                    }
                    for stmt in recent.iter().take(20) {
                        let label = stmt
                            .name
                            .as_deref()
                            .unwrap_or_else(|| stmt.sql.lines().next().unwrap_or_default());
                        if ui.selectable_label(false, label).clicked() {
                            self.workspace.editor_tabs[self.workspace.active_editor_idx].sql =
                                stmt.sql.clone();
                            ui.close();
                        }
                    }
                });
            let mut selected_schema = self.workspace.editor_schema.clone();
            egui::ComboBox::from_id_salt("editor_schema_cb")
                .selected_text(&selected_schema)
                .width(if compact { 100. } else { 130. })
                .show_ui(ui, |ui| {
                    let login = self
                        .active_session()
                        .map(|session| session.user.as_str())
                        .unwrap_or_default();
                    ui.strong("Logon Schema");
                    ui.selectable_value(&mut selected_schema, login.to_string(), login);
                    ui.separator();
                    ui.strong("Other Schemas");
                    for sc in self
                        .workspace
                        .schemas
                        .iter()
                        .filter(|sc| !sc.eq_ignore_ascii_case(login))
                    {
                        ui.selectable_value(&mut selected_schema, sc.clone(), sc);
                    }
                });
            if selected_schema != self.workspace.editor_schema {
                self.workspace.editor_schema = selected_schema.clone();
                if let Some(sid) = self.active_session_id.clone() {
                    let (sessions, tx, ctx) = (self.sessions.clone(), self.tx.clone(), ctx.clone());
                    self.rt.spawn(async move {
                        if let Ok(live) = sessions.get(&sid).await {
                            let msg = match live.backend.set_current_schema(&selected_schema).await
                            {
                                Ok(()) => {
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
        }));
        if let Some((id, schema)) = next_connection {
            self.select_connection(Some(id), &schema);
            ctx.request_repaint();
            return;
        }
        if let Some(id) = close_tab {
            self.request_editor_close(ctx, vec![id]);
            return;
        }
        ui.add(egui::Separator::default().spacing(1.));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            let ready = !running && has_sql;
            if toad_icons::split_button(ui, toad_icons::RUN_STMT, "Execute Statement (F9)", ready, |ui| {
                if ui.button("Execute Statement (F9)").clicked() { self.run_statement(ctx); ui.close(); }
                if ui.button("Explain Plan (Ctrl+E)").clicked() { self.run_explain(ctx); ui.close(); }
                ui.checkbox(&mut self.workspace.query_viewer.threaded, "Execute read queries in threads");
            }).clicked() { self.run_statement(ctx); }
            if toad_icons::split_button(ui, toad_icons::ED_STOP, "Cancel Query (Esc)", running, |ui| {
                if ui.button("Cancel Query").clicked() { self.cancel_active_editor(); ui.close(); }
                if ui.button("Query Viewer").clicked() {
                    self.workspace.editor_tabs[self.workspace.active_editor_idx].bottom_tab = EditorBottomTab::QueryViewer;
                    self.workspace.editor_tabs[self.workspace.active_editor_idx].tools.results_pane = ResultsPane::Docked;
                    ui.close();
                }
            }).clicked() { self.cancel_active_editor(); }
            ui.separator();
            if toad_icons::split_button(ui, toad_icons::RUN_SCRIPT, "Execute Script (F5)", ready, |ui| {
                if ui.button("Execute Script (F5)").clicked() { self.run_script(ctx); ui.close(); }
                if ui.button("Script Output").clicked() {
                    self.workspace.editor_tabs[self.workspace.active_editor_idx].bottom_tab = EditorBottomTab::ScriptOutput;
                    self.workspace.editor_tabs[self.workspace.active_editor_idx].tools.results_pane = ResultsPane::Docked;
                    ui.close();
                }
            }).clicked() { self.run_script(ctx); }
            ui.separator();
            if toad_icons::toolbar_button(ui, toad_icons::EXPLAIN_PLAN, "Explain Plan (Ctrl+E)", ready).clicked() {
                self.run_explain(ctx);
            }
            ui.separator();
            if toad_icons::icon_btn(ui, toad_icons::ED_QUERY_VIEWER, "Query Viewer").clicked() {
                let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
                tab.bottom_tab = EditorBottomTab::QueryViewer;
                tab.tools.results_pane = ResultsPane::Docked;
                tab.tools.fullscreen = false;
            }
        });
        if let Some((status, elapsed)) = self
            .workspace
            .query_viewer
            .editor_status(self.workspace.editor_tabs[self.workspace.active_editor_idx].id)
        {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(format!("{status} · {:.1} s", elapsed as f64 / 1000.));
            });
            ctx.request_repaint_after(Duration::from_millis(150));
        }
        ui.separator();
        if !fullscreen {
            egui::ScrollArea::horizontal().id_salt("worksheet-tabs").show(ui, |ui| ui.horizontal(|ui| {
                let active = self.workspace.editor_tabs[self.workspace.active_editor_idx].id;
                let tabs = self
                    .workspace
                    .editor_tabs
                    .iter()
                    .map(|tab| (tab.id, tab.title.clone(), tab.sql != tab.tools.saved_sql))
                    .collect::<Vec<_>>();
                for (id, title, modified) in tabs {
                    let label = if modified {
                        format!("{title} *")
                    } else {
                        title
                    };
                    let response = toad_icons::icon_text_btn(ui, toad_icons::ED_SQL, &label, id == active);
                    if response.clicked() {
                        self.workspace.activate(WindowId::Editor(id));
                    }
                    response.context_menu(|ui| self.editor_tab_menu(ui, id));
                    if self.workspace.editor_tabs.len() > 1
                        && ui
                            .small_button("×")
                            .on_hover_text("Close Editor tab")
                            .clicked()
                    {
                        self.request_editor_close(ctx, vec![id]);
                    }
                }
                if ui.small_button("+").on_hover_text("New SQL tab").clicked() {
                    self.workspace.open_editor("Editor", String::new());
                }
            }));
            if self.workspace.view() != Some(ActiveView::Editor) {
                ctx.request_repaint();
                return;
            }
            ui.separator();
        }

        self.render_editor_find(ctx, ui);
        let tab_idx = self.workspace.active_editor_idx;
        let tab = &mut self.workspace.editor_tabs[tab_idx];
        let has_sql = tab.kind.executable();
        let fullscreen = tab.tools.fullscreen;
        let full_grid = tab.tools.fullscreen_grid;
        let results_visible = has_sql && !fullscreen
            && (full_grid || tab.tools.results_pane == ResultsPane::Docked);
        if has_sql && !fullscreen && !full_grid && tab.tools.results_pane == ResultsPane::Collapsed {
            egui::Panel::right("editor_results_rail").exact_size(29.).show(ui, |ui| {
                if pane_rail(ui, tab.bottom_tab.icon(), tab.bottom_tab.label(), "Restore Results") {
                    tab.tools.results_pane = ResultsPane::Docked;
                    ctx.request_repaint();
                }
            });
        }
        if !fullscreen && !full_grid && !tab.tools.navigator_open {
            egui::Panel::left("editor_navigator_rail").exact_size(28.).show(ui, |ui| {
                if pane_rail(ui, toad_icons::ED_NAV, "Navigator", "Show Navigator") {
                    tab.tools.navigator_open = true;
                }
            });
        }
        if !fullscreen
            && self.workspace.editor_tabs[self.workspace.active_editor_idx]
                .tools
                .navigator_open
        {
            egui::Panel::left("editor_nav_panel")
                .resizable(true)
                .default_size(190.0)
                .size_range(110.0..=(ui.available_width() * 0.37).max(110.))
                .show(ui, |ui| {
                    let editor_id = self.editor_id();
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
                        if ui.small_button("×").on_hover_text("Hide Navigator").clicked() {
                            self.workspace.editor_tabs[tab_idx].tools.navigator_open = false;
                        }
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
                                    ui.weak("No objects detected yet.");
                                } else {
                                    for n in nav {
                                        if ui.add(egui::Button::new(format!("{} · {}", n.name, n.line))
                                            .frame_when_inactive(false)).on_hover_text(n.kind).clicked()
                                            && let Some(position) = editor_tools::goto_line(sql, n.line)
                                        {
                                            editor_tools::set_cursor(ctx, editor_id, position..position);
                                            ctx.memory_mut(|memory| memory.request_focus(editor_id));
                                        }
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
            let mut action = None;
            let split_height = (ui.available_height() * 0.52).max(48.);
            let split_max = (ui.available_height() - 158.).max(38.);
            let split_name = egui::IdSalt::new("editor_statement_split");
            let split = egui::Panel::top(split_name).resizable(true)
                .default_size(split_height.min(split_max)).size_range(38.0..=split_max);
            if std::mem::take(&mut self.workspace.editor_tabs[tab_idx].tools.reset_split) {
                ctx.data_mut(|data| data.remove::<egui::containers::panel::PanelState>(ui.scope_id().with_salt(split_name)));
            }
            let mut render_text=|ui:&mut egui::Ui| {
                let editor_h=ui.available_height().max(30.);
                let editor_width = ui.available_width();
                egui::ScrollArea::both().id_salt("sql_editor_scroll").max_height(editor_h)
                    .min_scrolled_height(editor_h).auto_shrink([false,false]).show(ui,|ui|{
                ui.horizontal_top(|ui|{
                    let tab=&mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
                    let dark=ui.visuals().dark_mode;
                    let palette = theme::Palette::of(ui);
                    let font = egui::FontId::monospace(13.);
                    let gutter_width = 46.;
                    let (mut gutter, _) = ui.allocate_exact_size(
                        egui::vec2(gutter_width, editor_h),
                        egui::Sense::hover(),
                    );
                    let executable = tab.kind.executable();
                    let mut syntax = |ui: &egui::Ui, text: &dyn egui::TextBuffer, _wrap: f32| {
                        ui.fonts_mut(|fonts| {
                            if executable {
                                fonts.layout_job(editor_grid::sql_colors(text.as_str(), dark))
                            } else {
                                fonts.layout_no_wrap(text.as_str().to_owned(), font.clone(), palette.text)
                            }
                        })
                    };
                    let edit = egui::TextEdit::multiline(&mut tab.sql)
                        .id(editor_id)
                        .code_editor()
                        .lock_focus(true)
                        .desired_width((editor_width - gutter_width - ui.spacing().item_spacing.x - 12.).max(80.))
                        .min_size(egui::vec2(0., (editor_h - 6.).max(24.)))
                        .layouter(&mut syntax)
                        .background_color(palette.content)
                        .show(ui);
                    let caret = edit.cursor_range.map(|range| {
                        edit.galley.pos_from_cursor(range.primary).translate(edit.galley_pos.to_vec2())
                    });
                    tab.tools.caret_anchor = caret.map(|rect| rect.left_bottom());
                    gutter.max.y = gutter.max.y.max(edit.response.rect.bottom());
                    let gutter_clip = gutter.intersect(ui.clip_rect());
                    let painter = ui.painter_at(gutter_clip);
                    painter.rect_filled(gutter_clip, 0., palette.gutter);
                    painter.vline(gutter.right() - 0.5, gutter_clip.y_range(), egui::Stroke::new(1., palette.border));
                    let rows = &edit.galley.rows;
                    let first = rows.partition_point(|row| row.rect().bottom() + edit.galley_pos.y < gutter_clip.top());
                    for (index, row) in rows.iter().enumerate().skip(first) {
                        let rect = row.rect().translate(edit.galley_pos.to_vec2());
                        if rect.top() > gutter_clip.bottom() {
                            break;
                        }
                        let active = caret.is_some_and(|caret| rect.y_range().contains(caret.center().y));
                        let color = if active { palette.focus } else { palette.muted_text };
                        if active {
                            let band = egui::Rect::from_x_y_ranges(gutter.x_range(), rect.y_range());
                            painter.rect_filled(band, 0., palette.selection);
                        }
                        painter.text(
                            egui::pos2(gutter.right() - 6., rect.center().y),
                            egui::Align2::RIGHT_CENTER,
                            (index + 1).to_string(),
                            font.clone(),
                            color,
                        );
                    }
                    let clip = edit.text_clip_rect.intersect(ui.clip_rect());
                    let guide = edit.galley_pos.x + 81. * ui.fonts_mut(|fonts| fonts.glyph_width(&font, 'M'));
                    if clip.x_range().contains(guide) {
                        ui.painter_at(clip).vline(guide, clip.y_range(), egui::Stroke::new(1., palette.border));
                    }
                    if edit.response.changed() && tab.kind.executable() {
                        tab.tools.completion=None;
                        tab.tools.completion_token+=1;
                        tab.tools.completion_loading=false;
                        let automatic=edit.cursor_range.is_some_and(|cursor| {
                            editor_tools::completion_request(&tab.sql,cursor.primary.index.0,&self.workspace.editor_schema)
                                .is_some_and(|(_,prefix,scope)| !prefix.chars().next().is_some_and(|c|c.is_ascii_digit())
                                    && (!prefix.is_empty() || scope!=crate::db::editor::Scope::Any))
                        });
                        tab.tools.completion_due=automatic.then(||Instant::now()+Duration::from_millis(1500));
                    }
                    action = editor_context_menu(ui, &edit.response, tab, editor_id);
                    tab.tools.completion_due.is_some_and(|due|Instant::now()>=due)&&edit.response.has_focus()
                }).inner
                }).inner
            };
            let result=if full_grid && results_visible {false} else if !results_visible {render_text(ui)} else {
                split.show(ui,render_text).inner
            };
            match action {
                Some(SqlMenuAction::Execute) => self.run_statement(ctx),
                Some(SqlMenuAction::Script) => self.run_script(ctx),
                Some(SqlMenuAction::Explain) => self.run_explain(ctx),
                Some(SqlMenuAction::Describe) => self.describe_editor_selection(ctx),
                None => {}
            }
            if result {
                self.workspace.editor_tabs[self.workspace.active_editor_idx].tools.completion_due=None;
                self.editor_completion(ctx);
            } else if let Some(due)=self.workspace.editor_tabs[self.workspace.active_editor_idx].tools.completion_due {
                let wait=due.saturating_duration_since(Instant::now());
                if !wait.is_zero(){ctx.request_repaint_after(wait);}
            }

            if !results_visible { return; }

            let tab_idx = self.workspace.active_editor_idx;
            if self.render_results_header(ui, tab_idx) { return; }
            egui::ScrollArea::horizontal().id_salt("editor-results-tabs").show(ui, |ui| ui.horizontal(|ui|{
                let tab=&mut self.workspace.editor_tabs[tab_idx];
                for item in EditorBottomTab::ALL {
                    let label = if item == EditorBottomTab::DbmsOutput && !tab.tools.dbms_output_enabled {
                        "DBMS Output (disabled)"
                    } else {
                        item.label()
                    };
                    let response = toad_icons::icon_text_btn(ui,item.icon(),label,tab.bottom_tab==item);
                    if tab.bottom_tab==item && tab.bottom_tab!=EditorBottomTab::DataGrid
                        && std::mem::take(&mut tab.tools.focus_results)
                    {
                        response.request_focus();
                    }
                    if response.clicked(){tab.bottom_tab=item;}
                }
            }));
            ui.separator();
            let active_bottom=self.workspace.editor_tabs[tab_idx].bottom_tab;
            if active_bottom==EditorBottomTab::DataGrid {
                let height=ui.available_height();
                let editable=!running&&self.active_session().is_some_and(|session|!session.read_only);
                let tab = &mut self.workspace.editor_tabs[tab_idx];
                if height < 105. {
                    egui::ScrollArea::vertical()
                        .id_salt("compact-grid-pane")
                        .auto_shrink([false, false])
                        .show(ui, |ui| editor_grid::render(ui, tab, 105., editable));
                } else {
                    editor_grid::render(ui, tab, height, editable);
                }
                return;
            }
            if active_bottom==EditorBottomTab::QueryViewer {
                if let Some(editor)=self.workspace.query_viewer.render(ctx,ui) {self.workspace.activate(WindowId::Editor(editor));}
                return;
            }
            egui::ScrollArea::both().id_salt("editor_bottom_scroll").show(ui,|ui|match active_bottom {
                    EditorBottomTab::DataGrid|EditorBottomTab::QueryViewer=>{},
                    EditorBottomTab::Messages => {
                        for m in &self.workspace.editor_tabs[tab_idx].messages {
                            let color = if m.contains("ERROR") {
                                ui.visuals().error_fg_color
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
                            let cols = ["ID", "Operation", "Options", "Object", "Cost", "Rows"].map(String::from);
                            let rows = ep.nodes.iter().map(|node| vec![
                                serde_json::json!(node.id),
                                serde_json::json!(format!("{}{}", "  ".repeat(node.depth), node.operation)),
                                serde_json::json!(node.options), serde_json::json!(node.object_name),
                                serde_json::json!(node.cost), serde_json::json!(node.cardinality),
                            ]).collect::<Vec<_>>();
                            render_toad_grid(ui, "xplan_grid", &cols, &rows, &mut self.workspace.grid_sorts, None);
                        } else {
                            ui.weak("Click Explain Plan (Ctrl+E) to inspect query plan.");
                        }
                    }
                    EditorBottomTab::ScriptOutput => {
                        let tab=&mut self.workspace.editor_tabs[tab_idx];
                        ui.horizontal(|ui| {for (i, label) in ["Output","Errors","Grids","Environment"].into_iter().enumerate(){
                            ui.selectable_value(&mut tab.tools.script_tab,i,label);
                        }});
                        if let Some(report)=&mut tab.last_script {match tab.tools.script_tab {
                            0=>{ ui.monospace(&report.script_output); },
                            1=>{ for entry in report.statements.iter().filter(|entry|!entry.ok) {
                                if ui.button(&entry.message).clicked() && let Some(i)=editor_tools::goto_line(&tab.sql,entry.index) {
                                    editor_tools::set_cursor(ctx,editor_id,i..i);
                                }
                            }},
                            2=>{for entry in report.statements.iter().filter(|entry|!entry.columns.is_empty()){
                                ui.collapsing(format!("Line {} · {} rows",entry.index,entry.row_count),|ui|{
                                    let cols=entry.columns.iter().map(|col|col.name.clone()).collect::<Vec<_>>();
                                    render_toad_grid(ui,&format!("script_{}",entry.index),&cols,&entry.rows,&mut self.workspace.grid_sorts,None);
                                });
                            }},
                            _=>{
                                let rows = report.environment.iter().map(|(name, value)| {
                                    vec![serde_json::json!(name), serde_json::json!(value)]
                                }).collect::<Vec<_>>();
                                render_toad_grid(ui, "script_environment", &["Variable".into(), "Value".into()], &rows, &mut self.workspace.grid_sorts, None);
                            }
                        }}
                    }
                    EditorBottomTab::AutoTrace => {
                        let tools=&mut self.workspace.editor_tabs[tab_idx].tools;
                        ui.checkbox(&mut tools.trace_enabled,"Auto Trace enabled");
                        if let Some(qr) = &self.workspace.editor_tabs[tab_idx].last_query {
                            let rows = qr.auto_trace.iter().map(|stat| {
                                vec![serde_json::json!(stat.name), serde_json::json!(stat.value)]
                            }).collect::<Vec<_>>();
                            render_toad_grid(ui, "autotrace_grid", &["Statistic".into(), "Value".into()], &rows, &mut self.workspace.grid_sorts, None);
                        } else {
                            ui.weak("No Auto Trace stats yet.");
                        }
                    }
                    EditorBottomTab::DbmsOutput => {
                        ui.checkbox(&mut self.workspace.editor_tabs[tab_idx].tools.dbms_output_enabled,"Enabled");
                        if let Some(qr) = &self.workspace.editor_tabs[tab_idx].last_query {
                            if qr.dbms_output.is_empty() {
                                ui.weak("(No DBMS_OUTPUT lines)");
                            } else {
                                for line in &qr.dbms_output {
                                    ui.monospace(line);
                                }
                            }
                        } else {
                            ui.weak("(No DBMS_OUTPUT lines)");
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
                            let rows = rep.violations.iter().map(|item| vec![
                                serde_json::json!(item.rule_id), serde_json::json!(item.severity),
                                serde_json::json!(item.line), serde_json::json!(item.message),
                            ]).collect::<Vec<_>>();
                            render_toad_grid(ui, "ca_grid", &["Rule".into(), "Severity".into(), "Line".into(), "Message".into()], &rows, &mut self.workspace.grid_sorts, None);
                        } else {
                            ui.weak("Click Analyze Code to run Rule Universe checks.");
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
        if self.workspace.editor_tabs[self.workspace.active_editor_idx].tools.file_dialog.is_none() {
            while let Some(id) = self.workspace.pending_editor_saves.pop_front() {
                if let Some(tab) = self.workspace.editor_tabs.iter_mut().find(|tab| tab.id == id) {
                    tab.tools.file_dialog = Some((true, String::new()));
                    self.workspace.activate(WindowId::Editor(id));
                    break;
                }
            }
        }
        self.render_grid_draft(ctx);
        let editor_id = self.editor_id();
        let label = self
            .active_session()
            .map(|session| format!("{}@{}", session.user, session.database))
            .unwrap_or_default();
        let index = self.workspace.active_editor_idx;
        if let Some((sql, mut values)) =
            self.workspace.editor_tabs[index].tools.script_prompt.take()
        {
            let (mut run, mut open) = (false, true);
            egui::Window::new("Script Variables")
                .id(editor_id.with("substitutions"))
                .open(&mut open)
                .show(ctx, |ui| {
                    egui::Grid::new("script_variables").show(ui, |ui| {
                        for (name, value) in &mut values {
                            ui.label(name);
                            ui.text_edit_singleline(value);
                            ui.end_row();
                        }
                    });
                    run = ui.button("Execute Script").clicked();
                });
            if run {
                self.launch_editor_job(ctx, sql, vec![], true, values);
            } else if open {
                self.workspace.editor_tabs[index].tools.script_prompt = Some((sql, values));
            }
        }
        let pending_bind = self.workspace.editor_tabs[index].tools.bind_dialog.take();
        if let Some((sql, mut inputs)) = pending_bind {
            let (mut accept, mut abort) = (false, false);
            let mut open = true;
            egui::Window::new("Variables")
                .id(editor_id.with("bindings"))
                .collapsible(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    egui::Grid::new("bind_inputs").show(ui, |ui| {
                        for input in &mut inputs {
                            ui.label(&input.name);
                            use editor_tools::BindType;
                            egui::ComboBox::from_id_salt(&input.name)
                                .selected_text(match input.kind {
                                    BindType::Text => "VARCHAR2",
                                    BindType::Number => "NUMBER",
                                    BindType::Null => "NULL",
                                })
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut input.kind,
                                        BindType::Text,
                                        "VARCHAR2",
                                    );
                                    ui.selectable_value(
                                        &mut input.kind,
                                        BindType::Number,
                                        "NUMBER",
                                    );
                                    ui.selectable_value(&mut input.kind, BindType::Null, "NULL");
                                });
                            ui.add_enabled(
                                input.kind != BindType::Null,
                                egui::TextEdit::singleline(&mut input.text)
                                    .hint_text("Literal value"),
                            );
                            ui.end_row();
                        }
                    });
                    ui.horizontal(|ui| {
                        accept = ui.button("OK").clicked();
                        abort = ui.button("Cancel").clicked();
                    });
                });
            if accept {
                match editor_tools::bind_values(&sql, &inputs) {
                    Ok(values) => {
                        self.launch_editor_job(ctx, sql, values, false, Default::default())
                    }
                    Err(error) => {
                        self.workspace.status_text = error.to_string();
                        self.workspace.editor_tabs[index].tools.bind_dialog = Some((sql, inputs));
                    }
                }
            } else if open && !abort {
                self.workspace.editor_tabs[index].tools.bind_dialog = Some((sql, inputs));
            }
        }
        let tab = &mut self.workspace.editor_tabs[index];
        if let Some(mut name) = tab.tools.rename.take() {
            let mut open = true;
            let mut rename = false;
            egui::Window::new("Rename Tab")
                .id(editor_id.with("rename")).open(&mut open).collapsible(false)
                .show(ctx, |ui| {
                    let edit = ui.text_edit_singleline(&mut name);
                    rename = !name.trim().is_empty() && (ui.button("Rename").clicked()
                        || (edit.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter))));
                });
            if rename {
                tab.title = name.trim().to_owned();
            } else if open {
                tab.tools.rename = Some(name);
            }
        }
        if let Some((saving, mut path)) = tab.tools.file_dialog.take() {
            let mut open = true;
            let mut submit = false;
            egui::Window::new(if saving {
                "Save SQL File"
            } else {
                "Open SQL File"
            })
            .id(editor_id.with("file"))
            .open(&mut open)
            .show(ctx, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut path)
                        .hint_text("Path to SQL file")
                        .desired_width(380.),
                );
                submit = ui.button(if saving { "Save" } else { "Open" }).clicked()
                    && !path.trim().is_empty();
            });
            if submit {
                let is_hex = tab.kind == DocumentKind::Hex;
                let result = if saving {
                    editor_tools::save_document(&path, &tab.sql, is_hex).map(|_| None)
                } else {
                    editor_tools::load_document(&path, is_hex).map(Some)
                };
                match result {
                    Ok(data) => {
                        if let Some(sql) = data {
                            tab.sql = sql;
                        }
                        tab.tools.file_path = Some(path.clone());
                        tab.tools.saved_sql = tab.sql.clone();
                        if let Some(name) = std::path::Path::new(&path).file_name() {
                            tab.title = name.to_string_lossy().into_owned();
                        }
                        self.workspace.status_text = if saving {
                            "SQL file saved.".into()
                        } else {
                            "SQL file opened.".into()
                        };
                    }
                    Err(error) => {
                        self.workspace.status_text = error.to_string();
                        tab.tools.file_dialog = Some((saving, path));
                    }
                }
            } else if open {
                tab.tools.file_dialog = Some((saving, path));
            }
        }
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
        if let Some(popup) = tab.tools.completion.as_ref() {
            use crate::db::editor::SuggestionKind;
            let anchor = tab
                .tools
                .caret_anchor
                .unwrap_or_else(|| egui::pos2(40., 110.));
            let window = ctx.content_rect();
            let position = egui::pos2(
                anchor.x.min(window.right() - 305.),
                if anchor.y + 290. > window.bottom() {
                    (anchor.y - 280.).max(window.top())
                } else {
                    anchor.y
                },
            );
            let mut chosen = None;
            let mut close = false;
            egui::Area::new(editor_id.with("completion"))
                .fixed_pos(position)
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style())
                        .corner_radius(0.)
                        .show(ui, |ui| {
                            ui.set_min_width(290.);
                            ui.horizontal(|ui| {
                                if toad_icons::icon_btn(
                                    ui,
                                    toad_icons::SB_CANCEL,
                                    "Close Code Insight",
                                )
                                .clicked()
                                {
                                    close = true;
                                }
                                ui.label(
                                    tab.tools
                                        .completion_loading
                                        .then_some("Loading schema objects…")
                                        .unwrap_or("Code Insight"),
                                );
                            });
                            ui.separator();
                            egui::ScrollArea::vertical().max_height(238.).show_rows(
                                ui,
                                18.,
                                popup.entries.len(),
                                |ui, visible| {
                                    for i in visible {
                                        let item = &popup.entries[i];
                                        let icon = match item.kind {
                                            SuggestionKind::Schema => toad_icons::SB_USER,
                                            SuggestionKind::Table | SuggestionKind::View => {
                                                toad_icons::ED_GRID
                                            }
                                            SuggestionKind::Package => toad_icons::EDITOR,
                                            SuggestionKind::Column => toad_icons::SB_COLUMNS,
                                            _ => toad_icons::ED_SQL,
                                        };
                                        let response = toad_icons::icon_text_btn(
                                            ui,
                                            icon,
                                            &item.name,
                                            i == popup.selected,
                                        )
                                        .on_hover_text(&item.detail);
                                        if i == popup.selected
                                            && ctx.input(|input| {
                                                input.key_pressed(egui::Key::ArrowDown)
                                                    || input.key_pressed(egui::Key::ArrowUp)
                                            })
                                        {
                                            response.scroll_to_me(Some(egui::Align::Center));
                                        }
                                        if response.clicked() {
                                            chosen = Some(completion_insert(item));
                                        }
                                    }
                                },
                            );
                            if popup.entries.is_empty() && !tab.tools.completion_loading {
                                ui.label("No matching objects");
                            }
                        });
                });
            if let Some(value) = chosen {
                let end =
                    editor_tools::replace_selection(&mut tab.sql, popup.range.clone(), &value);
                editor_tools::set_cursor(ctx, editor_id, end..end);
                close = true;
            }
            if close {
                tab.tools.completion = None;
                tab.tools.completion_token += 1;
                tab.tools.completion_loading = false;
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
                .default_pos(ctx.content_rect().center() - egui::vec2(320., 155.))
                .show(ctx, |ui| {
                    if ui.button("Copy").clicked() {
                        ctx.copy_text(value.clone());
                    }
                    egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                        ui.add(egui::TextEdit::multiline(&mut value.as_str()).code_editor().desired_width(f32::INFINITY));
                    });
                });
            if !open || ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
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

fn completion_insert(item: &crate::db::editor::Suggestion) -> String {
    if item.name.chars().any(|ch| {
        !ch.is_ascii_uppercase() && !ch.is_ascii_digit() && !matches!(ch, '_' | '$' | '#')
    }) {
        format!("\"{}\"", item.name.replace('"', "\"\""))
    } else {
        item.name.clone()
    }
}
