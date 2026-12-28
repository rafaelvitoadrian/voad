use super::{AsyncMsg, VoadApp, WorkspaceMsg, theme};
use crate::db::OracleBackend;
use anyhow::{Context, Result, anyhow, ensure};
use eframe::egui;
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const REF: &str = "refs/heads/voad-team-coding";

#[derive(Default)]
pub(super) struct TeamCoding {
    pub(super) repository: String,
    object: String,
    kind: usize,
    comment: String,
    running: bool,
    status: Option<Result<String, String>>,
    draft: Option<String>,
}

const KINDS: &[&str] = &[
    "TABLE",
    "VIEW",
    "MATERIALIZED VIEW",
    "INDEX",
    "SEQUENCE",
    "SYNONYM",
    "PROCEDURE",
    "FUNCTION",
    "PACKAGE",
    "PACKAGE BODY",
    "TYPE",
    "TYPE BODY",
    "TRIGGER",
];

#[derive(Clone, Copy)]
enum Action {
    Checkout,
    Checkin,
    Undo,
    History,
    Diff,
}

pub(super) struct Response {
    status: String,
    draft: Option<String>,
}

#[derive(Clone)]
struct Object {
    owner: String,
    name: String,
    kind: &'static str,
}

impl Object {
    fn new(owner: String, input: &str, kind: &'static str) -> Result<Self> {
        let input = input.trim();
        ensure!(
            !input.is_empty() && !input.contains(['\0', '\n', '\r']),
            "Enter the object name"
        );
        let name = input
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .map(str::to_owned)
            .unwrap_or_else(|| input.to_uppercase());
        ensure!(
            !name.is_empty() && !name.contains('"'),
            "Invalid object name"
        );
        Ok(Self { owner, name, kind })
    }

    fn digest(&self) -> [u8; 32] {
        Sha256::digest(format!("{}\0{}\0{}", self.owner, self.kind, self.name)).into()
    }

    fn lock_id(&self) -> u32 {
        let digest = self.digest();
        u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]) & 0x3fff_ffff
    }

    fn git_path(&self) -> String {
        let key = self
            .digest()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        format!("voad-ddl/{key}.sql")
    }
}

struct GitRepo(PathBuf);

impl GitRepo {
    fn run(&self, args: &[&str], index: Option<&Path>, input: Option<&[u8]>) -> Result<String> {
        let mut command = Command::new("git");
        command
            .current_dir(&self.0)
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .stdin(if input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .env("GIT_TERMINAL_PROMPT", "0");
        if let Some(path) = index {
            command.env("GIT_INDEX_FILE", path);
        }
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        let mut child = command
            .spawn()
            .context("Run Git in the Team Coding repository")?;
        let written = match (input, child.stdin.take()) {
            (Some(data), Some(mut stdin)) => stdin.write_all(data),
            _ => Ok(()),
        };
        let result = child.wait_with_output()?;
        ensure!(
            result.status.success(),
            "Git {}: {}",
            args[0],
            String::from_utf8_lossy(&result.stderr).trim()
        );
        written?;
        Ok(String::from_utf8(result.stdout)?.trim_end().to_owned())
    }

    fn check(&self) -> Result<()> {
        self.run(&["rev-parse", "--git-dir"], None, None)
            .map(|_| ())
    }

    fn save(&self, object: &Object, ddl: &str, comment: &str) -> Result<String> {
        self.check()?;
        let parent = self.run(&["for-each-ref", "--format=%(objectname)", REF], None, None)?;
        let format = self.run(&["rev-parse", "--show-object-format"], None, None)?;
        let zero = match format.as_str() {
            "sha256" => "0".repeat(64),
            _ => "0".repeat(40),
        };
        let index = std::env::temp_dir().join(format!("voad-git-{}.index", uuid::Uuid::new_v4()));
        let result = (|| {
            let blob = self.run(
                &["hash-object", "-w", "--stdin"],
                None,
                Some(ddl.as_bytes()),
            )?;
            self.run(
                &[
                    "read-tree",
                    if parent.is_empty() {
                        "--empty"
                    } else {
                        &parent
                    },
                ],
                Some(&index),
                None,
            )?;
            let entry = format!("100644,{blob},{}", object.git_path());
            self.run(
                &["update-index", "--add", "--cacheinfo", &entry],
                Some(&index),
                None,
            )?;
            let tree = self.run(&["write-tree"], Some(&index), None)?;
            if !parent.is_empty() {
                let prior = self.run(&["rev-parse", &format!("{parent}^{{tree}}")], None, None)?;
                ensure!(
                    tree != prior,
                    "DDL matches the latest revision. Use Undo checkout to release the lock."
                );
            }
            let message = format!(
                "{} {}.{}\n\n{}\n",
                object.kind,
                object.owner,
                object.name,
                comment.trim()
            );
            let mut commit_args = vec!["commit-tree", &tree];
            if !parent.is_empty() {
                commit_args.extend(["-p", parent.as_str()]);
            }
            let revision = self.run(&commit_args, None, Some(message.as_bytes()))?;
            self.run(
                &[
                    "update-ref",
                    REF,
                    &revision,
                    if parent.is_empty() { &zero } else { &parent },
                ],
                None,
                None,
            )?;
            Ok(revision)
        })();
        let _ = std::fs::remove_file(index);
        result
    }

    fn diff(&self, object: &Object) -> Result<String> {
        let text = self.run(
            &[
                "log",
                "-1",
                "--format=%h  %s",
                "--patch",
                "--no-ext-diff",
                "--no-textconv",
                "--no-color",
                REF,
                "--",
                &object.git_path(),
            ],
            None,
            None,
        )?;
        ensure!(!text.is_empty(), "No saved revision for this object.");
        Ok(text)
    }

    fn history(&self, object: &Object) -> Result<String> {
        self.run(
            &[
                "log",
                "-30",
                "--format=%h %ad  %an  %s",
                "--date=short",
                REF,
                "--",
                &object.git_path(),
            ],
            None,
            None,
        )
    }
}

async fn update(
    backend: &dyn OracleBackend,
    repository: String,
    object: Object,
    comment: String,
    action: Action,
) -> Result<Response> {
    let repository = GitRepo(PathBuf::from(repository));
    let key = object.lock_id();
    let status = match action {
        Action::Checkout => {
            tokio::task::spawn_blocking(move || repository.check()).await??;
            backend.team_lock(key, "checkout").await?;
            let ddl = backend
                .export_ddl(
                    &object.owner,
                    &[object.kind.into()],
                    &[format!("\"{}\"", object.name)],
                )
                .await;
            match ddl {
                Ok(ddl) => {
                    return Ok(Response {
                        status: format!("Checked out {}.{}", object.owner, object.name),
                        draft: Some(ddl),
                    });
                }
                Err(error) => {
                    if let Err(release) = backend.team_lock(key, "release").await {
                        return Err(anyhow!(
                            "{error:#}; releasing the Oracle lock also failed: {release:#}"
                        ));
                    }
                    return Err(error);
                }
            }
        }
        Action::Checkin => {
            ensure!(!comment.trim().is_empty(), "Enter a commit message");
            backend.team_lock(key, "verify").await?;
            let ddl = backend
                .export_ddl(
                    &object.owner,
                    &[object.kind.into()],
                    &[format!("\"{}\"", object.name)],
                )
                .await?;
            backend.team_lock(key, "verify").await?;
            let revision =
                tokio::task::spawn_blocking(move || repository.save(&object, &ddl, &comment))
                    .await??;
            match backend.team_lock(key, "release").await {
                Ok(()) => format!("Checked in {revision}"),
                Err(error) => {
                    format!("Git revision {revision} saved. Oracle lock release failed: {error:#}")
                }
            }
        }
        Action::Undo => {
            backend.team_lock(key, "release").await?;
            "Checkout released.".into()
        }
        Action::Diff => tokio::task::spawn_blocking(move || repository.diff(&object)).await??,
        Action::History => {
            tokio::task::spawn_blocking(move || repository.history(&object)).await??
        }
    };
    Ok(Response {
        status,
        draft: None,
    })
}

impl TeamCoding {
    pub(super) fn receive(&mut self, result: Result<Response, String>) {
        self.running = false;
        self.status = Some(result.map(|response| {
            self.draft = response.draft;
            response.status
        }));
    }
}

impl VoadApp {
    pub(super) fn render_team_coding(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let team = &mut self.workspace.team_coding;
        ui.heading("Team Coding");
        let mut action = None;
        ui.add_enabled_ui(!team.running, |ui| {
            ui.label("Git repository directory");
            ui.add(
                theme::text_field(&mut team.repository)
                    .desired_width(ui.available_width().min(540.)),
            );
            if ui.button("Save repository").clicked() {
                team.status = Some(
                    self.store
                        .save_tool_setting("team_coding_repo", &team.repository)
                        .map(|()| "Repository saved.".into())
                        .map_err(|error| error.to_string()),
                );
            }
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.label(&self.workspace.sb_schema);
                egui::ComboBox::from_id_salt("team-object-type")
                    .selected_text(KINDS[team.kind])
                    .show_ui(ui, |ui| {
                        for (index, kind) in KINDS.iter().enumerate() {
                            ui.selectable_value(&mut team.kind, index, *kind);
                        }
                    });
                ui.add(
                    theme::text_field(&mut team.object)
                        .hint_text("Object name")
                        .desired_width(180.),
                );
                ui.add(
                    theme::text_field(&mut team.comment)
                        .hint_text("Commit message")
                        .desired_width(220.),
                );
            });
            ui.horizontal_wrapped(|ui| {
                let enabled = !team.object.trim().is_empty() && !team.repository.trim().is_empty();
                for (label, candidate) in [
                    ("Check out", Action::Checkout),
                    ("Check in", Action::Checkin),
                    ("Undo checkout", Action::Undo),
                    ("Git history", Action::History),
                    ("Last Git change", Action::Diff),
                ] {
                    if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                        action = Some(candidate);
                    }
                }
            });
        });
        if let Some(action) = action
            && let Some(sid) = self.active_session_id.clone()
        {
            match Object::new(
                self.workspace.sb_schema.clone(),
                &team.object,
                KINDS[team.kind],
            ) {
                Err(error) => team.status = Some(Err(error.to_string())),
                Ok(object) => {
                    team.running = true;
                    team.status = None;
                    let (repository, comment) =
                        (team.repository.trim().to_owned(), team.comment.clone());
                    let (sessions, tx, ctx) = (self.sessions.clone(), self.tx.clone(), ctx.clone());
                    self.rt.spawn(async move {
                        let result = async {
                            let live = sessions.get(&sid).await?;
                            update(live.backend.as_ref(), repository, object, comment, action).await
                        }
                        .await
                        .map_err(|error| format!("{error:#}"));
                        let _ = tx.send(AsyncMsg::Workspace(
                            sid,
                            WorkspaceMsg::TeamCodingDone(result),
                        ));
                        ctx.request_repaint();
                    });
                }
            }
        }
        if team.running {
            ui.spinner();
        }
        if let Some(status) = &team.status {
            match status {
                Ok(text) => {
                    egui::ScrollArea::both()
                        .id_salt("team-output")
                        .max_height(ui.available_height() * 0.8)
                        .show(ui, |ui| {
                            ui.monospace(text);
                        });
                }
                Err(text) => theme::error_banner(ui, text),
            }
        }
        if let Some(ddl) = &team.draft
            && ui.button("Open checked-out DDL").clicked()
        {
            let ddl = ddl.clone();
            self.workspace.open_editor("Checkout DDL", ddl);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_history_is_written_to_a_dedicated_ref() {
        let path = std::env::temp_dir().join(format!("voad-team-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&path).unwrap();
        let repo = GitRepo(path.clone());
        repo.run(&["init", "-q"], None, None).unwrap();
        repo.run(&["config", "user.name", "Test"], None, None)
            .unwrap();
        repo.run(
            &["config", "user.email", "test@example.invalid"],
            None,
            None,
        )
        .unwrap();
        let object = Object::new("HR".into(), "A", "TABLE").unwrap();
        let first = repo
            .save(&object, "create table A (ID NUMBER);", "Add A")
            .unwrap();
        assert!(repo.history(&object).unwrap().contains(&first[..7]));
        assert!(
            repo.save(&object, "create table A (ID NUMBER);", "Duplicate")
                .is_err()
        );
        assert!(
            repo.run(&["status", "--porcelain"], None, None)
                .unwrap()
                .is_empty()
        );
        repo.save(
            &object,
            "create table A (ID NUMBER, LABEL VARCHAR2(10));",
            "Add label",
        )
        .unwrap();
        let diff = repo.diff(&object).unwrap();
        assert!(
            diff.contains("-create table A (ID NUMBER);")
                && diff.contains("+create table A (ID NUMBER, LABEL")
        );
        assert!(
            repo.diff(&Object::new("HR".into(), "B", "TABLE").unwrap())
                .is_err()
        );
        std::fs::remove_dir_all(path).unwrap();
    }
}
