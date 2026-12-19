use super::*;
use super::reply::await_cancel;
use anyhow::Context as _;
use crate::db::editor::{Cancel, Emit, Execution, Outcome, Page, Settings};
use oracle_rs::{BindParam, OracleType, QueryResult as ThinResult};

const TRACE_SQL: &str =
    "SELECT n.name, s.value FROM v$mystat s JOIN v$statname n ON n.statistic#=s.statistic#
    WHERE n.name IN ('CPU used by this session','session logical reads','physical reads',
    'db block gets','consistent gets','redo size','sorts (memory)','sorts (disk)',
    'SQL*Net roundtrips to/from client') ORDER BY n.name";

impl OracleThinBackend {
    pub(super) async fn run_editor(
        &self,
        sql: &str,
        settings: &Settings,
        cancel: Cancel,
        emit: Emit<'_>,
    ) -> Result<Outcome> {
        let cleaned = crate::sql_engine::strip_leading_comments(sql);
        if cleaned.trim().is_empty() {
            return Err(anyhow!("Empty SQL statement"));
        }
        let plsql = crate::sql_engine::is_plsql_unit(cleaned);
        if self.read_only && (plsql || Self::is_mutating(cleaned)) {
            return Err(anyhow!(
                "Session is Read-Only: DML/DDL statements are blocked."
            ));
        }
        let start = Instant::now();
        let upper = cleaned.to_ascii_uppercase();
        if let Some(schema) = settings.worker_schema.as_deref() {
            anyhow::ensure!(
                crate::db::editor::independent_read(sql),
                "Only read queries can run in a separate Editor session"
            );
            let setup = async {
                let conn = Connection::connect_with_config(
                    self.params.build_config()?.with_statement_cache_size(0),
                )
                .await?;
                let identifier = format!("\"{}\"", schema.replace('"', "\"\""));
                conn.execute(
                    &format!("ALTER SESSION SET CURRENT_SCHEMA = {identifier}"),
                    &[],
                )
                .await?;
                conn.execute("SET TRANSACTION READ ONLY", &[]).await?;
                Ok::<_, anyhow::Error>(conn)
            };
            let conn = tokio::select! {
                result=setup=>result?,
                _=await_cancel(cancel.clone())=>return Ok(Outcome::cancelled()),
            };
            let work = self.editor_roundtrip(&conn, sql, &upper, plsql, settings, cancel.clone(), emit, start);
            return reply::after_stop(&conn, cancel, work).await;
        }
        let mut conn = tokio::select! {
            lock = self.conn.lock() => lock,
            _ = await_cancel(cancel.clone()) => return Ok(Outcome::cancelled()),
        };
        if *cancel.borrow() {
            return Ok(Outcome::cancelled());
        }
        if conn.is_closed() {
            tokio::select! {
                result = self.reconnect_locked(&mut conn) => result?,
                _ = await_cancel(cancel.clone()) => return Ok(Outcome::cancelled()),
            }
        }
        // Include the post-break ping and retain exclusive access until an
        // unanswered call has released its socket and recorded its outcome.
        let work = self.editor_roundtrip(&conn, sql, &upper, plsql, settings, cancel.clone(), emit, start);
        let result = reply::after_stop(&conn, cancel, work).await;
        match result {
            Ok(outcome) if !outcome.cancelled && matches!(upper.split_whitespace().next(), Some("SELECT" | "WITH")) =>
                self.record_result(&conn, &upper, Ok(outcome)),
            Ok(outcome) => Ok(outcome),
            Err(error) => self.record_result(&conn, &upper, Err(error)),
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn editor_roundtrip(
        &self,
        conn: &Connection,
        sql: &str,
        upper: &str,
        plsql: bool,
        settings: &Settings,
        cancel: Cancel,
        emit: Emit<'_>,
        start: Instant,
    ) -> Result<Outcome> {
        let sql = sql
            .trim()
            .strip_suffix("\n/")
            .unwrap_or(sql.trim())
            .trim_end();
        let (result, interrupted) = conn
            .interruptible_with_status(cancel.clone(), async {
                let before = if settings.auto_trace {
                    Some(read_stats(conn).await?)
                } else {
                    None
                };
                if settings.dbms_output {
                    conn.execute("BEGIN DBMS_OUTPUT.ENABLE(NULL); END;", &[])
                        .await?;
                }
                if *cancel.borrow() {
                    return Ok(Outcome::cancelled());
                }
                let mut outcome = if upper.starts_with("SELECT") || upper.starts_with("WITH") {
                    read_pages(
                        conn,
                        sql.trim_end_matches(';'),
                        &settings.bindings,
                        Some(&cancel),
                        emit,
                        start,
                        usize::MAX,
                    )
                    .await?
                } else {
                    let sql = if plsql {
                        sql
                    } else {
                        sql.trim_end_matches(';')
                    };
                    let response = reply::transaction(conn, upper, conn.execute(sql, &settings.bindings))
                        .await.context(Execution("Execute statement"))?;
                    let committed = settings.auto_commit
                        && !*cancel.borrow()
                        && matches!(
                            upper.split_whitespace().next(),
                            Some("INSERT" | "UPDATE" | "DELETE" | "MERGE")
                        );
                    // Track the successful DML even if its automatic commit fails.
                    self.record_result(conn, upper, Ok(()))?;
                    if committed {
                        reply::transaction(conn, "COMMIT", conn.commit()).await?;
                        self.record_result(conn, "COMMIT", Ok(()))?;
                    }
                    Outcome {
                        rows_affected: response.rows_affected,
                        message: format!(
                            "{} completed · {} row(s) affected",
                            upper.split_whitespace().next().unwrap_or("SQL"),
                            response.rows_affected
                        ),
                        ..Outcome::default()
                    }
                };
                if !outcome.cancelled && !*cancel.borrow() {
                    if settings.dbms_output {
                        outcome.dbms_output = read_output(conn, &cancel).await?;
                    }
                    if let Some(before) = before {
                        outcome.trace = read_stats(conn)
                            .await?
                            .into_iter()
                            .map(|(name, value)| AutoTraceStat {
                                value: value - before.get(&name).copied().unwrap_or_default(),
                                name,
                            })
                            .collect();
                    }
                }
                outcome.elapsed_ms = elapsed(start);
                Ok(outcome)
            })
            .await;
        // An in-band break can arrive *after* a row lock is released and the
        // DML has already succeeded. Consume any delayed ORA-01013 on a read
        // while still holding this session, never on the next user statement.
        if interrupted && result.is_ok() {
            match conn.ping().await {
                Ok(()) | Err(oracle_rs::Error::OracleError { code: 1013, .. }) => {}
                Err(error) => return Err(error).context(
                    "Statement returned before Stop. Session check failed. Verify the transaction before retrying"
                ),
            }
        }
        match result {
            Err(error) if *cancel.borrow() && is_cancel_error(&error) => Ok(Outcome {
                elapsed_ms: elapsed(start),
                ..Outcome::cancelled()
            }),
            result => result,
        }
    }
}

fn is_cancel_error(error: &anyhow::Error) -> bool {
    matches!(
        error.downcast_ref::<oracle_rs::Error>(),
        Some(oracle_rs::Error::OracleError { code: 1013, .. })
    )
}

fn elapsed(start: Instant) -> u64 {
    start.elapsed().as_millis() as u64
}

/// A single forward-only cursor keeps page boundaries independent of changes
/// to the underlying view. Browser reads have a cap, Editor reads can stop.
pub(super) async fn read_pages(
    conn: &Connection,
    sql: &str,
    bindings: &[Value],
    cancel: Option<&Cancel>,
    emit: Emit<'_>,
    start: Instant,
    limit: usize,
) -> Result<Outcome> {
    // Bound Schema Browser metadata is delivered as one grid. Keep Editor's
    // immediate first row and the legacy LONG fetch path unchanged.
    let prefetch = if cancel.is_none() && !bindings.is_empty() && !sql.contains("search_condition AS") {
        limit.clamp(1, 32) as u32
    } else {
        1
    };
    let response = conn.query_prefetched(sql, bindings, prefetch).await;
    // Keep the Oracle code in the top-level message of monitor errors.
    let mut response = if cancel.is_some() {
        response.context(Execution("Execute query"))?
    } else {
        response?
    };
    let cursor = response.cursor_id;
    let result = async {
        let first_ms = elapsed(start);
        let cols = response.columns.clone();
        let mut columns = cols
            .iter()
            .map(|c| ColumnMeta {
                name: c.name.clone(),
                data_type: format!("{:?}", c.oracle_type),
                nullable: c.nullable,
            })
            .collect::<Vec<_>>();
        let mut total = 0;
        loop {
            let mut rows = display_rows(conn, &response).await.context("Read result values")?;
            rows.truncate(limit - total);
            total += rows.len();
            let more = response.has_more_rows && total < limit;
            emit(Page {
                columns: std::mem::take(&mut columns),
                rows,
                first_ms,
                more,
            });
            if !more {
                break;
            }
            if cancel.is_some_and(|c| *c.borrow()) {
                return Ok(Outcome {
                    rows_affected: total as u64,
                    ..Outcome::cancelled()
                });
            }
            if cursor == 0 {
                return Err(anyhow!(
                    "Oracle did not return a cursor for the remaining rows"
                ));
            }
            response = conn
                .fetch_after(cursor, &cols, (limit - total).min(64) as u32, response.rows.last())
                .await.context("Fetch next page")?;
            if response.rows.is_empty() && response.has_more_rows {
                return Err(anyhow!("Oracle returned an empty page for an open cursor"));
            }
        }
        Ok(Outcome {
            rows_affected: total as u64,
            message: format!("{total} row(s) fetched"),
            ..Outcome::default()
        })
    }
    .await;
    conn.discard_query_cursor(cursor).await;
    result
}

async fn display_rows(conn: &Connection, response: &ThinResult) -> Result<crate::db::editor::Rows> {
    let mut rows = Vec::with_capacity(response.rows.len());
    for row in &response.rows {
        let mut values = Vec::with_capacity(response.columns.len());
        for (col, value) in response.columns.iter().zip(row.values()) {
            let cell = match value {
                Value::Lob(lob) if col.oracle_type == OracleType::Clob => {
                    let text = match lob.as_locator() {
                        Some(locator) => Some(conn.read_clob(locator).await?),
                        None => lob.as_string()?,
                    };
                    text.map_or(serde_json::Value::Null, serde_json::Value::String)
                }
                Value::RowId(rowid) => serde_json::json!(rowid.to_string()),
                Value::Lob(lob) => {
                    serde_json::json!(format!("<LOB {} bytes>", lob.size().unwrap_or_default()))
                }
                _ if col.oracle_type == OracleType::Number => value
                    .as_str()
                    .and_then(|v| v.parse::<serde_json::Number>().ok())
                    .map_or_else(|| oracle_value_to_json(value), serde_json::Value::Number),
                _ => oracle_value_to_json(value),
            };
            values.push(cell);
        }
        rows.push(values);
    }
    Ok(rows)
}

async fn read_stats(conn: &Connection) -> Result<std::collections::BTreeMap<String, i64>> {
    let result = conn.query(TRACE_SQL, &[]).await?;
    Ok(result
        .rows
        .iter()
        .filter_map(|row| {
            let value = row.get_i64(1).or_else(|| row.get_string(1)?.parse().ok())?;
            Some((row.get_string(0)?.into(), value))
        })
        .collect())
}

async fn read_output(conn: &Connection, cancel: &Cancel) -> Result<Vec<String>> {
    let mut lines = Vec::new();
    let params = [BindParam::output(OracleType::Varchar, 32767)];
    while !*cancel.borrow() {
        let result = conn.execute_plsql(
            "DECLARE line VARCHAR2(32767); status INTEGER; BEGIN DBMS_OUTPUT.GET_LINE(line, status);              IF status = 0 THEN :out_line := NVL(line, CHR(0)); ELSE :out_line := NULL; END IF; END;",
            &params,
        ).await?;
        let Some(line) = result.get_string(0) else {
            break;
        };
        lines.push(if line == "\0" {
            String::new()
        } else {
            line.into()
        });
    }
    Ok(lines)
}

impl OracleThinBackend {
    pub(super) async fn lookup_editor_catalog(
        &self,
        owner: &str,
        prefix: &str,
        scope: &crate::db::editor::Scope,
    ) -> Result<Vec<crate::db::editor::Suggestion>> {
        use crate::db::editor::{Scope, Suggestion, SuggestionKind};
        let literal = |s: &str| crate::db::sql_literal(&serde_json::json!(s));
        let owner = literal(owner);
        let objects = "SELECT object_name AS name, object_type AS kind, owner AS detail FROM all_objects WHERE ";
        let objects_in = |schema: &str| {
            format!(
                "{objects} owner={schema} AND object_type IN ('TABLE','VIEW','MATERIALIZED VIEW','SYNONYM','SEQUENCE','PACKAGE','PROCEDURE','FUNCTION','TYPE')"
            )
        };
        let schemas = "SELECT username AS name, 'USER' AS kind, 'Schema' AS detail FROM all_users";
        let columns = |schema: &str, table: &str| {
            format!(
                "SELECT column_name AS name, 'COLUMN' AS kind, data_type AS detail FROM all_tab_columns WHERE owner={schema} AND table_name={table}"
            )
        };
        let members = |schema: &str, package: &str| {
            format!(
                "SELECT procedure_name AS name, 'PROCEDURE' AS kind, object_name AS detail FROM all_procedures WHERE owner={schema} AND object_name={package} AND procedure_name IS NOT NULL"
            )
        };
        let from = match scope {
            Scope::Local { .. } | Scope::Projected { .. } => return Ok(Vec::new()),
            Scope::Any => format!("{} UNION ALL {schemas}", objects_in(&owner)),
            Scope::Objects => format!(
                "{} AND object_type IN ('TABLE','VIEW','MATERIALIZED VIEW','SYNONYM') UNION ALL {schemas}",
                objects_in(&owner)
            ),
            Scope::Columns { owner, table } => columns(&literal(owner), &literal(table)),
            Scope::Qualified { name, owner: None } => {
                let name = literal(name);
                format!(
                    "{} UNION ALL {} UNION ALL {}",
                    objects_in(&name),
                    columns(&owner, &name),
                    members(&owner, &name)
                )
            }
            Scope::Qualified {
                name,
                owner: Some(schema),
            } => {
                let (schema, name) = (literal(schema), literal(name));
                format!(
                    "{} UNION ALL {}",
                    columns(&schema, &name),
                    members(&schema, &name)
                )
            }
        };
        let needle = literal(&prefix.to_ascii_uppercase());
        let sql = format!(
            "SELECT * FROM (SELECT DISTINCT name, kind, detail FROM ({from}) WHERE INSTR(UPPER(name),{needle})=1 OR {needle} IS NULL ORDER BY name,kind,detail) WHERE ROWNUM <= 500"
        );
        let mut catalog = self.editor_catalog.lock().await;
        if catalog.as_ref().is_none_or(Connection::is_closed) {
            *catalog = Some(
                Connection::connect_with_config(
                    self.params.build_config()?.with_statement_cache_size(0),
                )
                .await?,
            );
        }
        let conn = catalog.as_ref().unwrap();
        let mut page = conn.query_prefetched(&sql, &[], 40).await?;
        let cursor = page.cursor_id;
        let cols = page.columns.clone();
        let mut result = Vec::new();
        loop {
            result.extend(page.rows.iter().filter_map(|row| {
                Some(Suggestion {
                    name: row.get_string(0)?.into(),
                    kind: SuggestionKind::from_catalog(row.get_string(1)?),
                    detail: row.get_string(2).unwrap_or_default().into(),
                })
            }));
            if !page.has_more_rows || cursor == 0 {
                break;
            }
            page = conn
                .fetch_after(cursor, &cols, 40, page.rows.last())
                .await?;
            if page.rows.is_empty() {
                break;
            }
        }
        conn.discard_query_cursor(cursor).await;
        Ok(result)
    }
}
