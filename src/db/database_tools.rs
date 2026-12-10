mod create;
mod diagnostics;
mod legacy;
mod external;
mod operations;
mod reports;
pub(crate) mod parameters;

use super::OracleBackend;
use crate::models::QueryResult;
use anyhow::{Result, bail, ensure};
use std::collections::BTreeMap;

pub(crate) use external::save_new;
pub(crate) fn definition(id: &str) -> Option<Definition> {
    diagnostics::definition(id).or_else(|| legacy::definition(id)).or_else(|| operations::definition(id))
}

pub(crate) fn is_diagnostic(id: &str) -> bool {
    diagnostics::IDS.contains(&id)
}
#[cfg(test)]
pub(crate) use operations::definitions;
pub(crate) type Values = BTreeMap<String, String>;

#[derive(Clone, Copy, Debug)]
pub(crate) enum FieldKind {
    Text,
    Sql,
    Password,
    Choice(&'static [&'static str]),
}

#[derive(Clone, Debug)]
pub(crate) struct Field {
    pub key: &'static str,
    pub label: &'static str,
    pub default: &'static str,
    pub required: bool,
    pub kind: FieldKind,
}

pub(crate) struct Definition {
    pub id: &'static str,
    pub title: &'static str,
    pub fields: Vec<Field>,
    pub operations: &'static [&'static str],
}

impl Definition {
    pub fn defaults(&self, schema: &str) -> Values {
        self.fields
            .iter()
            .map(|field| {
                (
                    field.key.into(),
                    if field.key == "schema" {
                        schema.into()
                    } else {
                        field.default.into()
                    },
                )
            })
            .collect()
    }

    pub fn build(&self, values: &Values, operation: &str) -> Result<Plan> {
        ensure!(
            self.operations.contains(&operation),
            "Unknown operation {operation}"
        );
        for field in &self.fields {
            let value = values
                .get(field.key)
                .map(String::as_str)
                .unwrap_or("")
                .trim();
            ensure!(
                !field.required || !value.is_empty(),
                "{} is required",
                field.label
            );
            ensure!(
                !value.contains('\0'),
                "{} contains a null character",
                field.label
            );
            if let FieldKind::Choice(choices) = field.kind {
                ensure!(choices.contains(&value), "Invalid {} value", field.label);
            }
        }
        for key in [
            "schema",
            "target_schema",
            "name",
            "target",
            "tablespace",
            "directory",
            "job",
            "interim",
            "key_column",
            "foreign_column",
        ] {
            if let Some(input) = values.get(key)
                && !input.trim().is_empty()
            {
                identifier(input)?;
            }
        }
        if self.id.starts_with("create:") {
            return create::build(&self.id[7..], values).map(Plan::write);
        }
        if is_diagnostic(self.id) {return diagnostics::build(self.id, values, operation);}
        if legacy::definition(self.id).is_some() {return legacy::build(self.id, values);}
        operations::build(self.id, values, operation)
    }
}

#[derive(Debug)]
pub(crate) enum Plan {
    Sql {
        statements: Vec<String>,
        write: bool,
        pack: Option<&'static str>,
    },
    Compare {
        source: String,
        target: String,
        tables: Vec<String>,
        data: bool,
        object: Option<(String, String)>,
    },
    CompareDatabases(Vec<String>),
    CompareSchemas {source: String, target: String},
    CompareTable {source: String, table: String, target: String, target_table: String},
    Document(String),
    Metrics {
        schema: String,
        name: String,
    },
    Advisor {
        setup: String,
        report: String,
        cleanup: String,
        pack: Option<&'static str>,
    },
    Tune(String),
    ExportDdl {
        schema: String,
        types: Vec<String>,
        names: Vec<String>,
        database: bool,
    },
    Dataset {
        query: String,
        format: String,
    },
    Html {
        schema: Option<String>,
    },
    External {
        executable: String,
        arguments: Vec<String>,
        write: bool,
    },
    Spotlight(String),
    TraceFile {
        path: String,
        content: Option<String>,
    },
}

impl Plan {
    fn write(sql: String) -> Self {
        Self::Sql {
            statements: vec![sql],
            write: true,
            pack: None,
        }
    }
    fn read(sql: String) -> Self {
        Self::Sql {
            statements: vec![sql],
            write: false,
            pack: None,
        }
    }
    pub fn mutates(&self) -> bool {
        matches!(
            self,
            Self::Sql { write: true, .. }
                | Self::Tune(_)
                | Self::Advisor { .. }
                | Self::External { write: true, .. }
        )
    }
    pub fn preview(&self) -> String {
        match self {
            Self::Sql { statements, .. } => statements.join("\n\n"),
            Self::Advisor {
                setup,
                report,
                cleanup,
                ..
            } => format!("{setup}\n\n{report}\n\n{cleanup}"),
            Self::External {
                executable,
                arguments,
                ..
            } => format!("{}\n{}", executable, arguments.join("\n")),
            _ => format!("{self:?}"),
        }
    }
}

#[derive(Default)]
pub(crate) struct Output {
    pub grids: Vec<(String, QueryResult)>,
    pub text: String,
    pub document: Option<String>,
}

tokio::task_local! {
    static CANCEL: tokio::sync::watch::Receiver<bool>;
}

pub(crate) async fn with_cancel<F>(
    cancel: tokio::sync::watch::Receiver<bool>,
    operation: F,
) -> Result<Output>
where
    F: std::future::Future<Output = Result<Output>>,
{
    CANCEL.scope(cancel, operation).await
}

pub(crate) async fn query(backend: &dyn OracleBackend, sql: &str) -> Result<QueryResult> {
    let mut columns = Vec::new();
    let mut rows = Vec::new();
    let (_sender, fallback) = tokio::sync::watch::channel(false);
    let cancel = CANCEL.try_with(Clone::clone).unwrap_or(fallback);
    ensure!(
        !*cancel.borrow(),
        "Operation cancelled. Earlier steps may have completed."
    );
    let settings = super::editor::Settings {
        dbms_output: crate::sql_engine::is_plsql_unit(sql),
        ..Default::default()
    };
    let result = backend
        .execute_editor(sql, &settings, cancel, &mut |page| {
            if !page.columns.is_empty() {
                columns = page.columns;
            }
            rows.extend(page.rows);
        })
        .await?;
    ensure!(
        !result.cancelled,
        "Operation cancelled. Earlier steps may have completed."
    );
    Ok(QueryResult {
        columns,
        rows,
        rows_affected: result.rows_affected,
        elapsed_ms: result.elapsed_ms,
        statement_type: "SQL".into(),
        message: result.message,
        dbms_output: result.dbms_output,
        auto_trace: result.trace,
        warnings: vec![],
        editable_table: None,
    })
}

pub(crate) async fn run(
    backend: &dyn OracleBackend,
    plan: Plan,
    read_only: bool,
) -> Result<Output> {
    ensure!(
        !read_only || !plan.mutates(),
        "This operation requires a writable connection"
    );
    let mut output = Output::default();
    match plan {
        Plan::Sql {
            statements, pack, ..
        } => {
            if let Some(pack) = pack {
                check_pack(backend, pack).await?;
            }
            for (index, sql) in statements.iter().enumerate() {
                let result = query(backend, sql).await.map_err(|error| {
                    anyhow::anyhow!(
                        "Step {} failed. Earlier steps may have completed. {}",
                        index + 1,
                        super::editor::execution_error(&error)
                    )
                })?;
                output
                    .text
                    .push_str(&format!("Step {} · {}\n", index + 1, result.message));
                for line in &result.dbms_output {
                    output.text.push_str(line);
                    output.text.push('\n');
                }
                if !result.columns.is_empty() {
                    output.grids.push((format!("Result {}", index + 1), result));
                }
            }
        }
        Plan::Advisor {
            setup,
            report,
            cleanup,
            pack,
        } => {
            if let Some(pack) = pack {
                check_pack(backend, pack).await?;
            }
            let result = async {
                query(backend, &setup).await?;
                query(backend, &report).await
            }
            .await;
            let cleanup_result = query(backend, &cleanup).await;
            match (result, cleanup_result) {
                (Ok(report), Ok(_)) => output.grids.push(("Advisor report".into(), report)),
                (Err(error), _) => return Err(error),
                (_, Err(error)) => {
                    return Err(anyhow::anyhow!(
                        "Advisor report generated but task cleanup failed. {error}"
                    ));
                }
            }
        }
        Plan::Tune(sql_id) => output.text = backend.tune_sql(&sql_id).await?,
        Plan::ExportDdl {
            schema,
            types,
            names,
            database,
        } => {
            if database {
                for owner in backend.list_schemas(true).await? {
                    output
                        .text
                        .push_str(&backend.export_ddl(&owner, &types, &names).await?);
                    output.text.push('\n');
                }
            } else {
                output.text = backend.export_ddl(&schema, &types, &names).await?;
            }
            output.document = Some(output.text.clone());
        }
        Plan::Compare {
            source,
            target,
            tables,
            data,
            object,
        } => {
            reports::compare(
                backend,
                &source,
                &target,
                &tables,
                data,
                object,
                &mut output,
            )
            .await?;
        }
        Plan::Document(text) => {output.text = text.clone();output.document = Some(text);}
        Plan::CompareSchemas {source, target} => {
            let comparison = backend.compare_schemas(&source, &target).await?;
            output.text = format!("{} objects compared", comparison.items.len());
            let rows = comparison.items.into_iter().map(|item| vec![serde_json::json!(item.object_type), serde_json::json!(item.object_name), serde_json::json!(item.diff_kind), serde_json::json!(item.detail)]).collect();
            output.grids.push(("Schema differences".into(), reports::grid(&["Type".into(),"Object".into(),"Comparison".into(),"Detail".into()], rows)));
            output.document = Some(comparison.sync_script);
        }
        Plan::CompareTable {source, table, target, target_table} => {
            let comparison = backend.compare_data(&source, &table, &target, &target_table).await?;
            output.text = format!("Source {} · Target {} · Matching {}", comparison.source_count, comparison.target_count, comparison.matches_count);
            for (caption, data) in [("Source only", comparison.source_only), ("Target only", comparison.target_only)] {
                if let Some(first) = data.first().and_then(serde_json::Value::as_object) {
                    let columns = first.keys().cloned().collect::<Vec<_>>();
                    let rows = data.iter().map(|row|columns.iter().map(|column|row[column].clone()).collect()).collect();
                    output.grids.push((caption.into(), reports::grid(&columns, rows)));
                }
            }
            let mut rows = Vec::new();
            for (index, difference) in comparison.differences.iter().enumerate() {
                if let Some(source) = difference["source"].as_object() {
                    for (column, value) in source {
                        if value != &difference["target"][column] {
                            rows.push(vec![serde_json::json!(index+1),serde_json::json!(column),value.clone(),difference["target"][column].clone()]);
                        }
                    }
                }
            }
            if !rows.is_empty() {output.grids.push(("Changed rows".into(),reports::grid(&["Row".into(),"Column".into(),"Source".into(),"Target".into()],rows)));}
            output.document = Some(comparison.sync_script);
        }
        Plan::CompareDatabases(_) => bail!("Database comparison requires two connection handles"),
        Plan::Metrics { schema, name } => {
            let source = query(
                backend,
                &format!(
                    "SELECT text FROM all_source WHERE owner={} AND name={} ORDER BY type,line",
                    literal(&schema),
                    literal(&name)
                ),
            )
            .await?;
            ensure!(!source.rows.is_empty(), "Source object not found");
            let text = source
                .rows
                .iter()
                .filter_map(|row| row.first().and_then(serde_json::Value::as_str))
                .collect::<String>();
            let analysis = crate::sql_engine::analyze_code(&text);
            output.document = Some(text);
            let columns = [
                "Time",
                "Schema",
                "Object",
                "Lines",
                "Statements",
                "Complexity",
                "Halstead volume",
                "Maintainability",
            ];
            let rows = vec![vec![
                serde_json::json!(chrono::Utc::now().to_rfc3339()),
                serde_json::json!(schema),
                serde_json::json!(name),
                serde_json::json!(analysis.lines_of_code),
                serde_json::json!(analysis.statements_count),
                serde_json::json!(analysis.cyclomatic_complexity),
                serde_json::json!(analysis.halstead_volume),
                serde_json::json!(analysis.maintainability_index),
            ]];
            output.grids.push((
                "Code metrics".into(),
                QueryResult {
                    columns: columns
                        .iter()
                        .map(|name| crate::models::ColumnMeta {
                            name: (*name).into(),
                            data_type: "VARCHAR2".into(),
                            nullable: false,
                        })
                        .collect(),
                    rows,
                    rows_affected: 1,
                    elapsed_ms: 0,
                    statement_type: "REPORT".into(),
                    message: "Code analysis complete".into(),
                    dbms_output: vec![],
                    auto_trace: vec![],
                    warnings: vec![],
                    editable_table: None,
                },
            ));
        }
        Plan::Dataset { query: sql, format } => {
            let result = query(backend, &sql).await?;
            output.document = Some(reports::dataset(&result, &format)?);
            output.grids.push(("Data".into(), result));
        }
        Plan::Html { schema } => {
            let document = reports::html(backend, schema.as_deref()).await?;
            output.text = "Documentation generated. Save the HTML report to a file.".into();
            output.document = Some(document);
        }
        Plan::External {
            executable,
            arguments,
            ..
        } => {
            let cancel = CANCEL.try_with(Clone::clone).ok();
            output.text = tokio::task::spawn_blocking(move || {
                external::run_cancellable(&executable, &arguments, cancel)
            })
            .await??;
        }
        Plan::Spotlight(url) => {
            ensure!(
                url.starts_with("https://") && !url.contains(['\r', '\n']),
                "Enter a valid HTTPS Spotlight URL"
            );
            output.text = url;
        }
        Plan::TraceFile { path, content } => {
            output.text = tokio::task::spawn_blocking(move || -> Result<String> {
                match content {
                    Some(content) => {
                        external::save_new(&path, content.as_bytes())?;
                        Ok(format!("Saved {path}"))
                    }
                    None => Ok(std::fs::read_to_string(path)?),
                }
            })
            .await??;
        }
    }
    Ok(output)
}

pub(crate) fn value<'a>(values: &'a Values, key: &str) -> &'a str {
    values.get(key).map(String::as_str).unwrap_or("").trim()
}
pub(crate) fn literal(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}
pub(crate) fn identifier(text: &str) -> Result<String> {
    ensure!(
        !text.trim().is_empty() && text.chars().count() <= 128,
        "Enter an identifier of 1–128 characters"
    );
    ensure!(
        !text.chars().any(char::is_control),
        "Identifier contains control characters"
    );
    if text.starts_with('"') && text.ends_with('"') && text.len() >= 3 {
        return Ok(super::sql_identifier(
            &text[1..text.len() - 1].replace("\"\"", "\""),
        ));
    }
    ensure!(
        text.chars().next().is_some_and(|ch| ch.is_alphabetic())
            && text
                .chars()
                .all(|ch| ch.is_alphanumeric() || matches!(ch, '_' | '$' | '#')),
        "Invalid identifier {text}"
    );
    Ok(super::sql_identifier(&text.to_uppercase()))
}
pub(crate) fn qualified(values: &Values) -> Result<String> {
    Ok(format!(
        "{}.{}",
        identifier(value(values, "schema"))?,
        identifier(value(values, "name"))?
    ))
}
pub(crate) fn number(values: &Values, key: &str, min: u64, max: u64) -> Result<u64> {
    let result = value(values, key).parse::<u64>()?;
    ensure!(
        (min..=max).contains(&result),
        "{key} must be between {min} and {max}"
    );
    Ok(result)
}
pub(crate) fn names(text: &str) -> Result<Vec<String>> {
    let mut result = Vec::new();
    let mut quoted = false;
    let mut start = 0;
    for (index, ch) in text.char_indices() {
        if ch == '"' {
            quoted = !quoted;
        } else if ch == ',' && !quoted {
            append_name(&mut result, &text[start..index])?;
            start = index + 1;
        }
    }
    ensure!(!quoted, "Unclosed quoted identifier");
    append_name(&mut result, &text[start..])?;
    Ok(result)
}

fn append_name(result: &mut Vec<String>, text: &str) -> Result<()> {
    let text = text.trim();
    if !text.is_empty() {
        identifier(text)?;
        result.push(if text.starts_with('"') {
            text.into()
        } else {
            text.to_uppercase()
        });
    }
    Ok(())
}

async fn check_pack(backend: &dyn OracleBackend, pack: &str) -> Result<()> {
    let result = query(
        backend,
        "SELECT value FROM v$parameter WHERE name='control_management_pack_access'",
    )
    .await?;
    let enabled = result
        .rows
        .first()
        .and_then(|row| row.first())
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    ensure!(
        enabled.contains(pack),
        "Oracle Management Pack access {pack} is required (current {enabled})"
    );
    Ok(())
}

pub(crate) async fn compare_databases(
    source: &dyn OracleBackend,
    target: &dyn OracleBackend,
    kinds: &[String],
) -> Result<Output> {
    let mut output = Output::default();
    let mut rows = Vec::new();
    let mut script = String::new();
    for kind in kinds {
        let sql = match kind.as_str() {
            "TABLESPACE" => "SELECT tablespace_name FROM dba_tablespaces",
            "USER" => "SELECT username FROM dba_users WHERE oracle_maintained='N'",
            "ROLE" => "SELECT role FROM dba_roles WHERE oracle_maintained='N'",
            "PROFILE" => "SELECT DISTINCT profile FROM dba_profiles",
            "DIRECTORY" => "SELECT directory_name FROM dba_directories",
            _ => bail!("Unsupported database object type {kind}"),
        };
        let read_names = |result: QueryResult| {
            result
                .rows
                .into_iter()
                .filter_map(|row| row.first()?.as_str().map(str::to_owned))
                .collect::<std::collections::BTreeSet<_>>()
        };
        let left = read_names(query(source, sql).await?);
        let right = read_names(query(target, sql).await?);
        for name in left.union(&right) {
            let get = || {
                format!(
                    "SELECT DBMS_METADATA.GET_DDL({}, {}) AS ddl FROM dual",
                    literal(kind),
                    literal(name)
                )
            };
            let mut source_ddl = String::new();
            let status = if !left.contains(name) {
                "TARGET ONLY"
            } else if !right.contains(name) {
                let data = query(source, &get()).await?;
                source_ddl = data
                    .rows
                    .first()
                    .and_then(|row| row.first())
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("")
                    .into();
                "SOURCE ONLY"
            } else {
                let a = query(source, &get()).await?;
                let b = query(target, &get()).await?;
                source_ddl = a
                    .rows
                    .first()
                    .and_then(|row| row.first())
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("")
                    .into();
                let target_ddl = b
                    .rows
                    .first()
                    .and_then(|row| row.first())
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("");
                if source_ddl.trim() == target_ddl.trim() {
                    "MATCH"
                } else {
                    "CHANGED"
                }
            };
            rows.push(vec![
                serde_json::json!(kind),
                serde_json::json!(name),
                serde_json::json!(status),
            ]);
            if status == "SOURCE ONLY" {
                script.push_str(source_ddl.trim_end_matches(';'));
                script.push_str(";\n\n");
            }
        }
    }
    output.grids.push((
        "Database object differences".into(),
        QueryResult {
            columns: ["Type", "Object", "Comparison"]
                .iter()
                .map(|name| crate::models::ColumnMeta {
                    name: (*name).into(),
                    data_type: "VARCHAR2".into(),
                    nullable: false,
                })
                .collect(),
            rows_affected: rows.len() as u64,
            rows,
            elapsed_ms: 0,
            statement_type: "COMPARE".into(),
            message: "Database comparison complete".into(),
            dbms_output: vec![],
            auto_trace: vec![],
            warnings: vec![],
            editable_table: None,
        },
    ));
    if !script.is_empty() {
        output.document = Some(script);
    }
    Ok(output)
}

#[cfg(test)]
mod tests;

pub(crate) fn catalog_name(text: &str) -> String {
    let text = text.trim();
    if text.starts_with('"') && text.ends_with('"') && text.len() >= 2 {
        text[1..text.len() - 1].replace("\"\"", "\"")
    } else {
        text.to_uppercase()
    }
}
