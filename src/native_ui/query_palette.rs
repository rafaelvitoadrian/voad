//! TFrQBExpressionEditor: double click, keyboard or drag to insert a snippet.
use super::*;

const FUNCTIONS: &[&str] = &[
    "NVL(·, 0)",
    "NVL2(·, 1, 0)",
    "COALESCE(·, 0)",
    "NULLIF(·, 0)",
    "CASE WHEN · THEN 1 ELSE 0 END",
    "DECODE(·, 1, 'Y', 'N')",
    "TO_CHAR(·, 'YYYY-MM-DD')",
    "TO_DATE(·, 'YYYY-MM-DD')",
    "TO_TIMESTAMP(·, 'YYYY-MM-DD HH24:MI:SS')",
    "TO_NUMBER(·)",
    "CAST(· AS NUMBER)",
    "SUM(·)",
    "COUNT(·)",
    "COUNT(DISTINCT ·)",
    "AVG(·)",
    "MIN(·)",
    "MAX(·)",
    "LISTAGG(·, ', ') WITHIN GROUP (ORDER BY 1)",
    "ROW_NUMBER() OVER (ORDER BY ·)",
    "DENSE_RANK() OVER (ORDER BY ·)",
    "RANK() OVER (ORDER BY ·)",
    "SUM(·) OVER (PARTITION BY )",
    "LAG(·) OVER (ORDER BY )",
    "LEAD(·) OVER (ORDER BY )",
    "FIRST_VALUE(·) OVER (ORDER BY )",
    "UPPER(·)",
    "LOWER(·)",
    "INITCAP(·)",
    "TRIM(·)",
    "SUBSTR(·, 1, 10)",
    "INSTR(·, '')",
    "LENGTH(·)",
    "REPLACE(·, '', '')",
    "REGEXP_REPLACE(·, '', '')",
    "ROUND(·, 2)",
    "TRUNC(·)",
    "ABS(·)",
    "MOD(·, 2)",
    "CEIL(·)",
    "FLOOR(·)",
    "GREATEST(·, 0)",
    "LEAST(·, 0)",
    "ADD_MONTHS(·, 1)",
    "LAST_DAY(·)",
    "MONTHS_BETWEEN(SYSDATE, ·)",
    "EXTRACT(YEAR FROM ·)",
    "SYSDATE",
    "SYSTIMESTAMP",
    "JSON_VALUE(·, '$.')",
    "JSON_QUERY(·, '$')",
    "JSON_EXISTS(·, '$')",
    "JSON_ARRAYAGG(·)",
    "JSON_OBJECTAGG(KEY 'key' VALUE ·)",
    "TO_CLOB(·)",
    "TO_NCHAR(·)",
    "TO_TIMESTAMP_TZ(·, 'YYYY-MM-DD HH24:MI:SS TZH:TZM')",
    "SYS_EXTRACT_UTC(·)",
    "FROM_TZ(·, SESSIONTIMEZONE)",
    "NEXT_DAY(·, 'MONDAY')",
    "NUMTODSINTERVAL(·, 'SECOND')",
    "NUMTOYMINTERVAL(·, 'MONTH')",
    "LENGTHB(·)",
    "ASCII(·)",
    "CHR(·)",
    "DUMP(·)",
    "RAWTOHEX(·)",
    "HEXTORAW(·)",
    "LTRIM(·)",
    "RTRIM(·)",
    "LPAD(·, 10, '0')",
    "RPAD(·, 10, ' ')",
    "TRANSLATE(·, 'ab', 'AB')",
    "REGEXP_COUNT(·, '[0-9]')",
    "REGEXP_INSTR(·, '[0-9]')",
    "REGEXP_SUBSTR(·, '[^,]+')",
    "REGEXP_LIKE(·, '^[0-9]+$')",
    "SIGN(·)",
    "POWER(·, 2)",
    "SQRT(·)",
    "EXP(·)",
    "LN(·)",
    "LOG(10, ·)",
    "MEDIAN(·)",
    "STDDEV(·)",
    "VARIANCE(·)",
    "STDDEV_POP(·)",
    "STDDEV_SAMP(·)",
    "VAR_POP(·)",
    "VAR_SAMP(·)",
    "PERCENTILE_CONT(0.5) WITHIN GROUP (ORDER BY ·)",
    "PERCENTILE_DISC(0.5) WITHIN GROUP (ORDER BY ·)",
    "CUME_DIST() OVER (ORDER BY ·)",
    "PERCENT_RANK() OVER (ORDER BY ·)",
    "NTILE(4) OVER (ORDER BY ·)",
    "RATIO_TO_REPORT(·) OVER ()",
    "COUNT(·) OVER ()",
    "AVG(·) OVER ()",
    "GROUPING(·)",
    "GROUPING_ID(·)",
    "ROLLUP(·)",
    "CUBE(·)",
    "LNNVL(·)",
    "CONNECT_BY_ROOT ·",
    "SYS_CONNECT_BY_PATH(·, '/')",
];
const OPS: &[&str] = &[
    " = ",
    " <> ",
    " > ",
    " < ",
    " >= ",
    " <= ",
    " + ",
    " - ",
    " * ",
    " / ",
    " || ",
    " AND ",
    " OR ",
    " NOT ",
    " IS NULL",
    " IS NOT NULL",
    " LIKE ",
    " BETWEEN · AND ",
    " IN (·)",
    " NOT IN (·)",
    " EXISTS (·)",
    " NOT EXISTS (·)",
    "(·)",
    " AND (·)",
    " OR (·)",
    "NOT (·)",
    " LIKE · ESCAPE '/'",
    " AS ",
    " OVER (·)",
    " PARTITION BY ",
    " ORDER BY ",
    " DESC",
    " NULLS LAST",
];

#[derive(Default)]
pub(super) struct Palette {
    filter: String,
    page: usize,
    choice: Option<(String, bool)>,
    caret: Option<Range<usize>>,
}
#[derive(Clone)]
struct Snippet(String, bool);

pub(super) fn insert(text: &mut String, sel: Range<usize>, piece: &str, template: bool) -> usize {
    let byte = |i| text.char_indices().nth(i).map_or(text.len(), |p| p.0);
    let a = byte(sel.start);
    let b = byte(sel.end).max(a);
    let (replacement, advance) = if template && let Some((left, right)) = piece.split_once('·') {
        (
            format!("{left}{}{right}", &text[a..b]),
            left.chars().count() + text[a..b].chars().count(),
        )
    } else {
        (piece.to_owned(), piece.chars().count())
    };
    let pos = text[..a].chars().count() + advance;
    text.replace_range(a..b, &replacement);
    pos
}
impl Palette {
    fn list(
        &mut self,
        ui: &mut egui::Ui,
        idx: usize,
        cols: &[String],
        action: &mut Option<Snippet>,
    ) {
        let label = ["Columns", "Operators", "Functions"][idx];
        ui.push_id(label, |ui| {
            let height = ui.text_style_height(&egui::TextStyle::Body) * 7.;
            let filter = self.filter.to_uppercase();
            let matches = |v: &&str| filter.is_empty() || v.to_uppercase().contains(&filter);
            let items: Vec<&str> = match idx {
                0 => cols.iter().map(String::as_str).filter(matches).collect(),
                1 => OPS.iter().copied().filter(matches).collect(),
                _ => FUNCTIONS.iter().copied().filter(matches).collect(),
            };
            let row = ui.spacing().interact_size.y;
            if items.is_empty() {
                ui.weak(if idx == 0 && cols.is_empty() {
                    "No columns in scope."
                } else {
                    "No matches."
                });
                return;
            }
            egui::ScrollArea::vertical()
                .id_salt("symbols")
                .max_height(height)
                .auto_shrink([false, true])
                .show_rows(ui, row, items.len(), |ui, range| {
                    for i in range {
                        let raw = items[i];
                        let label = if idx == 0 {
                            raw.to_owned()
                        } else {
                            raw.trim().replace('·', "…")
                        };
                        let active = self
                            .choice
                            .as_ref()
                            .is_some_and(|v| v.0 == raw && v.1 == (idx != 0));
                        let r = ui
                            .add_sized(
                                [ui.available_width(), row],
                                egui::Button::selectable(active, &label)
                                    .truncate()
                                    .sense(egui::Sense::click_and_drag()),
                            )
                            .on_hover_text(&label);
                        if r.clicked() {
                            self.choice = Some((raw.into(), idx != 0));
                        }
                        if r.double_clicked()
                            || r.clicked() && !r.clicked_by(egui::PointerButton::Primary)
                        {
                            *action = Some(Snippet(raw.into(), idx != 0));
                        }
                        if r.drag_started() {
                            r.dnd_set_drag_payload(Snippet(raw.into(), idx != 0));
                        }
                    }
                });
        });
    }
    pub fn edit(&mut self, ui: &mut egui::Ui, text: &mut String, cols: &[String]) {
        let mut out = egui::TextEdit::multiline(text)
            .code_editor()
            .desired_width(f32::INFINITY)
            .desired_rows(3)
            .show(ui);
        if let Some(cursor) = out.cursor_range {
            let r = cursor.as_sorted_char_range();
            self.caret = Some(r.start.0..r.end.0);
        }
        let mut action = None;
        if let Some(value) = out.response.dnd_release_payload::<Snippet>() {
            if let Some(pos) = ui.ctx().pointer_latest_pos() {
                let i = out.galley.cursor_from_pos(pos - out.galley_pos).index.0;
                if !value.1
                    || !value.0.contains('·')
                    || !self
                        .caret
                        .as_ref()
                        .is_some_and(|r| r.start <= i && i <= r.end)
                {
                    self.caret = Some(i..i);
                }
            }
            action = Some((*value).clone());
        }
        let mut selected = None;
        let wide = ui.available_width() > ui.spacing().interact_size.x * 13.;
        ui.horizontal_wrapped(|ui| {
            let filter = ui.add(
                theme::text_field(&mut self.filter)
                    .hint_text("Find column, operator or function")
                    .desired_width(ui.available_width().min(ui.spacing().interact_size.x * 6.)),
            );
            if filter.changed() {
                self.choice = None
            }
            if ui
                .add_enabled(self.choice.is_some(), egui::Button::new("Insert"))
                .clicked()
                && let Some((s, template)) = &self.choice
            {
                action = Some(Snippet(s.clone(), *template));
            }
            ui.menu_button("Conditions", |ui| {
                let rows = branches::branches(text);
                if rows.is_empty() {
                    ui.weak("No nested conditions in this expression.");
                }
                egui::ScrollArea::vertical()
                    .id_salt("terms")
                    .show(ui, |ui| {
                        for (level, op, r) in rows {
                            let expr = &text[r.clone()];
                            let label = format!(
                                "{}{}  {}",
                                "  ".repeat(level - 1),
                                op,
                                expr.chars().take(36).collect::<String>()
                            );
                            if ui.button(label).on_hover_text(expr).clicked() {
                                selected = Some(
                                    text[..r.start].chars().count()..text[..r.end].chars().count(),
                                );
                                ui.close();
                            }
                        }
                    });
            });
            ui.menu_button("Qualify column", |ui| {
                let choices = branches::candidates(text, cols);
                if choices.is_empty() {
                    ui.weak("No shared column names to qualify.");
                }
                egui::ScrollArea::vertical()
                    .id_salt("aliases")
                    .show(ui, |ui| {
                        for (r, options) in choices {
                            let pos = text[..r.start].chars().count();
                            ui.label(format!("{} at character {}", &text[r.clone()], pos + 1));
                            for col in options {
                                if ui.button(&col).clicked() {
                                    self.caret = Some(pos..pos + text[r.clone()].chars().count());
                                    action = Some(Snippet(col, false));
                                    ui.close();
                                }
                            }
                        }
                    });
            });
        });
        if let Some(r) = selected {
            out.state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(r.start),
                    egui::text::CCursor::new(r.end),
                )));
            self.caret = Some(r);
            out.state.store(ui.ctx(), out.response.id);
            out.response.request_focus();
            return;
        }
        let labels = ["Columns", "Operators", "Functions"];
        if wide {
            ui.columns(3, |columns| {
                for (i, ui) in columns.iter_mut().enumerate() {
                    ui.strong(labels[i]);
                    self.list(ui, i, cols, &mut action);
                }
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                for (i, name) in labels.iter().enumerate() {
                    ui.selectable_value(&mut self.page, i, *name);
                }
            });
            self.list(ui, self.page, cols, &mut action);
        }
        if let Some(Snippet(piece, template)) = action {
            let n = text.chars().count();
            let idx = insert(text, self.caret.clone().unwrap_or(n..n), &piece, template);
            self.caret = Some(idx..idx);
            out.state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::one(
                    egui::text::CCursor::new(idx),
                )));
            out.state.store(ui.ctx(), out.response.id);
            out.response.request_focus();
        }
    }
}
