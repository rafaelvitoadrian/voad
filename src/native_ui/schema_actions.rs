use crate::db::{sql_identifier, sql_literal};
use serde_json::Value;

pub(super) enum Action {
    Query(&'static str, String),
    Execute(&'static str, String),
}

fn literal(text: &str) -> String {
    sql_literal(&Value::String(text.into()))
}

pub(super) fn object_actions(owner: &str, kind: &str, name: &str) -> Vec<Action> {
    let (label, sql) = crate::db::schema_catalog::catalog(owner, kind, name);
    let kind_literal = literal(kind);
    let target = format!("{}.{}", sql_identifier(owner), sql_identifier(name));
    let global = sql_identifier(name);
    let raw_name = name;
    let owner = literal(owner);
    let name = literal(name);
    let query = |label, view, owner_column: &str, name_column: &str| {
        Action::Query(
            label,
            crate::db::schema_catalog::query(&owner, &name, view, owner_column, name_column),
        )
    };
    let mut actions = vec![Action::Query(label, sql)];
    let errors = || {
        Action::Query(
            "Compilation errors",
            format!(
                "SELECT * FROM ALL_ERRORS WHERE OWNER={owner} AND NAME={name} AND TYPE={kind_literal} ORDER BY sequence"
            ),
        )
    };
    match kind {
        "TYPE" | "TYPE BODY" => {
            for (label, part) in [
                ("Compile Specification", "SPECIFICATION"),
                ("Compile Body", "BODY"),
            ] {
                if (part == "BODY") == (kind == "TYPE BODY") {
                    continue;
                }
                actions.push(Action::Execute(
                    label,
                    format!("ALTER TYPE {target} COMPILE {part}"),
                ));
            }
        }
        "INDEX" => {
            for (label, verb) in [
                ("Monitor Usage", "MONITORING"),
                ("Stop Monitoring", "NOMONITORING"),
            ] {
                actions.push(Action::Execute(
                    label,
                    format!("ALTER INDEX {target} {verb} USAGE"),
                ));
            }
        }
        "USER"
            if !matches!(raw_name, "SYS" | "SYSTEM" | "PUBLIC") && !raw_name.starts_with("C##") =>
        {
            for (label, verb) in [
                ("Lock Account", "ACCOUNT LOCK"),
                ("Unlock Account", "ACCOUNT UNLOCK"),
                ("Expire Account", "PASSWORD EXPIRE"),
            ] {
                let ddl = literal(&format!("ALTER USER {global} {verb}"));
                actions.push(Action::Execute(
                    label,
                    format!(
                        "BEGIN
  IF SYS_CONTEXT('USERENV','SESSION_USER') = {name} THEN
    RAISE_APPLICATION_ERROR(-20002, 'Cannot change the signed-in account here.');
  END IF;
  EXECUTE IMMEDIATE {ddl};
END;"
                    ),
                ));
            }
        }
        "TABLESPACE" if !matches!(raw_name, "SYSTEM" | "SYSAUX") => {
            actions.push(Action::Execute(
                "Coalesce",
                format!("ALTER TABLESPACE {global} COALESCE"),
            ));
        }
        "REFRESH GROUP" => {
            actions.push(Action::Execute(
                "Refresh Group",
                format!(
                    "BEGIN DBMS_REFRESH.REFRESH(name => {}); END;",
                    literal(&target)
                ),
            ));
        }
        "MATERIALIZED VIEW" => {
            actions.push(Action::Execute(
                "Refresh Materialized View",
                format!(
                    "BEGIN DBMS_MVIEW.REFRESH(list => {}); END;",
                    literal(&target)
                ),
            ));
        }
        "JOB" => {
            if let Ok(number) = raw_name.parse::<u64>() {
                for (label, broken) in [("Offline", "TRUE"), ("Online", "FALSE")] {
                    actions.push(Action::Execute(
                        label,
                        format!("BEGIN DBMS_JOB.BROKEN(job => {number}, broken => {broken}); END;"),
                    ));
                }
                actions.push(Action::Execute(
                    "Run Job",
                    format!("BEGIN DBMS_JOB.RUN(job => {number}); END;"),
                ));
            }
        }
        "JAVA SOURCE" => actions.push(Action::Execute(
            "Compile",
            format!("ALTER JAVA SOURCE {target} COMPILE"),
        )),
        "JAVA CLASS" => actions.push(Action::Execute(
            "Resolve",
            format!("ALTER JAVA CLASS {target} RESOLVE"),
        )),
        _ => {}
    }
    if matches!(kind, "PROGRAM" | "SCHEDULER JOB") {
        let labels = if kind == "PROGRAM" {
            [("Enable Program", "ENABLE"), ("Disable Program", "DISABLE")]
        } else {
            [("Enable Job", "ENABLE"), ("Disable Job", "DISABLE")]
        };
        for (label, verb) in labels {
            actions.push(Action::Execute(
                label,
                format!(
                    "BEGIN DBMS_SCHEDULER.{verb}(name => {}); END;",
                    literal(&target)
                ),
            ));
        }
    }
    if kind == "SCHEDULER JOB" {
        for (label, call) in [
            (
                "Run Job",
                "RUN_JOB(job_name => {}, use_current_session => FALSE)",
            ),
            ("Stop Job", "STOP_JOB(job_name => {}, force => FALSE)"),
        ] {
            actions.push(Action::Execute(
                label,
                format!(
                    "BEGIN DBMS_SCHEDULER.{}; END;",
                    call.replace("{}", &literal(&target))
                ),
            ));
        }
    }
    if matches!(kind, "WINDOW" | "WINDOW GROUP") {
        for (label, verb) in [("Enable", "ENABLE"), ("Disable", "DISABLE")] {
            actions.push(Action::Execute(
                label,
                format!(
                    "BEGIN DBMS_SCHEDULER.{verb}(name => {}); END;",
                    literal(&target)
                ),
            ));
        }
    }
    if kind == "WINDOW" {
        if let Some(sql) = crate::db::oracle_thin::schema::calendar(kind, "SYS", raw_name) {
            actions.push(Action::Query("Run Times", sql));
        }
        actions.push(Action::Execute(
            "Close Window",
            format!(
                "BEGIN DBMS_SCHEDULER.CLOSE_WINDOW(window_name => {}); END;",
                literal(&global)
            ),
        ));
    }
    for (label, view, col) in match kind {
        "ANALYTIC VIEW" => vec![
            (
                "Calculated measures",
                "ALL_ANALYTIC_VIEW_CALC_MEAS",
                "ANALYTIC_VIEW_NAME",
            ),
            (
                "Base measures",
                "ALL_ANALYTIC_VIEW_BASE_MEAS",
                "ANALYTIC_VIEW_NAME",
            ),
        ],
        "HIERARCHY" => vec![
            ("Levels", "ALL_HIER_LEVELS", "HIER_NAME"),
            ("Level attributes", "ALL_HIER_LEVEL_ID_ATTRS", "HIER_NAME"),
        ],
        "ATTRIBUTE DIMENSION" => vec![
            ("Attributes", "ALL_ATTRIBUTE_DIM_ATTRS", "DIMENSION_NAME"),
            ("Levels", "ALL_ATTRIBUTE_DIM_LEVELS", "DIMENSION_NAME"),
        ],
        _ => vec![],
    } {
        actions.push(query(label, view, "OWNER", col));
    }
    if kind == "QUEUE" {
        for (label, verb, enqueue, dequeue) in [
            ("Start Enqueue", "START_QUEUE", "TRUE", "FALSE"),
            ("Stop Enqueue", "STOP_QUEUE", "TRUE", "FALSE"),
            ("Start Dequeue", "START_QUEUE", "FALSE", "TRUE"),
            ("Stop Dequeue", "STOP_QUEUE", "FALSE", "TRUE"),
        ] {
            let wait = if verb == "STOP_QUEUE" {
                ", wait => FALSE"
            } else {
                ""
            };
            actions.push(Action::Execute(label,format!("BEGIN DBMS_AQADM.{verb}(queue_name => {}, enqueue => {enqueue}, dequeue => {dequeue}{wait}); END;",literal(&target))));
        }
    }
    match kind {
        "TABLE" | "VIEW" | "MATERIALIZED VIEW" => {
            // DATA_DEFAULT is LONG; keep this metadata grid on supported scalar fields.
            actions.push(Action::Query("Columns", format!(
                "SELECT COLUMN_ID, COLUMN_NAME, DATA_TYPE, DATA_LENGTH, DATA_PRECISION, DATA_SCALE, NULLABLE, CHAR_LENGTH, CHAR_USED, HIDDEN_COLUMN, VIRTUAL_COLUMN, IDENTITY_COLUMN\nFROM ALL_TAB_COLS\nWHERE OWNER = {owner} AND TABLE_NAME = {name}\nORDER BY INTERNAL_COLUMN_ID"
            )));
            actions.push(query(
                "Constraints",
                "ALL_CONSTRAINTS",
                "OWNER",
                "TABLE_NAME",
            ));
            actions.push(query(
                "Triggers",
                "ALL_TRIGGERS",
                "TABLE_OWNER",
                "TABLE_NAME",
            ));
            actions.push(query(
                "Object grants",
                "ALL_TAB_PRIVS",
                "TABLE_SCHEMA",
                "TABLE_NAME",
            ));
            if kind != "VIEW" {
                actions.push(query("Indexes", "ALL_INDEXES", "TABLE_OWNER", "TABLE_NAME"));
                actions.push(query(
                    "Partitions",
                    "ALL_TAB_PARTITIONS",
                    "TABLE_OWNER",
                    "TABLE_NAME",
                ));
                actions.push(query(
                    "Table statistics",
                    "ALL_TAB_STATISTICS",
                    "OWNER",
                    "TABLE_NAME",
                ));
            }
        }
        "INDEX" => {
            actions.push(query(
                "Index columns",
                "ALL_IND_COLUMNS",
                "INDEX_OWNER",
                "INDEX_NAME",
            ));
            actions.push(query(
                "Index partitions",
                "ALL_IND_PARTITIONS",
                "INDEX_OWNER",
                "INDEX_NAME",
            ));
            actions.push(Action::Execute(
                "Rebuild Index",
                format!("ALTER INDEX {target} REBUILD"),
            ));
        }
        "PACKAGE" | "PROCEDURE" | "FUNCTION" => {
            actions.push(query(
                "Arguments",
                "ALL_ARGUMENTS",
                "OWNER",
                if kind == "PACKAGE" {
                    "PACKAGE_NAME"
                } else {
                    "OBJECT_NAME"
                },
            ));
            actions.push(errors());
            if kind == "PACKAGE" {
                actions.push(Action::Execute(
                    "Compile Specification",
                    format!("ALTER PACKAGE {target} COMPILE SPECIFICATION"),
                ));
                actions.push(Action::Execute(
                    "Compile Body",
                    format!("ALTER PACKAGE {target} COMPILE BODY"),
                ));
            } else {
                actions.push(Action::Execute(
                    "Compile With Debug",
                    format!("ALTER {kind} {target} COMPILE DEBUG"),
                ));
            }
        }
        "PACKAGE BODY" | "TYPE BODY" | "JAVA SOURCE" => actions.push(errors()),
        "TRIGGER" => {
            actions.push(query(
                "Trigger columns",
                "ALL_TRIGGER_COLS",
                "TRIGGER_OWNER",
                "TRIGGER_NAME",
            ));
            actions.push(errors());
            for transition in ["Enable Trigger", "Disable Trigger"] {
                let verb = if transition == "Enable Trigger" {
                    "ENABLE"
                } else {
                    "DISABLE"
                };
                actions.push(Action::Execute(
                    transition,
                    format!("ALTER TRIGGER {target} {verb}"),
                ));
            }
        }
        "USER" | "ROLE" => {
            for (caption, view, columns) in [
                (
                    "Inherited system privileges",
                    "DBA_SYS_PRIVS",
                    "p.privilege",
                ),
                (
                    "Inherited object privileges",
                    "DBA_TAB_PRIVS",
                    "p.owner,p.table_name,p.privilege",
                ),
                (
                    "Inherited column privileges",
                    "DBA_COL_PRIVS",
                    "p.owner,p.table_name,p.column_name,p.privilege",
                ),
            ] {
                actions.push(Action::Query(caption,format!("SELECT DISTINCT p.grantee AS via_role,{columns} FROM {view} p
                    WHERE p.grantee IN (SELECT granted_role FROM dba_role_privs START WITH grantee={name}
                    CONNECT BY NOCYCLE PRIOR granted_role=grantee) ORDER BY 1,2")));
            }
            actions.push(query("Role grants", "DBA_ROLE_PRIVS", "", "GRANTEE"));
            actions.push(query("System privileges", "DBA_SYS_PRIVS", "", "GRANTEE"));
            actions.push(query("Object privileges", "DBA_TAB_PRIVS", "", "GRANTEE"));
            if kind == "ROLE" {
                actions.push(query("Granted To", "DBA_ROLE_PRIVS", "", "GRANTED_ROLE"));
            }
            if kind == "USER" {
                actions.push(query("Tablespace quotas", "DBA_TS_QUOTAS", "", "USERNAME"));
            }
        }
        "TABLESPACE" => {
            actions.push(query("Datafiles", "DBA_DATA_FILES", "", "TABLESPACE_NAME"));
            actions.push(query("Free space", "DBA_FREE_SPACE", "", "TABLESPACE_NAME"));
        }
        "TYPE" => {
            actions.push(query("Attributes", "ALL_TYPE_ATTRS", "OWNER", "TYPE_NAME"));
            actions.push(query("Methods", "ALL_TYPE_METHODS", "OWNER", "TYPE_NAME"));
        }
        "SCHEDULER JOB" => actions.push(query(
            "Execution History",
            "ALL_SCHEDULER_JOB_RUN_DETAILS",
            "OWNER",
            "JOB_NAME",
        )),
        "PROGRAM" => actions.push(query(
            "Program arguments",
            "ALL_SCHEDULER_PROGRAM_ARGS",
            "OWNER",
            "PROGRAM_NAME",
        )),
        "QUEUE TABLE" => actions.push(query("Queues", "ALL_QUEUES", "OWNER", "QUEUE_TABLE")),
        _ => {}
    }
    if matches!(
        kind,
        "TABLE"
            | "VIEW"
            | "MATERIALIZED VIEW"
            | "PROCEDURE"
            | "FUNCTION"
            | "PACKAGE"
            | "PACKAGE BODY"
            | "TYPE"
            | "TYPE BODY"
            | "TRIGGER"
            | "SYNONYM"
            | "SEQUENCE"
    ) {
        actions.push(Action::Query("Used By", format!(
            "SELECT OWNER, NAME, TYPE, DEPENDENCY_TYPE\n  FROM ALL_DEPENDENCIES\n WHERE REFERENCED_OWNER = {owner} AND REFERENCED_NAME = {name} AND REFERENCED_TYPE = {kind_literal};")));
    }
    actions
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore = "requires disposable VOAD_TEST_ORACLE XE 21c and VOAD_RELEASE_TEST"]
    async fn oracle_inspect_catalog_result_shapes_and_table_key() -> anyhow::Result<()> {
        use anyhow::Context as _;
        let (app, _) = super::super::tests::make_app();
        let mut req = super::super::tests::oracle_request()?;
        req.read_only = true;
        let owner = req.user.clone();
        let info = app.sessions.connect(req).await?;
        let session = app.sessions.get(&info.session_id).await?;
        let db = &session.backend;
        let mut total = 0;
        let mut checked_pk = false;
        let mut errors = vec![];
        for &kind in super::super::ALL_55_OBJECT_TYPES {
            let objects = db
                .list_objects(&owner, kind, Some("VOAD"))
                .await
                .with_context(|| format!("list {kind}"))?;
            let target = objects
                .iter()
                .find(|o| o.name == "VOAD_RELEASE_TEST")
                .or_else(|| objects.first());
            let name = target.map_or("VOAD_ABSENT_QA", |o| o.name.as_str());
            let mut counts = Vec::new();
            for action in object_actions(&owner, kind, name) {
                let Action::Query(label, sql) = action else {
                    continue;
                };
                total += 1;
                let grid = match db.execute_statement(&sql, 500).await {
                    Ok(grid) => grid,
                    Err(e) => {
                        errors.push(format!("{kind} / {label}: {e:#}"));
                        counts.push("error".into());
                        continue;
                    }
                };
                assert!(!grid.columns.is_empty(), "{kind} / {label}");
                if kind == "TABLE" && label == "Constraints" {
                    assert_eq!(name, "VOAD_RELEASE_TEST");
                    let idx = grid
                        .columns
                        .iter()
                        .position(|c| c.name == "CONSTRAINT_TYPE")
                        .unwrap();
                    assert!(
                        grid.rows.iter().any(|row| row[idx] == "P"),
                        "missing primary key"
                    );
                    checked_pk = true;
                }
                counts.push(grid.rows.len().to_string());
            }
            println!("\nINSPECT\t{kind}\t{}\t{}", objects.len(), counts.join("|"));
        }
        app.sessions.disconnect(&info.session_id).await?;
        assert!(errors.is_empty(), "{errors:?}");
        assert!(checked_pk);
        println!("Verified {total} read-only Inspect queries");
        Ok(())
    }

    #[test]
    fn scalar_inspections_keep_the_correct_filter_and_exclude_unsupported_values() {
        for (kind, label, key, forbidden) in [
            ("TABLE", "Constraints", "TABLE_NAME", "SEARCH_CONDITION"),
            ("VIEW", "Constraints", "TABLE_NAME", "SEARCH_CONDITION"),
            (
                "MATERIALIZED VIEW",
                "Constraints",
                "TABLE_NAME",
                "SEARCH_CONDITION",
            ),
            (
                "CONSTRAINT",
                "Catalog properties",
                "CONSTRAINT_NAME",
                "SEARCH_CONDITION",
            ),
            (
                "PROGRAM",
                "Program arguments",
                "PROGRAM_NAME",
                "DEFAULT_ANYDATA_VALUE",
            ),
            (
                "RULE",
                "Catalog properties",
                "RULE_NAME",
                "RULE_ACTION_CONTEXT",
            ),
            ("XML SCHEMA", "Catalog properties", "SCHEMA_URL", "SCHEMA"),
            (
                "HIERARCHY",
                "Catalog properties",
                "HIER_NAME",
                "HIERARCHY_NAME",
            ),
        ] {
            let sql = object_actions("My'Owner", kind, "My'Name")
                .into_iter()
                .find_map(|a| match a {
                    Action::Query(title, sql) if title == label => Some(sql),
                    _ => None,
                })
                .unwrap();
            assert!(sql.contains("= 'My''Owner' AND "));
            assert!(sql.ends_with(&format!("{key} = 'My''Name';")));
            if kind != "HIERARCHY" {
                let fields = sql.strip_prefix("SELECT ").unwrap().lines().next().unwrap();
                assert!(!fields.split(", ").any(|f| f == "*" || f == forbidden));
            }
        }
    }

    #[test]
    fn every_browser_type_has_a_read_only_catalog_action_and_specific_ddl_is_quoted() {
        for kind in super::super::ALL_55_OBJECT_TYPES {
            assert!(matches!(object_actions("D'Angelo", kind, "Object").first(),
                Some(Action::Query(_, sql)) if sql.starts_with("SELECT ")));
        }
        for (kind, name) in [
            ("JOB", "3; DELETE"),
            ("USER", "SYS"),
            ("USER", "SYSTEM"),
            ("USER", "C##ADMIN"),
            ("TABLESPACE", "SYSAUX"),
        ] {
            assert!(
                !object_actions("HR", kind, name)
                    .iter()
                    .any(|a| matches!(a, Action::Execute(..)))
            );
        }
        assert!(
            object_actions("HR", "JOB", "3")
                .iter()
                .any(|a| matches!(a,Action::Execute("Offline",sql) if sql.contains("job => 3,")))
        );
        let index = object_actions("HR", "INDEX", "name\"literal");
        assert!(index.iter().any(
            |action| matches!(action, Action::Execute("Rebuild Index", sql)
            if sql == "ALTER INDEX \"HR\".\"name\"\"literal\" REBUILD")
        ));
        assert!(
            object_actions("HR", "VIEW", "V")
                .iter()
                .all(|action| !matches!(action, Action::Execute(..)))
        );
    }
}
