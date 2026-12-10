use super::*;
use anyhow::{bail, ensure};

#[cfg(test)]
pub(crate) const IDS: &[&str] = &[
    "AuditObjects1",
    "AuditSQL1",
    "mMultipleObjectPrivs",
    "OracleParameters1",
    "RedoLogManager1",
    "mCompareMultipleTables",
    "mCompareDatabases",
    "TableDuplicates1",
    "mSingleObjectCompare",
    "mConstraint",
    "mDBLink",
    "mSchedulerChains",
    "Job1",
    "mSchedulerJobs",
    "mSchedulerJobClasses",
    "mSchedulerPrograms",
    "mSchedulerSchedules",
    "mSchedulerWindows",
    "mSchedulerWindowGroups",
    "mAnalyticView",
    "mAttributeDimension",
    "mAuditPolicy",
    "mCluster",
    "Collection1",
    "mContext",
    "mDimension",
    "mHierarchy",
    "mInMemoryJoinGroup",
    "mMaterializedView",
    "mSnapshotLog",
    "Object1",
    "mPolicy",
    "mPolicyGroup",
    "mQueue",
    "mQueueTable",
    "mRefreshGroup",
    "mRedactionPolicy",
    "mTransformation",
    "mZoneMaps",
    "mCDBResourcePlan",
    "mCredential",
    "mDirectory",
    "mEdition",
    "mFlashbackArchive",
    "mLibrary",
    "bbCreatePluggableDatabase",
    "mProfile",
    "mResourceGroup",
    "mResourcePlan",
    "mRollbackSegment",
    "mUnifiedAuditPolicy",
    "mLogMiner",
    "mSegmentAdvisor",
    "dxbbProjectLucy",
    "TablespaceMap1",
    "dxBarButton3",
    "bbTraceFileBrowser",
    "mUndoAdvisor",
    "dxBarButton17",
    "mDataSubsetWizard",
    "dxExportFileBrowser",
    "mExportWizard",
    "mGenerateDatabaseScript",
    "mGenerateSchemaScript",
    "ExportTableasFlatFile1",
    "dxBarButton18",
    "ImportUtilityWizard1",
    "mSQLLoaderInterface",
    "DataPumpManager",
    "AddmReport1",
    "bbASHBrowser",
    "bbAWRBrowser",
    "InstanceMonitor1",
    "dxBarButton10",
    "mIndexMonitoring",
    "DatabaseMonitor1",
    "dxbbStatsPackBrowser",
    "dxBarButton21",
    "mTopSessionFinder",
    "bbAnalyzeObjects",
    "bbSingleStatementTuner",
    "bbAutoIndex",
    "dxBarButton19",
    "EstimateTableSize1",
    "bbOracleTuningAdvisor",
    "PinnedCode1",
    "mRebuildMultipleIndexes",
    "RebuildTable1",
    "mAnalyzeChainedRows",
    "dxBarButton15",
    "CodeRoadMap",
    "bbCXMetricsHistory",
    "dxBarButton4",
    "dxBarButton1",
    "DataBrowser1",
    "dxBarButton20",
    "dxBarButton29",
];

pub(super) fn field(key: &'static str, label: &'static str, default: &'static str) -> Field {
    Field {
        key,
        label,
        default,
        required: true,
        kind: FieldKind::Text,
    }
}
pub(super) fn optional(key: &'static str, label: &'static str, default: &'static str) -> Field {
    Field {
        required: false,
        ..field(key, label, default)
    }
}
pub(super) fn sql(key: &'static str, label: &'static str, default: &'static str) -> Field {
    Field {
        kind: FieldKind::Sql,
        ..field(key, label, default)
    }
}
pub(super) fn password(key: &'static str) -> Field {
    Field {
        kind: FieldKind::Password,
        ..field(key, "Password", "")
    }
}
pub(super) fn choice(
    key: &'static str,
    label: &'static str,
    choices: &'static [&'static str],
) -> Field {
    Field {
        kind: FieldKind::Choice(choices),
        ..field(key, label, choices[0])
    }
}
#[cfg(test)]
pub(crate) fn definitions() -> impl Iterator<Item = Definition> {
    IDS.iter().filter_map(|id| definition(id))
}

pub(crate) fn definition(id: &str) -> Option<Definition> {
    let (canonical, title) = match id {
        "AuditObjects1" => ("AuditObjects1", "Audit Objects"),
        "AuditSQL1" => ("AuditSQL1", " Sys Privs"),
        "mMultipleObjectPrivs" => ("mMultipleObjectPrivs", "Multiple Object Privileges"),
        "OracleParameters1" => ("OracleParameters1", "Oracle Parameters"),
        "RedoLogManager1" => ("RedoLogManager1", "Redo Log Manager"),
        "mCompareMultipleTables" => ("mCompareMultipleTables", "Multiple Tables"),
        "mCompareDatabases" => ("mCompareDatabases", "Databases"),
        "TableDuplicates1" => ("TableDuplicates1", "Data Duplicates"),
        "mSingleObjectCompare" => ("mSingleObjectCompare", "Single Objects"),
        "mConstraint" => ("create:Constraint", "Constraint"),
        "mDBLink" => ("create:DBLink", "DB Link"),
        "mSchedulerChains" => ("create:Chain", "Chain"),
        "Job1" => ("create:DBMSJob", "DBMS Job"),
        "mSchedulerJobs" => ("create:SchedulerJob", "Job"),
        "mSchedulerJobClasses" => ("create:JobClass", "Job Class"),
        "mSchedulerPrograms" => ("create:Program", "Program"),
        "mSchedulerSchedules" => ("create:Schedule", "Schedule"),
        "mSchedulerWindows" => ("create:Window", "Window"),
        "mSchedulerWindowGroups" => ("create:WindowGroup", "Window Group"),
        "mAnalyticView" => ("create:AnalyticView", "Analytic View"),
        "mAttributeDimension" => ("create:AttributeDimension", "Attribute Dimension"),
        "mAuditPolicy" => ("create:AuditPolicy", "Audit Policy"),
        "mCluster" => ("create:Cluster", "Cluster"),
        "Collection1" => ("create:Collection", "Collection..."),
        "mContext" => ("create:Context", "Context"),
        "mDimension" => ("create:Dimension", "Dimension"),
        "mHierarchy" => ("create:Hierarchy", "Hierarchy"),
        "mInMemoryJoinGroup" => ("create:InMemoryJoinGroup", "In Memory Join Group"),
        "mMaterializedView" => ("create:Snapshot", "Materialized View"),
        "mSnapshotLog" => ("create:SnapshotLog", "Materialized View Log"),
        "Object1" => ("create:Object", "Object..."),
        "mPolicy" => ("create:Policy", "Policy"),
        "mPolicyGroup" => ("create:PolicyGroup", "Policy Group"),
        "mQueue" => ("create:Queue", "Queue"),
        "mQueueTable" => ("create:QueueTable", "Queue Table"),
        "mRefreshGroup" => ("create:RefreshGroup", "Refresh Group"),
        "mRedactionPolicy" => ("create:RedactionPolicy", "Redaction Policy"),
        "mTransformation" => ("create:Transformation", "Transformation"),
        "mZoneMaps" => ("create:ZoneMap", "Zone Map"),
        "mCDBResourcePlan" => ("create:CDBResourcePlan", "CDB Resource Plan"),
        "mCredential" => ("create:Credential", "Credential"),
        "mDirectory" => ("create:Directory", "Directory"),
        "mEdition" => ("create:Edition", "Edition"),
        "mFlashbackArchive" => ("create:FlashbackArchive", "Flashback Archive"),
        "mLibrary" => ("create:Library", "Library"),
        "bbCreatePluggableDatabase" => ("create:PluggableDatabase", "Pluggable Database..."),
        "mProfile" => ("create:Profile", "Profile"),
        "mResourceGroup" => ("create:ResourceGroup", "Resource Consumer Group"),
        "mResourcePlan" => ("create:ResourcePlan", "Resource Plan"),
        "mRollbackSegment" => ("create:Rollback", "Rollback Segment"),
        "mUnifiedAuditPolicy" => ("create:UnifiedAuditPolicy", "Unified Audit Policy"),
        "mLogMiner" => ("mLogMiner", "LogMiner"),
        "mSegmentAdvisor" => ("mSegmentAdvisor", "Segment Advisor (OEM)"),
        "dxbbProjectLucy" => ("dxbbProjectLucy", "Spotlight Cloud"),
        "TablespaceMap1" => ("TablespaceMap1", "Tablespace Map"),
        "dxBarButton3" => ("dxBarButton3", "TKProf Wizard"),
        "bbTraceFileBrowser" => ("bbTraceFileBrowser", "Trace File Browser"),
        "mUndoAdvisor" => ("mUndoAdvisor", "Undo Advisor (OEM)"),
        "dxBarButton17" => ("dxBarButton17", "Data Pump Export"),
        "mDataSubsetWizard" => ("mDataSubsetWizard", "Data Subset Wizard"),
        "dxExportFileBrowser" => ("dxExportFileBrowser", "Export File Browser"),
        "mExportWizard" => ("mExportWizard", "Export Utility Wizard"),
        "mGenerateDatabaseScript" => ("mGenerateDatabaseScript", "Generate Database Script"),
        "mGenerateSchemaScript" => ("mGenerateSchemaScript", "Generate Schema Script"),
        "ExportTableasFlatFile1" => ("ExportTableasFlatFile1", "Table as Flat File..."),
        "dxBarButton18" => ("dxBarButton18", "Data Pump Import"),
        "ImportUtilityWizard1" => ("ImportUtilityWizard1", "Import Utility Wizard"),
        "mSQLLoaderInterface" => ("mSQLLoaderInterface", "SQL*Loader Wizard"),
        "DataPumpManager" => ("DataPumpManager", "Data Pump Job Manager"),
        "AddmReport1" => ("AddmReport1", "AWR Reports (OEM)"),
        "bbASHBrowser" => ("bbASHBrowser", "ASH Browser (OEM)"),
        "bbAWRBrowser" => ("bbAWRBrowser", "AWR Browser (OEM)"),
        "InstanceMonitor1" => ("InstanceMonitor1", "Database Monitor"),
        "dxBarButton10" => ("dxBarButton10", "Database Probe"),
        "mIndexMonitoring" => ("mIndexMonitoring", "Index Monitoring"),
        "DatabaseMonitor1" => ("DatabaseMonitor1", "Instance Manager"),
        "dxbbStatsPackBrowser" => ("dxbbStatsPackBrowser", "StatsPack Browser"),
        "dxBarButton21" => ("dxBarButton21", "SQL Tracker"),
        "mTopSessionFinder" => ("mTopSessionFinder", "Top Session Finder"),
        "bbAnalyzeObjects" => ("bbAnalyzeObjects", "Analyze Objects"),
        "bbSingleStatementTuner" => ("bbSingleStatementTuner", "Auto Optimize SQL"),
        "bbAutoIndex" => ("bbAutoIndex", "DBMS Auto Index"),
        "dxBarButton19" => ("dxBarButton19", "DBMS Redefinition Wizard"),
        "EstimateTableSize1" => ("EstimateTableSize1", "Estimate Table/Index Size"),
        "bbOracleTuningAdvisor" => ("bbOracleTuningAdvisor", "Oracle Tuning Advisor (OEM)"),
        "PinnedCode1" => ("PinnedCode1", "Pinned Code"),
        "mRebuildMultipleIndexes" => ("mRebuildMultipleIndexes", "Rebuild Multiple Objects"),
        "RebuildTable1" => ("RebuildTable1", "Rebuild Table"),
        "mAnalyzeChainedRows" => ("mAnalyzeChainedRows", "Repair Chained Rows"),
        "dxBarButton15" => ("dxBarButton15", "Resource Plan Scheduling"),
        "CodeRoadMap" => ("CodeRoadMap", "Code Road Map"),
        "bbCXMetricsHistory" => ("bbCXMetricsHistory", "Code Analysis Metrics History"),
        "dxBarButton4" => ("dxBarButton4", "HTML Schema Doc Generator"),
        "dxBarButton1" => ("dxBarButton1", "HTML Database Doc Generator"),
        "DataBrowser1" => ("DataBrowser1", "Master Detail Browser"),
        "dxBarButton20" => ("dxBarButton20", "Reports Manager"),
        "dxBarButton29" => ("dxBarButton29", "Sensitive Data Protection Search"),
        _ => return None,
    };
    if let Some(kind) = canonical.strip_prefix("create:") {
        return Some(Definition {
            id: canonical,
            title,
            fields: super::create::fields(kind),
            operations: &["Create"],
        });
    }
    let (fields, operations): (Vec<Field>, &'static [&'static str]) = match canonical {
        "AuditObjects1" => (
            vec![
                field("schema", "Schema", ""),
                optional("name", "Object", ""),
                choice(
                    "privilege",
                    "Operation",
                    &["SELECT", "INSERT", "UPDATE", "DELETE", "EXECUTE", "ALL"],
                ),
            ],
            &["Inspect", "Enable", "Disable"],
        ),
        "AuditSQL1" => (
            vec![choice(
                "privilege",
                "Audit option",
                &[
                    "SESSION",
                    "TABLE",
                    "VIEW",
                    "PROCEDURE",
                    "ALTER SYSTEM",
                    "USER",
                    "ROLE",
                    "SYSTEM GRANT",
                ],
            )],
            &["Inspect", "Enable", "Disable"],
        ),
        "mMultipleObjectPrivs" => (
            vec![
                field("schema", "Schema", ""),
                field("objects", "Objects, separated by commas", ""),
                field("grantees", "Users or roles", ""),
                choice(
                    "privilege",
                    "Privilege",
                    &[
                        "SELECT",
                        "INSERT",
                        "UPDATE",
                        "DELETE",
                        "EXECUTE",
                        "REFERENCES",
                        "ALTER",
                        "INDEX",
                    ],
                ),
                choice("grant_option", "Grant option", &["FALSE", "TRUE"]),
            ],
            &["Inspect", "Grant", "Revoke"],
        ),
        "OracleParameters1" => (
            vec![
                optional("parameter", "Parameter", ""),
                optional("value", "Value", ""),
                choice("scope", "Scope", &["MEMORY", "SPFILE", "BOTH"]),
            ],
            &["Inspect", "Set session", "Set system"],
        ),
        "RedoLogManager1" => (
            vec![
                optional("group", "Group number", ""),
                optional("path", "Server file path", ""),
                optional("size", "Size in MB", "100"),
            ],
            &["Inspect", "Switch", "Checkpoint", "Add group", "Drop group"],
        ),
        "mCompareDatabases" => (
            vec![field(
                "types",
                "Database object types",
                "TABLESPACE,USER,ROLE,PROFILE,DIRECTORY",
            )],
            &["Compare"],
        ),
        "mCompareMultipleTables" | "mSingleObjectCompare" => (
            vec![
                field("schema", "Source schema", ""),
                field("target_schema", "Target schema", ""),
                optional("tables", "Tables, separated by commas", ""),
                optional("name", "Object name", ""),
                choice(
                    "type",
                    "Object type",
                    &[
                        "TABLE",
                        "VIEW",
                        "PROCEDURE",
                        "FUNCTION",
                        "PACKAGE",
                        "INDEX",
                        "SEQUENCE",
                        "TRIGGER",
                    ],
                ),
            ],
            &["Compare"],
        ),
        "TableDuplicates1" => (
            vec![
                field("schema", "Schema", ""),
                field("name", "Table", ""),
                field("columns", "Comparison columns", ""),
            ],
            &["Find duplicates"],
        ),
        "mLogMiner" => (
            vec![
                optional("path", "Redo log on database server", ""),
                optional("start_scn", "Start SCN", ""),
                optional("end_scn", "End SCN", ""),
            ],
            &["Add log", "Start", "Read changes", "End"],
        ),
        "mSegmentAdvisor" => (
            vec![
                field("schema", "Schema", ""),
                field("name", "Segment", ""),
                choice(
                    "type",
                    "Segment type",
                    &["TABLE", "INDEX", "TABLE PARTITION", "INDEX PARTITION"],
                ),
            ],
            &["Analyze"],
        ),
        "dxbbProjectLucy" => (
            vec![field(
                "url",
                "Spotlight HTTPS URL",
                "https://app.spotlightcloud.io/",
            )],
            &["Open Spotlight"],
        ),
        "TablespaceMap1" => (
            vec![optional("tablespace", "Tablespace filter", "")],
            &["Inspect"],
        ),
        "dxBarButton3" => (
            vec![
                field("executable", "TKProf executable", "tkprof"),
                field("input", "Input trace file", ""),
                field("output", "Output report file", ""),
                choice(
                    "sort",
                    "Sort",
                    &["exeela", "fchela", "prsela", "exeqry", "fchqry"],
                ),
            ],
            &["Generate report"],
        ),
        "bbTraceFileBrowser" => (
            vec![optional("path", "Local trace file", "")],
            &["Database trace locations", "Open local file"],
        ),
        "mUndoAdvisor" => (
            vec![optional("retention", "Desired retention seconds", "900")],
            &["Inspect", "Set retention"],
        ),
        "dxBarButton17" | "dxBarButton18" => (
            vec![
                field("directory", "Oracle DIRECTORY object", ""),
                field("dumpfile", "Dump file name", ""),
                field("schema", "Schema", ""),
                field("job", "Job name", ""),
                choice(
                    "table_exists",
                    "Existing tables",
                    &["SKIP", "APPEND", "TRUNCATE", "REPLACE"],
                ),
            ],
            &["Start job"],
        ),
        "mExportWizard" | "ImportUtilityWizard1" => (
            vec![
                field(
                    "executable",
                    "Oracle utility executable",
                    if canonical == "mExportWizard" {
                        "exp"
                    } else {
                        "imp"
                    },
                ),
                field("service", "Oracle Net wallet alias", ""),
                field("file", "Dump file", ""),
                field("schema", "Schema", ""),
            ],
            &["Run utility"],
        ),
        "mSQLLoaderInterface" => (
            vec![
                field("executable", "SQL*Loader executable", "sqlldr"),
                field("service", "Oracle Net wallet alias", ""),
                field("control", "Control file", ""),
                field("data", "Data file", ""),
                field("log", "Log file", ""),
                field("bad", "Rejected records file", ""),
            ],
            &["Load"],
        ),
        "dxExportFileBrowser" => (
            vec![
                field("directory", "Oracle DIRECTORY object", ""),
                field("dumpfile", "Dump file name", ""),
            ],
            &["Inspect dump"],
        ),
        "mDataSubsetWizard" | "ExportTableasFlatFile1" => (
            vec![
                sql("query", "SELECT to export", ""),
                choice("format", "File format", &["CSV", "JSON", "INSERT"]),
                optional("target", "INSERT destination", ""),
            ],
            &["Export"],
        ),
        "mGenerateDatabaseScript" | "mGenerateSchemaScript" => (
            vec![
                field("schema", "Schema", ""),
                optional("types", "Object types", ""),
                optional("names", "Object names", ""),
            ],
            &["Generate"],
        ),
        "DataPumpManager" => (
            vec![
                optional("schema", "Job owner", ""),
                optional("job", "Job name", ""),
            ],
            &["Inspect", "Stop job", "Resume job"],
        ),
        "AddmReport1" => (
            vec![
                field("begin_snap", "Begin snapshot ID", ""),
                field("end_snap", "End snapshot ID", ""),
            ],
            &["AWR report", "ADDM report"],
        ),
        "bbASHBrowser" => (vec![field("minutes", "Last minutes", "15")], &["Inspect"]),
        "bbAWRBrowser" => (vec![], &["Inspect", "Create snapshot"]),
        "InstanceMonitor1" | "dxBarButton10" | "DatabaseMonitor1" | "mTopSessionFinder" => {
            (vec![], &["Refresh"])
        }
        "mIndexMonitoring" => (
            vec![field("schema", "Schema", ""), optional("name", "Index", "")],
            &["Inspect", "Start monitoring", "Stop monitoring"],
        ),
        "dxbbStatsPackBrowser" => (vec![], &["Inspect"]),
        "dxBarButton21" => (vec![optional("sql_id", "SQL ID", "")], &["Refresh"]),
        "bbAnalyzeObjects" => (
            vec![field("schema", "Schema", ""), optional("name", "Table", "")],
            &["Gather statistics"],
        ),
        "bbSingleStatementTuner" | "bbOracleTuningAdvisor" => {
            (vec![field("sql_id", "SQL ID", "")], &["Tune"])
        }
        "bbAutoIndex" => (
            vec![choice("mode", "Mode", &["OFF", "REPORT ONLY", "IMPLEMENT"])],
            &["Inspect", "Configure"],
        ),
        "dxBarButton19" => (
            vec![
                field("schema", "Schema", ""),
                field("name", "Original table", ""),
                field("interim", "Interim table", ""),
                optional("mapping", "Column mapping", ""),
            ],
            &[
                "Check eligibility",
                "Start",
                "Copy dependents",
                "Synchronize",
                "Finish",
                "Abort",
            ],
        ),
        "EstimateTableSize1" => (
            vec![
                field("tablespace", "Tablespace", "USERS"),
                field("rows", "Expected rows", "100000"),
                field("average", "Average row bytes", "100"),
                field("pctfree", "PCTFREE", "10"),
                Field {
                    required: false,
                    ..sql("index_ddl", "CREATE INDEX statement", "")
                },
            ],
            &["Estimate table", "Estimate index"],
        ),
        "PinnedCode1" => (
            vec![
                field("schema", "Schema", ""),
                optional("name", "Object", ""),
                choice("flag", "Object category", &["P", "T", "R", "Q"]),
            ],
            &["Inspect", "Keep", "Unkeep"],
        ),
        "mRebuildMultipleIndexes" => (
            vec![
                field("schema", "Schema", ""),
                field("objects", "Index names", ""),
            ],
            &["Rebuild"],
        ),
        "RebuildTable1" => (
            vec![
                field("schema", "Schema", ""),
                field("name", "Table", ""),
                field("tablespace", "Destination tablespace", ""),
            ],
            &["Move table"],
        ),
        "mAnalyzeChainedRows" => (
            vec![
                field("schema", "Schema", ""),
                field("name", "Table", ""),
                field("tablespace", "Destination tablespace", ""),
            ],
            &["Inspect", "Repair"],
        ),
        "dxBarButton15" => (
            vec![
                field("name", "Job name", ""),
                field("plan", "Resource plan", ""),
                field("interval", "Repeat interval", "FREQ=DAILY"),
            ],
            &["Schedule"],
        ),
        "CodeRoadMap" => (
            vec![field("schema", "Schema", ""), field("name", "Object", "")],
            &["Dependencies"],
        ),
        "bbCXMetricsHistory" => (
            vec![
                field("schema", "Schema", ""),
                field("name", "Source object", ""),
            ],
            &["Analyze source"],
        ),
        "dxBarButton4" => (vec![field("schema", "Schema", "")], &["Generate HTML"]),
        "dxBarButton1" => (vec![], &["Generate HTML"]),
        "DataBrowser1" => (
            vec![
                field("schema", "Schema", ""),
                field("name", "Master table", ""),
                optional("key_column", "Master key column", ""),
                optional("key_value", "Master key value", ""),
                optional("detail", "Detail table", ""),
                optional("foreign_column", "Detail foreign key column", ""),
            ],
            &["Master rows", "Relationships", "Detail rows"],
        ),
        "dxBarButton20" => (
            vec![
                sql("query", "Report SELECT", ""),
                choice("format", "File format", &["CSV", "JSON"]),
            ],
            &["Generate report"],
        ),
        "dxBarButton29" => (
            vec![
                field("schema", "Schema", ""),
                field("pattern", "Column or comment pattern", "%EMAIL%"),
            ],
            &["Search"],
        ),
        _ => return None,
    };
    Some(Definition {
        id: canonical,
        title,
        fields,
        operations,
    })
}

pub(super) fn build(id: &str, v: &Values, op: &str) -> Result<Plan> {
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
    let schema = || identifier(value(v, "schema"));
    let name = || identifier(value(v, "name"));
    let q = || qualified(v);
    let read = Plan::read;
    let write = Plan::write;
    let packed = |sql: String, write| Plan::Sql {
        statements: vec![sql],
        write,
        pack: Some("DIAGNOSTIC"),
    };
    Ok(match id {
        "AuditObjects1" => match op {
            "Inspect" => read(format!("SELECT * FROM dba_obj_audit_opts WHERE owner={} ORDER BY object_name",text("schema"))),
            _ => write(format!("{} {} ON {}{}",if op=="Enable" {"AUDIT"} else {"NOAUDIT"},value(v,"privilege"),q()?,if op=="Enable" {" BY ACCESS"}else{""})),
        },
        "AuditSQL1" => match op {
            "Inspect" => read("SELECT * FROM dba_stmt_audit_opts UNION ALL SELECT * FROM dba_priv_audit_opts".into()),
            _ => write(format!("{} {}",if op=="Enable" {"AUDIT"} else {"NOAUDIT"},value(v,"privilege"))),
        },
        "mMultipleObjectPrivs" => {
            if op=="Inspect" {return Ok(read(format!("SELECT * FROM dba_tab_privs WHERE owner={} ORDER BY table_name,grantee",text("schema"))));}
            let objects=names(value(v,"objects"))?;let grantees=names(value(v,"grantees"))?;
            ensure!(!objects.is_empty() && !grantees.is_empty(),"Choose objects and grantees");
            let mut statements=Vec::new();
            for object in objects { for grantee in &grantees {
                statements.push(if op=="Grant" {format!("GRANT {} ON {}.{} TO {}{}",value(v,"privilege"),schema()?,identifier(&object)?,identifier(grantee)?,if value(v,"grant_option")=="TRUE" {" WITH GRANT OPTION"}else{""})}
                else {format!("REVOKE {} ON {}.{} FROM {}",value(v,"privilege"),schema()?,identifier(&object)?,identifier(grantee)?)});
            }}
            Plan::Sql{statements,write:true,pack:None}
        }
        "OracleParameters1" => match op {
            "Inspect" => read(format!("SELECT name,value,isdefault,isses_modifiable,issys_modifiable FROM v$parameter WHERE name LIKE {} ORDER BY name",literal(&format!("%{}%",value(v,"parameter"))))),
            "Set session" => write(format!("ALTER SESSION SET {}={}",identifier(value(v,"parameter"))?,text("value"))),
            _ => write(format!("ALTER SYSTEM SET {}={} SCOPE={}",identifier(value(v,"parameter"))?,text("value"),value(v,"scope"))),
        },
        "RedoLogManager1" => match op {
            "Inspect" => read("SELECT l.group#,l.thread#,l.sequence#,l.bytes,l.members,l.archived,l.status,f.member FROM v$log l JOIN v$logfile f ON f.group#=l.group# ORDER BY l.group#".into()),
            "Switch" => write("ALTER SYSTEM SWITCH LOGFILE".into()),
            "Checkpoint" => write("ALTER SYSTEM CHECKPOINT".into()),
            "Add group" => {ensure!(!value(v,"path").is_empty(),"Server path is required");write(format!("ALTER DATABASE ADD LOGFILE GROUP {} {} SIZE {}M",number(v,"group",1,65535)?,text("path"),number(v,"size",4,1048576)?))},
            _ => write(format!("ALTER DATABASE DROP LOGFILE GROUP {}",number(v,"group",1,65535)?)),
        },
        "mCompareMultipleTables" => Plan::Compare{source:value(v,"schema").into(),target:value(v,"target_schema").into(),tables:names(value(v,"tables"))?,data:true,object:None},
        "mSingleObjectCompare" => {name()?;Plan::Compare{source:value(v,"schema").into(),target:value(v,"target_schema").into(),tables:vec![],data:false,object:Some((value(v,"type").into(),value(v,"name").into()))}},
        "mCompareDatabases" => {
            let types=names(value(v,"types"))?;
            ensure!(!types.is_empty() && types.iter().all(|kind|["TABLESPACE","USER","ROLE","PROFILE","DIRECTORY"].contains(&kind.as_str())),"Choose TABLESPACE, USER, ROLE, PROFILE or DIRECTORY");
            Plan::CompareDatabases(types)
        },
        "TableDuplicates1" => {
            let columns=names(value(v,"columns"))?.iter().map(|item|identifier(item)).collect::<Result<Vec<_>>>()?.join(",");
            ensure!(!columns.is_empty(),"Choose comparison columns");
            read(format!("SELECT {columns},COUNT(*) AS duplicate_count FROM {} GROUP BY {columns} HAVING COUNT(*)>1",q()?))
        }
        "mLogMiner" => match op {
            "Add log" => {ensure!(!value(v,"path").is_empty(),"Redo file path is required");write(format!("BEGIN DBMS_LOGMNR.ADD_LOGFILE(logfilename=>{},options=>DBMS_LOGMNR.ADDFILE); END;",text("path")))},
            "Start" => write(format!("BEGIN DBMS_LOGMNR.START_LOGMNR(startScn=>{},endScn=>{},options=>DBMS_LOGMNR.DICT_FROM_ONLINE_CATALOG); END;",number(v,"start_scn",1,u64::MAX)?,number(v,"end_scn",1,u64::MAX)?)),
            "Read changes" => read("SELECT scn,timestamp,operation,seg_owner,seg_name,sql_redo,sql_undo FROM v$logmnr_contents".into()),
            _ => write("BEGIN DBMS_LOGMNR.END_LOGMNR; END;".into()),
        },
        "mSegmentAdvisor" => super::reports::segment_advisor_plan(v)?,
        "dxbbProjectLucy" => Plan::Spotlight(value(v,"url").into()),
        "TablespaceMap1" => read(format!("SELECT tablespace_name,file_id,block_id,blocks,owner,segment_name,segment_type FROM dba_extents WHERE tablespace_name LIKE {} ORDER BY tablespace_name,file_id,block_id",literal(&format!("%{}%",value(v,"tablespace"))))),
        "dxBarButton3" => {
            ensure!(std::path::Path::new(value(v,"input")).is_file(),"Choose an existing trace file");
            ensure!(!std::path::Path::new(value(v,"output")).exists(),"Output report already exists");
            Plan::External{write:false,executable:value(v,"executable").into(),arguments:vec![value(v,"input").into(),value(v,"output").into(),format!("sort={}",value(v,"sort"))]}
        }
        "bbTraceFileBrowser" => if op=="Database trace locations" {read("SELECT name,value FROM v$diag_info ORDER BY name".into())}else{Plan::TraceFile{path:value(v,"path").into(),content:None}},
        "mUndoAdvisor" => if op=="Inspect" {read("SELECT begin_time,end_time,undoblks,txncount,maxquerylen,tuned_undoretention,ssolderrcnt,nospaceerrcnt FROM v$undostat ORDER BY begin_time DESC".into())}else{write(format!("ALTER SYSTEM SET undo_retention={} SCOPE=BOTH",number(v,"retention",1,31536000)?))},
        "dxBarButton17" | "dxBarButton18" => super::reports::data_pump_plan(v,id=="dxBarButton18")?,
        "mExportWizard" | "ImportUtilityWizard1" => {
            identifier(value(v,"schema"))?;
            ensure!(!value(v,"service").contains(['\r','\n',' ']),"Invalid Oracle Net alias");
            Plan::External{write:id=="ImportUtilityWizard1",executable:value(v,"executable").into(),arguments:vec![format!("userid=/@{}",value(v,"service")),format!("file={}",value(v,"file")),format!("{}={}",if id=="mExportWizard" {"owner"}else{"fromuser"},value(v,"schema"))]}
        }
        "mSQLLoaderInterface" => Plan::External{write:true,executable:value(v,"executable").into(),arguments:vec![format!("userid=/@{}",value(v,"service")),format!("control={}",value(v,"control")),format!("data={}",value(v,"data")),format!("log={}",value(v,"log")),format!("bad={}",value(v,"bad"))]},
        "dxExportFileBrowser" => super::reports::dump_info_plan(v)?,
        "mDataSubsetWizard" | "ExportTableasFlatFile1" | "dxBarButton20" => {
            let statement=super::reports::select_only(value(v,"query"))?;
            Plan::Dataset{query:statement,format:if value(v,"format")=="INSERT" {format!("INSERT {}",value(v,"target"))}else{value(v,"format").into()}}
        }
        "mGenerateDatabaseScript" | "mGenerateSchemaScript" => Plan::ExportDdl{schema:value(v,"schema").into(),types:value(v,"types").split(',').map(str::trim).filter(|x|!x.is_empty()).map(str::to_uppercase).collect(),names:names(value(v,"names"))?,database:id=="mGenerateDatabaseScript"},
        "DataPumpManager" => match op {
            "Inspect" => read("SELECT owner_name,job_name,operation,job_mode,state,degree,attached_sessions FROM dba_datapump_jobs ORDER BY owner_name,job_name".into()),
            _ => {
                ensure!(!value(v,"job").is_empty() && !value(v,"schema").is_empty(),"Choose a job and owner");
                write(format!("DECLARE h NUMBER; BEGIN h:=DBMS_DATAPUMP.ATTACH({},{}); {} EXCEPTION WHEN OTHERS THEN IF h IS NOT NULL THEN BEGIN DBMS_DATAPUMP.DETACH(h); EXCEPTION WHEN OTHERS THEN NULL; END; END IF; RAISE; END;",text("job"),text("schema"),if op=="Stop job" {"DBMS_DATAPUMP.STOP_JOB(h,immediate=>1,keep_master=>1);"}else{"DBMS_DATAPUMP.START_JOB(h); DBMS_DATAPUMP.DETACH(h);"}))
            }
        },
        "AddmReport1" => super::reports::awr_plan(v,op)?,
        "bbASHBrowser" => packed(format!("SELECT sample_time,session_id,session_serial#,sql_id,event,wait_class,session_state FROM v$active_session_history WHERE sample_time>SYSTIMESTAMP-NUMTODSINTERVAL({},'MINUTE') ORDER BY sample_time DESC",number(v,"minutes",1,1440)?),false),
        "bbAWRBrowser" => if op=="Inspect" {packed("SELECT dbid,instance_number,snap_id,begin_interval_time,end_interval_time FROM dba_hist_snapshot ORDER BY snap_id DESC".into(),false)}else{packed("BEGIN DBMS_WORKLOAD_REPOSITORY.CREATE_SNAPSHOT; END;".into(),true)},
        "InstanceMonitor1" => read("SELECT metric_name,value,metric_unit,begin_time,end_time FROM v$sysmetric ORDER BY metric_name".into()),
        "dxBarButton10" => read("SELECT resource_name,current_utilization,max_utilization,limit_value FROM v$resource_limit ORDER BY resource_name".into()),
        "mIndexMonitoring" => if op=="Inspect" {read(format!("SELECT * FROM dba_object_usage WHERE owner={} ORDER BY index_name",text("schema")))}else{write(format!("ALTER INDEX {} {}MONITORING USAGE",q()?,if op=="Start monitoring" {""}else{"NO"}))},
        "DatabaseMonitor1" => read("SELECT inst_id,instance_number,instance_name,host_name,version,startup_time,status,database_status FROM gv$instance ORDER BY inst_id".into()),
        "dxbbStatsPackBrowser" => read("SELECT snap_id,dbid,instance_number,snap_time,snap_level FROM perfstat.stats$snapshot ORDER BY snap_id DESC".into()),
        "dxBarButton21" => read(format!("SELECT sql_id,plan_hash_value,executions,elapsed_time,cpu_time,buffer_gets,disk_reads,rows_processed,last_active_time,sql_text FROM v$sql WHERE sql_id LIKE {} ORDER BY elapsed_time DESC",literal(&format!("%{}%",value(v,"sql_id"))))),
        "mTopSessionFinder" => read("SELECT s.sid,s.serial#,s.username,s.status,s.sql_id,n.name,t.value FROM v$session s JOIN v$sesstat t ON t.sid=s.sid JOIN v$statname n ON n.statistic#=t.statistic# WHERE n.name IN ('CPU used by this session','session logical reads','physical reads') AND s.username IS NOT NULL ORDER BY t.value DESC".into()),
        "bbAnalyzeObjects" => if value(v,"name").is_empty() {write(format!("BEGIN DBMS_STATS.GATHER_SCHEMA_STATS(ownname=>{},options=>'GATHER AUTO'); END;",text("schema")))}else{write(format!("BEGIN DBMS_STATS.GATHER_TABLE_STATS(ownname=>{},tabname=>{},cascade=>TRUE); END;",text("schema"),text("name")))},
        "bbSingleStatementTuner" | "bbOracleTuningAdvisor" => {let id=value(v,"sql_id");ensure!(id.len()==13 && id.bytes().all(|ch|ch.is_ascii_lowercase()||ch.is_ascii_digit()),"Enter a valid Oracle SQL ID");Plan::Tune(id.into())},
        "bbAutoIndex" => if op=="Inspect" {read("SELECT parameter_name,parameter_value,last_modified,modified_by FROM dba_auto_index_config ORDER BY parameter_name".into())}else{write(format!("BEGIN DBMS_AUTO_INDEX.CONFIGURE(parameter_name=>'AUTO_INDEX_MODE',parameter_value=>{}); END;",text("mode")))},
        "dxBarButton19" => super::reports::redefinition_plan(v,op)?,
        "EstimateTableSize1" => {
            let call=if op=="Estimate table" {
                identifier(value(v,"tablespace"))?;
                format!("DBMS_SPACE.CREATE_TABLE_COST(tablespace_name=>{},avg_row_size=>{},row_count=>{},pct_free=>{},used_bytes=>used,alloc_bytes=>allocated);",
                    text("tablespace"),number(v,"average",1,1_000_000)?,number(v,"rows",1,1_000_000_000_000)?,number(v,"pctfree",0,99)?)
            }else{
                let ddl=value(v,"index_ddl");
                ensure!(crate::sql_engine::strip_leading_comments(ddl).to_uppercase().starts_with("CREATE INDEX "),"Enter one CREATE INDEX statement");
                ensure!(crate::sql_engine::split_statements(ddl).len()==1,"Enter one CREATE INDEX statement");
                format!("DBMS_SPACE.CREATE_INDEX_COST(ddl=>{},used_bytes=>used,alloc_bytes=>allocated);",text("index_ddl"))
            };
            read(format!("DECLARE used NUMBER; allocated NUMBER; BEGIN {call} DBMS_OUTPUT.PUT_LINE('Used bytes: '||used); DBMS_OUTPUT.PUT_LINE('Allocated bytes: '||allocated); END;"))
        },
        "PinnedCode1" => if op=="Inspect" {read(format!("SELECT owner,name,type,sharable_mem,loads,executions,kept FROM v$db_object_cache WHERE owner={} ORDER BY name",text("schema")))}else{write(format!("BEGIN DBMS_SHARED_POOL.{}(name=>{},flag=>{}); END;",if op=="Keep" {"KEEP"}else{"UNKEEP"},literal(&format!("{}.{}",value(v,"schema"),value(v,"name"))),text("flag")))},
        "mRebuildMultipleIndexes" => {
            let objects=names(value(v,"objects"))?;ensure!(!objects.is_empty(),"Select indexes");
            Plan::Sql{statements:objects.iter().map(|name|Ok(format!("ALTER INDEX {}.{} REBUILD",schema()?,identifier(name)?))).collect::<Result<Vec<_>>>()?,write:true,pack:None}
        }
        "RebuildTable1" | "mAnalyzeChainedRows" => if op=="Inspect" {read(format!("SELECT owner,table_name,num_rows,blocks,chain_cnt,last_analyzed FROM all_tables WHERE owner={} AND table_name={}",text("schema"),text("name")))}else{write(format!("ALTER TABLE {} MOVE TABLESPACE {} UPDATE INDEXES",q()?,identifier(value(v,"tablespace"))?))},
        "dxBarButton15" => {
            identifier(value(v,"plan"))?;name()?;
            let action=format!("BEGIN EXECUTE IMMEDIATE {}; END;",literal(&format!("ALTER SYSTEM SET resource_manager_plan={}",literal(value(v,"plan")))));
            write(format!("BEGIN DBMS_SCHEDULER.CREATE_JOB(job_name=>{},job_type=>'PLSQL_BLOCK',job_action=>{},start_date=>SYSTIMESTAMP,repeat_interval=>{},enabled=>TRUE,auto_drop=>FALSE); END;",text("name"),literal(&action),text("interval")))
        }
        "CodeRoadMap" => read(format!("SELECT owner,name,type,referenced_owner,referenced_name,referenced_type,dependency_type FROM all_dependencies START WITH owner={} AND name={} CONNECT BY NOCYCLE PRIOR referenced_owner=owner AND PRIOR referenced_name=name AND PRIOR referenced_type=type",text("schema"),text("name"))),
        "bbCXMetricsHistory" => Plan::Metrics{schema:value(v,"schema").into(),name:value(v,"name").into()},
        "dxBarButton4" => Plan::Html{schema:Some(value(v,"schema").into())},
        "dxBarButton1" => Plan::Html{schema:None},
        "DataBrowser1" => match op {
            "Master rows" => read(format!("SELECT * FROM {}",q()?)),
            "Relationships" => read(format!("SELECT c.constraint_name,c.table_name,cc.column_name,p.owner AS parent_owner,p.table_name AS parent_table,pc.column_name AS parent_column FROM all_constraints c JOIN all_cons_columns cc ON cc.owner=c.owner AND cc.constraint_name=c.constraint_name JOIN all_constraints p ON p.owner=c.r_owner AND p.constraint_name=c.r_constraint_name JOIN all_cons_columns pc ON pc.owner=p.owner AND pc.constraint_name=p.constraint_name AND pc.position=cc.position WHERE c.constraint_type='R' AND (c.owner={} AND c.table_name={} OR p.owner={} AND p.table_name={}) ORDER BY c.constraint_name,cc.position",text("schema"),text("name"),text("schema"),text("name"))),
            _ => {
                let detail=identifier(value(v,"detail"))?;let fk=identifier(value(v,"foreign_column"))?;let pk=identifier(value(v,"key_column"))?;
                read(format!("SELECT d.* FROM {}.{detail} d WHERE d.{fk} IN (SELECT {pk} FROM {} WHERE {pk}={})",schema()?,q()?,text("key_value")))
            }
        },
        "dxBarButton29" => read(format!("SELECT c.owner,c.table_name,c.column_name,c.data_type,m.comments FROM all_tab_columns c LEFT JOIN all_col_comments m ON m.owner=c.owner AND m.table_name=c.table_name AND m.column_name=c.column_name WHERE c.owner={} AND (UPPER(c.column_name) LIKE UPPER({}) OR UPPER(m.comments) LIKE UPPER({})) ORDER BY c.table_name,c.column_id",text("schema"),text("pattern"),text("pattern"))),
        _ => bail!("Unknown database operation {id}"),
    })
}
