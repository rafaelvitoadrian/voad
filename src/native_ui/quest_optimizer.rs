use super::{VoadApp, editor_tools, theme};
use anyhow::{Context, Result, ensure};
use eframe::egui;
use std::{io::Write, path::Path, process::Command};

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Preferences {
    executable: String,
    pass_file: bool,
}

pub(super) struct Handoff {
    sql: String,
    file: String,
    status: Option<Result<String, String>>,
}

fn save_sql(path: &Path, sql: &str) -> Result<()> {
    ensure!(
        path.extension()
            .is_some_and(|name| name.eq_ignore_ascii_case("sql")),
        "Choose a .sql output file"
    );
    let mut output = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .with_context(|| format!("Create {}", path.display()))?;
    if let Err(error) = output.write_all(sql.as_bytes()) {
        drop(output);
        let _ = std::fs::remove_file(path);
        return Err(error.into());
    }
    Ok(())
}

fn launch(pref: &Preferences, sql_file: Option<&Path>) -> Result<std::process::Child> {
    let exe = Path::new(pref.executable.trim());
    ensure!(
        exe.is_absolute() && exe.is_file(),
        "Select the full path to the installed Quest SQL Optimizer executable"
    );
    let mut command = Command::new(exe);
    if let Some(file) = sql_file {
        command.arg(file);
    }
    command.spawn().context("Open Quest SQL Optimizer")
}

impl VoadApp {
    pub(super) fn render_quest_options(&mut self, ui: &mut egui::Ui) {
        ui.strong("Quest SQL Optimizer");
        ui.label("Installed optimizer executable");
        ui.add(
            theme::text_field(&mut self.quest_preferences.executable)
                .desired_width(ui.available_width().min(520.)),
        );
        ui.checkbox(
            &mut self.quest_preferences.pass_file,
            "Pass the SQL file path to the configured launcher",
        )
        .on_hover_text("Enable when this launcher accepts a SQL file as its first argument.");
        if ui.button("Save optimizer settings").clicked() {
            self.workspace.status_text = match self
                .store
                .save_tool_setting("quest_optimizer", &self.quest_preferences)
            {
                Ok(()) => "Optimizer settings saved.".into(),
                Err(error) => format!("Save optimizer settings: {error:#}"),
            };
        }
    }

    pub(super) fn open_quest_for_editor(&mut self, ctx: &egui::Context) {
        let tab = &self.workspace.editor_tabs[self.workspace.active_editor_idx];
        if tab.kind.executable() {
            let sql = editor_tools::statement_at_cursor(
                &tab.sql,
                editor_tools::cursor_range(ctx, self.editor_id()),
            );
            self.open_quest_handoff(sql);
        }
    }

    pub(super) fn open_quest_handoff(&mut self, sql: String) {
        if crate::sql_engine::strip_leading_comments(&sql)
            .trim()
            .is_empty()
        {
            self.workspace.status_text = "Select a SQL statement to send to the optimizer.".into();
            return;
        }
        self.quest_handoff = Some(Handoff {
            sql,
            file: String::new(),
            status: None,
        });
    }

    pub(super) fn render_quest_handoff(&mut self, ctx: &egui::Context) {
        let Some(handoff) = &mut self.quest_handoff else {
            return;
        };
        let mut open = true;
        let preferences = &self.quest_preferences;
        crate::native_ui::design::window("Quest SQL Optimizer")
            .id(egui::Id::unique("quest-optimizer-handoff"))
            .open(&mut open)
            .default_width(570.)
            .show(ctx, |ui| {
                ui.label("Use Copy SQL to paste into Optimize SQL, or save a SQL file to import.");
                ui.add(
                    egui::TextEdit::multiline(&mut handoff.sql.as_str())
                        .code_editor()
                        .desired_rows(5)
                        .desired_width(f32::INFINITY),
                );
                ui.label("SQL file path");
                ui.add(
                    theme::text_field(&mut handoff.file)
                        .hint_text("Absolute path ending in .sql")
                        .desired_width(f32::INFINITY),
                );
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Copy SQL").clicked() {
                        ctx.copy_text(handoff.sql.clone());
                        handoff.status = Some(Ok("SQL copied.".into()));
                    }
                    if ui
                        .add_enabled(
                            !handoff.file.trim().is_empty(),
                            egui::Button::new("Save SQL File"),
                        )
                        .clicked()
                    {
                        let path = Path::new(handoff.file.trim());
                        handoff.status = Some(
                            save_sql(path, &handoff.sql)
                                .map(|()| format!("SQL saved to {}.", path.display()))
                                .map_err(|error| format!("{error:#}")),
                        );
                    }
                    if ui
                        .add_enabled(
                            !preferences.executable.trim().is_empty(),
                            egui::Button::new("Open Quest SQL Optimizer"),
                        )
                        .clicked()
                    {
                        let file = preferences
                            .pass_file
                            .then(|| Path::new(handoff.file.trim()));
                        handoff.status = Some(
                            (|| {
                                if let Some(file) = file {
                                    ensure!(
                                        file.is_absolute() && file.is_file(),
                                        "Save the SQL to an absolute path first"
                                    );
                                    ensure!(
                                        std::fs::read_to_string(file)? == handoff.sql,
                                        "The chosen file does not contain the selected statement"
                                    );
                                }
                                let mut child = launch(preferences, file)?;
                                std::thread::spawn(move || {
                                    let _ = child.wait();
                                });
                                ctx.copy_text(handoff.sql.clone());
                                Ok::<_, anyhow::Error>(
                                    "Optimizer launched. SQL also copied to the clipboard.".into(),
                                )
                            })()
                            .map_err(|error| format!("{error:#}")),
                        );
                    }
                });
                if preferences.executable.trim().is_empty() {
                    ui.weak("Set the installed optimizer executable in Options to launch it here.");
                }
                match &handoff.status {
                    Some(Ok(text)) => {
                        ui.label(text);
                    }
                    Some(Err(error)) => theme::error_banner(ui, error),
                    None => {}
                }
            });
        if !open {
            self.quest_handoff = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    #[test]
    fn forwards_the_sql_path_as_one_launcher_argument() -> Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("voad-quest-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir)?;
        let result = (|| {
            let executable = dir.join("fixture launcher");
            std::fs::write(&executable, "#!/bin/sh\nprintf '%s' \"$1\" > \"$0.args\"\n")?;
            std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o700))?;
            let sql = dir.join("selected statement.sql");
            save_sql(&sql, "SELECT 1 FROM DUAL;")?;
            let preferences = Preferences {
                executable: executable.to_string_lossy().into(),
                pass_file: true,
            };
            assert!(launch(&preferences, Some(&sql))?.wait()?.success());
            assert_eq!(
                std::fs::read_to_string(dir.join("fixture launcher.args"))?,
                sql.to_string_lossy()
            );
            Ok(())
        })();
        std::fs::remove_dir_all(dir)?;
        result
    }

    #[test]
    fn saves_only_the_selected_sql_and_protects_existing_files() {
        let dir = std::env::temp_dir().join(format!("voad-quest-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("selected.sql");
        save_sql(&file, "SELECT 'Jakarta' FROM DUAL;").unwrap();
        assert!(save_sql(&file, "different").is_err());
        assert_eq!(
            std::fs::read_to_string(file).unwrap(),
            "SELECT 'Jakarta' FROM DUAL;"
        );
        assert!(launch(&Preferences::default(), None).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
