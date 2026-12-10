use crate::models::{AutoTraceStat, ColumnMeta};
use serde_json::Value;
use tokio::sync::watch;

pub type Rows = Vec<Vec<Value>>;

#[derive(Clone, Default)]
pub struct Settings {
    pub bindings: Vec<oracle_rs::Value>,
    pub substitutions: std::collections::BTreeMap<String, String>,
    pub dbms_output: bool,
    pub auto_trace: bool,
    pub auto_commit: bool,
    pub worker_schema: Option<String>,
    pub script_path: Option<std::path::PathBuf>,
}

pub struct Page {
    pub columns: Vec<ColumnMeta>,
    pub rows: Rows,
    pub first_ms: u64,
    pub more: bool,
}

#[derive(Default)]
pub struct Outcome {
    pub rows_affected: u64,
    pub elapsed_ms: u64,
    pub message: String,
    pub dbms_output: Vec<String>,
    pub trace: Vec<AutoTraceStat>,
    pub cancelled: bool,
}

impl Outcome {
    pub fn cancelled() -> Self {
        Self {
            message: "Query cancelled".into(),
            cancelled: true,
            ..Self::default()
        }
    }
}

pub type Cancel = watch::Receiver<bool>;
pub type Emit<'a> = &'a mut (dyn FnMut(Page) + Send);

pub(super) fn verifiable_sql(input: &str) -> anyhow::Result<String> {
    let statements = crate::sql_engine::split_statements(input);
    anyhow::ensure!(statements.len() == 1, "Verify one SQL statement at a time");
    let sql = statements[0].trim().trim_end_matches(';');
    let first = crate::sql_engine::strip_leading_comments(sql).split_whitespace()
        .next().unwrap_or_default().to_ascii_uppercase();
    // DBMS_SQL.PARSE executes DDL. Send only statements whose effects require EXECUTE.
    anyhow::ensure!(matches!(first.as_str(), "SELECT" | "WITH" | "INSERT" | "UPDATE" | "DELETE" | "MERGE"),
        "Verify supports SELECT and DML statements. DDL and PL/SQL require the normal Editor workflow.");
    anyhow::ensure!(sql.len() <= 32767, "Oracle verification accepts a statement up to 32767 bytes");
    Ok(sql.into())
}

#[cfg(test)]
mod verification_tests {
    use super::*;
    #[test]
    fn verifies_only_a_single_parse_safe_statement() {
        assert!(verifiable_sql("-- comment\nUPDATE t SET value = 'a;b'").is_ok());
        assert!(verifiable_sql("SELECT 1 FROM dual; DELETE FROM t").is_err());
        assert!(verifiable_sql("CREATE TABLE t (id INTEGER)").is_err());
    }
}

mod script;

pub use script::{run_script, substitution_names};

#[derive(Clone)]
pub(crate) struct RoutineParameter {
    pub signature: String,
    pub position: usize,
    pub name: String,
    pub data_type: String,
    pub mode: String,
    pub optional: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Scope {
    Any,
    Objects,
    Local { names: Vec<String> },
    Projected { names: Vec<String>, tables: Vec<(String, String)> },
    Qualified { name: String, owner: Option<String> },
    Columns { owner: String, table: String },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SuggestionKind {
    Column,
    Table,
    View,
    Schema,
    Package,
    Keyword,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    pub name: String,
    pub kind: SuggestionKind,
    pub detail: String,
}

impl SuggestionKind {
    pub fn from_catalog(kind: &str) -> Self {
        match kind {
            "TABLE" => Self::Table,
            "VIEW" | "MATERIALIZED VIEW" => Self::View,
            "PACKAGE" | "PROCEDURE" | "FUNCTION" => Self::Package,
            "USER" => Self::Schema,
            "COLUMN" => Self::Column,
            _ => Self::Other,
        }
    }
}
