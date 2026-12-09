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
        "preset:toad",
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
    )
    .await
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
    for kind in ALL_55_OBJECT_TYPES {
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
    assert!(info.tabs.iter().any(|tab| {
        tab.tab_id == "script"
            && tab
                .text
                .as_deref()
                .is_some_and(|sql| sql.contains("CREATE TABLE"))
    }));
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
        .get_sessions(Some("preset:toad"))
        .await
        .context("list Toad/Voad sessions")?;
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
            preset: Preset::Toad,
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
        monitor
            .browser_action(
                wait_key,
                false,
                SessionAction::CancelSql,
                Some(&inspect.sql_id),
            )
            .await
            .context("cancel the exact waiting SQL")?;
        Ok::<_, anyhow::Error>(())
    })
    .await;
    let outcome = match flow {
        Ok(Ok(())) => Some(tokio::time::timeout(Duration::from_secs(12), waiting).await),
        _ => None,
    };
    blocker.rollback().await?;
    flow.context("waiting for the Oracle blocker/SQL flow")??;
    let (_waiter, waiter_outcome) = outcome
        .unwrap()
        .context("Oracle did not cancel the SQL while it was blocked")??;
    // oracle-rs 0.1.7 on XE can return zero affected rows for a cancelled DML.
    if let Ok(result) = waiter_outcome {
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
    eprintln!("Oracle cancelled the blocked SQL while the row lock was held");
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
    monitor
        .browser_action(
            block_key,
            false,
            SessionAction::Disconnect { immediate: false },
            None,
        )
        .await?;
    monitor
        .browser_action(wait_key, false, SessionAction::Kill, None)
        .await?;
    Ok(())
}
