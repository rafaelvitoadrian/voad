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
    let target = format!("{}.{}", sql_identifier(owner), sql_identifier(name));
    let owner = literal(owner);
    let name = literal(name);
    let kind_literal = literal(kind);
    let query = |label, view, owner_column: &str, name_column: &str| {
        let scope = if owner_column.is_empty() {
            String::new()
        } else {
            format!("{owner_column} = {owner} AND ")
        };
        // Project catalog data explicitly when SELECT * includes a LONG or an
        // Oracle object type that the scalar grid cannot decode reliably.
        let fields = match view {
            "ALL_CONSTRAINTS" => "OWNER, CONSTRAINT_NAME, CONSTRAINT_TYPE, TABLE_NAME, \
                SEARCH_CONDITION_VC, R_OWNER, R_CONSTRAINT_NAME, DELETE_RULE, STATUS, \
                DEFERRABLE, DEFERRED, VALIDATED, GENERATED, BAD, RELY, LAST_CHANGE, \
                INDEX_OWNER, INDEX_NAME, INVALID, VIEW_RELATED",
            "ALL_SCHEDULER_PROGRAM_ARGS" => "OWNER, PROGRAM_NAME, ARGUMENT_NAME, ARGUMENT_POSITION, \
                ARGUMENT_TYPE, METADATA_ATTRIBUTE, DEFAULT_VALUE, OUT_ARGUMENT",
            "ALL_RULES" => "RULE_OWNER, RULE_NAME, RULE_CONDITION, RULE_EVALUATION_CONTEXT_OWNER, \
                RULE_EVALUATION_CONTEXT_NAME, RULE_COMMENT",
            "ALL_XML_SCHEMAS" => "OWNER, SCHEMA_URL, LOCAL, INT_OBJNAME, QUAL_SCHEMA_URL, \
                HIER_TYPE, BINARY, SCHEMA_ID, HIDDEN",
            _ => "*",
        };
        Action::Query(
            label,
            format!("SELECT {fields}\n  FROM {view}\n WHERE {scope}{name_column} = {name};"),
        )
    };
    let catalog = match kind {
        "TABLE" => ("ALL_TABLES", "OWNER", "TABLE_NAME"),
        "VIEW" => ("ALL_VIEWS", "OWNER", "VIEW_NAME"),
        "MATERIALIZED VIEW" => ("ALL_MVIEWS", "OWNER", "MVIEW_NAME"),
        "INDEX" => ("ALL_INDEXES", "OWNER", "INDEX_NAME"),
        "CONSTRAINT" => ("ALL_CONSTRAINTS", "OWNER", "CONSTRAINT_NAME"),
        "TRIGGER" => ("ALL_TRIGGERS", "OWNER", "TRIGGER_NAME"),
        "SEQUENCE" => ("ALL_SEQUENCES", "SEQUENCE_OWNER", "SEQUENCE_NAME"),
        "SYNONYM" => ("ALL_SYNONYMS", "OWNER", "SYNONYM_NAME"),
        "PROCEDURE" | "FUNCTION" | "PACKAGE" => ("ALL_PROCEDURES", "OWNER", "OBJECT_NAME"),
        "TYPE" => ("ALL_TYPES", "OWNER", "TYPE_NAME"),
        "DATABASE LINK" => ("ALL_DB_LINKS", "OWNER", "DB_LINK"),
        "DIRECTORY" => ("ALL_DIRECTORIES", "OWNER", "DIRECTORY_NAME"),
        "USER" => ("ALL_USERS", "", "USERNAME"),
        "ROLE" => ("DBA_ROLES", "", "ROLE"),
        "PROFILE" => ("DBA_PROFILES", "", "PROFILE"),
        "TABLESPACE" => ("USER_TABLESPACES", "", "TABLESPACE_NAME"),
        "CLUSTER" => ("ALL_CLUSTERS", "OWNER", "CLUSTER_NAME"),
        "CONTEXT" => ("ALL_CONTEXT", "SCHEMA", "NAMESPACE"),
        "DIMENSION" => ("ALL_DIMENSIONS", "OWNER", "DIMENSION_NAME"),
        "EDITION" => ("ALL_EDITIONS", "", "EDITION_NAME"),
        "EVALUATION CONTEXT" => (
            "ALL_EVALUATION_CONTEXTS",
            "EVALUATION_CONTEXT_OWNER",
            "EVALUATION_CONTEXT_NAME",
        ),
        "INDEXTYPE" => ("ALL_INDEXTYPES", "OWNER", "INDEXTYPE_NAME"),
        "JOB" => ("USER_JOBS", "", "TO_CHAR(JOB)"),
        "JOB CLASS" => ("ALL_SCHEDULER_JOB_CLASSES", "", "JOB_CLASS_NAME"),
        "LIBRARY" => ("ALL_LIBRARIES", "OWNER", "LIBRARY_NAME"),
        "MATERIALIZED VIEW LOG" => ("ALL_MVIEW_LOGS", "LOG_OWNER", "MASTER"),
        "OPERATOR" => ("ALL_OPERATORS", "OWNER", "OPERATOR_NAME"),
        "OUTLINE" => ("USER_OUTLINES", "", "NAME"),
        "PROGRAM" => ("ALL_SCHEDULER_PROGRAMS", "OWNER", "PROGRAM_NAME"),
        "QUEUE" => ("ALL_QUEUES", "OWNER", "NAME"),
        "QUEUE TABLE" => ("ALL_QUEUE_TABLES", "OWNER", "QUEUE_TABLE"),
        "REFRESH GROUP" => ("ALL_REFRESH", "ROWNER", "RNAME"),
        "RESOURCE PLAN" => ("DBA_RSRC_PLANS", "", "PLAN"),
        "RULE" => ("ALL_RULES", "RULE_OWNER", "RULE_NAME"),
        "RULE SET" => ("ALL_RULE_SETS", "RULE_SET_OWNER", "RULE_SET_NAME"),
        "SCHEDULE" => ("ALL_SCHEDULER_SCHEDULES", "OWNER", "SCHEDULE_NAME"),
        "SCHEDULER GROUP" => ("ALL_SCHEDULER_GROUPS", "OWNER", "GROUP_NAME"),
        "SCHEDULER JOB" => ("ALL_SCHEDULER_JOBS", "OWNER", "JOB_NAME"),
        "SQL PROFILE" => ("DBA_SQL_PROFILES", "", "NAME"),
        "SQL TRANSLATION PROFILE" => ("ALL_SQL_TRANSLATION_PROFILES", "OWNER", "PROFILE_NAME"),

        "UNIFIED AUDIT POLICY" => ("AUDIT_UNIFIED_POLICIES", "", "POLICY_NAME"),
        "WINDOW" => ("ALL_SCHEDULER_WINDOWS", "", "WINDOW_NAME"),
        "WINDOW GROUP" => ("ALL_SCHEDULER_WINDOW_GROUPS", "", "WINDOW_GROUP_NAME"),
        "XML SCHEMA" => ("ALL_XML_SCHEMAS", "OWNER", "SCHEMA_URL"),
        "ANALYTIC VIEW" => ("ALL_ANALYTIC_VIEWS", "OWNER", "ANALYTIC_VIEW_NAME"),
        "ATTRIBUTE DIMENSION" => ("ALL_ATTRIBUTE_DIMENSIONS", "OWNER", "DIMENSION_NAME"),
        "HIERARCHY" => ("ALL_HIERARCHIES", "OWNER", "HIER_NAME"),
        _ => ("", "", ""),
    };
    let mut actions = vec![if catalog.0.is_empty() {
        Action::Query(
            "Object catalog",
            format!(
                "SELECT * FROM ALL_OBJECTS\n WHERE OWNER = {owner} AND OBJECT_NAME = {name} AND OBJECT_TYPE = {kind_literal};"
            ),
        )
    } else {
        query("Catalog properties", catalog.0, catalog.1, catalog.2)
    }];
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
            actions.push(query("Compilation errors", "ALL_ERRORS", "OWNER", "NAME"));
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
        "PACKAGE BODY" | "TYPE BODY" | "JAVA SOURCE" => {
            actions.push(query("Compilation errors", "ALL_ERRORS", "OWNER", "NAME"))
        }
        "TRIGGER" => {
            actions.push(query(
                "Trigger columns",
                "ALL_TRIGGER_COLS",
                "TRIGGER_OWNER",
                "TRIGGER_NAME",
            ));
            actions.push(query("Compilation errors", "ALL_ERRORS", "OWNER", "NAME"));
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
            actions.push(query("Role grants", "DBA_ROLE_PRIVS", "", "GRANTEE"));
            actions.push(query("System privileges", "DBA_SYS_PRIVS", "", "GRANTEE"));
            actions.push(query("Object privileges", "DBA_TAB_PRIVS", "", "GRANTEE"));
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
            let objects = db.list_objects(&owner, kind, Some("VOAD")).await
                .with_context(|| format!("list {kind}"))?;
            let target = objects.iter().find(|o| o.name == "VOAD_RELEASE_TEST").or_else(|| objects.first());
            let name = target.map_or("VOAD_ABSENT_QA", |o| o.name.as_str());
            let mut counts = Vec::new();
            for action in object_actions(&owner, kind, name) {
                let Action::Query(label, sql) = action else { continue };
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
                    let idx = grid.columns.iter().position(|c| c.name == "CONSTRAINT_TYPE").unwrap();
                    assert!(grid.rows.iter().any(|row| row[idx] == "P"), "missing primary key");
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
            ("MATERIALIZED VIEW", "Constraints", "TABLE_NAME", "SEARCH_CONDITION"),
            ("CONSTRAINT", "Catalog properties", "CONSTRAINT_NAME", "SEARCH_CONDITION"),
            ("PROGRAM", "Program arguments", "PROGRAM_NAME", "DEFAULT_ANYDATA_VALUE"),
            ("RULE", "Catalog properties", "RULE_NAME", "RULE_ACTION_CONTEXT"),
            ("XML SCHEMA", "Catalog properties", "SCHEMA_URL", "SCHEMA"),
            ("HIERARCHY", "Catalog properties", "HIER_NAME", "HIERARCHY_NAME"),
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
