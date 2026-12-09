use super::*;
use egui::{Align, Color32, Key, RichText, Stroke, Vec2};
use egui_extras::{Column, TableBuilder};

pub(super) fn render(ui: &mut egui::Ui, tab: &mut EditorTab, height: f32, editable: bool) {
    let Some(result) = &tab.last_query else {
        return;
    };
    if result.columns.is_empty() {
        ui.label(&result.message);
        return;
    }
    let cols = result
        .columns
        .iter()
        .map(|c| c.name.clone())
        .collect::<Vec<_>>();
    let tools = &mut tab.tools;
    let needle = tools.grid_filter.to_lowercase();
    let len = result.rows.len();
    let mut indexes: Vec<_> = (0..len)
        .filter(|&i| {
            needle.is_empty()
                || result.rows[i]
                    .iter()
                    .any(|value| json_cell_to_string(value).to_lowercase().contains(&needle))
        })
        .collect();
    if let Some((column, asc)) = tools.grid_order {
        indexes.sort_by(|&a, &b| {
            let a = &result.rows[a][column];
            let b = &result.rows[b][column];
            let cmp = match (a.as_f64(), b.as_f64()) {
                (Some(left), Some(right)) => left.total_cmp(&right),
                _ => json_cell_to_string(a)
                    .to_lowercase()
                    .cmp(&json_cell_to_string(b).to_lowercase()),
            };
            if asc { cmp } else { cmp.reverse() }
        });
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new("Default").strong());
        ui.menu_button(toad_icons::img(toad_icons::SB_FILTER, 16.), |ui| {
            ui.add(egui::TextEdit::singleline(&mut tools.grid_filter).hint_text("Filter rows…"));
            if ui.button("Clear filter").clicked() {
                tools.grid_filter.clear();
                ui.close();
            }
        })
        .response
        .on_hover_text("Filter dataset");
        let point = indexes
            .iter()
            .position(|&i| i == tools.grid_row)
            .unwrap_or_default();
        for (direction, edge, destination, hint) in [
            (-1., true, 0, "First row"),
            (-1., false, point.saturating_sub(1), "Previous row"),
            (
                1.,
                false,
                (point + 1).min(indexes.len().saturating_sub(1)),
                "Next row",
            ),
            (
                1.,
                true,
                indexes.len().saturating_sub(1),
                "Last fetched row",
            ),
        ] {
            if navigator_button(ui, direction, edge, !indexes.is_empty(), hint).clicked() {
                tools.grid_row = indexes[destination];
                tools.grid_jump = Some(destination);
            }
        }
        if editable && let Some(table) = &result.editable_table {
            for (button, action) in [("+", "Insert"), ("Edit", "Update"), ("-", "Delete")] {
                if ui.small_button(button).on_hover_text(action).clicked() {
                    tools.grid_draft = Draft::open(table, result, tools.grid_row, action);
                }
            }
        }
        ui.separator();
        ui.menu_button("Export", |ui| {
            render_export_buttons(
                ui,
                &cols,
                &result.rows,
                &mut tools.insert_target,
                &mut tools.export_file,
            );
        });
    });
    let is_dark = ui.visuals().dark_mode;
    let bg = if is_dark {
        Color32::from_gray(27)
    } else {
        Color32::WHITE
    };
    let lines = if is_dark {
        Color32::from_gray(75)
    } else {
        Color32::from_gray(170)
    };
    let header = if is_dark {
        Color32::from_gray(45)
    } else {
        Color32::from_gray(239)
    };
    egui::Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1., lines))
        .show(ui, |ui| {
            egui::ScrollArea::horizontal()
                .id_salt((tab.id, "grid_h"))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    let mut table = TableBuilder::new(ui)
                        .id_salt((tab.id, "result_grid"))
                        .resizable(true)
                        .max_scroll_height((height - 65.).max(72.))
                        .min_scrolled_height((height - 65.).max(72.))
                        .cell_layout(egui::Layout::left_to_right(Align::Center))
                        .column(Column::exact(23.));
                    for (i, name) in cols.iter().enumerate() {
                        let suggested = result
                            .rows
                            .iter()
                            .take(16)
                            .filter_map(|row| row.get(i))
                            .map(|v| json_cell_to_string(v).chars().count())
                            .max()
                            .unwrap_or_default()
                            .max(name.len());
                        table = table.column(
                            Column::initial((suggested as f32 * 7.2 + 17.).clamp(40., 355.))
                                .at_least(35.)
                                .clip(true),
                        );
                    }
                    if let Some(row) = tools.grid_jump.take() {
                        table = table.scroll_to_row(row, Some(Align::Center));
                    }
                    table
                        .header(22., |mut row| {
                            row.col(|ui| {
                                grid_cell(ui, "#", lines, Some(header), false, false);
                            });
                            for (i, col) in cols.iter().enumerate() {
                                row.col(|ui| {
                                    let name = match tools.grid_order {
                                        Some((column, true)) if column == i => format!("{col} ^"),
                                        Some((column, false)) if column == i => format!("{col} v"),
                                        _ => col.clone(),
                                    };
                                    if grid_cell(ui, &name, lines, Some(header), false, true)
                                        .clicked()
                                    {
                                        tools.grid_order = Some((
                                            i,
                                            tools.grid_order.is_none_or(|(c, asc)| c != i || !asc),
                                        ));
                                    }
                                });
                            }
                        })
                        .body(|body| {
                            body.rows(20., indexes.len(), |mut row| {
                                let visual = row.index();
                                let index = indexes[visual];
                                let selected = index == tools.grid_row;
                                row.set_selected(selected);
                                row.col(|ui| {
                                    if grid_cell(
                                        ui,
                                        if selected { ">" } else { "" },
                                        lines,
                                        Some(header),
                                        false,
                                        true,
                                    )
                                    .clicked()
                                    {
                                        tools.grid_row = index;
                                    }
                                });
                                for (column, value) in result.rows[index].iter().enumerate() {
                                    row.col(|ui| {
                                        let rendered = json_cell_to_string(value);
                                        let response = grid_cell(
                                            ui,
                                            rendered.lines().next().unwrap_or_default(),
                                            lines,
                                            None,
                                            value.is_number(),
                                            true,
                                        );
                                        if response.clicked() {
                                            tools.grid_row = index;
                                            tools.grid_col = column;
                                            response.request_focus();
                                        }
                                        if response.double_clicked() {
                                            tools.long_value = Some(rendered.clone());
                                        }
                                        response.context_menu(|ui| {
                                            if ui.button("Copy cell").clicked() {
                                                ui.ctx().copy_text(rendered.clone());
                                                ui.close();
                                            }
                                            if ui.button("View value").clicked() {
                                                tools.long_value = Some(rendered.clone());
                                                ui.close();
                                            }
                                        });
                                        if response.has_focus() {
                                            for (key, delta) in [
                                                (Key::ArrowDown, 1),
                                                (Key::ArrowUp, -1),
                                                (Key::PageDown, 15),
                                                (Key::PageUp, -15),
                                            ] {
                                                if ui.input_mut(|input| {
                                                    input.consume_key(egui::Modifiers::NONE, key)
                                                }) {
                                                    let target = (visual as isize + delta)
                                                        .clamp(0, indexes.len() as isize - 1)
                                                        as usize;
                                                    tools.grid_row = indexes[target];
                                                    tools.grid_jump = Some(target);
                                                    tools.grid_focus = true;
                                                }
                                            }
                                        } else if tools.grid_focus
                                            && selected
                                            && column == tools.grid_col
                                        {
                                            response.request_focus();
                                            tools.grid_focus = false;
                                        }
                                    });
                                }
                            })
                        });
                });
        });
    ui.horizontal(|ui| {
        let n = if len == 0 {
            0
        } else {
            tools.grid_row.min(len - 1) + 1
        };
        ui.label(format!("{} msecs", result.elapsed_ms));
        ui.separator();
        ui.label(if tools.grid_more {
            format!("Row {n} of {len} fetched so far (more rows exist)")
        } else {
            format!("Row {n} of {len}")
        });
        if !needle.is_empty() {
            ui.label(format!("{} matching", indexes.len()));
        }
    });
}

fn navigator_button(
    ui: &mut egui::Ui,
    direction: f32,
    edge: bool,
    enabled: bool,
    hint: &str,
) -> egui::Response {
    let response = ui
        .add_enabled(enabled, egui::Button::new("").min_size(Vec2::new(20., 19.)))
        .on_hover_text(hint);
    let center = response.rect.center();
    let color = if enabled {
        Color32::from_rgb(36, 113, 174)
    } else {
        ui.visuals().weak_text_color()
    };
    let tip = center + Vec2::new(4. * direction, 0.);
    let back = center - Vec2::new(3. * direction, 0.);
    ui.painter().add(egui::Shape::convex_polygon(
        vec![tip, back + Vec2::new(0., -4.), back + Vec2::new(0., 4.)],
        color,
        Stroke::NONE,
    ));
    if edge {
        let x = center.x + direction * 6.;
        ui.painter().line_segment(
            [egui::pos2(x, center.y - 4.), egui::pos2(x, center.y + 4.)],
            Stroke::new(1.25, color),
        );
    }
    response
}

fn grid_cell(
    ui: &mut egui::Ui,
    text: &str,
    stroke: Color32,
    background: Option<Color32>,
    numeric: bool,
    interactive: bool,
) -> egui::Response {
    let rect = ui.max_rect();
    if let Some(fill) = background {
        ui.painter().rect_filled(rect, 0., fill);
    }
    let stroke = Stroke::new(0.7, stroke);
    ui.painter()
        .line_segment([rect.right_top(), rect.right_bottom()], stroke);
    ui.painter()
        .line_segment([rect.left_bottom(), rect.right_bottom()], stroke);
    let layout = if numeric {
        egui::Layout::right_to_left(Align::Center)
    } else {
        egui::Layout::left_to_right(Align::Center)
    };
    ui.with_layout(layout, |ui| {
        ui.add(egui::Label::new(text).truncate().sense(if interactive {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        }))
    })
    .inner
}

pub(super) fn sql_colors(text: &str, dark: bool) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let font = egui::FontId::monospace(13.);
    let normal = if dark {
        Color32::from_gray(220)
    } else {
        Color32::from_gray(20)
    };
    let mut offset = 0;
    for token in sql_engine::code_tokens(text) {
        let raw = token.as_str();
        let upper = raw.to_ascii_uppercase();
        let comment = raw.starts_with("--") || raw.starts_with("/*");
        let string = raw.contains('\'') && raw.len() > 1;
        let keyword = sql_engine::ORACLE_KEYWORDS.contains(&upper.as_str());
        let color = if comment {
            Color32::from_rgb(0, 128, 0)
        } else if keyword {
            if dark {
                Color32::from_rgb(120, 175, 255)
            } else {
                Color32::from_rgb(0, 0, 210)
            }
        } else if string {
            Color32::from_rgb(150, 32, 35)
        } else {
            normal
        };
        let format = |color| egui::TextFormat {
            font_id: font.clone(),
            color,
            ..Default::default()
        };
        job.append(&text[offset..token.start()], 0., format(normal));
        let mut format = format(color);
        format.italics = comment;
        job.append(raw, 0., format);
        offset = token.end();
    }
    job.append(
        &text[offset..],
        0.,
        egui::TextFormat {
            font_id: font,
            color: normal,
            ..Default::default()
        },
    );
    job
}

pub(super) struct Draft {
    action: &'static str,
    table: String,
    rowid: Option<String>,
    fields: Vec<RowField>,
}

fn quoted_ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

pub(super) fn editable_sql(sql: &str, schema: &str) -> (String, Option<String>) {
    static TABLE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
        r#"(?is)^EDIT\s+((?:"[^"]+"|[A-Z][A-Z0-9_$#]*)(?:\.(?:"[^"]+"|[A-Z][A-Z0-9_$#]*))?)\s*;?\s*$"#).unwrap()
    });
    let cleaned = sql_engine::strip_leading_comments(sql);
    let Some(table) = TABLE.captures(cleaned).and_then(|c| c.get(1)) else {
        return (sql.into(), None);
    };
    let normalize = |part: &str| {
        if part.starts_with('"') {
            quoted_ident(part.trim_matches('"'))
        } else {
            quoted_ident(&part.to_ascii_uppercase())
        }
    };
    let table = table.as_str();
    let (owner, table) = table
        .split_once('.')
        .map(|(owner, table)| (normalize(owner), normalize(table)))
        .unwrap_or_else(|| (quoted_ident(schema), normalize(table)));
    let qualified = format!("{owner}.{table}");
    (
        format!("SELECT t.ROWID AS VOAD_ROWID, t.* FROM {qualified} t"),
        Some(qualified),
    )
}

impl Draft {
    fn open(table: &str, result: &QueryResult, row: usize, action: &'static str) -> Option<Self> {
        let id = result.columns.iter().position(|c| c.name == "VOAD_ROWID")?;
        let rowid = result
            .rows
            .get(row)
            .and_then(|row| row.get(id))
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned);
        if action != "Insert" && rowid.is_none() {
            return None;
        }
        let fields = result
            .columns
            .iter()
            .enumerate()
            .filter(|(column, _)| *column != id)
            .map(|(index, column)| {
                let original = if action == "Insert" {
                    None
                } else {
                    result.rows.get(row).and_then(|row| row.get(index)).cloned()
                };
                RowField {
                    column: column.name.clone(),
                    input: original
                        .as_ref()
                        .map(json_cell_to_string)
                        .unwrap_or_default(),
                    null: original.as_ref().is_some_and(serde_json::Value::is_null),
                    original,
                    selected: false,
                    numeric: column.data_type == "Number",
                }
            })
            .collect();
        Some(Self {
            action,
            table: table.into(),
            rowid,
            fields,
        })
    }

    fn sql(&self) -> anyhow::Result<(String, Vec<oracle_rs::Value>)> {
        use oracle_rs::Value;
        let mut arguments = Vec::new();
        let mut columns = Vec::new();
        for field in self.fields.iter().filter(|f| f.selected) {
            columns.push(quoted_ident(&field.column));
            let bind = editor_tools::BindInput {
                name: field.column.clone(),
                text: field.input.clone(),
                kind: if field.null {
                    editor_tools::BindType::Null
                } else if field.numeric {
                    editor_tools::BindType::Number
                } else {
                    editor_tools::BindType::Text
                },
            };
            arguments.push(bind.value()?);
        }
        let count = arguments.len();
        let sql = match self.action {
            "Insert" => {
                anyhow::ensure!(count > 0, "Select at least one field");
                let params = (1..=count)
                    .map(|i| format!(":{i}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "INSERT INTO {} ({}) VALUES ({params})",
                    self.table,
                    columns.join(", ")
                )
            }
            "Update" => {
                anyhow::ensure!(count > 0, "Select at least one field");
                let set = columns
                    .iter()
                    .enumerate()
                    .map(|(i, col)| format!("{col}=:{}", i + 1))
                    .collect::<Vec<_>>()
                    .join(", ");
                arguments.push(Value::String(self.rowid.clone().unwrap_or_default()));
                format!(
                    "UPDATE {} SET {set} WHERE ROWID=CHARTOROWID(:{})",
                    self.table,
                    count + 1
                )
            }
            _ => {
                arguments.push(Value::String(self.rowid.clone().unwrap_or_default()));
                format!("DELETE FROM {} WHERE ROWID=CHARTOROWID(:1)", self.table)
            }
        };
        Ok((sql, arguments))
    }
}

impl VoadApp {
    pub(super) fn render_grid_draft(&mut self, ctx: &egui::Context) {
        let index = self.workspace.active_editor_idx;
        let Some(mut draft) = self.workspace.editor_tabs[index].tools.grid_draft.take() else {
            return;
        };
        let (mut open, mut post, mut cancel) = (true, false, false);
        egui::Window::new(format!("{} row", draft.action))
            .id(self.editor_id().with("row_draft"))
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(&draft.table);
                if draft.action == "Delete" {
                    ui.label("Delete the selected row?");
                } else {
                    egui::ScrollArea::vertical()
                        .max_height(330.)
                        .show(ui, |ui| {
                            egui::Grid::new("editor_row_fields").show(ui, |ui| {
                                for field in &mut draft.fields {
                                    ui.checkbox(&mut field.selected, &field.column);
                                    ui.add_enabled(
                                        field.selected && !field.null,
                                        egui::TextEdit::singleline(&mut field.input),
                                    );
                                    ui.add_enabled(
                                        field.selected,
                                        egui::Checkbox::new(&mut field.null, "NULL"),
                                    );
                                    ui.end_row();
                                }
                            });
                        });
                }
                ui.horizontal(|ui| {
                    post = ui.button("Post").clicked();
                    cancel = ui.button("Revert").clicked();
                });
            });
        if post {
            match draft.sql() {
                Ok((sql, binds)) => {
                    let tab = &mut self.workspace.editor_tabs[index];
                    tab.tools.grid_reload = tab.tools.grid_sql.clone();
                    self.launch_editor_job(ctx, sql, binds, false, Default::default());
                }
                Err(error) => {
                    self.workspace.status_text = error.to_string();
                    self.workspace.editor_tabs[index].tools.grid_draft = Some(draft);
                }
            }
        } else if open && !cancel {
            self.workspace.editor_tabs[index].tools.grid_draft = Some(draft);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_requires_a_single_identifier_and_schema_qualifies_it() {
        let (query, table) = editable_sql("EDIT VOAD_RELEASE_TEST;", "VOAD_QA");
        assert_eq!(table.as_deref(), Some("\"VOAD_QA\".\"VOAD_RELEASE_TEST\""));
        assert!(query.starts_with("SELECT t.ROWID"));
        assert!(
            editable_sql(
                "EDIT VOAD_RELEASE_TEST; DELETE FROM VOAD_RELEASE_TEST",
                "VOAD_QA"
            )
            .1
            .is_none()
        );
    }
}
