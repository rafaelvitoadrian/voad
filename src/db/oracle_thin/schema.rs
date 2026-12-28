//! Schema Browser detail layouts. Keep the resource order independent of the audit TSV.
use super::{ObjectDetailTab, OracleThinBackend, make_grid};
use crate::db::sql_literal;
use serde_json::json;

pub(in crate::db) enum Selection<'a> {
    List(Option<&'a str>),
    Detail(&'a str),
}

impl Selection<'_> {
    pub(in crate::db) fn query(self, catalog: &str) -> (String, usize) {
        let (predicate, limit) = match self {
            Self::List(filter) => {
                let text = filter.unwrap_or_default().trim().to_uppercase();
                let filter = sql_literal(&json!(text));
                (
                    format!("{filter} IS NULL OR INSTR(UPPER(object_name), {filter}) > 0"),
                    2000,
                )
            }
            // Resolve both spellings before limiting. A quoted object may sort
            // after thousands of partial matches. The caller prefers exact case.
            Self::Detail(name) => {
                let exact = sql_literal(&json!(name));
                let upper = sql_literal(&json!(name.to_ascii_uppercase()));
                (format!("object_name IN ({exact}, {upper})"), 2)
            }
        };
        let sql = format!(
            "SELECT * FROM (SELECT * FROM ({catalog}) WHERE {predicate}
             ORDER BY object_name) WHERE ROWNUM <= {limit}"
        );
        (sql, limit)
    }
}

pub(super) fn deferred_script(kind: &str) -> bool {
    matches!(kind, "TABLE" | "VIEW" | "MATERIALIZED VIEW" | "INDEX")
}

pub(super) fn script_query(owner: &str, kind: &str, name: &str) -> anyhow::Result<String> {
    anyhow::ensure!(deferred_script(kind), "Unsupported script type {kind}");
    let kind = kind.replace(' ', "_");
    let owner = sql_literal(&json!(owner));
    let name = sql_literal(&json!(name));
    Ok(format!(
        "SELECT DBMS_METADATA.GET_DDL('{kind}',{name},{owner}) FROM dual"
    ))
}

type Page = (&'static str, &'static str);
pub(in crate::db) fn layout(kind: &str) -> (&'static str, &'static [Page]) {
    match kind {
        "TABLE" => (
            "columns",
            &[
                ("columns", "Columns"),
                ("indexes", "Indexes"),
                ("constraints", "Constraints"),
                ("triggers", "Triggers"),
                ("data", "Data"),
                ("script", "Script"),
                ("partitioning", "Partitioning"),
                ("grants", "Grants"),
                ("synonyms", "Synonyms"),
                ("stats_size", "Stats/Size"),
                ("referential", "Referential"),
                ("used_by", "Used By"),
                ("policies", "Policies"),
                ("auditing", "Auditing"),
            ],
        ),
        "VIEW" => (
            "columns",
            &[
                ("columns", "Columns"),
                ("script", "Script"),
                ("data", "Data"),
                ("grants", "Grants"),
                ("synonyms", "Synonyms"),
                ("uses", "Deps (Uses)"),
                ("used_by", "Deps (Used by)"),
                ("triggers", "Triggers"),
                ("constraints", "Constraints"),
                ("errors", "Errors"),
                ("auditing", "Auditing"),
                ("policies", "Policies"),
            ],
        ),
        "MATERIALIZED VIEW" => (
            "indexes",
            &[
                ("columns", "Columns"),
                ("info", "Info"),
                ("indexes", "Indexes"),
                ("data", "Data"),
                ("grants", "Grants"),
                ("partitioning", "Partitioning"),
                ("materialized_view_query", "Materialized View Query"),
                ("script", "Script"),
                ("synonyms", "Synonyms"),
                ("auditing", "Auditing"),
                ("uses", "Deps (Uses)"),
                ("used_by", "Deps (Used By)"),
                ("uses_materialized_view_log", "Uses Materialized View Log"),
            ],
        ),
        "INDEX" => (
            "columns",
            &[
                ("columns", "Columns"),
                ("constraints", "Constraints"),
                ("partitioning", "Partitioning"),
                ("usage", "Usage"),
                ("script", "Script"),
            ],
        ),
        "CONSTRAINT" | "CLUSTER" | "DIMENSION" | "REFRESH GROUP" => {
            ("info", &[("info", "Info"), ("script", "Script")])
        }
        "TRIGGER" => (
            "source",
            &[
                ("source", "Source"),
                ("columns", "Columns"),
                ("errors", "Errors"),
            ],
        ),
        "SEQUENCE" => (
            "info",
            &[
                ("info", "Info"),
                ("grants", "Grants"),
                ("synonyms", "Synonyms"),
                ("used_by", "Used By"),
                ("script", "Script"),
                ("auditing", "Auditing"),
            ],
        ),
        "PROCEDURE" | "FUNCTION" | "PACKAGE" | "PACKAGE BODY" => (
            "source",
            &[
                ("source", "Source"),
                ("arguments", "Arguments"),
                ("uses", "Deps (Uses)"),
                ("used_by", "Deps (Used By)"),
                ("errors", "Errors"),
                ("grants", "Grants"),
                ("code_role_grants", "Code Role Grants"),
                ("synonyms", "Synonyms"),
                ("auditing", "Auditing"),
            ],
        ),
        "TYPE" | "TYPE BODY" => (
            "info",
            &[
                ("info", "Info"),
                ("attributes_methods", "Attributes && Methods"),
                ("errors", "Errors"),
                ("spec", "Spec"),
                ("body", "Body"),
                ("script", "Script"),
                ("uses", "Deps (Uses)"),
                ("used_by", "Deps (Used By)"),
                ("synonyms", "Synonyms"),
                ("grants", "Grants"),
                ("auditing", "Auditing"),
            ],
        ),
        "DATABASE LINK" => (
            "info",
            &[
                ("info", "Info"),
                ("script", "Script"),
                ("used_by", "Used By"),
            ],
        ),
        "DIRECTORY" => (
            "info",
            &[
                ("info", "Info"),
                ("external_tables", "External Tables"),
                ("script", "Script"),
                ("auditing", "Auditing"),
                ("grants", "Grants"),
            ],
        ),
        "ROLE" => (
            "role_grants",
            &[
                ("info", "Info"),
                ("role_grants", "Role Grants"),
                ("granted_to", "Granted To"),
                ("column_grants","Column Grants"),
                ("system_privileges", "System Privileges"),
                ("object_grants", "Object Grants"),
                ("code_role_grants", "Code Role Grants"),
                ("script", "Script"),
            ],
        ),
        "PROFILE" => (
            "info",
            &[("info", "Info"), ("users", "Users"), ("script", "Script")],
        ),
        "TABLESPACE" => (
            "properties",
            &[
                ("datafiles", "Datafiles"),
                ("free_space", "Free Space"),
                ("fragmentation", "Fragmentation"),
                ("objects", "Objects"),
                ("quotas", "Quotas"),
                ("properties", "Properties"),
                ("script", "Script"),
            ],
        ),
        "CONTEXT" => (
            "info",
            &[
                ("info", "Info"),
                ("attributes", "Attributes"),
                ("script", "Script"),
            ],
        ),
        "EDITION" => (
            "info",
            &[("info", "Info"), ("grants", "Grants"), ("script", "Script")],
        ),
        "JAVA CLASS" | "JAVA RESOURCE" | "JAVA SOURCE" => (
            "source",
            &[
                ("source", "Source"),
                ("errors", "Errors"),
                ("synonyms", "Synonyms"),
                ("grants", "Grants"),
            ],
        ),
        "JOB" => ("script", &[("info", "Info"), ("script", "Script")]),
        "JOB CLASS" => (
            "info",
            &[
                ("info", "Info"),
                ("jobs", "Jobs"),
                ("grants", "Grants"),
                ("script", "Script"),
            ],
        ),
        "LIBRARY" => (
            "script",
            &[
                ("info", "Info"),
                ("used_by", "Used By"),
                ("grants", "Grants"),
                ("script", "Script"),
                ("auditing", "Auditing"),
            ],
        ),
        "MATERIALIZED VIEW LOG" => (
            "info",
            &[
                ("info", "Info"),
                ("data", "Data"),
                ("script", "Script"),
                ("used_by_materialized_view", "Used By Materialized View"),
            ],
        ),
        "PROGRAM" => (
            "info",
            &[
                ("info", "Info"),
                ("arguments", "Arguments"),
                ("jobs", "Jobs"),
                ("grants", "Grants"),
                ("script", "Script"),
            ],
        ),
        "QUEUE" => (
            "general",
            &[
                ("general", "General"),
                ("statistics", "Statistics"),
                ("schedules", "Schedules"),
                ("script", "Script"),
                ("subscribers", "Subscribers"),
                ("grants", "Grants"),
                ("synonyms", "Synonyms"),
            ],
        ),
        "QUEUE TABLE" => (
            "general",
            &[
                ("general", "General"),
                ("queues", "Queues"),
                ("statistics", "Statistics"),
                ("schedules", "Schedules"),
                ("script", "Script"),
            ],
        ),
        "RESOURCE PLAN" => (
            "levels",
            &[
                ("info", "Info"),
                ("levels", "Levels"),
                ("parallelism", "Parallelism"),
                ("session_pool", "Session Pool"),
                ("undo_pool", "Undo Pool"),
                ("execution_time", "Execution Time"),
                ("group_switching", "Group Switching"),
                ("idle_time", "Idle Time"),
                ("utilization", "Utilization"),
                ("windows", "Windows"),
                ("script", "Script"),
            ],
        ),
        "SCHEDULE" => (
            "run_times",
            &[
                ("info", "Info"),
                ("run_times", "Run Times"),
                ("jobs", "Jobs"),
                ("windows", "Windows"),
                ("grants", "Grants"),
                ("script", "Script"),
            ],
        ),
        "SCHEDULER JOB" => (
            "scheduled_run_times",
            &[
                ("info", "Info"),
                ("scheduled_run_times", "Scheduled Run Times"),
                ("arguments", "Arguments"),
                ("notifications", "Notifications"),
                ("grants", "Grants"),
                ("script", "Script"),
                ("run_log", "Run Log"),
            ],
        ),
        "TRANSFORM" => (
            "info",
            &[("info", "Info"), ("queues", "Queues"), ("script", "Script")],
        ),
        "UNIFIED AUDIT POLICY" => (
            "policy_enablement",
            &[
                ("policy_info", "Policy Info"),
                ("policy_enablement", "Policy Enablement"),
                ("script", "Script"),
                ("audit_trail", "Audit Trail"),
            ],
        ),
        "WINDOW" => (
            "info",
            &[
                ("info", "Info"),
                ("script", "Script"),
                ("open_close_details", "Open/Close Details"),
            ],
        ),
        "WINDOW GROUP" => (
            "info",
            &[
                ("info", "Info"),
                ("windows", "Windows"),
                ("script", "Script"),
            ],
        ),
        "ANALYTIC VIEW" => (
            "columns",
            &[
                ("columns", "Columns"),
                ("data", "Data"),
                ("uses", "Uses"),
                ("used_by", "Used By"),
                ("info", "Info"),
                ("grants", "Grants"),
                ("script", "Script"),
            ],
        ),
        "ATTRIBUTE DIMENSION" => (
            "info",
            &[
                ("info", "Info"),
                ("uses", "Uses"),
                ("used_by", "Used By"),
                ("grants", "Grants"),
                ("script", "Script"),
            ],
        ),
        "HIERARCHY" => (
            "data",
            &[
                ("columns", "Columns"),
                ("data", "Data"),
                ("uses", "Uses"),
                ("used_by", "Used By"),
                ("info", "Info"),
                ("grants", "Grants"),
                ("script", "Script"),
            ],
        ),
        _ => ("info", &[("info", "Info"), ("script", "Script")]),
    }
}

// All SQL identifiers below are fixed catalog names. Object names are literals.
pub(super) fn grid_label(kind: &str, id: &str) -> Option<&'static str> {
    if !matches!(id, "constraints" | "referential" | "synonyms") {
        return None;
    }
    if (kind, id) == ("MATERIALIZED VIEW", "constraints") {
        return Some("Constraints");
    }
    layout(kind)
        .1
        .iter()
        .find(|(key, _)| *key == id)
        .map(|&(_, label)| label)
}

pub(super) fn lazy_grid(id: &str, label: &str) -> ObjectDetailTab {
    ObjectDetailTab {
        tab_id: id.into(),
        label: label.into(),
        kind: "lazy_grid".into(),
        columns: vec![],
        rows: vec![],
        text: None,
        kv: vec![],
    }
}

// Each key is unique within its owner. Restrict both branches to the same
// referenced owner, but keep referencing tables in other visible schemas.
fn metadata_sql(
    kind: &str,
    id: &str,
    s: &str,
    n: &str,
    parent: &str,
    legacy: bool,
) -> Option<String> {
    Some(match (kind, id) {
        ("INDEX", "constraints") => {
            let index_owner = if legacy {
                "NVL(index_owner, owner)"
            } else {
                "index_owner"
            };
            format!(
                "SELECT owner, table_name, constraint_name, constraint_type, status FROM all_constraints WHERE {index_owner}={s} AND index_name={n} ORDER BY owner, constraint_name"
            )
        }
        ("TABLE" | "VIEW" | "MATERIALIZED VIEW", "constraints") => {
            let condition = if legacy {
                "search_condition AS search_condition_vc"
            } else {
                "search_condition_vc"
            };
            format!(
                "SELECT constraint_name, constraint_type, status, {condition}, r_constraint_name FROM all_constraints WHERE owner={s} AND table_name={n}"
            )
        }
        ("TABLE", "referential") => format!(
            "SELECT owner, table_name, constraint_name, delete_rule, status
             FROM (
                 SELECT owner, table_name, constraint_name, delete_rule, status, constraint_type,
                        MAX(CASE WHEN constraint_type IN ('P','U') THEN 1 ELSE 0 END)
                        OVER (PARTITION BY CASE WHEN constraint_type='R' THEN r_constraint_name
                                               ELSE constraint_name END) AS matched
                 FROM all_constraints
                 WHERE (r_owner={s} AND constraint_type='R')
                    OR (owner={parent} AND table_name={n} AND constraint_type IN ('P','U'))
             ) WHERE matched=1 AND constraint_type='R'
             ORDER BY owner, table_name"
        ),
        (_, "synonyms") => format!(
            "SELECT /*+ NO_QUERY_TRANSFORMATION */ owner,synonym_name,db_link FROM all_synonyms WHERE table_owner={s} AND table_name={n} ORDER BY 1,2"
        ),
        _ => return None,
    })
}

// Oracle can reuse this cursor across both pages and across tables. The
// page bind restricts both the input and output, so a click fetches just
// one grid. SELECT names match Constraints and are relabelled for FKs.
pub(super) const TABLE_KEYS: &str = "
 SELECT CASE WHEN mode_id='R' THEN owner ELSE constraint_name END AS constraint_name,
        CASE WHEN mode_id='R' THEN table_name ELSE constraint_type END AS constraint_type,
        CASE WHEN mode_id='R' THEN constraint_name ELSE status END AS status,
        CASE WHEN mode_id='R' THEN delete_rule ELSE search_condition_vc END AS search_condition_vc,
        CASE WHEN mode_id='R' THEN status ELSE r_constraint_name END AS r_constraint_name
 FROM (
    SELECT mode_id, owner, table_name, constraint_name, status, delete_rule,
           search_condition_vc, r_constraint_name, constraint_type,
           MAX(CASE WHEN constraint_type IN ('P','U') THEN 1 ELSE 0 END)
           OVER (PARTITION BY CASE WHEN constraint_type='R' THEN r_constraint_name
                                   ELSE constraint_name END) AS matched
    FROM all_constraints CROSS JOIN (SELECT :1 AS mode_id FROM dual)
    WHERE (mode_id='R' AND r_owner=:2 AND constraint_type='R')
       OR (owner=:3 AND table_name=:4 AND (mode_id='C' OR constraint_type IN ('P','U')))
 ) WHERE mode_id='C' OR (matched=1 AND constraint_type='R')
 ORDER BY 1,2";

pub(super) fn bound_grid(
    kind: &str,
    id: &str,
    owner: &str,
    name: &str,
    legacy: bool,
) -> Option<(String, Vec<super::Value>)> {
    grid_label(kind, id)?;
    let mut bindings = vec![super::Value::String(owner.into())];
    let name_slot = if id == "referential" {
        bindings.push(super::Value::String(owner.into()));
        ":3"
    } else {
        ":2"
    };
    bindings.push(super::Value::String(name.into()));
    Some((
        metadata_sql(kind, id, ":1", name_slot, ":2", legacy)?,
        bindings,
    ))
}

/// Evaluate stored Oracle calendaring expressions in the database's time zone.
/// Keep the original timing columns even for a one-off or expired schedule.
pub(crate) fn calendar(kind: &str, owner: &str, name: &str) -> Option<String> {
    let s = sql_literal(&json!(owner));
    let n = sql_literal(&json!(name));
    let source = match kind {
        "SCHEDULE" => format!(
            "SELECT start_date, repeat_interval, end_date FROM all_scheduler_schedules WHERE owner={s} AND schedule_name={n}"
        ),
        "SCHEDULER JOB" | "WINDOW" => {
            let (view, filter, history) = if kind == "WINDOW" {
                (
                    "all_scheduler_windows",
                    format!("j.window_name={n}"),
                    "j.next_start_date,",
                )
            } else {
                (
                    "all_scheduler_jobs",
                    format!("j.owner={s} AND j.job_name={n}"),
                    "j.next_run_date,j.last_start_date,j.last_run_duration,",
                )
            };
            format!(
                "SELECT {history} COALESCE(j.start_date,s.start_date) start_date,
                COALESCE(j.repeat_interval,s.repeat_interval) repeat_interval,
                COALESCE(j.end_date,s.end_date) end_date
                FROM {view} j LEFT JOIN all_scheduler_schedules s ON
                s.owner=j.schedule_owner AND s.schedule_name=j.schedule_name WHERE {filter}"
            )
        }
        _ => return None,
    };
    // The thin transport cannot decode region IDs. Preserve the zone name
    // in displayed values and keep native timestamps for Oracle evaluation.
    let history = match kind {
        "WINDOW" => "TO_CHAR(t.next_start_date,'YYYY-MM-DD HH24:MI:SS TZR') next_start_date,",
        "SCHEDULER JOB" => "TO_CHAR(t.next_run_date,'YYYY-MM-DD HH24:MI:SS TZR') next_run_date,
            TO_CHAR(t.last_start_date,'YYYY-MM-DD HH24:MI:SS TZR') last_start_date,TO_CHAR(t.last_run_duration) last_run_duration,",
        _ => "",
    };
    Some(format!(
        "WITH FUNCTION run_at(expr VARCHAR2, first_run TIMESTAMP WITH TIME ZONE,
        last_run TIMESTAMP WITH TIME ZONE, idx NUMBER) RETURN VARCHAR2 IS
        after_time TIMESTAMP WITH TIME ZONE := SYSTIMESTAMP;
        dt TIMESTAMP WITH TIME ZONE;
    BEGIN
        IF expr IS NULL THEN
            IF idx=1 AND first_run >= after_time THEN dt := first_run; END IF;
        ELSE
            FOR i IN 1..idx LOOP
                DBMS_SCHEDULER.EVALUATE_CALENDAR_STRING(expr,first_run,after_time,dt);
                IF dt IS NULL OR dt > last_run THEN RETURN NULL; END IF;
                after_time := dt;
            END LOOP;
        END IF;
        RETURN TO_CHAR(dt,'YYYY-MM-DD HH24:MI:SS TZR');
    END;
    SELECT * FROM (SELECT run_at(t.repeat_interval,t.start_date,t.end_date,k.num) run_time,
        k.num occurrence,{history} TO_CHAR(t.start_date,'YYYY-MM-DD HH24:MI:SS TZR') start_date,
        t.repeat_interval,TO_CHAR(t.end_date,'YYYY-MM-DD HH24:MI:SS TZR') end_date FROM ({source}) t CROSS JOIN
        (SELECT LEVEL num FROM dual CONNECT BY LEVEL<=10) k)
    WHERE occurrence=1 OR run_time IS NOT NULL ORDER BY occurrence"
    ))
}

pub(in crate::db) fn projection(
    kind: &str,
    id: &str,
    owner: &str,
    name: &str,
    legacy: bool,
) -> Option<String> {
    let s = sql_literal(&json!(owner));
    let n = sql_literal(&json!(name));
    if let Some(sql) = metadata_sql(kind, id, &s, &n, &s, legacy) {
        return Some(sql);
    }
    let k = sql_literal(&json!(kind));
    let object = format!("owner={s} AND name={n}");
    if !legacy
        && matches!(
            (kind, id),
            ("SCHEDULE", "run_times") | ("SCHEDULER JOB", "scheduled_run_times")
        )
    {
        return calendar(kind, owner, name);
    }
    let job = format!("owner={s} AND job_name={n}");
    let queue = format!("owner={s} AND queue_table={n}");
    let plan = format!("FROM dba_rsrc_plan_directives WHERE plan={n} ORDER BY group_or_subplan");
    let delegate = if legacy { "" } else { ",delegate_option" };
    let sql = match (kind, id) {
        ("ROLE", "info") => format!(
            "SELECT role,password_required,authentication_type FROM dba_roles WHERE role={n}"
        ),
        ("ROLE", "role_grants") => format!(
            "SELECT granted_role,admin_option,default_role,LEVEL AS grant_depth,grantee,granted_role AS grant_path{delegate} FROM dba_role_privs START WITH grantee={n} CONNECT BY NOCYCLE PRIOR granted_role=grantee ORDER SIBLINGS BY granted_role"
        ),
        ("ROLE", "granted_to") => format!(
            "SELECT grantee,admin_option,default_role,LEVEL AS grant_depth,granted_role,grantee AS grant_path{delegate} FROM dba_role_privs START WITH granted_role={n} CONNECT BY NOCYCLE PRIOR grantee=granted_role ORDER SIBLINGS BY grantee"
        ),
        ("ROLE", "system_privileges") => format!(
            "SELECT privilege,admin_option FROM dba_sys_privs WHERE grantee={n} ORDER BY privilege"
        ),
        ("ROLE", "object_grants") => format!(
            "SELECT owner,table_name,privilege,grantor,grantable,{} FROM dba_tab_privs WHERE grantee={n} ORDER BY owner,table_name,privilege",
            if legacy { "NULL AS type" } else { "type" }
        ),
        ("ROLE","column_grants")=>format!("SELECT owner,table_name,column_name,privilege,grantable FROM dba_col_privs WHERE grantee={n} ORDER BY owner,table_name,column_name,privilege"),
        ("ROLE", "code_role_grants") => format!(
            "SELECT owner,object_name,object_type FROM dba_code_role_privs WHERE role={n} ORDER BY owner,object_name"
        ),
        ("PROFILE", "users") => format!(
            "SELECT username,account_status,created FROM dba_users WHERE profile={n} ORDER BY username"
        ),
        ("TABLESPACE", "properties") => {
            format!("SELECT * FROM user_tablespaces WHERE tablespace_name={n}")
        }
        ("TABLESPACE", "datafiles") => format!(
            "SELECT file_id,file_name,bytes,autoextensible,maxbytes,status,'DATAFILE' file_type FROM dba_data_files WHERE tablespace_name={n} UNION ALL SELECT file_id,file_name,bytes,autoextensible,maxbytes,status,'TEMPFILE' FROM dba_temp_files WHERE tablespace_name={n}"
        ),
        ("TABLESPACE", "free_space") => format!(
            "SELECT file_id,block_id,bytes,blocks FROM dba_free_space WHERE tablespace_name={n} ORDER BY file_id,block_id"
        ),
        ("TABLESPACE", "fragmentation") => format!(
            "SELECT file_id,COUNT(*) free_extents,MIN(bytes) smallest_bytes,MAX(bytes) largest_bytes,SUM(bytes) free_bytes FROM dba_free_space WHERE tablespace_name={n} GROUP BY file_id ORDER BY file_id"
        ),
        ("TABLESPACE", "objects") => format!(
            "SELECT owner,segment_name,segment_type,partition_name,bytes FROM dba_segments WHERE tablespace_name={n} ORDER BY owner,segment_name"
        ),
        ("TABLESPACE", "quotas") => format!(
            "SELECT username,bytes,max_bytes FROM dba_ts_quotas WHERE tablespace_name={n} ORDER BY username"
        ),
        ("TRIGGER", "columns") => format!(
            "SELECT table_owner,table_name,column_name,column_list,column_usage FROM all_trigger_cols WHERE trigger_owner={s} AND trigger_name={n}"
        ),
        ("DIRECTORY", "external_tables") => format!(
            "SELECT owner,table_name,directory_name,location FROM all_external_locations WHERE directory_name={n}"
        ),
        ("CONTEXT", "attributes") => {
            format!("SELECT namespace,attribute,value FROM session_context WHERE namespace={n}")
        }
        ("MATERIALIZED VIEW", "materialized_view_query") => {
            format!("SELECT query FROM all_mviews WHERE owner={s} AND mview_name={n}")
        }
        ("MATERIALIZED VIEW", "uses_materialized_view_log") => format!(
            "SELECT l.log_owner,l.master,l.log_table FROM all_mview_detail_relations d JOIN all_mview_logs l ON l.log_owner=d.detailobj_owner AND l.master=d.detailobj_name WHERE d.owner={s} AND d.mview_name={n}"
        ),
        ("MATERIALIZED VIEW LOG", "used_by_materialized_view") => format!(
            "SELECT owner,mview_name,detailobj_type FROM all_mview_detail_relations WHERE detailobj_owner={s} AND detailobj_name={n}"
        ),
        ("MATERIALIZED VIEW LOG", "data") => format!(
            "SELECT log_owner,master,log_table FROM all_mview_logs WHERE log_owner={s} AND master={n}"
        ),
        ("TYPE" | "TYPE BODY", "attributes_methods") => format!(
            "SELECT 'Attribute' member_kind,attr_name member_name,attr_type_name member_type,attr_no position_no FROM all_type_attrs WHERE owner={s} AND type_name={n} UNION ALL SELECT 'Method',method_name,method_type,method_no FROM all_type_methods WHERE owner={s} AND type_name={n} ORDER BY 1,4"
        ),
        (_, "arguments") if kind == "SCHEDULER JOB" => format!(
            "SELECT argument_position,argument_name,argument_type,value FROM all_scheduler_job_args WHERE {job} ORDER BY argument_position"
        ),
        (_, "arguments") => {
            let filter = if kind.starts_with("PACKAGE") {
                format!("package_name={n}")
            } else {
                format!("package_name IS NULL AND object_name={n}")
            };
            format!(
                "SELECT object_name,overload,position,argument_name,in_out,data_type,type_owner,type_name,defaulted FROM all_arguments WHERE owner={s} AND {filter} ORDER BY subprogram_id,sequence"
            )
        }
        (_, "code_role_grants") => format!(
            "SELECT object_type,role FROM dba_code_role_privs WHERE owner={s} AND object_name={n} AND object_type={}",
            if kind == "PACKAGE BODY" {
                "'PACKAGE'"
            } else {
                &k
            }
        ),
        ("JAVA CLASS", "source") => format!(
            "SELECT text FROM all_source WHERE owner={s} AND type='JAVA SOURCE' AND name IN
             (SELECT source FROM all_java_classes WHERE owner={s} AND name={n}) ORDER BY line"
        ),
        ("JAVA RESOURCE", "source") => format!(
            "SELECT object_name,object_type,status,created,last_ddl_time FROM all_objects
             WHERE owner={s} AND object_name={n} AND object_type={k}"
        ),
        ("JAVA SOURCE" | "JAVA CLASS" | "JAVA RESOURCE", "grants") if !legacy => format!(
            "SELECT grantee,grantor,privilege,grantable FROM all_tab_privs WHERE table_schema={s} AND table_name={n} AND type={k} ORDER BY 1,3"
        ),
        (_, "source" | "spec" | "body") => {
            let t = match id {
                "spec" => "'TYPE'",
                "body" => "'TYPE BODY'",
                _ => &k,
            };
            format!("SELECT text FROM all_source WHERE {object} AND type={t} ORDER BY line")
        }
        (_, "errors") => format!(
            "SELECT line,position,attribute,text FROM all_errors WHERE {object} AND type={k} ORDER BY sequence"
        ),
        (_, "uses") => format!(
            "SELECT referenced_owner,referenced_name,referenced_type,referenced_link_name FROM all_dependencies WHERE {object} AND type={k} ORDER BY 1,2,3"
        ),
        ("DATABASE LINK", "used_by") => format!(
            "SELECT owner,name,type,referenced_owner,referenced_name FROM all_dependencies WHERE referenced_link_name={n} AND owner={s}"
        ),
        (_, "used_by") => format!(
            "SELECT owner,name,type FROM all_dependencies WHERE referenced_owner={s} AND referenced_name={n} AND referenced_type={k} ORDER BY 1,2,3"
        ),
        (_, "grants") => format!(
            "SELECT grantee,grantor,privilege,grantable FROM all_tab_privs WHERE table_schema={s} AND table_name={n} ORDER BY 1,3"
        ),
        (_, "auditing") => {
            format!("SELECT * FROM dba_obj_audit_opts WHERE owner={s} AND object_name={n}")
        }
        (_, "policies") => format!(
            "SELECT policy_group,policy_name,pf_owner,package,function,enable FROM all_policies WHERE object_owner={s} AND object_name={n}"
        ),
        ("JOB CLASS", "jobs") => format!(
            "SELECT owner,job_name,state,enabled FROM all_scheduler_jobs WHERE job_class={n} ORDER BY owner,job_name"
        ),
        ("SCHEDULE", "jobs") => format!(
            "SELECT owner,job_name,state,TO_CHAR(next_run_date,'YYYY-MM-DD HH24:MI:SS TZR') next_run_date FROM all_scheduler_jobs WHERE schedule_owner={s} AND schedule_name={n} ORDER BY owner,job_name"
        ),
        ("SCHEDULE", "windows") => format!(
            "SELECT window_name,enabled,TO_CHAR(next_start_date,'YYYY-MM-DD HH24:MI:SS TZR') next_start_date FROM all_scheduler_windows WHERE schedule_owner={s} AND schedule_name={n}"
        ),
        ("SCHEDULE", "run_times") => format!(
            "SELECT start_date,repeat_interval,end_date FROM all_scheduler_schedules WHERE owner={s} AND schedule_name={n}"
        ),
        ("SCHEDULER JOB", "scheduled_run_times") => format!(
            "SELECT next_run_date,last_start_date,last_run_duration,start_date,repeat_interval,end_date FROM all_scheduler_jobs WHERE {job}"
        ),
        ("SCHEDULER JOB", "notifications") => format!(
            "SELECT recipient,sender,subject,event FROM all_scheduler_notifications WHERE {job}"
        ),
        ("SCHEDULER JOB", "run_log") => format!(
            "SELECT log_id,TO_CHAR(log_date,'YYYY-MM-DD HH24:MI:SS TZR') log_date,status,TO_CHAR(actual_start_date,'YYYY-MM-DD HH24:MI:SS TZR') actual_start_date,run_duration,error#,additional_info FROM all_scheduler_job_run_details WHERE {job} ORDER BY log_id DESC"
        ),
        ("WINDOW GROUP", "windows") => format!(
            "SELECT window_name FROM all_scheduler_wingroup_members WHERE window_group_name={n} ORDER BY window_name"
        ),
        ("WINDOW", "open_close_details") => format!(
            "SELECT log_id,TO_CHAR(log_date,'YYYY-MM-DD HH24:MI:SS TZR') log_date,operation,status,additional_info FROM all_scheduler_window_log WHERE window_name={n} ORDER BY log_id DESC"
        ),
        ("RESOURCE PLAN", "levels") => format!(
            "SELECT group_or_subplan,type,mgmt_p1,mgmt_p2,mgmt_p3,mgmt_p4,mgmt_p5,mgmt_p6,mgmt_p7,mgmt_p8 {plan}"
        ),
        ("RESOURCE PLAN", "parallelism") => {
            format!("SELECT group_or_subplan,parallel_degree_limit_p1 {plan}")
        }
        ("RESOURCE PLAN", "session_pool") => {
            format!("SELECT group_or_subplan,active_sess_pool_p1,queueing_p1 {plan}")
        }
        ("RESOURCE PLAN", "undo_pool") => format!("SELECT group_or_subplan,undo_pool {plan}"),
        ("RESOURCE PLAN", "execution_time") => {
            format!("SELECT group_or_subplan,max_est_exec_time {plan}")
        }
        ("RESOURCE PLAN", "group_switching") => {
            format!("SELECT group_or_subplan,switch_group,switch_time,switch_estimate {plan}")
        }
        ("RESOURCE PLAN", "idle_time") => {
            format!("SELECT group_or_subplan,max_idle_time,max_idle_blocker_time {plan}")
        }
        ("RESOURCE PLAN", "utilization") if legacy => {
            format!("SELECT group_or_subplan,max_utilization_limit {plan}")
        }
        ("RESOURCE PLAN", "utilization") => {
            format!("SELECT group_or_subplan,utilization_limit {plan}")
        }
        ("RESOURCE PLAN", "windows") => format!(
            "SELECT window_name,enabled,active FROM all_scheduler_windows WHERE resource_plan={n}"
        ),
        ("QUEUE", "general") => format!(
            "SELECT name,queue_table,queue_type,enqueue_enabled,dequeue_enabled,retention FROM all_queues WHERE {object}"
        ),
        ("QUEUE TABLE", "general") => format!(
            "SELECT queue_table,type,object_type,sort_order,recipients,message_grouping FROM all_queue_tables WHERE {queue}"
        ),
        ("QUEUE TABLE", "queues") => format!(
            "SELECT name,queue_type,enqueue_enabled,dequeue_enabled FROM all_queues WHERE {queue}"
        ),
        ("QUEUE", "subscribers") => format!(
            "SELECT consumer_name,address,protocol FROM all_queue_subscribers WHERE owner={s} AND queue_name={n}"
        ),
        ("QUEUE" | "QUEUE TABLE", "statistics" | "schedules") => {
            let filter = if kind == "QUEUE" { object } else { queue };
            if id == "statistics" {
                format!(
                    "SELECT q.name,a.waiting,a.ready,a.expired,a.average_wait FROM v$aq a JOIN (SELECT name,qid FROM all_queues WHERE {filter}) q ON q.qid=a.qid"
                )
            } else {
                format!(
                    "SELECT qname,destination,schedule_disabled,failures,last_error_msg FROM dba_queue_schedules WHERE schema={s} AND qname IN (SELECT name FROM all_queues WHERE {filter})"
                )
            }
        }
        ("TRANSFORM", "queues") => format!(
            "SELECT owner,queue_name,consumer_name,transformation FROM all_queue_subscribers WHERE transformation={s}||'.'||{n}"
        ),
        ("UNIFIED AUDIT POLICY", "policy_info") => format!(
            "SELECT audit_option,audit_option_type,object_schema,object_name FROM audit_unified_policies WHERE policy_name={n}"
        ),
        ("UNIFIED AUDIT POLICY", "policy_enablement") => {
            format!("SELECT * FROM audit_unified_enabled_policies WHERE policy_name={n}")
        }
        ("UNIFIED AUDIT POLICY", "audit_trail") => format!(
            "SELECT event_timestamp,dbusername,action_name,object_schema,object_name,return_code FROM unified_audit_trail WHERE INSTR(', '||unified_audit_policies||', ', ', '||{n}||', ')>0 AND ROWNUM<=500"
        ),
        _ => return None,
    };
    Some(sql)
}

impl OracleThinBackend {
    pub(super) async fn complete_pages(
        &self,
        kind: &str,
        owner: &str,
        name: &str,
        tabs: &mut Vec<ObjectDetailTab>,
    ) -> String {
        let (active, pages) = layout(kind);
        for &(id, label) in pages {
            if let Some(tab) = tabs.iter_mut().find(|tab| tab.tab_id == id) {
                tab.label = label.into();
                continue;
            }
            if grid_label(kind, id).is_some() {
                tabs.push(lazy_grid(id, label));
                continue;
            }
            let Some(sql) = projection(kind, id, owner, name, self.pre_12c) else {
                continue;
            };
            let source = kind != "JAVA RESOURCE" && matches!(id, "source" | "spec" | "body");
            let mut grid = make_grid(
                id,
                label,
                self.browser_rows(
                    &sql,
                    if source {
                        50001
                    } else {
                        crate::db::SCHEMA_DETAIL_LIMIT
                    },
                )
                .await,
            );
            if kind=="TABLESPACE" && id=="properties" && grid.kind=="grid" && grid.rows.is_empty(){
                grid=make_grid(id,label,self.browser_rows(&sql.replacen("user_tablespaces","dba_tablespaces",1),1).await);
            }
            if kind == "ROLE"
                && matches!(id, "role_grants" | "granted_to")
                && grid.kind == "grid"
                && let Err(error) = super::user::role_paths(&mut grid.rows)
            {
                grid.kind = "error".into();
                grid.text = Some(error.to_string());
                grid.rows.clear();
            }
            if source && grid.kind == "grid" && !grid.rows.is_empty() {
                if grid.rows.len() > 50000 {
                    grid.kind = "error".into();
                    grid.text = Some("Source exceeds the 50,000 line display limit.".into());
                } else {
                    grid.kind = "code".into();
                    grid.text = Some(
                        grid.rows
                            .iter()
                            .filter_map(|r| r.first()?.as_str())
                            .collect(),
                    );
                }
                grid.rows.clear();
                grid.columns.clear();
            }
            if kind == "MATERIALIZED VIEW LOG" && id == "data" {
                if let Some(table) = grid
                    .rows
                    .first()
                    .and_then(|r| r.get(2))
                    .and_then(|v| v.as_str())
                {
                    let sql = format!(
                        "SELECT * FROM {}.{} WHERE ROWNUM <= 200",
                        crate::db::sql_identifier(owner),
                        crate::db::sql_identifier(table)
                    );
                    grid = make_grid("log_data", label, self.browser_rows(&sql, 200).await);
                } else {
                    grid.tab_id = "log_data".into();
                }
            }
            tabs.push(grid);
        }
        tabs.sort_by_key(|t| {
            pages
                .iter()
                .position(|&(id, _)| id == t.tab_id || (id == "data" && t.tab_id == "log_data"))
                .unwrap_or(pages.len())
        });
        active.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn schema_layout_tracks_reference_pages_and_active_selection() {
        let mut count = 0;
        for line in include_str!("../../../docs/toad_schema_tabs.tsv")
            .lines()
            .skip(1)
        {
            let fields: Vec<_> = line.split('\t').collect();
            let kind = fields[0];
            if kind == "USER" || fields[3] == "-" {
                continue;
            }
            let (active, pages) = layout(kind);
            assert_eq!(
                pages.iter().map(|p| p.1).collect::<Vec<_>>().join("|"),
                fields[4],
                "{kind}"
            );
            assert_eq!(
                pages.iter().find(|p| p.0 == active).unwrap().1,
                fields[3],
                "{kind}"
            );
            let unique = pages
                .iter()
                .map(|p| p.0)
                .collect::<std::collections::HashSet<_>>();
            assert_eq!(unique.len(), pages.len());
            count += 1;
        }
        assert!(count >= 40);
    }

    #[test]
    fn schema_script_uses_resolved_names_and_rejects_other_types() {
        assert_eq!(
            script_query("O'Neil", "MATERIALIZED VIEW", "v'1").unwrap(),
            "SELECT DBMS_METADATA.GET_DDL('MATERIALIZED_VIEW','v''1','O''Neil') FROM dual"
        );
        for kind in ["USER", "ROLE", "PACKAGE", "TABLE'"] {
            assert!(script_query("HR", kind, "T").is_err());
        }
    }

    #[test]
    fn schema_scope_is_literal_and_missing_pages_cannot_generate_sql() {
        let sql = projection("PACKAGE BODY", "source", "O'Neil", "A'B", false).unwrap();
        assert!(sql.contains("owner='O''Neil' AND name='A''B' AND type='PACKAGE BODY'"));
        assert!(projection("ROLE", "drop", "SYS", "R", false).is_none());
        assert!(projection("TABLE", "properties", "HR", "T", false).is_none());
    }

    #[test]
    fn detail_filter_preserves_quoted_names_and_skips_partial_matches() {
        let (sql, limit) = Selection::Detail(" Mi'x_% ").query("catalog");
        assert_eq!(limit, 2);
        assert!(sql.contains("object_name IN (' Mi''x_% ', ' MI''X_% ')"));
        assert!(!sql.contains("INSTR"));
        let (sql, limit) = Selection::List(Some(" Mi'x_% ")).query("catalog");
        assert_eq!(limit, 2000);
        assert!(sql.contains("INSTR(UPPER(object_name), 'MI''X_%')"));
        assert!(
            Selection::List(None)
                .query("catalog")
                .0
                .contains("'' IS NULL")
        );
    }
}
