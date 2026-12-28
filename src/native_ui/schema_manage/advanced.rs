use super::*;
use std::sync::{Mutex, mpsc};

#[derive(Default)]
pub(super) struct Extra {
    pub xml: String,
    pub import: bool,
    path: String,
    loading: Option<Mutex<mpsc::Receiver<Result<String, String>>>>,
    error: String,
    pub datafiles: Vec<(String, String, bool)>,
    pub arguments: Vec<(String, String)>,
    pub levels: Vec<(String, String)>,
    pub measures: Vec<(String, String)>,
    pub aggregate: String,
    pub groups: Vec<(String, String)>,
    pub event: bool,
    pub queue: String,
    pub condition: String,
    pub class: String,
    pub comments: String,
    pub step: usize,
    pub force: bool,
    pub seconds: bool,
    pub default_duration: bool,
    pub description: String,
    pub category: String,
    pub rename: String,
    pub job_priority: String,
    pub max_runs: String,
    pub max_failures: String,
    pub auto_drop: bool,
    pub restartable: bool,
    pub stop_on_close: bool,
    pub program: String,
    pub schedule: String,
    pub enabled: bool,
    pub attributes: Vec<(String, String)>,
}

fn edit(ui: &mut egui::Ui, label: &str, value: &mut String) {
    ui.horizontal_wrapped(|ui| {
        ui.label(label);
        ui.add(theme::text_field(value));
    });
}
fn pairs(ui: &mut egui::Ui, items: &mut Vec<(String, String)>, add: &str, left: &str, right: &str) {
    let mut remove = None;
    for (i, (a, b)) in items.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(left);
                ui.add(theme::text_field(a).desired_width(128.));
                if !right.is_empty() {
                    ui.label(right);
                    ui.add(theme::text_field(b).desired_width(135.));
                }
                if ui.small_button("Remove").clicked() {
                    remove = Some(i);
                }
            });
        });
    }
    if let Some(i) = remove {
        items.remove(i);
    }
    if ui.button(add).clicked() {
        items.push(Default::default());
    }
}
impl Extra {
    fn file(&mut self, ui: &mut egui::Ui) {
        edit(ui, "Local XSD path", &mut self.path);
        if ui
            .add_enabled(
                self.loading.is_none() && !self.path.trim().is_empty(),
                egui::Button::new("Read XSD"),
            )
            .clicked()
        {
            let path = self.path.clone();
            let ctx = ui.ctx().clone();
            let (tx, rx) = mpsc::channel();
            self.loading = Some(Mutex::new(rx));
            self.xml.clear();
            self.error.clear();
            std::thread::spawn(move || {
                let result = (|| {
                    let meta = std::fs::metadata(&path).map_err(|e| e.to_string())?;
                    if !meta.is_file() || meta.len() > 1_000_000 {
                        return Err("Choose a UTF-8 XSD file up to 1 MB.".into());
                    }
                    std::fs::read_to_string(path).map_err(|e| e.to_string())
                })();
                let _ = tx.send(result);
                ctx.request_repaint();
            });
        }
        if let Some(rx) = &self.loading {
            let result = rx.lock().unwrap().try_recv();
            match result {
                Ok(res) => {
                    self.loading = None;
                    match res {
                        Ok(text) => self.xml = text,
                        Err(e) => self.error = e,
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ui.spinner();
                }
                Err(_) => {
                    self.loading = None;
                    self.error = "File reader stopped.".into();
                }
            }
        }
        if !self.error.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &self.error);
        }
        ui.label(
            "Paste or read a self-contained XSD. External schema references and DTDs are disabled.",
        );
        ui.add_enabled(
            self.loading.is_none(),
            egui::TextEdit::multiline(&mut self.xml)
                .code_editor()
                .desired_rows(6),
        );
    }
}

impl Dialog {
    pub(super) fn wizard(&self) -> bool {
        self.create
            && matches!(
                self.kind.as_str(),
                "SCHEDULE" | "SCHEDULER JOB" | "PROGRAM" | "WINDOW"
            )
    }
    pub(super) fn extra_ui(&mut self, ui: &mut egui::Ui) {
        let e = &mut self.extra;
        match self.kind.as_str() {
            "TRANSFORM" if !self.create => {
                pairs(
                    ui,
                    &mut e.attributes,
                    "Add mapping",
                    "Target attribute",
                    "Source expression",
                );
                ui.weak("All target names are checked before the first change. If Oracle rejects a later expression, review earlier changes before retrying.");
            }
            "TABLESPACE" if !self.create => {
                ui.label("Select an existing file to resize it. Shrinking can fail if allocated extents cross the new limit.");
                if !e.datafiles.is_empty() {
                    egui::ComboBox::from_id_salt("datafiles")
                        .selected_text("Existing datafiles")
                        .show_ui(ui, |ui| {
                            for (path, size, temporary) in &e.datafiles {
                                if ui
                                    .selectable_label(
                                        self.values[1] == *path,
                                        format!("{path} · {size} bytes"),
                                    )
                                    .clicked()
                                {
                                    self.values[0] = if *temporary {
                                        "Resize tempfile"
                                    } else {
                                        "Resize datafile"
                                    }
                                    .into();
                                    self.values[1].clone_from(path);
                                    self.values[2] = size
                                        .parse::<u64>()
                                        .map(|n| n.div_ceil(1048576).to_string())
                                        .unwrap_or_default();
                                }
                            }
                        });
                }
            }
            "XML SCHEMA" if self.create => {
                ui.checkbox(&mut e.import, "Import XSD");
                if e.import {
                    e.file(ui);
                }
            }
            "XML SCHEMA" => {
                ui.label("Supply an Oracle XDiff document for in-place schema evolution.");
            }
            "WINDOW" if !self.create => {
                ui.checkbox(&mut e.force, "Force reopening an active window");
                ui.checkbox(
                    &mut e.default_duration,
                    "Use the window’s configured duration",
                );
                if !e.default_duration {
                    ui.horizontal_wrapped(|ui| {
                        for (label, n) in [
                            ("1 second", 0),
                            ("1 minute", 1),
                            ("1 hour", 60),
                            ("1 day", 1440),
                        ] {
                            if ui.selectable_label(e.seconds && n == 0, label).clicked() {
                                e.seconds = n == 0;
                                self.values[0] = n.max(1).to_string();
                            }
                        }
                    });
                }
            }
            "SQL PROFILE" if !self.create => {
                ui.label("Leave unchanged fields blank. If Oracle rejects a later change, review earlier changes before retrying.");
                edit(ui, "New name", &mut e.rename);
                edit(ui, "Description", &mut e.description);
                edit(ui, "Category", &mut e.category);
                ui.checkbox(
                    &mut self.licensed,
                    "I have Oracle Tuning Pack rights for this database",
                );
            }
            "EDITION" => {
                ui.label(
                    "Making an edition unusable is irreversible. Type the edition name to confirm.",
                );
            }
            "DATABASE LINK" => {
                ui.label("Enter the existing fixed remote user. Only the password changes.");
            }
            "RESOURCE PLAN" if self.create => {
                ui.label("Remaining CPU share goes to OTHER_GROUPS.");
                pairs(
                    ui,
                    &mut e.groups,
                    "Add directive",
                    "Consumer group",
                    "Share (%)",
                );
            }
            "HIERARCHY" => pairs(ui, &mut e.levels, "Add parent level", "Level", ""),
            "ATTRIBUTE DIMENSION" => {
                pairs(ui, &mut e.levels, "Add parent level", "Level", "Key");
                pairs(
                    ui,
                    &mut e.attributes,
                    "Add descriptive attribute",
                    "Column",
                    "Determined by level",
                );
            }
            "ANALYTIC VIEW" => {
                egui::ComboBox::from_id_salt("agg")
                    .selected_text(if e.aggregate.is_empty() {
                        "Default"
                    } else {
                        &e.aggregate
                    })
                    .show_ui(ui, |ui| {
                        for v in ["", "SUM", "MIN", "MAX", "AVG", "COUNT"] {
                            ui.selectable_value(
                                &mut e.aggregate,
                                v.into(),
                                if v.is_empty() { "Default" } else { v },
                            );
                        }
                    });
                pairs(
                    ui,
                    &mut e.measures,
                    "Add calculated measure",
                    "Alias",
                    "Expression",
                );
            }
            "SCHEDULE" | "SCHEDULER JOB" if self.create => {
                if self.kind == "SCHEDULER JOB" {
                    edit(ui, "Use an existing program (optional)", &mut e.program);
                    if !e.program.is_empty() || !e.arguments.is_empty() {
                        pairs(
                            ui,
                            &mut e.arguments,
                            "Add program argument",
                            "Position",
                            "Value",
                        );
                        if e.program.is_empty() {
                            ui.weak("Select an existing program or remove its arguments.");
                        }
                    }
                    edit(ui, "Use an existing schedule (optional)", &mut e.schedule);
                    if !e.schedule.is_empty() {
                        e.event = false;
                    }
                }
                if e.schedule.is_empty() {
                    ui.checkbox(&mut e.event, "Start on a queue event");
                }
                if e.event {
                    edit(ui, "Queue name", &mut e.queue);
                    edit(ui, "Event condition", &mut e.condition);
                }
                if self.kind == "SCHEDULER JOB" {
                    edit(ui, "Job class (optional)", &mut e.class);
                    ui.collapsing("Limits and restart", |ui| {
                        edit(ui, "Priority (1–5)", &mut e.job_priority);
                        edit(ui, "Maximum runs", &mut e.max_runs);
                        edit(ui, "Maximum failures", &mut e.max_failures);
                        ui.checkbox(&mut e.restartable, "Restartable");
                        ui.checkbox(&mut e.stop_on_close, "Stop on window close");
                        ui.checkbox(&mut e.auto_drop, "Auto drop");
                    });
                    ui.checkbox(&mut e.enabled, "Enable after creation");
                    ui.label("Oracle saves job settings separately. Check the job before retrying a failed change.");
                }
                edit(ui, "Comments (optional)", &mut e.comments);
            }
            _ => {}
        }
    }

    pub(super) fn analytic(&self) -> Option<String> {
        let v = &self.values;
        if !v.iter().all(|s| valid(s)) {
            return None;
        }
        let i = |n: usize| ident(&v[n]);
        let local = |n| format!("{}.{}", ident(&self.owner), i(n));
        let verb = if self.create {
            "CREATE"
        } else {
            "CREATE OR REPLACE"
        };
        let header = format!(
            "{verb} {} {}.{}",
            self.kind,
            ident(&self.owner),
            ident(&self.name)
        );
        let e = &self.extra;
        let mut names = std::collections::HashSet::new();
        let mut levels = Vec::new();
        let mut keys = Vec::new();
        if self.kind != "ANALYTIC VIEW" {
            let dim = self.kind == "ATTRIBUTE DIMENSION";
            levels.extend(if dim { [i(3), i(4)] } else { [i(1), i(2)] });
            if dim {
                keys.extend([i(1), i(2)]);
            }
            for (level, key) in &e.levels {
                if !valid(level) || dim && !valid(key) {
                    return None;
                }
                levels.push(ident(level));
                if dim {
                    keys.push(ident(key));
                }
            }
            if !levels.iter().all(|l| names.insert(l.clone())) {
                return None;
            }
        }
        Some(match self.kind.as_str() {
            "ATTRIBUTE DIMENSION" => {
                names.clear();
                if !keys.iter().all(|l| names.insert(l.clone())) {
                    return None;
                }
                let mut attrs = keys.clone();
                let mut determines = vec![Vec::new(); levels.len()];
                for (column, level) in &e.attributes {
                    if !valid(column) || !valid(level) || !names.insert(ident(column)) {
                        return None;
                    }
                    let idx = levels.iter().position(|l| *l == ident(level))?;
                    attrs.push(ident(column));
                    determines[idx].push(ident(column));
                }
                let mut ddl = format!(
                    "{header} USING {} ATTRIBUTES ({})",
                    local(0),
                    attrs.join(", ")
                );
                for (index, level) in levels.iter().enumerate() {
                    ddl.push_str(&format!(" LEVEL {level} KEY {}", keys[index]));
                    if let Some(next) = keys.get(index + 1) {
                        determines[index].push(next.clone());
                    }
                    if !determines[index].is_empty() {
                        ddl.push_str(&format!(" DETERMINES ({})", determines[index].join(", ")));
                    }
                }
                ddl
            }
            "HIERARCHY" => format!(
                "{header} USING {} ({})",
                local(0),
                levels.join(" CHILD OF ")
            ),
            "ANALYTIC VIEW" => {
                let mut measures = format!("{} FACT {}", i(5), i(6));
                if !e.aggregate.is_empty() {
                    if !["SUM", "AVG", "MIN", "MAX", "COUNT"].contains(&e.aggregate.as_str()) {
                        return None;
                    }
                    measures.push_str(&format!(" AGGREGATE BY {}", e.aggregate));
                }
                names.insert(v[5].clone());
                for (alias, expr) in &e.measures {
                    if !valid(alias)
                        || !names.insert(alias.clone())
                        || expr.trim().is_empty()
                        || expr.contains([';', '\0'])
                        || expr.contains("--")
                        || expr.contains("/*")
                    {
                        return None;
                    }
                    measures.push_str(&format!(", {} AS ({expr})", ident(alias)));
                }
                format!(
                    "{header} USING {} DIMENSION BY ({} KEY {} REFERENCES {} HIERARCHIES ({} DEFAULT)) MEASURES ({measures})",
                    local(0),
                    local(1),
                    i(2),
                    i(3),
                    local(4)
                )
            }
            _ => return None,
        })
    }

    pub(super) fn schedule_create(&self) -> Option<String> {
        let e = &self.extra;
        let obj = literal(&format!("{}.{}", ident(&self.owner), ident(&self.name)));
        let job = self.kind == "SCHEDULER JOB";
        let mut args = if job {
            let drop = if e.auto_drop { "TRUE" } else { "FALSE" };
            if !e.program.is_empty() {
                if !valid(&e.program) {
                    return None;
                }
                format!(
                    "CREATE_JOB(job_name=>{obj},program_name=>{},enabled=>FALSE,auto_drop=>{drop}",
                    literal(&format!("{}.{}", ident(&self.owner), ident(&e.program)))
                )
            } else {
                let action = &self.values[0];
                if action.trim().is_empty() || action.len() > 3000 || action.contains('\0') {
                    return None;
                }
                format!(
                    "CREATE_JOB(job_name=>{obj},job_type=>'PLSQL_BLOCK',job_action=>{},enabled=>FALSE,auto_drop=>{drop}",
                    literal(action)
                )
            }
        } else if e.event {
            format!("CREATE_EVENT_SCHEDULE(schedule_name=>{obj}")
        } else {
            format!("CREATE_SCHEDULE(schedule_name=>{obj}")
        };
        if job && !e.schedule.is_empty() {
            if e.event || !valid(&e.schedule) {
                return None;
            }
            args.push_str(&format!(
                ",schedule_name=>{}",
                literal(&format!("{}.{}", ident(&self.owner), ident(&e.schedule)))
            ));
        } else if e.event {
            if !valid(&e.queue) || e.condition.trim().is_empty() || e.condition.len() > 1000 {
                return None;
            }
            args.push_str(&format!(
                ",queue_spec=>{},event_condition=>{}",
                literal(&e.queue),
                literal(&e.condition)
            ));
        } else {
            let rule = self.values.last()?;
            if rule.trim().is_empty()
                || rule.len() > 1000
                || rule.contains(['\0', '\n'])
                || (!rule.to_uppercase().starts_with("FREQ=")
                    && !rule.to_uppercase().starts_with("INCLUDE=")
                    && !rule.to_uppercase().starts_with("SYSDATE")
                    && !rule.to_uppercase().starts_with("SYSTIMESTAMP"))
            {
                return None;
            }
            args.push_str(&format!(",repeat_interval=>{}", literal(rule)));
        }
        if job && !e.class.is_empty() {
            if !valid(&e.class) {
                return None;
            }
            args.push_str(&format!(",job_class=>{}", literal(&e.class)));
        }
        if !e.comments.is_empty() {
            args.push_str(&format!(",comments=>{}", literal(&e.comments)));
        }
        let mut sql = format!("BEGIN DBMS_SCHEDULER.{args});");
        if job {
            let mut positions = std::collections::BTreeSet::new();
            for (pos, value) in &e.arguments {
                let n = pos.trim().parse::<u16>().ok()?;
                if e.program.is_empty()
                    || n == 0
                    || n > 255
                    || !positions.insert(n)
                    || value.contains(char::from(0))
                    || value.is_empty()
                    || value.len() > 3000
                {
                    return None;
                }
                sql.push_str(&format!(
                    " DBMS_SCHEDULER.SET_JOB_ARGUMENT_VALUE({obj},{n},{});",
                    literal(value)
                ));
            }
            for (attr, value, max) in [
                ("job_priority", &e.job_priority, 5u32),
                ("max_runs", &e.max_runs, u32::MAX),
                ("max_failures", &e.max_failures, u32::MAX),
            ] {
                if !value.is_empty() {
                    let n = value.parse::<u32>().ok()?;
                    if n == 0 || n > max {
                        return None;
                    }
                    sql.push_str(&format!(
                        " DBMS_SCHEDULER.SET_ATTRIBUTE({obj},'{attr}',{n});"
                    ));
                }
            }
            for (attr, flag) in [
                ("restartable", e.restartable),
                ("stop_on_window_close", e.stop_on_close),
            ] {
                if flag {
                    sql.push_str(&format!(
                        " DBMS_SCHEDULER.SET_ATTRIBUTE({obj},'{attr}',TRUE);"
                    ));
                }
            }
            if e.enabled {
                sql.push_str(&format!(" DBMS_SCHEDULER.ENABLE({obj});"));
            }
        }
        Some(format!("{sql} END;"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn responsive_form_controls_and_negative_values() {
        for (width, theme) in [
            (680., egui::Visuals::light()),
            (1240., egui::Visuals::dark()),
        ] {
            let ctx = egui::Context::default();
            ctx.set_visuals(theme);
            let render = |d: &mut Dialog, events| {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(width, 480.),
                        )),
                        events,
                        ..Default::default()
                    },
                    |ui| d.extra_ui(ui),
                );
                out.textures_delta.clear();
                out.shapes
                    .into_iter()
                    .filter_map(|s| {
                        if let egui::Shape::Text(t) = s.shape {
                            Some((t.galley.text().to_owned(), t.pos + t.galley.size() * 0.5))
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<_>>()
            };
            for (kind, create, action) in [
                ("WINDOW", false, "1 second"),
                ("HIERARCHY", true, "Add parent level"),
                ("SCHEDULE", true, "Start on a queue event"),
                ("RESOURCE PLAN", true, "Add directive"),
                ("ATTRIBUTE DIMENSION", true, "Add descriptive attribute"),
            ] {
                let mut d = Dialog::new("QA", kind, "EXAMPLE", create);
                render(&mut d, vec![]);
                let (_, pos) = render(&mut d, vec![])
                    .into_iter()
                    .find(|(text, _)| text == action)
                    .expect("visible control");
                assert!(pos.x < width && pos.y < 480.);
                for pressed in [true, false] {
                    render(
                        &mut d,
                        vec![
                            egui::Event::PointerMoved(pos),
                            egui::Event::PointerButton {
                                pos,
                                pressed,
                                button: egui::PointerButton::Primary,
                                modifiers: egui::Modifiers::NONE,
                            },
                        ],
                    );
                }
                let e = &d.extra;
                match kind {
                    "WINDOW" => assert!(e.seconds),
                    "HIERARCHY" => assert_eq!(e.levels.len(), 1),
                    "SCHEDULE" => assert!(e.event),
                    "RESOURCE PLAN" => assert_eq!(e.groups.len(), 1),
                    _ => assert_eq!(e.attributes.len(), 1),
                }
                if kind != "WINDOW" {
                    assert!(d.sql().is_none());
                }
            }
        }
    }
}
