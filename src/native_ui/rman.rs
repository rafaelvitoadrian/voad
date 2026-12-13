use super::{AsyncMsg, VoadApp, WorkspaceMsg};
use anyhow::{Context, Result, ensure};
use eframe::egui;
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn succeeded(status: bool, output: &str) -> bool {
    status
        && !output.lines().any(|line| {
            let text = line.trim_start();
            text.starts_with("RMAN-00569:") || text.starts_with("ORA-")
        })
}

fn execute(input: &str) -> Result<String> {
    let mut command = Command::new("rman");
    command
        .args(["target", "/"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command.spawn().context("Start Oracle RMAN from PATH")?;
    let mut stream = child.stdin.take().context("Open RMAN input")?;
    let script = format!("{input}\nEXIT;\n");
    let writer = std::thread::spawn(move || stream.write_all(script.as_bytes()));
    let result = child.wait_with_output()?;
    let written = writer
        .join()
        .map_err(|_| anyhow::anyhow!("RMAN input worker failed"))?;
    let output = format!(
        "{}\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    ensure!(
        succeeded(result.status.success(), &output),
        "{}",
        output.trim()
    );
    written?;
    Ok(output)
}

impl VoadApp {
    pub(super) fn render_rman_toolbar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let running = self.workspace.editor_tabs[self.workspace.active_editor_idx]
            .tools
            .rman_running;
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(!running, egui::Button::new("Run RMAN script"))
                .clicked()
            {
                self.run_rman(ctx);
            }
            if running {
                ui.spinner();
            }
            ui.label("Local Oracle RMAN · OS authentication");
        });
    }

    pub(super) fn run_rman(&mut self, _ctx: &egui::Context) {
        if self
            .active_session()
            .is_none_or(|session| session.read_only || session.is_sandbox)
        {
            self.workspace.status_text =
                "RMAN requires a writable Oracle workspace and a local Oracle installation.".into();
            return;
        }
        let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
        if tab.tools.rman_running || tab.sql.trim().is_empty() {
            return;
        }
        tab.tools.rman_confirm = true;
    }

    pub(super) fn render_rman_confirmation(&mut self, ctx: &egui::Context) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        let Some(tab) = self
            .workspace
            .editor_tabs
            .get_mut(self.workspace.active_editor_idx)
        else {
            return;
        };
        if !tab.tools.rman_confirm {
            return;
        }
        let instance = std::env::var("ORACLE_SID")
            .ok()
            .filter(|name| !name.trim().is_empty());
        let mut run = false;
        let mut open = true;
        crate::native_ui::design::window("Run RMAN on local instance")
            .id(egui::Id::unique("rman-confirm"))
            .open(&mut open)
            .resizable(false)
            .show(ctx, |ui| {
                if let Some(instance) = &instance {
                    ui.label(format!("Local Oracle instance: {instance}"));
                    ui.label(
                        "The script runs with the operating system account using RMAN target /.",
                    );
                    run = ui.button("Run on this instance").clicked();
                } else {
                    super::theme::error_banner(
                        ui,
                        "Set ORACLE_SID before starting VOAD to identify the local RMAN target.",
                    );
                }
            });
        if !open || run {
            tab.tools.rman_confirm = false;
        }
        if !run {
            return;
        }
        tab.tools.rman_running = true;
        let (id, script) = (tab.id, tab.sql.clone());
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        self.rt.spawn_blocking(move || {
            let result = execute(&script).map_err(|error| format!("{error:#}"));
            let _ = tx.send(AsyncMsg::Workspace(sid, WorkspaceMsg::RmanDone(id, result)));
            ctx.request_repaint();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires Oracle RMAN with local OS authentication to a disposable instance"]
    fn rman_reports_existing_database_and_rejects_invalid_command() -> anyhow::Result<()> {
        let report = execute("LIST INCARNATION;")?;
        assert!(report.contains("List of Database Incarnations"));
        let error = execute("VOAD_INVALID_RMAN_COMMAND;")
            .unwrap_err()
            .to_string();
        assert!(error.contains("RMAN-"));
        Ok(())
    }

    #[test]
    fn detects_rman_error_stacks_even_with_a_successful_exit_status() {
        assert!(succeeded(true, "Backup completed"));
        assert!(!succeeded(false, "Backup completed"));
        assert!(!succeeded(true, "RMAN-00569: ERROR MESSAGE STACK FOLLOWS"));
        assert!(!succeeded(true, "  ORA-01031: insufficient privileges"));
    }
}
