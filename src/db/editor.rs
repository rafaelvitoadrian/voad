use crate::models::{AutoTraceStat, ColumnMeta};
use serde_json::Value;
use tokio::sync::watch;

pub type Rows = Vec<Vec<Value>>;

/// A locking read has to use the transaction of the original worksheet.
pub(crate) fn independent_read(sql:&str) -> bool {
    let mut tokens=crate::sql_engine::code_tokens(sql)
        .map(|token|token.as_str())
        .filter(|token| !token.starts_with("--") && !token.starts_with("/*"));
    if !tokens.next().is_some_and(|first| first.eq_ignore_ascii_case("SELECT") || first.eq_ignore_ascii_case("WITH")) {
        return false;
    }
    let mut after_for=false;
    for token in tokens {
        if after_for && token.eq_ignore_ascii_case("UPDATE") { return false; }
        after_for=token.eq_ignore_ascii_case("FOR");
    }
    true
}

#[test]
fn threaded_read_uses_sql_tokens() {
    assert!(independent_read("/* h */ select 'FOR UPDATE' from dual"));
    assert!(independent_read("with x as (select 1 from dual) select * from x"));
    assert!(!independent_read("select * from t for /* comment */\n update nowait"));
    assert!(!independent_read("select * from t for -- lock\nupdate"));
    assert!(!independent_read("begin null; end;"));
}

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

/// Only the original execution has offsets relative to the worksheet SQL.
/// Fetch, trace and session setup may refer to other statements.
#[derive(Debug)]
pub(crate) struct Execution(pub &'static str);

impl std::fmt::Display for Execution {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

pub(crate) fn statement_offset(error: &anyhow::Error) -> Option<usize> {
    error.downcast_ref::<Execution>()?;
    match error.downcast_ref::<oracle_rs::Error>()? {
        oracle_rs::Error::OracleError { offset, .. } => *offset,
        _ => None,
    }
}

pub(crate) fn execution_error(error: &anyhow::Error) -> String {
    let Some(oracle_rs::Error::OracleError { code, message, .. }) = error.downcast_ref() else {
        return format!("{error:#}");
    };
    let id = format!("ORA-{code:05}");
    let readable: String = message
        .chars()
        .filter(|ch| *ch != '\u{fffd}' && (!ch.is_control() || matches!(ch, '\t' | '\n')))
        .collect();
    let readable = readable.trim();
    let detail = readable.strip_prefix(&id).unwrap_or(readable).trim_start_matches(':').trim();
    let description = if *code == 3137 {
        let explanation = format!("{id}: Oracle rejected a malformed TTC protocol packet.");
        if detail.chars().any(char::is_alphanumeric) {
            format!("{explanation} Oracle detail: {detail}")
        } else {
            explanation
        }
    } else if detail.is_empty() {
        format!("{id}: Oracle returned no readable error detail.")
    } else {
        format!("{id}: {detail}")
    };
    let mut context = error.chain()
        .take_while(|cause| cause.downcast_ref::<oracle_rs::Error>().is_none())
        .map(ToString::to_string)
        .collect::<Vec<_>>();
    context.push(description);
    context.join(" · ")
}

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
    fn execution_error_keeps_oracle_codes_and_explains_missing_detail() {
        let oracle = |code, detail| anyhow::Error::from(oracle_rs::Error::oracle(code, detail));
        let rejected = execution_error(&oracle(3137, "\u{1}\u{fffd}\0"));
        assert_eq!(rejected, "ORA-03137: Oracle rejected a malformed TTC protocol packet.");
        let detail = "ORA-03137: malformed TTC packet from client rejected: [123]";
        assert!(execution_error(&oracle(3137, detail)).ends_with("rejected: [123]"));
        assert!(execution_error(&oracle(3137, "\0").context("Fetch next page"))
            .starts_with("Fetch next page · ORA-03137"));
        assert_eq!(
            execution_error(&oracle(933, "ORA-00933: SQL command not properly ended")),
            "ORA-00933: SQL command not properly ended"
        );
        assert_eq!(
            execution_error(&oracle(904, "\u{1}")),
            "ORA-00904: Oracle returned no readable error detail."
        );
        assert_eq!(execution_error(&anyhow::anyhow!("Sandbox unavailable")), "Sandbox unavailable");
    }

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
