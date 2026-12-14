use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Source {
    pub line: usize,
    pub character: usize,
    column: usize,
    byte: usize,
}

impl Source {
    // Without a parse offset, use the first token of the executed fragment.
    pub fn locate(text: &str, statement: &str, cursor: usize) -> Option<Self> {
        let sql = sql_engine::strip_leading_comments(statement).trim_end();
        if sql.is_empty() {
            return None;
        }
        let caret = editor_tools::char_to_byte(text, cursor);
        let fragment = statement.trim();
        let (start, _) = text
            .match_indices(fragment)
            .min_by_key(|(at, _)| caret.abs_diff(caret.clamp(*at, *at + fragment.len())))?;
        let byte = start + fragment.len() - sql.len();
        Some(Self::at(text, byte))
    }

    fn at(text: &str, byte: usize) -> Self {
        let prefix = &text[..byte];
        Self {
            column: prefix
                .rsplit_once('\n')
                .map_or(prefix, |(_, last)| last)
                .chars()
                .count(),
            line: prefix.bytes().filter(|b| *b == b'\n').count(),
            character: prefix.chars().count(),
            byte,
        }
    }

    pub fn with_offset(self, text: &str, statement: &str, offset: Option<usize>) -> Self {
        let Some(offset) = offset else { return self };
        // Oracle counts the leading comments in the submitted SQL, while the
        // fallback anchor points at its first executable token.
        let sql = statement.trim();
        let leading = sql.len() - sql_engine::strip_leading_comments(sql).len();
        if offset < leading || !sql.is_char_boundary(offset) {
            return self;
        }
        let byte = self.byte + (offset - leading);
        if !text.is_char_boundary(byte) {
            return self;
        }
        Self::at(text, byte)
    }

    pub fn still_matches(self, text: &str, sql: &str) -> bool {
        text.get(self.byte..).is_some_and(|tail| {
            tail.starts_with(sql_engine::strip_leading_comments(sql).trim_end())
        }) && text[..self.byte].chars().count() == self.character
            && text[..self.byte].bytes().filter(|b| *b == b'\n').count() == self.line
    }
}

#[derive(Debug)]
pub(super) struct Diagnostic {
    pub operation: &'static str,
    pub code: Option<u32>,
    pub message: String,
    pub source: Option<Source>,
}

impl EditorTab {
    pub(super) fn reveal(&mut self, target: EditorBottomTab) {
        self.bottom_tab = target;
        if let Some(dock) = self.tools.panel_docks.get(&target) {
            self.tools.results_dock = *dock;
        }
        self.tools.results_pane = ResultsPane::Docked;
        self.tools.fullscreen = false;
        self.tools.focus_results = false;
    }

    pub(super) fn diagnostic(
        &mut self,
        operation: &'static str,
        message: String,
        source: Option<Source>,
    ) {
        let code = message
            .split_once("ORA-")
            .and_then(|(_, tail)| tail.get(..5))
            .and_then(|digits| digits.parse().ok());
        self.tools.diagnostics.push(Diagnostic {
            code,
            operation,
            message,
            source,
        });
        self.tools.errors_closed = false;
        self.reveal(EditorBottomTab::Messages);
    }

    pub(super) fn reveal_query(&mut self, grid: bool, trace: bool) {
        if self.bottom_tab == EditorBottomTab::QueryViewer
            && self.tools.results_pane == ResultsPane::Docked
            && !self.tools.fullscreen
        {
            return;
        }
        if trace && (!grid || self.bottom_tab == EditorBottomTab::AutoTrace) {
            self.reveal(EditorBottomTab::AutoTrace);
        } else if grid {
            self.reveal(EditorBottomTab::DataGrid);
        }
    }
}

pub(super) fn render(ui: &mut egui::Ui, tab: &mut EditorTab, editor: egui::Id) {
    let palette = theme::ThemeTokens::of(ui);
    let n = tab.tools.diagnostics.len();
    if n > 0 {
        ui.strong("Errors");
        egui::Grid::new(("execution-errors", tab.id))
            .num_columns(2)
            .min_col_width(0.)
            .max_col_width(ui.available_width())
            .striped(true)
            .show(ui, |ui| {
                ui.add_sized([108., 0.], egui::Label::new(egui::RichText::new("Type").strong()).halign(egui::Align::Min));
                ui.strong("Message");
                ui.end_row();
                let title = format!("Error ({n} item{})", if n == 1 { "" } else { "s" });
                if ui
                    .selectable_label(!tab.tools.errors_closed, title)
                    .clicked()
                {
                    tab.tools.errors_closed = !tab.tools.errors_closed;
                }
                ui.end_row();
                if !tab.tools.errors_closed {
                    for entry in &tab.tools.diagnostics {
                        let label = ui.selectable_label(
                            false,
                            egui::RichText::new(entry.operation).color(palette.destructive),
                        );
                        let message = ui.add(
                            egui::Label::new(&entry.message)
                                .wrap()
                                .sense(egui::Sense::click())
                                .selectable(true),
                        );
                        ui.end_row();
                        let label = if let Some(code) = entry.code {
                            label.on_hover_text(format!("ORA-{code:05}"))
                        } else {
                            label
                        };
                        if let Some(at) = entry.source {
                            let hint = format!(
                                "Double-click to go to line {}, column {}",
                                at.line + 1,
                                at.column + 1
                            );
                            if message.on_hover_text(&hint).double_clicked()
                                || label.on_hover_text(hint).double_clicked()
                            {
                                tab.tools.fullscreen_grid = false;
                                tab.tools.folded_lines.clear();
                                editor_tools::set_cursor(
                                    ui.ctx(),
                                    editor,
                                    at.character..at.character,
                                );
                            }
                        }
                    }
                }
            });
    } else if tab.messages.is_empty() {
        ui.weak("No errors");
    }
    if !tab.messages.is_empty() {
        ui.strong("Output");
        for message in &tab.messages {
            ui.add(egui::Label::new(egui::RichText::new(message).monospace()).wrap());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selected_occurrence_after_unicode_and_formatter_comment() {
        let txt = "SELECT * FROM;\n/* π */\n  SELECT * FROM";
        let at = Source::locate(txt, "/* π */\n  SELECT * FROM", 25).unwrap();
        assert_eq!((at.line, at.character), (2, 25));
        assert!(at.still_matches(txt, "SELECT * FROM"));
        assert!(!at.still_matches("SELECT * FROM", "SELECT * FROM"));
        assert!(Source::locate(txt, "/* comment */", 0).is_none());
        assert!(Source::locate(txt, "unrelated", 0).is_none());
    }
    #[test]
    fn offsets_use_selected_fragment_bytes_and_skip_invalid_positions() {
        let selected = "/* π */ SELECT '🍋',\n  missing FROM dual";
        let prefix = format!("{selected};\n /* α */ ");
        let text = format!("{prefix}{selected};");
        let at = Source::locate(&text, selected, prefix.chars().count()).unwrap();
        let pos = at.with_offset(&text, selected, selected.find("missing"));
        assert_eq!((pos.line, pos.column), (3, 2));
        assert_eq!(
            pos.character,
            text[..text.rfind("missing").unwrap()].chars().count()
        );
        for invalid in [
            None,
            Some(1),
            Some(selected.find('🍋').unwrap() + 1),
            Some(usize::MAX),
        ] {
            assert_eq!(at.with_offset(&text, selected, invalid), at);
        }
    }

    #[test]
    fn reveal_restores_owner_but_respects_viewer_and_trace() {
        for dock in ResultsDock::ALL {
            for pane in [
                ResultsPane::Hidden,
                ResultsPane::Collapsed,
                ResultsPane::Docked,
            ] {
                let mut tab = EditorTab::new(12, "a".into(), String::new());
                tab.tools.results_dock = dock;
                tab.tools.results_pane = pane;
                tab.tools.fullscreen = true;
                tab.bottom_tab = EditorBottomTab::Messages;
                tab.reveal_query(true, false);
                assert_eq!(tab.bottom_tab, EditorBottomTab::DataGrid);
                assert!(!tab.tools.fullscreen && tab.tools.results_pane == ResultsPane::Docked);
                assert_eq!(tab.tools.results_dock, dock);
                tab.bottom_tab = EditorBottomTab::QueryViewer;
                tab.reveal_query(true, false);
                assert_eq!(tab.bottom_tab, EditorBottomTab::QueryViewer);
                tab.bottom_tab = EditorBottomTab::AutoTrace;
                tab.reveal_query(true, true);
                assert_eq!(tab.bottom_tab, EditorBottomTab::AutoTrace);
                tab.diagnostic("Execution", "ORA-00903: invalid table name".into(), None);
                assert_eq!(tab.bottom_tab, EditorBottomTab::Messages);
                tab.reveal_query(false, false);
                assert_eq!(tab.bottom_tab, EditorBottomTab::Messages);
                tab.reveal_query(false, true);
                assert_eq!(tab.bottom_tab, EditorBottomTab::AutoTrace);
            }
        }
    }
}
