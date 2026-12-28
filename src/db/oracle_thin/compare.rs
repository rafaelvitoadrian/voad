use super::{OracleThinBackend, oracle_value_to_json};
use crate::db::{sql_identifier, sql_literal};
use crate::models::{ColumnMeta, DataCompareResult, SchemaCompareResult, SchemaDiffItem};
use anyhow::{Context, Result, anyhow, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use oracle_rs::{OracleType, Value};
use serde_json::{Value as Cell, json};
use std::collections::{BTreeSet, HashMap};
use std::sync::LazyLock;

const OBJECT_TYPES: &[&str] = &[
    "PACKAGE",
    "TYPE",
    "SEQUENCE",
    "TABLE",
    "VIEW",
    "MATERIALIZED VIEW",
    "INDEX",
    "SYNONYM",
    "FUNCTION",
    "PROCEDURE",
    "PACKAGE BODY",
    "TYPE BODY",
    "TRIGGER",
];

pub(super) fn name(input: &str) -> Result<String> {
    let input = input.trim();
    ensure!(
        !input.is_empty() && !input.contains('\0'),
        "An Oracle identifier is required"
    );
    if let Some(quoted) = input.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        ensure!(
            !quoted.is_empty() && !quoted.contains('"'),
            "Invalid quoted Oracle identifier"
        );
        return Ok(quoted.into());
    }
    ensure!(!input.contains('"'), "Invalid Oracle identifier");
    Ok(input.to_uppercase())
}

fn ddl_type(input: &str) -> String {
    let token = input.trim().to_ascii_uppercase();
    match token.as_str() {
        "TABLES" => "TABLE",
        "VIEWS" => "VIEW",
        "INDEXES" => "INDEX",
        "PROCEDURES" => "PROCEDURE",
        "FUNCTIONS" => "FUNCTION",
        "PACKAGES" => "PACKAGE",
        "TRIGGERS" => "TRIGGER",
        "SEQUENCES" => "SEQUENCE",
        "SYNONYMS" => "SYNONYM",
        "TYPES" => "TYPE",
        "MATERIALIZED VIEWS" => "MATERIALIZED VIEW",
        _ => &token,
    }
    .to_owned()
}

pub(crate) fn normalized_ddl(ddl: &str, owner: &str) -> String {
    static TOKENS: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r#"(?s)(?i:n?q)'(?:\[.*?\]'|\{.*?\}'|\(.*?\)'|<.*?>')|/\*.*?\*/|--[^\r\n]*|'(?:''|[^'])*'|"(?:[^"]|"")*"|\s+|[^\s]"#)
            .unwrap()
    });
    let quoted_owner = sql_identifier(owner);
    let mut tokens = TOKENS.find_iter(ddl).peekable();
    let mut result = String::new();
    while let Some(token) = tokens.next() {
        let text = token.as_str();
        if text == quoted_owner && tokens.peek().is_some_and(|next| next.as_str() == ".") {
            result.push_str("\"<owner>\"");
        } else {
            result.push_str(text);
        }
    }
    result.trim().to_owned()
}

pub(super) fn append_ddl(output: &mut String, kind: &str, ddl: &str) {
    let ddl = ddl.trim();
    output.push_str(ddl);
    if matches!(
        kind,
        "PACKAGE" | "PACKAGE BODY" | "TYPE" | "TYPE BODY" | "FUNCTION" | "PROCEDURE" | "TRIGGER"
    ) {
        if !ddl.ends_with(';') {
            output.push(';');
        }
        output.push_str("\n/\n\n");
    } else {
        if !ddl.ends_with(';') {
            output.push(';');
        }
        output.push_str("\n\n");
    }
}

impl OracleThinBackend {
    pub(super) async fn complete_query(
        &self,
        sql: &str,
    ) -> Result<(Vec<ColumnMeta>, Vec<Vec<Cell>>)> {
        let start=std::time::Instant::now();
        let result=super::super::monitor::traced(sql,self.fetch_catalog_rows(sql)).await;
        self.record_catalog(sql,start,&result).await;
        result
    }

    async fn fetch_catalog_rows(
        &self,
        sql: &str,
    ) -> Result<(Vec<ColumnMeta>, Vec<Vec<Cell>>)> {
        let conn = self.conn.lock().await;
        let mut page = conn.query_prefetched(sql, &[], 1).await?;
        let cursor = page.cursor_id;
        let wire_columns = page.columns.clone();
        let columns = wire_columns
            .iter()
            .map(|c| ColumnMeta {
                name: c.name.clone(),
                data_type: format!("{:?}", c.oracle_type),
                nullable: c.nullable,
            })
            .collect::<Vec<_>>();
        let result = async {
            let mut rows = Vec::new();
            loop {
                for row in &page.rows {
                    ensure!(
                        row.values().len() == columns.len(),
                        "Incomplete row received from Oracle"
                    );
                    let mut values = Vec::with_capacity(columns.len());
                    for (col, value) in wire_columns.iter().zip(row.values()) {
                        let value = match value {
                            Value::Lob(lob) if col.oracle_type == OracleType::Clob => {
                                match lob.as_locator() {
                                    Some(loc) => json!(conn.read_clob(loc).await?),
                                    None => json!(lob.as_string()?),
                                }
                            }
                            Value::Lob(lob) if col.oracle_type == OracleType::Blob => {
                                let bytes = match lob.as_locator() {
                                    Some(loc) => Some(conn.read_blob(loc).await?),
                                    None => lob.as_bytes()?,
                                };
                                json!(bytes.map(|data| STANDARD.encode(data)))
                            }
                            Value::Lob(_) => {
                                return Err(anyhow!(
                                    "Compare Data cannot read this Oracle LOB type: {}",
                                    col.name
                                ));
                            }
                            _ if col.oracle_type == OracleType::Number => value
                                .as_str()
                                .and_then(|n| n.parse::<serde_json::Number>().ok())
                                .map(Cell::Number)
                                .unwrap_or_else(|| oracle_value_to_json(value)),
                            Value::Bytes(data) => json!(STANDARD.encode(data)),
                            Value::Float(number) if !number.is_finite() => {
                                json!(number.to_string())
                            }
                            _ => oracle_value_to_json(value),
                        };
                        values.push(value);
                    }
                    rows.push(values);
                }
                if !page.has_more_rows {
                    break;
                }
                ensure!(
                    cursor != 0 && !page.rows.is_empty(),
                    "Oracle returned an incomplete fetch"
                );
                page = conn
                    .fetch_after(cursor, &wire_columns, 64, page.rows.last())
                    .await?;
            }
            Ok((columns, rows))
        }
        .await;
        conn.discard_query_cursor(cursor).await;
        result
    }

    async fn metadata_catalog(
        &self,
        owner: &str,
        kinds: &[&str],
    ) -> Result<BTreeSet<(String, String)>> {
        let owner = sql_literal(&json!(owner));
        let (_, available) = self
            .query_raw(
                &format!("SELECT username FROM all_users WHERE username = {owner}"),
                1,
            )
            .await?;
        ensure!(
            !available.is_empty(),
            "Schema {owner} does not exist or is not visible"
        );
        let kinds = kinds
            .iter()
            .map(|k| sql_literal(&json!(k)))
            .collect::<Vec<_>>()
            .join(", ");
        let view = if owner == sql_literal(&json!(self.user)) {
            "all_objects"
        } else {
            "dba_objects"
        };
        let (_, rows) = self
            .complete_query(&format!(
                "SELECT object_type, object_name FROM {view}
             WHERE owner = {owner} AND object_type IN ({kinds})
             AND subobject_name IS NULL AND generated = 'N' AND secondary = 'N'"
            ))
            .await?;
        rows.iter()
            .map(|row| {
                let kind = row[0]
                    .as_str()
                    .context("Oracle returned an empty object type")?;
                let name = row[1]
                    .as_str()
                    .context("Oracle returned an empty object name")?;
                Ok((kind.into(), name.into()))
            })
            .collect()
    }

    pub(super) async fn object_ddl(&self, owner: &str, kind: &str, name: &str) -> Result<String> {
        let function_kind = match kind {
            "DATABASE LINK" => "DB_LINK".into(),
            "PACKAGE" => "PACKAGE_SPEC".into(),
            "TYPE" => "TYPE_SPEC".into(),
            _ => kind.replace(' ', "_"),
        };
        let (_, rows) = self
            .query_raw(
                &format!(
                    "SELECT DBMS_METADATA.GET_DDL({}, {}, {}) FROM DUAL",
                    sql_literal(&json!(function_kind)),
                    sql_literal(&json!(name)),
                    sql_literal(&json!(owner))
                ),
                1,
            )
            .await
            .with_context(|| format!("Read DDL for {kind} {owner}.{name}"))?;
        rows.first()
            .and_then(|row| row.first())
            .and_then(Cell::as_str)
            .map(str::to_owned)
            .with_context(|| format!("Oracle returned no DDL for {kind} {owner}.{name}"))
    }

    pub(super) async fn schema_diff(
        &self,
        source: &str,
        target: &str,
    ) -> Result<SchemaCompareResult> {
        let source = name(source)?;
        let target = name(target)?;
        let source_objects = self.metadata_catalog(&source, OBJECT_TYPES).await?;
        let target_objects = self.metadata_catalog(&target, OBJECT_TYPES).await?;
        let mut summary = HashMap::from([
            ("identical".into(), 0),
            ("source_only".into(), 0),
            ("target_only".into(), 0),
            ("modified".into(), 0),
        ]);
        let mut items = Vec::new();
        for entry @ (kind, name) in source_objects.union(&target_objects) {
            let (category, label, detail) = match (
                source_objects.contains(entry),
                target_objects.contains(entry),
            ) {
                (true, true) => {
                    let src = self.object_ddl(&source, kind, name).await?;
                    let tgt = self.object_ddl(&target, kind, name).await?;
                    if normalized_ddl(&src, &source) == normalized_ddl(&tgt, &target) {
                        summary.entry("identical".into()).and_modify(|n| *n += 1);
                        continue;
                    }
                    ("modified", "MODIFIED", "Object definitions differ".into())
                }
                (true, false) => ("source_only", "SOURCE_ONLY", format!("Present in {source}")),
                _ => ("target_only", "TARGET_ONLY", format!("Present in {target}")),
            };
            summary.entry(category.into()).and_modify(|n| *n += 1);
            items.push(SchemaDiffItem {
                object_type: kind.clone(),
                object_name: name.clone(),
                diff_kind: label.into(),
                detail,
                sync_sql: String::new(),
            });
        }
        Ok(SchemaCompareResult {
            source_schema: source,
            target_schema: target,
            summary,
            items,
            sync_script: String::new(),
        })
    }

    pub(super) async fn data_diff(
        &self,
        source_schema: &str,
        source_table: &str,
        target_schema: &str,
        target_table: &str,
    ) -> Result<DataCompareResult> {
        let (source_schema, source_table) = (name(source_schema)?, name(source_table)?);
        let (target_schema, target_table) = (name(target_schema)?, name(target_table)?);
        let source_name = format!(
            "{}.{}",
            sql_identifier(&source_schema),
            sql_identifier(&source_table)
        );
        let target_name = format!(
            "{}.{}",
            sql_identifier(&target_schema),
            sql_identifier(&target_table)
        );
        let source_key = self
            .primary_key_columns(&source_schema, &source_table)
            .await?;
        let target_key = self
            .primary_key_columns(&target_schema, &target_table)
            .await?;
        let keys = if source_key.iter().collect::<BTreeSet<_>>() == target_key.iter().collect() {
            source_key
        } else {
            Vec::new()
        };
        let (src_columns, src_rows) = self
            .complete_query(&format!("SELECT * FROM {source_name}"))
            .await
            .with_context(|| format!("Read {source_name}"))?;
        let (tgt_columns, tgt_rows) = self
            .complete_query(&format!("SELECT * FROM {target_name}"))
            .await
            .with_context(|| format!("Read {target_name}"))?;
        crate::db::compare::rows(
            (&source_name, &src_columns, src_rows),
            (&target_name, &tgt_columns, tgt_rows),
            &keys,
        )
    }

    pub(super) async fn schema_ddl(
        &self,
        schema: &str,
        object_types: &[String],
        object_names: &[String],
    ) -> Result<String> {
        let owner = name(schema)?;
        let requested = object_types
            .iter()
            .map(|kind| ddl_type(kind))
            .collect::<Vec<_>>();
        let mut selected = OBJECT_TYPES
            .iter()
            .copied()
            .filter(|kind| requested.is_empty() || requested.iter().any(|item| item == kind))
            .collect::<Vec<_>>();
        if !requested.is_empty() {
            ensure!(
                selected.len() == requested.iter().collect::<BTreeSet<_>>().len(),
                "One or more requested object types are unavailable for DDL export"
            );
        }
        let catalog = self.metadata_catalog(&owner, &selected).await?;
        let names = object_names
            .iter()
            .map(|value| name(value))
            .collect::<Result<BTreeSet<_>>>()?;
        let mut output = String::new();
        let mut exported = BTreeSet::new();
        for kind in selected.drain(..) {
            for (entry_kind, name) in &catalog {
                if entry_kind != kind || !names.is_empty() && !names.contains(name) {
                    continue;
                }
                append_ddl(
                    &mut output,
                    kind,
                    &self.object_ddl(&owner, kind, name).await?,
                );
                exported.insert(name.clone());
            }
        }
        ensure!(
            names.is_subset(&exported),
            "Requested objects were not found: {}",
            names
                .difference(&exported)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        );
        Ok(output)
    }
}

use crate::db::OracleBackend;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_comparison_replaces_owner_qualifiers_without_changing_literals() {
        assert_eq!(
            normalized_ddl("CREATE TABLE \"A\".\"T\" (X INT)", "A"),
            normalized_ddl("CREATE TABLE \"B\".\"T\" (X INT)", "B")
        );
        assert_ne!(
            normalized_ddl("SELECT '\"A\".\"T\"' FROM DUAL", "A"),
            normalized_ddl("SELECT '\"B\".\"T\"' FROM DUAL", "B")
        );
        let q = r#"SELECT q'[it's "A"."T"]' FROM "A"."T""#;
        assert_eq!(
            normalized_ddl(q, "A"),
            r#"SELECT q'[it's "A"."T"]' FROM "<owner>"."T""#
        );
        assert!(name("\"").is_err());
        assert_eq!(name("\"MixedCase\"").unwrap(), "MixedCase");
    }
}
