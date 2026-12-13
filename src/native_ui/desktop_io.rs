//! Serialize local editor writes (including recovery and discard) off the UI
//! thread. A result belongs to a tab's receiver, never the currently active tab.
use super::{ConnectionWorkspace, DocumentKind, EditorTab, editor_prefs, editor_tools, egui};
use std::{path::PathBuf, sync::mpsc, thread};
type Task = Box<dyn FnOnce() + Send>;
pub(super) struct Files {
    sender: Option<mpsc::Sender<Task>>,
    worker: Option<thread::JoinHandle<()>>,
    notices: mpsc::Receiver<String>,
    status: mpsc::Sender<String>,
}

impl Files {
    pub fn new(ctx: &egui::Context) -> Self {
        let (sender, queue) = mpsc::channel::<Task>();
        let (status, notices) = mpsc::channel();
        let ctx = ctx.clone();
        let worker = thread::spawn(move || {
            while let Ok(task) = queue.recv() {
                task();
                ctx.request_repaint();
            }
        });
        Self {
            sender: Some(sender),
            worker: Some(worker),
            notices,
            status,
        }
    }
    fn submit(&self, task: Task) -> bool {
        self.sender.as_ref().is_some_and(|s| s.send(task).is_ok())
    }
    pub fn recovery(
        &self,
        path: PathBuf,
        backup: Option<Vec<editor_prefs::RecoveryTabSnapshot>>,
        manual: bool,
    ) {
        let status = self.status.clone();
        if !self.submit(Box::new(move || {
            let outcome = match backup.as_ref() {
                Some(tabs) => editor_prefs::save_recovery_to(&path, tabs),
                None => editor_prefs::clear_recovery_at(&path),
            };
            match outcome {
                Err(reason) => {
                    let _ = status.send(reason);
                }
                Ok(()) if manual => {
                    let _ = status.send("Editor backup saved.".into());
                }
                _ => {}
            }
        })) {
            let _ = self.status.send("Recovery worker unavailable.".into());
        }
    }
    pub fn start(&self, tab: &mut EditorTab, path: String, saving: bool, dialog: bool) -> String {
        if tab.tools.file_job.is_some() {
            return "Wait for the current file operation to finish.".into();
        }
        let (send, rx) = mpsc::channel();
        let hex = tab.kind == DocumentKind::Hex;
        let snapshot = tab.sql.clone();
        let file = path.clone();
        if !self.submit(Box::new(move || {
            let result = if saving {
                editor_tools::save_document(&file, &snapshot, hex).map(|()| snapshot)
            } else {
                editor_tools::load_document(&file, hex)
            };
            let _ = send.send(result);
        })) {
            return "File worker unavailable.".into();
        }
        tab.tools.file_job = Some(Pending {
            rx,
            path,
            saving,
            dialog,
            original: (!saving).then(|| tab.sql.clone()),
        });
        if saving {
            "Saving file…"
        } else {
            "Opening file…"
        }
        .into()
    }
    pub fn poll(&self, workspace: &mut ConnectionWorkspace) {
        for tab in &mut workspace.editor_tabs {
            if let Some(msg) = finish(tab) {
                workspace.status_text = msg;
            }
        }
        while let Ok(msg) = self.notices.try_recv() {
            workspace.status_text = msg;
        }
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        self.sender.take();
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

pub(super) struct Pending {
    rx: mpsc::Receiver<std::io::Result<String>>,
    path: String,
    saving: bool,
    dialog: bool,
    original: Option<String>,
}

fn finish(tab: &mut EditorTab) -> Option<String> {
    let task = tab.tools.file_job.as_ref()?;
    let result = match task.rx.try_recv() {
        Err(mpsc::TryRecvError::Empty) => return None,
        Err(mpsc::TryRecvError::Disconnected) => {
            Err(std::io::Error::other("File worker unavailable."))
        }
        Ok(value) => value,
    };
    let task = tab.tools.file_job.take()?;
    match result {
        Ok(text) => {
            if let Some(original) = task.original {
                if original != tab.sql {
                    return Some(format!(
                        "{} changed during loading. Your edits were kept.",
                        tab.title
                    ));
                }
                tab.sql.clone_from(&text);
                tab.tools.dismiss_completion();
                tab.tools.folded_lines.clear();
            }
            tab.tools.saved_sql = text;
            if task.dialog
                && let Some(name) = std::path::Path::new(&task.path).file_name()
            {
                tab.title = name.to_string_lossy().into_owned();
            }
            tab.tools.file_path = Some(task.path);
            Some(
                if task.saving {
                    "SQL file saved."
                } else {
                    "SQL file loaded."
                }
                .into(),
            )
        }
        Err(err) => {
            let message = format!("{} — {err}", task.path);
            if task.dialog && tab.tools.file_dialog.is_none() {
                tab.tools.file_dialog = Some((task.saving, task.path));
            }
            Some(message)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saved_revision_and_late_reads_do_not_replace_new_edits() {
        let ctx = egui::Context::default();
        let files = Files::new(&ctx);
        let path = std::env::temp_dir()
            .join(format!("voad-{}.sql", uuid::Uuid::new_v4()))
            .to_string_lossy()
            .into_owned();
        let mut tab = EditorTab::new(1, "buffer".into(), "select 1".into());
        files.start(&mut tab, path.clone(), true, true);
        tab.sql.push(';');
        drop(files);
        assert!(finish(&mut tab).unwrap().contains("saved"));
        assert_eq!(tab.tools.saved_sql, "select 1");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "select 1");
        let files = Files::new(&ctx);
        files.start(&mut tab, path.clone(), false, true);
        tab.sql.push_str(" -- newer");
        drop(files);
        assert!(finish(&mut tab).unwrap().contains("kept"));
        assert_eq!(tab.sql, "select 1; -- newer");
        std::fs::remove_file(&path).unwrap();
        let files = Files::new(&ctx);
        files.start(&mut tab, path, false, true);
        drop(files);
        assert!(finish(&mut tab).is_some());
        assert!(tab.tools.file_dialog.is_some());
        assert_eq!(tab.sql, "select 1; -- newer");
    }
}
