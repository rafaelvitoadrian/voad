use super::*;
use anyhow::ensure;

fn clause(values: &Values, key: &str) -> Result<String> {
    let text = value(values, key);
    ensure!(!text.is_empty(), "{key} is required");
    ensure!(
        !crate::sql_engine::code_tokens(text)
            .any(|token| matches!(token.as_str(), ";" | "/") || token.as_str().starts_with("--")),
        "Enter one SQL clause in {key}"
    );
    Ok(text.into())
}

pub(super) fn build(kind: &str, v: &Values) -> Result<String> {
    let name = identifier(value(v, "name"))?;
    let schema = identifier(value(v, "schema"))?;
    let qualified = format!("{schema}.{name}");
    let text = |key| {
        let input = value(v, key);
        if [
            "schema",
            "target_schema",
            "name",
            "target",
            "tablespace",
            "directory",
            "job",
            "consumer_group",
            "resource_plan",
            "plan",
            "from_type",
            "to_type",
        ]
        .contains(&key)
        {
            literal(&catalog_name(input))
        } else {
            literal(input)
        }
    };
    let target = || identifier(value(v, "target"));
    Ok(match kind {
        "Constraint" => format!(
            "ALTER TABLE {schema}.{} ADD CONSTRAINT {name} {}",
            target()?,
            clause(v, "definition")?
        ),
        "DBLink" => format!(
            "CREATE DATABASE LINK {name} CONNECT TO {} IDENTIFIED BY {} USING {}",
            identifier(value(v, "username"))?,
            quoted_password(value(v, "password"))?,
            text("service")
        ),
        "Chain" => format!(
            "BEGIN DBMS_SCHEDULER.CREATE_CHAIN(chain_name=>{},rule_set_name=>NULL,evaluation_interval=>NULL,comments=>{}); END;",
            literal(&format!("{schema}.{name}")),
            text("comments")
        ),
        "DBMSJob" => format!(
            "DECLARE job BINARY_INTEGER; BEGIN DBMS_JOB.SUBMIT(job,what=>{},next_date=>SYSDATE,interval=>{}); END;",
            text("action"),
            text("interval")
        ),
        "SchedulerJob" => format!(
            "BEGIN DBMS_SCHEDULER.CREATE_JOB(job_name=>{},job_type=>{},job_action=>{},start_date=>SYSTIMESTAMP,repeat_interval=>{},enabled=>FALSE,auto_drop=>FALSE,comments=>{}); END;",
            literal(&format!("{schema}.{name}")),
            text("job_type"),
            text("action"),
            text("interval"),
            text("comments")
        ),
        "JobClass" => {
            let mut optional = String::new();
            for key in ["consumer_group", "service"] {
                if !value(v, key).is_empty() {
                    optional.push_str(&format!(
                        ",{}=>{}",
                        if key == "consumer_group" {
                            "resource_consumer_group"
                        } else {
                            "service"
                        },
                        text(key)
                    ));
                }
            }
            format!(
                "BEGIN DBMS_SCHEDULER.CREATE_JOB_CLASS(job_class_name=>{},comments=>{}{optional}); END;",
                text("name"),
                text("comments")
            )
        }
        "Program" => format!(
            "BEGIN DBMS_SCHEDULER.CREATE_PROGRAM(program_name=>{},program_type=>{},program_action=>{},number_of_arguments=>{},enabled=>FALSE,comments=>{}); END;",
            literal(&format!("{schema}.{name}")),
            text("program_type"),
            text("action"),
            number(v, "arguments", 0, 255)?,
            text("comments")
        ),
        "Schedule" => format!(
            "BEGIN DBMS_SCHEDULER.CREATE_SCHEDULE(schedule_name=>{},start_date=>SYSTIMESTAMP,repeat_interval=>{},comments=>{}); END;",
            literal(&format!("{schema}.{name}")),
            text("interval"),
            text("comments")
        ),
        "Window" => format!(
            "BEGIN DBMS_SCHEDULER.CREATE_WINDOW(window_name=>{},resource_plan=>{},start_date=>SYSTIMESTAMP,repeat_interval=>{},duration=>NUMTODSINTERVAL({},'MINUTE'),comments=>{}); END;",
            text("name"),
            text("resource_plan"),
            text("interval"),
            number(v, "duration", 1, 525600)?,
            text("comments")
        ),
        "WindowGroup" => format!(
            "BEGIN DBMS_SCHEDULER.CREATE_WINDOW_GROUP(group_name=>{},window_list=>{},comments=>{}); END;",
            text("name"),
            text("windows"),
            text("comments")
        ),
        "AnalyticView" => format!(
            "CREATE ANALYTIC VIEW {qualified} {}",
            clause(v, "definition")?
        ),
        "AttributeDimension" => format!(
            "CREATE ATTRIBUTE DIMENSION {qualified} {}",
            clause(v, "definition")?
        ),
        "AuditPolicy" => format!(
            "BEGIN DBMS_FGA.ADD_POLICY(object_schema=>{},object_name=>{},policy_name=>{},audit_condition=>{},audit_column=>{},statement_types=>{},enable=>TRUE); END;",
            text("schema"),
            text("target"),
            text("name"),
            text("condition"),
            text("columns"),
            text("statements")
        ),
        "Cluster" => format!("CREATE CLUSTER {qualified} ({})", clause(v, "columns")?),
        "Collection" => format!("CREATE TYPE {qualified} AS {}", clause(v, "definition")?),
        "Context" => format!("CREATE CONTEXT {name} USING {schema}.{}", target()?),
        "Dimension" => format!("CREATE DIMENSION {qualified} {}", clause(v, "definition")?),
        "Hierarchy" => format!(
            "CREATE HIERARCHY {qualified} USING {}",
            clause(v, "definition")?
        ),
        "InMemoryJoinGroup" => format!(
            "CREATE INMEMORY JOIN GROUP {qualified} ({})",
            clause(v, "definition")?
        ),
        "Snapshot" => format!(
            "CREATE MATERIALIZED VIEW {qualified} BUILD IMMEDIATE REFRESH ON DEMAND AS {}",
            clause(v, "query")?
        ),
        "SnapshotLog" => format!(
            "CREATE MATERIALIZED VIEW LOG ON {schema}.{} WITH PRIMARY KEY INCLUDING NEW VALUES",
            target()?
        ),
        "Object" => format!(
            "CREATE TYPE {qualified} AS OBJECT ({})",
            clause(v, "attributes")?
        ),
        "Policy" => format!(
            "BEGIN DBMS_RLS.ADD_POLICY(object_schema=>{},object_name=>{},policy_name=>{},function_schema=>{},policy_function=>{},statement_types=>{},update_check=>TRUE); END;",
            text("schema"),
            text("target"),
            text("name"),
            text("schema"),
            text("function"),
            text("statements")
        ),
        "PolicyGroup" => format!(
            "BEGIN DBMS_RLS.CREATE_POLICY_GROUP(object_schema=>{},object_name=>{},policy_group=>{}); END;",
            text("schema"),
            text("target"),
            text("name")
        ),
        "Queue" => format!(
            "BEGIN DBMS_AQADM.CREATE_QUEUE(queue_name=>{},queue_table=>{}); END;",
            literal(&format!("{schema}.{name}")),
            literal(&format!("{schema}.{}", identifier(value(v, "target"))?))
        ),
        "QueueTable" => format!(
            "BEGIN DBMS_AQADM.CREATE_QUEUE_TABLE(queue_table=>{},queue_payload_type=>{},multiple_consumers=>{}); END;",
            literal(&format!("{schema}.{name}")),
            text("payload_type"),
            value(v, "multiple_consumers")
        ),
        "RefreshGroup" => format!(
            "BEGIN DBMS_REFRESH.MAKE(name=>{},list=>{},next_date=>SYSDATE,interval=>{}); END;",
            literal(&format!("{schema}.{name}")),
            text("members"),
            text("interval")
        ),
        "RedactionPolicy" => format!(
            "BEGIN DBMS_REDACT.ADD_POLICY(object_schema=>{},object_name=>{},column_name=>{},policy_name=>{},function_type=>DBMS_REDACT.FULL,expression=>{}); END;",
            text("schema"),
            text("target"),
            text("column"),
            text("name"),
            text("expression")
        ),
        "Transformation" => format!(
            "BEGIN DBMS_TRANSFORM.CREATE_TRANSFORMATION(schema=>{},name=>{},from_schema=>{},from_type=>{},to_schema=>{},to_type=>{},transformation=>{}); END;",
            text("schema"),
            text("name"),
            text("schema"),
            text("from_type"),
            text("schema"),
            text("to_type"),
            text("expression")
        ),
        "ZoneMap" => format!(
            "CREATE MATERIALIZED ZONEMAP {qualified} AS {}",
            clause(v, "query")?
        ),
        "CDBResourcePlan" => format!(
            "DECLARE area_created BOOLEAN:=FALSE; BEGIN DBMS_RESOURCE_MANAGER.CREATE_PENDING_AREA; area_created:=TRUE; DBMS_RESOURCE_MANAGER.CREATE_CDB_PLAN(plan=>{},comment=>{}); DBMS_RESOURCE_MANAGER.VALIDATE_PENDING_AREA; DBMS_RESOURCE_MANAGER.SUBMIT_PENDING_AREA; EXCEPTION WHEN OTHERS THEN IF area_created THEN DBMS_RESOURCE_MANAGER.CLEAR_PENDING_AREA; END IF; RAISE; END;",
            text("name"),
            text("comments")
        ),
        "Credential" => format!(
            "BEGIN DBMS_CREDENTIAL.CREATE_CREDENTIAL(credential_name=>{},username=>{},password=>{},comments=>{}); END;",
            literal(&format!("{schema}.{name}")),
            text("username"),
            text("password"),
            text("comments")
        ),
        "Directory" => format!("CREATE DIRECTORY {name} AS {}", text("path")),
        "Edition" => format!("CREATE EDITION {name} AS CHILD OF {}", target()?),
        "FlashbackArchive" => format!(
            "CREATE FLASHBACK ARCHIVE {name} TABLESPACE {} RETENTION {} DAY",
            target()?,
            number(v, "retention", 1, 36500)?
        ),
        "Library" => format!("CREATE LIBRARY {qualified} AS {}", text("path")),
        "PluggableDatabase" => format!(
            "CREATE PLUGGABLE DATABASE {name} ADMIN USER {} IDENTIFIED BY {} FILE_NAME_CONVERT=({}, {})",
            identifier(value(v, "username"))?,
            quoted_password(value(v, "password"))?,
            text("source_path"),
            text("target_path")
        ),
        "Profile" => format!("CREATE PROFILE {name} LIMIT {}", clause(v, "limits")?),
        "ResourceGroup" => format!(
            "DECLARE area_created BOOLEAN:=FALSE; BEGIN DBMS_RESOURCE_MANAGER.CREATE_PENDING_AREA; area_created:=TRUE; DBMS_RESOURCE_MANAGER.CREATE_CONSUMER_GROUP(consumer_group=>{},comment=>{}); DBMS_RESOURCE_MANAGER.VALIDATE_PENDING_AREA; DBMS_RESOURCE_MANAGER.SUBMIT_PENDING_AREA; EXCEPTION WHEN OTHERS THEN IF area_created THEN DBMS_RESOURCE_MANAGER.CLEAR_PENDING_AREA; END IF; RAISE; END;",
            text("name"),
            text("comments")
        ),
        "ResourcePlan" => format!(
            "DECLARE area_created BOOLEAN:=FALSE; BEGIN DBMS_RESOURCE_MANAGER.CREATE_PENDING_AREA; area_created:=TRUE; DBMS_RESOURCE_MANAGER.CREATE_PLAN(plan=>{},comment=>{}); DBMS_RESOURCE_MANAGER.CREATE_PLAN_DIRECTIVE(plan=>{},group_or_subplan=>'OTHER_GROUPS',comment=>'Default allocation',mgmt_p1=>100); DBMS_RESOURCE_MANAGER.VALIDATE_PENDING_AREA; DBMS_RESOURCE_MANAGER.SUBMIT_PENDING_AREA; EXCEPTION WHEN OTHERS THEN IF area_created THEN DBMS_RESOURCE_MANAGER.CLEAR_PENDING_AREA; END IF; RAISE; END;",
            text("name"),
            text("comments"),
            text("name")
        ),
        "Rollback" => format!("CREATE ROLLBACK SEGMENT {name} TABLESPACE {}", target()?),
        "UnifiedAuditPolicy" => format!(
            "CREATE AUDIT POLICY {name} ACTIONS {}",
            clause(v, "actions")?
        ),
        _ => bail!("Unknown create operation {kind}"),
    })
}

pub(super) fn fields(kind: &str) -> Vec<Field> {
    use operations::{choice, field, optional, password, sql};
    let mut fields = vec![field("schema", "Schema", ""), field("name", "Name", "")];
    let mut extra = match kind {
        "Constraint" => vec![
            field("target", "Table", ""),
            sql("definition", "Constraint clause", ""),
        ],
        "DBLink" => vec![
            field("username", "Remote user", ""),
            password("password"),
            field("service", "Oracle Net service", ""),
        ],
        "DBMSJob" => vec![
            sql("action", "PL/SQL action", ""),
            field("interval", "Interval expression", "SYSDATE+1"),
        ],
        "Chain" | "CDBResourcePlan" | "ResourceGroup" | "ResourcePlan" => {
            vec![optional("comments", "Comments", "")]
        }
        "SchedulerJob" => vec![
            choice(
                "job_type",
                "Job type",
                &["PLSQL_BLOCK", "STORED_PROCEDURE", "EXECUTABLE"],
            ),
            sql("action", "Job action", ""),
            field("interval", "Repeat interval", "FREQ=DAILY"),
            optional("comments", "Comments", ""),
        ],
        "JobClass" => vec![
            optional("consumer_group", "Consumer group", ""),
            optional("service", "Service", ""),
            optional("comments", "Comments", ""),
        ],
        "Program" => vec![
            choice(
                "program_type",
                "Program type",
                &["PLSQL_BLOCK", "STORED_PROCEDURE", "EXECUTABLE"],
            ),
            sql("action", "Program action", ""),
            field("arguments", "Argument count", "0"),
            optional("comments", "Comments", ""),
        ],
        "Schedule" => vec![
            field("interval", "Repeat interval", "FREQ=DAILY"),
            optional("comments", "Comments", ""),
        ],
        "Window" => vec![
            field("resource_plan", "Resource plan", ""),
            field("interval", "Repeat interval", "FREQ=DAILY"),
            field("duration", "Minutes", "60"),
            optional("comments", "Comments", ""),
        ],
        "WindowGroup" => vec![
            field("windows", "Window list", ""),
            optional("comments", "Comments", ""),
        ],
        "AnalyticView" | "AttributeDimension" | "Dimension" | "Hierarchy" | "InMemoryJoinGroup" => {
            vec![sql("definition", "Definition", "")]
        }
        "Collection" => vec![sql(
            "definition",
            "Collection declaration",
            "TABLE OF VARCHAR2(4000)",
        )],
        "Cluster" => vec![sql("columns", "Cluster columns", "")],
        "AuditPolicy" => vec![
            field("target", "Table or view", ""),
            optional("condition", "Audit condition", ""),
            optional("columns", "Columns", ""),
            field(
                "statements",
                "Statement types",
                "SELECT,INSERT,UPDATE,DELETE",
            ),
        ],
        "Context" => vec![field("target", "Trusted package", "")],
        "Snapshot" | "ZoneMap" => vec![sql("query", "Defining SELECT", "")],
        "SnapshotLog" => vec![field("target", "Master table", "")],
        "Object" => vec![sql("attributes", "Attributes", "")],
        "Policy" => vec![
            field("target", "Table or view", ""),
            field("function", "Policy function", ""),
            field("statements", "Statement types", "SELECT"),
        ],
        "PolicyGroup" | "Queue" => vec![field(
            "target",
            if kind == "Queue" {
                "Queue table"
            } else {
                "Table or view"
            },
            "",
        )],
        "QueueTable" => vec![
            field("payload_type", "Payload type", "SYS.AQ$_JMS_TEXT_MESSAGE"),
            choice(
                "multiple_consumers",
                "Multiple consumers",
                &["FALSE", "TRUE"],
            ),
        ],
        "RefreshGroup" => vec![
            field("members", "Materialized views", ""),
            field("interval", "Interval expression", "SYSDATE+1"),
        ],
        "RedactionPolicy" => vec![
            field("target", "Table or view", ""),
            field("column", "Column", ""),
            field("expression", "Policy expression", "1=1"),
        ],
        "Transformation" => vec![
            field("from_type", "Source type", ""),
            field("to_type", "Destination type", ""),
            sql("expression", "Transformation expression", ""),
        ],
        "Credential" => vec![
            field("username", "User name", ""),
            password("password"),
            optional("comments", "Comments", ""),
        ],
        "Directory" | "Library" => vec![field("path", "Server file path", "")],
        "Edition" => vec![field("target", "Parent edition", "ORA$BASE")],
        "FlashbackArchive" => vec![
            field("target", "Tablespace", ""),
            field("retention", "Retention in days", "30"),
        ],
        "PluggableDatabase" => vec![
            field("username", "Admin user", ""),
            password("password"),
            field("source_path", "Seed file prefix", ""),
            field("target_path", "PDB file prefix", ""),
        ],
        "Profile" => vec![sql(
            "limits",
            "Resource limits",
            "SESSIONS_PER_USER UNLIMITED",
        )],
        "Rollback" => vec![field("target", "Tablespace", "")],
        "UnifiedAuditPolicy" => vec![sql("actions", "Audited actions", "SELECT ON SYS.DUAL")],
        _ => vec![],
    };
    fields.append(&mut extra);
    fields
}

fn quoted_password(text: &str) -> Result<String> {
    ensure!(
        !text.is_empty()
            && text.chars().count() <= 128
            && !text.chars().any(|ch| ch.is_control() || ch == '"'),
        "Enter a password of 1–128 characters without quotes or control characters"
    );
    Ok(format!("\"{text}\""))
}
