use super::*;

// A resize through intermediate heights can clamp egui's stored panel size.
// Keep the preferred size when the viewport forces the handle to its limit.
fn bounded_split<T>(
    ui: &mut egui::Ui,
    panel: egui::Panel,
    salt: egui::IdSalt,
    limit: f32,
    render: impl FnOnce(&mut egui::Ui) -> T,
) -> T {
    use egui::containers::panel::PanelState;
    // Panel::top hashes its argument even when passed an IdSalt.
    let id = ui.scope_id().with(salt);
    let preferred = PanelState::load(ui.ctx(), id).filter(|s| s.size().y > limit);
    let result = panel.show(ui, render);
    if let Some(preferred) = preferred
        && PanelState::load(ui.ctx(), id).is_some_and(|state| state.size().y >= limit - 1.)
    {
        ui.data_mut(|d| d.insert_persisted(id, preferred));
    }
    result.inner
}

fn replace_find_text(tab: &mut EditorTab, ctx: &egui::Context, editor: egui::Id, range: std::ops::Range<usize>, replacement: &str) -> usize {
    let mut state = egui::TextEdit::load_state(ctx, editor).unwrap_or_default();
    let old_cursor = state.cursor.char_range().unwrap_or_default();
    let mut undoer = state.undoer();
    undoer.add_undo(&(old_cursor, tab.sql.clone()));
    let end = editor_tools::replace_selection(&mut tab.sql, range, replacement);
    let cursor = egui::text::CCursorRange::one(egui::text::CCursor::new(end));
    undoer.add_undo(&(cursor, tab.sql.clone()));
    state.set_undoer(undoer);
    state.cursor.set_char_range(Some(cursor));
    egui::TextEdit::store_state(ctx, editor, state);
    tab.tools.dismiss_completion();
    end
}

fn format_document(tab: &mut EditorTab, ctx: &egui::Context, editor: egui::Id, case_only: bool, options: &sql_engine::FormatterOptions) {
    if !tab.kind.executable() {
        return;
    }
    let mut state = egui::TextEdit::load_state(ctx, editor).unwrap_or_default();
    let old_cursor = state.cursor.char_range().unwrap_or_default();
    let selection = old_cursor.as_sorted_char_range();
    let selected = !selection.is_empty();
    let bytes = if selected {
        editor_tools::char_to_byte(&tab.sql, selection.start.0)
            ..editor_tools::char_to_byte(&tab.sql, selection.end.0)
    } else {
        0..tab.sql.len()
    };
    let original = &tab.sql[bytes.clone()];
    let Ok(formatted) = sql_engine::format_with_options(original, options, case_only) else { return; };
    if original == formatted {
        return;
    }
    let caret = old_cursor.primary.index.0;
    let offsets = std::array::from_fn::<_, 11, _>(|i| {
        let pos = tab.tools.bookmarks.get(i).copied().flatten().unwrap_or(caret);
        editor_tools::char_to_byte(&tab.sql, pos).saturating_sub(bytes.start)
    });
    let mapped = sql_engine::map_formatted_offsets(original, &formatted, offsets);
    let start = editor_tools::byte_to_char(&tab.sql, bytes.start);
    let end = start + original.chars().count();
    let new_end = start + formatted.chars().count();
    for (bookmark, offset) in tab.tools.bookmarks.iter_mut().zip(mapped) {
        if let Some(position) = bookmark {
            if *position >= end {
                *position = new_end + (*position - end);
            } else if *position >= start {
                *position = start + editor_tools::byte_to_char(&formatted, offset);
            }
        }
    }
    let cursor = if selected {
        if old_cursor.primary.index.0 >= old_cursor.secondary.index.0 {
            (start, new_end)
        } else {
            (new_end, start)
        }
    } else {
        let position = editor_tools::byte_to_char(&formatted, mapped[10]);
        (position, position)
    };
    let cursor = egui::text::CCursorRange::two(
        egui::text::CCursor::new(cursor.0),
        egui::text::CCursor::new(cursor.1),
    );
    let mut undoer = state.undoer();
    undoer.add_undo(&(old_cursor, tab.sql.clone()));
    tab.sql.replace_range(bytes, &formatted);
    undoer.add_undo(&(cursor, tab.sql.clone()));
    state.set_undoer(undoer);
    state.cursor.set_char_range(Some(cursor));
    egui::TextEdit::store_state(ctx, editor, state);
    ctx.memory_mut(|memory| memory.request_focus(editor));
    tab.tools.dismiss_completion();
}

enum SqlMenuAction {
    Execute,
    Script,
    Explain,
    Describe,
    Verify,
    Indent,
    Unindent,
    FoldAll,
    UnfoldAll,
    ConfigureStyling,
}

fn desktop_menu(ui: &mut egui::Ui, tab: &mut EditorTab) {
    ui.menu_button("Desktop", |ui| {
        for pane in EditorBottomTab::ALL {
            if ui.selectable_label(
                tab.tools.results_pane == ResultsPane::Docked && tab.bottom_tab == pane,
                pane.label(),
            ).clicked() {
                tab.reveal(pane);
                tab.tools.results_pane = ResultsPane::Docked;
                tab.tools.fullscreen = false;
                ui.close();
            }
        }
        ui.separator();
        ui.menu_button(format!("Dock {} tab",tab.bottom_tab.label()), |ui| {
            for dock in ResultsDock::ALL {
                if ui.selectable_label(tab.tools.results_dock==dock,dock.label()).clicked(){
                    let previous=tab.tools.results_dock;
                    for key in EditorBottomTab::ALL {
                        tab.tools.panel_docks.entry(key).or_insert(previous);
                    }
                    tab.tools.panel_docks.insert(tab.bottom_tab,dock);
                    tab.tools.fullscreen_grid=false;
                    tab.reveal(tab.bottom_tab);
                    ui.close();
                }
            }
        });
        ui.menu_button("Dock Results", |ui| {
            for dock in ResultsDock::ALL {
                if ui.selectable_value(&mut tab.tools.results_dock, dock, dock.label()).clicked() {
                    tab.tools.panel_docks.clear();
                    tab.tools.results_pane = ResultsPane::Docked;
                    tab.tools.fullscreen = false;
                    tab.tools.fullscreen_grid = false;
                    ui.close();
                }
            }
        });
        if tab.tools.results_dock == ResultsDock::Floating {
            ui.checkbox(&mut tab.tools.pin_results, "Keep floating Results visible");
        }
        if ui.checkbox(&mut tab.tools.split_editor, "Split Top–Bottom (Ctrl+F2)").changed() {
            tab.tools.secondary_focused = false;
            tab.tools.dismiss_completion();
            ui.close();
        }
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
            tab.tools.results_dock = ResultsDock::Bottom;
            tab.tools.panel_docks.clear();
            tab.tools.pin_results = false;
            tab.tools.split_editor = false;
            tab.tools.secondary_focused = false;
            ui.close();
        }
    });
}

fn pane_rail(ui: &mut egui::Ui, icon: crate::voad_icons::Icon, label: &str, tooltip: &str) -> bool {
    let color = ui.visuals().text_color();
    let text = ui.painter().layout_no_wrap(label.to_owned(), egui::FontId::proportional(12.), color);
    let response = ui.add_sized([22., text.size().x + 30.], egui::Button::new(""));
    let center = response.rect.center();
    ui.put(egui::Rect::from_center_size(egui::pos2(center.x, response.rect.top() + 11.),
        egui::vec2(16., 16.)), voad_icons::img(ui, icon, 16.));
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
    options: &sql_engine::FormatterOptions,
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
        for (label, replace_mode) in [("Find…", false), ("Find and Replace…", true)] {
            if ui.button(label).clicked() {
                tab.tools.find_selection.capture(&tab.sql, editor_tools::cursor_range(ui.ctx(), editor));
                tab.tools.find_state.replace_mode = replace_mode;
                tab.tools.find_state.clear_prompt();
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
                format_document(tab, ui.ctx(), editor, false, options);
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
                ui.separator();
                if ui.button("Increase Indent (Tab)").clicked() {
                    request = Some(SqlMenuAction::Indent);
                    ui.close();
                }
                if ui.button("Decrease Indent (Shift+Tab)").clicked() {
                    request = Some(SqlMenuAction::Unindent);
                    ui.close();
                }
            });
            ui.menu_button("Folding", |ui| {
                if ui.button("Fold All").clicked() {
                    request = Some(SqlMenuAction::FoldAll);
                    ui.close();
                }
                if ui.button("Unfold All").clicked() {
                    request = Some(SqlMenuAction::UnfoldAll);
                    ui.close();
                }
            });
            if ui.button("Configure Styling…").clicked() {
                request = Some(SqlMenuAction::ConfigureStyling);
                ui.close();
            }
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
            if tab.kind.executable() && ui.button("Highlight Snippet").clicked() {
                let position = editor_tools::caret_position(ui.ctx(), editor).unwrap_or(0);
                let range = editor_tools::snippet_range(&tab.sql, Some(position..position));
                if !range.is_empty() {
                    editor_tools::set_cursor(ui.ctx(), editor, range);
                    tab.tools.dismiss_completion();
                }
                ui.close();
            }
            ui.menu_button("Toggle Bookmark", |ui| {
                for index in 0..tab.tools.bookmarks.len() {
                    if ui.selectable_label(tab.tools.bookmarks[index].is_some(), format!("Bookmark {index}")).clicked() {
                        toggle_bookmark(tab, ui.ctx(), editor, index);
                        ui.close();
                    }
                }
            });
            ui.menu_button("Go to Bookmark", |ui| {
                for (index, position) in tab.tools.bookmarks.iter().enumerate() {
                    if let Some(position) = position
                        && ui.button(format!("Bookmark {index}")).clicked()
                    {
                        editor_tools::set_cursor(ui.ctx(), editor, *position..*position);
                        ui.close();
                    }
                }
            });
            if ui.add_enabled(tab.tools.bookmarks.iter().any(Option::is_some), egui::Button::new("Clear All Bookmarks")).clicked() {
                tab.tools.bookmarks = [None; 10];
                ui.close();
            }
            if tab.kind.executable() && ui.button("Verify Without Execution (Ctrl+F9)").clicked() {
            request = Some(SqlMenuAction::Verify);
            ui.close();
        }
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
        let response = crate::native_ui::design::modal(ctx, egui::Id::unique("confirm-close-editor"), |ui| {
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

    pub(super) fn editor_new_tab_menu(&mut self, ui: &mut egui::Ui) {
        for kind in [DocumentKind::Sql, DocumentKind::PlSql, DocumentKind::Text, DocumentKind::Hex, DocumentKind::Rman] {
            if ui.button(format!("New {} tab", kind.label())).clicked() {
                self.workspace.open_worksheet(kind, String::new());
                ui.close();
            }
        }
    }

    pub(super) fn editor_tab_menu(&mut self, ui: &mut egui::Ui, id: usize) {
        ui.menu_button("New Tab", |ui| self.editor_new_tab_menu(ui));
        ui.separator();
        let Some(position) = self.workspace.editor_tabs.iter().position(|tab| tab.id == id) else {
            return;
        };
        for (label, indexes) in [
            ("Close Tab", position..position + 1),
            ("Close Tabs to the Left", 0..position),
            ("Close Tabs to the Right", position + 1..self.workspace.editor_tabs.len()),
            ("Close All Tabs", 0..self.workspace.editor_tabs.len()),
        ] {
            if ui.add_enabled(!indexes.is_empty(), egui::Button::new(label)).clicked() {
                let targets = self.workspace.editor_tabs[indexes].iter().map(|tab| tab.id).collect();
                self.request_editor_close(ui.ctx(), targets);
                ui.close();
                return;
            }
        }
        if ui.add_enabled(self.workspace.editor_tabs.len() > 1, egui::Button::new("Close Other Tabs")).clicked() {
            let targets = self.workspace.editor_tabs.iter().filter(|tab| tab.id != id).map(|tab| tab.id).collect();
            self.request_editor_close(ui.ctx(), targets);
            ui.close();
            return;
        }
        ui.separator();
        if ui.button("Duplicate Tab").clicked() {
            let tab = &self.workspace.editor_tabs[position];
            let (kind, sql) = (tab.kind, tab.sql.clone());
            self.workspace.open_worksheet(kind, sql);
            let duplicate = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
            duplicate.tools.saved_sql.clear();
            ui.close();
            return;
        }
        if ui.button("Rename Tab…").clicked()
            && let Some(tab) = self.workspace.editor_tabs.iter_mut().find(|tab| tab.id == id)
        {
            tab.tools.rename = Some(tab.title.clone());
            self.workspace.activate(WindowId::Editor(id));
            ui.close();
        }
    }

    fn render_results_tabs(ui: &mut egui::Ui, tab: &mut EditorTab) {
        ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.;
                let labels=EditorBottomTab::ALL.map(|item| if item==EditorBottomTab::DbmsOutput && !tab.tools.dbms_output_enabled {
                    "DBMS Output (disabled)"
                } else {item.label()});
                let current=EditorBottomTab::ALL.iter().position(|&item|item==tab.bottom_tab).unwrap_or_default();
                for index in theme::fitting_tabs(ui,&labels,current,true) {
                    let item = EditorBottomTab::ALL[index];
                    let active = tab.bottom_tab == item;
                    let label = labels[index];
                    let (response, _) = theme::modern_tab(ui, Some(item.icon()), label, active, None);
                    if active {
                        response.context_menu(|ui| desktop_menu(ui, tab));
                        if item != EditorBottomTab::DataGrid && std::mem::take(&mut tab.tools.focus_results) {
                            response.request_focus();
                            response.scroll_to_me(None);
                        }
                    }
                    if response.clicked() {
                        tab.reveal(item);
                    }
                }
        });
    }

    fn render_results_header(&mut self, ui: &mut egui::Ui, index: usize) -> bool {
        let tab = &mut self.workspace.editor_tabs[index];
        let fill = theme::ThemeTokens::of(ui).bg_chrome;
        egui::Frame::new()
            .fill(fill)
            .inner_margin(egui::Margin::symmetric(5, 0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let tabs_width = (ui.available_width() - 96.).max(20.);
                    ui.allocate_ui(egui::vec2(tabs_width, theme::CONTROL_HEIGHT), |ui| {
                        ui.set_max_width(tabs_width);
                        Self::render_results_tabs(ui, tab);
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        theme::tab_menu(ui, "⌄", "All result tabs", |ui| {
                            let choices = EditorBottomTab::ALL.into_iter().map(|item| {
                                (item, item.label().to_owned(), Some(item.icon()), item == tab.bottom_tab)
                            });
                            if let Some(item) = theme::pick_tab(ui, choices) {
                                tab.reveal(item);
                            }
                            ui.separator();
                            desktop_menu(ui, tab);
                        });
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
                });
            });
        tab.tools.results_pane != ResultsPane::Docked && !tab.tools.fullscreen_grid
    }

    fn primary_editor_id(&self) -> egui::Id {
        let id = self.workspace.editor_tabs.get(self.workspace.active_editor_idx).map(|tab| tab.id);
        egui::Id::unique(("sql_editor", self.active_session_id.as_deref(), id))
    }

    pub(super) fn editor_id(&self) -> egui::Id {
        let id = self.primary_editor_id();
        let secondary = self.workspace.editor_tabs.get(self.workspace.active_editor_idx)
            .is_some_and(|tab| tab.tools.split_editor && tab.tools.secondary_focused);
        if secondary { id.with("secondary") } else { id }
    }

    pub(super) fn format_active_document(&mut self, ctx: &egui::Context, case_only: bool) {
        let editor = self.editor_id();
        if let Some(tab) = self.workspace.editor_tabs.get_mut(self.workspace.active_editor_idx) {
            format_document(tab, ctx, editor, case_only, self.formatter_options.options());
        }
    }

    fn editor_completion(&mut self, ctx: &egui::Context) {
        use crate::db::editor::{Scope, Suggestion, SuggestionKind};
        let editor_id = self.editor_id();
        let schema = self.workspace.editor_schema.clone();
        let options = self.insight_options.clone();
        let cache = self.workspace.insight_cache.clone();
        let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
        let caret = editor_tools::caret_position(ctx, editor_id).unwrap_or_else(|| tab.sql.chars().count());
        let Some((range, prefix, mut scope)) = tab.kind.executable().then(|| {
            editor_tools::completion_request(&tab.sql, caret, &schema, tab.tools.completion_ignore_aliases)
        }).flatten() else {
            tab.tools.dismiss_completion();
            return;
        };
        if !tab.tools.completion_ignore_aliases && let Scope::Qualified { name, owner: None } = &scope
            && let Some((owner, table)) = self.insight_aliases.get(name)
        {
            scope = Scope::Columns { owner: owner.clone(), table: table.clone() };
        }
        if prefix.is_empty()
            && scope == Scope::Any
            && tab.tools.completion.as_ref().is_some_and(|popup| popup.caret != caret)
        {
            tab.tools.dismiss_completion();
            return;
        }
        let previous = tab.tools.completion.as_ref().filter(|popup| popup.scope == scope);
        let mut entries: Vec<_> = previous.into_iter().flat_map(|popup| popup.entries.iter())
            .filter(|entry| entry.name.to_ascii_uppercase().starts_with(&prefix)).cloned().collect();
        if scope == Scope::Any {
            entries.extend(sql_engine::ORACLE_KEYWORDS.iter().filter(|name| name.starts_with(&prefix))
                .map(|name| Suggestion { name: (*name).into(), kind: SuggestionKind::Keyword, detail: "SQL".into() }));
        }
        let local = match &scope {
            Scope::Local { names } | Scope::Projected { names, .. } => (names.clone(), SuggestionKind::Column),
            Scope::Objects => (super::completion_scope::relation_names(&tab.sql, editor_tools::char_to_byte(&tab.sql, caret)), SuggestionKind::Table),
            _ => (Vec::new(), SuggestionKind::Other),
        };
        let local = local.0.into_iter().filter(|name| name.to_ascii_uppercase().starts_with(&prefix))
            .map(|name| Suggestion { name, kind: local.1.clone(), detail: "Current statement".into() }).collect::<Vec<_>>();
        entries.extend(local.iter().cloned());
        let cache_key = super::insight_options::Key(schema.clone(), scope.clone(), prefix.clone());
        let cached = cache.get(&cache_key, options.cache_seconds);
        if let Some(metadata) = &cached { entries.extend(metadata.iter().cloned()); }
        entries.retain(|entry| options.accepts(entry));
        sort_completion(&mut entries);
        let selected = previous.and_then(|popup| popup.entries.get(popup.selected))
            .and_then(|entry| entries.iter().position(|item| item == entry)).unwrap_or(0);
        tab.tools.completion_due = None;
        tab.tools.completion_token += 1;
        let local_only = matches!(&scope, Scope::Local { .. }) || cached.is_some();
        tab.tools.completion_loading = self.active_session_id.is_some() && !local_only;
        tab.tools.completion = Some(editor_tools::Completion {
            range, caret, scope: scope.clone(), entries, selected, reveal_selection: true,
        });
        if local_only { return; }
        let Some(sid) = self.active_session_id.clone() else { return; };
        let revision = tab.sql.clone();
        let token = tab.tools.completion_token;
        let id = tab.id;
        let (sessions, tx, ctx) = (self.sessions.clone(), self.tx.clone(), ctx.clone());
        self.rt.spawn(async move {
            let result = async {
                let live = sessions.get(&sid).await?;
                let sandbox = live.info.read().await.is_sandbox;
                let projected;
                let scopes = if let Scope::Projected { tables, .. } = &scope {
                    projected = tables.iter().map(|(owner, table)| Scope::Columns {
                        owner: owner.clone(), table: table.clone(),
                    }).collect::<Vec<_>>();
                    projected.as_slice()
                } else { std::slice::from_ref(&scope) };
                let mut entries = Vec::new();
                for target in scopes {
                    let values = if sandbox && let Scope::Columns { owner, table } = target {
                        sandbox_column_suggestions(live.backend.as_ref(), owner, table, &prefix).await?
                    } else {
                        live.backend.editor_suggestions(&schema, &prefix, target).await?
                    };
                    entries.extend(values);
                }
                cache.insert(cache_key, options.cache_seconds, entries.clone());
                if scope == Scope::Any {
                    entries.extend(sql_engine::ORACLE_KEYWORDS.iter().filter(|name| name.starts_with(&prefix))
                        .map(|name| Suggestion { name: (*name).into(), kind: SuggestionKind::Keyword, detail: "SQL".into() }));
                }
                entries.extend(local);
                entries.retain(|entry| options.accepts(entry));
                sort_completion(&mut entries);
                Ok::<_, anyhow::Error>(entries)
            }.await.map_err(|error| error.to_string());
            let _ = tx.send(AsyncMsg::Workspace(sid, WorkspaceMsg::EditorCompletion(id, revision, token, result)));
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

    fn editor_object_name(&self, ctx: &egui::Context) -> String {
        let tab = &self.workspace.editor_tabs[self.workspace.active_editor_idx];
        let selection = editor_tools::cursor_range(ctx, self.editor_id()).unwrap_or(0..0);
        let range = if selection.is_empty() {
            editor_tools::word_range(&tab.sql, selection.start, true)
        } else {
            selection
        };
        tab.sql[editor_tools::char_to_byte(&tab.sql, range.start)
            ..editor_tools::char_to_byte(&tab.sql, range.end)].trim().to_owned()
    }

    fn describe_editor_selection(&mut self, ctx: &egui::Context) {
        let name = self.editor_object_name(ctx);
        self.describe_editor_name(ctx, &name);
    }

    fn describe_editor_name(&mut self, ctx: &egui::Context, qualified: &str) -> bool {
        let (owner, name) = qualified.trim().split_once('.')
            .unwrap_or((&self.workspace.editor_schema, qualified.trim()));
        let owner = owner.trim_matches('"');
        let name = name.trim_matches('"');
        if owner.is_empty() || name.is_empty() {
            self.workspace.status_text = "Enter an object name or place the caret on it.".into();
            return false;
        }
        let id = self.workspace.editor_tabs[self.workspace.active_editor_idx].id;
        self.describe_object(ctx, id, owner.to_owned(), name.to_owned(), None);
        true
    }

    pub(super) fn cancel_active_editor(&mut self) {
        let id = self.workspace.editor_tabs[self.workspace.active_editor_idx].id;
        self.workspace.query_viewer.cancel_editor(id);
        self.workspace.status_text = "Cancel pending, please wait…".into();
    }

    fn editor_save_file(&mut self) {
        let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
        if let Some(path) = &tab.tools.file_path {
            self.workspace.status_text = self.files.start(tab,path.clone(),true,false);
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
                workspace.status_text = self.files.start(tab,path.clone(),true,false);
            } else {
                workspace.pending_editor_saves.push_back(tab.id);
            }
        }
    }

    fn editor_shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, Modifiers};
        let key = |modifiers, key| {
            ctx.input_mut(|input| {
                let before = input.events.len();
                input.events.retain(|event| !matches!(event, egui::Event::Key {
                    key: pressed, pressed: true, modifiers: actual, ..
                } if *pressed == key && actual.matches_exact(modifiers)));
                input.events.len() < before
            })
        };
        // A menu owns Escape before the worksheet, completion and query job.
        if egui::Popup::is_any_open(ctx) && key(Modifiers::NONE, Key::Escape) {
            egui::Popup::close_all(ctx);
            return;
        }
        let index = self.workspace.active_editor_idx;
        let editor_id = self.editor_id();
        let tab = &mut self.workspace.editor_tabs[index];
        let editor_focused = ctx.memory(|memory| memory.has_focus(editor_id));
        if tab.tools.find_open && !editor_focused {
            if key(Modifiers::NONE, Key::Escape) {
                if tab.tools.find_state.macro_dialog.is_some() {
                    tab.tools.find_state.macro_dialog = None;
                } else if tab.tools.find_state.pending_prompt.is_some() {
                    tab.tools.find_state.clear_prompt();
                } else {
                    tab.tools.find_open = false;
                    ctx.memory_mut(|memory| memory.request_focus(editor_id));
                }
            } else if key(Modifiers::CTRL, Key::R) {
                tab.tools.find_state.replace_mode = true;
                ctx.memory_mut(|memory| memory.request_focus(editor_id.with("replace")));
            }
            return;
        }
        // egui treats Ctrl+H as Backspace even when Shift is also held.
        if editor_focused && key(Modifiers::CTRL | Modifiers::SHIFT, Key::H) {
            self.workspace.status_text = "Highlight Snippet uses Ctrl+H.".into();
        }
        if self.show_login_modal || self.workspace.show_recall_modal
            || !self.workspace.pending_editor_close.is_empty()
            || tab.tools.bind_dialog.is_some() || tab.tools.script_prompt.is_some()
            || tab.tools.file_dialog.is_some() || tab.tools.goto.is_some()
            || tab.tools.rename.is_some() || tab.tools.save_name.is_some()
            || tab.tools.describe.is_some() || tab.tools.quick_describe.is_some() || tab.tools.grid_draft.is_some()
            || tab.tools.export_file.is_some() || tab.tools.long_value.is_some()
        {
            return;
        }
        if editor_focused {
            let keys = [Key::Num0, Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];
            for (index, digit) in keys.into_iter().enumerate() {
                if key(Modifiers::CTRL | Modifiers::SHIFT, digit) {
                    toggle_bookmark(tab, ctx, editor_id, index);
                    return;
                }
                if key(Modifiers::CTRL, digit) {
                    if let Some(position) = tab.tools.bookmarks[index] {
                        let position = position.min(tab.sql.chars().count());
                        editor_tools::set_cursor(ctx, editor_id, position..position);
                    }
                    return;
                }
            }
        }
        if editor_focused && key(Modifiers::CTRL, Key::H) && tab.kind.executable() {
            let position = editor_tools::caret_position(ctx, editor_id).unwrap_or(0);
            let range = editor_tools::snippet_range(&tab.sql, Some(position..position));
            if !range.is_empty() {
                editor_tools::set_cursor(ctx, editor_id, range);
                tab.tools.dismiss_completion();
            }
            return;
        }
        if editor_focused && tab.kind.executable() {
            let older = key(Modifiers::ALT, Key::ArrowUp);
            let newer = key(Modifiers::ALT, Key::ArrowDown);
            if older || newer {
                let history = self.store.list_sql_recall(false, None).unwrap_or_default();
                let database = self.active_sessions.iter()
                    .find(|session| Some(&session.session_id) == self.active_session_id.as_ref())
                    .map(|session| session.alias.as_str());
                let statements: Vec<_> = history.iter()
                    .filter(|entry| database.is_none_or(|name| name == entry.connection_label))
                    .collect();
                if older {
                    let next = tab.tools.recall_preview.as_ref().map_or(0, |(index, _)| index + 1);
                    if let Some(entry) = statements.get(next) {
                        let (_, draft) = tab.tools.recall_preview.take()
                            .unwrap_or_else(|| (0, tab.sql.clone()));
                        tab.tools.recall_preview = Some((next, draft));
                        tab.sql.clone_from(&entry.sql);
                    }
                } else if let Some((index, draft)) = tab.tools.recall_preview.take() {
                    if let Some(entry) = index.checked_sub(1).and_then(|index| statements.get(index)) {
                        tab.sql.clone_from(&entry.sql);
                        tab.tools.recall_preview = Some((index - 1, draft));
                    } else {
                        tab.sql = draft;
                    }
                }
                editor_tools::set_cursor(ctx, editor_id, 0..0);
                return;
            }
        }
        if editor_focused && let Some(popup) = &mut tab.tools.completion && !popup.entries.is_empty() {
            let last = popup.entries.len() - 1;
            let next = if key(Modifiers::NONE, Key::ArrowDown) {
                Some((popup.selected + 1).min(last))
            } else if key(Modifiers::NONE, Key::ArrowUp) {
                Some(popup.selected.saturating_sub(1))
            } else if key(Modifiers::NONE, Key::PageDown) {
                Some((popup.selected + 8).min(last))
            } else if key(Modifiers::NONE, Key::PageUp) {
                Some(popup.selected.saturating_sub(8))
            } else {
                None
            };
            if let Some(next) = next {
                popup.reveal_selection |= popup.selected != next;
                popup.selected = next;
                ctx.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
            }
            let tab_key = key(Modifiers::NONE, Key::Tab);
            let enter = key(Modifiers::NONE, Key::Enter);
            let suffix = if !tab_key && !enter { completion_delimiter(ctx) } else { None };
            if tab_key || enter || suffix.is_some() {
                ctx.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
                accept_completion(tab, ctx, editor_id, tab_key, suffix);
                return;
            }
        }
        if editor_focused {
            for (shortcut, modifiers) in [(Key::F11, Modifiers::NONE), (Key::F7, Modifiers::SHIFT),
                (Key::F8, Modifiers::SHIFT), (Key::F10, Modifiers::SHIFT),
                (Key::F12, Modifiers::NONE), (Key::F5, Modifiers::SHIFT), (Key::F5, Modifiers::CTRL),
                (Key::F9, Modifiers::CTRL | Modifiers::SHIFT),
                (Key::B, Modifiers::CTRL | Modifiers::ALT), (Key::C, Modifiers::CTRL | Modifiers::ALT),
                (Key::D, Modifiers::CTRL | Modifiers::ALT), (Key::E, Modifiers::CTRL | Modifiers::ALT),
                (Key::W, Modifiers::CTRL | Modifiers::ALT)] {
                if self.debugger_shortcut(ctx, shortcut, modifiers) { return; }
            }
            let tab = &mut self.workspace.editor_tabs[index];
            if tab.tools.folded_lines.is_empty() {
                if key(Modifiers::SHIFT, Key::Tab) {
                    let range = editor_tools::cursor_range(ctx, editor_id).unwrap_or_default();
                    let (updated, new_sel) = editor_prefs::indent_lines(&tab.sql, range, true, &self.editor_prefs);
                    let total = tab.sql.chars().count();
                    replace_find_text(tab, ctx, editor_id, 0..total, &updated);
                    editor_tools::set_cursor(ctx, editor_id, new_sel);
                    return;
                }
                if key(Modifiers::NONE, Key::Tab) {
                    let range = editor_tools::cursor_range(ctx, editor_id).unwrap_or_default();
                    let is_multiline = !range.is_empty() && {
                        let b0 = editor_tools::char_to_byte(&tab.sql, range.start);
                        let b1 = editor_tools::char_to_byte(&tab.sql, range.end);
                        tab.sql[b0..b1].contains('\n')
                    };
                    if is_multiline {
                        let (updated, new_sel) = editor_prefs::indent_lines(&tab.sql, range, false, &self.editor_prefs);
                        let total = tab.sql.chars().count();
                        replace_find_text(tab, ctx, editor_id, 0..total, &updated);
                        editor_tools::set_cursor(ctx, editor_id, new_sel);
                    } else {
                        let insert = editor_prefs::tab_insertion(&tab.sql, range.start, &self.editor_prefs);
                        let end = replace_find_text(tab, ctx, editor_id, range, &insert);
                        editor_tools::set_cursor(ctx, editor_id, end..end);
                    }
                    return;
                }
                if self.editor_prefs.auto_indent && key(Modifiers::NONE, Key::Enter) {
                    let range = editor_tools::cursor_range(ctx, editor_id).unwrap_or_default();
                    let insert = editor_prefs::auto_indent_newline(&tab.sql, range.start, &self.editor_prefs);
                    let end = replace_find_text(tab, ctx, editor_id, range, &insert);
                    editor_tools::set_cursor(ctx, editor_id, end..end);
                    return;
                }
                if self.editor_prefs.smart_home && key(Modifiers::NONE, Key::Home) {
                    let caret = editor_tools::caret_position(ctx, editor_id).unwrap_or(0);
                    let target = editor_prefs::smart_home_target(&tab.sql, caret);
                    editor_tools::set_cursor(ctx, editor_id, target..target);
                    return;
                }
                if self.editor_prefs.smart_end && key(Modifiers::NONE, Key::End) {
                    let caret = editor_tools::caret_position(ctx, editor_id).unwrap_or(0);
                    let target = editor_prefs::smart_end_target(&tab.sql, caret);
                    editor_tools::set_cursor(ctx, editor_id, target..target);
                    return;
                }
            }
        }
        if editor_focused && key(Modifiers::CTRL, Key::F2) {
            let tab = &mut self.workspace.editor_tabs[index];
            tab.tools.split_editor = !tab.tools.split_editor;
            if !tab.tools.split_editor && std::mem::take(&mut tab.tools.secondary_focused) {
                let primary = self.primary_editor_id();
                ctx.memory_mut(|memory| memory.request_focus(primary));
            }
            return;
        }
        if key(Modifiers::CTRL, Key::F9) {
            self.verify_editor_statement(ctx);
            return;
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
        if editor_focused && key(Modifiers::CTRL, Key::D) {
            let name = self.editor_object_name(ctx);
            self.workspace.editor_tabs[index].tools.quick_describe = Some(name);
        }
        if editor_focused && self.workspace.editor_tabs[index].kind.executable() {
            let ignore_aliases = key(Modifiers::CTRL | Modifiers::SHIFT, Key::T);
            if ignore_aliases || key(Modifiers::CTRL, Key::Space) || key(Modifiers::CTRL, Key::T)
                || key(Modifiers::CTRL, Key::Period)
            {
                self.workspace.editor_tabs[index].tools.completion_ignore_aliases = ignore_aliases;
                self.editor_completion(ctx);
            }
        }
        if key(Modifiers::NONE, Key::Escape) {
            let tab = &mut self.workspace.editor_tabs[index];
            if tab.tools.completion.is_some() || tab.tools.completion_due.is_some() {
                tab.tools.dismiss_completion();
            } else if self.workspace.query_viewer.is_running(tab.id) {
                self.workspace.query_viewer.escape(tab.id, self.editor_prefs.query_escape);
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
        if tab.kind.executable()
            && (key(Modifiers::CTRL, Key::P) || key(Modifiers::CTRL | Modifiers::SHIFT, Key::M)) {
            tab.sql = sql_engine::strip_code(&tab.sql);
        }

        if key(Modifiers::CTRL | Modifiers::SHIFT, Key::F) {
            format_document(tab, ctx, editor_id, false, self.formatter_options.options());
        } else {
            let open_replace = key(Modifiers::CTRL, Key::R);
            if open_replace || key(Modifiers::CTRL, Key::F) {
                tab.tools.find_selection.capture(&tab.sql, editor_tools::cursor_range(ctx, editor_id));
                tab.tools.find_state.replace_mode = open_replace;
                tab.tools.find_state.clear_prompt();
                tab.tools.find_open = true;
                ctx.memory_mut(|memory| memory.request_focus(editor_id.with("find")));
            }
        }
        let backwards = key(Modifiers::SHIFT, Key::F3);
        if backwards || key(Modifiers::NONE, Key::F3) {
            let mut opts = tab.tools.find_state.options.clone();
            opts.direction = if backwards {
                find_replace::FindDirection::Backward
            } else {
                find_replace::FindDirection::Forward
            };
            if tab.tools.find.is_empty() {
                tab.tools.find_selection.capture(&tab.sql, editor_tools::cursor_range(ctx, editor_id));
                tab.tools.find_open = true;
                ctx.memory_mut(|memory| memory.request_focus(editor_id.with("find")));
            } else {
                match find_replace::compile_pattern(&tab.tools.find, &opts) {
                    Ok(pattern) => {
                        let cursor = editor_tools::cursor_range(ctx, editor_id).unwrap_or_default();
                        let scope = if opts.selected_only {
                            tab.tools.find_selection.range(&tab.sql)
                        } else {
                            Some(0..tab.sql.chars().count())
                        };
                        let from = if backwards { cursor.start } else { cursor.end };
                        let found = scope.and_then(|scope| {
                            find_replace::find_match_in_scope(&tab.sql, &pattern, scope, from, &opts, false)
                        });
                        if let Some(range) = found {
                            editor_tools::set_cursor(ctx, editor_id, range);
                        } else {
                            self.workspace.status_text = "No matches found.".into();
                        }
                    }
                    Err(err) => {
                        self.workspace.status_text = err;
                    }
                }
            }
        }
        if editor_focused && key(Modifiers::NONE, Key::F10) {
            tab.tools.open_context_menu = true;
        }
        let previous_result = key(Modifiers::CTRL | Modifiers::ALT, Key::PageUp);
        if tab.kind.executable()
            && (previous_result || key(Modifiers::CTRL | Modifiers::ALT, Key::PageDown))
        {
            let choices = EditorBottomTab::ALL;
            let index = choices.iter().position(|&pane| pane == tab.bottom_tab).unwrap_or_default();
            let offset = if previous_result { choices.len() - 1 } else { 1 };
            tab.reveal(choices[(index + offset) % choices.len()]);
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

    fn render_editor_find(&mut self, ctx: &egui::Context, _ui: &mut egui::Ui) {
        let editor_id = self.editor_id();
        let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
        if std::mem::take(&mut tab.tools.focus_after_find) {
            ctx.memory_mut(|memory| memory.request_focus(editor_id));
        }
        if !tab.tools.find_open {
            return;
        }
        let title = if tab.tools.find_state.replace_mode {
            "Find and Replace"
        } else {
            "Find"
        };
        let order = if tab.tools.find_state.options.stay_on_top {
            egui::Order::Foreground
        } else {
            egui::Order::Middle
        };
        let mut open = true;
        let mut close_after_action = false;
        let max_h = (ctx.content_rect().height() - 48.).max(260.);
        let max_w = (ctx.content_rect().width() - 32.).clamp(340., 560.);
        crate::native_ui::design::window(title)
            .id(editor_id.with("find-dialog"))
            .open(&mut open)
            .order(order)
            .collapsible(false)
            .resizable(true)
            .default_width(max_w.min(480.))
            .max_width(max_w)
            .max_height(max_h)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
                    // Toad TFORMFINDDIALOG BarManager: Save / Load / Edit Macros + Find/Replace mode switch
                    ui.horizontal_wrapped(|ui| {
                        if voad_icons::toolbar_button(ui, find_replace::macro_icon_save(), "Save Find/Replace macro (Toad Save...)", true).clicked() {
                            tab.tools.find_state.macro_dialog = Some(find_replace::MacroDialogMode::Save);
                            tab.tools.find_state.macro_error = None;
                        }
                        if voad_icons::toolbar_button(ui, find_replace::macro_icon_load(), "Load Find/Replace macro (Toad Load...)", true).clicked() {
                            tab.tools.find_state.macro_dialog = Some(find_replace::MacroDialogMode::Load);
                            tab.tools.find_state.macro_error = None;
                        }
                        if voad_icons::toolbar_button(ui, find_replace::macro_icon_edit(), "Edit saved Find/Replace macros", true).clicked() {
                            tab.tools.find_state.macro_dialog = Some(find_replace::MacroDialogMode::Edit);
                            tab.tools.find_state.macro_error = None;
                        }
                        theme::toolbar_separator(ui);
                        if ui.selectable_label(!tab.tools.find_state.replace_mode, "Find").clicked() {
                            tab.tools.find_state.replace_mode = false;
                            tab.tools.find_state.clear_prompt();
                        }
                        if ui.selectable_label(tab.tools.find_state.replace_mode, "Replace").clicked() {
                            tab.tools.find_state.replace_mode = true;
                        }
                    });
                    ui.separator();

                    // Find & Replace input fields with Toad dropdown history
                    let field_w = (ui.available_width() - 140.).clamp(160., 300.);
                    egui::Grid::new(editor_id.with("find-fields"))
                        .spacing([8., 6.])
                        .num_columns(3)
                        .show(ui, |ui| {
                            ui.label("Text to find:");
                            let find_resp = ui.add(
                                theme::text_field(&mut tab.tools.find)
                                    .id(editor_id.with("find"))
                                    .desired_width(field_w)
                                    .min_size(egui::vec2(field_w, 26.)),
                            );
                            if find_resp.changed() {
                                tab.tools.find_state.clear_prompt();
                            }
                            if !tab.tools.find_state.find_history.is_empty() {
                                ui.menu_button("▾", |ui| {
                                    for item in tab.tools.find_state.find_history.clone() {
                                        if ui.button(&item).clicked() {
                                            tab.tools.find = item;
                                            tab.tools.find_state.clear_prompt();
                                            ui.close();
                                        }
                                    }
                                });
                            } else {
                                ui.label("");
                            }
                            ui.end_row();

                            if tab.tools.find_state.replace_mode {
                                ui.label("Replace with:");
                                let rep_resp = ui.add(
                                    theme::text_field(&mut tab.tools.replace)
                                        .id(editor_id.with("replace"))
                                        .desired_width(field_w)
                                        .min_size(egui::vec2(field_w, 26.)),
                                );
                                if rep_resp.changed() {
                                    tab.tools.find_state.clear_prompt();
                                }
                                if !tab.tools.find_state.replace_history.is_empty() {
                                    ui.menu_button("▾", |ui| {
                                        for item in tab.tools.find_state.replace_history.clone() {
                                            if ui.button(&item).clicked() {
                                                tab.tools.replace = item;
                                                tab.tools.find_state.clear_prompt();
                                                ui.close();
                                            }
                                        }
                                    });
                                } else {
                                    ui.label("");
                                }
                                ui.end_row();
                            }
                        });

                    ui.add_space(6.);

                    // Options / Direction / Scope / Origin groups matching TFORMFINDDIALOG.dfm
                    let opts = &mut tab.tools.find_state.options;
                    ui.columns(2, |cols| {
                        cols[0].group(|ui| {
                            ui.strong("Options");
                            ui.checkbox(&mut opts.case_sensitive, "Case sensitive");
                            ui.checkbox(&mut opts.whole_words, "Whole words only");
                            ui.checkbox(&mut opts.regex, "Regular expressions");
                            ui.checkbox(&mut opts.wrap_around, "Wrap around");
                            ui.checkbox(&mut opts.prompt_on_replace, "Prompt on replace");
                            ui.checkbox(&mut opts.replace_template, "Replace with template")
                                .on_hover_text("Expand capture groups ($0, $1, \\1) and escapes (\\n, \\t) in replacement.");
                        });
                        cols[1].vertical(|ui| {
                            ui.group(|ui| {
                                ui.strong("Direction");
                                ui.horizontal(|ui| {
                                    ui.radio_value(&mut opts.direction, find_replace::FindDirection::Forward, "Forward");
                                    ui.radio_value(&mut opts.direction, find_replace::FindDirection::Backward, "Backward");
                                });
                            });
                            ui.add_space(4.);
                            ui.group(|ui| {
                                ui.strong("Scope");
                                ui.horizontal(|ui| {
                                    ui.radio_value(&mut opts.selected_only, false, "Global");
                                    ui.radio_value(&mut opts.selected_only, true, "Selected text");
                                });
                                if ui.small_button("Use current selection").clicked() {
                                    tab.tools.find_selection.capture(&tab.sql, editor_tools::cursor_range(ctx, editor_id));
                                }
                            });
                            ui.add_space(4.);
                            ui.group(|ui| {
                                ui.strong("Origin");
                                ui.horizontal(|ui| {
                                    ui.radio_value(&mut opts.origin, find_replace::FindOrigin::FromCursor, "From cursor");
                                    ui.radio_value(&mut opts.origin, find_replace::FindOrigin::EntireScope, "Entire scope");
                                });
                            });
                        });
                    });

                    ui.add_space(4.);
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut tab.tools.find_state.options.stay_on_top, "Stay on top");
                        ui.checkbox(&mut tab.tools.find_state.options.display_count, "Display count");
                    });

                    let scope = if tab.tools.find_state.options.selected_only {
                        tab.tools.find_selection.range(&tab.sql)
                    } else {
                        Some(0..tab.sql.chars().count())
                    };
                    if scope.is_none() {
                        theme::error_banner(ui, "Select text and click 'Use current selection' before searching Selected text.");
                    }

                    let compiled = if tab.tools.find.is_empty() {
                        Err(String::new())
                    } else {
                        find_replace::compile_pattern(&tab.tools.find, &tab.tools.find_state.options)
                    };
                    if let Err(err) = &compiled
                        && !err.is_empty()
                    {
                        theme::error_banner(ui, err);
                    }
                    let pattern = compiled.ok();

                    if tab.tools.find_state.options.display_count
                        && let (Some(pat), Some(sc)) = (&pattern, &scope)
                    {
                        let count = find_replace::find_all_in_scope(
                            &tab.sql,
                            pat,
                            sc.clone(),
                            tab.tools.find_state.options.whole_words,
                        )
                        .len();
                        ui.label(
                            egui::RichText::new(format!("Matches in scope: {count}"))
                                .small()
                                .color(theme::ThemeTokens::of(ui).text_muted),
                        );
                    }

                    // Interactive Prompt-on-Replace confirmation bar (TREPLACEFORM CBPromptOnReplace)
                    if let Some(prompt) = tab.tools.find_state.pending_prompt.clone() {
                        ui.add_space(4.);
                        ui.group(|ui| {
                            ui.strong("Confirm Replace");
                            ui.label(format!(
                                "Replace {:?} with {:?}?",
                                prompt.matched_text, prompt.replacement
                            ));
                            ui.horizontal_wrapped(|ui| {
                                let advance_prompt = |tab: &mut EditorTab,
                                                      ctx: &egui::Context,
                                                      editor_id: egui::Id,
                                                      pat: &regex::Regex,
                                                      sc: &std::ops::Range<usize>,
                                                      next_from: usize,
                                                      replaced_so_far: usize,
                                                      status: &mut String| {
                                    let mut step_opts = tab.tools.find_state.options.clone();
                                    step_opts.wrap_around = false;
                                    if let Some(next_range) = find_replace::find_match_in_scope(
                                        &tab.sql,
                                        pat,
                                        sc.clone(),
                                        next_from,
                                        &step_opts,
                                        false,
                                    ) {
                                        let b0 = editor_tools::char_to_byte(&tab.sql, next_range.start);
                                        let b1 = editor_tools::char_to_byte(&tab.sql, next_range.end);
                                        let matched_text = tab.sql[b0..b1].to_owned();
                                        let rep = find_replace::expand_replacement(
                                            pat,
                                            &matched_text,
                                            &tab.tools.replace,
                                            tab.tools.find_state.options.replace_template,
                                        );
                                        editor_tools::set_cursor(ctx, editor_id, next_range.clone());
                                        tab.tools.find_state.pending_prompt = Some(find_replace::PendingReplacePrompt {
                                            range: next_range,
                                            matched_text,
                                            replacement: rep,
                                            step_all: true,
                                            replaced_so_far,
                                        });
                                    } else {
                                        tab.tools.find_state.clear_prompt();
                                        let msg = format!("{replaced_so_far} match(es) replaced.");
                                        tab.tools.find_state.status_message = msg.clone();
                                        *status = msg;
                                    }
                                };

                                if ui.button("Yes").clicked() {
                                    let removed = prompt.range.end - prompt.range.start;
                                    let end = replace_find_text(tab, ctx, editor_id, prompt.range.clone(), &prompt.replacement);
                                    let inserted = prompt.replacement.chars().count();
                                    let updated_scope = if tab.tools.find_state.options.selected_only {
                                        scope.clone().map(|sc| {
                                            let new_end = sc.end.saturating_sub(removed) + inserted;
                                            tab.tools.find_selection.updated(&tab.sql, sc.start..new_end);
                                            sc.start..new_end
                                        })
                                    } else {
                                        Some(0..tab.sql.chars().count())
                                    };
                                    editor_tools::set_cursor(ctx, editor_id, end..end);
                                    let count = prompt.replaced_so_far + 1;
                                    if prompt.step_all
                                        && let (Some(pat), Some(sc)) = (&pattern, &updated_scope)
                                    {
                                        let next_from = if tab.tools.find_state.options.direction
                                            == find_replace::FindDirection::Backward
                                        {
                                            prompt.range.start
                                        } else {
                                            end
                                        };
                                        advance_prompt(
                                            tab,
                                            ctx,
                                            editor_id,
                                            pat,
                                            sc,
                                            next_from,
                                            count,
                                            &mut self.workspace.status_text,
                                        );
                                    } else {
                                        tab.tools.find_state.clear_prompt();
                                        let msg = format!("{count} match(es) replaced.");
                                        tab.tools.find_state.status_message = msg.clone();
                                        self.workspace.status_text = msg;
                                    }
                                }
                                if ui.button("No (Skip)").clicked() {
                                    if prompt.step_all
                                        && let (Some(pat), Some(sc)) = (&pattern, &scope)
                                    {
                                        let next_from = if tab.tools.find_state.options.direction
                                            == find_replace::FindDirection::Backward
                                        {
                                            prompt.range.start
                                        } else {
                                            prompt.range.end
                                        };
                                        advance_prompt(
                                            tab,
                                            ctx,
                                            editor_id,
                                            pat,
                                            sc,
                                            next_from,
                                            prompt.replaced_so_far,
                                            &mut self.workspace.status_text,
                                        );
                                    } else {
                                        tab.tools.find_state.clear_prompt();
                                        tab.tools.find_state.status_message = "Skipped match.".into();
                                    }
                                }
                                if ui.button("All").clicked()
                                    && let (Some(pat), Some(sc)) = (&pattern, &scope)
                                {
                                    let rem_scope = if tab.tools.find_state.options.direction
                                        == find_replace::FindDirection::Backward
                                    {
                                        sc.start..prompt.range.end.min(sc.end)
                                    } else {
                                        prompt.range.start.max(sc.start)..sc.end
                                    };
                                    let (rem_count, replaced_str) = find_replace::replace_all_in_scope(
                                        &tab.sql,
                                        pat,
                                        rem_scope.clone(),
                                        &tab.tools.replace,
                                        &tab.tools.find_state.options,
                                    );
                                    if rem_count > 0 {
                                        let end = replace_find_text(tab, ctx, editor_id, rem_scope.clone(), &replaced_str);
                                        if tab.tools.find_state.options.selected_only {
                                            let delta_removed = rem_scope.end - rem_scope.start;
                                            let new_end = sc.end.saturating_sub(delta_removed) + (end - rem_scope.start);
                                            tab.tools.find_selection.updated(&tab.sql, sc.start..new_end);
                                        }
                                    }
                                    tab.tools.find_state.clear_prompt();
                                    let total = prompt.replaced_so_far + rem_count;
                                    let msg = format!("{total} match(es) replaced.");
                                    tab.tools.find_state.status_message = msg.clone();
                                    self.workspace.status_text = msg;
                                }
                                if ui.button("Cancel").clicked() {
                                    tab.tools.find_state.clear_prompt();
                                    tab.tools.find_state.status_message = "Replace cancelled.".into();
                                }
                            });
                        });
                    }

                    // Action buttons matching TFORMFINDDIALOG.dfm & TREPLACEFORM.dfm
                    let cursor = editor_tools::cursor_range(ctx, editor_id).unwrap_or_default();
                    let can_search = scope.is_some() && pattern.is_some();
                    ui.add_space(6.);
                    ui.horizontal_wrapped(|ui| {
                        let find_clicked = ui.add_enabled(can_search, egui::Button::new("Find")).clicked();
                        let find_next_clicked = ui.add_enabled(can_search, egui::Button::new("Find Next")).clicked();
                        if (find_clicked || find_next_clicked)
                            && let (Some(pat), Some(sc)) = (&pattern, &scope)
                        {
                            tab.tools.find_state.record_find_history(&tab.tools.find);
                            tab.tools.find_state.clear_prompt();
                            let from = if tab.tools.find_state.options.direction
                                == find_replace::FindDirection::Backward
                            {
                                cursor.start
                            } else {
                                cursor.end
                            };
                            if let Some(range) = find_replace::find_match_in_scope(
                                &tab.sql,
                                pat,
                                sc.clone(),
                                from,
                                &tab.tools.find_state.options,
                                find_clicked,
                            ) {
                                editor_tools::set_cursor(ctx, editor_id, range);
                                tab.tools.find_state.status_message = "Match found.".into();
                                self.workspace.status_text = "Match found.".into();
                                if !tab.tools.find_state.options.stay_on_top {
                                    close_after_action = true;
                                }
                            } else {
                                tab.tools.find_state.status_message = "No matches found.".into();
                                self.workspace.status_text = "No matches found.".into();
                            }
                        }

                        if ui.add_enabled(can_search, egui::Button::new("Find All")).clicked()
                            && let (Some(pat), Some(sc)) = (&pattern, &scope)
                        {
                            tab.tools.find_state.record_find_history(&tab.tools.find);
                            tab.tools.find_state.clear_prompt();
                            let hits = find_replace::find_all_in_scope(
                                &tab.sql,
                                pat,
                                sc.clone(),
                                tab.tools.find_state.options.whole_words,
                            );
                            let msg = format!("{} match(es) found.", hits.len());
                            tab.tools.find_state.find_all_results = hits;
                            tab.tools.find_state.status_message = msg.clone();
                            self.workspace.status_text = msg;
                        }

                        if tab.tools.find_state.replace_mode {
                            if ui.add_enabled(can_search, egui::Button::new("Replace")).clicked()
                                && let (Some(pat), Some(sc)) = (&pattern, &scope)
                            {
                                tab.tools.find_state.record_find_history(&tab.tools.find);
                                tab.tools.find_state.record_replace_history(&tab.tools.replace);
                                let from = if tab.tools.find_state.options.direction
                                    == find_replace::FindDirection::Backward
                                {
                                    cursor.end
                                } else {
                                    cursor.start
                                };
                                if let Some(range) = find_replace::find_match_in_scope(
                                    &tab.sql,
                                    pat,
                                    sc.clone(),
                                    from,
                                    &tab.tools.find_state.options,
                                    false,
                                ) {
                                    let b0 = editor_tools::char_to_byte(&tab.sql, range.start);
                                    let b1 = editor_tools::char_to_byte(&tab.sql, range.end);
                                    let matched_text = tab.sql[b0..b1].to_owned();
                                    let rep = find_replace::expand_replacement(
                                        pat,
                                        &matched_text,
                                        &tab.tools.replace,
                                        tab.tools.find_state.options.replace_template,
                                    );
                                    if tab.tools.find_state.options.prompt_on_replace {
                                        editor_tools::set_cursor(ctx, editor_id, range.clone());
                                        tab.tools.find_state.pending_prompt = Some(find_replace::PendingReplacePrompt {
                                            range,
                                            matched_text,
                                            replacement: rep,
                                            step_all: false,
                                            replaced_so_far: 0,
                                        });
                                    } else {
                                        let removed = range.end - range.start;
                                        let end = replace_find_text(tab, ctx, editor_id, range, &rep);
                                        if tab.tools.find_state.options.selected_only {
                                            tab.tools.find_selection.updated(
                                                &tab.sql,
                                                sc.start..sc.end.saturating_sub(removed) + rep.chars().count(),
                                            );
                                        }
                                        editor_tools::set_cursor(ctx, editor_id, end..end);
                                        tab.tools.find_state.status_message = "1 match replaced.".into();
                                        self.workspace.status_text = "1 match replaced.".into();
                                    }
                                } else {
                                    tab.tools.find_state.status_message = "No matches found.".into();
                                    self.workspace.status_text = "No matches found.".into();
                                }
                            }

                            if ui.add_enabled(can_search, egui::Button::new("Replace All")).clicked()
                                && let (Some(pat), Some(sc)) = (&pattern, &scope)
                            {
                                tab.tools.find_state.record_find_history(&tab.tools.find);
                                tab.tools.find_state.record_replace_history(&tab.tools.replace);
                                if tab.tools.find_state.options.prompt_on_replace {
                                    let from = if tab.tools.find_state.options.direction
                                        == find_replace::FindDirection::Backward
                                    {
                                        cursor.end
                                    } else {
                                        cursor.start
                                    };
                                    if let Some(range) = find_replace::find_match_in_scope(
                                        &tab.sql,
                                        pat,
                                        sc.clone(),
                                        from,
                                        &tab.tools.find_state.options,
                                        true,
                                    ) {
                                        let b0 = editor_tools::char_to_byte(&tab.sql, range.start);
                                        let b1 = editor_tools::char_to_byte(&tab.sql, range.end);
                                        let matched_text = tab.sql[b0..b1].to_owned();
                                        let rep = find_replace::expand_replacement(
                                            pat,
                                            &matched_text,
                                            &tab.tools.replace,
                                            tab.tools.find_state.options.replace_template,
                                        );
                                        editor_tools::set_cursor(ctx, editor_id, range.clone());
                                        tab.tools.find_state.pending_prompt = Some(find_replace::PendingReplacePrompt {
                                            range,
                                            matched_text,
                                            replacement: rep,
                                            step_all: true,
                                            replaced_so_far: 0,
                                        });
                                    } else {
                                        tab.tools.find_state.status_message = "0 match(es) replaced.".into();
                                        self.workspace.status_text = "0 match(es) replaced.".into();
                                    }
                                } else {
                                    let (count, replacement) = find_replace::replace_all_in_scope(
                                        &tab.sql,
                                        pat,
                                        sc.clone(),
                                        &tab.tools.replace,
                                        &tab.tools.find_state.options,
                                    );
                                    if count > 0 {
                                        let end = replace_find_text(tab, ctx, editor_id, sc.clone(), &replacement);
                                        if tab.tools.find_state.options.selected_only {
                                            tab.tools.find_selection.updated(&tab.sql, sc.start..end);
                                        }
                                    }
                                    let msg = format!("{count} match(es) replaced.");
                                    tab.tools.find_state.status_message = msg.clone();
                                    self.workspace.status_text = msg;
                                }
                            }
                        }

                        if ui.button("Close").clicked() {
                            close_after_action = true;
                        }
                    });

                    if !tab.tools.find_state.status_message.is_empty() {
                        ui.add_space(4.);
                        ui.label(
                            egui::RichText::new(&tab.tools.find_state.status_message)
                                .small()
                                .color(theme::ThemeTokens::of(ui).text_muted),
                        );
                    }

                    // Find All jump list
                    if !tab.tools.find_state.find_all_results.is_empty() {
                        ui.add_space(6.);
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.strong(format!("Find All Results ({})", tab.tools.find_state.find_all_results.len()));
                            if ui.small_button("Clear").clicked() {
                                tab.tools.find_state.find_all_results.clear();
                            }
                        });
                        egui::ScrollArea::vertical()
                            .id_salt(editor_id.with("find-all-list"))
                            .max_height(130.)
                            .show(ui, |ui| {
                                for hit in tab.tools.find_state.find_all_results.clone() {
                                    let label = format!("Ln {}, Col {}: {}", hit.line, hit.col, hit.preview);
                                    if ui.selectable_label(false, label).clicked() {
                                        editor_tools::set_cursor(ctx, editor_id, hit.range);
                                        if !tab.tools.find_state.options.stay_on_top {
                                            close_after_action = true;
                                        }
                                    }
                                }
                            });
                    }
                });
            });

        // Nested Macro Save / Load / Edit modal
        find_replace::render_macro_dialog(
            ctx,
            editor_id.with("find-dialog"),
            &mut tab.tools.find_state,
            &mut tab.tools.find,
            &mut tab.tools.replace,
            &mut self.find_macros,
            &mut self.workspace.status_text,
        );

        if !open || close_after_action {
            tab.tools.find_open = false;
            tab.tools.find_state.clear_prompt();
            tab.tools.find_state.macro_dialog = None;
            tab.tools.focus_after_find = true;
            ctx.request_repaint();
        }
    }

    fn render_execution_toolbar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, has_sql: bool, running: bool) {
        let palette = theme::ThemeTokens::of(ui);
        egui::Frame::new().fill(palette.bg_editor_toolbar)
            .inner_margin(egui::Margin::symmetric(5, 2))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                egui::ScrollArea::horizontal().id_salt("sql-execution-toolbar").show(ui, |ui| ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            let ready = !running && has_sql;
            if voad_icons::split_button_with_label(ui, voad_icons::RUN_STMT, "Run", ready, |ui| {
                if ui.button("Execute Statement (F9)").clicked() { self.run_statement(ctx); ui.close(); }
                if ui.button("Verify Without Execution (Ctrl+F9)").clicked() {
                    self.verify_editor_statement(ctx);
                    ui.close();
                }
                if ui.button("PL/SQL Debugger").clicked() {
                    self.workspace.debugger.open = true;
                    ui.close();
                }
                if ui.button("Explain Plan (Ctrl+E)").clicked() { self.run_explain(ctx); ui.close(); }
                if ui.button("Quest SQL Optimizer…").clicked() { self.open_quest_for_editor(ctx); ui.close(); }
                ui.checkbox(&mut self.workspace.query_viewer.threaded, "Execute read queries in threads");
            }).clicked() { self.run_statement(ctx); }
            if voad_icons::split_button_with_label(ui, voad_icons::ED_STOP, "Stop", running, |ui| {
                if ui.button("Cancel Query").clicked() { self.cancel_active_editor(); ui.close(); }
                if ui.button("Query Viewer").clicked() {
                    self.workspace.editor_tabs[self.workspace.active_editor_idx].reveal(EditorBottomTab::QueryViewer);
                    self.workspace.editor_tabs[self.workspace.active_editor_idx].tools.results_pane = ResultsPane::Docked;
                    ui.close();
                }
            }).clicked() { self.cancel_active_editor(); }
            theme::toolbar_separator(ui);
            if voad_icons::split_button_with_label(ui, voad_icons::RUN_SCRIPT, "Run Script", ready, |ui| {
                if ui.button("Execute Script (F5)").clicked() { self.run_script(ctx); ui.close(); }
                if ui.button("Script Output").clicked() {
                    self.workspace.editor_tabs[self.workspace.active_editor_idx].reveal(EditorBottomTab::ScriptOutput);
                    self.workspace.editor_tabs[self.workspace.active_editor_idx].tools.results_pane = ResultsPane::Docked;
                    ui.close();
                }
            }).clicked() { self.run_script(ctx); }
            theme::toolbar_separator(ui);
            if ui.add_enabled(ready, egui::Button::image_and_text(
                        voad_icons::img(ui, voad_icons::EXPLAIN_PLAN, 16.), "Explain Ctrl+E",
                    ).frame_when_inactive(false)).clicked() {
                self.run_explain(ctx);
            }
            theme::toolbar_separator(ui);
            if voad_icons::icon_btn(ui, voad_icons::ED_QUERY_VIEWER, "Query Viewer").clicked() {
                let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
                tab.reveal(EditorBottomTab::QueryViewer);
                tab.tools.results_pane = ResultsPane::Docked;
                tab.tools.fullscreen = false;
            }

                    theme::toolbar_separator(ui);
                    if ui.add_enabled(ready, egui::Button::image_and_text(
                        voad_icons::img(ui, voad_icons::FORMAT, 16.), "Format",
                    ).frame_when_inactive(false)).on_hover_text("Format SQL (Ctrl+Shift+F)").clicked() {
                        self.format_active_document(ctx, false);
                    }
                    let writable = !running && self.active_session().is_some_and(|session| !session.read_only);
                    for (icon, label, command) in [
                        (voad_icons::COMMIT, "Commit", "commit"),
                        (voad_icons::ROLLBACK, "Rollback", "rollback"),
                    ] {
                        if voad_icons::toolbar_button(ui, icon, label, writable).clicked() {
                            self.run_tx_op(ctx, command);
                        }
                    }
                    theme::toolbar_separator(ui);
                    if voad_icons::toolbar_button(
                        ui,
                        editor_prefs::icon_indent(),
                        "Increase Indent (Tab)",
                        true,
                    )
                    .clicked()
                    {
                        self.indent_active_editor(ctx, false);
                    }
                    if voad_icons::toolbar_button(
                        ui,
                        editor_prefs::icon_unindent(),
                        "Decrease Indent (Shift+Tab)",
                        true,
                    )
                    .clicked()
                    {
                        self.indent_active_editor(ctx, true);
                    }
                    theme::toolbar_separator(ui);
                    let mut prefs_changed = false;
                    let mut do_fold_all = false;
                    let mut do_unfold_all = false;
                    let mut do_backup_now = false;
                    let rec_count = self.pending_recovery.len();
                    let ed_menu_label = if rec_count > 0 {
                        format!("Editor ({rec_count} backup) ▾")
                    } else {
                        "Editor ▾".to_owned()
                    };
                    ui.menu_button(ed_menu_label, |ui| {
                        ui.strong("Word Wrap");
                        if ui.checkbox(&mut self.editor_prefs.word_wrap, "Word Wrap").changed() {
                            prefs_changed = true;
                        }
                        if ui
                            .checkbox(
                                &mut self.editor_prefs.show_word_wrap_indicator,
                                "Show Word Wrap Indicator",
                            )
                            .changed()
                        {
                            prefs_changed = true;
                        }
                        ui.menu_button(
                            format!("Break on: {}", self.editor_prefs.word_wrap_mode.label()),
                            |ui| {
                                for m in editor_prefs::WordWrapMode::ALL {
                                    if ui
                                        .radio_value(&mut self.editor_prefs.word_wrap_mode, m, m.label())
                                        .changed()
                                    {
                                        prefs_changed = true;
                                    }
                                }
                            },
                        );
                        ui.separator();
                        ui.strong("Folding");
                        if ui
                            .checkbox(&mut self.editor_prefs.folding_enabled, "Enable Folding")
                            .changed()
                        {
                            prefs_changed = true;
                        }
                        if ui.button("Fold All").clicked() {
                            do_fold_all = true;
                            ui.close();
                        }
                        if ui.button("Unfold All").clicked() {
                            do_unfold_all = true;
                            ui.close();
                        }
                        ui.menu_button(
                            format!("Style: {}", self.editor_prefs.folding_style.label()),
                            |ui| {
                                for s in editor_prefs::FoldingStyle::ALL {
                                    if ui
                                        .radio_value(&mut self.editor_prefs.folding_style, s, s.label())
                                        .changed()
                                    {
                                        prefs_changed = true;
                                    }
                                }
                            },
                        );
                        ui.separator();
                        ui.strong("Whitespace & Display");
                        if ui
                            .checkbox(&mut self.editor_prefs.show_whitespace, "Show Whitespace (· →)")
                            .changed()
                        {
                            prefs_changed = true;
                        }
                        if ui
                            .checkbox(&mut self.editor_prefs.show_eol, "Show EOL (¶)")
                            .changed()
                        {
                            prefs_changed = true;
                        }
                        if ui
                            .checkbox(
                                &mut self.editor_prefs.show_indent_guides,
                                "Show Indentation Guides",
                            )
                            .changed()
                        {
                            prefs_changed = true;
                        }
                        if ui
                            .checkbox(&mut self.editor_prefs.show_line_numbers, "Show Line Numbers")
                            .changed()
                        {
                            prefs_changed = true;
                        }
                        ui.separator();
                        ui.strong("Tabs & Indentation");
                        ui.menu_button(
                            format!(
                                "Tab Mode: {} ({})",
                                self.editor_prefs.tab_mode.label(),
                                self.editor_prefs.tab_stops
                            ),
                            |ui| {
                                for m in editor_prefs::TabMode::ALL {
                                    if ui
                                        .radio_value(&mut self.editor_prefs.tab_mode, m, m.label())
                                        .changed()
                                    {
                                        prefs_changed = true;
                                    }
                                }
                            },
                        );
                        if ui
                            .checkbox(&mut self.editor_prefs.auto_indent, "Auto Indent")
                            .changed()
                        {
                            prefs_changed = true;
                        }
                        ui.separator();
                        if ui.button("Configure Lexers / Styling…").clicked() {
                            self.show_lexer_modal = true;
                            ui.close();
                        }
                        if ui.button("Backup Tabs Now").clicked() {
                            do_backup_now = true;
                            ui.close();
                        }
                        if ui
                            .button(format!("Editor Recovery… ({rec_count})"))
                            .clicked()
                        {
                            self.show_recovery_modal = true;
                            ui.close();
                        }
                    });
                    if prefs_changed {
                        self.save_editor_prefs();
                    }
                    if do_fold_all {
                        self.fold_all_active_editor();
                    }
                    if do_unfold_all {
                        self.unfold_all_active_editor();
                    }
                    if do_backup_now {
                        self.backup_editors_now();
                    }
                    theme::toolbar_separator(ui);
                    desktop_menu(ui, &mut self.workspace.editor_tabs[self.workspace.active_editor_idx]);
                }));
            });
        ui.add(egui::Separator::default().spacing(1.));
    }

    pub(super) fn render_editor_view(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        self.maybe_autosave_editors();
        if !self.pending_recovery.is_empty() {
            let count = self.pending_recovery.len();
            let mut open_rec = false;
            let mut dismiss_rec = false;
            egui::Frame::new()
                .fill(theme::ThemeTokens::of(ui).bg_sidebar)
                .inner_margin(egui::Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.strong(format!(
                            "Editor Recovery: {count} autosaved tab backup(s) available."
                        ));
                        if ui.small_button("Open Recovery…").clicked() {
                            open_rec = true;
                        }
                        if ui.small_button("Dismiss").clicked() {
                            dismiss_rec = true;
                        }
                    });
                });
            if open_rec {
                self.show_recovery_modal = true;
            } else if dismiss_rec {
                self.pending_recovery.clear();
            }
        }
        self.editor_shortcuts(ctx);
        let fullscreen = self.workspace.editor_tabs[self.workspace.active_editor_idx]
            .tools
            .fullscreen;
        let tab_idx = self.workspace.active_editor_idx;
        let has_sql = self.workspace.editor_tabs[tab_idx].kind.executable();
        let mut close_tab = None;
        let mut next_connection = None;
        let compact = ui.available_width() < 740.;
        if self.editor_prefs.file_toolbar {
        egui::ScrollArea::horizontal().id_salt("editor-file-actions").show(ui, |ui| ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            if voad_icons::split_button(ui, voad_icons::ED_CONNECTION, "Connection", true, |ui| {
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
            if voad_icons::split_button(ui, voad_icons::ED_SQL, "New SQL Tab (Ctrl+N)", true, |ui| {
                self.editor_new_tab_menu(ui);
            }).clicked() {
                self.workspace.open_editor("Editor", String::new());
            }
            if voad_icons::icon_btn(ui, voad_icons::ED_NEW_PLSQL, "New PL/SQL Tab").clicked() {
                self.workspace.open_worksheet(DocumentKind::PlSql, String::new());
            }
            let tab = &self.workspace.editor_tabs[self.workspace.active_editor_idx];
            let tab_idle = !self.workspace.query_viewer.is_running(tab.id);
            if voad_icons::toolbar_button(ui, voad_icons::ED_CLOSE_TAB, "Close Tab", tab_idle).clicked() {
                close_tab = Some(tab.id);
            }
            ui.separator();
            if voad_icons::split_button(ui, voad_icons::ED_OPEN, "Open File", true, |ui| {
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
            if voad_icons::icon_btn(ui, voad_icons::ED_SAVE, "Save SQL file (Ctrl+S)").clicked() {
                self.editor_save_file();
            }
            if voad_icons::icon_btn(ui, voad_icons::ED_SAVE_AS, "Save As").clicked() {
                let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
                tab.tools.file_dialog = Some((true, tab.tools.file_path.clone().unwrap_or_default()));
            }
            let dirty = self.workspace.editor_tabs.iter().any(|tab| tab.sql != tab.tools.saved_sql);
            if voad_icons::toolbar_button(ui, voad_icons::ED_SAVE_ALL, "Save All", dirty).clicked() {
                self.editor_save_all();
            }
            ui.separator();
            let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
            let can_reload = tab.tools.file_path.is_some() && tab.sql == tab.tools.saved_sql;
            if voad_icons::toolbar_button(ui, voad_icons::ED_RELOAD_FILE, "Reload File", can_reload).clicked()
                && let Some(path) = &tab.tools.file_path
            {
                self.workspace.status_text = self.files.start(tab,path.clone(),false,false);
            }
            ui.separator();
            if voad_icons::split_button(ui, voad_icons::FORMAT, "Format SQL (Ctrl+Shift+F)", has_sql, |ui| {
                if ui.button("Format Case Only").clicked() {
                    self.format_active_document(ctx, true);
                    ui.close();
                }
                if ui.button("Formatter Options…").clicked() {
                    self.formatter_options.open = true;
                    self.switch_view(ctx, ActiveView::Options);
                    ui.close();
                }
            }).clicked() {
                self.format_active_document(ctx, false);
            }
            if voad_icons::split_button(ui, voad_icons::ED_MAKE_CODE, "Make Code Statement", has_sql, |ui| {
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
            if voad_icons::toolbar_button(ui, voad_icons::ED_STRIP_CODE, "Strip Code Statement", has_sql).clicked() {
                let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
                tab.sql = sql_engine::strip_code(&tab.sql);
            }
            if voad_icons::icon_btn(ui, voad_icons::RECALL, "SQL Recall (F8)").clicked() {
                self.recall_items = self.store.list_sql_recall(false, None).unwrap_or_default();
                self.workspace.show_recall_modal = true;
            }
            if voad_icons::icon_btn(ui, voad_icons::ANALYZE, "Analyze Code").clicked() {
                let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
                tab.analyze();
                tab.reveal(EditorBottomTab::CodeAnalysis);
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
                let owner = self.workspace.active_window;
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
                            let _ = tx.send(AsyncMsg::Workspace(sid, WorkspaceMsg::TxMessage(owner, msg)));
                            ctx.request_repaint();
                        }
                    });
                }
            }
        }));
        }
        if let Some((id, schema)) = next_connection {
            self.select_connection(Some(id), &schema);
            ctx.request_repaint();
            return;
        }
        if let Some(id) = close_tab {
            self.request_editor_close(ctx, vec![id]);
            return;
        }
        if !fullscreen {
            theme::tab_strip(ui, self, |ui, app| {
                egui::ScrollArea::horizontal().id_salt("worksheet-tabs").scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.;
                let active = app.workspace.editor_tabs[app.workspace.active_editor_idx].id;
                let reveal = theme::tab_selection_changed(ui, Some(active));
                let tabs = app
                    .workspace
                    .editor_tabs
                    .iter()
                    .map(|tab| (tab.id, tab.title.clone(), tab.kind.icon(), tab.sql != tab.tools.saved_sql))
                    .collect::<Vec<_>>();
                for (id, title, icon, modified) in tabs {
                    let label = if modified {
                        format!("{title} *")
                    } else {
                        title
                    };
                    let closable = (app.workspace.editor_tabs.len() > 1).then_some("Close Editor tab");
                    let (response, closed) = ui.push_id(id, |ui| {
                        theme::modern_tab(ui, Some(icon), &label, id == active, closable)
                    }).inner;
                    if id == active && reveal {
                        response.scroll_to_me(None);
                    }
                    if response.clicked() {
                        app.workspace.activate(WindowId::Editor(id));
                    }
                    response.context_menu(|ui| app.editor_tab_menu(ui, id));
                    if closed {
                        app.request_editor_close(ctx, vec![id]);
                    }
                }
                }));
            }, |ui, app| {
                theme::tab_menu(ui, "+", "New worksheet", |ui| app.editor_new_tab_menu(ui));
                theme::tab_menu(ui, "⌄", "Open worksheets", |ui| {
                    let choices = app.workspace.editor_tabs.iter().enumerate().map(|(i, tab)| {
                        (tab.id, tab.title.clone(), Some(tab.kind.icon()), i == app.workspace.active_editor_idx)
                    });
                    if let Some(id) = theme::pick_tab(ui, choices) {
                        app.workspace.activate(WindowId::Editor(id));
                    }
                });
            });
            if self.workspace.view() != Some(ActiveView::Editor) {
                ctx.request_repaint();
                return;
            }
            ui.separator();
        }

        self.render_editor_find(ctx, ui);
        let has_sql = self.workspace.editor_tabs[self.workspace.active_editor_idx].kind.executable();
        let running = self.workspace.query_viewer.is_running(self.workspace.editor_tabs[self.workspace.active_editor_idx].id);
        if self.workspace.editor_tabs[self.workspace.active_editor_idx].kind == DocumentKind::Rman {
            self.render_rman_toolbar(ctx, ui);
        } else {
            self.render_execution_toolbar(ctx, ui, has_sql, running);
        }
        let tab_idx = self.workspace.active_editor_idx;
        let tab = &mut self.workspace.editor_tabs[tab_idx];
        let has_sql = tab.kind.executable() || tab.kind == DocumentKind::Rman;
        let fullscreen = tab.tools.fullscreen;
        let full_grid = tab.tools.fullscreen_grid;
        let dock = tab.tools.results_dock;
        let results_visible = has_sql && !fullscreen
            && (full_grid || tab.tools.results_pane == ResultsPane::Docked && dock == ResultsDock::Bottom);
        let side_results = has_sql && !fullscreen && !full_grid && tab.tools.results_pane == ResultsPane::Docked
            && matches!(dock, ResultsDock::Top | ResultsDock::Left | ResultsDock::Right);
        let editor_tab_id = tab.id;
        tab.tools.outline.sync(ctx, &tab.sql, !fullscreen && !full_grid && tab.tools.navigator_open,
            self.editor_prefs.folding_enabled, !tab.tools.folded_lines.is_empty());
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
                if pane_rail(ui, voad_icons::ED_NAV, "Navigator", "Show Navigator") {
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
                                let index = &self.workspace.editor_tabs[tab_idx].tools.outline;
                                let nav = &index.nodes;
                                if index.loading() {
                                    ui.spinner();
                                } else if nav.is_empty() {
                                    ui.weak("No objects detected yet.");
                                } else {
                                    for n in nav {
                                        if ui.add(egui::Button::new(format!("{} · {}", n.name, n.line))
                                            .frame_when_inactive(false).truncate()).on_hover_text(format!("{} · {}", n.name, n.kind)).clicked()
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

        if side_results {
            // Keep short-window adjustments separate from the user's full-size split.
            let compact = dock == ResultsDock::Top && ui.available_height() < 320.;
            let key = if compact { "compact-results-dock" } else { "results-dock" };
            let id = egui::IdSalt::new((key, editor_tab_id, dock.label(), self.active_session_id.as_deref()));
            let top_limit = (ui.available_height() - 86.).max(100.);
            let panel = match dock {
                ResultsDock::Top => {
                    let max = top_limit;
                    let min = if self.workspace.editor_tabs[tab_idx].bottom_tab == EditorBottomTab::DataGrid {
                        editor_grid::min_results_height(compact).min(max)
                    } else { 100. };
                    let initial = if compact { ui.available_height() * 0.62 } else { 220. };
                    egui::Panel::top(id).default_size(initial.clamp(min, max)).size_range(min..=max)
                }
                ResultsDock::Left => egui::Panel::left(id).default_size(340.)
                    .size_range(190.0..=(ui.available_width() - 150.).max(190.)),
                _ => egui::Panel::right(id).default_size(340.)
                    .size_range(190.0..=(ui.available_width() - 150.).max(190.)),
            };
            let limit = if dock == ResultsDock::Top { top_limit } else { f32::INFINITY };
            bounded_split(ui, panel.resizable(true), id, limit, |ui| {
                // Keep the splitter independent of the grid's desired size. Feeding
                // the content overflow back into PanelState grows it on each repaint.
                let rect = ui.available_rect_before_wrap();
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                child.shrink_clip_rect(rect);
                self.render_results(ctx, &mut child, tab_idx);
                ui.advance_cursor_after_rect(rect);
            });
        }
        egui::CentralPanel::default().frame(theme::content_frame(ui)).show(ui, |ui| {
            let editor_id = self.editor_id();
            let mut action = None;
            let split_height = (ui.available_height() * 0.52).max(48.);
            let compact = ui.available_height() < 320.;
            let split_max = (ui.available_height() - editor_grid::min_results_height(compact)
                .min((ui.available_height() - 84.).max(84.))).max(38.);
            let split_name = egui::IdSalt::new(if compact { "compact_statement_split" } else { "editor_statement_split" });
            let split = egui::Panel::top(split_name).resizable(true)
                .default_size(split_height.min(split_max)).size_range(38.0..=split_max);
            if std::mem::take(&mut self.workspace.editor_tabs[tab_idx].tools.reset_split) {
                for key in ["compact-results-dock", "results-dock"] {
                    for side in [ResultsDock::Left, ResultsDock::Right, ResultsDock::Top] {
                        let salt = egui::IdSalt::new((key, editor_tab_id, side.label(), self.active_session_id.as_deref()));
                        ctx.data_mut(|data| data.remove::<egui::containers::panel::PanelState>(ui.scope_id().with(salt)));
                    }
                }
                for name in ["compact_statement_split", "editor_statement_split"] {
                    ctx.data_mut(|data| data.remove::<egui::containers::panel::PanelState>(ui.scope_id().with(egui::IdSalt::new(name))));
                }
            }
            let primary = self.primary_editor_id();
            let split_editor = self.workspace.editor_tabs[tab_idx].tools.split_editor;
            let mut render_text = |ui: &mut egui::Ui, editor_id: egui::Id, secondary: bool| {
                let editor_h = ui.available_height().max(30.);
                let editor_width = ui.available_width();
                let ed_prefs = self.editor_prefs.clone();
                let scroll = if ed_prefs.word_wrap {
                    egui::ScrollArea::vertical()
                } else {
                    egui::ScrollArea::both()
                };
                scroll
                    .id_salt(("sql_editor_scroll", secondary))
                    .max_height(editor_h)
                    .min_scrolled_height(editor_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.;
                    let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
                    let dark = ui.visuals().dark_mode;
                    let palette = theme::ThemeTokens::of(ui);
                    let font_size = ed_prefs.lexer.font_size.clamp(8.0, 28.0);
                    let font = egui::FontId::monospace(font_size);
                    let fold_col_w = if ed_prefs.folding_enabled { 20. } else { 0. };
                    let num_col_w = if ed_prefs.show_line_numbers { 42. } else { 8. };
                    let gutter_width = num_col_w + fold_col_w;
                    let (mut gutter, _) = ui.allocate_exact_size(
                        egui::vec2(gutter_width, editor_h),
                        egui::Sense::hover(),
                    );
                    if !ed_prefs.folding_enabled && !tab.tools.folded_lines.is_empty() {
                        tab.tools.folded_lines.clear();
                    }
                    let fold_regions = &tab.tools.outline.folds;
                    let has_folds = !tab.tools.folded_lines.is_empty() && !fold_regions.is_empty();
                    let folded_view = has_folds.then(|| {
                        editor_prefs::build_folded_view(&tab.sql, fold_regions, &tab.tools.folded_lines)
                    });
                    let mut folded_buf = folded_view
                        .as_ref()
                        .map(|v| v.display_text.clone())
                        .unwrap_or_default();

                    let executable = tab.kind.executable();
                    let text_area_w = (editor_width - gutter_width - ui.spacing().item_spacing.x - 16.).max(80.);
                    let wrap_w = ed_prefs.word_wrap.then_some((text_area_w - 20.).max(80.));
                    let mut prefs_for_layout = ed_prefs.clone();
                    if !executable {
                        prefs_for_layout.lexer.language = editor_prefs::LexerLanguage::PlainText;
                    }
                    let mut syntax = |ui: &egui::Ui, text: &dyn egui::TextBuffer, _wrap: f32| {
                        worksheet::layout(ui, text.as_str(), dark, &prefs_for_layout, wrap_w)
                    };
                    let background = ui.painter().add(egui::Shape::Noop);
                    let active_line = ui.painter().add(egui::Shape::Noop);
                    let before_edit = (tab.tools.bookmarks.iter().any(Option::is_some)
                        && ctx.memory(|memory| memory.has_focus(editor_id))
                        && ui.input(|input| !input.events.is_empty()))
                    .then(|| tab.sql.clone());

                    let buffer = if folded_view.is_some() { &mut folded_buf } else { &mut tab.sql };
                    let selection = worksheet::Highlight::begin(ui,editor_id,buffer);
                    let mut edit = egui::TextEdit::multiline(buffer)
                        .id(editor_id)
                        .code_editor()
                        .lock_focus(true)
                        .desired_width(text_area_w)
                        .min_size(egui::vec2(0., (editor_h - 6.).max(24.)))
                        .layouter(&mut syntax)
                        .margin(egui::Margin::symmetric(10, 6))
                        .background_color(egui::Color32::TRANSPARENT)
                        .show(ui);

                    if let Some(selection) = selection { selection.finish(ui, &mut edit); }
                    if edit.response.changed()
                        && let Some(view) = &folded_view
                    {
                        let (spliced, next_folds) =
                            editor_prefs::splice_folded_edit(view, &folded_buf, &tab.tools.folded_lines);
                        tab.sql = spliced;
                        tab.tools.folded_lines = next_folds;
                    }

                    ui.painter().set(
                        background,
                        egui::Shape::rect_filled(edit.response.rect, 4., palette.bg_content),
                    );
                    let caret = edit.cursor_range.map(|range| {
                        edit.galley
                            .pos_from_cursor(range.primary)
                            .translate(edit.galley_pos.to_vec2())
                    });
                    if edit.response.has_focus() {
                        if tab.tools.secondary_focused != secondary {
                            tab.tools.dismiss_completion();
                        }
                        tab.tools.secondary_focused = secondary;
                        tab.tools.caret_anchor = caret.map(|rect| rect.left_bottom());
                    }
                    if let Some(caret) = caret.filter(|_| self.options.highlight_current_line) {
                        let clip = edit.text_clip_rect.intersect(ui.clip_rect());
                        let band = egui::Rect::from_x_y_ranges(clip.x_range(), caret.y_range())
                            .intersect(clip);
                        if band.is_positive() {
                            ui.painter()
                                .set(active_line, egui::Shape::rect_filled(band, 0., palette.bg_gutter));
                        }
                    }

                    gutter.max.y = gutter.max.y.max(edit.response.rect.bottom());
                    let gutter_clip = gutter.intersect(ui.clip_rect());
                    let painter = ui.painter_at(gutter_clip);
                    painter.rect_filled(gutter_clip, 0., palette.bg_gutter);
                    painter.vline(
                        gutter.right() - 0.5,
                        gutter_clip.y_range(),
                        egui::Stroke::new(1., palette.border_hairline),
                    );
                    if edit.response.changed()
                        && let Some(before) = before_edit
                    {
                        editor_tools::remap_bookmarks(&mut tab.tools.bookmarks, &before, &tab.sql);
                    }
                    let mut line_bookmarks = [None; 10];
                    for (index, position) in tab.tools.bookmarks.iter().enumerate() {
                        if let Some(position) = position {
                            line_bookmarks[index] = Some(
                                tab.sql[..editor_tools::char_to_byte(&tab.sql, *position)]
                                    .bytes()
                                    .filter(|byte| *byte == b'\n')
                                    .count(),
                            );
                        }
                    }

                    // Build logical line index per galley row (accurate with Word Wrap + Folding)
                    let rows = &edit.galley.rows;
                    let mut row_meta: Vec<(usize, bool)> = Vec::with_capacity(rows.len());
                    let mut disp_line = 0usize;
                    for (r_idx, _) in rows.iter().enumerate() {
                        let wrapped = r_idx > 0 && !rows[r_idx - 1].ends_with_newline;
                        if r_idx > 0 && !wrapped {
                            disp_line += 1;
                        }
                        row_meta.push((disp_line, wrapped));
                    }

                    let first = rows.partition_point(|row| {
                        row.rect().bottom() + edit.galley_pos.y < gutter_clip.top()
                    });
                    let mut toggle_fold_line: Option<usize> = None;
                    for (r_idx, row) in rows.iter().enumerate().skip(first) {
                        let rect = row.rect().translate(edit.galley_pos.to_vec2());
                        if rect.top() > gutter_clip.bottom() {
                            break;
                        }
                        let (d_line, is_wrapped) = row_meta[r_idx];
                        let src_line = folded_view
                            .as_ref()
                            .and_then(|v| v.display_to_source_line.get(d_line).copied())
                            .unwrap_or(d_line);
                        let active = caret.is_some_and(|caret| rect.y_range().contains(caret.center().y));
                        let color = if active {
                            palette.info
                        } else {
                            palette.text_muted_on_chrome
                        };
                        if active {
                            let band = egui::Rect::from_x_y_ranges(gutter.x_range(), rect.y_range());
                            painter.rect_filled(band, 0., palette.selection);
                        }
                        if is_wrapped {
                            if ed_prefs.word_wrap && ed_prefs.show_word_wrap_indicator {
                                painter.text(
                                    egui::pos2(gutter.left() + num_col_w - 6., rect.center().y),
                                    egui::Align2::RIGHT_CENTER,
                                    "↩",
                                    font.clone(),
                                    palette.text_muted,
                                );
                            }
                        } else {
                            if let Some(mark) =
                                line_bookmarks.iter().position(|line| *line == Some(src_line))
                            {
                                painter.text(
                                    egui::pos2(gutter.left() + 4., rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    mark.to_string(),
                                    font.clone(),
                                    palette.info,
                                );
                            }
                            if tab.tools.diagnostics.iter().any(|d| d.source.is_some_and(|at| at.line == src_line)) {
                                painter.circle_filled(egui::pos2(gutter.left() + 12., rect.center().y), 5., palette.destructive);
                            }
                            if ed_prefs.show_line_numbers {
                                painter.text(
                                    egui::pos2(gutter.left() + num_col_w - 4., rect.center().y),
                                    egui::Align2::RIGHT_CENTER,
                                    (src_line + 1).to_string(),
                                    font.clone(),
                                    color,
                                );
                            }
                            if ed_prefs.folding_enabled
                                && tab.tools.outline.folds.iter().any(|r| r.start_line == src_line)
                            {
                                let is_folded = tab.tools.folded_lines.contains(&src_line);
                                let glyph = ed_prefs.folding_style.glyph(is_folded);
                                let fold_rect = egui::Rect::from_min_max(
                                    egui::pos2(gutter.right() - fold_col_w, rect.top()),
                                    egui::pos2(gutter.right() - 1., rect.bottom()),
                                );
                                painter.text(
                                    fold_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    glyph,
                                    egui::FontId::monospace((font_size - 2.0).max(9.0)),
                                    if is_folded { palette.info } else { palette.text_muted_on_chrome },
                                );
                                let fold_resp = ui.interact(
                                    fold_rect,
                                    editor_id.with(("fold-gutter", src_line)),
                                    egui::Sense::click(),
                                );
                                if fold_resp.clicked() {
                                    toggle_fold_line = Some(src_line);
                                }
                            }
                        }
                    }
                    if let Some(line) = toggle_fold_line
                        && !tab.tools.folded_lines.remove(&line)
                    {
                        tab.tools.folded_lines.insert(line);
                    }

                    // Right Edge Guide (TFRMOPTIONS GroupBox26: None / Line / Background)
                    let clip = edit.text_clip_rect.intersect(ui.clip_rect());
                    let char_w = ui.fonts_mut(|fonts| fonts.glyph_width(&font, 'M'));
                    let edge_x = edit.galley_pos.x + (ed_prefs.edge_column as f32) * char_w;
                    let text_painter = ui.painter_at(clip);
                    match ed_prefs.edge_mode {
                        editor_prefs::EdgeMode::None => {}
                        editor_prefs::EdgeMode::Line => {
                            if clip.x_range().contains(edge_x) {
                                text_painter.vline(
                                    edge_x,
                                    clip.y_range(),
                                    egui::Stroke::new(1., palette.border_hairline),
                                );
                            }
                        }
                        editor_prefs::EdgeMode::Background => {
                            if edge_x < clip.right() {
                                let bg_rect = egui::Rect::from_min_max(
                                    egui::pos2(edge_x.max(clip.left()), clip.top()),
                                    clip.right_bottom(),
                                );
                                text_painter.rect_filled(
                                    bg_rect,
                                    0.,
                                    palette.border_hairline.gamma_multiply(0.28),
                                );
                            }
                        }
                    }

                    // Whitespace (· →), EOL (¶), and Indentation Guides (non-destructive overlay)
                    if ed_prefs.show_whitespace || ed_prefs.show_eol || ed_prefs.show_indent_guides {
                        let ws_color = palette.text_muted.gamma_multiply(0.75);
                        let guide_stroke = egui::Stroke::new(
                            1.,
                            palette.border_hairline.gamma_multiply(0.75),
                        );
                        let stops = ed_prefs.tab_stops.clamp(1, 16);
                        let active_src: &str = if folded_view.is_some() {
                            &folded_buf
                        } else {
                            &tab.sql
                        };
                        let active_lines: Vec<&str> = active_src.split('\n').collect();
                        for (r_idx, row) in rows.iter().enumerate().skip(first) {
                            let rect = row.rect().translate(edit.galley_pos.to_vec2());
                            if rect.top() > clip.bottom() {
                                break;
                            }
                            let (d_line, is_wrapped) = row_meta[r_idx];
                            if !is_wrapped && let Some(&line_str) = active_lines.get(d_line) {
                                let clean = line_str.trim_end_matches('\r');
                                if ed_prefs.show_indent_guides {
                                    let lead_cols = clean
                                        .chars()
                                        .take_while(|c| *c == ' ' || *c == '\t')
                                        .fold(0usize, |acc, c| {
                                            if c == '\t' { acc + stops } else { acc + 1 }
                                        });
                                    let mut col = stops;
                                    while col <= lead_cols {
                                        let gx = edit.galley_pos.x + (col as f32) * char_w;
                                        if clip.x_range().contains(gx) {
                                            text_painter.vline(gx, rect.y_range(), guide_stroke);
                                        }
                                        col += stops;
                                    }
                                }
                                if ed_prefs.show_whitespace {
                                    let mut col = 0usize;
                                    for ch in clean.chars() {
                                        if ch == ' ' {
                                            let px = edit.galley_pos.x + (col as f32 + 0.5) * char_w;
                                            if clip.x_range().contains(px) {
                                                text_painter.text(
                                                    egui::pos2(px, rect.center().y),
                                                    egui::Align2::CENTER_CENTER,
                                                    "·",
                                                    font.clone(),
                                                    ws_color,
                                                );
                                            }
                                            col += 1;
                                        } else if ch == '\t' {
                                            let px = edit.galley_pos.x + (col as f32 + 0.5) * char_w;
                                            if clip.x_range().contains(px) {
                                                text_painter.text(
                                                    egui::pos2(px, rect.center().y),
                                                    egui::Align2::CENTER_CENTER,
                                                    "→",
                                                    font.clone(),
                                                    ws_color,
                                                );
                                            }
                                            col += stops;
                                        } else {
                                            col += 1;
                                        }
                                    }
                                }
                            }
                            if ed_prefs.show_eol && row.ends_with_newline {
                                let eol_x = rect.right() + 3.0;
                                if clip.x_range().contains(eol_x) {
                                    text_painter.text(
                                        egui::pos2(eol_x, rect.center().y),
                                        egui::Align2::LEFT_CENTER,
                                        "¶",
                                        font.clone(),
                                        ws_color,
                                    );
                                }
                            }
                        }
                    }

                    if edit.response.changed() {
                        for entry in &mut tab.tools.diagnostics { entry.source = None; }
                        tab.tools.recall_preview = None;
                    }
                    let moved = edit.response.has_focus()
                        && edit.cursor_range.is_some_and(|cursor| {
                            tab.tools
                                .completion
                                .as_ref()
                                .is_some_and(|popup| popup.caret != cursor.primary.index.0)
                        });
                    if tab.kind.executable() && (edit.response.changed() || moved) {
                        let popup_open = tab.tools.completion.is_some();
                        let clicked = ui.input(|input| input.pointer.any_pressed());
                        tab.tools.completion_token += 1;
                        tab.tools.completion_loading = false;
                        let eligible = edit.cursor_range.is_some_and(|cursor| {
                            cursor.is_empty()
                                && editor_tools::completion_request(
                                    &tab.sql,
                                    cursor.primary.index.0,
                                    &self.workspace.editor_schema,
                                    tab.tools.completion_ignore_aliases,
                                )
                                .is_some_and(|(_, prefix, scope)| {
                                    popup_open
                                        || (!prefix
                                            .chars()
                                            .next()
                                            .is_some_and(|c| c.is_ascii_digit())
                                            && (!prefix.is_empty()
                                                || scope != crate::db::editor::Scope::Any))
                                })
                        });
                        if (clicked && moved) || !eligible {
                            tab.tools.dismiss_completion();
                        } else if popup_open {
                            tab.tools.completion_due = Some(Instant::now());
                        } else if edit.response.changed() && self.insight_options.delay_ms != 0 {
                            tab.tools.completion_ignore_aliases = false;
                            tab.tools.completion_due =
                                Some(Instant::now() + Duration::from_millis(self.insight_options.delay_ms));
                        }
                    }
                    if edit.response.has_focus() || edit.response.secondary_clicked() {
                        action = editor_context_menu(
                            ui,
                            &edit.response,
                            tab,
                            editor_id,
                            self.formatter_options.options(),
                        )
                        .or(action.take());
                    }
                    tab.tools.completion_due.is_some_and(|due| Instant::now() >= due)
                        && edit.response.has_focus()
                })
                .inner
                })
                .inner
            };
            let mut render_document = |ui: &mut egui::Ui| {
                if split_editor && ui.available_height() >= 100. {
                    let available = ui.available_height();
                    let top = egui::Panel::top("editor_split_top").resizable(true)
                        .default_size(available * 0.5).size_range(36.0..=(available - 40.))
                        .show(ui, |ui| render_text(ui, primary, false)).inner;
                    let bottom = render_text(ui, primary.with("secondary"), true);
                    top || bottom
                } else {
                    render_text(ui, editor_id, editor_id != primary)
                }
            };
            let result = if full_grid && results_visible { false }
                else if !results_visible { render_document(ui) }
                else { bounded_split(ui, split, split_name, split_max, render_document) };
            match action {
                Some(SqlMenuAction::Execute) => self.run_statement(ctx),
                Some(SqlMenuAction::Script) => self.run_script(ctx),
                Some(SqlMenuAction::Explain) => self.run_explain(ctx),
                Some(SqlMenuAction::Describe) => self.describe_editor_selection(ctx),
                Some(SqlMenuAction::Verify) => self.verify_editor_statement(ctx),
                Some(SqlMenuAction::Indent) => self.indent_active_editor(ctx, false),
                Some(SqlMenuAction::Unindent) => self.indent_active_editor(ctx, true),
                Some(SqlMenuAction::FoldAll) => self.fold_all_active_editor(),
                Some(SqlMenuAction::UnfoldAll) => self.unfold_all_active_editor(),
                Some(SqlMenuAction::ConfigureStyling) => self.show_lexer_modal = true,
                None => {}
            }
            if result {
                self.workspace.editor_tabs[self.workspace.active_editor_idx].tools.completion_due=None;
                self.editor_completion(ctx);
            } else if let Some(due)=self.workspace.editor_tabs[self.workspace.active_editor_idx].tools.completion_due {
                let wait=due.saturating_duration_since(Instant::now());
                if !wait.is_zero(){ctx.request_repaint_after(wait);}
            }

            self.update_parameter_assistance(ctx, tab_idx);
            if results_visible {
                self.render_results(ctx, ui, tab_idx);
            }
        });
    }

    fn update_parameter_assistance(&mut self, ctx: &egui::Context, index: usize) {
        let editor = self.editor_id();
        if !ctx.memory(|memory| memory.has_focus(editor)) { return; }
        let tab = &mut self.workspace.editor_tabs[index];
        let call = if tab.kind.executable() {
            editor_tools::caret_position(ctx, editor).and_then(|caret| {
                super::completion_scope::routine_call(&tab.sql, editor_tools::char_to_byte(&tab.sql, caret))
            })
        } else { None };
        let changed = tab.tools.parameter_call.as_ref().map(|(name, _)| name)
            != call.as_ref().map(|(name, _)| name);
        tab.tools.parameter_call = call;
        if changed {
            tab.tools.parameters.clear();
            if let Some(sid) = self.active_session_id.clone()
                && let Some((routine, _)) = &tab.tools.parameter_call
            {
                let routine = routine.clone();
                let schema = self.workspace.editor_schema.clone();
                let id = tab.id;
                let (sessions, tx, ctx) = (self.sessions.clone(), self.tx.clone(), ctx.clone());
                self.rt.spawn(async move {
                    if let Ok(live) = sessions.get(&sid).await
                        && let Ok(values) = live.backend.routine_parameters(&schema, &routine).await
                    {
                        let _ = tx.send(AsyncMsg::Workspace(sid, WorkspaceMsg::EditorParameters(id, routine, values)));
                        ctx.request_repaint();
                    }
                });
            }
        }
        let tools = &tab.tools;
        if tools.parameters.is_empty() || tools.completion.is_some() { return; }
        let (Some((_, active)), Some(caret)) = (&tools.parameter_call, tools.caret_anchor) else { return };
        let viewport = ctx.content_rect();
        let width = viewport.width().clamp(180., 500.);
        let pivot = if caret.y + 100. > viewport.bottom() { egui::Align2::LEFT_BOTTOM } else { egui::Align2::LEFT_TOP };
        let x = caret.x.max(viewport.left()).min((viewport.right() - width).max(viewport.left()));
        let position = editor_tools::caret_position(ctx, editor).unwrap_or(0);
        let byte = editor_tools::char_to_byte(&tab.sql, position);
        let empty_call = tab.sql[..byte].trim_end().ends_with('(')
            && (tab.sql[byte..].trim_start().starts_with(')') || tab.sql[byte..].trim().is_empty());
        let mut chosen = None;
        egui::Area::new(editor.with("parameter-assistance")).order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(x, caret.y + if pivot == egui::Align2::LEFT_TOP { 2. } else { -16. }))
            .pivot(pivot).interactable(empty_call).show(ctx, |ui| {
                ui.set_max_width(width);
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    let palette = theme::ThemeTokens::of(ui);
                    for params in tools.parameters.chunk_by(|left, right| left.signature == right.signature).take(3) {
                        ui.horizontal_wrapped(|ui| {
                            ui.strong(&params[0].signature);
                            if empty_call && ui.small_button("Insert arguments").clicked() {
                                chosen = Some(editor_tools::argument_placeholders(params));
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            for p in params {
                                let name = format!("{} {} {}{}", p.name, p.mode, p.data_type,
                                    if p.optional { " (optional)" } else { "" });
                                ui.label(egui::RichText::new(name).monospace()
                                    .color(if p.position == *active { palette.info } else { palette.text_muted }));
                            }
                        });
                    }
                });
            });
        if let Some((text, first)) = chosen {
            let suffix = if tab.sql[byte..].trim().is_empty() { ")" } else { "" };
            editor_tools::replace_selection(&mut tab.sql, position..position, &format!("{text}{suffix}"));
            editor_tools::set_cursor(ctx, editor, position + first.start..position + first.end);
            tab.tools.dismiss_completion();
        }

    }

    pub(super) fn render_floating_results(&mut self, ctx: &egui::Context) {
        let active = self.workspace.view() == Some(ActiveView::Editor);
        let current = self.workspace.active_editor_idx;
        let floating = self.workspace.editor_tabs.iter().enumerate()
            .filter(|(index, tab)| tab.kind.executable() && !tab.tools.fullscreen && !tab.tools.fullscreen_grid
                && tab.tools.results_pane == ResultsPane::Docked && tab.tools.results_dock == ResultsDock::Floating
                && (tab.tools.pin_results || active && *index == current))
            .map(|(index, tab)| (index, tab.id, tab.title.clone())).collect::<Vec<_>>();
        for (index, id, title) in floating {
            let mut open = true;
            crate::native_ui::design::window(format!("{title} · Results"))
                .id(egui::Id::unique(("floating-results", self.active_session_id.clone(), id)))
                .default_size([560., 260.]).min_size([260., 140.]).open(&mut open)
                .show(ctx, |ui| self.render_results(ctx, ui, index));
            if !open && let Some(tab) = self.workspace.editor_tabs.iter_mut().find(|tab| tab.id == id) {
                tab.tools.results_pane = ResultsPane::Hidden;
            }
        }
    }

    fn render_results(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, tab_idx: usize) {
        let editor = self.workspace.editor_tabs[tab_idx].id;
        let editor_id = if tab_idx == self.workspace.active_editor_idx { self.editor_id() }
            else { egui::Id::unique(("sql_editor", self.active_session_id.as_deref(), Some(editor))) };
        let running = self.workspace.query_viewer.is_running(editor);
        if ui.available_height() < editor_grid::min_results_height(false) {
            ui.spacing_mut().item_spacing.y = 2.;
        }
        if self.render_results_header(ui, tab_idx) { return; }
        ui.add(egui::Separator::default().spacing(1.));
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
        if active_bottom == EditorBottomTab::ScriptOutput {
            let tab = &mut self.workspace.editor_tabs[tab_idx];
            if tab.tools.script_tab.is_empty() {
                tab.tools.script_tab = "output".into();
            }
            theme::object_tabs(ui, &[
                ("output", "Output"), ("errors", "Errors"),
                ("grids", "Grids"), ("environment", "Environment"),
            ], &mut tab.tools.script_tab);
        }
        let scroll = if active_bottom == EditorBottomTab::Messages {
            egui::ScrollArea::vertical().id_salt(("editor_messages", editor))
        } else {
            egui::ScrollArea::both().id_salt("editor_bottom_scroll")
        };
        scroll.show(ui,|ui|match active_bottom {
                EditorBottomTab::DataGrid|EditorBottomTab::QueryViewer=>{},
                EditorBottomTab::Messages => {
                    diagnostics::render(ui, &mut self.workspace.editor_tabs[tab_idx], editor_id);
                }
                EditorBottomTab::ExplainPlan => {self.cached_plan_controls(ui,tab_idx);menu_tools::plan_view(ui,&mut self.workspace.editor_tabs[tab_idx],&mut self.workspace.grid_sorts)},
                EditorBottomTab::ScriptOutput => {
                    let tab=&mut self.workspace.editor_tabs[tab_idx];
                    if let Some(report)=&mut tab.last_script {match tab.tools.script_tab.as_str() {
                        "output"=>{ ui.monospace(&report.script_output); },
                        "errors"=>{
                            if report.error_count == 0 {
                                ui.weak("No errors");
                            }
                            for entry in report.statements.iter().filter(|entry| !entry.ok && !entry.cancelled) {
                                if ui.button(&entry.message).clicked() && let Some(i)=editor_tools::goto_line(&tab.sql,entry.index) {
                                    editor_tools::set_cursor(ctx,editor_id,i..i);
                                }
                            }
                        },
                        "grids"=>{
                            if !report.statements.iter().any(|s| !s.columns.is_empty()) {
                                ui.weak("No result grids");
                            }
                            for (index, entry) in report.statements.iter().enumerate().filter(|(_,entry)|!entry.columns.is_empty()){
                                let prefix = if entry.partial { "Partial · " } else { "" };
                                let unit = if entry.row_count == 1 { "row" } else { "rows" };
                                let title = format!("{prefix}Line {} · {} {unit}",entry.index,entry.row_count);
                                ui.push_id((tab.id, index), |ui| {
                                    ui.collapsing(title,|ui|{
                                        let cols=entry.columns.iter().map(|col|col.name.clone()).collect::<Vec<_>>();
                                        render_toad_grid(ui,&format!("script_{}_{}",tab.id,index),&cols,&entry.rows,&mut self.workspace.grid_sorts,None);
                                    });
                                });
                            }
                        },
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
                    if ui.button("Analyze all open SQL documents").clicked(){
                        for doc in self.workspace.editor_tabs.iter_mut().filter(|t|t.kind.executable()){doc.analyze();}
                    }
                    let id=self.editor_id();
                    menu_tools::analysis_view(ui,&mut self.workspace.editor_tabs[tab_idx],&mut self.workspace.grid_sorts,id,&self.store);
                }
            });
    }

    fn render_snippets(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        ui.add(
            theme::text_field(&mut self.workspace.snippet_filter)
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
            crate::native_ui::design::window("Script Variables")
                .id(editor_id.with("substitutions"))
                .open(&mut open)
                .show(ctx, |ui| {
                    egui::ScrollArea::both()
                        .id_salt("script_variables_scroll")
                        .max_height(ctx.content_rect().height() * 0.55)
                        .show(ui, |ui| {
                            egui::Grid::new("script_variables")
                                .min_col_width(92.)
                                .spacing([10., 10.])
                                .show(ui, |ui| {
                                    for (name, value) in &mut values {
                                        ui.label(name);
                                        ui.add(theme::text_field(value).desired_width(240.));
                                        ui.end_row();
                                    }
                                });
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
            crate::native_ui::design::window("Variables")
                .id(editor_id.with("bindings"))
                .collapsible(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    egui::ScrollArea::both()
                        .id_salt("bind_inputs_scroll")
                        .max_height(ctx.content_rect().height() * 0.55)
                        .show(ui, |ui| {
                            egui::Grid::new("bind_inputs")
                                .min_col_width(92.)
                                .spacing([10., 10.])
                                .show(ui, |ui| {
                                    for input in &mut inputs {
                                        ui.label(&input.name);
                                        use editor_tools::BindType;
                                        egui::ComboBox::from_id_salt(&input.name)
                                            .selected_text(match input.kind {
                                                BindType::Text => "VARCHAR2",
                                                BindType::Number => "NUMBER",
                                                BindType::Date => "DATE",
                                                BindType::Timestamp => "TIMESTAMP",
                                                BindType::Raw => "RAW",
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
                                                for (kind, label) in [
                                                    (BindType::Date, "DATE"),
                                                    (BindType::Timestamp, "TIMESTAMP"),
                                                    (BindType::Raw, "RAW"),
                                                ] {
                                                    ui.selectable_value(
                                                        &mut input.kind,
                                                        kind,
                                                        label,
                                                    );
                                                }
                                                ui.selectable_value(
                                                    &mut input.kind,
                                                    BindType::Null,
                                                    "NULL",
                                                );
                                            });
                                        ui.add_enabled(
                                            input.kind != BindType::Null,
                                            theme::text_field(&mut input.text)
                                                .desired_width(200.)
                                                .hint_text(match input.kind {
                                                    BindType::Raw => "00 2A FF",
                                                    BindType::Date => "YYYY-MM-DD HH:MM:SS",
                                                    BindType::Timestamp => {
                                                        "YYYY-MM-DD HH:MM:SS.ffffff"
                                                    }
                                                    _ => "Literal value",
                                                }),
                                        );
                                        ui.end_row();
                                    }
                                });
                        });
                    ui.horizontal(|ui| {
                        accept = ui.add(theme::primary_button(ui, "Execute")).clicked();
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
        if let Some(mut name) = self.workspace.editor_tabs[index].tools.quick_describe.take() {
            let mut open = true;
            let mut submit = None;
            crate::native_ui::design::window("Quick Describe").id(editor_id.with("quick-describe"))
                .collapsible(false).open(&mut open).show(ctx, |ui| {
                    let label = ui.label("Object name");
                    ui.add(theme::text_field(&mut name).desired_width(310.).hint_text("SCHEMA.OBJECT"))
                        .labelled_by(label.id);
                    ui.horizontal(|ui| {
                        let usable = !name.trim().is_empty();
                        if ui.add_enabled(usable, theme::primary_button(ui, "Describe and Close")).clicked() {
                            submit = Some(true);
                        }
                        if ui.add_enabled(usable, egui::Button::new("Describe")).clicked() {
                            submit = Some(false);
                        }
                    });
                });
            if let Some(close) = submit && self.describe_editor_name(ctx, &name) && close {
                open = false;
            }
            self.workspace.editor_tabs[index].tools.quick_describe = open.then_some(name);
        }
        let tab = &mut self.workspace.editor_tabs[index];
        if let Some(mut name) = tab.tools.rename.take() {
            let mut open = true;
            let mut rename = false;
            crate::native_ui::design::window("Rename Tab")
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
            crate::native_ui::design::window(if saving {
                "Save SQL File"
            } else {
                "Open SQL File"
            })
            .id(editor_id.with("file"))
            .open(&mut open)
            .show(ctx, |ui| {
                ui.add(
                    theme::text_field(&mut path)
                        .hint_text("Path to SQL file")
                        .desired_width(380.),
                );
                submit = ui.add_enabled(tab.tools.file_job.is_none() && !path.trim().is_empty(),
                    theme::primary_button(ui, if saving { "Save" } else { "Open" })).clicked();
            });
            if submit {
                self.workspace.status_text = self.files.start(tab,path,saving,true);
            } else if open {
                tab.tools.file_dialog = Some((saving, path));
            }
        }
        if let Some(mut line) = tab.tools.goto.take() {
            let mut open = true;
            let mut submit = false;
            crate::native_ui::design::window("Goto Line")
                .id(editor_id.with("goto"))
                .open(&mut open)
                .collapsible(false)
                .show(ctx, |ui| {
                    let response =
                        ui.add(theme::text_field(&mut line).hint_text("Line number"));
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
            crate::native_ui::design::window("Save Named SQL")
                .id(editor_id.with("save"))
                .open(&mut open)
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.add(theme::text_field(&mut name).hint_text("SQL name"));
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
        if let Some(popup) = tab.tools.completion.as_mut() {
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
            let area = egui::Area::new(editor_id.with("completion"))
                .fixed_pos(position)
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style())
                        .show(ui, |ui| {
                            ui.set_min_width(290.);
                            ui.horizontal(|ui| {
                                if voad_icons::icon_btn(
                                    ui,
                                    voad_icons::SESSION_CANCEL,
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
                            let mut list = egui::ScrollArea::vertical().max_height(238.);
                            if std::mem::take(&mut popup.reveal_selection) {
                                let row = theme::CONTROL_HEIGHT + ui.spacing().item_spacing.y;
                                let center = 3. * row;
                                let selected = popup.selected as f32 * row;
                                let id = ui.make_persistent_id("code-insight-items");
                                let offset = egui::scroll_area::State::load(ctx, id).map_or(0., |state| state.clamped_offset().y);
                                if selected < offset || selected > offset + 6. * row {
                                    list = list.vertical_scroll_offset((selected - center).max(0.));
                                }
                            }
                            list.id_salt("code-insight-items").show_rows(
                                ui,
                                theme::CONTROL_HEIGHT,
                                popup.entries.len(),
                                |ui, visible| {
                                    for i in visible {
                                        let item = &popup.entries[i];
                                        let icon = match item.kind {
                                            SuggestionKind::Schema => voad_icons::SESSION_USER,
                                            SuggestionKind::Table | SuggestionKind::View => {
                                                voad_icons::ED_GRID
                                            }
                                            SuggestionKind::Package => voad_icons::EDITOR,
                                            SuggestionKind::Column => voad_icons::SESSION_COLUMNS,
                                            _ => voad_icons::ED_SQL,
                                        };
                                        let selected = i == popup.selected;
                                        let mut row = egui::Button::image_and_text(voad_icons::img(ui, icon, 16.), &item.name)
                                            .frame_when_inactive(selected)
                                            .truncate();
                                        if selected {
                                            row = row.fill(theme::ThemeTokens::of(ui).selection);
                                        }
                                        let response = ui.add(row)
                                            .on_hover_text(format!("{} · {}", item.name, item.detail));
                                        if response.double_clicked() {
                                            popup.selected = i;
                                            chosen = Some(i);
                                        } else if response.clicked() {
                                            popup.selected = i;
                                            ctx.memory_mut(|memory| memory.request_focus(editor_id));
                                        }
                                    }
                                },
                            );
                            if popup.entries.is_empty() && !tab.tools.completion_loading {
                                ui.label("No matching objects");
                            }
                        });
                });
            let outside = ctx.input(|input| input.pointer.any_pressed()
                && input.pointer.interact_pos().is_some_and(|pos| !area.response.rect.contains(pos)));
            if chosen.is_some() {
                accept_completion(tab, ctx, editor_id, false, None);
            } else if close || outside {
                tab.tools.dismiss_completion();
            }
        }
        if let Some(detail) = tab.tools.describe.as_ref()
            && !render_description(
                ctx,
                editor_id.with("describe"),
                detail,
                &mut tab.tools.describe_tab,
                &mut self.workspace.grid_sorts,
            ).0
        {
            tab.tools.describe = None;
        }
        if let Some(value) = tab.tools.long_value.as_ref() {
            let mut open = true;
            crate::native_ui::design::window("Long Text / CLOB")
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
            crate::native_ui::design::window("Add Snippet")
                .open(&mut open)
                .default_width(420.0)
                .show(ctx, |ui| {
                    ui.add(theme::text_field(&mut snippet.name).hint_text("Name"));
                    ui.add(theme::text_field(&mut snippet.category).hint_text("Category"));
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
        self.render_lexer_modal(ctx);
        self.render_recovery_modal(ctx);
    }

    pub(super) fn save_editor_prefs(&mut self) {
        self.editor_prefs = self.editor_prefs.clone().normalized();
        if let Some(path) = &self.editor_prefs_path
            && let Err(err) = editor_prefs::save_prefs_to(path, &self.editor_prefs)
        {
            self.workspace.status_text = err;
        }
    }

    fn indent_active_editor(&mut self, ctx: &egui::Context, unindent: bool) {
        let editor_id = self.editor_id();
        let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
        if !tab.tools.folded_lines.is_empty() {
            tab.tools.folded_lines.clear();
        }
        let range = editor_tools::cursor_range(ctx, editor_id).unwrap_or_default();
        let (updated, new_sel) = editor_prefs::indent_lines(&tab.sql, range, unindent, &self.editor_prefs);
        let total = tab.sql.chars().count();
        replace_find_text(tab, ctx, editor_id, 0..total, &updated);
        editor_tools::set_cursor(ctx, editor_id, new_sel);
    }

    fn fold_all_active_editor(&mut self) {
        let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
        let regions = editor_prefs::detect_fold_regions(&tab.sql);
        tab.tools.folded_lines.clear();
        for reg in regions {
            tab.tools.folded_lines.insert(reg.start_line);
        }
        let count = tab.tools.folded_lines.len();
        self.workspace.status_text = format!("Folded {count} code block(s).");
    }

    fn unfold_all_active_editor(&mut self) {
        let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
        tab.tools.folded_lines.clear();
        self.workspace.status_text = "Unfolded all code blocks.".into();
    }

    fn collect_recovery_snapshots(&self) -> Vec<editor_prefs::RecoveryTabSnapshot> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let conn = self
            .active_session()
            .map(|s| format!("{}@{}", s.user, s.database))
            .unwrap_or_else(|| self.workspace.editor_schema.clone());
        self.workspace
            .editor_tabs
            .iter()
            .filter(|tab| !tab.sql.trim().is_empty())
            .map(|tab| editor_prefs::RecoveryTabSnapshot {
                title: tab.title.clone(),
                tab_kind: tab.kind.label().to_owned(),
                file_path: tab.tools.file_path.clone(),
                connection_label: conn.clone(),
                sql: tab.sql.clone(),
                saved_at_epoch_secs: now,
            })
            .collect()
    }

    pub(super) fn backup_editors_now(&mut self) {
        let snapshots = self.collect_recovery_snapshots();
        self.last_autosave = Instant::now();
        if let Some(path) = &self.recovery_path {
            if self.show_recovery_modal { self.pending_recovery.clone_from(&snapshots); }
            self.files.recovery(path.clone(),Some(snapshots),true);
            self.workspace.status_text = "Saving editor backup…".into();
        } else {
            self.pending_recovery = snapshots;
            self.workspace.status_text = "Backed up editor tabs in memory.".into();
        }
    }

    fn maybe_autosave_editors(&mut self) {
        if !self.editor_prefs.autosave_enabled {
            return;
        }
        let interval = Duration::from_secs(u64::from(self.editor_prefs.autosave_interval_mins.clamp(1, 60)) * 60);
        if self.last_autosave.elapsed() < interval {
            return;
        }
        self.last_autosave = Instant::now();
        if let Some(path) = &self.recovery_path {
            let snapshots = self.collect_recovery_snapshots();
            self.files.recovery(path.clone(),Some(snapshots),false);
        }
    }

    fn restore_recovery_snapshot(&mut self, snap: editor_prefs::RecoveryTabSnapshot) {
        let title = format!("Recovered: {}", snap.title);
        self.workspace.open_editor(&title, snap.sql);
        if let Some(path) = snap.file_path {
            let idx = self.workspace.active_editor_idx;
            self.workspace.editor_tabs[idx].tools.file_path = Some(path);
        }
    }

    fn render_lexer_controls(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        let lex = &mut self.editor_prefs.lexer;
        ui.horizontal_wrapped(|ui| {
            ui.label("Lexer:");
            egui::ComboBox::from_id_salt("ed_lexer_lang")
                .selected_text(lex.language.label())
                .show_ui(ui, |ui| {
                    for lang in editor_prefs::LexerLanguage::ALL {
                        if ui.selectable_value(&mut lex.language, lang, lang.label()).changed() {
                            changed = true;
                        }
                    }
                });
            ui.label("Font size:");
            if ui
                .add(
                    egui::DragValue::new(&mut lex.font_size)
                        .range(8.0..=28.0)
                        .speed(0.5)
                        .suffix(" pt"),
                )
                .changed()
            {
                changed = true;
            }
            if ui.button("Restore Defaults").clicked() {
                *lex = editor_prefs::LexerSettings::default();
                changed = true;
            }
        });
        ui.horizontal(|ui| {
            ui.label("File extensions:");
            if ui
                .add(theme::text_field(&mut lex.extensions).desired_width(280.))
                .changed()
            {
                changed = true;
            }
        });
        ui.add_space(4.);
        ui.horizontal_wrapped(|ui| {
            ui.strong("Object Name Highlighting:");
            if ui.checkbox(&mut lex.highlight_tables, "Table names").changed() {
                changed = true;
            }
            if ui.checkbox(&mut lex.highlight_views, "View names").changed() {
                changed = true;
            }
            if ui
                .checkbox(&mut lex.highlight_procedures, "Stored procedure names")
                .changed()
            {
                changed = true;
            }
        });
        ui.separator();
        ui.columns(2, |cols| {
            cols[0].strong("Token Styles");
            for kind in editor_prefs::TokenKind::ALL {
                let selected = self.lexer_selected_token == kind;
                if cols[0].selectable_label(selected, kind.label()).clicked() {
                    self.lexer_selected_token = kind;
                }
            }
            let st = lex.style_mut(self.lexer_selected_token);
            cols[1].strong(format!("Style: {}", self.lexer_selected_token.label()));
            if cols[1]
                .checkbox(&mut st.use_default_font_style, "Use default font style")
                .changed()
            {
                changed = true;
            }
            cols[1].add_enabled_ui(!st.use_default_font_style, |ui| {
                if ui.checkbox(&mut st.bold, "Bold").changed() {
                    changed = true;
                }
                if ui.checkbox(&mut st.italic, "Italic").changed() {
                    changed = true;
                }
                if ui.checkbox(&mut st.underline, "Underline").changed() {
                    changed = true;
                }
            });
            if cols[1].checkbox(&mut st.squiggles, "Squiggles underline").changed() {
                changed = true;
            }
            cols[1].horizontal(|ui| {
                ui.label("Character Case:");
                egui::ComboBox::from_id_salt("ed_lexer_char_case")
                    .selected_text(st.char_case.label())
                    .show_ui(ui, |ui| {
                        for cc in editor_prefs::LexerCharCase::ALL {
                            if ui.selectable_value(&mut st.char_case, cc, cc.label()).changed() {
                                changed = true;
                            }
                        }
                    });
            });
        });
        changed
    }

    fn render_lexer_modal(&mut self, ctx: &egui::Context) {
        if !self.show_lexer_modal {
            return;
        }
        let mut open = true;
        let mut changed = false;
        let max_w = (ctx.content_rect().width() - 32.).clamp(340., 560.);
        let max_h = (ctx.content_rect().height() - 48.).max(260.);
        crate::native_ui::design::window("Configure Lexers / Styling")
            .id(egui::Id::unique("editor-lexer-modal"))
            .open(&mut open)
            .collapsible(false)
            .default_width(max_w.min(500.))
            .max_width(max_w)
            .max_height(max_h)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
                    changed = self.render_lexer_controls(ui);
                });
            });
        if changed {
            self.save_editor_prefs();
        }
        if !open {
            self.show_lexer_modal = false;
        }
    }

    fn render_recovery_modal(&mut self, ctx: &egui::Context) {
        if !self.show_recovery_modal {
            return;
        }
        let mut open = true;
        let mut restore_idx: Option<usize> = None;
        let mut restore_all = false;
        let mut discard_all = false;
        let mut backup_now = false;
        let max_w = (ctx.content_rect().width() - 32.).clamp(340., 520.);
        crate::native_ui::design::window("Editor Autosave & Recovery")
            .id(egui::Id::unique("editor-recovery-modal"))
            .open(&mut open)
            .collapsible(false)
            .default_width(max_w.min(480.))
            .max_width(max_w)
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let mut changed = false;
                    if ui
                        .checkbox(&mut self.editor_prefs.autosave_enabled, "Backup editor every")
                        .changed()
                    {
                        changed = true;
                    }
                    if ui
                        .add(
                            egui::DragValue::new(&mut self.editor_prefs.autosave_interval_mins)
                                .range(1..=60)
                                .suffix(" min"),
                        )
                        .changed()
                    {
                        changed = true;
                    }
                    if changed {
                        self.save_editor_prefs();
                    }
                    if ui.button("Backup Now").clicked() {
                        backup_now = true;
                    }
                });
                ui.separator();
                if self.pending_recovery.is_empty() {
                    ui.weak("No unsaved recovery snapshots pending.");
                } else {
                    egui::ScrollArea::vertical().max_height(220.).show(ui, |ui| {
                        for (idx, snap) in self.pending_recovery.iter().enumerate() {
                            ui.group(|ui| {
                                ui.horizontal(|ui| {
                                    ui.strong(&snap.title);
                                    ui.weak(format!("({})", snap.connection_label));
                                    if ui.small_button("Restore").clicked() {
                                        restore_idx = Some(idx);
                                    }
                                });
                                let preview: String = snap.sql.lines().take(2).collect::<Vec<_>>().join(" ");
                                ui.label(egui::RichText::new(preview).small().monospace());
                            });
                        }
                    });
                    ui.add_space(6.);
                    ui.horizontal(|ui| {
                        if ui.button("Restore All").clicked() {
                            restore_all = true;
                        }
                        if ui.add(theme::destructive_button(ui, "Discard All")).clicked() {
                            discard_all = true;
                        }
                    });
                }
            });

        if backup_now {
            self.backup_editors_now();
        }
        if let Some(idx) = restore_idx
            && idx < self.pending_recovery.len()
        {
            let snap = self.pending_recovery.remove(idx);
            self.restore_recovery_snapshot(snap);
            if self.pending_recovery.is_empty()
                && let Some(path) = &self.recovery_path
            {
                self.files.recovery(path.clone(),None,false);
            }
        } else if restore_all {
            let items = std::mem::take(&mut self.pending_recovery);
            let n = items.len();
            for snap in items {
                self.restore_recovery_snapshot(snap);
            }
            if let Some(path) = &self.recovery_path {
                self.files.recovery(path.clone(),None,false);
            }
            self.workspace.status_text = format!("Restored {n} recovered editor tab(s).");
            self.show_recovery_modal = false;
        } else if discard_all {
            self.pending_recovery.clear();
            if let Some(path) = &self.recovery_path {
                self.files.recovery(path.clone(),None,false);
            }
            self.workspace.status_text = "Discarded editor recovery snapshots.".into();
            self.show_recovery_modal = false;
        }
        if !open {
            self.show_recovery_modal = false;
        }
    }

    pub(super) fn render_editor_options_panel(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        let mut backup_now = false;
        let palette = theme::ThemeTokens::of(ui);
        egui::Frame::new()
            .fill(palette.bg_sidebar)
            .corner_radius(6)
            .stroke(egui::Stroke::new(1., palette.border_hairline))
            .inner_margin(12)
            .show(ui, |ui| {
                ui.strong("Behavior — Tabs and Indentation");
                ui.horizontal_wrapped(|ui| {
                    ui.label("Tab mode:");
                    egui::ComboBox::from_id_salt("opt_tab_mode")
                        .selected_text(self.editor_prefs.tab_mode.label())
                        .show_ui(ui, |ui| {
                            for m in editor_prefs::TabMode::ALL {
                                if ui
                                    .selectable_value(&mut self.editor_prefs.tab_mode, m, m.label())
                                    .changed()
                                {
                                    changed = true;
                                }
                            }
                        });
                    ui.label("Tab stops:");
                    if ui
                        .add(egui::DragValue::new(&mut self.editor_prefs.tab_stops).range(1..=16))
                        .changed()
                    {
                        changed = true;
                    }
                    if ui
                        .checkbox(&mut self.editor_prefs.auto_indent, "Auto indent")
                        .changed()
                    {
                        changed = true;
                    }
                    if ui
                        .checkbox(&mut self.editor_prefs.smart_home, "Home jumps to first char")
                        .changed()
                    {
                        changed = true;
                    }
                    if ui
                        .checkbox(&mut self.editor_prefs.smart_end, "End jumps to last char")
                        .changed()
                    {
                        changed = true;
                    }
                });

                ui.separator();
                ui.strong("Behavior — Word Wrap & Folding");
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .checkbox(&mut self.editor_prefs.word_wrap, "Word Wrap Enabled")
                        .changed()
                    {
                        changed = true;
                    }
                    ui.label("Break on:");
                    egui::ComboBox::from_id_salt("opt_wrap_mode")
                        .selected_text(self.editor_prefs.word_wrap_mode.label())
                        .show_ui(ui, |ui| {
                            for m in editor_prefs::WordWrapMode::ALL {
                                if ui
                                    .selectable_value(
                                        &mut self.editor_prefs.word_wrap_mode,
                                        m,
                                        m.label(),
                                    )
                                    .changed()
                                {
                                    changed = true;
                                }
                            }
                        });
                    if ui
                        .checkbox(
                            &mut self.editor_prefs.show_word_wrap_indicator,
                            "Show word wrap indicator",
                        )
                        .changed()
                    {
                        changed = true;
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .checkbox(&mut self.editor_prefs.folding_enabled, "Folding Enabled")
                        .changed()
                    {
                        changed = true;
                    }
                    ui.label("Style:");
                    egui::ComboBox::from_id_salt("opt_fold_style")
                        .selected_text(self.editor_prefs.folding_style.label())
                        .show_ui(ui, |ui| {
                            for s in editor_prefs::FoldingStyle::ALL {
                                if ui
                                    .selectable_value(
                                        &mut self.editor_prefs.folding_style,
                                        s,
                                        s.label(),
                                    )
                                    .changed()
                                {
                                    changed = true;
                                }
                            }
                        });
                });

                ui.separator();
                ui.strong("Behavior — Backup & Recovery");
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .checkbox(&mut self.editor_prefs.autosave_enabled, "Backup editor every")
                        .changed()
                    {
                        changed = true;
                    }
                    if ui
                        .add(
                            egui::DragValue::new(&mut self.editor_prefs.autosave_interval_mins)
                                .range(1..=60)
                                .suffix(" minutes"),
                        )
                        .changed()
                    {
                        changed = true;
                    }
                    if ui.button("Backup Now").clicked() {
                        backup_now = true;
                    }
                    if ui.button("Open Recovery…").clicked() {
                        self.show_recovery_modal = true;
                    }
                });

                ui.separator();
                ui.strong("Display — Whitespace, Guides & Edge");
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .checkbox(&mut self.editor_prefs.show_line_numbers, "Show line numbers")
                        .changed()
                    {
                        changed = true;
                    }
                    if ui
                        .checkbox(&mut self.editor_prefs.show_whitespace, "Show whitespace")
                        .changed()
                    {
                        changed = true;
                    }
                    if ui
                        .checkbox(&mut self.editor_prefs.show_eol, "Show EOL")
                        .changed()
                    {
                        changed = true;
                    }
                    if ui
                        .checkbox(
                            &mut self.editor_prefs.show_indent_guides,
                            "Show indentation guides",
                        )
                        .changed()
                    {
                        changed = true;
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("Edge mode:");
                    egui::ComboBox::from_id_salt("opt_edge_mode")
                        .selected_text(self.editor_prefs.edge_mode.label())
                        .show_ui(ui, |ui| {
                            for m in editor_prefs::EdgeMode::ALL {
                                if ui
                                    .selectable_value(&mut self.editor_prefs.edge_mode, m, m.label())
                                    .changed()
                                {
                                    changed = true;
                                }
                            }
                        });
                    ui.label("Position:");
                    if ui
                        .add(
                            egui::DragValue::new(&mut self.editor_prefs.edge_column)
                                .range(1..=300),
                        )
                        .changed()
                    {
                        changed = true;
                    }
                });

                ui.separator();
                ui.strong("Lexers & Styling");
                if self.render_lexer_controls(ui) {
                    changed = true;
                }
            });
        if changed {
            self.save_editor_prefs();
        }
        if backup_now {
            self.backup_editors_now();
        }
    }
}

fn toggle_bookmark(tab: &mut EditorTab, ctx: &egui::Context, editor_id: egui::Id, index: usize) {
    let position = editor_tools::caret_position(ctx, editor_id).unwrap_or(0);
    let start = tab.sql[..editor_tools::char_to_byte(&tab.sql, position)]
        .rfind('\n').map_or(0, |byte| byte + 1);
    let bookmark = &mut tab.tools.bookmarks[index];
    *bookmark = bookmark.is_none().then(|| editor_tools::byte_to_char(&tab.sql, start));
}

async fn sandbox_column_suggestions(
    backend: &dyn crate::db::OracleBackend,
    owner: &str,
    table: &str,
    prefix: &str,
) -> Result<Vec<crate::db::editor::Suggestion>> {
    use crate::db::editor::{Suggestion, SuggestionKind};
    let mut detail = backend.get_object_detail(owner, "TABLE", table).await?;
    if !detail.tabs.iter().any(|tab| tab.tab_id == "columns") {
        detail = backend.get_object_detail(owner, "VIEW", table).await?;
    }
    let Some(columns) = detail.tabs.iter().find(|tab| tab.tab_id == "columns") else {
        return Ok(Vec::new());
    };
    let Some(name) = columns.columns.iter().position(|column| column.name.eq_ignore_ascii_case("COLUMN_NAME")) else {
        return Ok(Vec::new());
    };
    let data_type = columns.columns.iter().position(|column| column.name.eq_ignore_ascii_case("DATA_TYPE"));
    Ok(columns.rows.iter()
        .filter_map(|row| {
            let name = row.get(name)?.as_str()?;
            name.to_ascii_uppercase().starts_with(prefix).then(|| Suggestion {
                name: name.into(),
                kind: SuggestionKind::Column,
                detail: data_type.and_then(|index| row.get(index)).and_then(|value| value.as_str())
                    .unwrap_or(table).into(),
            })
        }).collect())
}

fn sort_completion(entries: &mut Vec<crate::db::editor::Suggestion>) {
    entries.sort_by(|a, b| a.name.cmp(&b.name).then(a.kind.cmp(&b.kind)).then(a.detail.cmp(&b.detail)));
    entries.dedup();
}

fn completion_delimiter(ctx: &egui::Context) -> Option<char> {
    ctx.input_mut(|input| {
        let suffix = input.events.iter().find_map(|event| match event {
            egui::Event::Text(text) if matches!(text.as_str(), "." | "," | " " | "(") => text.chars().next(),
            _ => None,
        })?;
        let text = suffix.to_string();
        input.events.retain(|event| !matches!(event, egui::Event::Text(value) if *value == text));
        Some(suffix)
    })
}

fn accept_completion(
    tab: &mut EditorTab,
    ctx: &egui::Context,
    editor_id: egui::Id,
    tab_key: bool,
    suffix: Option<char>,
) {
    let Some(popup) = &tab.tools.completion else { return; };
    let Some(item) = popup.entries.get(popup.selected) else { return; };
    let range = popup.range.clone();
    if !tab.kind.executable() || editor_tools::caret_position(ctx, editor_id) != Some(popup.caret) {
        tab.tools.dismiss_completion();
        return;
    }
    let prefix = tab_key.then(|| editor_tools::common_completion_prefix(&popup.entries)).flatten()
        .filter(|prefix| prefix.chars().count() > popup.caret.saturating_sub(range.start));
    if let Some(prefix) = prefix {
        let start = range.start;
        let position = editor_tools::replace_selection(&mut tab.sql, range, prefix);
        if let Some(popup) = &mut tab.tools.completion {
            popup.range = start..position;
            popup.caret = position;
        }
        tab.tools.completion_token += 1;
        tab.tools.completion_loading = false;
        editor_tools::set_cursor(ctx, editor_id, position..position);
        return;
    }
    let mut value = completion_insert(item);
    if let Some(suffix) = suffix {
        value.push(suffix);
    }
    let position = editor_tools::replace_selection(&mut tab.sql, range, &value);
    editor_tools::set_cursor(ctx, editor_id, position..position);
    if matches!(suffix, Some('.' | ',' | ' ')) {
        tab.tools.completion_token += 1;
        tab.tools.completion_due = Some(Instant::now());
    } else {
        tab.tools.dismiss_completion();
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

#[cfg(test)]
mod find_replace_tests {
    use super::*;

    #[tokio::test]
    async fn find_field_blocks_editor_commands_and_escape_returns_to_editor() {
        let (mut app, ctx) = super::super::tests::make_app();
        app.workspace.editor_tabs[0].sql = "select 'keep draft' from dual".into();
        app.workspace.editor_tabs[0].tools.find_open = true;
        let id = app.editor_id();
        ctx.memory_mut(|memory| memory.request_focus(id.with("find")));
        let original = app.workspace.editor_tabs[0].sql.clone();
        for (key, modifiers) in [(egui::Key::F, egui::Modifiers::CTRL | egui::Modifiers::SHIFT),
            (egui::Key::F9, egui::Modifiers::NONE), (egui::Key::Escape, egui::Modifiers::NONE)] {
            let mut output = ctx.run_ui(egui::RawInput {
                events: vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }],
                ..Default::default()
            }, |ui| app.editor_shortcuts(ui.ctx()));
            output.textures_delta.clear();
            assert_eq!(app.workspace.editor_tabs[0].sql, original);
            assert!(app.workspace.editor_tabs[0].last_query.is_none());
        }
        assert!(!app.workspace.editor_tabs[0].tools.find_open);
        assert!(ctx.memory(|memory| memory.has_focus(id)));
    }

    #[test]
    fn replacement_preserves_surrounding_sql_and_can_be_undone_and_redone() {
        let ctx = egui::Context::default();
        let id = egui::Id::unique("find-replace-undo");
        let original = "SELECT 'é';\r\nfoo foo\r\nSELECT 'foo';";
        let mut tab = EditorTab::new(1, "Editor".into(), original.into());
        let start = original.chars().position(|ch| ch == '\n').unwrap() + 1;
        let end = start + 7;
        editor_tools::set_cursor(&ctx, id, start..end);
        let next = replace_find_text(&mut tab, &ctx, id, start..end, "$1 $1");
        assert_eq!(next, start + 5);
        assert_eq!(tab.sql, "SELECT 'é';\r\n$1 $1\r\nSELECT 'foo';");
        let state = egui::TextEdit::load_state(&ctx, id).unwrap();
        let current = (state.cursor.char_range().unwrap(), tab.sql.clone());
        let mut undoer = state.undoer();
        let undone = undoer.undo(&current).unwrap().clone();
        assert_eq!(undone.1, original);
        assert_eq!(undone.0.as_sorted_char_range().start.0, start);
        assert_eq!(undone.0.as_sorted_char_range().end.0, end);
        assert_eq!(undoer.redo(&undone).unwrap().1, current.1);
    }

    #[tokio::test]
    async fn ctrl_f_opens_find_mode_and_ctrl_r_opens_replace_mode() {
        let (mut app, ctx) = super::super::tests::make_app();
        app.show_login_modal = false;
        app.workspace.editor_tabs[0].sql = "SELECT emp_id FROM employees".into();

        ctx.run_ui(egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::F,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::CTRL,
            }],
            ..Default::default()
        }, |ui| app.editor_shortcuts(ui.ctx())).textures_delta.clear();
        assert!(app.workspace.editor_tabs[0].tools.find_open);
        assert!(!app.workspace.editor_tabs[0].tools.find_state.replace_mode);

        ctx.run_ui(egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::R,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::CTRL,
            }],
            ..Default::default()
        }, |ui| app.editor_shortcuts(ui.ctx())).textures_delta.clear();
        assert!(app.workspace.editor_tabs[0].tools.find_open);
        assert!(app.workspace.editor_tabs[0].tools.find_state.replace_mode);
    }

    #[tokio::test]
    async fn escape_closes_nested_macro_and_prompt_before_find_dialog() {
        let (mut app, ctx) = super::super::tests::make_app();
        app.show_login_modal = false;
        let tab = &mut app.workspace.editor_tabs[0];
        tab.tools.find_open = true;
        tab.tools.find_state.macro_dialog = Some(find_replace::MacroDialogMode::Save);
        tab.tools.find_state.pending_prompt = Some(find_replace::PendingReplacePrompt {
            range: 0..3,
            matched_text: "foo".into(),
            replacement: "bar".into(),
            step_all: false,
            replaced_so_far: 0,
        });

        let esc = || egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };

        ctx.run_ui(esc(), |ui| {
            egui::Popup::open_id(ui.ctx(), egui::Id::unique("test-tab-picker"));
            app.editor_shortcuts(ui.ctx());
            assert!(!egui::Popup::is_any_open(ui.ctx()));
        }).textures_delta.clear();
        assert!(app.workspace.editor_tabs[0].tools.find_state.macro_dialog.is_some());

        // 1st Escape closes macro dialog, keeping prompt and find dialog open
        ctx.run_ui(esc(), |ui| app.editor_shortcuts(ui.ctx())).textures_delta.clear();
        assert!(app.workspace.editor_tabs[0].tools.find_state.macro_dialog.is_none());
        assert!(app.workspace.editor_tabs[0].tools.find_state.pending_prompt.is_some());
        assert!(app.workspace.editor_tabs[0].tools.find_open);

        // 2nd Escape clears pending prompt, keeping find dialog open
        ctx.run_ui(esc(), |ui| app.editor_shortcuts(ui.ctx())).textures_delta.clear();
        assert!(app.workspace.editor_tabs[0].tools.find_state.pending_prompt.is_none());
        assert!(app.workspace.editor_tabs[0].tools.find_open);

        // 3rd Escape closes find dialog
        ctx.run_ui(esc(), |ui| app.editor_shortcuts(ui.ctx())).textures_delta.clear();
        assert!(!app.workspace.editor_tabs[0].tools.find_open);
    }

    #[tokio::test]
    async fn f3_and_shift_f3_respect_whole_words_regex_wrap_and_report_invalid_regex() {
        let (mut app, ctx) = super::super::tests::make_app();
        app.show_login_modal = false;
        let id = app.editor_id();
        app.workspace.editor_tabs[0].sql = "emp employee emp".into();
        app.workspace.editor_tabs[0].tools.find = "emp".into();
        app.workspace.editor_tabs[0].tools.find_state.options.whole_words = true;
        app.workspace.editor_tabs[0].tools.find_state.options.wrap_around = false;
        editor_tools::set_cursor(&ctx, id, 0..0);

        let press = |key, modifiers| egui::RawInput {
            events: vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }],
            ..Default::default()
        };

        // 1st F3 selects first whole-word "emp" (0..3)
        ctx.run_ui(press(egui::Key::F3, egui::Modifiers::NONE), |ui| app.editor_shortcuts(ui.ctx())).textures_delta.clear();
        assert_eq!(editor_tools::cursor_range(&ctx, id), Some(0..3));

        // 2nd F3 skips "employee" and selects second whole-word "emp" (13..16)
        ctx.run_ui(press(egui::Key::F3, egui::Modifiers::NONE), |ui| app.editor_shortcuts(ui.ctx())).textures_delta.clear();
        assert_eq!(editor_tools::cursor_range(&ctx, id), Some(13..16));

        // 3rd F3 with wrap_around=false reports no matches
        ctx.run_ui(press(egui::Key::F3, egui::Modifiers::NONE), |ui| app.editor_shortcuts(ui.ctx())).textures_delta.clear();
        assert_eq!(app.workspace.status_text, "No matches found.");

        // Shift+F3 steps backward back to first whole-word "emp" (0..3)
        ctx.run_ui(press(egui::Key::F3, egui::Modifiers::SHIFT), |ui| app.editor_shortcuts(ui.ctx())).textures_delta.clear();
        assert_eq!(editor_tools::cursor_range(&ctx, id), Some(0..3));

        // Negative: invalid regex sets error status without panicking or changing SQL
        app.workspace.editor_tabs[0].tools.find = "([unclosed".into();
        app.workspace.editor_tabs[0].tools.find_state.options.regex = true;
        ctx.run_ui(press(egui::Key::F3, egui::Modifiers::NONE), |ui| app.editor_shortcuts(ui.ctx())).textures_delta.clear();
        assert!(app.workspace.status_text.contains("Invalid regular expression"));
        assert_eq!(app.workspace.editor_tabs[0].sql, "emp employee emp");
    }

    #[tokio::test]
    async fn find_replace_dialog_renders_in_light_and_dark_at_normal_and_small_viewports() {
        let (mut app, ctx) = super::super::tests::make_app();
        app.workspace.editor_tabs[0].sql = "SELECT col_1, col_2 FROM dual;".into();
        app.workspace.editor_tabs[0].tools.find = "col_(\\d+)".into();
        app.workspace.editor_tabs[0].tools.replace = "c_$1".into();
        app.workspace.editor_tabs[0].tools.find_open = true;
        app.workspace.editor_tabs[0].tools.find_state.replace_mode = true;
        app.workspace.editor_tabs[0].tools.find_state.options.regex = true;
        app.workspace.editor_tabs[0].tools.find_state.options.replace_template = true;
        app.workspace.editor_tabs[0].tools.find_state.options.display_count = true;
        app.workspace.editor_tabs[0].tools.find_state.macro_dialog = Some(find_replace::MacroDialogMode::Save);
        app.workspace.editor_tabs[0].tools.find_state.pending_prompt = Some(find_replace::PendingReplacePrompt {
            range: 7..12,
            matched_text: "col_1".into(),
            replacement: "c_1".into(),
            step_all: true,
            replaced_so_far: 0,
        });
        for dark in [false, true] {
            app.options.theme = if dark { "dark".into() } else { "light".into() };
            theme::apply_theme(&ctx, dark);
            for (w, h) in [(1280.0_f32, 800.0_f32), (680.0_f32, 480.0_f32)] {
                let raw = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(w, h))),
                    ..Default::default()
                };
                let mut out = ctx.run_ui(raw, |ui| {
                    let c = ui.ctx().clone();
                    app.render_editor_find(&c, ui);
                });
                assert!(!out.shapes.is_empty());
                out.textures_delta.clear();
            }
        }
    }
}

#[cfg(test)]
mod editor_behavior_tests {
    use super::*;

    #[tokio::test]
    async fn smart_tabs_auto_indent_and_smart_home_end_shortcuts_work_in_editor() {
        let (mut app, ctx) = super::super::tests::make_app();
        app.show_login_modal = false;
        let id = app.editor_id();

        // Smart Tab aligns to previous line's next token
        app.editor_prefs.tab_mode = editor_prefs::TabMode::Smart;
        app.workspace.editor_tabs[0].sql = "SELECT emp_id, dept_id\nFROM".into();
        let len = app.workspace.editor_tabs[0].sql.chars().count();
        editor_tools::set_cursor(&ctx, id, len..len);
        ctx.memory_mut(|m| m.request_focus(id));
        ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Tab,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ui| app.editor_shortcuts(ui.ctx()),
        )
        .textures_delta
        .clear();
        assert_eq!(app.workspace.editor_tabs[0].sql, "SELECT emp_id, dept_id\nFROM   ");

        // Auto-indent after BEGIN adds one indent level
        app.editor_prefs.tab_mode = editor_prefs::TabMode::Spaces;
        app.editor_prefs.tab_stops = 2;
        app.editor_prefs.auto_indent = true;
        app.workspace.editor_tabs[0].sql = "  BEGIN".into();
        editor_tools::set_cursor(&ctx, id, 7..7);
        ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Enter,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ui| app.editor_shortcuts(ui.ctx()),
        )
        .textures_delta
        .clear();
        assert_eq!(app.workspace.editor_tabs[0].sql, "  BEGIN\n    ");

        // Shift+Tab unindents selected lines cleanly
        app.workspace.editor_tabs[0].sql = "  SELECT 1\n  FROM dual".into();
        let total = app.workspace.editor_tabs[0].sql.chars().count();
        editor_tools::set_cursor(&ctx, id, 0..total);
        ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Tab,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::SHIFT,
                }],
                ..Default::default()
            },
            |ui| app.editor_shortcuts(ui.ctx()),
        )
        .textures_delta
        .clear();
        assert_eq!(app.workspace.editor_tabs[0].sql, "SELECT 1\nFROM dual");

        // Smart Home toggles between first non-whitespace and col 0
        app.workspace.editor_tabs[0].sql = "    SELECT 1".into();
        editor_tools::set_cursor(&ctx, id, 10..10);
        let press_home = || egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::Home,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        ctx.run_ui(press_home(), |ui| app.editor_shortcuts(ui.ctx()))
            .textures_delta
            .clear();
        assert_eq!(editor_tools::cursor_range(&ctx, id), Some(4..4));
        ctx.memory_mut(|m| m.request_focus(id));
        ctx.run_ui(press_home(), |ui| app.editor_shortcuts(ui.ctx()))
            .textures_delta
            .clear();
        assert_eq!(editor_tools::cursor_range(&ctx, id), Some(0..0));
    }

    #[tokio::test]
    async fn editor_folding_wrap_whitespace_lexer_and_recovery_render_in_light_and_dark() {
        let (mut app, ctx) = super::super::tests::make_app();
        app.show_login_modal = false;
        let sample = "DECLARE\n  v_cnt NUMBER := 1;\nBEGIN\n  IF v_cnt = 1 THEN\n    NULL;\n  END IF;\nEND;\nSELECT 'very long sql line for word wrap verification across narrow viewports' FROM dual;";
        app.workspace.editor_tabs[0].sql = sample.into();

        // Fold all & verify full SQL remains intact
        app.fold_all_active_editor();
        assert!(!app.workspace.editor_tabs[0].tools.folded_lines.is_empty());
        assert_eq!(app.workspace.editor_tabs[0].sql, sample);

        // Backup & recover into a new tab without altering original tab
        app.backup_editors_now();
        assert_eq!(app.pending_recovery.len(), 1);
        let snap = app.pending_recovery.remove(0);
        app.restore_recovery_snapshot(snap);
        assert_eq!(app.workspace.editor_tabs.len(), 2);
        assert_eq!(app.workspace.editor_tabs[0].sql, sample);
        assert_eq!(app.workspace.editor_tabs[1].sql, sample);
        app.workspace.active_editor_idx = 0;

        // Render editor with Folding + Word Wrap + Whitespace + EOL + Indent Guides + Edge Background + Lexer + Recovery modals
        app.editor_prefs.word_wrap = true;
        app.editor_prefs.show_word_wrap_indicator = true;
        app.editor_prefs.show_whitespace = true;
        app.editor_prefs.show_eol = true;
        app.editor_prefs.show_indent_guides = true;
        app.editor_prefs.edge_mode = editor_prefs::EdgeMode::Background;
        app.show_lexer_modal = true;
        app.show_recovery_modal = true;

        for style in editor_prefs::FoldingStyle::ALL {
            app.editor_prefs.folding_style = style;
            for dark in [false, true] {
                theme::apply_theme(&ctx, dark);
                for (w, h) in [(1280.0_f32, 800.0_f32), (680.0_f32, 480.0_f32)] {
                    let raw = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::pos2(0.0, 0.0),
                            egui::vec2(w, h),
                        )),
                        ..Default::default()
                    };
                    let mut out = ctx.run_ui(raw, |ui| {
                        let c = ui.ctx().clone();
                        app.render_editor_view(&c, ui);
                        app.render_editor_modals(&c);
                    });
                    assert!(!out.shapes.is_empty());
                    out.textures_delta.clear();
                }
            }
        }

        // Also render Options -> Editor panel cleanly
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            app.render_editor_options_panel(ui);
        });
        assert!(!out.shapes.is_empty());
        out.textures_delta.clear();

        // Unfold all restores empty fold set while preserving SQL
        app.unfold_all_active_editor();
        assert!(app.workspace.editor_tabs[0].tools.folded_lines.is_empty());
        assert_eq!(app.workspace.editor_tabs[0].sql, sample);
    }
}
