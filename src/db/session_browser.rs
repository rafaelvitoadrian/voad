//! Shared Session Browser identities, filters and wait aggregation.
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct SessionKey {
    pub instance: i64,
    pub sid: i64,
    pub serial: i64,
    pub container: i64,
}

pub const CANCEL_UNAVAILABLE: &str =
    "Cancel SQL for another session is unavailable on Oracle 11g. No session was terminated.";

pub const LINK_COLUMNS: &[&str] = &[
    "WAITER_INST",
    "WAITER_SID",
    "WAITER_SERIAL",
    "WAITER_CON",
    "BLOCKER_INST",
    "BLOCKER_SID",
    "BLOCKER_SERIAL",
    "BLOCKER_CON",
    "OWNER",
    "OBJECT_NAME",
    "LOCK_TYPE",
];

pub fn link_key(cols: &[String], row: &[Value], prefix: &str) -> Option<SessionKey> {
    let get = |suffix| cell(cols, row, &format!("{prefix}_{suffix}")).and_then(Value::as_i64);
    Some(SessionKey {
        instance: get("INST")?,
        sid: get("SID")?,
        serial: get("SERIAL")?,
        container: get("CON")?,
    })
}

pub type Rows = Vec<Vec<Value>>;

pub fn cell<'a>(columns: &[String], row: &'a [Value], name: &str) -> Option<&'a Value> {
    row.get(
        columns
            .iter()
            .position(|column| column.eq_ignore_ascii_case(name))?,
    )
}

impl SessionKey {
    pub fn read(columns: &[String], row: &[Value]) -> Option<Self> {
        let integer = |name| cell(columns, row, name).and_then(Value::as_i64);
        Some(Self {
            sid: integer("SID")?,
            serial: integer("SERIAL#").or_else(|| integer("SERIAL"))?,
            instance: integer("INST_ID").unwrap_or(0),
            container: integer("CON_ID").unwrap_or(0),
        })
    }
}

impl std::fmt::Display for SessionKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{},{} @{} / C{}",
            self.sid, self.serial, self.instance, self.container
        )
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Preset {
    #[default]
    All,
    Voad,
    SameUser,
    WaitForLock,
    LastCall,
    DuplicateUsers,
    DuplicatePrograms,
    HighIo,
    AboveAverageIo,
    Active,
    Inactive,
    Dedicated,
    Shared,
}
impl Preset {
    pub const ALL: [Self; 13] = [
        Self::All,
        Self::Voad,
        Self::SameUser,
        Self::WaitForLock,
        Self::LastCall,
        Self::DuplicateUsers,
        Self::DuplicatePrograms,
        Self::HighIo,
        Self::AboveAverageIo,
        Self::Active,
        Self::Inactive,
        Self::Dedicated,
        Self::Shared,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "<none>",
            Self::Voad => "VOAD",
            Self::SameUser => "SAME USER",
            Self::WaitForLock => "WAIT FOR LOCK",
            Self::LastCall => "LAST CALL > 10 MIN",
            Self::DuplicateUsers => "DUPLICATE USERNAMES",
            Self::DuplicatePrograms => "DUPLICATE PROGRAMS",
            Self::HighIo => "HIGH IO VS VALUES",
            Self::AboveAverageIo => "HIGH IO VS AVERAGES",
            Self::Active => "STATUS - ACTIVE",
            Self::Inactive => "STATUS - INACTIVE",
            Self::Dedicated => "SERVER - DEDICATED",
            Self::Shared => "SERVER - SHARED",
        }
    }
    pub fn needs_io(self) -> bool {
        matches!(self, Self::HighIo | Self::AboveAverageIo)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SnapshotRequest {
    pub rac: bool,
    pub top: String,
    pub preset: Preset,
    pub quick: String,
    pub quick_field: String,
    pub exclude_background: bool,
    pub exclude_workers: bool,
    pub exclude_voad_background: bool,
    pub custom: Option<SavedFilter>,
    pub navigation_target: Option<SessionKey>,
}

pub const FILTER_FIELDS: &[(&str, &str)] = &[
    ("", "Any column"),
    ("USERNAME", "Oracle User"),
    ("OSUSER", "OS User"),
    ("PROGRAM", "Program"),
    ("STATUS", "Status"),
    ("MACHINE", "Machine"),
    ("TERMINAL", "Terminal"),
    ("SID", "Session ID"),
    ("CON_ID", "Container ID"),
    ("INST_ID", "Instance ID"),
    ("MODULE", "Module"),
    ("SCHEMANAME", "Schema"),
    ("SERVER", "Server"),
    ("LAST_CALL_ET", "Last Call (seconds)"),
    ("PHYSICAL_READS", "Physical Reads"),
    ("BLOCK_CHANGES", "Block Changes"),
    ("SPID", "Oracle Process PID"),
    ("PGA_USED_MEM", "PGA Used Memory"),
];
pub const GROUP_FIELDS: &[(&str, &str)] = &[
    ("", "<none>"),
    ("PROGRAM", "Program"),
    ("PROGRAM_NAME", "Program (no path)"),
    ("USERNAME", "User"),
    ("OSUSER", "OS User"),
    ("MACHINE", "Machine"),
    ("MODULE", "Module"),
    ("CLIENT_IDENTIFIER", "Client Identifier"),
    ("CON_ID", "Container ID"),
    ("INST_ID", "Instance ID"),
    ("RESOURCE_CONSUMER_GROUP", "Resource Consumer Group"),
    ("STATE", "State"),
    ("STATUS", "Status"),
    ("SERVER", "Server"),
    ("TYPE", "Type"),
];

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, Eq, PartialEq)]
pub enum Operator {
    #[default]
    Contains,
    Equals,
    NotEqual,
    Greater,
    Less,
    IsNull,
    IsNotNull,
}
impl Operator {
    pub const ALL: [Self; 7] = [
        Self::Contains,
        Self::Equals,
        Self::NotEqual,
        Self::Greater,
        Self::Less,
        Self::IsNull,
        Self::IsNotNull,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Contains => "contains",
            Self::Equals => "=",
            Self::NotEqual => "<>",
            Self::Greater => ">",
            Self::Less => "<",
            Self::IsNull => "IS NULL",
            Self::IsNotNull => "IS NOT NULL",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Condition {
    pub field: String,
    pub operator: Operator,
    pub value: String,
}
impl Default for Condition {
    fn default() -> Self {
        Self {
            field: "USERNAME".into(),
            operator: Operator::Contains,
            value: String::new(),
        }
    }
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct SavedFilter {
    pub name: String,
    pub any: bool,
    pub conditions: Vec<Condition>,
}
impl Default for SavedFilter {
    fn default() -> Self {
        Self {
            name: String::new(),
            any: false,
            conditions: vec![Condition::default()],
        }
    }
}

pub fn text(value: &Value) -> String {
    match value {
        Value::String(value) => value.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

pub fn table(columns: &[&str], rows: Rows) -> Value {
    json!({"columns": columns, "rows": rows})
}

pub fn read_table(value: &Value) -> Option<(Vec<String>, Rows)> {
    let columns = value
        .get("columns")?
        .as_array()?
        .iter()
        .map(|column| {
            column
                .as_str()
                .or_else(|| column.get("name")?.as_str())
                .map(str::to_owned)
        })
        .collect::<Option<_>>()?;
    let rows = value
        .get("rows")?
        .as_array()?
        .iter()
        .map(|row| row.as_array().cloned())
        .collect::<Option<_>>()?;
    Some((columns, rows))
}

pub fn validate_condition(condition: &Condition) -> Result<()> {
    if !FILTER_FIELDS
        .iter()
        .any(|(field, _)| !field.is_empty() && *field == condition.field)
    {
        bail!("Unknown filter column");
    }
    if matches!(condition.operator, Operator::Greater | Operator::Less) {
        let number = condition
            .value
            .trim()
            .parse::<f64>()
            .context("Enter a numeric filter value")?;
        if !number.is_finite() {
            bail!("Enter a finite filter value");
        }
    }
    Ok(())
}

pub fn filter_expression(condition: &Condition) -> Result<String> {
    validate_condition(condition)?;
    let field = format!("q.{}", condition.field);
    let literal = super::sql_literal(&json!(condition.value.trim()));
    Ok(match condition.operator {
        Operator::Contains => format!("INSTR(UPPER(TO_CHAR({field})), UPPER({literal})) > 0"),
        Operator::Equals | Operator::NotEqual => format!(
            "UPPER(TO_CHAR({field})) {} UPPER({literal})",
            condition.operator.label()
        ),
        Operator::Greater | Operator::Less => {
            let value = condition.value.trim().parse::<f64>()?;
            format!(
                "TO_NUMBER({field} DEFAULT NULL ON CONVERSION ERROR) {} {value:e}",
                condition.operator.label()
            )
        }
        Operator::IsNull | Operator::IsNotNull => format!("{field} {}", condition.operator.label()),
    })
}

fn match_condition(condition: &Condition, value: Option<&Value>) -> bool {
    let Some(value) = value.filter(|v| !v.is_null()) else {
        return condition.operator == Operator::IsNull;
    };
    let left = text(value);
    let right = condition.value.trim();
    match condition.operator {
        Operator::Contains => left.to_lowercase().contains(&right.to_lowercase()),
        Operator::Equals => left.eq_ignore_ascii_case(right),
        Operator::NotEqual => !left.eq_ignore_ascii_case(right),
        Operator::Greater | Operator::Less => left
            .parse::<f64>()
            .ok()
            .zip(right.parse::<f64>().ok())
            .is_some_and(|(left, right)| {
                if condition.operator == Operator::Greater {
                    left > right
                } else {
                    left < right
                }
            }),
        Operator::IsNull => false,
        Operator::IsNotNull => true,
    }
}

/// Match the structured filters in the sandbox using the same columns as the Oracle grid.
pub fn filter_rows(
    columns: &[String],
    rows: &[Vec<Value>],
    request: &SnapshotRequest,
    user: &str,
) -> Result<Rows> {
    if let Some(filter) = &request.custom {
        for condition in &filter.conditions {
            validate_condition(condition)?;
        }
    }
    let average = |name| {
        let values: Vec<_> = rows
            .iter()
            .filter_map(|row| cell(columns, row, name)?.as_f64())
            .filter(|value| *value > 0.0)
            .collect();
        values.iter().sum::<f64>() / values.len().max(1) as f64
    };
    let reads_avg = average("PHYSICAL_READS");
    let changes_avg = average("BLOCK_CHANGES");
    let needle = request.quick.trim().to_lowercase();
    Ok(rows
        .iter()
        .filter(|&row| {
            if request.navigation_target.is_some()
                && SessionKey::read(columns, row) == request.navigation_target
            {
                return true;
            }
            let field = |name| cell(columns, row, name);
            let name = |column| field(column).map(text).unwrap_or_default();
            let numeric = |name| field(name).and_then(Value::as_f64).unwrap_or(0.0);
            let owner = name("USERNAME");
            let program = name("PROGRAM");
            let background = name("TYPE") == "BACKGROUND";
            if request.exclude_background
                && (background || owner.is_empty() || name("OSUSER").eq_ignore_ascii_case("SYSTEM"))
                || request.exclude_workers && field("QC_SID").is_some_and(|v| !v.is_null())
                || request.exclude_voad_background
                    && background
                    && program.to_lowercase().contains("voad")
            {
                return false;
            }
            let duplicate = |include_program: bool| {
                !owner.is_empty()
                    && rows.iter().any(|other| {
                        cell(columns, other, "SID") != field("SID")
                            && cell(columns, other, "USERNAME") == field("USERNAME")
                            && (!include_program
                                || cell(columns, other, "PROGRAM") == field("PROGRAM"))
                    })
            };
            let preset = match request.preset {
                Preset::All => true,
                Preset::Voad => [program.to_lowercase(), name("MODULE").to_lowercase()]
                    .iter()
                    .any(|v| v.contains("voad")),
                Preset::SameUser => owner.eq_ignore_ascii_case(user),
                Preset::WaitForLock => ["LOCKWAIT", "BLOCKING_SESSION"]
                    .iter()
                    .any(|key| field(key).is_some_and(|v| !v.is_null())),
                Preset::LastCall => numeric("LAST_CALL_ET") > 600.0,
                Preset::DuplicateUsers => duplicate(false),
                Preset::DuplicatePrograms => duplicate(true),
                Preset::HighIo => {
                    numeric("PHYSICAL_READS") >= 500.0 || numeric("BLOCK_CHANGES") >= 100.0
                }
                Preset::AboveAverageIo => {
                    numeric("PHYSICAL_READS") > 0.0 && numeric("PHYSICAL_READS") >= reads_avg
                        || numeric("BLOCK_CHANGES") > 0.0 && numeric("BLOCK_CHANGES") >= changes_avg
                }
                Preset::Active => name("STATUS") == "ACTIVE",
                Preset::Inactive => name("STATUS") == "INACTIVE",
                Preset::Dedicated => name("SERVER") == "DEDICATED",
                Preset::Shared => name("SERVER") == "SHARED",
            };
            let quick = needle.is_empty()
                || if request.quick_field.is_empty() {
                    row.iter()
                        .any(|value| text(value).to_lowercase().contains(&needle))
                } else {
                    name(&request.quick_field).to_lowercase().contains(&needle)
                };
            let custom = request.custom.as_ref().is_none_or(|f| {
                let mut matches = f
                    .conditions
                    .iter()
                    .map(|condition| match_condition(condition, field(&condition.field)));
                if f.any {
                    matches.any(|m| m)
                } else {
                    matches.all(|m| m)
                }
            });
            preset && quick && custom
        })
        .cloned()
        .collect())
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum SessionAction {
    Kill,
    Disconnect {
        immediate: bool,
    },
    CancelSql,
    TraceOn {
        waits: bool,
        binds: bool,
        plan_stats: TraceStats,
    },
    TraceOff,
}
impl SessionAction {
    pub fn label(self) -> &'static str {
        match self {
            Self::Kill => "Kill Sessions",
            Self::Disconnect { immediate: true } => "Disconnect (Immediate)",
            Self::Disconnect { immediate: false } => "Disconnect (Post Transaction)",
            Self::CancelSql => "Cancel SQL",
            Self::TraceOn { .. } => "Start Trace",
            Self::TraceOff => "Stop Trace",
        }
    }

    pub fn legacy(self) -> &'static str {
        match self {
            Self::Kill => "kill",
            Self::Disconnect { .. } => "disconnect",
            Self::CancelSql => "cancel_sql",
            Self::TraceOn { .. } => "trace_on",
            Self::TraceOff => "trace_off",
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum TraceStats {
    Never,
    First,
    All,
}
impl TraceStats {
    pub fn oracle(self) -> &'static str {
        match self {
            Self::Never => "NEVER",
            Self::First => "FIRST_EXECUTION",
            Self::All => "ALL_EXECUTIONS",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct SqlInspection {
    pub previous: bool,
    pub sql_id: String,
    pub child: Option<i64>,
    pub text: String,
    pub plan: String,
    pub information: Value,
}

#[derive(Default)]
pub struct WaitWindow {
    samples: VecDeque<(Instant, BTreeMap<WaitKey, WaitCounters>)>,
}
type WaitKey = (i64, i64, String, String);

#[derive(Default, Clone)]
struct WaitCounters {
    count: u64,
    micros: u64,
}

impl WaitWindow {
    /// Use two observations of monotonically increasing counters. Skip sessions without a baseline.
    pub fn record(&mut self, now: Instant, data: &Value) {
        let Some((columns, rows)) = read_table(data) else {
            return;
        };
        if columns.is_empty() {
            return;
        }
        let mut entries = BTreeMap::new();
        for row in rows {
            let number = |field| {
                cell(&columns, &row, field)
                    .and_then(Value::as_u64)
                    .unwrap_or(0)
            };
            let event = cell(&columns, &row, "EVENT").map(text).unwrap_or_default();
            let class = cell(&columns, &row, "WAIT_CLASS")
                .map(text)
                .unwrap_or_default();
            entries.insert(
                (
                    number("INST_ID") as i64,
                    number("CON_ID") as i64,
                    event,
                    class,
                ),
                WaitCounters {
                    count: number("TOTAL_WAITS"),
                    micros: number("TIME_WAITED_MICRO"),
                },
            );
        }
        self.samples.push_back((now, entries));
        while self.samples.len() > 1
            && now.duration_since(self.samples[1].0) >= Duration::from_secs(60)
        {
            self.samples.pop_front();
        }
    }
    pub fn summary(&self, exclude_idle: bool) -> Option<(Duration, Value)> {
        let (end, current) = self.samples.back()?;
        let target = end.checked_sub(Duration::from_secs(60)).unwrap_or(*end);
        let (start, previous) = self
            .samples
            .iter()
            .take(self.samples.len().saturating_sub(1))
            .min_by_key(|(time, _)| {
                if *time > target {
                    time.duration_since(target)
                } else {
                    target.duration_since(*time)
                }
            })?;
        let elapsed = end.duration_since(*start);
        if elapsed.is_zero() {
            return None;
        }
        let mut rows = Vec::new();
        for (key, counters) in current {
            let (inst, con, event, class) = key;
            if exclude_idle && class.eq_ignore_ascii_case("Idle") {
                continue;
            }
            let Some(old) = previous.get(key) else {
                continue;
            };
            if let (Some(count), Some(micros)) = (
                counters.count.checked_sub(old.count),
                counters.micros.checked_sub(old.micros),
            ) && (count > 0 || micros > 0)
            {
                rows.push(vec![
                    json!(inst),
                    json!(con),
                    json!(event),
                    json!(class),
                    json!(count),
                    json!(micros),
                ]);
            }
        }
        rows.sort_by_key(|row| std::cmp::Reverse(row[5].as_u64().unwrap_or(0)));
        Some((
            elapsed,
            table(
                &[
                    "INST_ID",
                    "CON_ID",
                    "EVENT",
                    "WAIT_CLASS",
                    "WAIT_COUNT",
                    "TIME_WAITED_MICRO",
                ],
                rows,
            ),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voad_filter_checks_program_and_module_and_excludes_only_its_workers() {
        let columns = ["PROGRAM", "MODULE", "TYPE"].map(str::to_owned);
        let rows = vec![
            vec![json!("voad.exe"), json!(""), json!("USER")],
            vec![json!("sql"), json!("VOAD"), json!("USER")],
            vec![json!("VOAD"), json!(""), json!("BACKGROUND")],
            vec![json!("worker"), json!(""), json!("BACKGROUND")],
        ];
        let mut request = SnapshotRequest { preset: Preset::Voad, ..Default::default() };
        assert_eq!(filter_rows(&columns, &rows, &request, "HR").unwrap(), rows[..3]);
        request.exclude_voad_background = true;
        assert_eq!(filter_rows(&columns, &rows, &request, "HR").unwrap(), rows[..2]);
        request.preset = Preset::All;
        assert_eq!(filter_rows(&columns, &rows, &request, "HR").unwrap().last(), rows.last());
    }

    #[test]
    fn validates_filter_shape_and_quotes_user_input() {
        let condition = Condition {
            field: "PROGRAM".into(),
            operator: Operator::Equals,
            value: "O'Reilly".into(),
        };
        assert!(
            filter_expression(&condition)
                .unwrap()
                .contains("'O''Reilly'")
        );
        assert!(
            filter_expression(&Condition {
                field: "UNION".into(),
                ..condition.clone()
            })
            .is_err()
        );
        assert!(
            filter_expression(&Condition {
                operator: Operator::Greater,
                value: "NaN".into(),
                ..condition
            })
            .is_err()
        );
    }

    #[test]
    fn session_keys_distinguish_reuse_instances_and_containers() {
        let names = ["INST_ID", "CON_ID", "SID", "SERIAL#"].map(str::to_owned);
        let a = SessionKey::read(&names, &[json!(1), json!(2), json!(3), json!(4)]).unwrap();
        assert_ne!(a, SessionKey { instance: 2, ..a });
        assert_ne!(a, SessionKey { serial: 5, ..a });
        assert_ne!(a, SessionKey { container: 3, ..a });
        assert!(SessionKey::read(&names, &[json!(1), json!(2), json!(3)]).is_none());
    }

    #[test]
    fn wait_window_handles_warmup_and_counter_reset() {
        let time = Instant::now();
        let stats = |count, micros| {
            table(
                &[
                    "INST_ID",
                    "CON_ID",
                    "EVENT",
                    "WAIT_CLASS",
                    "TOTAL_WAITS",
                    "TIME_WAITED_MICRO",
                ],
                vec![vec![
                    json!(1),
                    json!(3),
                    json!("lock"),
                    json!("Application"),
                    json!(count),
                    json!(micros),
                ]],
            )
        };
        let mut window = WaitWindow::default();
        window.record(time, &stats(10, 2000));
        assert!(window.summary(true).is_none());
        window.record(time + Duration::from_secs(60), &stats(12, 7000));
        let (duration, result) = window.summary(true).unwrap();
        assert_eq!(duration.as_secs(), 60);
        assert_eq!(result["rows"][0][4], 2);
        assert_eq!(result["rows"][0][5], 5000);
        window.record(time + Duration::from_secs(61), &stats(1, 1));
        assert_eq!(window.summary(true).unwrap().1["rows"], json!([]));
    }
}
