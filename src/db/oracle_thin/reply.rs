//! Only bound the wait for Stop or a transaction confirmation. An ordinary
//! long-running query has no deadline here. The session mutex stays held.
use super::SessionLoss;
use crate::db::editor::Cancel;
use anyhow::Result;
use oracle_rs::Connection;
use std::time::Duration;
use tokio::time::{sleep, timeout};

const STOP_GRACE: Duration = Duration::from_secs(15);
const TRANSACTION_WAIT: Duration = Duration::from_secs(60);

pub(super) async fn await_cancel(mut cancel: Cancel) {
    if cancel.wait_for(|requested| *requested).await.is_err() {
        std::future::pending::<()>().await;
    }
}

// Prefer a real answer if both futures become ready on the same poll.
// Returning from this function drops the pending I/O and its driver lock
// before abort_transport takes that lock.
async fn until_stop<T>(
    cancel: Cancel,
    grace: Duration,
    work: impl Future<Output = T>,
) -> Option<T> {
    tokio::select! {
        biased;
        result = work => Some(result),
        _ = async { await_cancel(cancel).await; sleep(grace).await } => None,
    }
}

pub(super) async fn after_stop<T>(
    conn: &Connection,
    cancel: Cancel,
    work: impl Future<Output = Result<T>>,
) -> Result<T> {
    if let Some(result) = until_stop(cancel, STOP_GRACE, work).await {
        return result;
    }
    conn.abort_transport().await;
    Err(SessionLoss::TimedOut {
        action: "Stop",
        waited: STOP_GRACE,
        unknown: false,
    }
    .into())
}

fn transaction_command(sql: &str) -> Option<&'static str> {
    let first = crate::sql_engine::strip_leading_comments(sql)
        .split(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '_' | '$' | '#'))
        .next()?;
    if first.eq_ignore_ascii_case("COMMIT") {
        Some("COMMIT")
    } else if first.eq_ignore_ascii_case("ROLLBACK") {
        Some("ROLLBACK")
    } else {
        None
    }
}

pub(super) async fn transaction<T>(
    conn: &Connection,
    sql: &str,
    work: impl Future<Output = oracle_rs::Result<T>>,
) -> Result<T> {
    let Some(command) = transaction_command(sql) else {
        return Ok(work.await?);
    };
    if let Ok(result) = timeout(TRANSACTION_WAIT, work).await {
        return Ok(result?);
    }
    conn.abort_transport().await;
    Err(SessionLoss::TimedOut {
        action: command,
        waited: TRANSACTION_WAIT,
        unknown: true,
    }
    .into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::watch;

    #[test]
    fn only_top_level_transaction_commands_get_a_confirmation_deadline() {
        for sql in [
            "COMMIT;",
            " -- transaction\n commit work",
            "/* x */ComMit/*done*/",
        ] {
            assert_eq!(transaction_command(sql), Some("COMMIT"));
        }
        assert_eq!(transaction_command("ROLLBACK TO s"), Some("ROLLBACK"));
        for sql in [
            "UPDATE t SET n=1",
            "begin commit; end;",
            "select 'COMMIT' from dual",
            "commit_log",
            "",
        ] {
            assert_eq!(transaction_command(sql), None);
        }
    }

    #[tokio::test]
    async fn no_deadline_before_stop_or_when_sender_is_dropped() {
        for dropped in [false, true] {
            let (sender, cancel) = watch::channel(false);
            if dropped {
                drop(sender);
            }
            let reply = until_stop(cancel, Duration::ZERO, async {
                sleep(Duration::from_millis(20)).await;
                42
            })
            .await;
            assert_eq!(reply, Some(42));
        }
    }

    #[tokio::test]
    async fn stop_keeps_the_server_result_but_expires_on_silence() {
        let (sender, cancel) = watch::channel(false);
        let task = async {
            sender.send_replace(true);
            tokio::task::yield_now().await;
            "committed"
        };
        assert_eq!(
            until_stop(cancel.clone(), STOP_GRACE, task).await,
            Some("committed")
        );
        assert_eq!(
            until_stop(cancel, Duration::ZERO, std::future::pending::<()>()).await,
            None
        );
    }
}
