//! Browse only the timestamped archives made by UserStore::add_spool.
use super::super::{menu_tools::Task, theme};
use anyhow::{Context, Result, ensure};
use eframe::egui;
use std::{
    io::Read,
    path::{Path, PathBuf},
};

fn archives(path: &Path) -> Result<Vec<(PathBuf, u64)>> {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .context("Enter a log name")?;
    let ext = path.extension().context("Enter a log extension")?;
    let mut files = vec![];
    for entry in path.parent().context("Choose a folder")?.read_dir()? {
        let entry = entry?;
        let candidate = entry.path();
        if candidate.extension() != Some(ext) || !entry.file_type()?.is_file() {
            continue;
        }
        let Some(tail) = candidate
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| s.strip_prefix(stem))
            .and_then(|s| s.strip_prefix('.'))
        else {
            continue;
        };
        let Some((time, id)) = tail.rsplit_once('-') else {
            continue;
        };
        if id.len() == 32
            && id.bytes().all(|b| b.is_ascii_hexdigit())
            && chrono::NaiveDateTime::parse_from_str(time, "%Y%m%d-%H%M%S").is_ok()
        {
            files.push((candidate, entry.metadata()?.len()));
        }
    }
    files.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    Ok(files)
}
fn preview(path: &Path) -> Result<String> {
    ensure!(path.symlink_metadata()?.is_file(), "Choose a regular file.");
    let f = std::fs::File::open(path)?;
    f.try_lock_shared()?;
    let mut buf = vec![];
    f.take(65537).read_to_end(&mut buf)?;
    let more = buf.len() > 65536;
    buf.truncate(65536);
    let mut text = String::from_utf8_lossy(&buf).into_owned();
    if more {
        text.push_str("\n[First 64 KiB only]");
    }
    Ok(text)
}
#[derive(Default)]
pub(super) struct Archives {
    listing: Task<Vec<(PathBuf, u64)>>,
    read: Task<String>,
    entries: Vec<(PathBuf, u64)>,
    text: String,
    selected: PathBuf,
    path: String,
    loaded: bool,
}
impl Archives {
    pub(super) fn show(&mut self, ui: &mut egui::Ui, path: &str, rt: &tokio::runtime::Handle) {
        if self.path != path {
            *self = Self {
                path: path.into(),
                ..Default::default()
            };
        }
        if let Some(entries) = self.listing.poll(ui) {
            self.entries = entries;
            self.loaded = true;
        }
        if let Some(text) = self.read.poll(ui) {
            self.text = text;
        }
        if ui
            .add_enabled(
                !self.listing.running(),
                egui::Button::new("List rotated files"),
            )
            .clicked()
        {
            let p = path.to_string();
            self.entries.clear();
            self.text.clear();
            self.loaded = false;
            self.read = Task::default();
            self.listing.start(rt, ui.ctx(), async move {
                tokio::task::spawn_blocking(move || archives(&super::spool_path(&p)?))
                    .await
                    .map_err(|e| e.to_string())?
                    .map_err(|e| e.to_string())
            });
        }
        if self.loaded && self.entries.is_empty() {
            ui.weak("No matching archives.");
        }
        egui::ScrollArea::vertical()
            .id_salt("rotated-logs")
            .max_height(108.)
            .show(ui, |ui| {
                for (file, size) in &self.entries {
                    if ui
                        .selectable_label(
                            &self.selected == file,
                            format!(
                                "{} · {} bytes",
                                file.file_name().unwrap_or_default().to_string_lossy(),
                                size
                            ),
                        )
                        .clicked()
                    {
                        self.selected = file.clone();
                        self.text.clear();
                        let p = file.clone();
                        self.read.start(rt, ui.ctx(), async move {
                            tokio::task::spawn_blocking(move || preview(&p))
                                .await
                                .map_err(|e| e.to_string())?
                                .map_err(|e| e.to_string())
                        });
                    }
                }
            });
        if !self.text.is_empty() {
            ui.label("Read-only preview");
            egui::ScrollArea::both()
                .id_salt("archive-preview")
                .max_height(184.)
                .show(ui, |ui| {
                    ui.monospace(&self.text);
                });
            if ui.button("Copy archive path").clicked() {
                ui.ctx().copy_text(self.selected.display().to_string());
            }
        }
        if self.loaded {
            ui.colored_label(
                theme::ThemeTokens::of(ui).text_muted,
                "Archives are retained until removed from disk.",
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restrict_archives_to_log_name_and_bound_preview() -> Result<()> {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir(&dir)?;
        let path = dir.join("a.b.log");
        let archive = dir.join("a.b.20261220-111233-0123456789abcdef0123456789abcdef.log");
        std::fs::write(&archive, "x".repeat(90000))?;
        std::fs::write(dir.join("a.b.extra.log"), "unrelated")?;
        assert_eq!(archives(&path)?, vec![(archive.clone(), 90000)]);
        assert!(archives(&dir.join("a.log"))?.is_empty());
        assert!(preview(&archive)?.ends_with("only]"));
        assert!(preview(&dir).is_err());
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }
}
