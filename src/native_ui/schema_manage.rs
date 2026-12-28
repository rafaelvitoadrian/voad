//! Structured Schema Browser dialogs. The SQL shown and sent comes from the
//! same immutable form snapshot. No stored password or free-form DDL field.
mod access;
mod advanced;
mod alter;
pub(super) use alter::drop_sql;
mod copy;
mod special;
use super::*;
use crate::db::{sql_identifier as ident, sql_literal};

const INTERVAL: &str = "Repeat interval";
const PROGRAM: &str = "PL/SQL block";
const USER_PROFILE: &str = "Profile";
const DURATION: &str = "Duration (minutes)";
const SOURCE: &str = "Source table";

fn literal(text: &str) -> String {
    sql_literal(&serde_json::Value::String(text.into()))
}

fn fields(kind: &str, create: bool) -> Option<&'static [&'static str]> {
    if !create && let Some(labels) = alter::fields(kind) {
        return Some(labels);
    }
    if create && let Some(labels) = special::fields(kind) {
        return Some(labels);
    }
    Some(match (kind, create) {
        ("USER", _) => &[USER_PROFILE],
        ("CONSTRAINT", true) => &[SOURCE, "Column", "Constraint type"],
        ("CONSTRAINT", false) => &["Status"],
        ("CLUSTER", true) => &["Cluster key", "Key type"],
        ("CLUSTER", false) => &["PCTFREE"],
        ("CONTEXT", _) => &["Trusted package"],
        ("EDITION", true) => &["Parent edition"],
        ("DIMENSION", true) => &[SOURCE, "Level", "Column"],
        ("LIBRARY", _) => &["Server path"],
        ("QUEUE TABLE", true) => &["Comments"],
        ("QUEUE TABLE", false) => &["Comments"],
        ("QUEUE", true) => &["Queue table", "Max retries"],
        ("QUEUE", false) => &["Max retries"],
        ("MATERIALIZED VIEW LOG", true) => &["Log key"],
        ("MATERIALIZED VIEW LOG", false) => &["New values"],
        ("MATERIALIZED VIEW", false) => &["Refresh method"],
        ("JOB CLASS", false) => &["Comments"],
        ("SCHEDULER GROUP", true) => &["Group type", "Comments"],
        ("SCHEDULER GROUP", false) => &["Member"],
        ("RULE SET", true) => &["Evaluation context", "Comments"],
        ("EVALUATION CONTEXT", true) => &["Comments"],
        ("SQL TRANSLATION PROFILE", true) => &[],
        ("SQL TRANSLATION PROFILE", false) => &["Foreign SQL syntax"],
        ("UNIFIED AUDIT POLICY", true) => &["Action"],
        ("UNIFIED AUDIT POLICY", false) => &["Action"],
        ("DATABASE LINK", true) => &["Connect service"],
        ("REFRESH GROUP", true) => &["Materialized view", "First refresh (minutes)"],
        ("REFRESH GROUP", false) => &["Materialized view"],
        ("RULE", true) => &["Condition", "Comments"],
        ("RULE", false) => &["Condition"],
        ("RULE SET", false) => &["Rule"],
        ("EVALUATION CONTEXT", false) => &["Comments"],
        ("TYPE", true) => &["Attribute", "Data type"],
        ("TYPE", false) => &["New attribute", "Data type"],
        ("INDEX", false) => &[],
        ("PROFILE", _) => &["Sessions per user"],
        ("JOB CLASS", true) => &["Comments"],
        ("MATERIALIZED VIEW", true) => &[SOURCE, "Column"],
        ("DIRECTORY", _) => &["Server path"],
        ("PROCEDURE" | "FUNCTION" | "PACKAGE" | "PACKAGE BODY" | "TYPE BODY" | "TRIGGER", _) => {
            &["Unit definition"]
        }
        ("JAVA SOURCE", _) => &["Java source"],
        ("ROLE", _) | ("WINDOW GROUP", true) => &[],
        ("SEQUENCE", true) => &["Start with", "Increment by"],
        ("SEQUENCE", false) => &["Increment by"],
        ("SCHEDULE", _) => &[INTERVAL],
        ("SCHEDULER JOB", true) => &[PROGRAM, INTERVAL],
        ("SCHEDULER JOB", false) => &[INTERVAL],
        ("PROGRAM", _) => &[PROGRAM],
        ("WINDOW", true) => &["Resource plan", INTERVAL, DURATION],
        ("WINDOW", false) => &[DURATION],
        ("WINDOW GROUP", false) => &["Window"],
        ("TABLE", true) => &["First column", "Data type"],
        ("TABLE", false) => &["New column", "Data type"],
        ("INDEX", true) => &[SOURCE, "Column"],
        ("SYNONYM", _) => &["Target owner", "Target object"],
        ("VIEW", _) => &[SOURCE, "Column"],
        ("ATTRIBUTE DIMENSION", true) => &[
            SOURCE,
            "Child key",
            "Parent key",
            "Child level",
            "Parent level",
        ],
        ("HIERARCHY", true) => &["Dimension", "Child level", "Parent level"],
        ("ANALYTIC VIEW", true) => &[
            SOURCE,
            "Dimension",
            "Fact key",
            "Dimension key",
            "Hierarchy",
            "Measure",
            "Fact column",
        ],
        ("JOB", false) => &["New PL/SQL statement"],
        _ => return None,
    })
}

fn choices(label: &str) -> Option<&'static [&'static str]> {
    Some(match label {
        "Argument type" | "Return type" => &["NUMBER", "VARCHAR2", "DATE", "RAW"],
        "File operation" => &[
            "Add datafile",
            "Resize datafile",
            "Add tempfile",
            "Resize tempfile",
        ],
        "Profile status" => &["Unchanged", "ENABLED", "DISABLED"],
        "Resolution" => &["RESOLVE", "COMPILE"],
        "Status at commit" => &["Enabled", "Disabled"],
        "XML type" => &["string", "integer", "date", "boolean"],
        "Data type" => &["NUMBER", "VARCHAR2(255)", "DATE", "TIMESTAMP", "CLOB"],
        "Key type" => &["NUMBER", "VARCHAR2(255)", "DATE"],
        "Constraint type" => &["UNIQUE", "PRIMARY KEY"],
        "Status" => &["ENABLE VALIDATE", "ENABLE NOVALIDATE", "DISABLE"],
        "Log key" => &["PRIMARY KEY", "ROWID"],
        "New values" => &["INCLUDING", "EXCLUDING"],
        "Refresh method" => &["COMPLETE", "FAST", "FORCE"],
        "Foreign SQL syntax" => &["TRUE", "FALSE"],
        "Action" => &[
            "LOGON",
            "LOGOFF",
            "CREATE TABLE",
            "DROP TABLE",
            "ALTER TABLE",
            "CREATE USER",
            "ALTER USER",
            "DROP USER",
        ],
        "Group type" => &["DB_DEST", "EXTERNAL_DEST"],
        _ => return None,
    })
}

// Private links are created in the session user's schema, regardless of the selected schema.
pub(super) fn link_statement(owner: &str, name: &str, service: Option<&str>) -> Option<String> {
    if !valid(name)
        || name.split('.').any(|part| {
            !part.as_bytes().first().is_some_and(u8::is_ascii_uppercase)
                || !part.bytes().all(|c| {
                    c.is_ascii_uppercase() || c.is_ascii_digit() || matches!(c, b'_' | b'$' | b'#')
                })
        })
    {
        return None;
    }
    let statement = match service {
        Some(alias) => format!("CREATE DATABASE LINK {name} USING {}", literal(alias)),
        None => format!("DROP DATABASE LINK {name}"),
    };
    let owner = literal(owner);
    Some(format!("BEGIN
  IF SYS_CONTEXT('USERENV','SESSION_USER') <> {owner} OR SYS_CONTEXT('USERENV','CURRENT_SCHEMA') <> {owner} THEN
    RAISE_APPLICATION_ERROR(-20002,'Choose the signed-in schema for a private link.');
  END IF;
  EXECUTE IMMEDIATE {};
END;",literal(&statement)))
}

pub(super) fn constraint_action(owner: &str, name: &str, action: &str) -> String {
    let prefix = literal(&format!("ALTER TABLE {}.", ident(owner)));
    let suffix = literal(&format!(" {action} CONSTRAINT {}", ident(name)));
    let owner = literal(owner);
    let name = literal(name);
    format!(
        r#"DECLARE
  t ALL_CONSTRAINTS.TABLE_NAME%TYPE;
BEGIN
  SELECT table_name INTO t FROM all_constraints WHERE owner={owner} AND constraint_name={name};
  EXECUTE IMMEDIATE {prefix} || '"' || REPLACE(t, '"', '""') || '"' || {suffix};
END;"#
    )
}

pub(super) fn account_error(error: &str) -> String {
    let code = error
        .split("ORA-")
        .nth(1)
        .and_then(|s| s.get(..5))
        .filter(|s| s.bytes().all(|b| b.is_ascii_digit()));
    let hint = match code {
        Some("01031") => "Insufficient privileges.",
        Some("28003" | "28007" | "00988") => "Check password policy and reuse restrictions.",
        _ => "Verify account status before retrying.",
    };
    format!(
        "{}Account authentication change failed. {hint}",
        code.map(|c| format!("ORA-{c} ")).unwrap_or_default()
    )
}

fn valid(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value.trim() == value
        && !value
            .chars()
            .any(|c| c.is_control() || matches!(c, '"' | ';'))
}

#[derive(Default)]
pub(super) struct Dialog {
    owner: String,
    kind: String,
    name: String,
    create: bool,
    values: Vec<String>,
    remove: bool,
    licensed: bool,
    extra: advanced::Extra,
    access: access::Access,
    pub submitted: bool,
}

impl Dialog {
    fn new(owner: &str, kind: &str, name: &str, create: bool) -> Self {
        let values = fields(kind, create)
            .unwrap_or_default()
            .iter()
            .map(|label| {
                match *label {
                    INTERVAL => "FREQ=DAILY;INTERVAL=1",
                    "Resource plan" => "DEFAULT_MAINTENANCE_PLAN",
                    DURATION => "60",
                    "Start with" | "Increment by" => "1",
                    "Argument type" | "Return type" | "Data type" | "Key type" => "NUMBER",
                    "XML type" => "string",
                    "Category" => "DEFAULT",
                    "Size (MB)" => "32",
                    "First run" => "60",
                    "Instance" => "0",
                    "Profile status" => "Unchanged",
                    "Status at commit" => "Enabled",
                    "Parent edition" => "ORA$BASE",
                    "PCTFREE" => "10",
                    "Max retries" => "5",
                    "Constraint type" => "UNIQUE",
                    "Log key" => "PRIMARY KEY",
                    "Group type" => "DB_DEST",
                    USER_PROFILE if create => "DEFAULT",
                    "Target owner" => owner,
                    _ => "",
                }
                .to_string()
            })
            .collect();
        Self {
            owner: owner.into(),
            kind: kind.into(),
            name: name.into(),
            create,
            values,
            ..Default::default()
        }
    }

    fn sql(&self) -> Option<String> {
        self.build(false)
    }

    fn build(&self, reveal: bool) -> Option<String> {
        let kind = self.kind.as_str();
        if self.create && kind == "XML SCHEMA" && self.extra.import {
            if !valid(&self.name) || !valid(&self.owner) {
                return None;
            }
            return alter::register(self);
        }
        if self.create && special::fields(kind).is_some() {
            return special::ddl(self);
        }
        let labels = fields(kind, self.create)?;
        if !valid(&self.name) || !valid(&self.owner) || labels.len() != self.values.len() {
            return None;
        }
        if matches!(kind, "HIERARCHY" | "ATTRIBUTE DIMENSION" | "ANALYTIC VIEW") {
            return self.analytic();
        }
        if self.create && matches!(kind, "SCHEDULE" | "SCHEDULER JOB") {
            return self.schedule_create();
        }
        if !self.create && alter::fields(kind).is_some() {
            return alter::ddl(self, reveal);
        }
        if matches!(kind, "USER" | "ROLE") {
            return self.access_sql(reveal);
        }
        for (label, v) in labels.iter().zip(&self.values) {
            if v.trim().is_empty() || v.contains('\0') {
                return None;
            }
            match *label {
                "Unit definition" | "Java source" => {
                    if v.lines().any(|line| line.trim() == "/")
                        || (kind != "JAVA SOURCE" && !v.trim_end().ends_with(';'))
                    {
                        return None;
                    }
                }
                "First refresh (minutes)" => {
                    if !(1..=525600).contains(&v.parse::<u32>().ok()?) {
                        return None;
                    }
                }
                "Connect service"
                    if !v
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-')) =>
                {
                    return None;
                }
                "Max retries" => {
                    v.parse::<u32>().ok()?;
                }
                "PCTFREE" => {
                    if v.parse::<u8>().ok()? > 99 {
                        return None;
                    }
                }
                "Condition" if v.len() <= 3000 => {}
                "Condition" => return None,
                label if choices(label).is_some() => {
                    if !choices(label)?.contains(&v.as_str()) {
                        return None;
                    }
                }
                "Server path" | "Comments" => {
                    if v.len() > 1000 || v.chars().any(char::is_control) {
                        return None;
                    }
                }
                "Sessions per user" => {
                    if v.parse::<u32>().ok()? == 0 {
                        return None;
                    }
                }
                PROGRAM | "New PL/SQL statement" if v.len() <= 3000 => {}
                INTERVAL
                    if v.len() <= 1000 && v.trim().to_ascii_uppercase().starts_with("FREQ=") => {}
                PROGRAM | "New PL/SQL statement" | INTERVAL => return None,
                DURATION => {
                    if !(1..=1440).contains(&v.parse::<u32>().ok()?) {
                        return None;
                    }
                }
                "Increment by" if v.parse::<i64>().ok()? == 0 => return None,
                "Start with" | "Increment by" => {
                    v.parse::<i64>().ok()?;
                }
                _ if !valid(v) => return None,
                _ => {}
            }
        }
        let v = &self.values;
        let id = |i: usize| ident(&v[i]);
        let lit = |i: usize| literal(&v[i]);
        let local = |i: usize| format!("{}.{}", ident(&self.owner), id(i));
        let obj = super::schema_browser::browser_object_name(&self.owner, kind, &self.name);
        let target = literal(&obj);
        let sched = |call: String| format!("BEGIN DBMS_SCHEDULER.{call}; END;");
        Some(match (kind, self.create) {
            ("CONSTRAINT", true) => format!(
                "ALTER TABLE {} ADD CONSTRAINT {} {} ({})",
                local(0),
                ident(&self.name),
                v[2],
                id(1)
            ),
            ("CONSTRAINT", false) => constraint_action(&self.owner, &self.name, &v[0]),
            ("CLUSTER", true) => format!("CREATE CLUSTER {obj} ({} {})", id(0), v[1]),
            ("CLUSTER", false) => format!("ALTER CLUSTER {obj} PCTFREE {}", v[0]),
            ("CONTEXT", _) => format!(
                "CREATE {}CONTEXT {obj} USING {}",
                if self.create { "" } else { "OR REPLACE " },
                local(0)
            ),
            ("EDITION", true) => format!("CREATE EDITION {obj} AS CHILD OF {}", id(0)),
            ("LIBRARY", _) => format!(
                "CREATE {}LIBRARY {obj} AS {}",
                if self.create { "" } else { "OR REPLACE " },
                lit(0)
            ),
            ("DIMENSION", true) => format!(
                "CREATE DIMENSION {obj} LEVEL {} IS {}.{}",
                id(1),
                local(0),
                id(2)
            ),
            ("QUEUE TABLE", true) => format!(
                "BEGIN DBMS_AQADM.CREATE_QUEUE_TABLE(queue_table=>{target},queue_payload_type=>'RAW',comment=>{}); END;",
                lit(0)
            ),
            ("QUEUE TABLE", false) => format!(
                "BEGIN DBMS_AQADM.ALTER_QUEUE_TABLE(queue_table=>{target},comment=>{}); END;",
                lit(0)
            ),
            ("QUEUE", true) => format!(
                "BEGIN DBMS_AQADM.CREATE_QUEUE(queue_name=>{target},queue_table=>{},max_retries=>{}); END;",
                literal(&local(0)),
                v[1]
            ),
            ("QUEUE", false) => format!(
                "BEGIN DBMS_AQADM.ALTER_QUEUE(queue_name=>{target},max_retries=>{}); END;",
                v[0]
            ),
            ("MATERIALIZED VIEW LOG", true) => {
                format!("CREATE MATERIALIZED VIEW LOG ON {obj} WITH {}", v[0])
            }
            ("MATERIALIZED VIEW LOG", false) => {
                format!("ALTER MATERIALIZED VIEW LOG ON {obj} {} NEW VALUES", v[0])
            }
            ("MATERIALIZED VIEW", false) => {
                format!("ALTER MATERIALIZED VIEW {obj} REFRESH {} ON DEMAND", v[0])
            }
            ("JOB CLASS", false) => sched(format!(
                "SET_ATTRIBUTE({},'comments',{})",
                literal(&format!("SYS.{obj}")),
                lit(0)
            )),
            ("SCHEDULER GROUP", true) => sched(format!(
                "CREATE_GROUP(group_name=>{target},group_type=>{},comments=>{})",
                lit(0),
                lit(1)
            )),
            ("SCHEDULER GROUP", false) => sched(format!(
                "{}_GROUP_MEMBER({target},{})",
                if self.remove { "REMOVE" } else { "ADD" },
                lit(0)
            )),
            ("RULE SET", false) => format!(
                "BEGIN DBMS_RULE_ADM.{}_RULE({},{}); END;",
                if self.remove { "REMOVE" } else { "ADD" },
                literal(&local(0)),
                target
            ),
            ("RULE SET" | "EVALUATION CONTEXT" | "RULE", _) => {
                let op = if self.create { "CREATE" } else { "ALTER" };
                let suffix = kind.replace(' ', "_");
                let arg = match (kind, self.create) {
                    ("RULE", true) => format!("condition=>{},rule_comment=>{}", lit(0), lit(1)),
                    ("RULE", false) => format!("condition=>{}", lit(0)),
                    ("RULE SET", _) => format!(
                        "evaluation_context=>{},rule_set_comment=>{}",
                        literal(&local(0)),
                        lit(1)
                    ),
                    _ => format!("evaluation_context_comment=>{}", lit(0)),
                };
                format!("BEGIN DBMS_RULE_ADM.{op}_{suffix}({target},{arg}); END;")
            }
            ("DATABASE LINK", true) => link_statement(&self.owner, &self.name, Some(&v[0]))?,
            ("UNIFIED AUDIT POLICY", true) => format!("CREATE AUDIT POLICY {obj} ACTIONS {}", v[0]),
            ("UNIFIED AUDIT POLICY", false) if !self.name.to_uppercase().starts_with("ORA_") => {
                format!(
                    "ALTER AUDIT POLICY {obj} {} ACTIONS {}",
                    if self.remove { "DROP" } else { "ADD" },
                    v[0]
                )
            }
            ("SQL TRANSLATION PROFILE", true) => {
                format!("BEGIN DBMS_SQL_TRANSLATOR.CREATE_PROFILE({target}); END;")
            }
            ("SQL TRANSLATION PROFILE", false) => format!(
                "BEGIN DBMS_SQL_TRANSLATOR.SET_ATTRIBUTE({target},DBMS_SQL_TRANSLATOR.ATTR_FOREIGN_SQL_SYNTAX,{}); END;",
                lit(0)
            ),
            ("REFRESH GROUP", true) => format!(
                "BEGIN DBMS_REFRESH.MAKE(name=>{target},list=>{},next_date=>SYSDATE+{}/1440,interval=>NULL); END;",
                literal(&local(0)),
                v[1]
            ),
            ("REFRESH GROUP", false) => format!(
                "BEGIN DBMS_REFRESH.{}(name=>{target},list=>{}); END;",
                if self.remove { "SUBTRACT" } else { "ADD" },
                literal(&local(0))
            ),
            ("TYPE", true) => format!("CREATE TYPE {obj} AS OBJECT ({} {})", id(0), v[1]),
            ("TYPE", false) => format!(
                "ALTER TYPE {obj} ADD ATTRIBUTE ({} {}) CASCADE",
                id(0),
                v[1]
            ),
            ("INDEX", false) => format!("ALTER INDEX {obj} REBUILD"),
            ("PROFILE", _) if !self.name.eq_ignore_ascii_case("DEFAULT") => format!(
                "{} PROFILE {obj} LIMIT SESSIONS_PER_USER {}",
                if self.create { "CREATE" } else { "ALTER" },
                v[0]
            ),
            ("JOB CLASS", true) => sched(format!(
                "CREATE_JOB_CLASS(job_class_name=>{target},comments=>{})",
                lit(0)
            )),
            ("MATERIALIZED VIEW", true) => format!(
                "CREATE MATERIALIZED VIEW {obj} REFRESH COMPLETE ON DEMAND AS SELECT {} FROM {}",
                id(1),
                local(0)
            ),
            ("DIRECTORY", _) => format!(
                "CREATE {}DIRECTORY {obj} AS {}",
                if self.create { "" } else { "OR REPLACE " },
                lit(0)
            ),
            (
                "PROCEDURE" | "FUNCTION" | "PACKAGE" | "PACKAGE BODY" | "TYPE BODY" | "TRIGGER",
                _,
            ) => format!(
                "CREATE {}{kind} {obj} {}",
                if self.create { "" } else { "OR REPLACE " },
                v[0].trim()
            ),
            ("JAVA SOURCE", _) => format!(
                "CREATE {}AND COMPILE JAVA SOURCE NAMED {obj} AS
{}",
                if self.create { "" } else { "OR REPLACE " },
                v[0]
            ),
            ("SEQUENCE", true) => format!(
                "CREATE SEQUENCE {obj} START WITH {} INCREMENT BY {}",
                v[0], v[1]
            ),
            ("SEQUENCE", false) => format!("ALTER SEQUENCE {obj} INCREMENT BY {}", v[0]),
            ("TABLE", true) => format!("CREATE TABLE {obj} ({} {})", id(0), v[1]),
            ("TABLE", false) => format!("ALTER TABLE {obj} ADD ({} {})", id(0), v[1]),
            ("INDEX", true) => format!("CREATE INDEX {obj} ON {} ({})", local(0), id(1)),
            ("SYNONYM", _) => format!(
                "CREATE {}SYNONYM {obj} FOR {}.{}",
                if self.create { "" } else { "OR REPLACE " },
                id(0),
                id(1)
            ),
            ("VIEW", _) => format!(
                "CREATE {}VIEW {obj} AS SELECT {} FROM {}",
                if self.create { "" } else { "OR REPLACE " },
                id(1),
                local(0)
            ),
            ("SCHEDULE" | "SCHEDULER JOB", false) => sched(format!(
                "SET_ATTRIBUTE({target},'repeat_interval',{})",
                lit(0)
            )),
            ("PROGRAM", true) => sched(format!(
                "CREATE_PROGRAM(program_name=>{target},program_type=>'PLSQL_BLOCK',program_action=>{},enabled=>FALSE)",
                lit(0)
            )),
            ("PROGRAM", false) => sched(format!(
                "SET_ATTRIBUTE({target},'program_action',{})",
                lit(0)
            )),
            ("WINDOW", true) => sched(format!(
                "CREATE_WINDOW(window_name=>{target},resource_plan=>{},repeat_interval=>{},duration=>NUMTODSINTERVAL({},'MINUTE'))",
                lit(0),
                lit(1),
                v[2]
            )),
            ("WINDOW", false) => {
                let duration = if self.extra.default_duration {
                    "NULL".into()
                } else if self.extra.seconds {
                    "NUMTODSINTERVAL(1,'SECOND')".into()
                } else {
                    format!("NUMTODSINTERVAL({},'MINUTE')", v[0])
                };
                let force = if self.extra.force { "TRUE" } else { "FALSE" };
                sched(format!(
                    "OPEN_WINDOW(window_name=>{target},duration=>{duration},force=>{force})"
                ))
            }
            ("WINDOW GROUP", true) => sched(format!("CREATE_WINDOW_GROUP(group_name=>{target})")),
            ("WINDOW GROUP", false) => sched(format!(
                "{}_WINDOW_GROUP_MEMBER({target},{})",
                if self.remove { "REMOVE" } else { "ADD" },
                literal(&id(0))
            )),
            ("JOB", false) => format!(
                "BEGIN DBMS_JOB.WHAT({},{}); END;",
                self.name.parse::<u64>().ok()?,
                lit(0)
            ),
            _ => return None,
        })
    }

    fn caption(&self) -> &'static str {
        if self.create {
            "Create"
        } else {
            match self.kind.as_str() {
                "WINDOW" => "Open window",
                "WINDOW GROUP" => "Edit membership",
                "TABLE" => "Add column",
                "INDEX" => "Rebuild",
                "TYPE" => "Add attribute",
                "JAVA SOURCE" | "PROCEDURE" | "FUNCTION" | "PACKAGE" | "PACKAGE BODY"
                | "TYPE BODY" | "TRIGGER" | "DIRECTORY" => "Replace",
                "VIEW" | "SYNONYM" => "Replace",
                "JOB" => "Change job action",
                "EDITION" => "Make unusable",
                "XML SCHEMA" => "Evolve",
                "DATABASE LINK" => "Change password",
                "TABLESPACE" => "Manage datafiles",
                "ANALYTIC VIEW" | "ATTRIBUTE DIMENSION" | "HIERARCHY" | "JAVA RESOURCE" => {
                    "Replace"
                }
                _ => "Alter",
            }
        }
    }
}

impl VoadApp {
    pub(super) fn manage_button(&mut self, ui: &mut egui::Ui, create: bool) {
        let w = &self.workspace;
        let kind = w.sb_object_type.as_str();
        if fields(kind, create).is_none() {
            return;
        }
        let name = if create {
            ""
        } else {
            let Some(n) = w.sb_selected_name.as_deref() else {
                return;
            };
            n
        };
        let available = !w.busy
            && !w.sb_batch.locked()
            && w.sb_manage.is_none()
            && w.sb_confirmation.is_none()
            && self
                .active_session()
                .is_some_and(|s| !s.read_only && !s.is_sandbox);
        let mut dialog = Dialog::new(&w.sb_schema, kind, name, create);
        if ui
            .add_enabled(
                available,
                egui::Button::image_and_text(
                    voad_icons::img(ui,
                        if create {
                            voad_icons::SCHEMA_CREATE
                        } else if kind == "WINDOW" {
                            voad_icons::SCHEMA_OPEN_WINDOW
                        } else {
                            voad_icons::SCHEMA_ALTER
                        },
                        16.,
                    ),
                    format!("{}…", dialog.caption()),
                ),
            )
            .clicked()
        {
            if !create && let Some(d) = &w.sb_detail {
                for (label, value) in fields(kind, false).unwrap().iter().zip(&mut dialog.values) {
                    let key = match *label {
                        "Server path" => "DIRECTORY_PATH",
                        "Java source" | "Unit definition" => {
                            let id = match kind {
                                "TYPE BODY" => "body",
                                _ => "source",
                            };
                            if let Some(source) = d
                                .tabs
                                .iter()
                                .find(|t| t.tab_id == id && t.kind == "code")
                                .and_then(|t| t.text.as_deref())
                            {
                                if kind == "JAVA SOURCE" {
                                    *value = source.into();
                                } else if let Some(tail) = source.trim_start().get(kind.len()..) {
                                    let tail = tail.trim_start();
                                    for prefix in [ident(name), name.to_string()] {
                                        if let Some(fragment) = tail.get(..prefix.len())
                                            && fragment.eq_ignore_ascii_case(&prefix)
                                        {
                                            *value = tail[prefix.len()..].trim_start().into();
                                            break;
                                        }
                                    }
                                }
                            }
                            continue;
                        }
                        INTERVAL => "REPEAT_INTERVAL",
                        USER_PROFILE => "PROFILE",
                        "Increment by" => "INCREMENT_BY",
                        PROGRAM => "PROGRAM_ACTION",
                        "New PL/SQL statement" => "WHAT",
                        _ => continue,
                    };
                    *value = d
                        .tabs
                        .iter()
                        .find_map(|tab| {
                            let pos = tab.columns.iter().position(|c| c.name == key)?;
                            let val = tab.rows.first()?.get(pos)?;
                            (!val.is_null()).then(|| json_cell_to_string(val))
                        })
                        .unwrap_or_default();
                }
            }
            if !create && let Some(d) = &w.sb_detail {
                dialog.access_init(d);
                if kind == "TABLESPACE"
                    && let Some(t) = d.tabs.iter().find(|t| t.tab_id == "datafiles")
                {
                    dialog.extra.datafiles = t
                        .rows
                        .iter()
                        .filter_map(|r| {
                            Some((
                                r.get(1)?.as_str()?.into(),
                                json_cell_to_string(r.get(2)?),
                                r.get(6).and_then(|v| v.as_str()) == Some("TEMPFILE"),
                            ))
                        })
                        .collect();
                }
            }
            self.workspace.sb_manage = Some(dialog);
            self.workspace.sb_action_error = None;
        }
    }

    pub(super) fn manage_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut form) = self.workspace.sb_manage.take() else {
            return;
        };
        if form.kind != self.workspace.sb_object_type
            || form.owner != self.workspace.sb_schema
            || (!form.create && self.workspace.sb_selected_name.as_ref() != Some(&form.name))
        {
            return;
        }
        let editable = !self.workspace.busy
            && self.workspace.sb_confirmation.is_none()
            && self
                .active_session()
                .is_some_and(|s| !s.read_only && !s.is_sandbox);
        let mut open = true;
        let mut cancel = false;
        let mut send = None;
        let mut clone_plan = None;
        super::design::window(format!("{} · {}",form.caption(),form.kind))
            .id(egui::Id::unique(("manage_object",&self.active_session_id)))
            .open(&mut open)
            .show(ctx,|ui|{
                egui::ScrollArea::vertical().max_height(ctx.content_rect().height()*0.68).show(ui,|ui|{
                    ui.add_enabled_ui(!form.submitted,|ui|{
                        if form.wizard(){
                            ui.strong(["1. Object","2. Definition and schedule","3. Review SQL"][form.extra.step]);
                        }
                        ui.label(format!("Schema  {}",form.owner));
                        if form.wizard()&&form.extra.step==2{return;}
                        ui.horizontal_wrapped(|ui|{
                            if form.create && special::implicit(&form.kind){ui.label(if form.kind=="JOB"{"Oracle assigns the job number."}else{"Oracle reads the class name from the file."});return;}
                            ui.label(match form.kind.as_str(){"MATERIALIZED VIEW LOG"=>"Master table","XML SCHEMA"=>"Schema URL",_=>"Name"});
                            ui.add_enabled(form.create,theme::text_field(&mut form.name));
                        });
                        if form.wizard()&&form.extra.step==0{return;}
                        if form.create&&!(form.kind=="XML SCHEMA"&&form.extra.import){special::help(ui,&mut form);}
                        form.extra_ui(ui);
                        if form.kind=="XML SCHEMA"&&form.create&&form.extra.import{return;}
                        if matches!(form.kind.as_str(),"USER"|"ROLE"){
                            form.access_ui(ui);
                            return;
                        }
                        if matches!(form.kind.as_str(),"WINDOW GROUP"|"SCHEDULER GROUP"|"RULE SET"|"REFRESH GROUP")&&!form.create{ui.checkbox(&mut form.remove,"Remove member");}
                        if form.kind=="UNIFIED AUDIT POLICY"&&!form.create{ui.checkbox(&mut form.remove,"Remove action");}
                        for (label,value) in fields(&form.kind,form.create).unwrap().iter().zip(&mut form.values){
                            if (form.extra.event||!form.extra.schedule.is_empty())&&*label==INTERVAL || !form.extra.program.is_empty()&&*label==PROGRAM || (form.extra.default_duration||form.extra.seconds)&&*label==DURATION {continue;}
                            ui.horizontal_wrapped(|ui|{
                                ui.label(*label);
                                if let Some(options)=choices(label) {
                                    egui::ComboBox::from_id_salt(*label).selected_text(value.as_str()).show_ui(ui,|ui|{
                                        for &t in options {ui.selectable_value(value,t.into(),t);}
                                    });
                                }else if matches!(*label,"New password"|"Confirm password"){
                                    ui.add(egui::TextEdit::singleline(value).password(true));
                                }else if matches!(*label,"XDiff XML"|PROGRAM|"Job action"|"New PL/SQL statement"|"Unit definition"|"Java source"){
                                    ui.add(egui::TextEdit::multiline(value).code_editor().desired_rows(3));
                                }else{ui.add(theme::text_field(value));}
                            });
                        }
                    });
                    if form.values.len()==1 && fields(&form.kind,form.create)==Some(&["Unit definition"][..]){ui.label("Enter the definition after the unit name, ending with a semicolon. Omit the SQL*Plus slash.");}
                    if form.create && form.kind=="DATABASE LINK"{ui.label("Private link using the connected user. Enter an uppercase link name and a service alias.");}
                    if form.kind=="UNIFIED AUDIT POLICY"&&form.create{ui.label("New policies are disabled until enabled separately.");}
                    if form.kind=="REFRESH GROUP"&&form.create{ui.label("Schedules one refresh. The view must be available for this group.");}
                    if form.kind=="QUEUE TABLE"&&form.create{ui.label("Single consumer queue table with RAW messages.");}
                    if form.kind=="QUEUE"&&form.create{ui.label("Start enqueue and dequeue separately after creation.");}
                    if form.kind=="CONTEXT"{ui.label("Only a trusted package should set this application context.");}
                    if form.kind=="WINDOW"{ui.label("Windows affect database-wide resource allocation.");}
                    ui.separator();
                    let sql=form.sql();
                    if form.wizard()&&form.extra.step<2{
                        ui.horizontal(|ui|{
                            if ui.add_enabled(form.extra.step>0,egui::Button::new("Back")).clicked(){form.extra.step-=1;}
                            if ui.add_enabled(if form.extra.step==0{valid(&form.name)}else{sql.is_some()},egui::Button::new("Next")).clicked(){form.extra.step+=1;}
                            cancel=ui.button("Cancel").clicked();
                        });
                        if form.extra.step==1&&sql.is_none(){ui.label("Check required fields and the schedule expression.");}
                        return;
                    }
                    if let Some(ddl)=&sql{
                        ui.add(egui::Label::new(egui::RichText::new(ddl).monospace()).wrap());
                        if form.kind!="JOB"{ui.label("DDL can commit pending work on this connection.");}
                    }else{ui.label("Check the object name and required values.");}
                    if let Some(msg)=&self.workspace.sb_action_error{ui.colored_label(ui.visuals().error_fg_color,msg);}
                    ui.horizontal(|ui|{
                        if form.wizard()&&ui.add_enabled(!form.submitted,egui::Button::new("Back")).clicked(){form.extra.step=1;return;}
                        if form.cloning(){
                            let plan=form.clone_plan();
                            let ready=self.workspace.sb_batch.can_clone();
                            if !ready{ui.label("Finish the pending privilege review first.");}
                            if ui.add_enabled(editable&&ready&&plan.is_some(),egui::Button::new("Review clone SQL")).clicked(){clone_plan=plan;}
                        }else if ui.add_enabled(editable&&!form.submitted&&sql.is_some(),egui::Button::new("Apply")).clicked(){send=form.build(true);}
                        cancel=ui.add_enabled(!form.submitted,egui::Button::new("Cancel")).clicked();
                    });
                });
            });
        if let Some(plan) = clone_plan {
            self.workspace.sb_batch.review_clone(plan);
            return;
        }
        if let Some(ddl) = send {
            let detail = ObjectDetailResponse {
                owner: form.owner.clone(),
                object_type: form.kind.clone(),
                name: form.name.clone(),
                tabs: vec![],
                active_tab: String::new(),
            };
            self.run_schema_change(ctx, &detail, Some(ddl), None, form.created_name());
            form.submitted = true;
        }
        if open && !cancel {
            self.workspace.sb_manage = Some(form);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dialog(kind: &str, name: &str, create: bool, params: &[&str]) -> Dialog {
        let mut form = Dialog::new("VOAD_QA", kind, name, create);
        form.values = params.iter().map(|v| v.to_string()).collect();
        form
    }

    #[test]
    fn tempfile_and_program_arguments56() {
        let mut form = dialog(
            "TABLESPACE",
            "TMP_TEST",
            false,
            &["Resize tempfile", "/tmp/test.dbf", "5"],
        );
        let sql = form.sql().unwrap();
        assert!(sql.contains("dba_temp_files") && sql.contains("ALTER DATABASE TEMPFILE"));
        form.values[2] = "0".into();
        assert!(form.sql().is_none());
        let mut j = dialog("SCHEDULER JOB", "TEST", true, &["", "FREQ=DAILY"]);
        j.extra.program = "MY_PROG".into();
        j.extra.enabled = true;
        j.extra.arguments.push(("2".into(), "O'Neil".into()));
        let sql = j.sql().unwrap();
        assert!(
            sql.contains("'O''Neil'")
                && sql.find("SET_JOB_ARGUMENT_VALUE").unwrap()
                    < sql.find("DBMS_SCHEDULER.ENABLE").unwrap()
        );
        j.extra.arguments.push(("02".into(), "dup".into()));
        assert!(j.sql().is_none());
    }

    #[test]
    fn transform56_prechecks_all_targets() {
        let mut d = dialog("TRANSFORM", "TEST", false, &["ID", "source.user_data.ID"]);
        d.extra
            .attributes
            .push(("LABEL".into(), "NVL(source.user_data.LABEL, 'n/a')".into()));
        let text = d.sql().unwrap();
        assert!(text.rfind("SELECT a.attr_no").unwrap() < text.find("DBMS_TRANSFORM").unwrap());
        assert!(text.contains("''n/a''") && text.matches("MODIFY_TRANSFORMATION").count() == 2);
        d.extra.attributes[0].0 = "id".into();
        assert!(d.sql().is_none());
    }
    #[test]
    fn verify_dialog_matrix() {
        let mut count = 0;
        for line in include_str!("../../docs/schema_dialogs_1_4_46.tsv")
            .lines()
            .skip(1)
        {
            let row: Vec<_> = line.split('\t').collect();
            let kind = row[0];
            assert_eq!(
                fields(kind, true).is_some(),
                row[2] == "yes",
                "Create {kind}"
            );
            assert_eq!(
                fields(kind, false).is_some(),
                row[3] != "-",
                "Change {kind}"
            );
            assert_eq!(
                super::super::schema_browser::browser_drop(
                    "QA",
                    kind,
                    if kind == "JOB" { "123" } else { "TEST" }
                )
                .is_some(),
                row[4] == "yes",
                "Drop {kind}"
            );
            count += 1;
        }
        assert_eq!(count, 55);
        assert!(link_statement("QA", "INVALID LINK", None).is_none());
        assert!(
            link_statement("QA", "LINK.EXAMPLE", None)
                .unwrap()
                .contains("SESSION_USER")
        );
        assert!(!account_error("ORA-01031: secret").contains("secret"));
        assert!(account_error("ORA-01031: secret").contains("ORA-01031"));
    }

    #[test]
    fn account_clicks_in_light_and_dark() {
        for (width, visuals) in [
            (680., egui::Visuals::light()),
            (1240., egui::Visuals::dark()),
        ] {
            let ctx = egui::Context::default();
            ctx.set_visuals(visuals);
            let frame = |form: &mut Dialog, events| {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(width, 480.),
                        )),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        form.access_ui(ui);
                    },
                );
                out.textures_delta.clear();
                out.shapes
                    .into_iter()
                    .filter_map(|s| {
                        if let egui::Shape::Text(t) = s.shape {
                            let p = t.visual_bounding_rect().center();
                            if s.clip_rect.contains(p) {
                                return Some((t.galley.text().to_owned(), p));
                            }
                        }
                        None
                    })
                    .collect::<Vec<_>>()
            };
            for kind in ["USER", "ROLE"] {
                let mut form = Dialog::new("QA", kind, "TEST", false);
                let mut steps = vec![
                    ("External", "Use external authentication"),
                    ("Global", "Use global authentication"),
                    ("Password", "Repeat password"),
                    (
                        "Remove authentication",
                        if kind == "USER" {
                            "Disable direct sign-in"
                        } else {
                            "Allow grantees"
                        },
                    ),
                ];
                if kind == "USER" {
                    steps.extend([
                        ("Quota", "Limit"),
                        ("Default roles", "No complete list"),
                        ("Proxy", "Proxy user"),
                        ("Tablespaces", "Default tablespace"),
                        ("Clone settings", "New schema"),
                    ]);
                }
                if kind == "ROLE" {
                    steps.push(("Clone role", "New role"));
                }
                for (label, expected) in steps {
                    frame(&mut form, vec![]);
                    let controls = frame(&mut form, vec![]);
                    let pos = controls
                        .iter()
                        .find(|(text, _)| text == label)
                        .unwrap_or_else(|| panic!("{label} missing in {controls:?}"))
                        .1;
                    let pointer = |pressed| egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    };
                    frame(
                        &mut form,
                        vec![egui::Event::PointerMoved(pos), pointer(true)],
                    );
                    frame(&mut form, vec![pointer(false)]);
                    let visible = frame(&mut form, vec![]);
                    assert!(
                        visible.iter().any(|(s, _)| s.starts_with(expected)),
                        "{label} {visible:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn invalid_parameters_cannot_be_applied() {
        for (kind, name, params) in [
            ("USER", "SYS", vec!["DEFAULT"]),
            ("ROLE", "PUBLIC", vec![]),
            ("TABLE", "T", vec!["C", "NUMBER); DROP TABLE T"]),
            ("SCHEDULE", "S", vec!["garbage"]),
            ("WINDOW", "W", vec!["PLAN", "FREQ=HOURLY", "-1"]),
            ("SEQUENCE", "SEQ", vec!["1", "0"]),
            ("HIERARCHY", "H", vec!["D", "X", ""]),
            ("PROGRAM", "P", vec![]),
        ] {
            assert!(dialog(kind, name, true, &params).sql().is_none(), "{kind}");
        }
        assert!(drop_object_ddl("USER", r#""SYSTEM""#).is_none());
        assert!(drop_object_ddl("SOMETHING", "T").is_none());
        let mut f = dialog("PROGRAM", "P", true, &["BEGIN f('A'); END;"]);
        let before = f.sql().unwrap();
        assert!(before.contains("f(''A'')"));
        f.values[0].clear();
        assert!(f.sql().is_none());
    }

    #[test]
    fn object_fields_reject_unsafe_or_incomplete_values() {
        for (kind, create, values) in [
            ("CONSTRAINT", false, vec!["ENABLE; DROP"]),
            ("CONSTRAINT", true, vec!["T", "C", "FOREIGN KEY"]),
            ("QUEUE", false, vec!["-1"]),
            ("CLUSTER", false, vec!["100"]),
            ("MATERIALIZED VIEW LOG", true, vec![""]),
            ("RULE", true, vec!["", "comment"]),
            ("SCHEDULER GROUP", true, vec!["UNKNOWN", "test"]),
        ] {
            assert!(dialog(kind, "OBJ", create, &values).sql().is_none());
        }
        assert!(
            dialog("CONSTRAINT", "C'", false, &["DISABLE"])
                .sql()
                .unwrap()
                .contains("constraint_name='C'''")
        );
    }

    #[tokio::test]
    #[ignore = "Disposable VOAD_QA with AQ, Rules, Scheduler, Context, Library and Edition privileges"]
    async fn oracle_schema_objects44() -> anyhow::Result<()> {
        use anyhow::Context;
        let (app, _) = super::super::tests::make_app();
        let mut req = super::super::tests::oracle_request()?;
        assert_eq!(req.user, "VOAD_QA");
        req.read_only = false;
        let session = app.sessions.connect(req).await?;
        let live = app.sessions.get(&session.session_id).await?;
        let db = live.backend.as_ref();
        db.execute_statement(
            "CREATE TABLE V44_FACT (ID NUMBER PRIMARY KEY, VAL NUMBER)",
            1,
        )
        .await?;
        let mut drops = vec!["DROP TABLE V44_FACT PURGE".to_string()];
        let mut failures = vec![];
        for (kind, name, create, change) in [
            (
                "CONSTRAINT",
                "V44_UK",
                vec!["V44_FACT", "VAL", "UNIQUE"],
                vec!["DISABLE"],
            ),
            ("CLUSTER", "V44_CL", vec!["ID", "NUMBER"], vec!["12"]),
            ("CONTEXT", "V44_CTX", vec!["V44_PKG"], vec!["V44_PKG2"]),
            (
                "LIBRARY",
                "V44_LIB",
                vec!["/tmp/voad44.so"],
                vec!["/tmp/voad44b.so"],
            ),
            (
                "DIMENSION",
                "V44_DIM",
                vec!["V44_FACT", "ITEM", "ID"],
                vec![],
            ),
            ("QUEUE TABLE", "V44_QT", vec!["Single"], vec!["Updated"]),
            ("QUEUE", "V44_Q", vec!["V44_QT", "2"], vec!["3"]),
            (
                "MATERIALIZED VIEW LOG",
                "V44_FACT",
                vec!["PRIMARY KEY"],
                vec!["INCLUDING"],
            ),
            (
                "MATERIALIZED VIEW",
                "V44_MV",
                vec!["V44_FACT", "ID"],
                vec!["FORCE"],
            ),
            ("JOB CLASS", "V44_JC", vec!["Test"], vec!["Updated"]),
            (
                "SCHEDULER GROUP",
                "V44_GRP",
                vec!["DB_DEST", "Test"],
                vec!["LOCAL"],
            ),
            (
                "EVALUATION CONTEXT",
                "V44_EC",
                vec!["Test"],
                vec!["Updated"],
            ),
            ("RULE", "V44_RULE", vec!["1=1", "Test"], vec!["1=2"]),
            (
                "RULE SET",
                "V44_RS",
                vec!["V44_EC", "Test"],
                vec!["V44_RULE"],
            ),
            ("DATABASE LINK", "V44_LINK", vec!["V44_LOCAL"], vec![]),
            (
                "UNIFIED AUDIT POLICY",
                "V44_AUD",
                vec!["CREATE TABLE"],
                vec!["ALTER TABLE"],
            ),
            ("SQL TRANSLATION PROFILE", "V44_TP", vec![], vec!["FALSE"]),
            (
                "MATERIALIZED VIEW",
                "V44_MV2",
                vec!["V44_FACT", "ID"],
                vec![],
            ),
            (
                "REFRESH GROUP",
                "V44_RG",
                vec!["V44_MV", "360"],
                vec!["V44_MV2"],
            ),
            ("EDITION", "V44_ED", vec!["ORA$BASE"], vec![]),
        ] {
            let result:anyhow::Result<()>=async{
                let sql=dialog(kind,name,true,&create).sql().context("create dialog")?;
                db.execute_statement(&sql,1).await.with_context(||sql.clone())?;
                drops.push(super::super::schema_browser::browser_drop("VOAD_QA",kind,name).context("drop")?);
                let objects=db.list_objects("VOAD_QA",kind,Some(name)).await?;
                anyhow::ensure!(objects.iter().any(|o|o.name==name),"Created object missing from list");
                if !change.is_empty(){
                    let mut form=dialog(kind,name,false,&change);
                    let sql=form.sql().context("alter dialog")?;
                    db.execute_statement(&sql,1).await.with_context(||sql.clone())?;
                    if matches!(kind,"SCHEDULER GROUP"|"RULE SET"|"UNIFIED AUDIT POLICY"|"REFRESH GROUP"){
                        form.remove=true;
                        db.execute_statement(&form.sql().unwrap(),1).await?;
                    }
                    if kind=="CONSTRAINT" {
                        let rows=db.execute_statement("SELECT status FROM user_constraints WHERE constraint_name='V44_UK'",1).await?.rows;
                        anyhow::ensure!(rows[0][0]=="DISABLED");
                        form.values[0]="ENABLE VALIDATE".into();
                        db.execute_statement(&form.sql().unwrap(),1).await?;
                    }
                }
                Ok(())
            }.await;
            if let Err(e) = result {
                failures.push(format!("{kind} {e:#}"));
            }
        }
        for ddl in drops.iter().rev() {
            if let Err(e) = db.execute_statement(ddl, 1).await {
                failures.push(format!("{ddl} {e:#}"));
            }
        }
        anyhow::ensure!(failures.is_empty(), "{}", failures.join("\n"));
        Ok(())
    }

    #[tokio::test]
    #[ignore = "Disposable XE with VOAD_QA, CREATE USER, CREATE ROLE, MANAGE SCHEDULER and analytic privileges"]
    async fn oracle_schema_managed_roundtrip() -> anyhow::Result<()> {
        use anyhow::Context;
        let (app, _) = super::super::tests::make_app();
        let mut req = super::super::tests::oracle_request()?;
        assert_eq!(req.user, "VOAD_QA");
        req.read_only = false;
        let session = app.sessions.connect(req).await?;
        let live = app.sessions.get(&session.session_id).await?;
        let db = live.backend.as_ref();
        let mut drops = vec![];
        let result = async {
            for (kind, name, params, change) in [
                ("USER", "V43_SCHEMA", vec!["DEFAULT"], vec!["DEFAULT"]),
                ("ROLE", "V43_ROLE", vec![], vec![]),
                (
                    "TABLE",
                    "V43_FACT",
                    vec!["CITY_ID", "NUMBER"],
                    vec!["REGION_ID", "NUMBER"],
                ),
                ("INDEX", "V43_IX", vec!["V43_FACT", "CITY_ID"], vec![]),
                ("TYPE","V43_T",vec!["FIELD_A","NUMBER"],vec!["FIELD_B","DATE"]),
                ("PROFILE","V43_PROF",vec!["3"],vec!["4"]),
                ("JOB CLASS","V43_CLASS",vec!["VOAD test"],vec![]),
                ("MATERIALIZED VIEW","V43_MV",vec!["V43_FACT","CITY_ID"],vec![]),
                ("DIRECTORY","V43_DIR",vec!["/tmp/voad43"],vec!["/tmp/voad43b"]),
                ("PROCEDURE","V43_PROC",vec!["AS BEGIN NULL; END;"],vec!["AS BEGIN NULL; NULL; END;"]),
                ("FUNCTION","V43_FUNC",vec!["RETURN NUMBER AS BEGIN RETURN 1; END;"],vec!["RETURN NUMBER AS BEGIN RETURN 2; END;"]),
                ("PACKAGE","V43_PKG",vec!["AS PROCEDURE RUN; END;"],vec![]),
                ("PACKAGE BODY","V43_PKG",vec!["AS PROCEDURE RUN IS BEGIN NULL; END; END;"],vec![]),
                ("TRIGGER","V43_TRIG",vec!["BEFORE INSERT ON V43_FACT BEGIN NULL; END;"],vec![]),
                ("SEQUENCE", "V43_SEQ", vec!["1", "1"], vec!["2"]),
                (
                    "SYNONYM",
                    "V43_SYN",
                    vec!["VOAD_QA", "V43_FACT"],
                    vec!["VOAD_QA", "VOAD_RELEASE_TEST"],
                ),
                (
                    "VIEW",
                    "V43_VIEW",
                    vec!["V43_FACT", "CITY_ID"],
                    vec!["V43_FACT", "REGION_ID"],
                ),
                (
                    "SCHEDULE",
                    "V43_CAL",
                    vec!["FREQ=DAILY"],
                    vec!["FREQ=HOURLY"],
                ),
                (
                    "SCHEDULER JOB",
                    "V43_JOB",
                    vec!["BEGIN NULL; END;", "FREQ=DAILY"],
                    vec!["FREQ=HOURLY"],
                ),
                (
                    "PROGRAM",
                    "V43_PROGRAM",
                    vec!["BEGIN NULL; END;"],
                    vec!["BEGIN NULL; NULL; END;"],
                ),
                (
                    "WINDOW",
                    "V43_WIN",
                    vec![
                        "DEFAULT_MAINTENANCE_PLAN",
                        "FREQ=YEARLY;BYMONTH=3;BYMONTHDAY=7",
                        "1",
                    ],
                    vec![],
                ),
                ("WINDOW GROUP", "V43_GROUP", vec![], vec!["V43_WIN"]),
                (
                    "ATTRIBUTE DIMENSION",
                    "V43_DIM",
                    vec!["V43_FACT", "CITY_ID", "REGION_ID", "CITY", "REGION"],
                    vec![],
                ),
                (
                    "HIERARCHY",
                    "V43_HIER",
                    vec!["V43_DIM", "CITY", "REGION"],
                    vec![],
                ),
                (
                    "ANALYTIC VIEW",
                    "V43_AV",
                    vec![
                        "V43_FACT",
                        "V43_DIM",
                        "CITY_ID",
                        "CITY_ID",
                        "V43_HIER",
                        "SALES",
                        "REGION_ID",
                    ],
                    vec![],
                ),
            ] {
                let sql = dialog(kind, name, true, &params).sql().unwrap();
                db.execute_statement(&sql, 1)
                    .await
                    .with_context(|| sql.clone())?;
                drops.push(
                    drop_object_ddl(
                        kind,
                        &super::super::schema_browser::browser_object_name("VOAD_QA", kind, name),
                    )
                    .unwrap(),
                );
                if !change.is_empty() || kind=="INDEX" {
                    let mut form = dialog(kind, name, false, &change);
                    let sql = form.sql().unwrap();
                    db.execute_statement(&sql, 1)
                        .await
                        .with_context(|| sql.clone())?;
                    if kind == "WINDOW GROUP" {
                        form.remove = true;
                        db.execute_statement(&form.sql().unwrap(), 1).await?;
                    }
                }
                if matches!(kind,"FUNCTION"|"PROCEDURE"|"PACKAGE"|"PACKAGE BODY"|"TYPE"|"TRIGGER"){
                    let validity=db.execute_statement(&format!("SELECT status FROM user_objects WHERE object_name='{name}' AND object_type='{kind}'"),1).await?;
                    anyhow::ensure!(validity.rows.first().is_some_and(|row|row[0]=="VALID"),"{kind} failed to compile");
                }
                if matches!(kind, "SCHEDULE" | "SCHEDULER JOB" | "WINDOW") {
                    let (_,catalog)=crate::db::schema_catalog::catalog("VOAD_QA",kind,name);
                    let info=db.execute_statement(&catalog,1).await.with_context(||kind)?;
                    anyhow::ensure!(info.rows.len()==1,"Missing {kind} info");
                    let times =
                        crate::db::oracle_thin::schema::calendar(kind, "VOAD_QA", name).unwrap();
                    let rows = db
                        .execute_statement(&times, 20)
                        .await
                        .with_context(|| kind)?
                        .rows;
                    anyhow::ensure!(
                        rows.len() == 10 && rows[0][0] != rows[1][0],
                        "{kind} calendar {rows:?}"
                    );
                    if kind != "WINDOW" {
                        let d = db.get_browser_detail("VOAD_QA", kind, name).await?;
                        let tab = d
                            .tabs
                            .iter()
                            .find(|t| t.tab_id.ends_with("run_times"))
                            .unwrap();
                        anyhow::ensure!(tab.rows.len() == 10, "{kind} {:?}", tab.text);
                    }
                }
                if matches!(kind, "HIERARCHY" | "ATTRIBUTE DIMENSION" | "ANALYTIC VIEW") {
                    db.execute_statement(&format!("ALTER {kind} {name} COMPILE"), 1)
                        .await?;
                    let valid = db
                        .execute_statement(
                            &format!("SELECT status FROM user_objects WHERE object_name='{name}'"),
                            1,
                        )
                        .await?;
                    anyhow::ensure!(valid.rows[0][0] == "VALID", "{kind} invalid");
                    for action in
                        super::super::schema_actions::object_actions("VOAD_QA", kind, name)
                    {
                        if let super::super::schema_actions::Action::Query(label, sql) = action {
                            let rows = db
                                .execute_statement(&sql, 20)
                                .await
                                .with_context(|| sql.clone())?
                                .rows;
                            if matches!(label, "Levels" | "Attributes" | "Base measures") {
                                anyhow::ensure!(!rows.is_empty(), "{label}");
                            }
                        }
                    }
                }
            }
            Ok::<_, anyhow::Error>(())
        }
        .await;
        let mut errors = vec![];
        for sql in drops.into_iter().rev() {
            if let Err(e) = db.execute_statement(&sql, 1).await {
                errors.push(format!("{sql} {e:#}"));
            }
        }
        anyhow::ensure!(errors.is_empty(), "Cleanup {errors:?}, result {result:?}");
        result
    }
    #[test]
    fn ddl46_guards_and_preview() {
        let mut p = dialog("SQL PROFILE", "DEMO", false, &["Unchanged"]);
        p.extra.description = "Sample".into();
        assert!(p.sql().is_none());
        p.licensed = true;
        p.extra.rename = "DEMO_NEW".into();
        assert!(p.sql().unwrap().contains("DEMO_NEW"));
        let mut w = dialog("WINDOW", "TEST", false, &["60"]);
        w.extra.seconds = true;
        w.extra.force = true;
        assert!(w.sql().unwrap().contains("'SECOND'),force=>TRUE"));
        w.extra.default_duration = true;
        assert!(w.sql().unwrap().contains("duration=>NULL"));
        for n in ["SYSTEM", "TEMP", "USERS", "UNDO02", "SYSAUX"] {
            assert!(drop_sql("TABLESPACE", n).is_none());
        }
        assert!(drop_sql("RESOURCE PLAN", "DEFAULT_PLAN").is_none());
        assert!(
            drop_sql("RESOURCE PLAN", "QA")
                .unwrap()
                .contains("CLEAR_PENDING_AREA")
        );
        assert!(drop_sql("SQL PROFILE", "A'B").unwrap().contains("A''B"));
        assert!(
            dialog("RESOURCE PLAN", "P", false, &["GROUP1", "101"])
                .sql()
                .is_none()
        );
        let mut plan = dialog("RESOURCE PLAN", "P", true, &["Example"]);
        plan.extra.groups = vec![("GROUP1".into(), "82".into())];
        assert!(plan.sql().unwrap().contains("18"));
        plan.extra.groups.push(("GROUP2".into(), "40".into()));
        assert!(plan.sql().is_none());
        let mut link = dialog(
            "DATABASE LINK",
            "QA.EXAMPLE",
            false,
            &["QA", "sensitive", "sensitive"],
        );
        assert!(!link.sql().unwrap().contains("sensitive"));
        assert!(link.build(true).unwrap().contains("sensitive"));
        link.values[2].clear();
        assert!(link.sql().is_none());
        let mut x = dialog("XML SCHEMA", "v46.xsd", true, &[]);
        x.extra.import = true;
        x.extra.xml = "<xml/>".into();
        assert!(x.sql().is_none());
        x.extra.xml=r#"<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema"><xs:include schemaLocation="a"/></xs:schema>"#.into();
        assert!(x.sql().is_none());
        let mut h = dialog("HIERARCHY", "H", false, &["D", "L1", "L2"]);
        h.extra.levels.push(("L3".into(), String::new()));
        assert!(h.sql().unwrap().contains("CHILD OF \"L3\""));
        h.extra.levels.push(("L2".into(), String::new()));
        assert!(h.sql().is_none());
        let mut schedule = dialog("SCHEDULE", "SC", true, &[""]);
        schedule.extra.event = true;
        assert!(schedule.sql().is_none());
        schedule.extra.queue = "QA_Q".into();
        schedule.extra.condition = "tab.user_data.id > 0".into();
        assert!(schedule.sql().unwrap().contains("CREATE_EVENT_SCHEDULE"));
    }

    #[tokio::test]
    #[ignore = "Disposable XE with DBA grants and Oracle-managed lab path"]
    async fn oracle_schema_advanced46() -> anyhow::Result<()> {
        use anyhow::Context;
        let (app, _) = super::super::tests::make_app();
        let mut req = super::super::tests::oracle_request()?;
        assert_eq!(req.user, "VOAD_QA");
        req.read_only = false;
        let session = app.sessions.connect(req).await?;
        let live = app.sessions.get(&session.session_id).await?;
        let db = live.backend.as_ref();
        let prefix = format!("/opt/oracle/oradata/XE/XEPDB1/v46_{}", std::process::id());
        let p1 = format!("{prefix}_1.dbf");
        let p2 = format!("{prefix}_2.dbf");
        let mut x = dialog("XML SCHEMA", "v46.xsd", true, &[]);
        x.extra.import = true;
        x.extra.xml = format!(
            r#"<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema"><!--{}--><xs:element name="v46" type="xs:string"/></xs:schema>"#,
            "abcé".repeat(1000)
        );
        let mut d = dialog(
            "ATTRIBUTE DIMENSION",
            "V46_D",
            true,
            &["V46_FACT", "A", "B", "LA", "LB"],
        );
        d.extra.levels.push(("LC".into(), "C".into()));
        d.extra.attributes.push(("LABEL".into(), "LA".into()));
        let mut h = dialog("HIERARCHY", "V46_H", true, &["V46_D", "LA", "LB"]);
        h.extra.levels.push(("LC".into(), String::new()));
        let mut av = dialog(
            "ANALYTIC VIEW",
            "V46_AV",
            true,
            &["V46_FACT", "V46_D", "A", "A", "V46_H", "TOTAL_X", "X"],
        );
        av.extra.aggregate = "SUM".into();
        av.extra
            .measures
            .push(("TWICE_X".into(), "TOTAL_X * 2".into()));
        let mut clean = vec![];
        let mut failures = vec![];
        for mut form in [
            dialog("TABLESPACE", "V46_SPACE", true, &[&p1, "4"]),
            dialog(
                "TABLESPACE",
                "V46_SPACE",
                false,
                &["Add datafile", &p2, "4"],
            ),
            dialog(
                "TABLESPACE",
                "V46_SPACE",
                false,
                &["Resize datafile", &p1, "6"],
            ),
            dialog("TRANSFORM", "V46_X", true, &["T45_A", "T45_B"]),
            dialog("TRANSFORM", "V46_X", false, &["ID", "source.user_data.ID"]),
            dialog(
                "SCHEDULE",
                "V46_S",
                true,
                &["FREQ=MONTHLY;BYDAY=FRI;BYSETPOS=-1"],
            ),
            {
                let mut f = dialog("SCHEDULER JOB", "V46_JOB", true, &["BEGIN NULL; END;", ""]);
                f.extra.schedule = "V46_S".into();
                f.extra.max_runs = "3".into();
                f.extra.job_priority = "4".into();
                f.extra.restartable = true;
                f
            },
            x,
            d,
            h,
            av,
        ] {
            if form.kind == "ATTRIBUTE DIMENSION" {
                db.execute_statement(
                    "CREATE TABLE V46_FACT(A NUMBER PRIMARY KEY,B NUMBER,C NUMBER,X NUMBER,LABEL VARCHAR2(30))",
                    1,
                )
                .await?;
                clean.push("DROP TABLE V46_FACT PURGE".to_string());
            }
            let sql = form
                .sql()
                .with_context(|| format!("invalid {}", form.kind))?;
            if let Err(err) = db.execute_statement(&sql, 1).await {
                failures.push(format!("{}: {err:#}", form.kind));
                continue;
            }
            if form.create {
                clean.push(
                    super::super::schema_browser::browser_drop("VOAD_QA", &form.kind, &form.name)
                        .context("drop")?,
                );
            }
            if matches!(
                form.kind.as_str(),
                "ATTRIBUTE DIMENSION" | "HIERARCHY" | "ANALYTIC VIEW"
            ) {
                form.create = false;
                let sql = form.sql().context("replace")?;
                if let Err(err) = db.execute_statement(&sql, 1).await {
                    failures.push(format!("{sql}: {err:#}"));
                }
            }
        }
        for sql in clean.into_iter().rev() {
            if let Err(err) = db.execute_statement(&sql, 1).await {
                failures.push(format!("{sql}: {err:#}"));
            }
        }
        anyhow::ensure!(failures.is_empty(), "{failures:?}");
        Ok(())
    }
    #[tokio::test]
    #[ignore = "Disposable XE with AQ administration only"]
    async fn oracle_schema_event46() -> anyhow::Result<()> {
        let (app, _) = super::super::tests::make_app();
        let mut req = super::super::tests::oracle_request()?;
        assert_eq!(req.user, "VOAD_QA");
        req.read_only = false;
        let session = app.sessions.connect(req).await?;
        let live = app.sessions.get(&session.session_id).await?;
        let db = live.backend.as_ref();
        db.execute_statement("BEGIN dbms_aqadm.create_queue_table(queue_table=>'V46_EVT_QT',queue_payload_type=>'VOAD_QA.T45_A',multiple_consumers=>true); END;",1).await?;
        let result=async{
            db.execute_statement("BEGIN dbms_aqadm.create_queue(queue_name=>'V46_EVT_Q',queue_table=>'V46_EVT_QT'); dbms_aqadm.start_queue(queue_name=>'V46_EVT_Q'); END;",1).await?;
            let mut f=dialog("SCHEDULE","V46_EVENT",true,&[""]);
            f.extra.event=true;
            f.extra.queue="V46_EVT_Q".into();
            f.extra.condition="tab.user_data.id > 0".into();
            db.execute_statement(&f.sql().unwrap(),1).await?;
            let result=db.execute_statement("SELECT schedule_name FROM user_scheduler_schedules WHERE schedule_name='V46_EVENT' AND schedule_type='EVENT'",1).await;
            db.execute_statement("BEGIN dbms_scheduler.drop_schedule('V46_EVENT'); END;",1).await?;
            anyhow::ensure!(result?.rows.len()==1,"Event schedule missing");
            Ok::<(),anyhow::Error>(())
        }.await;
        db.execute_statement(
            "BEGIN dbms_aqadm.drop_queue_table(queue_table=>'V46_EVT_QT',force=>true); END;",
            1,
        )
        .await?;
        result
    }
}
