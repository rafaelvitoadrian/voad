use super::{json_cell_to_string, render_toad_grid, theme};
use eframe::egui;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap},
    fmt::Write as _,
    io::Write as _,
};

#[derive(Default)]
pub(super) struct Analysis {
    pub(super) open: bool,
    mode: Mode,
    group: usize,
    pivot: usize,
    value: usize,
    result: Option<(Vec<String>, Vec<Vec<Value>>)>,
    error: Option<String>,
    sorts: HashMap<String, (usize, bool)>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Range,
    Group,
    Pivot,
}

#[derive(Default, Clone, Copy)]
struct Totals {
    count: usize,
    numeric: usize,
    sum: f64,
    min: Option<f64>,
    max: Option<f64>,
}

impl Totals {
    fn add(&mut self, cell: &Value) {
        if cell.is_null() {
            return;
        }
        self.count += 1;
        if let Some(value) = cell.as_f64() {
            self.sum += value;
            self.numeric += 1;
            self.min = Some(self.min.map_or(value, |min| min.min(value)));
            self.max = Some(self.max.map_or(value, |max| max.max(value)));
        }
    }
}

fn range(rows: &[&[Value]], columns: (usize, usize)) -> (Vec<String>, Vec<Vec<Value>>) {
    let mut totals = Totals::default();
    for row in rows {
        for cell in row.iter().skip(columns.0).take(columns.1 - columns.0 + 1) {
            totals.add(cell);
        }
    }
    let average = (totals.numeric != 0).then(|| totals.sum / totals.numeric as f64);
    let sum = (totals.numeric != 0).then_some(totals.sum);
    (
        ["Non-NULL", "Numeric", "Sum", "Average", "Min", "Max"]
            .map(String::from)
            .to_vec(),
        vec![vec![
            json!(totals.count),
            json!(totals.numeric),
            json!(sum),
            json!(average),
            json!(totals.min),
            json!(totals.max),
        ]],
    )
}

fn group(
    rows: &[&[Value]],
    headers: &[String],
    selected: usize,
    measure: usize,
) -> (Vec<String>, Vec<Vec<Value>>) {
    let mut groups = BTreeMap::<String, (Value, Totals, usize)>::new();
    for row in rows {
        let key = row.get(selected).unwrap_or(&Value::Null);
        let entry = groups
            .entry(key.to_string())
            .or_insert_with(|| (key.clone(), Totals::default(), 0));
        entry.1.add(row.get(measure).unwrap_or(&Value::Null));
        entry.2 += 1;
    }
    let data = groups
        .into_values()
        .map(|(name, totals, count)| {
            vec![
                name,
                json!(count),
                if totals.numeric == 0 {
                    Value::Null
                } else {
                    json!(totals.sum)
                },
            ]
        })
        .collect();
    (
        vec![
            headers[selected].clone(),
            "Rows".into(),
            format!("Sum of {}", headers[measure]),
        ],
        data,
    )
}

fn pivot(
    rows: &[&[Value]],
    headers: &[String],
    grouping: usize,
    category: usize,
) -> anyhow::Result<(Vec<String>, Vec<Vec<Value>>)> {
    let mut categories = BTreeMap::<String, Value>::new();
    let mut grouped = BTreeMap::<String, (Value, BTreeMap<String, usize>)>::new();
    for row in rows {
        let key = row.get(grouping).unwrap_or(&Value::Null);
        let category = row.get(category).unwrap_or(&Value::Null);
        categories
            .entry(category.to_string())
            .or_insert_with(|| category.clone());
        anyhow::ensure!(
            categories.len() <= 40,
            "Pivot has more than 40 categories. Filter the grid or select another column."
        );
        let (_, counts) = grouped
            .entry(key.to_string())
            .or_insert_with(|| (key.clone(), BTreeMap::new()));
        *counts.entry(category.to_string()).or_default() += 1;
    }
    let mut columns = vec![headers[grouping].clone()];
    columns.extend(categories.values().map(|value| {
        if value.is_null() {
            "NULL".into()
        } else {
            json_cell_to_string(value)
        }
    }));
    let data = grouped
        .into_values()
        .map(|(name, counts)| {
            let mut row = vec![name];
            row.extend(
                categories
                    .keys()
                    .map(|key| json!(counts.get(key).copied().unwrap_or_default())),
            );
            row
        })
        .collect();
    Ok((columns, data))
}

impl Analysis {
    pub(super) fn open(&mut self) {
        self.open = true;
        self.result = None;
    }

    pub(super) fn render(
        &mut self,
        ui: &egui::Ui,
        id: egui::Id,
        headers: &[String],
        rows: &[&[Value]],
        selected: &[&[Value]],
        columns: (usize, usize),
    ) {
        if headers.is_empty() || !self.open {
            return;
        }
        let mut open = self.open;
        crate::native_ui::design::window("Grid Analysis").id(id).default_width(560.).open(&mut open).show(ui.ctx(), |ui| {
            ui.horizontal_wrapped(|ui| {
                for (mode, label) in [(Mode::Range, "Selected range"), (Mode::Group, "Group by"), (Mode::Pivot, "Pivot counts")] {
                    if ui.selectable_value(&mut self.mode, mode, label).clicked() { self.result = None; self.error = None; }
                }
            });
            ui.separator();
            if self.mode == Mode::Range {
                ui.label(format!("{} rows × {} columns. Use Shift with click or arrow keys to extend the range.", selected.len(), columns.1 - columns.0 + 1));
                self.result = Some(range(selected, columns));
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Group");
                    choose(ui, "group", &mut self.group, headers);
                    let (label, id, value) = if self.mode == Mode::Group { ("Numeric measure", "measure", &mut self.value) }
                        else { ("Pivot category", "category", &mut self.pivot) };
                    ui.label(label);
                    choose(ui, id, value, headers);
                });
                if ui.button("Calculate from filtered rows").clicked() {
                    let status = if self.mode == Mode::Group {
                        Ok(group(rows, headers, self.group, self.value))
                    } else {
                        pivot(rows, headers, self.group, self.pivot)
                    };
                    match status {
                        Ok(output) => { self.result = Some(output); self.error = None; }
                        Err(error) => { self.error = Some(error.to_string()); self.result = None; }
                    }
                }
            }
            if let Some(error) = &self.error { theme::error_banner(ui, error); }
            if let Some((columns, data)) = &self.result {
                render_toad_grid(ui, "grid-analysis", columns, data, &mut self.sorts, None);
            }
        });
        self.open = open;
    }
}

fn choose(ui: &mut egui::Ui, id: &'static str, selected: &mut usize, columns: &[String]) {
    *selected = (*selected).min(columns.len() - 1);
    egui::ComboBox::from_id_salt(id)
        .selected_text(&columns[*selected])
        .show_ui(ui, |ui| {
            for (index, column) in columns.iter().enumerate() {
                ui.selectable_value(selected, index, column);
            }
        });
}

pub(super) struct PrintPreview {
    title: String,
    date: String,
    headings: String,
    rule: String,
    body: Vec<String>,
    page: usize,
    result: Option<Result<String, String>>,
    print: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
}

fn printable_cell(text: &str, width: usize) -> String {
    let clean = text.replace(['\n', '\t', '\r'], " ");
    if clean.chars().count() > width {
        let prefix = clean
            .chars()
            .take(width.saturating_sub(1))
            .collect::<String>();
        return format!("{prefix}…");
    }
    format!("{clean:<width$}")
}

impl PrintPreview {
    pub(super) fn text<'a>(title:&str,lines:impl IntoIterator<Item=&'a str>)->Self{
        let mut v=Self::new(title,&[],std::iter::empty());
        for line in lines{
            let mut chars=line.chars().peekable();
            if chars.peek().is_none(){v.body.push(String::new());}
            while chars.peek().is_some(){v.body.push(chars.by_ref().take(96).collect());}
        }
        v
    }
    pub(super) fn new<'a>(
        title: impl Into<String>,
        columns: &[String],
        rows: impl IntoIterator<Item = &'a [Value]>,
    ) -> Self {
        let rows = rows.into_iter().collect::<Vec<_>>();
        let widths = columns
            .iter()
            .enumerate()
            .map(|(index, column)| {
                rows.iter()
                    .filter_map(|row| row.get(index))
                    .map(|cell| json_cell_to_string(cell).chars().count())
                    .fold(column.chars().count(), usize::max)
                    .clamp(3, 28)
            })
            .collect::<Vec<_>>();
        let format_row = |cells: Vec<String>| {
            cells
                .iter()
                .zip(&widths)
                .map(|(cell, &width)| printable_cell(cell, width))
                .collect::<Vec<_>>()
                .join(" | ")
        };
        Self {
            title: title.into(),
            date: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
            headings: format_row(columns.to_vec()),
            rule: widths
                .iter()
                .map(|&n| "-".repeat(n))
                .collect::<Vec<_>>()
                .join("-+-"),
            body: rows
                .iter()
                .map(|row| format_row(row.iter().map(json_cell_to_string).collect()))
                .collect(),
            page: 0,
            result: None,
            print: None,
        }
    }

    fn output(&self, page: usize) -> String {
        let mut report = String::new();
        let pages = self.body.len().div_ceil(42).max(1);
        let _ = writeln!(
            report,
            "{}\n{}    Page {} / {}\n\n{}\n{}",
            self.title,
            self.date,
            page + 1,
            pages,
            self.headings,
            self.rule
        );
        for row in self.body.iter().skip(page * 42).take(42) {
            let _ = writeln!(report, "{row}");
        }
        report
    }

    pub(super) fn show(ctx: &egui::Context, id: egui::Id, preview: &mut Option<Self>) {
        let Some(content) = preview else { return };
        let mut open = true;
        if let Some(job) = &content.print
            && let Ok(result) = job.try_recv()
        {
            content.result = Some(result);
            content.print = None;
        }
        crate::native_ui::design::window("Print Preview")
            .id(id)
            .default_size([670., 470.])
            .open(&mut open)
            .show(ctx, |ui| {
                let pages = content.body.len().div_ceil(42).max(1);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(content.page > 0, egui::Button::new("Previous page"))
                        .clicked()
                    {
                        content.page -= 1;
                    }
                    ui.label(format!("{} / {pages}", content.page + 1));
                    if ui
                        .add_enabled(content.page + 1 < pages, egui::Button::new("Next page"))
                        .clicked()
                    {
                        content.page += 1;
                    }
                    if ui
                        .add_enabled(content.print.is_none(), egui::Button::new("Print"))
                        .clicked()
                    {
                        let report = (0..pages)
                            .map(|page| content.output(page))
                            .collect::<Vec<_>>()
                            .join("\n\x0c");
                        let (tx, rx) = std::sync::mpsc::channel();
                        let ctx = ctx.clone();
                        content.print = Some(rx);
                        std::thread::spawn(move || {
                            let _ =
                                tx.send(send_to_printer(&report).map_err(|err| format!("{err:#}")));
                            ctx.request_repaint();
                        });
                    }
                });
                if content.print.is_some() {
                    ui.spinner();
                }
                if let Some(result) = &content.result {
                    match result {
                        Ok(status) => {
                            ui.label(status);
                        }
                        Err(error) => theme::error_banner(ui, error),
                    }
                }
                ui.separator();
                egui::ScrollArea::both().show(ui, |ui| ui.monospace(content.output(content.page)));
            });
        if !open {
            *preview = None;
        }
    }
}

fn send_to_printer(report: &str) -> anyhow::Result<String> {
    use std::process::{Command, Stdio};
    #[cfg(target_os = "windows")]
    let mut command = {
        use std::os::windows::process::CommandExt;
        let mut command = Command::new("powershell.exe");
        command.args(["-NoProfile", "-NonInteractive", "-Command",
            "$ErrorActionPreference='Stop'; [Console]::InputEncoding=[Text.Encoding]::UTF8; [Console]::In.ReadToEnd() | Out-Printer"])
            .creation_flags(0x0800_0000);
        command
    };
    #[cfg(not(target_os = "windows"))]
    let mut command = Command::new("lp");
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut input = child
        .stdin
        .take()
        .ok_or_else(|| anyhow::anyhow!("Printer input unavailable"))?;
    let output = std::thread::scope(|scope| {
        let writer = scope.spawn(move || input.write_all(report.as_bytes()));
        let output = child.wait_with_output()?;
        anyhow::ensure!(
            output.status.success(),
            "Printing failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
        writer
            .join()
            .map_err(|_| anyhow::anyhow!("Printer input worker failed"))??;
        Ok::<_, anyhow::Error>(output)
    })?;
    let response = String::from_utf8_lossy(&output.stdout);
    Ok(if response.trim().is_empty() {
        "Print job submitted.".into()
    } else {
        response.trim().into()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires a configured virtual print queue"]
    fn submits_grid_report_to_the_system_print_queue() -> anyhow::Result<()> {
        let row = [json!("VOAD_PRINT_PROBE"), json!(149)];
        let headers = ["Dispatch".into(), "Version".into()];
        let preview = PrintPreview::new("VOAD print verification", &headers, [row.as_slice()]);
        let accepted = send_to_printer(&preview.output(0))?;
        assert!(!accepted.is_empty());
        eprintln!("{accepted}");
        Ok(())
    }

    #[test]
    fn range_ignores_null_and_text_for_numeric_calculation() {
        let row = [json!(2), json!("word"), Value::Null, json!(8)];
        let (_, data) = range(&[&row], (0, 3));
        assert_eq!(
            data[0],
            vec![
                json!(3),
                json!(2),
                json!(10.),
                json!(5.),
                json!(2.),
                json!(8.)
            ]
        );
    }

    #[test]
    fn pivot_totals_and_preview_pagination_follow_the_input() {
        let sales = [json!("Jakarta"), json!("December")];
        let (headers, rows) =
            pivot(&[&sales, &sales], &["City".into(), "Month".into()], 0, 1).unwrap();
        assert_eq!(headers, ["City", "December"]);
        assert_eq!(rows[0][1], 2);
        let preview =
            PrintPreview::new("Sales", &headers, std::iter::repeat_n(sales.as_slice(), 43));
        assert!(preview.output(1).contains("Page 2 / 2"));
        assert_eq!(preview.output(1).matches("Jakarta").count(), 1);
    }
}
