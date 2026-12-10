use super::*;
use serde_json::json;

#[test]
fn object_lists_preserve_quoted_names_and_reject_unclosed_quotes() -> Result<()> {
    assert_eq!(
        names("emp, \"MixedCase\", \"With,Comma\"")?,
        ["EMP", "\"MixedCase\"", "\"With,Comma\""]
    );
    assert!(names("emp, \"broken").is_err());
    assert!(names("emp, bad;name").is_err());
    let tool = definition("TableDuplicates1").unwrap();
    let mut values = sample(&tool);
    values.insert("columns".into(), "\"MixedCase\",id".into());
    assert!(
        tool.build(&values, "Find duplicates")?
            .preview()
            .contains("\"MixedCase\",\"ID\"")
    );
    Ok(())
}

fn sample(definition: &Definition) -> Values {
    let mut values = definition.defaults("HR");
    for field in &definition.fields {
        if value(&values, field.key).is_empty() {
            let input = match field.key {
                "name" | "job" => "VOAD_TOOL_TEST",
                "parameter" => "cursor_sharing",
                "target_schema" => "SCOTT",
                "target" | "detail" | "objects" | "tables" => "EMPLOYEES",
                "grantees" => "SCOTT",
                "definition" => "ID NUMBER",
                "columns" | "column" | "key_column" | "foreign_column" => "ID",
                "attributes" => "ID NUMBER, LABEL VARCHAR2(100)",
                "query" => "SELECT 1 AS ID FROM DUAL",
                "index_ddl" => "CREATE INDEX HR.VOAD_ESTIMATE ON HR.EMPLOYEES(EMPLOYEE_ID)",
                "password" => "CaseSensitive_123",
                "username" => "VOAD_USER",
                "start_scn" | "begin_snap" | "group" => "1",
                "end_scn" | "end_snap" => "10",
                "rows" => "100",
                "average" => "50",
                "block" => "8192",
                "pctfree" => "10",
                "sql_id" => "123456789abcd",
                "input" => "Cargo.toml",
                "output" => "voad-unused-test-output-do-not-create.txt",
                "source_path" => "/opt/oracle/oradata/XE/pdbseed/",
                "target_path" => "/opt/oracle/oradata/XE/VOADTEST/",
                "directory" => "DATA_PUMP_DIR",
                "dumpfile" => "voad_test.dmp",
                "file" => "voad_test.dmp",
                "tablespace" => "USERS",
                "key_value" => "1",
                "interim" => "VOAD_INTERIM",
                "comments" => "VOAD test",
                "interval" => "FREQ=DAILY",
                "members" | "windows" => "VOAD_MEMBER",
                "function" => "POLICY_FUNCTION",
                "from_type" | "to_type" => "VOAD_TYPE",
                "resource_plan" | "plan" => "DEFAULT_PLAN",
                "path" => "/tmp/voad-test",
                "expression" => "1=1",
                "action" => "BEGIN NULL; END;",
                "service" => "XE",
                "control" => "load.ctl",
                "data" => "data.csv",
                "log" => "load.log",
                "bad" => "load.bad",
                "limits" => "SESSIONS_PER_USER 5",
                "actions" => "SELECT ON HR.EMPLOYEES",
                _ => "VOAD_TEST",
            };
            values.insert(field.key.into(), input.into());
        }
    }
    if let Some(kind) = definition.id.strip_prefix("create:") {
        let declaration = match kind {
            "Constraint" => "CHECK (ID>0)",
            "AnalyticView" => {
                "USING HR.FACT DIMENSION BY (HR.TIME_HIER) MEASURES (TOTAL FACT SUM(SALES))"
            }
            "AttributeDimension" => {
                "USING HR.TIME_DIM ATTRIBUTES (ID, LABEL) LEVEL TIME_LEVEL KEY ID"
            }
            "Dimension" => "LEVEL EMP_LEVEL IS (EMPLOYEES.EMPLOYEE_ID)",
            "Hierarchy" => "HR.TIME_DIM (TIME_LEVEL)",
            "InMemoryJoinGroup" => "HR.EMPLOYEES(DEPARTMENT_ID),HR.DEPARTMENTS(DEPARTMENT_ID)",
            "Collection" => "TABLE OF VARCHAR2(100)",
            _ => "ID NUMBER",
        };
        values.insert("definition".into(), declaration.into());
    }
    values
}

fn exercise(id: &str, expected: &str) {
    let definition = definition(id).unwrap_or_else(|| panic!("Missing {id}"));
    let values = sample(&definition);
    for operation in definition.operations {
        let plan = definition
            .build(&values, operation)
            .unwrap_or_else(|error| panic!("{id} / {operation}: {error}"));
        assert!(!plan.preview().is_empty(), "{id} / {operation}");
    }
    let plan = definition.build(&values, definition.operations[0]).unwrap();
    assert!(
        plan.preview().contains(expected),
        "{id}: {}",
        plan.preview()
    );
    if let Some(field) = definition.fields.iter().find(|field| field.required) {
        let mut missing = values.clone();
        missing.insert(field.key.into(), String::new());
        assert!(
            definition
                .build(&missing, definition.operations[0])
                .is_err(),
            "{id} missing {}",
            field.key
        );
    }
    let mut invalid = values.clone();
    invalid.insert(
        definition
            .fields
            .first()
            .map_or("unknown", |field| field.key)
            .into(),
        "bad\0input".into(),
    );
    if !definition.fields.is_empty() {
        assert!(
            definition
                .build(&invalid, definition.operations[0])
                .is_err()
        );
    }
    assert!(definition.build(&values, "INVALID OPERATION").is_err());
}

#[test]
fn complete_registry_covers_all_previously_missing_menu_actions() {
    assert_eq!(definitions().count(), 97);
    for definition in definitions() {
        assert!(!definition.fields.iter().any(|field| field.key.is_empty()));
        assert!(!definition.operations.is_empty());
    }
    assert!(definition("bad-id").is_none());
}

#[tokio::test]
async fn duplicate_detection_and_dataset_export_use_actual_rows() -> Result<()> {
    let backend = super::super::sandbox::OracleSandbox::open("HR", false)?;
    backend
        .execute_statement("CREATE TABLE VOAD_DUP (ID INTEGER, LABEL TEXT)", 1)
        .await?;
    for sql in [
        "INSERT INTO VOAD_DUP VALUES (1,'x')",
        "INSERT INTO VOAD_DUP VALUES (1,'x')",
        "INSERT INTO VOAD_DUP VALUES (2,'y')",
    ] {
        backend.execute_statement(sql, 1).await?;
    }
    // The Sandbox maps qualified names to its connected schema.
    let output = run(
        &backend,
        Plan::read("SELECT ID,COUNT(*) AS N FROM VOAD_DUP GROUP BY ID HAVING COUNT(*)>1".into()),
        false,
    )
    .await?;
    assert_eq!(output.grids[0].1.rows, vec![vec![json!(1), json!(2)]]);
    let exported = run(
        &backend,
        Plan::Dataset {
            query: "SELECT ID,LABEL FROM VOAD_DUP ORDER BY ID".into(),
            format: "CSV".into(),
        },
        false,
    )
    .await?;
    assert_eq!(exported.document.unwrap().lines().count(), 4);
    assert!(
        run(&backend, Plan::write("DELETE FROM VOAD_DUP".into()), true)
            .await
            .is_err()
    );
    let (_sender, cancel) = tokio::sync::watch::channel(true);
    assert!(
        with_cancel(
            cancel,
            run(&backend, Plan::write("DELETE FROM VOAD_DUP".into()), false)
        )
        .await
        .is_err()
    );
    assert_eq!(
        query(&backend, "SELECT COUNT(*) FROM VOAD_DUP").await?.rows[0][0],
        json!(3)
    );
    assert!(
        run(
            &backend,
            Plan::read("SELECT * FROM DOES_NOT_EXIST".into()),
            false
        )
        .await
        .is_err()
    );
    Ok(())
}

#[test]
fn schema_identifiers_passwords_and_reports_preserve_data() -> Result<()> {
    assert!(identifier("T; DROP TABLE T").is_err());
    assert_eq!(identifier("\"Mixed Case\"")?, "\"Mixed Case\"");
    let definition = definition("mDBLink").unwrap();
    let mut values = sample(&definition);
    values.insert("password".into(), "CaseSensitive_123".into());
    assert!(
        definition
            .build(&values, "Create")?
            .preview()
            .contains("\"CaseSensitive_123\"")
    );
    let result = QueryResult {
        columns: vec![crate::models::ColumnMeta {
            name: "TEXT".into(),
            data_type: "VARCHAR2".into(),
            nullable: true,
        }],
        rows: vec![vec![json!("a,b\n\"c\"")], vec![serde_json::Value::Null]],
        rows_affected: 2,
        elapsed_ms: 0,
        statement_type: "SELECT".into(),
        message: String::new(),
        dbms_output: vec![],
        auto_trace: vec![],
        warnings: vec![],
        editable_table: None,
    };
    assert!(reports::dataset(&result, "CSV")?.contains("\"a,b\n\"\"c\"\"\""));
    assert!(reports::dataset(&result, "INSERT HR.T")?.contains("VALUES (NULL)"));
    assert!(reports::dataset(&result, "INSERT HR.T;DROP").is_err());
    assert!(reports::select_only("SELECT * FROM DUAL; DELETE T").is_err());
    assert!(reports::select_only("DELETE FROM T").is_err());
    Ok(())
}

#[test]
fn operation_auditobjects1() {
    exercise("AuditObjects1", "dba_obj_audit_opts");
}
#[test]
fn operation_auditsql1() {
    exercise("AuditSQL1", "dba_stmt_audit_opts");
}
#[test]
fn operation_mmultipleobjectprivs() {
    exercise("mMultipleObjectPrivs", "dba_tab_privs");
}
#[test]
fn operation_oracleparameters1() {
    exercise("OracleParameters1", "v$parameter");
}
#[test]
fn operation_redologmanager1() {
    exercise("RedoLogManager1", "v$log");
}
#[test]
fn operation_mcomparemultipletables() {
    exercise("mCompareMultipleTables", "Compare");
}
#[test]
fn operation_mcomparedatabases() {
    exercise("mCompareDatabases", "CompareDatabases");
}
#[test]
fn operation_tableduplicates1() {
    exercise("TableDuplicates1", "HAVING COUNT(*)>1");
}
#[test]
fn operation_msingleobjectcompare() {
    exercise("mSingleObjectCompare", "Compare");
}
#[test]
fn operation_mconstraint() {
    exercise("mConstraint", "ADD CONSTRAINT");
}
#[test]
fn operation_mdblink() {
    exercise("mDBLink", "DATABASE LINK");
}
#[test]
fn operation_mschedulerchains() {
    exercise("mSchedulerChains", "CREATE_CHAIN");
}
#[test]
fn operation_job1() {
    exercise("Job1", "DBMS_JOB.SUBMIT");
}
#[test]
fn operation_mschedulerjobs() {
    exercise("mSchedulerJobs", "CREATE_JOB");
}
#[test]
fn operation_mschedulerjobclasses() {
    exercise("mSchedulerJobClasses", "CREATE_JOB_CLASS");
}
#[test]
fn operation_mschedulerprograms() {
    exercise("mSchedulerPrograms", "CREATE_PROGRAM");
}
#[test]
fn operation_mschedulerschedules() {
    exercise("mSchedulerSchedules", "CREATE_SCHEDULE");
}
#[test]
fn operation_mschedulerwindows() {
    exercise("mSchedulerWindows", "CREATE_WINDOW");
}
#[test]
fn operation_mschedulerwindowgroups() {
    exercise("mSchedulerWindowGroups", "CREATE_WINDOW_GROUP");
}
#[test]
fn operation_manalyticview() {
    exercise("mAnalyticView", "CREATE");
}
#[test]
fn operation_mattributedimension() {
    exercise("mAttributeDimension", "CREATE");
}
#[test]
fn operation_mauditpolicy() {
    exercise("mAuditPolicy", "DBMS_FGA.ADD_POLICY");
}
#[test]
fn operation_mcluster() {
    exercise("mCluster", "CREATE");
}
#[test]
fn operation_collection1() {
    exercise("Collection1", "CREATE TYPE");
}
#[test]
fn operation_mcontext() {
    exercise("mContext", "CREATE");
}
#[test]
fn operation_mdimension() {
    exercise("mDimension", "CREATE");
}
#[test]
fn operation_mhierarchy() {
    exercise("mHierarchy", "CREATE");
}
#[test]
fn operation_minmemoryjoingroup() {
    exercise("mInMemoryJoinGroup", "CREATE");
}
#[test]
fn operation_mmaterializedview() {
    exercise("mMaterializedView", "MATERIALIZED VIEW");
}
#[test]
fn operation_msnapshotlog() {
    exercise("mSnapshotLog", "MATERIALIZED VIEW LOG");
}
#[test]
fn operation_object1() {
    exercise("Object1", "AS OBJECT");
}
#[test]
fn operation_mpolicy() {
    exercise("mPolicy", "DBMS_RLS.ADD_POLICY");
}
#[test]
fn operation_mpolicygroup() {
    exercise("mPolicyGroup", "CREATE_POLICY_GROUP");
}
#[test]
fn operation_mqueue() {
    exercise("mQueue", "DBMS_AQADM.CREATE_QUEUE");
}
#[test]
fn operation_mqueuetable() {
    exercise("mQueueTable", "CREATE_QUEUE_TABLE");
}
#[test]
fn operation_mrefreshgroup() {
    exercise("mRefreshGroup", "DBMS_REFRESH.MAKE");
}
#[test]
fn operation_mredactionpolicy() {
    exercise("mRedactionPolicy", "DBMS_REDACT.ADD_POLICY");
}
#[test]
fn operation_mtransformation() {
    exercise("mTransformation", "DBMS_TRANSFORM");
}
#[test]
fn operation_mzonemaps() {
    exercise("mZoneMaps", "CREATE");
}
#[test]
fn operation_mcdbresourceplan() {
    exercise("mCDBResourcePlan", "CREATE_CDB_PLAN");
}
#[test]
fn operation_mcredential() {
    exercise("mCredential", "CREATE_CREDENTIAL");
}
#[test]
fn operation_mdirectory() {
    exercise("mDirectory", "CREATE");
}
#[test]
fn operation_medition() {
    exercise("mEdition", "CREATE");
}
#[test]
fn operation_mflashbackarchive() {
    exercise("mFlashbackArchive", "CREATE");
}
#[test]
fn operation_mlibrary() {
    exercise("mLibrary", "CREATE");
}
#[test]
fn operation_bbcreatepluggabledatabase() {
    exercise("bbCreatePluggableDatabase", "PLUGGABLE DATABASE");
}
#[test]
fn operation_mprofile() {
    exercise("mProfile", "CREATE");
}
#[test]
fn operation_mresourcegroup() {
    exercise("mResourceGroup", "CREATE_CONSUMER_GROUP");
}
#[test]
fn operation_mresourceplan() {
    exercise("mResourcePlan", "CREATE_PLAN");
}
#[test]
fn operation_mrollbacksegment() {
    exercise("mRollbackSegment", "CREATE");
}
#[test]
fn operation_munifiedauditpolicy() {
    exercise("mUnifiedAuditPolicy", "CREATE");
}
#[test]
fn operation_mlogminer() {
    exercise("mLogMiner", "DBMS_LOGMNR.ADD_LOGFILE");
}
#[test]
fn operation_msegmentadvisor() {
    exercise("mSegmentAdvisor", "Segment Advisor");
}
#[test]
fn operation_dxbbprojectlucy() {
    exercise("dxbbProjectLucy", "Spotlight");
}
#[test]
fn operation_tablespacemap1() {
    exercise("TablespaceMap1", "dba_extents");
}
#[test]
fn operation_dxbarbutton3() {
    exercise("dxBarButton3", "tkprof");
}
#[test]
fn operation_bbtracefilebrowser() {
    exercise("bbTraceFileBrowser", "v$diag_info");
}
#[test]
fn operation_mundoadvisor() {
    exercise("mUndoAdvisor", "v$undostat");
}
#[test]
fn operation_dxbarbutton17() {
    exercise("dxBarButton17", "DBMS_DATAPUMP.OPEN");
}
#[test]
fn operation_mdatasubsetwizard() {
    exercise("mDataSubsetWizard", "Dataset");
}
#[test]
fn operation_dxexportfilebrowser() {
    exercise("dxExportFileBrowser", "GET_DUMPFILE_INFO");
}
#[test]
fn operation_mexportwizard() {
    exercise("mExportWizard", "exp");
}
#[test]
fn operation_mgeneratedatabasescript() {
    exercise("mGenerateDatabaseScript", "ExportDdl");
}
#[test]
fn operation_mgenerateschemascript() {
    exercise("mGenerateSchemaScript", "ExportDdl");
}
#[test]
fn operation_exporttableasflatfile1() {
    exercise("ExportTableasFlatFile1", "Dataset");
}
#[test]
fn operation_dxbarbutton18() {
    exercise("dxBarButton18", "DBMS_DATAPUMP.OPEN");
}
#[test]
fn operation_importutilitywizard1() {
    exercise("ImportUtilityWizard1", "imp");
}
#[test]
fn operation_msqlloaderinterface() {
    exercise("mSQLLoaderInterface", "sqlldr");
}
#[test]
fn operation_datapumpmanager() {
    exercise("DataPumpManager", "dba_datapump_jobs");
}
#[test]
fn operation_addmreport1() {
    exercise("AddmReport1", "AWR_REPORT_TEXT");
}
#[test]
fn operation_bbashbrowser() {
    exercise("bbASHBrowser", "v$active_session_history");
}
#[test]
fn operation_bbawrbrowser() {
    exercise("bbAWRBrowser", "dba_hist_snapshot");
}
#[test]
fn operation_instancemonitor1() {
    exercise("InstanceMonitor1", "v$sysmetric");
}
#[test]
fn operation_dxbarbutton10() {
    exercise("dxBarButton10", "v$resource_limit");
}
#[test]
fn operation_mindexmonitoring() {
    exercise("mIndexMonitoring", "dba_object_usage");
}
#[test]
fn operation_databasemonitor1() {
    exercise("DatabaseMonitor1", "gv$instance");
}
#[test]
fn operation_dxbbstatspackbrowser() {
    exercise("dxbbStatsPackBrowser", "stats$snapshot");
}
#[test]
fn operation_dxbarbutton21() {
    exercise("dxBarButton21", "v$sql");
}
#[test]
fn operation_mtopsessionfinder() {
    exercise("mTopSessionFinder", "v$sesstat");
}
#[test]
fn operation_bbanalyzeobjects() {
    exercise("bbAnalyzeObjects", "DBMS_STATS.");
}
#[test]
fn operation_bbsinglestatementtuner() {
    exercise("bbSingleStatementTuner", "Tune");
}
#[test]
fn operation_bbautoindex() {
    exercise("bbAutoIndex", "dba_auto_index_config");
}
#[test]
fn operation_dxbarbutton19() {
    exercise("dxBarButton19", "CAN_REDEF_TABLE");
}
#[test]
fn operation_estimatetablesize1() {
    exercise("EstimateTableSize1", "CREATE_TABLE_COST");
}
#[test]
fn operation_bboracletuningadvisor() {
    exercise("bbOracleTuningAdvisor", "Tune");
}
#[test]
fn operation_pinnedcode1() {
    exercise("PinnedCode1", "v$db_object_cache");
}
#[test]
fn operation_mrebuildmultipleindexes() {
    exercise("mRebuildMultipleIndexes", "REBUILD");
}
#[test]
fn operation_rebuildtable1() {
    exercise("RebuildTable1", "MOVE TABLESPACE");
}
#[test]
fn operation_manalyzechainedrows() {
    exercise("mAnalyzeChainedRows", "chain_cnt");
}
#[test]
fn operation_dxbarbutton15() {
    exercise("dxBarButton15", "DBMS_SCHEDULER.CREATE_JOB");
}
#[test]
fn operation_coderoadmap() {
    exercise("CodeRoadMap", "all_dependencies");
}
#[test]
fn operation_bbcxmetricshistory() {
    exercise("bbCXMetricsHistory", "Metrics");
}
#[test]
fn operation_dxbarbutton4() {
    exercise("dxBarButton4", "Html");
}
#[test]
fn operation_dxbarbutton1() {
    exercise("dxBarButton1", "Html");
}
#[test]
fn operation_databrowser1() {
    exercise("DataBrowser1", "SELECT *");
}
#[test]
fn operation_dxbarbutton20() {
    exercise("dxBarButton20", "Dataset");
}
#[test]
fn operation_dxbarbutton29() {
    exercise("dxBarButton29", "all_col_comments");
}

#[tokio::test]
#[ignore = "requires the disposable VOAD_MENU Oracle XE fixture"]
async fn oracle_database_menu_create_inspect_and_failure_flows() -> Result<()> {
    let password = std::env::var("VOAD_MENU_ORACLE_PASSWORD")?;
    let backend = super::super::oracle_thin::OracleThinBackend::connect(
        "127.0.0.1",
        11521,
        "XEPDB1",
        "",
        false,
        false,
        "",
        "SYSTEM",
        &password,
        crate::models::ConnectAs::Normal,
        false,
        "",
    )
    .await?;
    let schema = "SYSTEM";
    let prefix = format!("VM{}_", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    query(
        &backend,
        &format!("CREATE TABLE {prefix}BASE (ID NUMBER PRIMARY KEY, LABEL VARCHAR2(100))"),
    )
    .await?;
    query(
        &backend,
        &format!("INSERT INTO {prefix}BASE VALUES (1,'sample')"),
    )
    .await?;
    let cases = [
        (
            "mConstraint",
            "VOADMENU_CHECK",
            vec![("target", "VOADMENU_BASE"), ("definition", "CHECK (ID>0)")],
        ),
        (
            "Collection1",
            "VOADMENU_COLLECTION",
            vec![("definition", "TABLE OF VARCHAR2(100)")],
        ),
        (
            "Object1",
            "VOADMENU_OBJECT",
            vec![("attributes", "ID NUMBER, LABEL VARCHAR2(100)")],
        ),
        (
            "mCluster",
            "VOADMENU_CLUSTER",
            vec![("columns", "ID NUMBER")],
        ),
        ("mDirectory", "VOADMENU_DIRECTORY", vec![("path", "/tmp")]),
        (
            "mProfile",
            "VOADMENU_PROFILE",
            vec![("limits", "SESSIONS_PER_USER 5")],
        ),
        ("mSchedulerChains", "VOADMENU_CHAIN", vec![]),
        (
            "mSchedulerJobs",
            "VOADMENU_JOB",
            vec![("action", "BEGIN NULL; END;")],
        ),
        (
            "mSchedulerPrograms",
            "VOADMENU_PROGRAM",
            vec![("action", "BEGIN NULL; END;")],
        ),
        ("mSchedulerSchedules", "VOADMENU_SCHEDULE", vec![]),
        (
            "mSchedulerJobClasses",
            "VOADMENU_JOBCLASS",
            vec![("consumer_group", ""), ("service", "")],
        ),
        (
            "mSchedulerWindows",
            "VOADMENU_WINDOW",
            vec![("resource_plan", "DEFAULT_MAINTENANCE_PLAN")],
        ),
        (
            "mSchedulerWindowGroups",
            "VOADMENU_WINDOWGROUP",
            vec![("windows", "VOADMENU_WINDOW")],
        ),
        (
            "mMaterializedView",
            "VOADMENU_MVIEW",
            vec![("query", "SELECT ID,LABEL FROM SYSTEM.VOADMENU_BASE")],
        ),
        (
            "mSnapshotLog",
            "VOADMENU_LOG",
            vec![("target", "VOADMENU_BASE")],
        ),
        ("mQueueTable", "VOADMENU_QTABLE", vec![]),
        (
            "mQueue",
            "VOADMENU_QUEUE",
            vec![("target", "VOADMENU_QTABLE")],
        ),
    ];
    let mut failures = Vec::new();
    for (id, name, overrides) in cases {
        let definition = definition(id).unwrap();
        let mut values = sample(&definition);
        values.insert("schema".into(), schema.into());
        values.insert("name".into(), name.replace("VOADMENU_", &prefix));
        for (key, value) in overrides {
            values.insert(key.into(), value.replace("VOADMENU_", &prefix));
        }
        let plan = definition.build(&values, definition.operations[0])?;
        match run(&backend, plan, false).await {
            Ok(_) => println!("PASS {id}"),
            Err(error) => {
                println!("FAIL {id}: {error:#}");
                failures.push(id);
            }
        }
    }
    for id in [
        "OracleParameters1",
        "RedoLogManager1",
        "mIndexMonitoring",
        "DatabaseMonitor1",
        "InstanceMonitor1",
        "dxBarButton10",
        "dxBarButton21",
        "mTopSessionFinder",
        "CodeRoadMap",
        "DataBrowser1",
        "dxBarButton29",
        "TableDuplicates1",
    ] {
        let definition = definition(id).unwrap();
        let mut values = sample(&definition);
        values.insert("schema".into(), schema.into());
        values.insert("name".into(), format!("{prefix}BASE"));
        values.insert("columns".into(), "ID".into());
        let plan = definition.build(&values, definition.operations[0])?;
        match run(&backend, plan, false).await {
            Ok(_) => println!("PASS {id}"),
            Err(error) => {
                println!("FAIL {id}: {error:#}");
                failures.push(id);
            }
        }
    }
    query(
        &backend,
        &format!("CREATE INDEX {prefix}LABEL_IDX ON {prefix}BASE(LABEL)"),
    )
    .await?;
    for (id, operation, overrides) in [
        (
            "OracleParameters1",
            "Set session",
            vec![
                ("parameter", "cursor_sharing".to_owned()),
                ("value", "EXACT".to_owned()),
            ],
        ),
        ("EstimateTableSize1", "Estimate table", vec![]),
        (
            "EstimateTableSize1",
            "Estimate index",
            vec![(
                "index_ddl",
                format!("CREATE INDEX {prefix}ESTIMATE_IDX ON SYSTEM.{prefix}BASE(LABEL)"),
            )],
        ),
        (
            "mMultipleObjectPrivs",
            "Grant",
            vec![
                ("objects", format!("{prefix}BASE")),
                ("grantees", "PUBLIC".to_owned()),
            ],
        ),
        (
            "mMultipleObjectPrivs",
            "Revoke",
            vec![
                ("objects", format!("{prefix}BASE")),
                ("grantees", "PUBLIC".to_owned()),
            ],
        ),
        ("AuditObjects1", "Enable", vec![]),
        ("AuditObjects1", "Disable", vec![]),
        (
            "mIndexMonitoring",
            "Start monitoring",
            vec![("name", format!("{prefix}LABEL_IDX"))],
        ),
        (
            "mIndexMonitoring",
            "Stop monitoring",
            vec![("name", format!("{prefix}LABEL_IDX"))],
        ),
    ] {
        let definition = definition(id).unwrap();
        let mut values = sample(&definition);
        values.insert("schema".into(), schema.into());
        values.insert("name".into(), format!("{prefix}BASE"));
        for (key, value) in overrides {
            values.insert(key.into(), value);
        }
        match run(&backend, definition.build(&values, operation)?, false).await {
            Ok(output) => {
                if id == "EstimateTableSize1" {
                    assert!(output.text.contains("Allocated bytes:"));
                }
                println!("PASS {id}/{operation}");
            }
            Err(error) => {
                println!("FAIL {id}/{operation}: {error:#}");
                failures.push(id);
            }
        }
    }
    let create = definition("Object1").unwrap();
    let mut values = sample(&create);
    values.insert("schema".into(), schema.into());
    values.insert("name".into(), "VOADMENU_DENIED".into());
    assert!(
        run(&backend, create.build(&values, "Create")?, true)
            .await
            .is_err()
    );
    assert!(
        query(&backend, "SELECT * FROM VOADMENU_DOES_NOT_EXIST")
            .await
            .is_err()
    );
    let definition = definition("bbAWRBrowser").unwrap();
    let root = super::super::oracle_thin::OracleThinBackend::connect(
        "127.0.0.1",
        11521,
        "XE",
        "",
        false,
        false,
        "",
        "SYSTEM",
        &password,
        crate::models::ConnectAs::Normal,
        false,
        "",
    )
    .await?;
    let prior = query(
        &root,
        "SELECT value FROM v$parameter WHERE name='control_management_pack_access'",
    )
    .await?
    .rows[0][0]
        .as_str()
        .unwrap()
        .to_owned();
    query(
        &root,
        "ALTER SYSTEM SET control_management_pack_access='NONE' SCOPE=MEMORY",
    )
    .await?;
    let denied = run(
        &backend,
        definition.build(&sample(&definition), "Inspect")?,
        false,
    )
    .await;
    query(
        &root,
        &format!(
            "ALTER SYSTEM SET control_management_pack_access={} SCOPE=MEMORY",
            literal(&prior)
        ),
    )
    .await?;
    assert!(denied.is_err());
    assert!(failures.is_empty(), "Oracle menu failures: {failures:?}");
    Ok(())
}

#[test]
fn external_tools_preserve_arguments_and_file_failures() -> Result<()> {
    let directory = std::env::temp_dir().join(format!("voad-db-tools-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&directory)?;
    let path = directory.join("report.html");
    external::save_new(path.to_str().unwrap(), b"first")?;
    assert!(external::save_new(path.to_str().unwrap(), b"second").is_err());
    assert_eq!(std::fs::read(&path)?, b"first");
    assert!(external::run("voad_nonexistent_binary_123", &[]).is_err());
    #[cfg(unix)]
    {
        let output = external::run(
            "/usr/bin/printf",
            &["%s".into(), "literal;$(never-run)".into()],
        )?;
        assert!(output.contains("literal;$(never-run)"));
        assert!(external::run("/usr/bin/false", &[]).is_err());
    }
    std::fs::remove_dir_all(directory)?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires the disposable VOAD_MENU Oracle XE fixture"]
async fn oracle_database_menu_data_pump_export_and_dump_inspection() -> Result<()> {
    let password = std::env::var("VOAD_MENU_ORACLE_PASSWORD")?;
    let backend = super::super::oracle_thin::OracleThinBackend::connect(
        "127.0.0.1",
        11521,
        "XEPDB1",
        "",
        false,
        false,
        "",
        "SYSTEM",
        &password,
        crate::models::ConnectAs::Normal,
        false,
        "",
    )
    .await?;
    let prefix = format!("VM{}", &uuid::Uuid::new_v4().simple().to_string()[..8]).to_uppercase();
    let owner = format!("{prefix}U");
    let directory = format!("{prefix}D");
    let job = format!("{prefix}E");
    let dump = format!("{prefix}.dmp");
    query(&backend,&format!("CREATE USER {owner} IDENTIFIED BY \"VoadFixture123\" DEFAULT TABLESPACE USERS QUOTA UNLIMITED ON USERS")).await?;
    query(
        &backend,
        &format!("CREATE TABLE {owner}.T AS SELECT 1 AS ID FROM DUAL"),
    )
    .await?;
    query(&backend, &format!("CREATE DIRECTORY {directory} AS '/tmp'")).await?;
    let definition = definition("dxBarButton17").unwrap();
    let mut values = sample(&definition);
    for (key, value) in [
        ("schema", owner.as_str()),
        ("directory", directory.as_str()),
        ("job", job.as_str()),
        ("dumpfile", dump.as_str()),
    ] {
        values.insert(key.into(), value.into());
    }
    run(&backend, definition.build(&values, "Start job")?, false).await?;
    tokio::time::timeout(std::time::Duration::from_secs(90),async {
        loop {
            let result=query(&backend,&format!("SELECT COUNT(*) FROM user_datapump_jobs WHERE job_name={} AND state IN ('EXECUTING','DEFINING')",literal(&job))).await?;
            if result.rows[0][0]==json!(0) {break Ok::<_,anyhow::Error>(());}
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
    }).await??;
    let inspect = super::definition("dxExportFileBrowser").unwrap();
    let output = run(&backend, inspect.build(&values, "Inspect dump")?, false).await?;
    assert!(output.text.contains("File type"), "{}", output.text);
    println!("PASS native Data Pump export and dump metadata");
    query(&backend, &format!("DROP TABLE {owner}.T PURGE")).await?;
    values.insert("job".into(), format!("{prefix}I"));
    let import = super::definition("dxBarButton18").unwrap();
    run(&backend, import.build(&values, "Start job")?, false).await?;
    tokio::time::timeout(std::time::Duration::from_secs(90),async {
        loop {
            let result=query(&backend,&format!("SELECT COUNT(*) FROM user_datapump_jobs WHERE job_name={} AND state IN ('EXECUTING','DEFINING')",literal(&format!("{prefix}I")))).await?;
            if result.rows[0][0]==json!(0) {break Ok::<_,anyhow::Error>(());}
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
    }).await??;
    assert_eq!(
        query(&backend, &format!("SELECT COUNT(*) FROM {owner}.T"))
            .await?
            .rows[0][0],
        json!(1)
    );
    println!("PASS native Data Pump import restores exported row");
    Ok(())
}

#[test]
fn legacy_menu_forms_build_independently_and_validate_input() -> Result<()> {
    for id in ["mTable","mView","mIndex","mSequence","mSynonym","mTrigger","mUser","mRole","mTablespace","mDataCompare","bbCompareMultipleSchemas","bbExportDDL","ImportTableData","bbGenerateData"] {
        let tool = definition(id).unwrap();
        let mut values = sample(&tool);
        values.insert("csv".into(),"ID,NAME\n1,\"Jakarta, Indonesia\"".into());
        let plan = tool.build(&values,tool.operations[0])?;
        assert!(!plan.preview().is_empty(),"{id}");
        assert!(tool.build(&values,"not-an-operation").is_err(),"{id}");
        values.insert("schema".into(),"bad;schema".into());
        assert!(tool.build(&values,tool.operations[0]).is_err(),"{id}");
    }
    Ok(())
}

#[test]
fn diagnostic_pages_use_own_queries_and_preserve_detailed_filters() -> Result<()> {
    for id in diagnostics::IDS {
        let tool = definition(id).unwrap();
        let mut values = tool.defaults("HR");
        values.insert("sql_id".into(),"123456789abcd".into());
        for operation in tool.operations {
            let plan = tool.build(&values,operation)?;
            assert!(!plan.mutates(),"{id}/{operation}");
            assert!(plan.preview().contains("SELECT"),"{id}/{operation}");
        }
        assert!(tool.build(&values,"not-a-page").is_err());
    }
    let tool = definition("mAlertLogViewer").unwrap();
    let mut values = tool.defaults("HR");
    assert!(!tool.build(&values,"Messages")?.preview().contains("INSTR"));
    values.insert("search".into(),"O'Reilly".into());
    assert!(tool.build(&values,"Messages")?.preview().contains("O''Reilly"));
    values.insert("limit".into(),"0".into());
    assert!(tool.build(&values,"Messages").is_err());
    let tool = definition("TraceOptimization1").unwrap();
    assert!(tool.build(&tool.defaults("HR"),"Explain Plan").is_err());
    let tool = definition("ASMManager1").unwrap();
    let mut values=tool.defaults("HR");
    values.insert("group".into(),"2".into());
    assert!(tool.build(&values,"Disks")?.preview().contains("WHERE group_number=2"));
    values.insert("group".into(),"1 OR 1=1".into());
    assert!(tool.build(&values,"Disks").is_err());
    Ok(())
}

#[tokio::test]
#[ignore = "requires the disposable VOAD_MENU Oracle XE fixture with proftab.sql installed"]
async fn oracle_native_diagnostic_pages_and_object_tabs() -> Result<()> {
    let password=std::env::var("VOAD_MENU_ORACLE_PASSWORD")?;
    let backend=super::super::oracle_thin::OracleThinBackend::connect("127.0.0.1",11521,"XEPDB1","",false,false,"","SYSTEM",&password,crate::models::ConnectAs::Normal,false,"").await?;
    let sql=query(&backend,"SELECT /* VOAD tool tab fixture */ 1 FROM dual").await?;
    assert_eq!(sql.rows.len(),1);
    let id=query(&backend,"SELECT sql_id FROM v$sql WHERE sql_text LIKE 'SELECT /* VOAD tool tab fixture */%' AND ROWNUM=1").await?.rows[0][0].as_str().unwrap().to_owned();
    let mut failures=Vec::new();
    for component in diagnostics::IDS {
        let tool=definition(component).unwrap();
        let mut values=tool.defaults("SYSTEM");
        values.insert("sql_id".into(),id.clone());
        for operation in tool.operations {
            match run(&backend,tool.build(&values,operation)?,false).await {
                Ok(output)=>{assert!(!output.grids.is_empty(),"{component}/{operation}");println!("PASS {component}/{operation}");}
                Err(error)=>{println!("FAIL {component}/{operation}: {error:#}");failures.push(format!("{component}/{operation}"));}
            }
        }
    }
    let prefix=format!("VT{}_",&uuid::Uuid::new_v4().simple().to_string()[..8]);
    for (component,suffix,extra) in [
        ("mTable","BASE",vec![("definition","ID NUMBER PRIMARY KEY, NAME VARCHAR2(100)".to_owned())]),
        ("mView","VIEW",vec![("query",format!("SELECT * FROM SYSTEM.{prefix}BASE"))]),
        ("mIndex","IDX",vec![("target",format!("{prefix}BASE")),("columns","NAME".into())]),
        ("mSequence","SEQ",vec![]),
        ("mSynonym","SYN",vec![("target_schema","SYSTEM".into()),("target",format!("{prefix}BASE"))]),
        ("mTrigger","TRG",vec![("target",format!("{prefix}BASE"))]),
        ("mRole","ROLE",vec![]),
    ] {
        let tool=definition(component).unwrap();
        let mut values=tool.defaults("SYSTEM");
        values.insert("name".into(),format!("{prefix}{suffix}"));
        for (key,value) in extra {values.insert(key.into(),value);}
        run(&backend,tool.build(&values,tool.operations[0])?,false).await?;
        println!("PASS {component}");
    }
    query(&backend,&format!("INSERT INTO SYSTEM.{prefix}BASE VALUES (1,'one')")).await?;
    let compared=run(&backend,Plan::CompareTable {source:"SYSTEM".into(),table:format!("{prefix}BASE"),target:"SYSTEM".into(),target_table:format!("{prefix}VIEW")},false).await?;
    assert!(compared.text.contains("Matching 1"));
    assert!(failures.is_empty(),"Diagnostic page failures: {failures:?}");
    Ok(())
}
