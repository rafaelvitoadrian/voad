//! The editor and script runner stream SQLite reads off the async executor.
use super::{OracleSandbox, sqlite_val_to_json};
use crate::db::editor::{Cancel, Emit, Outcome, Page};
use crate::models::ColumnMeta;
use anyhow::{Result, anyhow};
use rusqlite::{Connection, OpenFlags};
use std::sync::TryLockError;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

const PAGE_ROWS: usize = 500;

// A progress hook is connection-wide. Clear it before releasing the connection,
// including on a prepare error, a closed receiver, or an interrupted sqlite3_step.
struct Progress<'a>(&'a Connection);

impl Drop for Progress<'_> {
    fn drop(&mut self) {
        self.0.progress_handler(0, None::<fn() -> bool>);
    }
}

impl OracleSandbox {
    pub(super) async fn stream_read(
        &self,
        sql: &str,
        threaded: bool,
        cancel: Cancel,
        emit: Emit<'_>,
    ) -> Result<Outcome> {
        let db = self.conn.clone();
        let path = self.database_path.clone().filter(|_| threaded);
        let sql = sql.to_owned();
        let (tx, mut rx) = mpsc::channel(2);
        let stop = cancel.clone();
        let worker = tokio::task::spawn_blocking(move || {
            let translated = Self::translate_oracle_sql(&sql);
            if let Some(path) = path {
                let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
                return read_pages(&conn, &translated, stop, tx);
            }
            // Never interrupt a different statement that currently owns this handle.
            loop {
                if *stop.borrow() || tx.is_closed() {
                    return Ok(Outcome::cancelled());
                }
                match db.try_lock() {
                    Ok(conn) => return read_pages(&conn, &translated, stop, tx),
                    Err(TryLockError::Poisoned(_)) => {
                        return Err(anyhow!("Sandbox connection unavailable"));
                    }
                    Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(5)),
                }
            }
        });
        while let Some(page) = rx.recv().await {
            if !*cancel.borrow() {
                emit(page);
            }
        }
        let result = worker.await?;
        if *cancel.borrow() {
            return Ok(Outcome::cancelled());
        }
        result.map_err(|e| anyhow!("ORA-00900 / Sandbox SQL Error: {e}"))
    }
}

fn read_pages(
    conn: &Connection,
    sql: &str,
    stop: Cancel,
    tx: mpsc::Sender<Page>,
) -> Result<Outcome> {
    if *stop.borrow() || tx.is_closed() {
        return Ok(Outcome::cancelled());
    }
    let started = Instant::now();
    let watch = stop.clone();
    let receiver = tx.clone();
    conn.progress_handler(2048, Some(move || *watch.borrow() || receiver.is_closed()));
    let _progress = Progress(conn);
    let mut statement = conn.prepare(sql)?;
    anyhow::ensure!(statement.readonly(), "Expected a read-only query");
    let width = statement.column_count();
    let mut columns: Vec<_> = statement
        .column_names()
        .into_iter()
        .map(|name| ColumnMeta {
            name: name.to_owned(),
            data_type: "ORACLE_VALUE".into(),
            nullable: true,
        })
        .collect();
    let mut cursor = statement.query([])?;
    let mut count = 0;
    let mut rows = Vec::with_capacity(PAGE_ROWS);
    let mut first_ms = None;
    loop {
        let next = cursor.next()?;
        if rows.len() == PAGE_ROWS || next.is_none() {
            if *stop.borrow() || tx.is_closed() {
                return Ok(Outcome::cancelled());
            }
            let page = Page {
                columns: std::mem::take(&mut columns),
                rows: std::mem::replace(&mut rows, Vec::with_capacity(PAGE_ROWS)),
                first_ms: *first_ms.get_or_insert_with(|| started.elapsed().as_millis() as u64),
                more: next.is_some(),
            };
            if tx.blocking_send(page).is_err() {
                return Ok(Outcome::cancelled());
            }
        }
        let Some(row) = next else { break };
        let mut values = Vec::with_capacity(width);
        for i in 0..width {
            values.push(sqlite_val_to_json(row.get_ref(i)?));
        }
        rows.push(values);
        count += 1;
    }
    let elapsed_ms = started.elapsed().as_millis() as u64;
    Ok(Outcome {
        rows_affected: count as u64,
        elapsed_ms,
        message: format!("{count} row(s) fetched in {elapsed_ms} ms"),
        trace: OracleSandbox::select_trace(count),
        ..Outcome::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{OracleBackend, editor::Settings};
    use std::sync::Arc;
    use tokio::sync::watch;
    use tokio::time::timeout;

    #[tokio::test]
    async fn sandbox_streams_full_pages_empty_headers_and_cancels_fetch() -> Result<()> {
        let db = OracleSandbox::open("HR", false)?;
        let settings = Settings::default();
        let (tx, rx) = watch::channel(false);
        let query = "WITH RECURSIVE nums(n) AS (SELECT 1 UNION ALL SELECT n+1 FROM nums WHERE n < 1000) SELECT n FROM nums";
        let mut pages = vec![];
        let result = db
            .execute_editor(query, &settings, rx.clone(), &mut |p| {
                pages.push((p.columns.len(), p.rows.len(), p.more))
            })
            .await?;
        assert_eq!(pages, [(1, 500, true), (0, 500, false)]);
        assert_eq!(result.rows_affected, 1000);
        let mut empty = false;
        db.execute_editor(
            "SELECT 1 AS empty_col FROM dual WHERE 1=0",
            &settings,
            rx.clone(),
            &mut |p| {
                empty = p.columns[0].name == "empty_col" && p.rows.is_empty() && !p.more;
            },
        )
        .await?;
        assert!(empty);
        let mut batches = 0;
        let stopped = db
            .execute_editor(query, &settings, rx, &mut |_| {
                batches += 1;
                tx.send_replace(true);
            })
            .await?;
        assert!(stopped.cancelled);
        assert_eq!(batches, 1);
        Ok(())
    }

    #[tokio::test]
    async fn sandbox_stop_during_aggregate_and_queue_preserves_transaction() -> Result<()> {
        let db = Arc::new(OracleSandbox::open("HR", false)?);
        db.execute_statement("CREATE TABLE marker (id INTEGER)", 0)
            .await?;
        db.conn
            .lock()
            .unwrap()
            .execute_batch("BEGIN; INSERT INTO marker VALUES(7)")?;
        let (tx, rx) = watch::channel(false);
        let owner = db.clone();
        let job = tokio::spawn(async move {
            owner.execute_editor(
                "WITH RECURSIVE nums(n) AS (SELECT 1 UNION ALL SELECT n+1 FROM nums WHERE n<50000000) SELECT SUM(n) FROM nums",
                &Settings::default(),rx,&mut |_|panic!("cancelled aggregate produced a page")).await
        });
        timeout(Duration::from_secs(4), async {
            while db.conn.try_lock().is_ok() {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await?;
        let (second, cancel) = watch::channel(false);
        let waiting = db.clone();
        let queued = tokio::spawn(async move {
            waiting
                .execute_editor(
                    "select 9 from dual",
                    &Settings::default(),
                    cancel,
                    &mut |_| panic!("queued request ran"),
                )
                .await
        });
        tokio::time::sleep(Duration::from_millis(30)).await;
        second.send_replace(true);
        assert!(timeout(Duration::from_secs(2), queued).await???.cancelled);
        assert!(!job.is_finished());
        tx.send_replace(true);
        assert!(timeout(Duration::from_secs(2), job).await???.cancelled);
        assert_eq!(
            db.execute_statement("select id from marker", 1).await?.rows[0][0],
            7
        );
        db.conn.lock().unwrap().execute_batch("ROLLBACK")?;
        assert!(
            db.execute_statement("select id from marker", 1)
                .await?
                .rows
                .is_empty()
        );
        Ok(())
    }

    #[tokio::test]
    async fn sandbox_error_and_cancel_do_not_affect_the_next_reader() -> Result<()> {
        let db = OracleSandbox::open("HR", true)?;
        let (tx, rx) = watch::channel(false);
        let settings = Settings::default();
        assert!(
            db.execute_editor("select * from", &settings, rx.clone(), &mut |_| {})
                .await
                .is_err()
        );
        assert!(
            db.execute_editor(
                "WITH src AS (SELECT 1) DELETE FROM employees",
                &settings,
                rx.clone(),
                &mut |_| {}
            )
            .await
            .is_err()
        );
        tx.send_replace(true);
        assert!(
            db.execute_editor("select 1", &settings, rx, &mut |_| panic!())
                .await?
                .cancelled
        );
        assert_eq!(
            db.execute_statement("select count(*) from employees", 1)
                .await?
                .rows[0][0],
            17
        );
        let (_, rx) = watch::channel(false);
        assert_eq!(
            db.execute_editor("select * from v$session", &settings, rx, &mut |_| {})
                .await?
                .rows_affected,
            6
        );
        Ok(())
    }
}
