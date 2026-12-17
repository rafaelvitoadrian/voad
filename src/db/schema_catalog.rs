use super::sql_literal;
use serde_json::json;
pub(crate) fn catalog(owner: &str, kind: &str, name: &str) -> (&'static str, String) {
    let owner = sql_literal(&json!(owner));
    let name = sql_literal(&json!(name));
    let kind_literal = sql_literal(&json!(kind));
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

    if catalog.0.is_empty() {
        (
            "Object catalog",
            format!(
                "SELECT * FROM ALL_OBJECTS WHERE OWNER = {owner} AND OBJECT_NAME = {name} AND OBJECT_TYPE = {kind_literal};"
            ),
        )
    } else {
        (
            "Catalog properties",
            query(&owner, &name, catalog.0, catalog.1, catalog.2),
        )
    }
}
pub(crate) fn query(
    owner: &str,
    name: &str,
    view: &str,
    owner_column: &str,
    name_column: &str,
) -> String {
    let scope = if owner_column.is_empty() {
        String::new()
    } else {
        format!("{owner_column} = {owner} AND ")
    };
    // Project catalog data explicitly when SELECT * includes a LONG or an
    // Oracle object type that the scalar grid cannot decode reliably.
    let fields = match view {
        "ALL_CONSTRAINTS" => {
            "OWNER, CONSTRAINT_NAME, CONSTRAINT_TYPE, TABLE_NAME, \
                SEARCH_CONDITION_VC, R_OWNER, R_CONSTRAINT_NAME, DELETE_RULE, STATUS, \
                DEFERRABLE, DEFERRED, VALIDATED, GENERATED, BAD, RELY, LAST_CHANGE, \
                INDEX_OWNER, INDEX_NAME, INVALID, VIEW_RELATED"
        }
        "ALL_SCHEDULER_PROGRAM_ARGS" => {
            "OWNER, PROGRAM_NAME, ARGUMENT_NAME, ARGUMENT_POSITION, \
                ARGUMENT_TYPE, METADATA_ATTRIBUTE, DEFAULT_VALUE, OUT_ARGUMENT"
        }
        "ALL_RULES" => {
            "RULE_OWNER, RULE_NAME, RULE_CONDITION, RULE_EVALUATION_CONTEXT_OWNER, \
                RULE_EVALUATION_CONTEXT_NAME, RULE_COMMENT"
        }
        "ALL_XML_SCHEMAS" => {
            "OWNER, SCHEMA_URL, LOCAL, INT_OBJNAME, QUAL_SCHEMA_URL, \
                HIER_TYPE, BINARY, SCHEMA_ID, HIDDEN"
        }
        _ => "*",
    };

    let predicate = if view == "ALL_ARGUMENTS" && name_column == "OBJECT_NAME" {
        " AND PACKAGE_NAME IS NULL"
    } else {
        ""
    };
    format!("SELECT {fields}\n  FROM {view}\n WHERE {scope}{name_column} = {name}{predicate};")
}
