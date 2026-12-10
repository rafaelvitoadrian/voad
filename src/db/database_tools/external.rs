use anyhow::{Context, Result, ensure};
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[cfg(test)]
pub(super) fn run(executable: &str, arguments: &[String]) -> Result<String> {
    run_cancellable(executable, arguments, None)
}

pub(super) fn run_cancellable(
    executable: &str,
    arguments: &[String],
    cancel: Option<tokio::sync::watch::Receiver<bool>>,
) -> Result<String> {
    ensure!(
        !executable.trim().is_empty(),
        "Choose the installed Oracle executable"
    );
    let mut command = Command::new(executable);
    command
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command.spawn().with_context(|| {
        format!("Start {executable}. Install the Oracle utility or set its full path.")
    })?;
    let mut stdout = child.stdout.take().context("Read utility output")?;
    let mut stderr = child.stderr.take().context("Read utility errors")?;
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        stdout.read_to_string(&mut text).map(|_| text)
    });
    let errors = std::thread::spawn(move || {
        let mut text = String::new();
        stderr.read_to_string(&mut text).map(|_| text)
    });
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if cancel.as_ref().is_some_and(|cancel| *cancel.borrow()) {
            child.kill()?;
            let _ = child.wait();
            anyhow::bail!("Oracle utility cancelled. Review its log for completed work.");
        }
        if start.elapsed() > Duration::from_secs(300) {
            child.kill()?;
            let _ = child.wait();
            anyhow::bail!(
                "Oracle utility exceeded five minutes and was stopped. Review the utility log before retrying."
            );
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let output = format!(
        "{}\n{}",
        reader
            .join()
            .map_err(|_| anyhow::anyhow!("Output reader failed"))??,
        errors
            .join()
            .map_err(|_| anyhow::anyhow!("Error reader failed"))??
    );
    ensure!(
        status.success()
            && !output.lines().any(|line| {
                let line = line.trim_start();
                line.starts_with("ORA-")
                    || line.starts_with("LRM-")
                    || line.starts_with("UDE-")
                    || line.starts_with("EXP-")
                    || line.starts_with("IMP-")
                    || line.starts_with("SQL*Loader-")
            }),
        "Oracle utility failed ({status}).\n{output}"
    );
    Ok(output)
}
pub(crate) fn save_new(path: &str, bytes: &[u8]) -> Result<()> {
    ensure!(!path.trim().is_empty(), "Enter an output file path");
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .with_context(|| format!("Create {path}. Existing files are preserved."))?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}
