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

mod script;

pub use script::{run_script, substitution_names};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    Any,
    Objects,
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
