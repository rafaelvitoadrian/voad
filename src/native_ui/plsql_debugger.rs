use super::{AsyncMsg, VoadApp, WorkspaceMsg, editor_tools, theme};
use crate::db::debugger::{Breakpoint, Command, Event, Pause, Session, Step};
use eframe::egui;
use tokio::sync::{mpsc, oneshot};

#[derive(Default)]
pub(super) struct Debugger {
    pub(super) open: bool,
    editor: Option<usize>,
    commands: Option<mpsc::Sender<Command>>,
    stop: Option<oneshot::Sender<()>>,
    waiting: bool,
    paused: Option<Pause>,
    outcome: Option<Result<(), String>>,
    output: Vec<String>,
    owner: String,
    unit: String,
    line: u32,
    namespace: u8,
    breakpoint_id: u32,
    points: Vec<Breakpoint>,
    variable: String,
    assignment: String,
    frame: u32,
    parameter_dialog: bool,
    parameters: Vec<editor_tools::BindInput>,
    requested_panel: Option<&'static str>,
}

impl Debugger {
    fn send(&mut self, command: Command) {
        if self.waiting || self.paused.is_none() {
            return;
        }
        if let Some(tx) = &self.commands {
            if tx.try_send(command).is_ok() {
                self.waiting = true;
            } else {
                self.output
                    .push("Debugger command queue is unavailable.".into());
            }
        }
    }

    pub(super) fn receive(&mut self, editor: usize, event: Event) {
        if self.editor != Some(editor) {
            return;
        }
        match event {
            Event::Paused(pause) => {
                self.frame = pause.frame.filter(|frame| *frame > 0).unwrap_or(1);
                if let Some(owner) = &pause.owner {
                    self.owner.clone_from(owner);
                }
                if let Some(unit) = &pause.unit {
                    self.unit.clone_from(unit);
                }
                self.paused = Some(pause);
                self.waiting = false;
            }
            Event::Detail(detail) => self.output.push(detail),
            Event::BreakpointChanged(point, enabled) => {
                self.points.retain(|existing| existing != &point);
                if enabled {
                    self.points.push(point);
                }
            }
        }
    }

    pub(super) fn finish(&mut self, editor: usize, result: Result<(), String>) {
        if self.editor != Some(editor) {
            return;
        }
        self.commands = None;
        self.stop = None;
        self.waiting = false;
        self.paused = None;
        self.outcome = Some(result);
    }

    fn configure_parameters(&mut self, code: &str) {
        let mut next = editor_tools::bind_inputs(code);
        for input in &mut next {
            if let Some(saved) = self.parameters.iter().find(|old| old.name == input.name) {
                input.kind = saved.kind;
                input.text.clone_from(&saved.text);
            }
        }
        self.parameters = next;
        self.parameter_dialog = true;
    }

    fn stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
            self.waiting = true;
        }
    }
}

impl VoadApp {
    pub(super) fn debugger_shortcut(
        &mut self,
        ctx: &egui::Context,
        key: egui::Key,
        mods: egui::Modifiers,
    ) -> bool {
        if !ctx.input_mut(|input| input.consume_key(mods, key)) {
            return false;
        }
        use egui::{Key, Modifiers};
        let index = self.workspace.active_editor_idx;
        let tab = &self.workspace.editor_tabs[index];
        if !tab.kind.executable() {
            return false;
        }
        let editor = self.editor_id();
        let caret = editor_tools::caret_position(ctx, editor).unwrap_or(0);
        let code = &tab.sql;
        let state = &mut self.workspace.debugger;
        state.open = true;
        if mods == (Modifiers::CTRL | Modifiers::ALT) {
            match key {
                Key::B => state.requested_panel = Some("Breakpoints"),
                Key::C => {
                    state.requested_panel = Some("Watch and call stack");
                    state.send(Command::Backtrace);
                }
                Key::D => {
                    state.open = false;
                    let tab = &mut self.workspace.editor_tabs[index];
                    tab.bottom_tab = super::EditorBottomTab::DbmsOutput;
                    tab.tools.dbms_output_enabled = true;
                    tab.tools.results_pane = super::ResultsPane::Docked;
                    tab.tools.fullscreen = false;
                    tab.tools.fullscreen_grid = false;
                }
                Key::E | Key::W => state.requested_panel = Some("Watch and call stack"),
                _ => {}
            }
        } else if key == Key::F9 && mods == (Modifiers::CTRL | Modifiers::SHIFT) {
            state.configure_parameters(code);
        } else if key == Key::F5 && mods == Modifiers::CTRL {
            state.requested_panel = Some("Watch and call stack");
            let range = editor_tools::word_range(code, caret, false);
            if !range.is_empty() {
                state.variable = code[editor_tools::char_to_byte(code, range.start)
                    ..editor_tools::char_to_byte(code, range.end)]
                    .into();
                state.send(Command::Watch {
                    name: state.variable.clone(),
                    frame: state.frame,
                });
            }
        } else if (key, mods) == (Key::F12, Modifiers::NONE)
            || (key, mods) == (Key::F5, Modifiers::SHIFT)
        {
            state.requested_panel = Some("Breakpoints");
            if let Some(point) = source_point(code, caret, &self.workspace.editor_schema) {
                if key == Key::F12 && state.commands.is_some() {
                    state.send(Command::RunTo(point));
                } else if key == Key::F12 {
                    self.workspace.status_text =
                        "Start the debug run and pause before using Run to Cursor.".into();
                } else if state.commands.is_some() {
                    state.send(Command::ToggleBreakpoint(point));
                } else if let Some(existing) = state.points.iter().position(|other| other == &point)
                {
                    state.points.remove(existing);
                } else {
                    state.points.push(point);
                }
            } else {
                self.workspace.status_text =
                    "Open the source of a named Oracle program unit to place a breakpoint.".into();
            }
        } else {
            match (key, mods) {
                (Key::F11, Modifiers::NONE) if state.commands.is_none() => self.start_debugger(ctx),
                (Key::F11, Modifiers::NONE) => state.send(Command::Step(Step::Continue)),
                (Key::F7, Modifiers::SHIFT) => state.send(Command::Step(Step::Into)),
                (Key::F8, Modifiers::SHIFT) => state.send(Command::Step(Step::Over)),
                (Key::F10, Modifiers::SHIFT) => state.send(Command::Step(Step::Out)),
                _ => {}
            }
        }
        true
    }

    fn start_debugger(&mut self, ctx: &egui::Context) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        if self
            .active_session()
            .is_none_or(|session| session.read_only || session.is_sandbox)
        {
            return;
        }
        let tab = &self.workspace.editor_tabs[self.workspace.active_editor_idx];
        if !tab.kind.executable() || tab.sql.trim().is_empty() {
            return;
        }
        let (id, sql) = (tab.id, tab.sql.clone());
        let schema = self.workspace.editor_schema.clone();
        let state = &mut self.workspace.debugger;
        if state.commands.is_some() {
            return;
        }
        let expected = editor_tools::bind_inputs(&sql);
        if expected.iter().any(|input| {
            !state
                .parameters
                .iter()
                .any(|known| known.name == input.name)
        }) {
            state.configure_parameters(&sql);
            return;
        }
        let bindings = match editor_tools::bind_values(&sql, &state.parameters) {
            Ok(bindings) => bindings,
            Err(error) => {
                state.outcome = Some(Err(error.to_string()));
                return;
            }
        };
        state.editor = Some(id);
        state.paused = None;
        state.waiting = true;
        state.outcome = None;
        state.output.clear();
        let (command, commands) = mpsc::channel(1);
        let (hub, mut events) = mpsc::unbounded_channel();
        let (stop, stop_signal) = oneshot::channel();
        state.commands = Some(command);
        state.stop = Some(stop);
        let points = state.points.clone();
        let (sessions, tx, ctx) = (self.sessions.clone(), self.tx.clone(), ctx.clone());
        self.rt.spawn(async move {
            let result = async {
                let live = sessions.get(&sid).await?;
                let job = live.backend.debug_plsql(&sql, &schema, points, Session { bindings, commands, stop: stop_signal, events: hub });
                tokio::pin!(job);
                loop {
                    tokio::select! {
                        result = &mut job => return result,
                        Some(event) = events.recv() => {
                            let _ = tx.send(AsyncMsg::Workspace(sid.clone(), WorkspaceMsg::DebuggerEvent(id, event)));
                            ctx.request_repaint();
                        }
                    }
                }
            }.await.map_err(|error| format!("{error:#}"));
            while let Ok(event) = events.try_recv() {
                let _ = tx.send(AsyncMsg::Workspace(sid.clone(), WorkspaceMsg::DebuggerEvent(id, event)));
            }
            let _ = tx.send(AsyncMsg::Workspace(sid, WorkspaceMsg::DebuggerDone(id, result)));
            ctx.request_repaint();
        });
    }

    pub(super) fn render_debugger_window(&mut self, ctx: &egui::Context) {
        let writable = self
            .active_session()
            .is_some_and(|session| !session.read_only && !session.is_sandbox);
        let valid_document = self.workspace.view() == Some(super::ActiveView::Editor)
            && self
                .workspace
                .editor_tabs
                .get(self.workspace.active_editor_idx)
                .is_some_and(|tab| tab.kind.executable() && !tab.sql.trim().is_empty());
        let state = &mut self.workspace.debugger;
        if !state.open {
            return;
        }
        if state.parameter_dialog {
            let mut editing = true;
            let mut saved = false;
            crate::native_ui::design::window("Debugger Parameters")
                .id(egui::Id::unique("debugger-params"))
                .open(&mut editing)
                .show(ctx, |ui| {
                    if state.parameters.is_empty() {
                        ui.label("This block has no bind parameters.");
                    }
                    for input in &mut state.parameters {
                        ui.horizontal_wrapped(|ui| {
                            ui.monospace(format!(":{}", input.name));
                            ui.selectable_value(
                                &mut input.kind,
                                editor_tools::BindType::Text,
                                "Text",
                            );
                            ui.selectable_value(
                                &mut input.kind,
                                editor_tools::BindType::Number,
                                "Number",
                            );
                            ui.selectable_value(
                                &mut input.kind,
                                editor_tools::BindType::Null,
                                "NULL",
                            );
                            ui.add_enabled(
                                input.kind != editor_tools::BindType::Null,
                                theme::text_field(&mut input.text),
                            );
                        });
                    }
                    let result = state
                        .parameters
                        .iter()
                        .try_for_each(|input| input.value().map(|_| ()));
                    if let Err(error) = &result {
                        theme::error_banner(ui, error.to_string());
                    }
                    saved = ui
                        .add_enabled(result.is_ok(), egui::Button::new("Done"))
                        .clicked();
                });
            state.parameter_dialog = editing && !saved;
        }
        let mut open = true;
        let mut start = false;
        if state.owner.is_empty() {
            state.owner.clone_from(&self.workspace.editor_schema);
        }
        crate::native_ui::design::window("PL/SQL Debugger")
            .id(egui::Id::unique("plsql-debugger"))
            .open(&mut open)
            .default_size([610., 380.])
            .show(ctx, |ui| {
                let paused = state.paused.is_some() && !state.waiting;
                ui.horizontal_wrapped(|ui| {
                    start = ui
                        .add_enabled(
                            writable && valid_document && state.commands.is_none(),
                            egui::Button::new("Start debugging"),
                        )
                        .clicked();
                    for (label, step) in [
                        ("Continue", Step::Continue),
                        ("Step Into", Step::Into),
                        ("Step Over", Step::Over),
                        ("Step Out", Step::Out),
                    ] {
                        if ui.add_enabled(paused, egui::Button::new(label)).clicked() {
                            state.send(Command::Step(step));
                        }
                    }
                    if ui
                        .add_enabled(state.stop.is_some(), egui::Button::new("Stop"))
                        .clicked()
                    {
                        state.stop();
                    }
                });
                if state.waiting {
                    ui.spinner();
                }
                if let Some(pause) = &state.paused {
                    ui.label(format!(
                        "{} · Line {} · Frame {} · Event {}",
                        pause.unit.as_deref().unwrap_or("Anonymous block"),
                        pause.line.map_or("—".into(), |line| line.to_string()),
                        pause.frame.map_or("—".into(), |frame| frame.to_string()),
                        pause.reason.map_or("—".into(), |reason| reason.to_string())
                    ));
                }
                if let Some(outcome) = &state.outcome {
                    match outcome {
                        Ok(()) => {
                            ui.label("Debug run completed.");
                        }
                        Err(error) => theme::error_banner(ui, error),
                    }
                }
                if !writable {
                    ui.label("Select a writable Oracle connection to debug.");
                }
                ui.separator();
                let panel = state.requested_panel.take();
                egui::CollapsingHeader::new("Breakpoints")
                    .open((panel == Some("Breakpoints")).then_some(true))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.add(
                                theme::text_field(&mut state.owner)
                                    .desired_width(95.)
                                    .hint_text("Schema"),
                            );
                            ui.add(
                                theme::text_field(&mut state.unit)
                                    .desired_width(150.)
                                    .hint_text("Program unit"),
                            );
                            egui::ComboBox::from_id_salt("debug-unit-namespace")
                                .selected_text(match state.namespace {
                                    2 => "Package body",
                                    3 => "Trigger",
                                    _ => "Procedure / function",
                                })
                                .show_ui(ui, |ui| {
                                    for (namespace, name) in [
                                        (1, "Procedure / function"),
                                        (2, "Package body"),
                                        (3, "Trigger"),
                                    ] {
                                        ui.selectable_value(&mut state.namespace, namespace, name);
                                    }
                                });
                            let line = ui.label("Line");
                            ui.add(egui::DragValue::new(&mut state.line).range(1..=u32::MAX))
                                .labelled_by(line.id);
                            if ui
                                .add_enabled(
                                    (paused || state.commands.is_none())
                                        && !state.unit.trim().is_empty()
                                        && state.line > 0,
                                    egui::Button::new("Add breakpoint"),
                                )
                                .clicked()
                            {
                                let point = Breakpoint {
                                    owner: state.owner.trim().to_uppercase(),
                                    unit: state.unit.trim().to_uppercase(),
                                    namespace: state.namespace.max(1),
                                    line: state.line,
                                };
                                if paused {
                                    state.send(Command::Breakpoint(point));
                                } else {
                                    state.points.push(point);
                                }
                            }
                        });
                        let mut remove = None;
                        for (index, point) in state.points.iter().enumerate() {
                            ui.horizontal(|ui| {
                                ui.monospace(format!(
                                    "{}.{} line {}",
                                    point.owner, point.unit, point.line
                                ));
                                if ui.small_button("Remove").clicked() {
                                    remove = Some(index);
                                }
                            });
                        }
                        if let Some(index) = remove {
                            state.points.remove(index);
                        }
                        if paused {
                            ui.horizontal_wrapped(|ui| {
                                ui.label("Oracle breakpoint ID");
                                ui.add(
                                    egui::DragValue::new(&mut state.breakpoint_id)
                                        .range(1..=u32::MAX),
                                );
                                if state.breakpoint_id > 0 && ui.button("Clear").clicked() {
                                    state.send(Command::RemoveBreakpoint(state.breakpoint_id));
                                }
                            });
                        }
                    });
                egui::CollapsingHeader::new("Watch and call stack")
                    .open((panel == Some("Watch and call stack")).then_some(true))
                    .show(ui, |ui| {
                        ui.add_enabled_ui(paused, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label("Frame");
                                ui.add(egui::DragValue::new(&mut state.frame).range(1..=u32::MAX));
                                ui.add(
                                    theme::text_field(&mut state.variable).hint_text("Variable"),
                                );
                                if ui.button("Evaluate").clicked() {
                                    state.send(Command::Watch {
                                        name: state.variable.clone(),
                                        frame: state.frame,
                                    });
                                }
                                if ui.button("Call stack").clicked() {
                                    state.send(Command::Backtrace);
                                }
                            });
                            ui.horizontal_wrapped(|ui| {
                                ui.add(
                                    theme::text_field(&mut state.assignment)
                                        .hint_text("Variable assignment"),
                                );
                                if ui.button("Modify value").clicked() {
                                    state.send(Command::Assign {
                                        statement: state.assignment.clone(),
                                        frame: state.frame,
                                    });
                                }
                            });
                        });
                    });
                let palette = theme::ThemeTokens::of(ui);
                egui::ScrollArea::both().max_height(200.).show(ui, |ui| {
                    for message in &state.output {
                        ui.label(egui::RichText::new(message).monospace().color(
                            if message.starts_with("ERROR") {
                                palette.destructive
                            } else {
                                palette.text_primary
                            },
                        ));
                    }
                });
            });
        if !open {
            state.stop();
            state.open = false;
        }
        if start {
            self.start_debugger(ctx);
        }
    }
}

fn source_point(code: &str, caret: usize, schema: &str) -> Option<Breakpoint> {
    static HEADER: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
        r#"(?i)^(?:CREATE\s+(?:OR\s+REPLACE\s+)?(?:(?:NON)?EDITIONABLE\s+)?)?(PROCEDURE|FUNCTION|PACKAGE\s+BODY|TYPE\s+BODY|TRIGGER)\s+((?:"[^"]+"|[\w$#]+)(?:\.(?:"[^"]+"|[\w$#]+))?)"#,
    ).unwrap()
    });
    let source = crate::sql_engine::strip_leading_comments(code).trim_start();
    let beginning = code.len() - source.len();
    let header = HEADER.captures(source)?;
    let kind = header.get(1)?;
    let name = header.get(2)?.as_str();
    let (owner, unit) = name.split_once('.').unwrap_or((schema, name));
    let keyword = beginning + kind.start();
    let caret = editor_tools::char_to_byte(code, caret);
    let preceding = code[..caret]
        .rsplit_once('\n')
        .map_or(0, |(before, _)| before.len() + 1);
    if preceding < keyword && code[preceding..keyword].contains('\n') {
        return None;
    }
    let line = code[keyword..caret.max(keyword)]
        .bytes()
        .filter(|&byte| byte == b'\n')
        .count() as u32
        + 1;
    let namespace = if kind.as_str().eq_ignore_ascii_case("TRIGGER") {
        3
    } else if kind.as_str().to_uppercase().contains("BODY") {
        2
    } else {
        1
    };
    Some(Breakpoint {
        owner: super::completion_scope::identifier(owner),
        unit: super::completion_scope::identifier(unit),
        namespace,
        line,
    })
}

#[cfg(test)]
mod shortcut_tests {
    use super::*;
    #[test]
    fn breakpoints_follow_catalog_lines_and_require_named_source() {
        let sql = "\n-- DDL\nCREATE OR REPLACE PROCEDURE HR.P IS\nBEGIN\n NULL;\nEND;";
        let bp = source_point(sql, sql.find("NULL").unwrap(), "SYS").unwrap();
        assert_eq!(
            (bp.owner.as_str(), bp.unit.as_str(), bp.line),
            ("HR", "P", 3)
        );
        assert!(source_point("BEGIN NULL; END;", 7, "HR").is_none());
    }
}
