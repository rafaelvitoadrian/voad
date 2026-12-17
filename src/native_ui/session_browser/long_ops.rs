use super::*;

const FIELDS: &[(&str, &str, f32)] = &[
    ("INST_ID", "Instance", 80.),
    ("SID", "SID", 60.),
    ("CONTEXT", "Context", 80.),
    ("PCT_COMPLETE", "% Complete", 115.),
    ("START_TIME", "Start Time", 165.),
    ("TIME_REMAINING", "Time Remaining", 132.),
    ("MESSAGE", "Message", 380.),
    ("ELAPSED_SECONDS", "Elapsed Seconds", 140.),
];

fn project(
    columns: &[String],
    rows: db::Rows,
    rac: bool,
) -> (Vec<String>, db::Rows, Vec<Option<f32>>) {
    let mut order = Vec::new();
    let mut names = Vec::new();
    let mut widths = Vec::new();
    for &(field, title, width) in FIELDS {
        if !rac && field == "INST_ID" {
            continue;
        }
        if let Some(i) = columns.iter().position(|c| {
            c == field
                || (field == "PCT_COMPLETE" && c == "% COMPLETE")
                || (field == "ELAPSED_SECONDS" && c == "ELAPSED_SEC")
        }) {
            order.push(i);
            names.push(title.to_owned());
            widths.push(Some(width));
        }
    }
    // Retain technical columns for sorting, inspection and Copy Row.
    for (i, field) in columns.iter().enumerate() {
        if !order.contains(&i) {
            order.push(i);
            names.push(field.clone());
            widths.push(None);
        }
    }
    let values = rows
        .into_iter()
        .map(|mut row| {
            order
                .iter()
                .map(|&i| row.get_mut(i).map(Value::take).unwrap_or_default())
                .collect()
        })
        .collect();
    (names, values, widths)
}

pub(super) fn render(
    ui: &mut egui::Ui,
    columns: &[String],
    rows: db::Rows,
    rac: bool,
    sorts: &mut HashMap<String, (usize, bool)>,
) {
    if columns.is_empty() {
        return;
    }
    let (names, rows, widths) = project(columns, rows, rac);
    let grid = if rac { "long_ops_rac" } else { "long_ops" };
    editor_grid::prepare_table(ui, grid, &names, &rows, &widths, false);
    let height = editor_grid::pane_body_height(ui);
    standard_grid(ui, grid, &names, &rows, sorts, None, height);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compact_order_keeps_numeric_precision_and_identity() {
        let columns = [
            "INST_ID",
            "SID",
            "SERIAL#",
            "CON_ID",
            "CONTEXT",
            "OPNAME",
            "TARGET",
            "PCT_COMPLETE",
            "SOFAR",
            "TOTALWORK",
            "UNITS",
            "START_TIME",
            "TIME_REMAINING",
            "ELAPSED_SECONDS",
            "MESSAGE",
        ]
        .map(String::from);
        let row = json!([
            1,
            491,
            48619,
            0,
            0,
            "Table Scan",
            "A",
            98.11,
            405751,
            413560,
            "Blocks",
            "start",
            2,
            45,
            "scan"
        ]);
        let rows = vec![row.as_array().unwrap().clone()];
        let (names, values, _) = project(&columns, rows.clone(), false);
        assert_eq!(
            &names[..7],
            [
                "SID",
                "Context",
                "% Complete",
                "Start Time",
                "Time Remaining",
                "Message",
                "Elapsed Seconds"
            ]
        );
        assert_eq!(values[0][2], 98.11);
        assert_eq!(values[0][5], "scan");
        assert_eq!(values[0].len(), columns.len());
        assert_eq!(db::cell(&names, &values[0], "SERIAL#"), Some(&json!(48619)));
        assert_eq!(project(&columns, rows, true).0[0], "Instance");
    }
}
