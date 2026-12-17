//! One deadline for a login, including name resolution and session setup.
//! Only the caller may persist a login or publish a live session.
use anyhow::{Result, anyhow};
use std::{io::Write, path::Path, time::Duration};
use tokio::{sync::watch, task::JoinSet, time::Instant};

#[derive(Debug)]
struct WorkerStopped(&'static str);

impl std::fmt::Display for WorkerStopped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Login worker stopped during {}.", self.0)
    }
}

impl std::error::Error for WorkerStopped {}

pub(super) const LIMIT: Duration = Duration::from_secs(15);

tokio::task_local! {
    static PHASE: watch::Sender<&'static str>;
}

pub(super) fn phase(name: &'static str) {
    let _ = PHASE.try_with(|tx| tx.send_replace(name));
}

pub(super) async fn prepare<T: Send + 'static>(
    register: bool,
    limit: Duration,
    work: impl Future<Output = Result<T>> + Send + 'static,
) -> Result<T> {
    let start = Instant::now();
    let (tx, rx) = watch::channel("profile");
    // Dropping JoinSet aborts the worker on expiry or caller cancellation.
    // A driver panic must also return a result to the login dialog.
    let mut worker = JoinSet::new();
    worker.spawn(PHASE.scope(tx, work));
    let outcome = tokio::time::timeout_at(start + limit, worker.join_next()).await;
    drop(worker);
    let stage = *rx.borrow();
    let result = match outcome {
        Ok(Some(Ok(result))) => result,
        Ok(_) => Err(WorkerStopped(stage).into()),
        Err(_) => Err(oracle_rs::Error::ConnectionTimeout(limit).into()),
    };
    let line = log_line(register, stage, start.elapsed(), result.as_ref().err());
    if !cfg!(test) {
        tokio::task::spawn_blocking(move || {
            let _ = append(&crate::paths::voad_data_dir().join("logs"), &line);
        });
    }
    result.map_err(|err| match err.downcast_ref::<oracle_rs::Error>() {
        Some(oracle_rs::Error::ConnectionTimeout(_)) => {
            anyhow!("Timeout after {}s ({stage}).", limit.as_secs())
        }
        Some(oracle_rs::Error::ProtocolVersionNotSupported(actual, min)) => {
            anyhow!("Unsupported protocol {actual}. Minimum {min} (Oracle 11.2).")
        }
        _ => err,
    })
}

// Only controlled stage names and numeric codes. Never format the request,
// driver diagnostics, descriptors or Oracle error strings into this file.
fn log_line(
    register: bool,
    stage: &'static str,
    elapsed: Duration,
    error: Option<&anyhow::Error>,
) -> String {
    let action = if register { "connect" } else { "test" };
    let status = match error.map(|e| e.downcast_ref::<oracle_rs::Error>()) {
        None => "ready".to_owned(),
        Some(Some(oracle_rs::Error::ConnectionTimeout(_))) => "timeout".into(),
        Some(Some(oracle_rs::Error::ProtocolVersionNotSupported(v, min))) => {
            format!("unsupported protocol={v} minimum={min}")
        }
        Some(Some(oracle_rs::Error::OracleError { code, .. })) => format!("error ORA-{code:05}"),
        Some(Some(oracle_rs::Error::UnsupportedVerifierType(_))) => {
            "error reason=unsupported_verifier".into()
        }
        Some(Some(oracle_rs::Error::InvalidCredentials)) => "error reason=credentials".into(),
        Some(Some(oracle_rs::Error::AuthenticationFailed(_))) => {
            "error reason=authentication".into()
        }
        Some(Some(oracle_rs::Error::Protocol(_))) => "error reason=protocol".into(),
        _ if error.is_some_and(|err| err.is::<WorkerStopped>()) => {
            "error reason=worker_stopped".into()
        }
        _ => "error".into(),
    };
    format!(
        "{} v{} {action} stage={stage} ms={} result={status}\n",
        chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        env!("CARGO_PKG_VERSION"),
        elapsed.as_millis()
    )
}

fn append(dir: &Path, line: &str) -> std::io::Result<()> {
    use std::fs;
    static WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = WRITE.lock().unwrap_or_else(|e| e.into_inner());
    fs::create_dir_all(dir)?;
    let path = dir.join("login.log");
    if path.metadata().is_ok_and(|meta| meta.len() >= 1024 * 1024) {
        fs::rename(&path, dir.join("login.log.1"))?;
    }
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(line.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        db::SessionManager,
        models::{ConnectMethod, ConnectRequest, SavedConnection},
        store::UserStore,
    };
    use std::sync::Arc;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
        time::timeout,
    };

    #[tokio::test]
    async fn silent_listener_releases_both_buttons_and_socket_without_registering() -> Result<()> {
        let store = Arc::new(UserStore::from_connection(
            rusqlite::Connection::open_in_memory()?,
        )?);
        let manager = SessionManager::new(store.clone());
        let server = TcpListener::bind("127.0.0.1:0").await?;
        let request = ConnectRequest::from(SavedConnection {
            id: "never-save".into(),
            method: ConnectMethod::Direct,
            host: "127.0.0.1".into(),
            port: server.local_addr()?.port(),
            password: "test-only".into(),
            ..Default::default()
        });
        for register in [false, true] {
            let attempt =
                manager.open_with_limit(request.clone(), register, Duration::from_millis(450));
            let listener = async {
                let (mut stream, _) = server.accept().await?;
                let mut bytes = Vec::new();
                stream.read_to_end(&mut bytes).await?;
                assert_eq!(bytes.get(4), Some(&1)); // Oracle Net CONNECT, followed by EOF.
                Ok::<_, std::io::Error>(())
            };
            let (result, closed) = timeout(Duration::from_secs(4), async {
                tokio::join!(attempt, listener)
            })
            .await?;
            closed?;
            let message = result.unwrap_err().to_string();
            assert!(
                message.contains("Timeout") && message.contains("listener"),
                "{message}"
            );
            assert!(store.get_connection("never-save")?.is_none());
            assert!(manager.list().await.is_empty());
        }
        // The same session manager can be used again. An old server gives a
        // protocol error, not another timeout or a credential error.
        let legacy = async {
            let (mut stream, _) = server.accept().await?;
            let mut header = [0; 8];
            stream.read_exact(&mut header).await?;
            let mut rest = vec![0; u16::from_be_bytes([header[0], header[1]]) as usize - 8];
            stream.read_exact(&mut rest).await?;
            stream
                .write_all(&[
                    0, 24, 0, 0, 2, 0, 0, 0, 1, 44, 0, 1, 32, 0, 255, 255, 0, 0, 0, 0, 0, 0, 0, 0,
                ])
                .await
        };
        let (result, sent) = tokio::join!(manager.test_connection(request), legacy);
        sent?;
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("Unsupported protocol 300")
        );
        let sandbox = ConnectRequest::from(store.get_connection("conn-sandbox-hr")?.unwrap());
        assert!(sandbox.instance_name.is_empty());
        assert!(manager.test_connection(sandbox.clone()).await?.is_sandbox);
        assert!(manager.list().await.is_empty());
        assert!(manager.connect(sandbox).await?.is_sandbox);
        assert_eq!(manager.list().await.len(), 1);
        Ok(())
    }

    #[tokio::test]
    async fn handshake_uses_configured_deadline_even_without_login_dialog() -> Result<()> {
        let server = TcpListener::bind("127.0.0.1:0").await?;
        let limit = Duration::from_millis(200);
        let cfg = oracle_rs::Config::new(
            "127.0.0.1",
            server.local_addr()?.port(),
            "XE",
            "test",
            "dummy",
        )
        .connect_timeout(limit);
        let result = timeout(
            Duration::from_secs(3),
            oracle_rs::Connection::connect_with_config(cfg),
        )
        .await?;
        assert!(matches!(result,Err(oracle_rs::Error::ConnectionTimeout(t)) if t==limit));
        Ok(())
    }

    #[tokio::test]
    async fn post_authentication_stall_and_worker_panic_return_errors() {
        let result = prepare(false, Duration::from_millis(100), async {
            phase("instance");
            std::future::pending::<Result<()>>().await
        })
        .await;
        assert!(result.unwrap_err().to_string().contains("instance"));
        let result: Result<()> = prepare(true, LIMIT, async {
            phase("protocol");
            panic!("fake driver failure")
        })
        .await;
        assert_eq!(
            result.unwrap_err().to_string(),
            "Login worker stopped during protocol."
        );
    }

    #[test]
    fn only_sandbox_defaults_lose_the_placeholder_instance() {
        let record = SavedConnection {
            id: "conn-sandbox-hr".into(),
            instance_name: "ORCL1".into(),
            ..Default::default()
        };
        assert!(
            ConnectRequest::from(record.clone())
                .instance_name
                .is_empty()
        );
        assert_eq!(
            ConnectRequest::from(SavedConnection {
                method: ConnectMethod::Direct,
                ..record
            })
            .instance_name,
            "ORCL1"
        );
    }

    #[test]
    fn diagnostic_log_rotates_and_omits_driver_text() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("voad-login-{}", uuid::Uuid::new_v4()));
        let error = anyhow::Error::new(oracle_rs::Error::oracle(
            1017,
            "private-user/private-pass@host\nforged",
        ));
        let line = log_line(
            false,
            "authentication",
            Duration::from_millis(24),
            Some(&error),
        );
        assert!(line.ends_with("test stage=authentication ms=24 result=error ORA-01017\n"));
        assert_eq!(line.lines().count(), 1);
        assert!(!line.contains("private") && !line.contains("host"));
        for (failure, reason) in [
            (
                anyhow::Error::new(WorkerStopped("authentication")),
                "worker_stopped",
            ),
            (
                oracle_rs::Error::AuthenticationFailed("private".into()).into(),
                "authentication",
            ),
            (oracle_rs::Error::InvalidCredentials.into(), "credentials"),
            (
                oracle_rs::Error::Protocol("private".into()).into(),
                "protocol",
            ),
            (
                oracle_rs::Error::UnsupportedVerifierType(0).into(),
                "unsupported_verifier",
            ),
        ] {
            let diagnostic = log_line(true, "authentication", Duration::ZERO, Some(&failure));
            assert!(diagnostic.ends_with(&format!("result=error reason={reason}\n")));
            assert!(!diagnostic.contains("private"));
        }
        append(&dir, &line)?;
        let file = dir.join("login.log");
        std::fs::OpenOptions::new()
            .write(true)
            .open(&file)?
            .set_len(1024 * 1024)?;
        let ready = log_line(true, "instance", Duration::from_millis(14), None);
        append(&dir, &ready)?;
        assert_eq!(std::fs::read_to_string(file)?, ready);
        assert_eq!(dir.join("login.log.1").metadata()?.len(), 1024 * 1024);
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }
}
