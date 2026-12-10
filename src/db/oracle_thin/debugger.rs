use super::OracleThinBackend;
use crate::db::debugger::{Breakpoint, Command, Event, Pause, Session, Step, executable_block};
use anyhow::{Context, Result, anyhow, ensure};
use oracle_rs::{BindParam, Connection, OracleType, Value};
use std::{collections::BTreeMap, time::Duration};

async fn execute_text(conn: &Connection, sql: &str, args: Vec<Value>) -> Result<Option<String>> {
    let mut binds = args.into_iter().map(BindParam::input).collect::<Vec<_>>();
    binds.push(BindParam::output(OracleType::Varchar, 4096));
    let result = conn
        .execute_plsql(sql, &binds)
        .await
        .context("Read PL/SQL debugger response")?;
    Ok(result.get_string(0).map(str::to_owned))
}

async fn pause(conn: &Connection, step: Option<Step>) -> Result<Pause> {
    let flags = "DBMS_DEBUG.INFO_GETSTACKDEPTH + DBMS_DEBUG.INFO_GETLINEINFO + DBMS_DEBUG.INFO_GETBREAKPOINT";
    let call = match step {
        None => format!("DBMS_DEBUG.SYNCHRONIZE(info, {flags})"),
        Some(step) => {
            let breaks = match step {
                Step::Continue => "0",
                Step::Into => "DBMS_DEBUG.BREAK_ANY_CALL + DBMS_DEBUG.BREAK_NEXT_LINE",
                Step::Over => "DBMS_DEBUG.BREAK_NEXT_LINE",
                Step::Out => "DBMS_DEBUG.BREAK_ANY_RETURN",
                Step::Abort => "DBMS_DEBUG.ABORT_EXECUTION",
            };
            format!("DBMS_DEBUG.CONTINUE(info, {breaks}, {flags})")
        }
    };
    let request = format!(
        "DECLARE info DBMS_DEBUG.RUNTIME_INFO; rc INTEGER; BEGIN
           rc := {call};
           IF rc <> 0 THEN RAISE_APPLICATION_ERROR(-20002,'DBMS_DEBUG runtime status ' || rc); END IF;
           SELECT JSON_OBJECT('line' VALUE info.line#, 'owner' VALUE info.program.owner,
                 'unit' VALUE info.program.name, 'frame' VALUE info.stackdepth,
                 'reason' VALUE info.reason, 'terminated' VALUE info.terminated)
                 INTO :report FROM DUAL;
         END;"
    );
    let output = execute_text(conn, &request, vec![])
        .await
        .with_context(|| format!("Synchronize debugger after {step:?}"))?
        .context("Oracle returned no debugger state")?;
    Ok(serde_json::from_str(&output)?)
}

async fn breakpoint(conn: &Connection, point: &Breakpoint) -> Result<u32> {
    ensure!(
        point.line > 0 && (1..=3).contains(&point.namespace),
        "Select a program unit and a positive line number"
    );
    let sql = "DECLARE program DBMS_DEBUG.PROGRAM_INFO; bp INTEGER; rc INTEGER; BEGIN
         program.owner := :owner; program.name := :unit; program.namespace := :ns;
         rc := DBMS_DEBUG.SET_BREAKPOINT(program, :line_number, bp);
         IF rc <> 0 THEN RAISE_APPLICATION_ERROR(-20002,'DBMS_DEBUG breakpoint status ' || rc); END IF;
         :result := TO_CHAR(bp); END;";
    let args = [
        BindParam::input(Value::String(point.owner.clone())),
        BindParam::input(Value::String(point.unit.clone())),
        BindParam::input(Value::Integer(point.namespace.into())),
        BindParam::input(Value::Integer(point.line.into())),
        BindParam::output(OracleType::Varchar, 16),
    ];
    let result = conn.execute_plsql(sql, &args).await?;
    result
        .get_string(0)
        .and_then(|value| value.parse().ok())
        .context("Oracle returned no breakpoint identifier")
}

async fn inspect(conn: &Connection, command: Command) -> Result<String> {
    let report = match command {
        Command::Watch { name, frame } => {
            ensure!(!name.trim().is_empty(), "Enter the variable name");
            execute_text(conn,
                "DECLARE value VARCHAR2(32767); rc INTEGER; BEGIN
                   rc := DBMS_DEBUG.GET_VALUE(:variable_name, :frame, value);
                   IF rc NOT IN (0, 32) THEN RAISE_APPLICATION_ERROR(-20002,'DBMS_DEBUG watch status ' || rc); END IF;
                   :result := CASE WHEN rc = 32 THEN 'NULL' ELSE value END; END;",
                vec![Value::String(name.clone()), Value::Integer(frame.into())]
            ).await?.map(|value| format!("{name} = {value}"))
        }
        Command::Assign { statement, frame } => {
            ensure!(!statement.trim().is_empty(), "Enter a PL/SQL variable assignment");
            execute_text(conn, "DECLARE rc INTEGER; BEGIN
                rc := DBMS_DEBUG.SET_VALUE(:frame, :assignment);
                IF rc <> 0 THEN RAISE_APPLICATION_ERROR(-20002,'DBMS_DEBUG assignment status ' || rc); END IF;
                :result := 'Value modified.'; END;",
                vec![Value::Integer(frame.into()), Value::String(statement)]).await?
        }
        Command::Backtrace => execute_text(conn,
            "DECLARE trace VARCHAR2(32767); BEGIN DBMS_DEBUG.PRINT_BACKTRACE(trace); :result := trace; END;",
            vec![]).await?,
        _ => None,
    };
    Ok(report.unwrap_or_else(|| "Oracle returned no value.".into()))
}

async fn clear_breakpoint(conn: &Connection, id: u32) -> Result<()> {
    conn.execute_plsql(
        "DECLARE rc INTEGER; BEGIN rc := DBMS_DEBUG.DELETE_BREAKPOINT(:breakpoint_id);
          IF rc <> 0 THEN RAISE_APPLICATION_ERROR(-20002,'DBMS_DEBUG breakpoint status ' || rc); END IF; END;",
        &[BindParam::input(Value::Integer(id.into()))],
    ).await?;
    Ok(())
}

impl OracleThinBackend {
    pub(super) async fn debug_block(
        &self,
        source: &str,
        schema: &str,
        points: Vec<Breakpoint>,
        mut session: Session,
    ) -> Result<()> {
        ensure!(
            !self.read_only,
            "The PL/SQL debugger requires a writable connection"
        );
        let source = executable_block(source)?.to_owned();
        let bind_count = crate::sql_engine::bind_names(&source)
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len();
        ensure!(
            bind_count == session.bindings.len(),
            "Set values for all debugger bind parameters"
        );
        let bindings = std::mem::take(&mut session.bindings)
            .into_iter()
            .map(BindParam::input)
            .collect::<Vec<_>>();
        let config = self.params.build_config()?.with_statement_cache_size(0);
        let target = Connection::connect_with_config(config.clone())
            .await
            .context("Open debugger target connection")?;
        let controller = Connection::connect_with_config(config)
            .await
            .context("Open debugger control connection")?;
        if schema != self.user {
            let statement = format!(
                "ALTER SESSION SET CURRENT_SCHEMA = {}",
                crate::db::sql_identifier(schema)
            );
            target
                .execute_plsql(
                    "BEGIN EXECUTE IMMEDIATE :statement; END;",
                    &[BindParam::input(Value::String(statement))],
                )
                .await
                .context("Set the debugger target schema")?;
        }
        let debug_id = execute_text(
            &target,
            "DECLARE wait_time INTEGER; BEGIN
            EXECUTE IMMEDIATE 'ALTER SESSION SET PLSQL_DEBUG = TRUE';
            :debug_id := DBMS_DEBUG.INITIALIZE;
            wait_time := DBMS_DEBUG.SET_TIMEOUT(300);
            DBMS_DEBUG.SET_TIMEOUT_BEHAVIOUR(DBMS_DEBUG.ABORT_ON_TIMEOUT);
            DBMS_DEBUG.DEBUG_ON; END;",
            vec![],
        )
        .await
        .context("Initialize Oracle debugger target")?
        .context("Oracle returned no debug session ID")?;
        controller
            .execute_plsql(
                "DECLARE wait_time INTEGER; BEGIN
            DBMS_DEBUG.ATTACH_SESSION(:debug_id); wait_time := DBMS_DEBUG.SET_TIMEOUT(20); END;",
                &[BindParam::input(Value::String(debug_id))],
            )
            .await
            .context("Attach Oracle debugger controller")?;

        let mut target_job = tokio::spawn(async move {
            let result = target
                .execute_plsql(&source, &bindings)
                .await
                .context("Execute PL/SQL in the debugger target");
            let _ = target.rollback().await;
            let _ = target.close().await;
            result.map(|_| ())
        });
        let result = async {
            let mut state = tokio::select! {
                result = &mut target_job => return result?,
                result = pause(&controller, None) => result?,
            };
            let mut active = BTreeMap::<Breakpoint, u32>::new();
            if state.terminated != Some(1) {
                for point in points {
                    match breakpoint(&controller, &point).await {
                        Ok(id) => {
                            active.insert(point, id);
                        }
                        Err(error) => {
                            let _ = session
                                .events
                                .send(Event::Detail(format!("ERROR: {error:#}")));
                        }
                    }
                }
            }
            loop {
                if state.terminated == Some(1) {
                    return tokio::time::timeout(Duration::from_secs(20), &mut target_job)
                        .await??;
                }
                if session.events.send(Event::Paused(state.clone())).is_err() {
                    return Err(anyhow!("Debugger window closed"));
                }
                let next = tokio::select! {
                    result = &mut target_job => return result?,
                    _ = &mut session.stop => None,
                    command = session.commands.recv() => command,
                };
                let command = next.unwrap_or(Command::Step(Step::Abort));
                match command {
                    Command::Step(step) => {
                        state = tokio::select! {
                            result = &mut target_job => return result?,
                            result = pause(&controller, Some(step)) => result?,
                        };
                        if matches!(step, Step::Abort) {
                            return Err(anyhow!("Debug run stopped"));
                        }
                    }
                    Command::RunTo(point) => {
                        let temporary = if active.contains_key(&point) {
                            Ok(None)
                        } else {
                            breakpoint(&controller, &point).await.map(Some)
                        };
                        match temporary {
                            Ok(temporary) => {
                                let next = tokio::select! {
                                    result = &mut target_job => return result?,
                                    result = pause(&controller, Some(Step::Continue)) => result?,
                                };
                                if let Some(id) = temporary
                                    && next.terminated != Some(1)
                                {
                                    let _ = clear_breakpoint(&controller, id).await;
                                }
                                state = next;
                            }
                            Err(error) => {
                                let _ = session
                                    .events
                                    .send(Event::Detail(format!("ERROR: {error:#}")));
                            }
                        }
                    }
                    Command::Breakpoint(point) | Command::ToggleBreakpoint(point) => {
                        let result = if let Some(&id) = active.get(&point) {
                            clear_breakpoint(&controller, id).await.map(|()| {
                                active.remove(&point);
                                false
                            })
                        } else {
                            breakpoint(&controller, &point).await.map(|id| {
                                active.insert(point.clone(), id);
                                true
                            })
                        };
                        let event = match result {
                            Ok(enabled) => Event::BreakpointChanged(point, enabled),
                            Err(error) => Event::Detail(format!("ERROR: {error:#}")),
                        };
                        let _ = session.events.send(event);
                    }
                    Command::RemoveBreakpoint(id) => {
                        match clear_breakpoint(&controller, id).await {
                            Ok(()) => {
                                if let Some(point) = active.iter().find_map(|(point, &active)| {
                                    (active == id).then(|| point.clone())
                                }) {
                                    active.remove(&point);
                                    let _ =
                                        session.events.send(Event::BreakpointChanged(point, false));
                                }
                            }
                            Err(error) => {
                                let _ = session
                                    .events
                                    .send(Event::Detail(format!("ERROR: {error:#}")));
                            }
                        }
                    }
                    other => {
                        let response = inspect(&controller, other)
                            .await
                            .unwrap_or_else(|error| format!("ERROR: {error:#}"));
                        let _ = session.events.send(Event::Detail(response));
                    }
                }
            }
        }
        .await;
        if !target_job.is_finished() {
            let _ = tokio::time::timeout(
                Duration::from_secs(3),
                pause(&controller, Some(Step::Abort)),
            )
            .await;
            target_job.abort();
        }
        let _ = controller.close().await;
        result
    }
}
