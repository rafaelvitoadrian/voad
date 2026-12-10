use crate::db::{sql_identifier, sql_literal};
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::collections::HashSet;

fn oracle_name(input: &str) -> Result<String> {
    let input = input.trim();
    if let Some(quoted) = input.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        ensure!(
            !quoted.is_empty() && !quoted.contains(['"', '\0']),
            "Invalid quoted Oracle identifier"
        );
        return Ok(sql_identifier(quoted));
    }
    ensure!(
        !input.is_empty() && !input.contains(['"', '\0']),
        "Invalid Oracle identifier"
    );
    Ok(sql_identifier(&input.to_uppercase()))
}

fn validate_fields(content: &str, delimiter: u8) -> Result<()> {
    #[derive(Clone, Copy)]
    enum State {
        Start,
        Bare,
        Quoted,
        Quote,
    }
    let mut state = State::Start;
    for (byte, ch) in content.bytes().enumerate() {
        state = match (state, ch) {
            (State::Quoted, b'"') => State::Quote,
            (State::Quoted, _) => State::Quoted,
            (State::Start, b'"') | (State::Quote, b'"') => State::Quoted,
            (_, b'\n' | b'\r') => State::Start,
            (_, value) if value == delimiter => State::Start,
            (State::Bare, b'"') | (State::Quote, _) => {
                anyhow::bail!("Unexpected CSV character at byte {}", byte + 1)
            }
            _ => State::Bare,
        };
    }
    ensure!(
        !matches!(state, State::Quoted),
        "CSV ends inside a quoted field"
    );
    Ok(())
}

pub(super) fn destination(owner: &str, table: &str) -> Result<String> {
    Ok(format!("{}.{}", oracle_name(owner)?, oracle_name(table)?))
}

pub(super) fn csv_insert_sql(
    owner: &str,
    table: &str,
    content: &str,
    delimiter: u8,
) -> Result<(usize, String)> {
    let destination = destination(owner, table)?;
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    validate_fields(content, delimiter)?;
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .from_reader(content.as_bytes());
    let headers = reader.headers().context("Read CSV headers")?;
    ensure!(
        !headers.is_empty(),
        "The first CSV record must contain column names"
    );
    let columns = headers
        .iter()
        .map(oracle_name)
        .collect::<Result<Vec<_>>>()?;
    ensure!(
        columns.iter().collect::<HashSet<_>>().len() == columns.len(),
        "Duplicate column name in CSV header"
    );
    let columns = columns.join(", ");
    let mut output = String::new();
    let mut count = 0;
    for record in reader.records() {
        let record = record.with_context(|| format!("Read CSV data record {}", count + 1))?;
        let values = record
            .iter()
            .map(|field| {
                if field.is_empty() {
                    "NULL".into()
                } else {
                    sql_literal(&Value::String(field.to_owned()))
                }
            })
            .collect::<Vec<_>>()
            .join(", ");
        use std::fmt::Write;
        writeln!(
            output,
            "INSERT INTO {destination} ({columns}) VALUES ({values});"
        )?;
        count += 1;
    }
    ensure!(count > 0, "CSV contains a header and no data records");
    Ok((count, output))
}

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
