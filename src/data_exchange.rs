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

pub(crate) fn destination(owner: &str, table: &str) -> Result<String> {
    Ok(format!("{}.{}", oracle_name(owner)?, oracle_name(table)?))
}

pub(crate) fn csv_insert_sql(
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
        for (i, field) in record.iter().enumerate() {
            ensure!(
                !field.contains(char::from(0)),
                "NUL character in CSV data record {}, column {}",
                count + 1,
                i + 1
            );
        }
        let values = record
            .iter()
            .map(|field| {
                if field.is_empty() {
                    "NULL".into()
                } else {
                    csv_sql_value(field)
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

// Oracle STANDARD allows 4000 bytes per SQL text literal. Promote each chunk
// before concatenating so the SQL expression itself will not overflow VARCHAR2.
fn csv_sql_value(mut text: &str) -> String {
    if text.len() <= 4000 {
        return sql_literal(&Value::String(text.to_owned()));
    }
    let mut parts = Vec::new();
    while !text.is_empty() {
        let (head, tail) = text.split_at(text.floor_char_boundary(4000));
        parts.push(format!(
            "TO_CLOB({})",
            sql_literal(&Value::String(head.to_owned()))
        ));
        text = tail;
    }
    parts.join(" || ")
}

#[test]
fn csv56_supports_long_utf8_cells_and_rejects_nul() {
    let err = csv_insert_sql("HR", "T", "A,B\n1,ok\n2,x\0y", b',').unwrap_err();
    assert!(err.to_string().contains("record 2, column 2"));
    let prefix = "a".repeat(3999);
    let field = format!("{prefix}é'B");
    let (n, sql) = csv_insert_sql("HR", "T", &format!("A,B\n1,{field}"), b',').unwrap();
    assert_eq!(n, 1);
    assert!(sql.contains(&format!("TO_CLOB('{prefix}') || TO_CLOB('é''B')")));
}
