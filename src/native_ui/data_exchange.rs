pub(super) use crate::data_exchange::{csv_insert_sql, destination};
use serde_json::Value;

pub(super) fn compare_data_grid(
    ui: &mut eframe::egui::Ui,
    result: &crate::models::DataCompareResult,
    sorts: &mut std::collections::HashMap<String, (usize, bool)>,
) {
    use serde_json::json;
    for (id, label, data) in [
        ("cmp-source-only", "Source only", &result.source_only),
        ("cmp-target-only", "Target only", &result.target_only),
    ] {
        ui.collapsing(format!("{label} ({})", data.len()), |ui| {
            let Some(row) = data.first().and_then(Value::as_object) else {
                return;
            };
            let columns = row.keys().cloned().collect::<Vec<_>>();
            let rows = data
                .iter()
                .map(|row| columns.iter().map(|column| row[column].clone()).collect())
                .collect::<Vec<_>>();
            super::render_toad_grid(ui, id, &columns, &rows, sorts, None);
        });
    }
    ui.collapsing(
        format!("Changed rows ({})", result.differences.len()),
        |ui| {
            let columns = ["Key", "Column", "Source", "Target"].map(String::from);
            let mut rows = Vec::new();
            for diff in &result.differences {
                let Some(source) = diff["source"].as_object() else {
                    continue;
                };
                for (column, value) in source {
                    let target = &diff["target"][column];
                    if value != target {
                        let key = diff
                            .get("key")
                            .or_else(|| diff.get("pk"))
                            .unwrap_or(&Value::Null);
                        rows.push(vec![
                            json!(key.to_string()),
                            json!(column),
                            value.clone(),
                            target.clone(),
                        ]);
                    }
                }
            }
            super::render_toad_grid(ui, "cmp-changes", &columns, &rows, sorts, None);
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_accepts_escaped_quotes_multiline_fields_and_crlf() {
        let text = "id,name,detail\r\n1,\"Jakarta, Indonesia\",\"says \"\"hi\"\"\r\nnext line\"\r\n2,O'Reilly,\r\n";
        let (count, sql) = csv_insert_sql("hr", "people", text, b',').unwrap();
        assert_eq!(count, 2);
        assert!(sql.contains("\"HR\".\"PEOPLE\" (\"ID\", \"NAME\", \"DETAIL\")"));
        assert!(sql.contains("'Jakarta, Indonesia', 'says \"hi\"\r\nnext line'"));
        assert!(sql.contains("'O''Reilly', NULL"));
    }

    #[test]
    fn csv_rejects_invalid_row_width_and_duplicate_columns() {
        assert!(csv_insert_sql("HR", "T", "ID,NAME\n1,", b',').is_ok());
        assert!(csv_insert_sql("HR", "T", "ID,NAME\n1,A,EXTRA", b',').is_err());
        assert!(csv_insert_sql("HR", "T", "id,ID\n1,2", b',').is_err());
        assert!(csv_insert_sql("HR", "T", "id", b',').is_err());
        assert!(csv_insert_sql("HR", "T", "ID,NAME\n1,\"open quote", b',').is_err());
        assert!(csv_insert_sql("HR", "", "id\n1", b',').is_err());
    }
}
