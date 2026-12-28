// TCREATEPLUGGABLEDATABASEFORM and TDBROWSERFORM snapshot / instance panes.
use super::*;
use crate::db::{OracleBackend, sql_identifier as ident, sql_literal};
use anyhow::{Context as _, Result, ensure};

const RAC: &str = "SELECT p.inst_id,i.instance_name,p.open_mode,p.dbid,p.name FROM gv$pdbs p JOIN gv$instance i ON i.inst_id=p.inst_id";
const SNAP: &str = "SELECT s.snapshot_name,s.snapshot_scn,s.previous_snapshot_scn,s.snapshot_time,p.dbid,p.name FROM dba_pdb_snapshots s JOIN v$pdbs p ON p.con_id=s.con_id";
type Rows = Vec<Vec<Value>>;
fn name(s: &str) -> Result<String> {
    let s = s.trim();
    ensure!(
        s.len() <= 30
            && s.starts_with(|c: char| c.is_ascii_alphabetic())
            && s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_$#".contains(&c))
            && !matches!(s.to_ascii_uppercase().as_str(), "PDB$SEED" | "CDB$ROOT"),
        "Use 1–30 characters starting with a letter."
    );
    Ok(ident(&s.to_ascii_uppercase()))
}
#[derive(Default, Clone, Copy, PartialEq)]
enum Source {
    #[default]
    Seed,
    Local,
    Xml,
    Link,
    Snapshot,
    Take,
    Delete,
    Instance,
}
use Source::*;
#[derive(Default, Clone)]
pub(super) struct Wizard {
    page: u8,
    source: Source,
    new_name: String,
    admin: String,
    roles: String,
    prefix: String,
    extra_paths: Vec<(String, String)>,
    password: String,
    xml: String,
    as_clone: bool,
    no_copy: bool,
    convert: bool,
    path_from: String,
    path_to: String,
    link: String,
    remote: String,
    dest: String,
    row: Vec<Value>,
    op: String,
    confirm: String,
}
fn text(row: &[Value], n: usize) -> Result<&str> {
    row.get(n)
        .and_then(Value::as_str)
        .filter(|v| !v.is_empty() && !v.chars().any(char::is_control))
        .context("Refresh the selected row.")
}
impl Wizard {
    fn open(source: Source, row: Vec<Value>, op: &str) -> Self {
        Self {
            page: match source {
                Seed => 1,
                Instance | Delete => 3,
                _ => 2,
            },
            row,
            op: op.into(),
            source,
            ..Self::default()
        }
    }
    fn confirmation(&self) -> &str {
        match self.source {
            Delete => text(&self.row, 0).unwrap_or_default(),
            Instance => text(&self.row, 4).unwrap_or_default(),
            _ => self.new_name.trim(),
        }
    }
    fn sql(&self, target: Option<&Target>, preview: bool) -> Result<String> {
        let pdb = || {
            target
                .map(|t| ident(&t.name))
                .context("Select the source PDB.")
        };
        let snapshot = || text(&self.row, 0).map(ident);
        match self.source {
            Take => {
                return Ok(format!(
                    "ALTER PLUGGABLE DATABASE {} SNAPSHOT {}",
                    pdb()?,
                    name(&self.new_name)?
                ));
            }
            Delete => {
                return Ok(format!(
                    "ALTER PLUGGABLE DATABASE {} DROP SNAPSHOT {}",
                    pdb()?,
                    snapshot()?
                ));
            }
            Instance => {
                let instance = sql_literal(&Value::from(text(&self.row, 1)?));
                let t = Target {
                    name: text(&self.row, 4)?.into(),
                    dbid: self
                        .row
                        .get(3)
                        .and_then(Value::as_u64)
                        .context("Missing DBID")?,
                    mode: text(&self.row, 2)?.into(),
                };
                ensure!(
                    target.is_some_and(|s| s.dbid == t.dbid && s.name == t.name)
                        && matches!(
                            self.op.as_str(),
                            "Open" | "Open read only" | "Close" | "Save State" | "Discard State"
                        ),
                    "Invalid instance selection."
                );
                let base = t
                    .command(&self.op, "")
                    .context("Unavailable in this mode.")?;
                return Ok(format!("{base} INSTANCES = ({instance})"));
            }
            _ => {}
        }
        let new = name(&self.new_name)?;
        let mut sql = format!("CREATE PLUGGABLE DATABASE {new} ");
        let path = |s: &str| -> Result<String> {
            ensure!(
                !s.is_empty() && !s.chars().any(char::is_control),
                "Specify a valid server path."
            );
            Ok(sql_literal(&Value::from(s)))
        };
        let clause = match self.source {
            Seed => {
                let pw = &self.password;
                ensure!(
                    !pw.trim().is_empty()
                        && pw.len() <= 30
                        && !pw.contains('"')
                        && !pw.chars().any(char::is_control),
                    "Enter an admin password (up to 30 bytes, no double quotes)."
                );
                format!(
                    "ADMIN USER {} IDENTIFIED BY {}",
                    name(&self.admin)?,
                    if preview {
                        "[hidden]".into()
                    } else {
                        ident(pw)
                    }
                )
            }
            Local => format!("FROM {}", pdb()?),
            Snapshot => format!("FROM {} USING SNAPSHOT {}", pdb()?, snapshot()?),
            Xml => {
                ensure!(
                    self.xml.to_ascii_lowercase().ends_with(".xml"),
                    "Select a server XML descriptor."
                );
                let mode = if self.no_copy { "NOCOPY" } else { "COPY" };
                ensure!(
                    !self.no_copy || (!self.convert && self.dest.is_empty() && !self.as_clone),
                    "NOCOPY must use the original files."
                );
                let prefix = if self.as_clone { "AS CLONE " } else { "" };
                format!("{prefix}USING {} {mode}", path(&self.xml)?)
            }
            Link => {
                let link = self.link.trim();
                ensure!(
                    link.len() <= 128
                        && link.split('.').all(|p| !p.is_empty()
                            && p.bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b"_$#".contains(&b)))
                        && link.as_bytes()[0].is_ascii_alphabetic(),
                    "Enter a database link name with an optional domain."
                );
                format!(
                    "FROM {}@{}",
                    name(&self.remote)?,
                    ident(&link.to_ascii_uppercase())
                )
            }
            _ => unreachable!(),
        };
        sql.push_str(&clause);
        if self.source == Seed && !self.roles.trim().is_empty() {
            let mut roles = std::collections::BTreeSet::new();
            for role in self.roles.split(',') {
                ensure!(
                    roles.insert(name(role)?),
                    "Specify each administrator role once."
                );
            }
            sql.push_str(&format!(
                " ROLES = ({})",
                roles.into_iter().collect::<Vec<_>>().join(", ")
            ));
        }
        if !self.prefix.trim().is_empty() {
            sql.push_str(&format!(" PATH_PREFIX = {}", path(&self.prefix)?));
        }
        if self.convert {
            ensure!(
                self.dest.is_empty()
                    && self.path_from.trim() != self.path_to.trim()
                    && !self.path_from.trim().is_empty()
                    && !self.path_to.trim().is_empty(),
                "Choose different source and destination paths."
            );
            let mut pairs = Vec::new();
            let mut seen = Vec::<&str>::new();
            for (a, b) in std::iter::once((&self.path_from, &self.path_to))
                .chain(self.extra_paths.iter().map(|(a, b)| (a, b)))
            {
                ensure!(
                    !a.trim().is_empty() && !b.trim().is_empty() && a.trim() != b.trim(),
                    "Enter two different paths per conversion."
                );
                ensure!(
                    seen.iter()
                        .all(|v| !v.contains(a.as_str()) && !a.contains(v)),
                    "Source paths overlap. Choose distinct prefixes."
                );
                seen.push(a);
                pairs.extend([path(a)?, path(b)?]);
            }
            sql.push_str(&format!(" FILE_NAME_CONVERT = ({})", pairs.join(", ")));
        } else if !self.dest.is_empty() {
            sql.push_str(&format!(" CREATE_FILE_DEST = {}", path(&self.dest)?));
        }
        Ok(sql)
    }
    pub(super) async fn apply(
        &self,
        db: &dyn OracleBackend,
        target: Option<&Target>,
    ) -> Result<String> {
        let sql = self.sql(target, false)?;
        ensure!(
            !self.confirm.is_empty() && self.confirm == self.confirmation(),
            "Confirm the object name."
        );
        let data = db.execute_statement(QUERY, 4096).await?;
        ensure!(
            data.rows
                .iter()
                .any(|r| text(r, 6).ok() == Some("CDB$ROOT")),
            "Connect to CDB$ROOT."
        );
        if matches!(self.source, Local | Snapshot | Take | Delete | Instance) {
            ensure!(
                target.is_some()
                    && data
                        .rows
                        .iter()
                        .any(|r| Target::from_row(r).as_ref() == target),
                "Source changed. Refresh before retrying."
            );
        }
        if matches!(self.source, Snapshot | Delete | Instance) {
            let instance = self.source == Instance;
            let rows = details(db, target.context("Select a PDB.")?, instance).await?;
            ensure!(
                rows.contains(&self.row),
                "The snapshot or instance changed. Refresh before retrying."
            );
        }
        if self.source == Seed {
            if let Err(err) = db.execute_statement(&sql, 1).await {
                let msg = err.to_string().replace(&self.password, "[hidden]");
                let code = msg
                    .split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
                    .find(|s| {
                        s.starts_with("ORA-")
                            && s.len() == 9
                            && s[4..].bytes().all(|b| b.is_ascii_digit())
                    })
                    .unwrap_or("Oracle error");
                if code == "ORA-65016" {
                    anyhow::bail!(
                        "ORA-65016 creating PDB. Set a server file destination or map source paths, then refresh before retrying."
                    );
                }
                anyhow::bail!("{code} creating PDB. Check the server and refresh before retrying.");
            }
        } else {
            crate::db::monitor::traced(&sql, db.execute_statement(&sql, 1)).await?;
        }
        Ok(format!(
            "Applied {}. Refresh snapshots and instance state as needed.",
            self.confirm
        ))
    }
    fn render(&mut self, ui: &mut egui::Ui, t: Option<&Target>) -> bool {
        let mut apply = false;
        ui.group(|ui| {
            ui.horizontal_wrapped(|ui| match self.page {
                1 => {
                    for (src, label) in [
                        (Seed, "From seed"),
                        (Local, "Local clone"),
                        (Xml, "Plug XML"),
                        (Link, "Clone via DB link"),
                    ] {
                        ui.add_enabled_ui(src != Local || t.is_some(), |ui| {
                            if ui.radio_value(&mut self.source, src, label).changed() {
                                self.password.clear();
                                self.roles.clear();
                                self.prefix.clear();
                                self.extra_paths.clear();
                                self.no_copy = false;
                                self.as_clone = false;
                                self.convert = false;
                                self.path_from.clear();
                                self.path_to.clear();
                                self.dest.clear();
                            }
                        });
                    }
                    if t.is_none() {
                        ui.weak("Select a PDB first to clone it.");
                    }
                }
                2 => {
                    if matches!(self.source, Local | Take | Snapshot)
                        && let Some(t) = t
                    {
                        ui.strong(&t.name);
                    }
                    ui.label(if self.source == Take {
                        "Snapshot name"
                    } else {
                        "New PDB"
                    });
                    ui.add(theme::text_field(&mut self.new_name));
                    match self.source {
                        Seed => {
                            ui.add(theme::text_field(&mut self.admin).hint_text("Administrator"));
                            ui.label("Admin roles");
                            ui.add(
                                theme::text_field(&mut self.roles)
                                    .hint_text("Optional, comma separated"),
                            );
                            ui.add(
                                theme::text_field(&mut self.password)
                                    .password(true)
                                    .hint_text("Password"),
                            );
                        }
                        Xml => {
                            ui.add(theme::text_field(&mut self.xml).hint_text("Server XML path"));
                            if ui
                                .checkbox(&mut self.no_copy, "Use existing files (NOCOPY)")
                                .changed()
                            {
                                self.convert = false;
                                self.dest.clear();
                                self.as_clone = false;
                            }
                            if self.no_copy {
                                ui.strong("Oracle will use the original files in place.");
                            } else {
                                ui.checkbox(&mut self.as_clone, "Create as clone");
                            }
                        }
                        Link => {
                            ui.add(theme::text_field(&mut self.remote).hint_text("Source PDB"));
                            ui.add(theme::text_field(&mut self.link).hint_text("DB link"));
                        }
                        Snapshot => {
                            ui.label(format!("Using {}", text(&self.row, 0).unwrap_or_default()));
                        }
                        _ => {}
                    }
                    if self.source != Take {
                        ui.label("Directory prefix");
                        ui.add(
                            theme::text_field(&mut self.prefix).hint_text("Optional server path"),
                        );
                    }
                    if self.source != Take && !self.no_copy {
                        if ui
                            .checkbox(&mut self.convert, "Convert file names")
                            .changed()
                        {
                            self.dest.clear();
                        }
                        if self.convert {
                            ui.add(
                                theme::text_field(&mut self.path_from)
                                    .hint_text("Source path prefix"),
                            );
                            ui.add(
                                theme::text_field(&mut self.path_to)
                                    .hint_text("Destination path prefix"),
                            );
                            let mut remove = None;
                            for (i, (a, b)) in self.extra_paths.iter_mut().enumerate() {
                                ui.push_id(i, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.add(
                                            theme::text_field(a).hint_text("Source path prefix"),
                                        );
                                        ui.add(
                                            theme::text_field(b)
                                                .hint_text("Destination path prefix"),
                                        );
                                        if ui.button("Remove").clicked() {
                                            remove = Some(i)
                                        }
                                    });
                                });
                            }
                            if let Some(i) = remove {
                                self.extra_paths.remove(i);
                            }
                            if ui.button("Add path pair").clicked() {
                                self.extra_paths.push(Default::default())
                            }
                        } else {
                            ui.add(
                                theme::text_field(&mut self.dest)
                                    .hint_text("File destination (blank for OMF)"),
                            );
                        }
                    }
                }
                _ => match self.sql(t, true) {
                    Ok(preview) => {
                        ui.code(preview);
                        ui.label("DDL commits pending transactions.");
                        if self.op == "Close" {
                            ui.strong("Closing disconnects users.");
                        }
                        if self.source == Delete {
                            ui.strong("Dropping a snapshot cannot be undone.");
                        }
                        let hint = format!("Type {} to confirm", self.confirmation());
                        ui.add(theme::text_field(&mut self.confirm).hint_text(hint));
                        let ready = !self.confirm.is_empty() && self.confirm == self.confirmation();
                        apply = ui.add_enabled(ready, egui::Button::new("Start")).clicked();
                    }
                    Err(e) => {
                        theme::error_banner(ui, e.to_string());
                    }
                },
            });
            ui.horizontal_wrapped(|ui| {
                let back = self.page > 1
                    && !matches!(self.source, Instance | Delete)
                    && (self.page == 3 || !matches!(self.source, Snapshot | Take));
                if back && ui.button("Back").clicked() {
                    self.page -= 1;
                    self.confirm.clear();
                }
                if self.page < 3 {
                    let valid = self.page == 1 || self.sql(t, true).is_ok();
                    if ui.add_enabled(valid, egui::Button::new("Next")).clicked() {
                        self.page += 1;
                    }
                    if !valid && let Err(e) = self.sql(t, true) {
                        ui.weak(e.to_string());
                    }
                }
                if ui.button("Cancel").clicked() {
                    *self = Self::default();
                }
            });
        });
        apply
    }
}
pub(super) async fn details(db: &dyn OracleBackend, t: &Target, instance: bool) -> Result<Rows> {
    let sql = format!(
        "{} WHERE p.dbid={} ORDER BY 1",
        if instance { RAC } else { SNAP },
        t.dbid
    );
    Ok(db.execute_statement(&sql, 4096).await?.rows)
}
#[derive(Default)]
pub(super) struct Panel {
    wizard: Wizard,
    pub(super) read: Task<Rows>,
    data: Option<Rows>,
    instances: bool,
}
fn btn(ui: &mut egui::Ui, model: voad_icons::Icon, label: &str) -> bool {
    voad_icons::icon_text_btn(ui, model, label, false).clicked()
}
pub(super) enum Action {
    Read(bool),
    Apply(Box<Wizard>),
    None,
}
impl Panel {
    pub(super) fn render(
        &mut self,
        ui: &mut egui::Ui,
        t: Option<&Target>,
        writable: bool,
    ) -> Action {
        let mut action = Action::None;
        if self.wizard.page != 0 {
            if self.wizard.render(ui, t) && writable {
                let submission = self.wizard.clone();
                self.wizard.confirm.clear();
                self.wizard.password.clear();
                if !matches!(self.wizard.source, Instance | Delete) {
                    self.wizard.page = 2;
                }
                return Action::Apply(Box::new(submission));
            }
            return action;
        }
        if let Some(rows) = self.read.poll(ui) {
            self.data = Some(rows);
        }
        ui.horizontal_wrapped(|ui| {
            if writable && btn(ui, voad_icons::ADD_PDB, "Create PDB…") {
                self.wizard = Wizard::open(Seed, vec![], "");
            }
            if t.is_some() && !self.read.running() {
                for (inst, label) in [(false, "Snapshots"), (true, "Display all instances")] {
                    if ui.button(label).clicked() {
                        self.instances = inst;
                        self.data = None;
                        action = Action::Read(inst);
                    }
                }
                if writable && btn(ui, voad_icons::NEW_SNAPSHOT, "Create snapshot…") {
                    self.wizard = Wizard::open(Take, vec![], "");
                }
                if self.data.is_some() && ui.button("Hide details").clicked() {
                    self.data = None;
                }
            }
        });
        if let Some(rows) = &self.data {
            if rows.is_empty() {
                ui.weak("No matching entries.");
            }
            egui::ScrollArea::both()
                .id_salt("pdb-details")
                .max_height(ui.spacing().interact_size.y * 5.)
                .show(ui, |ui| {
                    egui::Grid::new("pdb-rows").striped(true).show(ui, |ui| {
                        let cols: &[&str] = if self.instances {
                            &["ID", "Instance", "Open mode"]
                        } else {
                            &["Snapshot", "SCN", "Previous SCN", "Created"]
                        };
                        for label in cols {
                            ui.strong(*label);
                        }
                        ui.end_row();
                        for row in rows {
                            for v in row.iter().take(cols.len()) {
                                ui.label(
                                    v.as_str()
                                        .map(str::to_owned)
                                        .unwrap_or_else(|| v.to_string()),
                                );
                            }
                            if writable {
                                if self.instances {
                                    for op in [
                                        "Open",
                                        "Open read only",
                                        "Close",
                                        "Save State",
                                        "Discard State",
                                    ] {
                                        let w = Wizard::open(Instance, row.clone(), op);
                                        if ui
                                            .add_enabled(
                                                w.sql(t, true).is_ok(),
                                                egui::Button::new(op),
                                            )
                                            .clicked()
                                        {
                                            self.wizard = w;
                                        }
                                    }
                                } else {
                                    if btn(ui, voad_icons::ADD_PDB, "Create from snapshot…") {
                                        self.wizard = Wizard::open(Snapshot, row.clone(), "");
                                    }
                                    if btn(ui, voad_icons::DROP_SNAPSHOT, "Drop snapshot…") {
                                        self.wizard = Wizard::open(Delete, row.clone(), "");
                                    }
                                }
                            }
                            ui.end_row();
                        }
                    });
                });
        }
        action
    }
    pub(super) fn active(&self) -> bool {
        self.wizard.page != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pdb56_multiple_paths_and_roles() -> Result<()> {
        let mut w = Wizard {
            admin: "lead".into(),
            password: "Something42".into(),
            new_name: "DEV".into(),
            roles: "connect, resource".into(),
            prefix: "/data/o'neil".into(),
            convert: true,
            path_from: "/seed/".into(),
            path_to: "/dev/".into(),
            extra_paths: vec![("/data2/".into(), "/dev2/".into())],
            ..Default::default()
        };
        let p = w.sql(None, true)?;
        assert!(
            !p.contains("Something42")
                && p.contains("ROLES = (\"CONNECT\", \"RESOURCE\")")
                && p.contains("o''neil")
                && p.contains("'/data2/', '/dev2/'")
        );
        w.roles = "test,TEST".into();
        assert!(w.sql(None, false).is_err());
        w.roles.clear();
        w.extra_paths[0].0 = "/seed/db".into();
        assert!(w.sql(None, true).is_err());
        Ok(())
    }
    #[test]
    fn wizard52_back_cancel_and_confirmation() {
        let ctx = egui::Context::default();
        for dark in [false, true] {
            theme::apply_theme(&ctx, dark);
            let mut w = Wizard::open(Seed, vec![], "");
            let frame = |w: &mut Wizard, events| {
                let mut submit = false;
                let mut result = ctx.run_ui(
                    egui::RawInput {
                        events,
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(680., 480.),
                        )),
                        ..Default::default()
                    },
                    |ui| {
                        submit |= w.render(ui, None);
                    },
                );
                result.textures_delta.clear();
                let mut positions = std::collections::BTreeMap::new();
                for shape in result.shapes {
                    if let egui::Shape::Text(text) = shape.shape {
                        let label = text.galley.text();
                        assert!(!label.contains("test_password52"));
                        positions.insert(label.to_string(), text.visual_bounding_rect().center());
                    }
                }
                (submit, positions)
            };
            let click = |w: &mut Wizard, label: &str| {
                let pos = frame(w, vec![]).1[label];
                frame(w, vec![egui::Event::PointerMoved(pos)]);
                let mut start = false;
                for pressed in [true, false] {
                    start |= frame(
                        w,
                        vec![egui::Event::PointerButton {
                            pos,
                            pressed,
                            button: egui::PointerButton::Primary,
                            modifiers: egui::Modifiers::NONE,
                        }],
                    )
                    .0;
                }
                start
            };
            click(&mut w, "Next");
            assert_eq!(w.page, 2);
            click(&mut w, "Next");
            assert_eq!(w.page, 2);
            w.admin = "ADMIN52".into();
            w.password = "test_password52".into();
            w.new_name = "DEMO52".into();
            click(&mut w, "Next");
            assert_eq!(w.page, 3);
            assert!(!click(&mut w, "Start"));
            w.confirm = "DEMO52".into();
            click(&mut w, "Back");
            assert!(w.confirm.is_empty());
            assert_eq!(w.page, 2);
            click(&mut w, "Next");
            w.confirm = "DEMO52".into();
            assert!(click(&mut w, "Start"));
            click(&mut w, "Cancel");
            assert!(w.password.is_empty());
            assert_eq!(w.page, 0);
        }
    }

    #[test]
    fn file_modes_and_rac54() {
        let mut w = Wizard::open(Xml, vec![], "");
        w.new_name = "QA54".into();
        w.xml = "/db/base.xml".into();
        w.as_clone = true;
        w.convert = true;
        assert!(w.sql(None, true).is_err());
        w.path_from = "/src/".into();
        w.path_to = "/o'neil/".into();
        assert!(w.sql(None, true).unwrap().ends_with(
            "AS CLONE USING '/db/base.xml' COPY FILE_NAME_CONVERT = ('/src/', '/o''neil/')"
        ));
        w.no_copy = true;
        assert!(w.sql(None, true).is_err());
        w.as_clone = false;
        w.convert = false;
        assert!(w.sql(None, true).unwrap().ends_with(" NOCOPY"));
        let mut link = Wizard::open(Link, vec![], "");
        link.new_name = "QA54".into();
        link.remote = "PDB1".into();
        link.link = "read.example.org".into();
        assert!(
            link.sql(None, true)
                .unwrap()
                .ends_with(r#"@"READ.EXAMPLE.ORG""#)
        );
        for bad in ["", ".bad", "a..b", "x'", "a;drop"] {
            link.link = bad.into();
            assert!(link.sql(None, true).is_err());
        }
        let t = Target {
            name: "QA54".into(),
            dbid: 5,
            mode: "READ WRITE".into(),
        };
        let row = vec![
            2.into(),
            "ORCL2".into(),
            "MOUNTED".into(),
            5.into(),
            "QA54".into(),
        ];
        let inst = Wizard::open(Instance, row, "Open read only");
        assert!(
            inst.sql(Some(&t), true)
                .unwrap()
                .ends_with("OPEN READ ONLY INSTANCES = ('ORCL2')")
        );
        assert!(inst.sql(Some(&Target { dbid: 7, ..t }), true).is_err());
    }
    #[test]
    fn wizard52_source_and_password() {
        let mut w = Wizard {
            new_name: "demo".into(),
            admin: "test".into(),
            password: "Axx'19_".into(),
            ..Default::default()
        };
        assert!(!w.sql(None, true).unwrap().contains(&w.password));
        assert!(crate::db::monitor::sensitive(&w.sql(None, false).unwrap()));
        w.new_name = "x;drop".into();
        assert!(w.sql(None, true).is_err());
        w.new_name = "NEW_DB".into();
        w.source = Local;
        assert!(w.sql(None, true).is_err());
        w.source = Xml;
        w.xml = "/db/x'y.xml".into();
        assert!(w.sql(None, true).unwrap().contains("x''y.xml"));
        w.source = Link;
        w.link = "remote".into();
        w.remote = "src".into();
        assert!(
            w.sql(None, true)
                .unwrap()
                .ends_with("FROM \"SRC\"@\"REMOTE\"")
        );
        w.source = Snapshot;
        w.row = vec!["PREVIOUS".into()];
        let t = Target {
            name: "SRC".into(),
            dbid: 3,
            mode: "READ WRITE".into(),
        };
        assert!(
            w.sql(Some(&t), true)
                .unwrap()
                .ends_with("USING SNAPSHOT \"PREVIOUS\"")
        );
    }
    #[tokio::test]
    #[ignore = "Temporary local XE 52 only, creates VOADP52"]
    async fn oracle_pdb52() -> Result<()> {
        let (app, _) = crate::native_ui::tests::make_app();
        let mut req = crate::native_ui::tests::oracle_request()?;
        ensure!(
            req.host == "127.0.0.1" && req.port == 11548 && req.user == "VOAD_QA",
            "Local fixture only"
        );
        req.service_name = "XE".into();
        req.user = "SYSTEM".into();
        req.password = std::env::var("VOAD_MENU_ORACLE_PASSWORD")?;
        req.read_only = false;
        let id = app.sessions.connect(req).await?.session_id;
        let live = app.sessions.get(&id).await?;
        let db = live.backend.as_ref();
        let rows = db.execute_statement(QUERY, 4096).await?.rows;
        let existing = rows
            .iter()
            .filter_map(|r| Target::from_row(r))
            .find(|s| s.name == "XEPDB1")
            .context("XEPDB1")?;
        assert!(!details(db, &existing, true).await?.is_empty());
        details(db, &existing, false).await?;
        let mut w = Wizard {
            new_name: "VOADP52".into(),
            admin: "TESTADMIN".into(),
            roles: "CONNECT".into(),
            password: format!("Qa{}x", std::process::id()),
            ..Default::default()
        };
        assert!(w.apply(db, None).await.is_err());
        w.confirm = w.new_name.clone();
        w.apply(db, None).await?;
        let rows = db.execute_statement(QUERY, 4096).await?.rows;
        let t = rows
            .iter()
            .filter_map(|r| Target::from_row(r))
            .find(|s| s.name == "VOADP52")
            .context("new PDB missing")?;
        assert_eq!(t.mode, "MOUNTED");
        let mut open = Wizard::open(Instance, details(db, &t, true).await?.remove(0), "Open");
        open.confirm = t.name.clone();
        if let Err(error) = open.apply(db, Some(&t)).await {
            ensure!(
                error.to_string().contains("ORA-01031"),
                "Unexpected instance error {error}"
            );
            assert_eq!(text(&details(db, &t, true).await?[0], 2)?, "MOUNTED");
            eprintln!("Open denied by XE for SYSTEM. Check open/save/close separately as SYSDBA.");
            return Ok(());
        }
        assert!(open.apply(db, Some(&t)).await.is_err());
        assert_eq!(text(&details(db, &t, true).await?[0], 2)?, "READ WRITE");
        let rows = db.execute_statement(QUERY, 4096).await?.rows;
        let t = rows
            .iter()
            .filter_map(|r| Target::from_row(r))
            .find(|s| s.name == "VOADP52")
            .context("PDB missing")?;
        let mut take = Wizard::open(Take, vec![], "");
        take.new_name = "SNAP52".into();
        take.confirm = take.new_name.clone();
        match take.apply(db, Some(&t)).await {
            Ok(_) => {
                let snaps = details(db, &t, false).await?;
                ensure!(
                    snaps.iter().any(|r| text(r, 0).ok() == Some("SNAP52")),
                    "Snapshot missing"
                );
            }
            Err(e) => {
                ensure!(
                    e.to_string().contains("ORA-12754"),
                    "Unexpected snapshot error {e}"
                );
                ensure!(
                    details(db, &t, false).await?.is_empty(),
                    "Unexpected snapshot"
                );
            }
        }
        for op in ["Save State", "Close"] {
            let mut change = Wizard::open(Instance, details(db, &t, true).await?.remove(0), op);
            change.confirm = t.name.clone();
            change.apply(db, Some(&t)).await?;
        }
        assert_eq!(text(&details(db, &t, true).await?[0], 2)?, "MOUNTED");
        Ok(())
    }
}
