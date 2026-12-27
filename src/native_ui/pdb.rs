// TDBROWSERFORM / tbarPluggable. The preview is tied to the selected database ID.
use super::{menu_tools::Task, *};
use serde_json::Value;
#[path = "pdb_wizard.rs"]
mod wizard;

const QUERY: &str = "SELECT con_id,name,open_mode,restricted,open_time,dbid,SYS_CONTEXT('USERENV','CON_NAME') AS current_container FROM v$pdbs";
#[derive(Clone, Debug, PartialEq)]
struct Target {
    name: String,
    dbid: u64,
    mode: String,
}
impl Target {
    fn from_row(row: &[Value]) -> Option<Self> {
        if row.first()?.as_u64()? <= 2 || row.get(6)?.as_str()? != "CDB$ROOT" {
            return None;
        }
        let name = row.get(1)?.as_str()?;
        if name.is_empty()
            || name.chars().any(char::is_control)
            || matches!(name, "CDB$ROOT" | "PDB$SEED")
        {
            return None;
        }
        Some(Self {
            name: name.into(),
            dbid: row.get(5)?.as_u64()?,
            mode: row.get(2)?.as_str()?.into(),
        })
    }
    fn command(&self, operation: &str, path: &str) -> Option<String> {
        let name = crate::db::sql_identifier(&self.name);
        let open = matches!(self.mode.as_str(), "READ WRITE" | "READ ONLY");
        let suffix = match operation {
            "Open" if self.mode == "MOUNTED" => "OPEN".into(),
            "Open read only" if self.mode == "MOUNTED" => "OPEN READ ONLY".into(),
            "Discard State" if open || self.mode == "MOUNTED" => "DISCARD STATE".into(),
            "Close" if open => "CLOSE IMMEDIATE".into(),
            "Save State" if open || self.mode == "MOUNTED" => "SAVE STATE".into(),
            "Unplug"
                if self.mode == "MOUNTED"
                    && path.to_ascii_lowercase().ends_with(".xml")
                    && !path.chars().any(char::is_control) =>
            {
                format!("UNPLUG INTO {}", crate::db::sql_literal(&Value::from(path)))
            }
            "Drop" if self.mode == "MOUNTED" => {
                return Some(format!("DROP PLUGGABLE DATABASE {name} KEEP DATAFILES"));
            }
            _ => return None,
        };
        Some(format!("ALTER PLUGGABLE DATABASE {name} {suffix}"))
    }
}
#[derive(Default)]
pub(super) struct Pdb {
    panel: wizard::Panel,
    selected: Option<Target>,
    file: String,
    confirm: String,
    preview: Option<String>,
    apply: Task<String>,
    result: String,
}
impl Pdb {
    pub(super) fn reset(&mut self) {
        self.panel = Default::default();
        self.selected = None;
        self.preview = None;
        self.confirm.clear();
        self.file.clear();
    }
}
impl VoadApp {
    pub(super) fn pdb_actions(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if let Some(done) = self.workspace.monitor.pdb.apply.poll(ui) {
            self.workspace.monitor.pdb.result = done;
            self.load_db_browser(ctx);
        }
        if self.workspace.db_browser_tab != "pluggable_databases" || self.workspace.monitor.graphs {
            return;
        }
        let Some(data) = &self.workspace.db_browser_data else {
            return;
        };
        let Some(rows) = data["pluggable_databases"]["rows"].as_array() else {
            return;
        };
        let targets = rows
            .iter()
            .filter_map(|r| Target::from_row(r.as_array()?))
            .collect::<Vec<_>>();
        let writable = self
            .active_session()
            .is_some_and(|s| !s.is_sandbox && !s.read_only);
        let spool = self.tool_spool();
        let m = &mut self.workspace.monitor;
        let busy = m.browser.running() || m.browser.error.is_some() || self.workspace.busy;
        let p = &mut m.pdb;
        if !p.result.is_empty() {
            ui.label(&p.result);
        }
        if !rows
            .iter()
            .any(|r| r.get(6).and_then(Value::as_str) == Some("CDB$ROOT"))
        {
            ui.weak("Manage pluggable databases from CDB$ROOT.");
            return;
        }
        if busy || p.apply.running() {
            return;
        }
        if p.preview.is_none()
            && let Some(sid) = self.active_session_id.clone()
        {
            let sessions = self.sessions.clone();
            let target = p.selected.clone();
            match p.panel.render(ui, target.as_ref(), writable) {
                wizard::Action::Apply(w) => {
                    p.result.clear();
                    p.apply.start(
                        &self.rt,
                        ctx,
                        spool.observe(async move {
                            let live = sessions.get(&sid).await.map_err(|e| e.to_string())?;
                            if live.info.read().await.read_only {
                                return Err("Read-only session.".into());
                            }
                            w.apply(live.backend.as_ref(), target.as_ref())
                                .await
                                .map_err(|e| e.to_string())
                        }),
                    );
                    return;
                }
                wizard::Action::Read(inst) => {
                    if let Some(t) = target {
                        p.panel.read.start(
                            &self.rt,
                            ctx,
                            spool.clone().observe(async move {
                                let live = sessions.get(&sid).await.map_err(|e| e.to_string())?;
                                wizard::details(live.backend.as_ref(), &t, inst)
                                    .await
                                    .map_err(|e| e.to_string())
                            }),
                        );
                    }
                }
                wizard::Action::None => {}
            }
            if p.panel.active() {
                return;
            }
        }
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("pdb-target")
                .selected_text(
                    p.selected
                        .as_ref()
                        .map_or("Select PDB", |t| t.name.as_str()),
                )
                .show_ui(ui, |ui| {
                    for t in &targets {
                        if ui
                            .selectable_label(p.selected.as_ref() == Some(t), &t.name)
                            .clicked()
                        {
                            p.reset();
                            p.selected = Some(t.clone());
                        }
                    }
                });
            if writable && let Some(t) = &p.selected {
                ui.label(&t.mode);
                if t.mode == "MOUNTED"
                    && ui
                        .add(theme::text_field(&mut p.file).hint_text("Unplug XML path on server"))
                        .changed()
                {
                    p.preview = None;
                    p.confirm.clear();
                }
                for op in [
                    "Open",
                    "Open read only",
                    "Close",
                    "Save State",
                    "Discard State",
                    "Unplug",
                    "Drop",
                ] {
                    let cmd = t.command(op, p.file.trim());
                    if ui
                        .add_enabled(cmd.is_some(), egui::Button::new(op))
                        .clicked()
                    {
                        p.preview = cmd;
                        p.confirm.clear();
                        p.result.clear();
                    }
                }
            }
        });
        if writable && let (Some(target), Some(sql)) = (p.selected.clone(), p.preview.clone()) {
            ui.code(&sql);
            ui.label("DDL commits pending changes. Closing disconnects users. Unplug before Drop. Datafiles are kept.");
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    theme::text_field(&mut p.confirm)
                        .hint_text(format!("Type {} to confirm", target.name)),
                );
                if ui
                    .add_enabled(p.confirm == target.name, egui::Button::new("Apply"))
                    .clicked()
                    && let Some(sid) = self.active_session_id.clone()
                {
                    let sessions = self.sessions.clone();
                    p.preview = None;
                    p.apply.start(
                        &self.rt,
                        ctx,
                        spool.observe(async move {
                            let live = sessions.get(&sid).await.map_err(|e| e.to_string())?;
                            let current = live
                                .backend
                                .execute_statement(QUERY, 4096)
                                .await
                                .map_err(|e| e.to_string())?;
                            if !current
                                .rows
                                .iter()
                                .any(|r| Target::from_row(r).as_ref() == Some(&target))
                            {
                                return Err(
                                    "The PDB or its state changed. Refresh before retrying.".into(),
                                );
                            }
                            crate::db::monitor::traced(
                                &sql,
                                live.backend.execute_statement(&sql, 1),
                            )
                            .await
                            .map_err(|e| e.to_string())?;
                            Ok(format!("Applied to {}.", target.name))
                        }),
                    );
                }
                if ui.button("Cancel").clicked() {
                    p.preview = None;
                    p.confirm.clear();
                }
            });
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn root_selection_and_pdb_state_gate_ddl() {
        let mut row = vec![
            3.into(),
            "DEMO".into(),
            "MOUNTED".into(),
            Value::Null,
            Value::Null,
            11.into(),
            "DEMO".into(),
        ];
        assert!(Target::from_row(&row).is_none());
        row[6] = "CDB$ROOT".into();
        let mut t = Target::from_row(&row).unwrap();
        assert!(t.command("Open", "").unwrap().ends_with(" OPEN"));
        assert!(t.command("Unplug", "").is_none());
        assert!(
            t.command("Unplug", "/tmp/a'b.xml")
                .unwrap()
                .contains("a''b")
        );
        assert!(t.command("Drop", "").unwrap().ends_with("KEEP DATAFILES"));
        t.mode = "READ WRITE".into();
        assert!(t.command("Drop", "").is_none());
        assert!(t.command("Save State", "").is_some());
        assert!(t.command("Close", "").unwrap().contains("CLOSE IMMEDIATE"));
        row[0] = 2.into();
        assert!(Target::from_row(&row).is_none());
    }
}
