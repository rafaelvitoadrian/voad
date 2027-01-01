use super::*;
use crate::native_ui::ALL_55_OBJECT_TYPES;
use anyhow::Context as _;
use serde_json::{Value, json};

fn map(values: &[(&str, Value)]) -> HashMap<String, Value> {
    values
        .iter()
        .map(|(key, value)| ((*key).into(), value.clone()))
        .collect()
}

#[tokio::test]
async fn sandbox_editor_runs_sql_dml_script_plan_and_handles_invalid_input() -> Result<()> {
    let db = sandbox::OracleSandbox::open("HR", false)?;
    let read_only = sandbox::OracleSandbox::open("HR", true)?;
    assert_eq!(
        db.execute_statement("SELECT 922 FROM DUAL", 10).await?.rows[0][0],
        json!(922)
    );
    let script = db.execute_script(
        "CREATE TABLE VOAD_TEST(ID INTEGER PRIMARY KEY, NAME TEXT); INSERT INTO VOAD_TEST VALUES (1, 'a'); SELECT * FROM VOAD_TEST;",
        10,
    ).await?;
    assert_eq!(script.statements.len(), 3);
    assert_eq!(script.error_count, 0);
    assert_eq!(script.statements[2].rows[0][1], "a");
    assert!(
        !db.explain_plan("SELECT * FROM VOAD_TEST")
            .await?
            .nodes
            .is_empty()
    );
    assert!(db.execute_statement("SELECT FROM DUAL", 8).await.is_err());
    assert!(db.execute_statement("-- comment only", 8).await.is_err());
    assert!(
        read_only
            .execute_statement("UPDATE EMPLOYEES SET SALARY=0", 8)
            .await
            .is_err()
    );
    assert_eq!(
        db.execute_script("SELECT FROM DUAL; SELECT 9 FROM DUAL;", 8)
            .await?
            .error_count,
        1
    );
    let source = "SELECT employee_id FROM hr.employees;\n-- test\nSELECT * FROM departments;";
    assert!(crate::sql_engine::format_sql("select id from t", true, false).contains("SELECT"));
    assert!(
        crate::sql_engine::analyze_code(source)
            .violations
            .iter()
            .any(|warning| warning.rule_id == 2104)
    );
    assert!(
        !crate::sql_engine::build_navigator_tree(
            "CREATE OR REPLACE PROCEDURE test_proc AS BEGIN NULL; END;"
        )
        .is_empty()
    );
    assert!(crate::sql_engine::build_navigator_tree("").is_empty());
    Ok(())
}

#[tokio::test]
async fn sandbox_schema_catalog_and_row_edits_cover_composite_keys_and_errors() -> Result<()> {
    let db = sandbox::OracleSandbox::open("HR", false)?;
    let read_only = sandbox::OracleSandbox::open("HR", true)?;
    for kind in ALL_55_OBJECT_TYPES {
        db.list_objects("HR", kind, None).await?;
    }
    assert!(
        db.list_objects("HR", "TABLE", Some("empl"))
            .await?
            .iter()
            .any(|o| o.name == "EMPLOYEES")
    );
    assert!(
        db.list_objects("HR", "TABLE", Some("no_match"))
            .await?
            .is_empty()
    );
    assert_eq!(db.compile_invalid_objects("HR").await?["compiled"], 1);
    assert_eq!(db.compile_invalid_objects("HR").await?["compiled"], 0);
    assert!(read_only.compile_invalid_objects("HR").await.is_err());
    let detail = db.get_object_detail("HR", "TABLE", "EMPLOYEES").await?;
    assert!(detail.tabs.iter().any(|tab| !tab.kv.is_empty()));
    assert!(
        db.get_object_detail("HR", "TABLE", "VOAD_MISSING")
            .await
            .is_err()
    );
    db.execute_statement(
        "CREATE TABLE VOAD_EDIT (ID INTEGER, SEQ INTEGER, NAME TEXT, PRIMARY KEY(ID, SEQ))",
        10,
    )
    .await?;
    let keys = map(&[("ID", json!(1)), ("SEQ", json!(2))]);
    let old = map(&[
        ("ID", json!(1)),
        ("SEQ", json!(2)),
        ("NAME", json!("first")),
    ]);
    let new = map(&[("NAME", json!("O'Reilly"))]);
    assert_eq!(
        db.primary_key_columns("HR", "VOAD_EDIT").await?,
        ["ID", "SEQ"]
    );
    db.edit_table_row("HR", "VOAD_EDIT", "insert", &HashMap::new(), &old)
        .await?;
    db.edit_table_row("HR", "VOAD_EDIT", "update", &keys, &new)
        .await?;
    assert_eq!(
        db.execute_statement("SELECT NAME FROM VOAD_EDIT", 10)
            .await?
            .rows[0][0],
        "O'Reilly"
    );
    assert!(
        db.edit_table_row(
            "HR",
            "VOAD_EDIT",
            "delete",
            &map(&[("ID", json!(1))]),
            &HashMap::new()
        )
        .await
        .is_err()
    );
    assert!(
        read_only
            .edit_table_row("HR", "EMPLOYEES", "insert", &HashMap::new(), &old)
            .await
            .is_err()
    );
    db.edit_table_row("HR", "VOAD_EDIT", "delete", &keys, &HashMap::new())
        .await?;
    assert!(
        db.edit_table_row("HR", "VOAD_EDIT", "delete", &keys, &HashMap::new())
            .await
            .is_err()
    );
    Ok(())
}

#[tokio::test]
async fn sandbox_sessions_cover_presets_all_tabs_and_actions() -> Result<()> {
    let db = sandbox::OracleSandbox::open("HR", false)?;
    let read_only = sandbox::OracleSandbox::open("HR", true)?;
    let top = db.get_sessions(None).await?;
    for tab in ["sessions", "locks", "rbs_usage", "waits"] {
        assert!(
            top[tab]["columns"]
                .as_array()
                .is_some_and(|columns| !columns.is_empty()),
            "{tab}"
        );
    }
    for preset in [
        "preset:active",
        "preset:user",
        "preset:wait_lock",
        "preset:voad",
    ] {
        let filtered = db.get_sessions(Some(preset)).await?;
        let count = filtered["sessions"]["rows"].as_array().unwrap().len();
        assert!(
            count > 0 && count < top["sessions"]["rows"].as_array().unwrap().len(),
            "{preset}"
        );
    }
    assert_eq!(
        db.get_sessions(Some("no_session_has_this_value")).await?["sessions"]["rows"],
        json!([])
    );
    let detail = db.get_session_detail(108).await?;
    for tab in [
        "session_kv",
        "process_kv",
        "io",
        "waits",
        "current_statement",
        "open_cursors",
        "access",
        "locks",
        "rbs_usage",
        "long_ops",
        "statistics",
    ] {
        assert!(detail.get(tab).is_some(), "{tab}");
    }
    let serial = detail["serial"].as_i64().unwrap();
    db.session_action(108, serial, "trace_on").await?;
    assert!(
        db.get_session_detail(108).await?["session_kv"]
            .as_array()
            .unwrap()
            .iter()
            .any(|pair| pair[1] == "ENABLED (10046)")
    );
    db.session_action(108, serial, "trace_off").await?;
    for action in ["cancel_sql", "kill", "disconnect"] {
        db.session_action(108, serial, action).await?;
    }
    assert!(db.session_action(108, serial, "unsupported").await.is_err());
    assert!(db.session_action(108, serial + 1, "kill").await.is_err());
    assert!(db.get_session_detail(99999).await.is_err());
    assert!(
        read_only
            .session_action(108, serial, "trace_on")
            .await
            .is_err()
    );
    Ok(())
}

#[tokio::test]
async fn sandbox_tablespace_tabs_include_fractional_used_percentages() -> Result<()> {
    let db = sandbox::OracleSandbox::open("HR", false)?;
    let tabs = db.get_tablespaces().await?;
    for key in ["space", "files", "objects", "free_space", "io_stats"] {
        assert!(
            tabs[key]["rows"]
                .as_array()
                .is_some_and(|rows| !rows.is_empty())
        );
    }
    let cols = tabs["space"]["columns"].as_array().unwrap();
    let used = cols
        .iter()
        .position(|column| column["name"] == "PCT_USED")
        .unwrap();
    assert_eq!(tabs["space"]["rows"][0][used], json!(72.5));
    assert!(tabs.get("unknown").is_none());
    Ok(())
}

async fn oracle_from_env(prefix: &str, read_only: bool) -> Result<oracle_thin::OracleThinBackend> {
    let required = |suffix| std::env::var(format!("{prefix}_{suffix}"));
    let host = std::env::var("VOAD_TEST_ORACLE_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let port =
        std::env::var("VOAD_TEST_ORACLE_PORT").map_or(Ok(1521), |value| value.parse::<u16>())?;
    let service = std::env::var("VOAD_TEST_ORACLE_SERVICE").unwrap_or_else(|_| "FREEPDB1".into());
    oracle_thin::OracleThinBackend::connect(
        &host,
        port,
        &service,
        "",
        false,
        false,
        "",
        &required("USER")?,
        &required("PASSWORD")?,
        crate::models::ConnectAs::Normal,
        read_only,
        "",
    )
    .await
}

#[tokio::test]
#[ignore = "requires Oracle XE fixtures and a local TNS alias for VOAD_LOGIN_XE"]
async fn oracle_login_check_save_reopen_and_connect() -> Result<()> {
    use crate::models::{ConnectAs, DirectTargetType, SavedConnection};
    let path = std::env::temp_dir().join(format!("voad-xe-login-{}.db", Uuid::new_v4()));
    let record = SavedConnection {
        id: "xe-login".into(),
        user: std::env::var("VOAD_TEST_ORACLE_USER")?,
        password: std::env::var("VOAD_TEST_ORACLE_PASSWORD")?,
        host: std::env::var("VOAD_TEST_ORACLE_HOST").unwrap_or_else(|_| "127.0.0.1".into()),
        port: std::env::var("VOAD_TEST_ORACLE_PORT")?.parse()?,
        service_name: std::env::var("VOAD_TEST_ORACLE_SERVICE")?,
        method: ConnectMethod::Direct,
        save_password: true,
        alias: "XE Login Test".into(),
        ..Default::default()
    };
    let initial_count;
    {
        let store = Arc::new(UserStore::from_connection(rusqlite::Connection::open(&path)?)?);
        let manager = SessionManager::new(store.clone());
        initial_count = store.list_connections()?.len();
        let req = ConnectRequest::from(record.clone());
        let info = manager.test_connection(req.clone()).await?;
        assert!(!info.is_sandbox);
        assert!(manager.get(&info.session_id).await.is_err());
        assert!(store.get_connection(&record.id)?.is_none());
        let mut wrong = req.clone();
        wrong.password = "VOAD incorrect password for negative test".into();
        assert!(manager.test_connection(wrong).await.is_err());
        let mut invalid_sid = req.clone();
        invalid_sid.target_type = DirectTargetType::Sid;
        invalid_sid.sid = "VOAD_MISSING_SID".into();
        assert!(manager.test_connection(invalid_sid).await.is_err());
        let mut denied = req.clone();
        denied.connect_as = ConnectAs::SysDBA;
        assert!(manager.test_connection(denied).await.is_err());
        let mut ldap_descriptor = req.clone();
        ldap_descriptor.method = ConnectMethod::Ldap;
        ldap_descriptor.ldap_descriptor = req.direct_database();
        assert!(!manager.test_connection(ldap_descriptor.clone()).await?.is_sandbox);
        if let Ok(alias) = std::env::var("VOAD_TEST_LOGIN_LDAP_ALIAS") {
            ldap_descriptor.ldap_descriptor = alias;
            assert!(!manager.test_connection(ldap_descriptor.clone()).await?.is_sandbox);
            ldap_descriptor.ldap_descriptor = "VOAD_UNKNOWN_LDAP_ALIAS".into();
            assert!(manager.test_connection(ldap_descriptor).await.unwrap_err().to_string().contains("has no Oracle connect descriptor"));
        }
        if std::env::var_os("VOAD_TEST_LOGIN_TNS_ALIAS").is_some() {
            let mut tns = req.clone();
            tns.method = ConnectMethod::Tns;
            tns.database = std::env::var("VOAD_TEST_LOGIN_TNS_ALIAS")?;
            assert!(!manager.test_connection(tns.clone()).await?.is_sandbox);
            tns.database = "VOAD_UNKNOWN_TNS_ALIAS".into();
            assert!(manager.test_connection(tns).await.unwrap_err().to_string().contains("was not found"));
        }
        manager.connect(req).await?;
    }
    let store = Arc::new(UserStore::from_connection(rusqlite::Connection::open(&path)?)?);
    let reopened = store.get_connection(&record.id)?.context("saved Oracle login missing")?;
    assert_eq!(reopened.password, record.password);
    assert_eq!(store.list_connections()?.len(), initial_count + 1);
    let manager = SessionManager::new(store.clone());
    let info = manager.connect(reopened.into()).await?;
    let live = manager.get(&info.session_id).await?;
    assert_eq!(live.backend.execute_statement("SELECT 17 FROM DUAL", 1).await?.rows[0][0], json!(17));
    store.update_login_flags(&record.id, false, false)?;
    let cleared = store.get_connection(&record.id)?.context("cleared record missing")?;
    assert!(cleared.password.is_empty() && cleared.encrypted_password.is_none());
    assert!(manager.connect(cleared.into()).await.unwrap_err().to_string().contains("Password is required"));
    drop(manager);
    drop(store);
    std::fs::remove_file(path)?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires a disposable Oracle PDB initialized with VOAD_RELEASE_TEST and two test users"]
async fn oracle_release_smoke() -> Result<()> {
    let db = oracle_from_env("VOAD_TEST_ORACLE", false).await?;
    let limited = oracle_from_env("VOAD_TEST_LIMITED", true).await?;
    let owner = std::env::var("VOAD_TEST_ORACLE_USER")?.to_uppercase();

    let result = db.execute_statement(
        "SELECT TO_DATE('2026-12-09 07:08:09','YYYY-MM-DD HH24:MI:SS') AS D, CAST(72.5 AS NUMBER) AS N FROM DUAL",
        10,
    ).await?;
    assert_eq!(result.rows[0][0], "2026-12-09 07:08:09");
    assert_eq!(result.rows[0][1], json!(72.5));
    let text = db
        .execute_statement(
            "SELECT DETAILS FROM VOAD_RELEASE_TEST WHERE ID=1 AND SEQ=1",
            10,
        )
        .await
        .context("query CLOB fixture")?;
    assert_eq!(text.rows[0][0].as_str().unwrap().len(), 2000);
    assert!(db.execute_statement("SELECT FROM DUAL", 10).await.is_err());
    assert!(db.execute_statement("", 10).await.is_err());
    assert!(
        limited
            .execute_statement("DELETE FROM VOAD_RELEASE_TEST", 10)
            .await
            .is_err()
    );
    assert!(
        !db.explain_plan("SELECT * FROM VOAD_RELEASE_TEST")
            .await
            .context("explain plan")?
            .nodes
            .is_empty()
    );
    assert_eq!(
        db.execute_script("SELECT 1 FROM DUAL; SELECT 2 FROM DUAL;", 10)
            .await?
            .error_count,
        0
    );

    assert!(
        db.list_schemas(false)
            .await?
            .iter()
            .any(|schema| schema == &owner)
    );
    let version = db.execute_statement("SELECT version FROM v$instance", 1).await?;
    let legacy = version.rows[0][0].as_str().unwrap().starts_with("11.");
    assert_eq!(legacy, db.pre_12c);
    for kind in ALL_55_OBJECT_TYPES {
        if legacy && matches!(*kind, "SQL TRANSLATION PROFILE" | "UNIFIED AUDIT POLICY") {
            let error = db.list_objects(&owner, kind, None).await.unwrap_err();
            assert!(error.to_string().contains("requires Oracle 12c"), "{error}");
            continue;
        }
        db.list_objects(&owner, kind, Some("VOAD"))
            .await
            .with_context(|| format!("list objects: {kind}"))?;
    }
    let info = db
        .get_object_detail(&owner, "TABLE", "VOAD_RELEASE_TEST")
        .await
        .context("table metadata")?;
    assert!(
        info.tabs
            .iter()
            .any(|tab| tab.tab_id == "columns" && tab.rows.len() == 4)
    );
    let script = info.tabs.iter().find(|tab| tab.tab_id == "script")
        .and_then(|tab| tab.text.as_deref()).context("Missing Script")?;
    if legacy && script.contains("ORA-39212") {
        // Independently verify the missing XSL stylesheets on slim XE.
        let probe = oracle_from_env("VOAD_TEST_ORACLE", false).await?;
        let error = probe.execute_statement(
            "SELECT DBMS_METADATA.GET_DDL('TABLE','VOAD_RELEASE_TEST') FROM dual", 1,
        ).await.unwrap_err();
        assert!(error.to_string().contains("ORA-39212"), "{error:?}");
        eprintln!("Server reports ORA-39212. Script displays the error. DDL not verified.");
    } else {
        assert!(script.contains("CREATE TABLE"), "{script}");
    }
    assert!(info.tabs.iter().any(|tab| !tab.kv.is_empty()));
    assert!(
        db.get_object_detail(&owner, "TABLE", "VOAD_MISSING")
            .await
            .is_err()
    );
    let keys = map(&[("ID", json!(42)), ("SEQ", json!(2))]);
    let row = map(&[
        ("ID", json!(42)),
        ("SEQ", json!(2)),
        ("NAME", json!("write test")),
    ]);
    db.edit_table_row(&owner, "VOAD_RELEASE_TEST", "insert", &HashMap::new(), &row)
        .await
        .context("insert row")?;
    db.edit_table_row(
        &owner,
        "VOAD_RELEASE_TEST",
        "update",
        &keys,
        &map(&[("NAME", json!("updated"))]),
    )
    .await
    .context("update row")?;
    assert_eq!(
        db.execute_statement(
            "SELECT NAME FROM VOAD_RELEASE_TEST WHERE ID=42 AND SEQ=2",
            10
        )
        .await?
        .rows[0][0],
        "updated"
    );
    db.edit_table_row(
        &owner,
        "VOAD_RELEASE_TEST",
        "delete",
        &keys,
        &HashMap::new(),
    )
    .await?;
    db.rollback().await?;
    assert!(
        db.edit_table_row(
            &owner,
            "VOAD_RELEASE_TEST",
            "delete",
            &keys,
            &HashMap::new()
        )
        .await
        .is_err()
    );

    let sessions = db
        .get_sessions(Some("preset:voad"))
        .await
        .context("list VOAD sessions")?;
    for key in ["sessions", "locks", "rbs_usage", "waits"] {
        assert!(
            sessions[key]["columns"]
                .as_array()
                .is_some_and(|columns| !columns.is_empty()),
            "{key}"
        );
    }
    for preset in ["preset:active", "preset:user", "preset:wait_lock"] {
        db.get_sessions(Some(preset)).await?;
    }
    let row = sessions["sessions"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| {
            row[2]
                == std::env::var("VOAD_TEST_LIMITED_USER")
                    .unwrap()
                    .to_uppercase()
        })
        .unwrap();
    let (sid, serial) = (row[0].as_i64().unwrap(), row[1].as_i64().unwrap());
    let detail = db
        .get_session_detail(sid)
        .await
        .context("session details")?;
    for key in [
        "io",
        "waits",
        "open_cursors",
        "access",
        "locks",
        "rbs_usage",
        "long_ops",
        "statistics",
    ] {
        assert!(
            detail[key]["columns"]
                .as_array()
                .is_some_and(|columns| !columns.is_empty()),
            "{key}"
        );
    }
    db.session_action(sid, serial, "trace_on")
        .await
        .context("enable trace")?;
    db.session_action(sid, serial, "trace_off")
        .await
        .context("disable trace")?;
    assert!(db.session_action(sid, serial, "unsupported").await.is_err());
    assert!(db.get_session_detail(-1).await.is_err());

    let tables = db.get_tablespaces().await?;
    for key in ["space", "files", "objects", "free_space", "io_stats"] {
        assert!(
            tables[key]["columns"]
                .as_array()
                .is_some_and(|columns| !columns.is_empty()),
            "{key}"
        );
    }
    assert!(
        tables["space"]["columns"]
            .as_array()
            .unwrap()
            .iter()
            .any(|column| column["name"] == "PCT_USED")
    );
    let fallback = limited.get_tablespaces().await?;
    assert!(
        fallback["space"]["rows"]
            .as_array()
            .is_some_and(|rows| !rows.is_empty())
    );
    assert!(
        limited
            .session_action(sid, serial, "trace_on")
            .await
            .is_err()
    );
    Ok(())
}

#[tokio::test]
async fn sandbox_browser_uses_identity_filters_and_safe_actions() -> Result<()> {
    use super::session_browser::{
        self as browser, Condition, Operator, Preset, SessionAction, SessionKey, SnapshotRequest,
        TraceStats,
    };
    let backend = sandbox::OracleSandbox::open("HR", false)?;
    let snapshot = backend
        .browser_snapshot(&SnapshotRequest {
            top: "locks".into(),
            ..Default::default()
        })
        .await?;
    let (cols, rows) = browser::read_table(&snapshot["sessions"]).unwrap();
    assert!(!rows.is_empty());
    let key = rows
        .iter()
        .filter_map(|row| SessionKey::read(&cols, row))
        .find(|key| key.sid == 108)
        .unwrap();
    let links = browser::read_table(&snapshot["links"]).unwrap();
    assert!(
        links
            .1
            .iter()
            .any(|row| browser::link_key(&links.0, row, "WAITER") == Some(key))
    );
    let filtered = backend
        .browser_snapshot(&SnapshotRequest {
            preset: Preset::Active,
            quick_field: "SID".into(),
            quick: "108".into(),
            custom: Some(browser::SavedFilter {
                name: "HR only".into(),
                any: false,
                conditions: vec![Condition {
                    field: "USERNAME".into(),
                    operator: Operator::Equals,
                    value: "HR".into(),
                }],
            }),
            ..Default::default()
        })
        .await?;
    assert_eq!(filtered["sessions"]["rows"].as_array().unwrap().len(), 1);
    assert!(
        backend
            .browser_details(
                SessionKey {
                    serial: key.serial + 1,
                    ..key
                },
                false,
                "session_kv"
            )
            .await
            .is_err()
    );
    assert!(
        backend
            .browser_sql(key, false, None)
            .await?
            .text
            .contains("UPDATE")
    );
    backend
        .browser_action(
            key,
            false,
            SessionAction::TraceOn {
                waits: true,
                binds: false,
                plan_stats: TraceStats::First,
            },
            None,
        )
        .await?;
    backend
        .browser_action(key, false, SessionAction::TraceOff, None)
        .await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires the disposable Oracle XE fixture documented in MEMORY.md"]
async fn oracle_session_browser_cursor_boundaries() -> Result<()> {
    use super::session_browser::{self as browser, Preset, SnapshotRequest};
    let monitor = oracle_from_env("VOAD_TEST_ORACLE", false).await?;
    let query = "SELECT LEVEL AS seq, RPAD('a',650,'x') AS txt
                 FROM dual CONNECT BY LEVEL <= 200 ORDER BY 1";
    for limit in [0, 1, 64, 65, 130, 230] {
        let (columns, rows) = monitor.browser_rows(query, limit).await?;
        assert_eq!(columns.len(), 2);
        assert_eq!(columns[0].name, "SEQ");
        assert_eq!(rows.len(), limit.min(200));
        for (i, row) in rows.iter().enumerate() {
            assert_eq!(row[0], json!(i + 1));
            assert_eq!(row[1].as_str().unwrap().len(), 650);
        }
    }
    // A PDB may hide SYS view text from the root container. Use local data
    // with known values, and only remove a table we successfully created.
    let table = format!("VOAD_LONG_{}", std::process::id());
    monitor.execute_statement(
        &format!("CREATE TABLE {table} (payload LONG, label VARCHAR2(10), n NUMBER)"), 1,
    ).await?;
    let result = async {
        for size in [0, 14, 650, 3900] {
            monitor.execute_statement(
                &format!("INSERT INTO {table} VALUES (RPAD('x',{size},'x'),'row{size}',{size})"), 1,
            ).await?;
        }
        let (_, rows) = monitor.browser_rows(
            &format!("SELECT payload, label, n FROM {table} ORDER BY n"), 4,
        ).await?;
        Ok::<_, anyhow::Error>(rows)
    }.await;
    monitor.rollback().await?;
    monitor.execute_statement(&format!("DROP TABLE {table} PURGE"), 1).await?;
    let rows = result?;
    assert_eq!(rows.len(), 4);
    for (row, size) in rows.iter().zip([0, 14, 650, 3900]) {
        assert_eq!(row[1], format!("row{size}"));
        assert_eq!(row[2], json!(size));
        if size == 0 {
            assert!(row[0].is_null());
        } else {
            assert_eq!(row[0], "x".repeat(size));
        }
    }
    let error = monitor.browser_rows("SELECT * FROM", 1).await.unwrap_err();
    assert!(format!("{error:#}").contains("ORA-00903"));
    assert!(error.is::<oracle_rs::Error>());
    for preset in Preset::ALL {
        let result = monitor.browser_snapshot(&SnapshotRequest {
            preset,
            ..Default::default()
        }).await.with_context(|| format!("Preset {preset:?}"))?;
        let (columns, _) = browser::read_table(&result["sessions"]).unwrap();
        assert!(columns.iter().any(|column| column == "CON_ID"));
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires the disposable Oracle XE fixture documented in MEMORY.md"]
async fn oracle_session_browser_blocker_waiter_flow() -> Result<()> {
    use super::session_browser::{
        self as browser, Condition, Operator, Preset, SessionAction, SessionKey, SnapshotRequest,
        TraceStats,
    };
    use std::time::Duration;
    let monitor = oracle_from_env("VOAD_TEST_ORACLE", false).await?;
    let blocker = oracle_from_env("VOAD_TEST_ORACLE", false).await?;
    let waiter = oracle_from_env("VOAD_TEST_ORACLE", false).await?;
    let limited = oracle_from_env("VOAD_TEST_LIMITED", true).await?;
    for (session, module) in [
        (&monitor, "VOAD SB MONITOR"),
        (&blocker, "VOAD SB BLOCKER"),
        (&waiter, "VOAD SB WAITER"),
    ] {
        session
            .execute_statement(
                &format!("BEGIN DBMS_APPLICATION_INFO.SET_MODULE('{module}',NULL); END;"),
                1,
            )
            .await?;
    }
    let sessions = monitor
        .browser_snapshot(&SnapshotRequest {
            top: "sessions".into(),
            rac: true,
            preset: Preset::Voad,
            ..Default::default()
        })
        .await
        .context("RAC-compatible session list on XE")?;
    let (cols, rows) = browser::read_table(&sessions["sessions"]).unwrap();
    let get = |name| {
        rows.iter()
            .find(|row| browser::cell(&cols, row, "MODULE").and_then(Value::as_str) == Some(name))
            .and_then(|row| SessionKey::read(&cols, row))
    };
    let block_key = get("VOAD SB BLOCKER").context("blocker identity")?;
    let wait_key = get("VOAD SB WAITER").context("waiter identity")?;
    let monitor_key = get("VOAD SB MONITOR").context("monitor identity")?;
    assert_ne!(block_key, wait_key);
    if monitor.pre_12c {
        assert_eq!(wait_key.container, 0);
        assert!(monitor.browser_details(SessionKey { container: 1, ..wait_key }, false, "session_kv").await.is_err());
    }
    let empty = monitor.browser_snapshot(&SnapshotRequest {
        quick_field: "MODULE".into(),
        quick: "VOAD_NO_MATCH_93852".into(),
        ..Default::default()
    }).await?;
    let (empty_cols, empty_rows) = browser::read_table(&empty["sessions"]).unwrap();
    assert_eq!(empty_cols, cols);
    assert!(empty_rows.is_empty());
    let denied = limited.browser_snapshot(&SnapshotRequest::default()).await.unwrap_err();
    assert!(denied.to_string().contains("ORA-00942") || denied.to_string().contains("ORA-01031"), "{denied}");
    assert!(
        monitor
            .browser_action(monitor_key, false, SessionAction::Kill, None)
            .await
            .is_err()
    );
    assert!(
        monitor
            .browser_details(
                SessionKey {
                    serial: wait_key.serial + 1,
                    ..wait_key
                },
                false,
                "session_kv"
            )
            .await
            .is_err()
    );
    assert!(
        limited
            .browser_action(wait_key, false, SessionAction::Kill, None)
            .await
            .is_err()
    );
    let filtered = monitor
        .browser_snapshot(&SnapshotRequest {
            top: "sessions".into(),
            quick_field: "MODULE".into(),
            quick: "VOAD SB WAITER".into(),
            custom: Some(browser::SavedFilter {
                name: "SID".into(),
                any: false,
                conditions: vec![Condition {
                    field: "SID".into(),
                    operator: Operator::Equals,
                    value: wait_key.sid.to_string(),
                }],
            }),
            ..Default::default()
        })
        .await
        .context("server-side structured filter")?;
    assert_eq!(filtered["sessions"]["rows"].as_array().unwrap().len(), 1);
    let update = "UPDATE VOAD_RELEASE_TEST SET NAME='VOAD SB cancelled row' WHERE ID=1 AND SEQ=1";
    let held = blocker
        .execute_statement(
            "UPDATE VOAD_RELEASE_TEST SET NAME=NAME WHERE ID=1 AND SEQ=1",
            1,
        )
        .await
        .context("holding fixture row lock")?;
    assert_eq!(held.rows_affected, 1);
    let waiting = tokio::spawn(async move {
        let result = waiter.execute_statement(update, 1).await;
        (waiter, result)
    });
    let flow = tokio::time::timeout(Duration::from_secs(22), async {
        loop {
            let snapshot = monitor
                .browser_snapshot(&SnapshotRequest {
                    top: "locks".into(),
                    ..Default::default()
                })
                .await?;
            anyhow::ensure!(
                snapshot["links"]["error"].is_null(),
                "Oracle blocker query: {}",
                snapshot["links"]["error"]
            );
            let (cols, rows) = browser::read_table(&snapshot["links"]).unwrap();
            if let Some(row) = rows.iter().find(|row| {
                browser::link_key(&cols, row, "BLOCKER") == Some(block_key)
                    && browser::link_key(&cols, row, "WAITER") == Some(wait_key)
            }) {
                assert_eq!(
                    browser::cell(&cols, row, "LOCK_TYPE").and_then(Value::as_str),
                    Some("TX")
                );
                assert_eq!(
                    browser::cell(&cols, row, "OBJECT_NAME").and_then(Value::as_str),
                    Some("VOAD_RELEASE_TEST")
                );
                break;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        let details = monitor
            .browser_details(wait_key, false, "waits")
            .await
            .context("waiter details")?;
        assert!(details["current_waits"]["error"].is_null());
        let inspect = monitor
            .browser_sql(wait_key, false, None)
            .await
            .context("live cursor SQL and statistics")?;
        assert!(inspect.text.contains(update));
        assert!(
            inspect.information["rows"]
                .as_array()
                .is_some_and(|rows| !rows.is_empty())
        );
        assert!(
            inspect.plan.contains("VOAD_RELEASE_TEST"),
            "{}",
            inspect.plan
        );
        assert!(
            monitor
                .browser_action(
                    wait_key,
                    false,
                    SessionAction::CancelSql,
                    Some("0000000000000")
                )
                .await
                .is_err()
        );
        let cancel = monitor
            .browser_action(wait_key, false, SessionAction::CancelSql, Some(&inspect.sql_id))
            .await;
        if monitor.pre_12c {
            assert_eq!(cancel.unwrap_err().to_string(), browser::CANCEL_UNAVAILABLE);
            assert!(!waiting.is_finished(), "Cancel SQL must leave the waiter alone on 11g");
        } else {
            cancel.context("cancel the exact waiting SQL")?;
        }
        Ok::<_, anyhow::Error>(())
    })
    .await;
    // On 11g the lock must be released by its owner. On newer versions
    // Cancel SQL must finish the waiter while the row is still locked.
    if monitor.pre_12c || !matches!(flow, Ok(Ok(()))) {
        blocker.rollback().await?;
    }
    flow.context("waiting for the Oracle blocker/SQL flow")??;
    let outcome = tokio::time::timeout(Duration::from_secs(12), waiting).await;
    if !monitor.pre_12c {
        blocker.rollback().await?;
    }
    let (waiter_session, waiter_outcome) = outcome.context("Oracle waiter did not finish")??;
    if monitor.pre_12c {
        assert_eq!(waiter_outcome?.rows_affected, 1);
        waiter_session.rollback().await?;
    } else if let Ok(result) = waiter_outcome {
        assert_eq!(result.rows_affected, 0);
    }
    let row = monitor
        .execute_statement(
            &format!(
                "SELECT status, sql_id FROM v$session WHERE sid={} AND serial#={}",
                wait_key.sid, wait_key.serial
            ),
            1,
        )
        .await?;
    assert_eq!(row.rows[0][0], "INACTIVE");
    eprintln!("Verified lock wait and session identity");
    for tab in [
        "session_kv",
        "process_kv",
        "io",
        "waits",
        "open_cursors",
        "open_cursors_full",
        "access",
        "locks",
        "rbs_usage",
        "long_ops",
        "statistics",
    ] {
        let detail = monitor
            .browser_details(block_key, false, tab)
            .await
            .with_context(|| format!("{tab} details"))?;
        assert!(
            detail[tab]["error"].is_null(),
            "{tab}: {}",
            detail[tab]["error"]
        );
        assert!(
            detail[tab]["columns"]
                .as_array()
                .is_some_and(|cols| !cols.is_empty()),
            "{tab}"
        );
        eprintln!("Oracle detail loaded: {tab}");
    }
    eprintln!("Loading overall waits");
    let waits = monitor
        .browser_snapshot(&SnapshotRequest {
            top: "waits".into(),
            ..Default::default()
        })
        .await?;
    assert!(
        waits["wait_system"]["error"].is_null(),
        "{}",
        waits["wait_system"]["error"]
    );
    assert!(
        waits["wait_events"]["error"].is_null(),
        "{}",
        waits["wait_events"]["error"]
    );
    assert!(browser::read_table(&waits["wait_events"]).is_some_and(|(_, rows)| rows.len() > 24));
    assert!(
        waits["waits"]["error"].is_null(),
        "{}",
        waits["waits"]["error"]
    );
    eprintln!("Loading rollback segment usage");
    let rbs = monitor
        .browser_snapshot(&SnapshotRequest {
            top: "rbs_usage".into(),
            ..Default::default()
        })
        .await?;
    assert!(
        rbs["rbs_usage"]["error"].is_null(),
        "{}",
        rbs["rbs_usage"]["error"]
    );
    eprintln!("Checking Oracle trace and disconnect");
    monitor
        .browser_action(
            block_key,
            false,
            SessionAction::TraceOn {
                waits: true,
                binds: false,
                plan_stats: TraceStats::Never,
            },
            None,
        )
        .await?;
    monitor
        .browser_action(block_key, false, SessionAction::TraceOff, None)
        .await?;
    for (key, action) in [
        (block_key, SessionAction::Disconnect { immediate: false }),
        (wait_key, SessionAction::Kill),
    ] {
        if let Err(error) = monitor.browser_action(key, false, action, None).await {
            // XE can acknowledge a deferred kill. Require independent evidence
            // below and never repeat a destructive request.
            if !matches!(error.downcast_ref::<oracle_rs::Error>(),
                Some(oracle_rs::Error::OracleError { code: 31, .. })) {
                return Err(error);
            }
            eprintln!("Oracle marked {key} for termination");
        }
        let sql = format!("SELECT status FROM v$session WHERE sid={} AND serial#={}",
                          key.sid, key.serial);
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let status = monitor.execute_statement(&sql, 1).await?;
                if status.rows.is_empty() || status.rows[0][0] == "KILLED" {
                    return Ok::<(), anyhow::Error>(());
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }).await.with_context(|| format!("{key} still present after {action:?}"))??;
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires disposable Oracle XE"]
async fn oracle_editor_fetch_cancel_and_session_reuse() -> Result<()> {
    use super::editor::Settings;
    use std::time::Duration;
    let backend = oracle_from_env("VOAD_TEST_ORACLE", false).await?;
    let (_sender, cancel) = tokio::sync::watch::channel(false);
    let mut numbers = Vec::new();
    let mut pages = 0;
    let result = backend.execute_editor(
        "SELECT LEVEL AS N, RPAD('VOAD',220,'X') AS TEXT FROM DUAL CONNECT BY LEVEL <= 1450 ORDER BY N",
        &Settings::default(), cancel, &mut |page| {
            pages += 1;
            numbers.extend(page.rows.iter().map(|row| row[0].as_u64().unwrap()));
            assert!(page.rows.iter().all(|row| row[1].as_str().is_some_and(|s| s.len() == 220)));
        },
    ).await?;
    assert_eq!(numbers, (1..=1450).collect::<Vec<_>>());
    assert_eq!(result.rows_affected, 1450);
    assert!(pages > 2 && !result.cancelled);
    eprintln!("Oracle returned all 1450 rows across {pages} fetches");

    let (_wide_sender, wide_cancel) = tokio::sync::watch::channel(false);
    let mut wide_rows = 0;
    backend.execute_editor("SELECT LEVEL AS N, RPAD(TO_CHAR(LEVEL), 650, 'X') AS TXT FROM DUAL CONNECT BY LEVEL <= 180",
        &Settings::default(),wide_cancel,&mut |page| {
            for row in &page.rows {
                wide_rows+=1;
                assert_eq!(row[0],json!(wide_rows));
                assert!(row[1].as_str().unwrap().starts_with(&wide_rows.to_string()));
                assert_eq!(row[1].as_str().unwrap().len(),650);
            }
        }).await.context("multi-packet wide rows")?;
    assert_eq!(wide_rows, 180);
    let catalog = backend
        .editor_suggestions("VOAD_QA", "VOAD_RELEASE", &super::editor::Scope::Objects)
        .await?;
    assert!(catalog.iter().any(|item| item.name == "VOAD_RELEASE_TEST"));
    let fields = backend
        .editor_suggestions(
            "VOAD_QA",
            "DE",
            &super::editor::Scope::Columns {
                owner: "VOAD_QA".into(),
                table: "VOAD_RELEASE_TEST".into(),
            },
        )
        .await?;
    assert_eq!(fields[0].name, "DETAILS");
    let missing = backend
        .editor_suggestions(
            "VOAD_QA",
            "VOAD_MISSING_OBJECT",
            &super::editor::Scope::Objects,
        )
        .await?;
    assert!(missing.is_empty());
    let (_lob_sender, lob_cancel) = tokio::sync::watch::channel(false);
    let mut lob_rows = Vec::new();
    backend
        .execute_editor(
            "SELECT DETAILS FROM VOAD_RELEASE_TEST WHERE ID=1 AND SEQ=1",
            &Settings::default(),
            lob_cancel,
            &mut |page| lob_rows.extend(page.rows),
        )
        .await?;
    assert!(
        lob_rows[0][0]
            .as_str()
            .is_some_and(|value| value.len() >= 2000)
    );
    let (send, cancel) = tokio::sync::watch::channel(false);
    let mut rows = Vec::new();
    backend
        .execute_editor(
            "SELECT CAST(:1 AS NUMBER) FROM DUAL",
            &Settings {
                bindings: vec![oracle_rs::Value::Integer(71)],
                ..Settings::default()
            },
            cancel,
            &mut |page| rows.extend(page.rows),
        )
        .await?;
    assert_eq!(rows, vec![vec![json!(71)]]);
    drop(send);

    backend
        .execute_statement(
            "UPDATE VOAD_RELEASE_TEST SET NAME='VOAD transaction' WHERE ID=1 AND SEQ=1",
            1,
        )
        .await?;
    let (send, cancel) = tokio::sync::watch::channel(false);
    let trigger = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let _ = send.send(true);
    });
    let finished=tokio::time::timeout(Duration::from_secs(8),backend.execute_editor(
        "SELECT /*+ NO_PARALLEL */ SUM(MOD(a.n*b.n+c.n,7919)) FROM (SELECT LEVEL n FROM DUAL CONNECT BY LEVEL <= 1200) a CROSS JOIN (SELECT LEVEL n FROM DUAL CONNECT BY LEVEL <= 1200) b CROSS JOIN (SELECT LEVEL n FROM DUAL CONNECT BY LEVEL <= 300) c",&Settings::default(),cancel,&mut |_|{},
    )).await.context("Oracle did not acknowledge Cancel Query")??;
    trigger.await?;
    assert!(
        finished.cancelled,
        "Unexpected completion: {}",
        finished.message
    );
    let row = backend
        .execute_statement("SELECT NAME FROM VOAD_RELEASE_TEST WHERE ID=1 AND SEQ=1", 1)
        .await?;
    assert_eq!(
        row.rows[0][0], "VOAD transaction",
        "Cancel changed the Oracle transaction"
    );
    backend.rollback().await?;
    eprintln!("Oracle acknowledged cancellation and the session retained its transaction");
    let (_sender, cancel) = tokio::sync::watch::channel(false);
    let output = backend
        .execute_editor(
            "BEGIN DBMS_OUTPUT.PUT_LINE('VOAD XE line'); END;",
            &Settings {
                dbms_output: true,
                ..Settings::default()
            },
            cancel,
            &mut |_| {},
        )
        .await?;
    assert_eq!(output.dbms_output, ["VOAD XE line"]);

    Ok(())
}

#[tokio::test]
#[ignore = "requires disposable Oracle XE"]
async fn oracle_editor_script_stop_fetch_and_readonly_worker() -> Result<()> {
    use super::editor::{Settings, run_script};
    let backend = oracle_from_env("VOAD_TEST_ORACLE", false).await?;
    let (tx, cancel) = tokio::sync::watch::channel(false);
    let mut received = 0;
    let outcome = backend
        .execute_editor(
            "SELECT LEVEL AS N FROM DUAL CONNECT BY LEVEL <= 900",
            &Settings::default(),
            cancel,
            &mut |page| {
                received += page.rows.len();
                tx.send_replace(true);
            },
        )
        .await?;
    assert!(outcome.cancelled && received > 0 && received < 900);

    let (_tx, cancel) = tokio::sync::watch::channel(false);
    let (script,cancelled)=run_script(&backend,
        "DEFINE X=5\nPROMPT XE script\nSELECT &X AS X FROM DUAL;\nWHENEVER SQLERROR EXIT ROLLBACK\nSELECT NO_SUCH_COLUMN FROM DUAL;\nSELECT 99 FROM DUAL;",
        &Settings::default(),cancel).await;
    assert!(!cancelled);
    assert_eq!(script.error_count, 1);
    assert_eq!(script.statements.len(), 2);
    assert_eq!(script.statements[0].rows[0][0], json!(5));
    assert!(script.script_output.contains("XE script"));
    let limited = oracle_from_env("VOAD_TEST_LIMITED", true).await?;
    let (_tx, cancel) = tokio::sync::watch::channel(false);
    let flags = Settings {
        worker_schema: Some("VOAD_LIMITED".into()),
        ..Settings::default()
    };
    let mut rows = Vec::new();
    limited
        .execute_editor(
            "SELECT USER FROM DUAL",
            &flags,
            cancel.clone(),
            &mut |page| rows.extend(page.rows),
        )
        .await?;
    assert_eq!(rows[0][0], "VOAD_LIMITED");
    assert!(
        limited
            .execute_editor(
                "UPDATE VOAD_RELEASE_TEST SET NAME='forbidden'",
                &flags,
                cancel,
                &mut |_| {}
            )
            .await
            .is_err()
    );
    Ok(())
}

#[tokio::test]
#[ignore = "requires the disposable Oracle XE fixture and EXECUTE on SYS.DBMS_LOCK"]
async fn oracle_catalog_compare_export_and_parse_without_execution() -> Result<()> {
    let backend = oracle_from_env("VOAD_TEST_ORACLE", false).await?;
    let observer = oracle_from_env("VOAD_TEST_ORACLE", false).await?;
    let owner = std::env::var("VOAD_TEST_ORACLE_USER")?;
    let suffix = Uuid::new_v4().simple().to_string().to_uppercase();
    let suffix = &suffix[..8];
    let src = format!("VOAD_S_{suffix}");
    let dst = format!("VOAD_T_{suffix}");
    backend.execute_statement(&format!("CREATE TABLE {src} (ID NUMBER PRIMARY KEY, LABEL VARCHAR2(30))"), 0).await?;
    backend.execute_statement(&format!("CREATE TABLE {dst} (ID NUMBER PRIMARY KEY REFERENCES {src}(ID), LABEL VARCHAR2(30))"), 0).await?;
    let run = async {
        backend.execute_statement(&format!("INSERT INTO {src} SELECT LEVEL, 'original' FROM DUAL CONNECT BY LEVEL <= 241"), 0).await?;
        backend.execute_statement(&format!("INSERT INTO {dst} SELECT ID, CASE WHEN ID=240 THEN 'changed' ELSE LABEL END FROM {src}"), 0).await?;
        backend.commit().await?;
        let comparison = backend.compare_data(&owner, &src, &owner, &dst).await?;
        assert_eq!(comparison.source_count, 241);
        assert_eq!(comparison.target_count, 241);
        assert_eq!(comparison.matches_count, 240);
        assert_eq!(comparison.differences[0]["target"]["LABEL"], "changed");
        let schema = backend.compare_schemas(&owner, &owner).await?;
        assert!(schema.items.is_empty());
        let catalog = backend.schema_catalog(&owner).await?;
        assert!(catalog.tables[&src][0].primary);
        assert!(catalog.relations.iter().any(|key| key.from == dst && key.to == src));
        let ddl = backend.export_ddl(&owner, &["TABLE".into()], &[src.clone(), dst.clone()]).await?;
        assert!(ddl.contains(&src) && ddl.contains(&dst));
        assert!(backend.export_ddl(&owner, &["TABLE".into()], &["NO_SUCH_VOAD_TABLE".into()]).await.is_err());
        backend.verify_statement(&format!("DELETE FROM {src} WHERE 1 = 1")).await?;
        assert_eq!(backend.execute_statement(&format!("SELECT COUNT(*) FROM {src}"), 1).await?.rows[0][0], 241);
        assert!(backend.verify_statement("DROP TABLE VOAD_RELEASE_TEST").await.is_err());
        let lock = 461_298_176;
        backend.team_lock(lock, "checkout").await?;
        assert!(observer.team_lock(lock, "checkout").await.is_err());
        backend.team_lock(lock, "verify").await?;
        backend.team_lock(lock, "release").await?;
        observer.team_lock(lock, "checkout").await?;
        observer.team_lock(lock, "release").await?;
        Ok::<_, anyhow::Error>(())
    }.await;
    let _ = backend.execute_statement(&format!("DROP TABLE {dst} PURGE"), 0).await;
    let _ = backend.execute_statement(&format!("DROP TABLE {src} PURGE"), 0).await;
    run
}

#[tokio::test]
#[ignore = "requires Oracle XE with DEBUG CONNECT SESSION and EXECUTE on SYS.DBMS_DEBUG"]
async fn oracle_plsql_debugger_pauses_and_can_step() -> Result<()> {
    use crate::db::debugger::{Breakpoint, Command, Event, Session, Step};
    let backend = oracle_from_env("VOAD_TEST_ORACLE", false).await?;
    let owner = std::env::var("VOAD_TEST_ORACLE_USER")?;
    let id = Uuid::new_v4().simple().to_string().to_uppercase();
    let procedure = format!("VOAD_DEBUG_{}", &id[..8]);
    backend.execute_statement(&format!(
        "CREATE PROCEDURE {procedure}(p_initial IN NUMBER) IS
         n NUMBER := p_initial;
         BEGIN
           n := n + 1;
           n := n + 1;
           IF n <> 5 THEN raise_application_error(-20005, 'Incorrect result'); END IF;
         END;"), 0).await?;
    backend.execute_statement(&format!("ALTER PROCEDURE {procedure} COMPILE DEBUG"), 0).await?;
    let result = async {
        let (client, commands) = tokio::sync::mpsc::channel(1);
        let (events, mut reader) = tokio::sync::mpsc::unbounded_channel();
        let (_stop, stop) = tokio::sync::oneshot::channel();
        let script = format!("BEGIN
  {procedure}(:initial);
END;");
        let points = vec![Breakpoint { owner: owner.clone(), unit: procedure.clone(), namespace: 1, line: 4 }];
        let run = backend.debug_plsql(&script, &owner, points, Session { bindings: vec![oracle_rs::Value::Integer(3)], commands, events, stop });
        tokio::pin!(run);
        let mut stopped_in_unit = false;
        let mut stepped = false;
        let mut reached_cursor = false;
        loop {
            tokio::select! {
                Some(event) = reader.recv() => match event {
                    Event::Paused(pause) => {
                        eprintln!("PL/SQL debugger pause: {pause:?}");
                        let in_unit = pause.unit.as_deref() == Some(procedure.as_str());
                        let command = if in_unit && pause.line == Some(4) {
                            stopped_in_unit = true;
                            Command::Step(Step::Over)
                        } else if in_unit && pause.line == Some(5) {
                            stepped = true;
                            Command::RunTo(Breakpoint { owner: owner.clone(), unit: procedure.clone(), namespace: 1, line: 6 })
                        } else {
                            reached_cursor |= in_unit && pause.line == Some(6);
                            Command::Step(Step::Continue)
                        };
                        client.send(command).await?;
                    }
                    Event::Detail(detail) => eprintln!("PL/SQL debugger: {detail}"),
                    Event::BreakpointChanged(..) => {} ,
                },
                result = &mut run => { result?; break; }
                _ = tokio::time::sleep(std::time::Duration::from_secs(45)) => anyhow::bail!("Debugger timed out"),
            }
        }
        assert!(stopped_in_unit && stepped && reached_cursor);
        Ok::<_, anyhow::Error>(())
    }.await;
    let _ = backend.execute_statement(&format!("DROP PROCEDURE {procedure}"), 0).await;
    result
}

#[tokio::test]
#[ignore = "requires an Oracle fixture with the catalog role; exercises the disabled pack path on XE"]
async fn oracle_tuning_advisor_checks_pack_before_creating_task() -> Result<()> {
    let backend = oracle_from_env("VOAD_TEST_ORACLE", false).await?;
    let invalid = backend.tune_sql("invalid").await.unwrap_err().to_string();
    assert!(invalid.contains("valid Oracle SQL ID"));
    let packages = backend.execute_statement(
        "SELECT value FROM v$parameter WHERE name = 'control_management_pack_access'", 1,
    ).await?;
    let pack = packages.rows[0][0].as_str().unwrap_or_default();
    if pack != "DIAGNOSTIC+TUNING" {
        let disabled = backend.tune_sql("0000000000000").await.unwrap_err().to_string();
        assert!(disabled.contains("CONTROL_MANAGEMENT_PACK_ACCESS=DIAGNOSTIC+TUNING"));
        eprintln!("{disabled}");
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires VOAD_TEST_ORACLE and the disposable VOAD_RELEASE_TEST table"]
async fn oracle_schema_browser_index_and_table_tabs() -> Result<()> {
    let db=oracle_from_env("VOAD_TEST_ORACLE",false).await?;
    let owner=std::env::var("VOAD_TEST_ORACLE_USER")?;
    let table=db.get_object_detail(&owner,"TABLE","VOAD_RELEASE_TEST").await.context("loading table")?;
    assert_eq!(table.active_tab,"columns");
    for key in ["synonyms","referential","partitioning","columns"] {
        let page=table.tabs.iter().find(|p|p.tab_id==key).unwrap();
        assert!(!page.columns.is_empty(),"{:?}",page.text);
    }
    let indexes=table.tabs.iter().find(|p|p.tab_id=="indexes").unwrap();
    // ALL_INDEXES has no implicit ordering. The fixture also has a NAME index.
    let pk = db.execute_statement(
        "SELECT index_name FROM user_constraints WHERE table_name='VOAD_RELEASE_TEST' AND constraint_type='P'",
        1,
    ).await?;
    let index = pk.rows.first().and_then(|r| r[0].as_str()).context("missing fixture primary key")?;
    assert!(indexes.rows.iter().any(|row| row[0] == index), "missing primary index {index}");
    let detail=db.get_object_detail(&owner,"INDEX",index).await.context("loading index")?;
    assert_eq!(detail.active_tab,"columns");
    assert_eq!(detail.tabs[0].rows[0][1],"ID");
    assert_eq!(detail.tabs[0].rows[1][1],"SEQ");
    assert_eq!(detail.tabs[1].rows.first().map(|row| &row[3]),Some(&json!("P")), "{:?}", detail.tabs[1].text);
    let constraints = table.tabs.iter().find(|tab| tab.tab_id == "constraints").unwrap();
    assert!(constraints.rows.iter().any(|row| row[1] == "P"), "{:?} {:?}", constraints.text, constraints.rows);
    assert!(!detail.tabs[2].columns.is_empty());
    assert!(detail.tabs[2].rows.is_empty());
    assert_eq!(detail.tabs[3].kind,"grid","{:?}",detail.tabs[3].text);
    assert!(db.get_object_detail(&owner,"INDEX","VOAD_NONEXISTENT_INDEX").await.is_err());
    Ok(())
}

/// Forward one disposable XE connection. Drop the first server reply after
/// arming, so the client cannot know whether the operation took effect.
async fn oracle_reply_relay(
    silent: Option<tokio::sync::oneshot::Sender<()>>,
) -> Result<(
    oracle_thin::OracleThinBackend,
    std::sync::Arc<std::sync::atomic::AtomicBool>,
    tokio::task::JoinHandle<Result<()>>,
)> {
    use std::sync::atomic::{AtomicBool, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    let host = std::env::var("VOAD_TEST_ORACLE_HOST")?;
    anyhow::ensure!(host == "127.0.0.1");
    let port = std::env::var("VOAD_TEST_ORACLE_PORT")?.parse::<u16>()?;
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let local = listener.local_addr()?.port();
    let armed = std::sync::Arc::new(AtomicBool::new(false));
    let drop_reply = armed.clone();
    let relay = tokio::spawn(async move {
        let (client, _) = listener.accept().await?;
        drop(listener);
        let server = TcpStream::connect(("127.0.0.1", port)).await?;
        let (mut input, mut output) = client.into_split();
        let (mut reply, mut send) = server.into_split();
        let hold = silent.is_some();
        let down = async {
            let mut buf = [0; 16384];
            loop {
                let n = reply.read(&mut buf).await?;
                anyhow::ensure!(n > 0);
                if drop_reply.load(Ordering::SeqCst) {
                    if let Some(signal) = silent {
                        // Keep both sockets open, withhold the server's first
                        // reply and let the test request Stop at this exact point.
                        signal
                            .send(())
                            .map_err(|_| anyhow::anyhow!("lost observer"))?;
                        return std::future::pending::<Result<()>>().await;
                    }
                    return Ok::<_, anyhow::Error>(());
                }
                output.write_all(&buf[..n]).await?;
            }
        };
        tokio::select! {
            result = down => result,
            result = tokio::io::copy(&mut input, &mut send) => {
                result?;
                anyhow::ensure!(hold, "client closed before reply");
                Ok(())
            },
        }
    });
    let db = oracle_thin::OracleThinBackend::connect(
        &host,
        local,
        &std::env::var("VOAD_TEST_ORACLE_SERVICE")?,
        "",
        false,
        false,
        "",
        &std::env::var("VOAD_TEST_ORACLE_USER")?,
        &std::env::var("VOAD_TEST_ORACLE_PASSWORD")?,
        crate::models::ConnectAs::Normal,
        false,
        "",
    )
    .await?;
    Ok((db, armed, relay))
}

#[tokio::test]
#[ignore = "requires disposable Oracle XE on loopback"]
async fn oracle_editor_lost_write_reply_never_replays_or_resolves_on_another_session() -> Result<()>
{
    use std::sync::atomic::Ordering;
    use tokio::time::{Duration, timeout};

    anyhow::ensure!(std::env::var("VOAD_TEST_ORACLE_HOST")? == "127.0.0.1");
    let observer = oracle_from_env("VOAD_TEST_ORACLE", false).await?;
    let table = format!("QA_{}", &uuid::Uuid::new_v4().simple().to_string()[..12]);
    observer
        .execute_statement(&format!("CREATE TABLE {table} (n NUMBER)"), 1)
        .await?;
    let run = async {
        for (mode, expected) in [
            ("editor", 0),
            ("read", 0),
            ("fetch", 0),
            ("script", 0),
            ("batch", 0),
            ("rollback", 0),
            ("commit", 1),
            ("block", 2),
            ("exit_commit", 3),
        ] {
            let (db, armed, relay) = oracle_reply_relay(None).await?;
            let insert = format!("INSERT INTO {table} VALUES (1)");
            if matches!(
                mode,
                "commit" | "rollback" | "read" | "fetch" | "exit_commit"
            ) {
                db.execute_statement(&insert, 1).await?;
            }
            armed.store(mode != "fetch", Ordering::SeqCst);
            let error = match mode {
                "fetch" => {
                    let (_tx, cancel) = tokio::sync::watch::channel(false);
                    let mut rows = 0;
                    let error = db
                        .execute_editor(
                            "SELECT level FROM dual CONNECT BY level <= 1450",
                            &editor::Settings::default(),
                            cancel,
                            &mut |page| {
                                rows += page.rows.len();
                                if rows >= 65 && page.more {
                                    armed.store(true, Ordering::SeqCst);
                                }
                            },
                        )
                        .await
                        .err()
                        .expect("fetch must fail");
                    let message = editor::execution_error(&error);
                    assert!((65..1450).contains(&rows), "{rows}");
                    assert!(message.contains("Fetch next page"), "{message}");
                    println!("Fetch interrupted after {rows} rows");
                    Some(error)
                }
                "batch" => {
                    let report = db.execute_script(&format!("{insert}; COMMIT;"), 1).await?;
                    assert_eq!(report.statements.len(), 1);
                    assert!(report.script_output.contains("Script stopped"));
                    Some(anyhow::anyhow!("{}", report.statements[0].message))
                }
                "script" | "exit_commit" => {
                    let (_tx, cancel) = tokio::sync::watch::channel(false);
                    let script = if mode == "script" {
                        format!("{insert};\nPROMPT UNREACHABLE\nCOMMIT;")
                    } else {
                        "WHENEVER SQLERROR EXIT COMMIT\nSET UNKNOWN ON\nPROMPT UNREACHABLE".into()
                    };
                    let (report, cancelled) =
                        editor::run_script(&db, &script, &editor::Settings::default(), cancel)
                            .await;
                    assert!(!cancelled);
                    assert_eq!(report.error_count, 1, "{}", report.script_output);
                    assert!(!report.script_output.contains("UNREACHABLE"));
                    assert_eq!(report.statements.len(), 1);
                    Some(anyhow::anyhow!("{}", report.statements[0].message))
                }
                "read" => db.execute_statement("SELECT 1 FROM dual", 1).await.err(),
                "rollback" => db.rollback().await.err(),
                "commit" => db.commit().await.err(),
                "block" => db
                    .execute_statement(&format!("BEGIN {insert}; COMMIT; END;"), 1)
                    .await
                    .err(),
                _ => {
                    let (_tx, cancel) = tokio::sync::watch::channel(false);
                    db.execute_editor(&insert, &editor::Settings::default(), cancel, &mut |_| {})
                        .await
                        .err()
                }
            }
            .expect("lost reply must not report success");
            relay.await??;
            assert!(
                error.to_string().contains("outcome unknown"),
                "{mode}: {error:#}"
            );
            for op in [db.commit().await, db.rollback().await] {
                assert!(op.unwrap_err().to_string().contains("outcome unknown"));
            }
            assert!(db.execute_statement(&insert, 1).await.is_err());
            assert!(db.execute_statement("SELECT 1 FROM dual", 1).await.is_err());
            let count = observer
                .execute_statement(&format!("SELECT COUNT(*) FROM {table}"), 1)
                .await?;
            assert_eq!(count.rows[0][0], json!(expected));
            println!("Dropped {mode} reply: outcome unknown, observer rows={expected}");
        }
        Ok::<_, anyhow::Error>(())
    };
    let result = timeout(Duration::from_secs(45), run).await;
    observer
        .execute_statement(&format!("DROP TABLE {table} PURGE"), 1)
        .await?;
    result?
}

#[tokio::test]
#[ignore = "requires disposable Oracle XE on loopback"]
async fn oracle_editor_silent_reply_ends_wait_and_closes_transport() -> Result<()> {
    use std::sync::atomic::Ordering;
    use tokio::time::{Duration, Instant, timeout};
    anyhow::ensure!(std::env::var("VOAD_TEST_ORACLE_HOST")? == "127.0.0.1");
    let observer = oracle_from_env("VOAD_TEST_ORACLE", false).await?;
    let table = format!("QA_{}", &uuid::Uuid::new_v4().simple().to_string()[..12]);
    observer
        .execute_statement(&format!("CREATE TABLE {table} (n NUMBER)"), 1)
        .await?;
    let probe = |mode: &'static str, id: u32| {
        let table = &table;
        let observer = &observer;
        async move {
            let (signal, held) = tokio::sync::oneshot::channel();
            let (db, armed, relay) = oracle_reply_relay(Some(signal)).await?;
            let insert = format!("INSERT INTO {table} VALUES ({id})");
            if !matches!(mode, "script" | "read") {
                db.execute_statement(&insert, 1).await?;
            }
            armed.store(mode != "fetch", Ordering::SeqCst);
            let (stop, cancel) = tokio::sync::watch::channel(false);
            let settings = editor::Settings::default();
            let mut rows = 0;
            let operation = async {
                match mode {
                    "commit" => db.commit().await.err(),
                    "rollback" => db.rollback().await.err(),
                    "editor_commit" => db
                        .execute_editor("COMMIT;", &settings, cancel, &mut |_| {})
                        .await
                        .err(),
                    "batch" => {
                        let result = db
                            .execute_script("ROLLBACK; SELECT 1 FROM dual;", 1)
                            .await
                            .unwrap();
                        assert_eq!(result.statements.len(), 1);
                        Some(anyhow::anyhow!("{}", result.script_output))
                    }
                    "script" | "exit_commit" => {
                        let sql = if mode == "script" {
                            format!("{insert};\nPROMPT UNREACHABLE\nCOMMIT;")
                        } else {
                            "WHENEVER SQLERROR EXIT COMMIT\nSET UNKNOWN ON\nPROMPT UNREACHABLE"
                                .to_owned()
                        };
                        let (report, cancelled) =
                            editor::run_script(&db, &sql, &settings, cancel).await;
                        assert!(!cancelled);
                        assert_eq!(report.error_count, 1);
                        assert!(!report.script_output.contains("UNREACHABLE"));
                        Some(anyhow::anyhow!("{}", report.script_output))
                    }
                    "read" => db
                        .execute_editor("SELECT 1 FROM dual", &settings, cancel, &mut |_| {})
                        .await
                        .err(),
                    "fetch" => db
                        .execute_editor(
                            "SELECT level FROM dual CONNECT BY level <= 1450",
                            &settings,
                            cancel,
                            &mut |page| {
                                rows += page.rows.len();
                                if rows >= 65 && page.more {
                                    armed.store(true, Ordering::SeqCst);
                                }
                            },
                        )
                        .await
                        .err(),
                    _ => unreachable!(),
                }
            };
            tokio::pin!(operation);
            tokio::select! {
                result = &mut operation => anyhow::bail!("unexpected early result {result:?}"),
                reply = held => reply?,
            }
            let stop_requested = matches!(mode, "fetch" | "script" | "read" | "editor_commit");
            let start = Instant::now();
            if stop_requested {
                stop.send_replace(true);
            }
            let error = operation.await.expect("silent reply cannot report success");
            let elapsed = start.elapsed();
            let message = format!("{error:#}");
            println!("Silent {mode} elapsed={elapsed:?} message={message}");
            let expected = if stop_requested {
                "Stop timed out after 15"
            } else {
                "timed out after 60"
            };
            assert!(message.contains(expected), "{message}");
            if mode == "exit_commit" {
                assert!(message.contains("Unsupported script option UNKNOWN"));
            }
            // A logical closed flag alone would leave a transaction holding
            // locks on the wire. Require the relay to see EOF before dropping db.
            timeout(Duration::from_secs(2), relay).await???;
            assert_eq!(message.contains("outcome unknown"), mode != "read");
            if mode != "read" {
                for op in [db.commit().await, db.rollback().await] {
                    assert!(op.unwrap_err().to_string().contains("outcome unknown"));
                }
                assert!(db.execute_statement(&insert, 1).await.is_err());
            }
            let count = observer
                .execute_statement(&format!("SELECT COUNT(*) FROM {table} WHERE n={id}"), 1)
                .await?;
            let visible = matches!(mode, "commit" | "exit_commit" | "editor_commit");
            println!("Observer {mode} rows={} client_eof=true", count.rows[0][0]);
            assert_eq!(count.rows[0][0], json!(u32::from(visible)));
            Ok::<_, anyhow::Error>(())
        }
    };
    let run = async {
        tokio::try_join!(
            probe("fetch", 1),
            probe("script", 2),
            probe("commit", 3),
            probe("rollback", 4),
            probe("read", 5),
            probe("editor_commit", 6),
            probe("batch", 7),
            probe("exit_commit", 8)
        )?;
        let clean = oracle_from_env("VOAD_TEST_ORACLE", false).await?;
        let (_guard, cancel) = tokio::sync::watch::channel(false);
        let settings = editor::Settings {
            auto_commit: true,
            ..Default::default()
        };
        let outcome = clean
            .execute_editor(
                &format!("INSERT INTO {table} VALUES (9)"),
                &settings,
                cancel,
                &mut |_| {},
            )
            .await?;
        assert_eq!(outcome.rows_affected, 1);
        assert_eq!(
            observer
                .execute_statement(&format!("SELECT COUNT(*) FROM {table} WHERE n=9"), 1)
                .await?
                .rows[0][0],
            json!(1)
        );
        Ok::<_, anyhow::Error>(())
    };
    let result = timeout(Duration::from_secs(85), run).await;
    // Allow XE to release the disconnected sessions' row locks even when
    // a regression causes the watchdog itself to fire.
    observer
        .execute_statement("ALTER SESSION SET DDL_LOCK_TIMEOUT=5", 1)
        .await?;
    let cleanup = observer
        .execute_statement(&format!("DROP TABLE {table} PURGE"), 1)
        .await;
    result??;
    cleanup?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires disposable Oracle XE 11.2 with VOAD_RELEASE_TEST and SID XE"]
async fn oracle_11g_login_sid_query_error_chunks_and_rollback() -> Result<()> {
    use crate::models::{DirectTargetType, SavedConnection};
    let store = Arc::new(UserStore::from_connection(rusqlite::Connection::open_in_memory()?)?);
    let manager = SessionManager::new(store.clone());
    let hr = store.get_connection("conn-sandbox-hr")?.unwrap();
    let req = ConnectRequest::from(SavedConnection {
        id: hr.id.clone(),
        alias: hr.alias.clone(),
        method: ConnectMethod::Direct,
        target_type: DirectTargetType::Sid,
        user: std::env::var("VOAD_TEST_ORACLE_USER")?,
        password: std::env::var("VOAD_TEST_ORACLE_PASSWORD")?,
        host: std::env::var("VOAD_TEST_ORACLE_HOST")?,
        port: std::env::var("VOAD_TEST_ORACLE_PORT")?.parse()?,
        service_name: String::new(),
        sid: "XE".into(),
        ..Default::default()
    });
    let info = manager.test_connection(req.clone()).await?;
    assert!(info.instance_name.eq_ignore_ascii_case("XE"));
    assert!(manager.list().await.is_empty());
    let session = manager.connect(req).await?;
    assert!(store.get_connection(&hr.id)?.unwrap().is_builtin_sandbox());
    assert_ne!(session.alias, hr.alias);
    let live = manager.get(&session.session_id).await?;
    let db = &live.backend;
    let query = format!("SELECT /* {} */ RPAD('v',650,'v') FROM DUAL", "a".repeat(650));
    let result = db.execute_statement(&query, 1).await?;
    assert_eq!(result.rows[0][0], "v".repeat(650));
    let bad = db.execute_statement("SELECT * FROM", 1).await.unwrap_err();
    assert!(bad.to_string().contains("ORA-00903"), "{bad}");
    let row = db.execute_statement("SELECT DETAILS FROM VOAD_RELEASE_TEST WHERE ID=1 AND SEQ=1", 1).await?;
    assert_eq!(row.rows[0][0], "v".repeat(2000));
    let update = db.execute_statement("UPDATE VOAD_RELEASE_TEST SET NAME='txn11' WHERE ID=1 AND SEQ=1", 1).await?;
    assert_eq!(update.rows_affected, 1);
    db.rollback().await?;
    let check = db.execute_statement("SELECT NAME FROM VOAD_RELEASE_TEST WHERE ID=1 AND SEQ=1", 1).await?;
    assert_eq!(check.rows[0][0], "fixture");
    Ok(())
}

#[tokio::test]
#[ignore = "requires disposable XE with DBMS_APPLICATION_INFO and catalog access"]
async fn oracle_browser_long_ops_and_previous_sql() -> Result<()> {
    use super::session_browser::{self as browser, SessionKey, SnapshotRequest};
    let monitor = oracle_from_env("VOAD_TEST_ORACLE", false).await?;
    let worker = oracle_from_env("VOAD_TEST_ORACLE", false).await?;
    worker.execute_statement("DECLARE r BINARY_INTEGER := DBMS_APPLICATION_INFO.SET_SESSION_LONGOPS_NOHINT;
        n BINARY_INTEGER := 0;
        BEGIN DBMS_APPLICATION_INFO.SET_MODULE('VOAD_PROGRESS_TEST',NULL);
        DBMS_APPLICATION_INFO.SET_SESSION_LONGOPS(r,n,'VOAD progress',0,35,9811,10000,'Batch','Rows');
        END;", 1).await?;
    let sessions = monitor.browser_snapshot(&SnapshotRequest::default()).await?;
    let (cols, rows) = browser::read_table(&sessions["sessions"]).unwrap();
    let key = rows.iter().find(|row| browser::cell(&cols,row,"MODULE").and_then(Value::as_str) == Some("VOAD_PROGRESS_TEST"))
        .and_then(|row| SessionKey::read(&cols,row)).context("progress session")?;
    let detail = monitor.browser_details(key, false, "long_ops").await?;
    let (cols, rows) = browser::read_table(&detail["long_ops"]).unwrap();
    assert!(rows.iter().any(|row| browser::cell(&cols,row,"PCT_COMPLETE") == Some(&json!(98.11))), "{detail}");
    worker.execute_statement("SELECT 35123 FROM DUAL", 1).await?;
    let report = monitor.browser_sql(key, false, None).await?;
    assert!(report.text.contains("35123"), "id={} previous={} text={}",report.sql_id,report.previous,report.text);
    assert!(report.previous);
    Ok(())
}

#[tokio::test]
#[ignore = "requires disposable XE 21c and the Schema Browser grant and source fixture"]
async fn oracle_schema_projections() -> Result<()> {
    let db = oracle_from_env("VOAD_TEST_ORACLE", true).await?;
    let mut failures = vec![];
    let mut count = 0;
    for &kind in ALL_55_OBJECT_TYPES {
        for &(id, _) in oracle_thin::schema::layout(kind).1 {
            if let Some(sql) =
                oracle_thin::schema::projection(kind, id, "VOAD_QA", "VOAD_ABSENT_QA", false)
            {
                count += 1;
                match db.browser_rows(&sql, 500).await {
                    Ok((cols, rows)) if !cols.is_empty() && rows.is_empty() => (),
                    Ok((cols, rows)) => failures.push(format!(
                        "{kind}.{id} {} columns {} rows",
                        cols.len(),
                        rows.len()
                    )),
                    Err(e) => failures.push(format!("{kind}.{id} {e:#}")),
                }
            }
        }
    }
    eprintln!("Tested {count} projections");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    Ok(())
}

#[tokio::test]
#[ignore = "requires disposable XE 21c with the v1.4.36 fixture"]
async fn oracle_schema_identity_and_grants() -> Result<()> {
    let db = oracle_from_env("VOAD_TEST_ORACLE", true).await?;
    let owner = std::env::var("VOAD_TEST_ORACLE_USER")?;
    for (kind, name) in [
        ("ROLE", "VOAD_PARENT"),
        ("PACKAGE", "VOAD_CODE"),
        ("PACKAGE BODY", "VOAD_CODE"),
        ("TRIGGER", "VOAD_CODE"),
        ("TABLE", "voad_case"),
        ("TABLE", "VOAD_CASE"),
        ("VIEW", "VOAD_VIEW"),
        ("SEQUENCE", "VOAD_SEQ"),
        ("SCHEDULER JOB", "VOAD_SCHED"),
        ("TYPE", "VOAD_TYPE"),
        ("TABLESPACE", "USERS"),
        ("PROFILE", "DEFAULT"),
    ] {
        let detail = db
            .get_object_detail(&owner, kind, name)
            .await
            .with_context(|| format!("{kind} {name}"))?;
        let (active, layout) = oracle_thin::schema::layout(kind);
        assert_eq!(detail.name, name);
        assert_eq!(detail.active_tab, active);
        for (idx, &(key, _)) in layout.iter().enumerate() {
            let page = &detail.tabs[idx];
            assert_eq!(page.tab_id, key, "{kind} {name}");
            assert_ne!(page.kind, "error", "{kind} {key} {:?}", page.text);
        }
        let tab = |id: &str| detail.tabs.iter().find(|p| p.tab_id == id).unwrap();
        match kind {
            "ROLE" => {
                assert_eq!(tab("role_grants").rows[0][0], "VOAD_CHILD");
                assert!(
                    tab("granted_to")
                        .rows
                        .iter()
                        .any(|r| r[0] == "VOAD_LIMITED")
                );
                assert_eq!(tab("system_privileges").rows[0][0], "CREATE VIEW");
                assert_eq!(tab("object_grants").rows[0][1], "VOAD_RELEASE_TEST");
            }
            "TRIGGER" | "PACKAGE" | "PACKAGE BODY" => {
                let source = tab("source").text.as_deref().unwrap().to_uppercase();
                assert_eq!(source.contains("TRIGGER"), kind == "TRIGGER");
                assert_eq!(source.contains("PACKAGE BODY"), kind == "PACKAGE BODY");
                if kind == "TRIGGER" {
                    assert_eq!(tab("columns").rows[0][2], "NAME");
                } else {
                    assert_eq!(tab("arguments").rows[0][3], "P");
                }
            }
            "TABLE" => {
                assert_eq!(
                    tab("columns").rows[0][1],
                    if name == "voad_case" {
                        "LOWER_FIELD"
                    } else {
                        "UPPER_FIELD"
                    }
                );
                assert_eq!(tab("data").kind, "lazy_data");
            }
            "VIEW" => assert_eq!(tab("uses").rows[0][1], "VOAD_RELEASE_TEST"),
            "TYPE" => assert_eq!(tab("attributes_methods").rows[0][1], "N"),
            _ => (),
        }
        eprintln!("Verified {kind} {name}");
    }
    let limited = oracle_from_env("VOAD_TEST_LIMITED", true).await?;
    let error = limited
        .get_object_detail(&owner, "ROLE", "VOAD_PARENT")
        .await
        .unwrap_err();
    assert!(format!("{error:#}").contains("ORA-00942"), "{error:#}");
    Ok(())
}

#[tokio::test]
#[ignore = "requires disposable XE with VOAD_RELEASE_TEST and both VOAD_CASE tables"]
async fn oracle_schema_metadata_read() -> Result<()> {
    let db = oracle_from_env("VOAD_TEST_ORACLE", true).await?;
    let owner = std::env::var("VOAD_TEST_ORACLE_USER")?;
    for round in 1..=4 {
        let start = std::time::Instant::now();
        let detail = db
            .get_browser_detail(&owner, "TABLE", "VOAD_RELEASE_TEST")
            .await?;
        eprintln!("Table detail round {round} took {:?}", start.elapsed());
        assert_eq!(detail.active_tab, "columns");
        let page = |id: &str| detail.tabs.iter().find(|t| t.tab_id == id).unwrap();
        assert_eq!(page("columns").rows[0][1], "ID");
        assert_eq!(page("script").kind, "lazy_script");
        assert_eq!(page("data").kind, "lazy_data");
    }
    let matches = db.list_objects(&owner, "TABLE", Some("oad_cas")).await?;
    for name in ["VOAD_CASE", "voad_case"] {
        assert!(matches.iter().any(|o| o.name == name));
    }
    for (input, expected) in [
        ("voad_case", "voad_case"),
        ("VOAD_CASE", "VOAD_CASE"),
        ("Voad_Case", "VOAD_CASE"),
    ] {
        let detail = db.get_browser_detail(&owner, "TABLE", input).await?;
        assert_eq!(detail.name, expected);
    }
    for missing in ["oad_cas", "VOAD_CASE' OR '1'='1"] {
        assert!(
            db.get_browser_detail(&owner, "TABLE", missing)
                .await
                .is_err()
        );
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires XE, generates a read-only catalog from DUAL"]
async fn oracle_schema_detail_beyond_first_page() -> Result<()> {
    use oracle_thin::schema::Selection;
    let db = oracle_from_env("VOAD_TEST_ORACLE", true).await?;
    let catalog =
        "SELECT 'A_' || LEVEL || '_TARGET' AS object_name FROM dual CONNECT BY LEVEL <= 2001
                   UNION ALL SELECT 'TARGET' FROM dual UNION ALL SELECT 'target' FROM dual";
    let (list, limit) = Selection::List(Some("target")).query(catalog);
    let (_, rows) = db.browser_rows(&list, limit).await?;
    assert_eq!(rows.len(), 2000);
    assert!(
        rows.iter()
            .all(|r| r[0].as_str().unwrap().starts_with("A_"))
    );
    let (lookup, limit) = Selection::Detail("target").query(catalog);
    let (_, rows) = db.browser_rows(&lookup, limit).await?;
    assert_eq!(rows.len(), 2);
    for name in ["target", "TARGET"] {
        assert!(rows.iter().any(|r| r[0] == name));
    }
    Ok(())
}

#[tokio::test]
async fn test_and_connect_without_password_storage() -> Result<()> {
    use crate::models::SavedConnection;
    let store = Arc::new(UserStore::from_connection(rusqlite::Connection::open_in_memory()?)?);
    let manager = SessionManager::new(store.clone());
    let req = ConnectRequest::from(SavedConnection {
        id: "no-save".into(),
        user: "HR".into(),
        method: ConnectMethod::Sandbox,
        password: "synthetic-only".into(),
        auto_connect: true,
        ..Default::default()
    });
    assert!(manager.test_connection(req.clone()).await?.is_sandbox);
    assert!(store.get_connection("no-save")?.is_none());
    assert!(manager.connect(req).await?.is_sandbox);
    let stored = store.get_connection("no-save")?.unwrap();
    assert!(!stored.auto_connect && !stored.save_password);
    assert!(stored.password.is_empty() && stored.encrypted_password.is_none());
    assert!(!serde_json::to_string(&store.list_connections()?)?.contains("synthetic-only"));
    Ok(())
}
