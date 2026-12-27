use super::*;
use crate::db::database_tools::parameters::{Change, Parameter};

#[derive(Default)]
pub(super) struct State {
    pub edit: Option<Change>,
    pub saving: bool,
    pub refresh_after_save: bool,
    grid: Option<QueryResult>,
    selected: Option<Parameter>,
    page_selection: BTreeMap<String, Parameter>,
    error: Option<String>,
}

pub(super) fn is_tool(id: &str) -> bool {
    matches!(id, "NLSParameters1" | "OracleParameters1")
}

impl State {
    pub fn receive(&mut self, result: &Result<Output, String>) {
        match result {
            Ok(output) => {
                self.error = None;
                if self.saving {
                    self.edit = None;
                    self.refresh_after_save = true;
                } else if let Some((_, grid)) = output.grids.first() {
                    if let Some(selected) = &self.selected {
                        self.selected = grid
                            .rows
                            .iter()
                            .filter_map(|row| Parameter::from_row(grid, row))
                            .find(|p| p.name == selected.name && p.instance == selected.instance);
                    }
                    self.grid = Some(grid.clone());
                }
            }
            Err(error) => {
                self.error = Some(error.clone());
                self.refresh_after_save |= self.saving;
            }
        }
        self.saving = false;
    }
}

fn icon_button(ui: &mut egui::Ui, model: voad_icons::Icon, label: &str, enabled: bool) -> egui::Response {
    voad_icons::toolbar_button(
        ui,
        model,
        label,
        enabled,
    )
}

impl VoadApp {
    pub(super) fn render_parameter_tool(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        id: &'static str,
    ) {
        let nls = id == "NLSParameters1";
        let connected = self.active_session_id.clone();
        let read_only = self
            .active_session()
            .is_none_or(|session| session.read_only);
        let Some(form) = self.workspace.database_tools.forms.get_mut(id) else {
            return;
        };
        let mut start = None;
        let mut change_session = None;
        let blocked = form.running || form.parameters.edit.is_some();
        let can_edit = !read_only
            && form
                .parameters
                .selected
                .as_ref()
                .is_some_and(Parameter::can_edit);
        ui.horizontal_wrapped(|ui| {
            let response = icon_button(ui, voad_icons::ED_CONNECTION, "Change Session", !blocked);
            egui::Popup::menu(&response).show(|ui| {
                for session in &self.active_sessions {
                    if ui
                        .selectable_label(
                            connected.as_deref() == Some(&session.session_id),
                            format!(
                                "{}@{}{}",
                                session.user,
                                session.database,
                                if session.read_only {
                                    " (read-only)"
                                } else {
                                    ""
                                }
                            ),
                        )
                        .clicked()
                    {
                        change_session =
                            Some((session.session_id.clone(), session.current_schema.clone()));
                        ui.close();
                    }
                }
            });
            theme::toolbar_separator(ui);
            if icon_button(ui, voad_icons::REFRESH, "Refresh", !blocked && connected.is_some()).clicked()
                || !blocked
                    && ctx
                        .input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::F5))
            {
                form.refresh = connected.is_some();
            }
            theme::toolbar_separator(ui);
            if icon_button(ui, voad_icons::SCHEMA_ALTER, "Edit", !blocked && can_edit).clicked() {
                form.parameters.edit = form.parameters.selected.clone().map(Change::new);
            }
            ui.strong(if nls {
                "NLS Parameters"
            } else {
                "Oracle Parameters"
            });
            if form.running {
                ui.spinner();
                ui.label(if form.parameters.saving {
                    "Applying setting…"
                } else {
                    "Refreshing…"
                });
                if ui.button("Cancel").clicked()
                    && let Some(cancel) = &form.cancel
                {
                    cancel.send_replace(true);
                }
            }
        });
        ui.separator();
        ui.add_enabled_ui(!blocked, |ui| {
            if nls {
                ui.horizontal(|ui| {
                    for page in ["Session", "Instance", "Database"] {
                        if theme::modern_tab(ui, None, page, form.operation == page, None)
                            .0
                            .clicked()
                            && form.operation != page
                        {
                            if let Some(selected) = form.parameters.selected.clone() {
                                form.parameters
                                    .page_selection
                                    .insert(form.operation.clone(), selected);
                            }
                            form.operation = page.into();
                            form.parameters.grid = None;
                            form.parameters.selected =
                                form.parameters.page_selection.get(page).cloned();
                            form.result = None;
                            form.refresh = true;
                        }
                    }
                });
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Filter");
                    ui.add(
                        theme::text_field(form.values.entry("filter".into()).or_default())
                            .desired_width(200.),
                    );
                    let mut hidden = tools::value(&form.values, "hidden") == "TRUE";
                    if ui
                        .checkbox(&mut hidden, "Include undocumented parameters")
                        .changed()
                    {
                        form.values.insert(
                            "hidden".into(),
                            if hidden { "TRUE" } else { "FALSE" }.into(),
                        );
                        form.refresh = true;
                    }
                });
            }
            if !nls || form.operation == "Instance" {
                let mut instances = form
                    .parameters
                    .grid
                    .as_ref()
                    .map(|grid| {
                        grid.rows
                            .iter()
                            .filter_map(|row| Parameter::from_row(grid, row))
                            .map(|p| p.instance)
                            .filter(|name| !name.is_empty())
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                instances.sort();
                instances.dedup();
                let instance = form.values.entry("instance".into()).or_default();
                ui.horizontal(|ui| {
                    ui.label("Instance:");
                    egui::ComboBox::from_id_salt("parameter-instance")
                        .selected_text(if instance.is_empty() {
                            "All Instances"
                        } else {
                            instance.as_str()
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(instance, String::new(), "All Instances");
                            for name in instances {
                                ui.selectable_value(instance, name.clone(), name);
                            }
                        });
                });
            }
        });
        ui.separator();
        if form.parameters.edit.is_none()
            && let Some(error) = &form.parameters.error
        {
            theme::error_banner(ui, error);
        }
        render_grid(ui, form, nls, read_only, &mut self.workspace.grid_sorts);
        if let Some(plan) = render_change(ctx, id, form, read_only) {
            start = Some(plan);
        }
        if form.refresh && !form.running && form.parameters.edit.is_none() && connected.is_some() {
            form.refresh = false;
            match tools::parameters::read_plan(
                nls,
                &form.operation,
                tools::value(&form.values, "hidden") == "TRUE",
            ) {
                Ok(plan) => start = Some(plan),
                Err(error) => form.parameters.error = Some(error.to_string()),
            }
        }
        if let Some(plan) = start {
            self.start_database_tool(ctx, id, plan);
        }
        if let Some((sid, schema)) = change_session {
            self.select_connection(Some(sid), &schema);
            self.open_database_tool(id);
        }
    }
}

fn render_grid(
    ui: &mut egui::Ui,
    form: &mut Form,
    nls: bool,
    read_only: bool,
    sorts: &mut HashMap<String, (usize, bool)>,
) {
    let Some(grid) = &form.parameters.grid else {
        if !form.running {
            theme::status_label(ui, "Refresh to read parameters from this connection.");
        }
        return;
    };
    let fields: &[(&str, &str)] = if nls && form.operation == "Instance" {
        &[
            ("INST_ID", "Inst ID"),
            ("NAME", "Parameter"),
            ("VALUE", "Value"),
        ]
    } else if nls {
        &[("NAME", "Parameter"), ("VALUE", "Value")]
    } else {
        &[
            ("INSTANCE", "Instance"),
            ("NAME", "Name"),
            ("VALUE", "Value"),
            ("DEFAULT_VALUE", "Default"),
            ("DESCRIPTION", "Description"),
            ("SES_MODIFIABLE", "Session Modifiable"),
            ("SYS_MODIFIABLE", "System Modifiable"),
            ("PLUG_MODIFIABLE", "Pluggable DB Modifiable"),
            ("ISSYS_MODIFIABLE", "Deferred"),
            ("UPDATE_COMMENT", "Update Comment"),
        ]
    };
    let columns = fields
        .iter()
        .map(|(_, caption)| (*caption).to_string())
        .collect::<Vec<_>>();
    let indexes = fields
        .iter()
        .map(|(field, _)| {
            grid.columns
                .iter()
                .position(|column| column.name.eq_ignore_ascii_case(field))
        })
        .collect::<Vec<_>>();
    let filter = tools::value(&form.values, "filter").to_lowercase();
    let instance = tools::value(&form.values, "instance");
    let parameters = grid
        .rows
        .iter()
        .filter_map(|row| Parameter::from_row(grid, row).map(|p| (row, p)))
        .filter(|(_, p)| {
            (instance.is_empty() || p.instance == instance)
                && (filter.is_empty()
                    || p.name.to_lowercase().contains(&filter)
                    || p.value.to_lowercase().contains(&filter))
        })
        .collect::<Vec<_>>();
    let selected = form.parameters.selected.as_ref().and_then(|selected| {
        parameters
            .iter()
            .position(|(_, p)| p.name == selected.name && p.instance == selected.instance)
    });
    if selected.is_none() {
        form.parameters.selected = None;
    }
    let rows = parameters
        .iter()
        .map(|(row, _)| {
            indexes
                .iter()
                .map(|index| {
                    index
                        .and_then(|i| row.get(i))
                        .cloned()
                        .unwrap_or(serde_json::Value::Null)
                })
                .collect()
        })
        .collect::<Vec<_>>();
    theme::status_label(
        ui,
        &format!(
            "{}{} parameter{} · {} ms",
            if form.parameters.error.is_some() {
                "Last successful read: "
            } else {
                ""
            },
            rows.len(),
            if rows.len() == 1 { "" } else { "s" },
            grid.elapsed_ms
        ),
    );
    let response = ui
        .add_enabled_ui(!form.running && form.parameters.edit.is_none(), |ui| {
            let name = if nls {
                format!("nls-parameters-{}", form.operation)
            } else {
                "oracle-parameters".into()
            };
            let widths: &[Option<f32>] = if nls && form.operation == "Instance" {
                &[Some(63.), Some(200.), Some(300.)]
            } else if nls {
                &[Some(200.), Some(300.)]
            } else {
                &[
                    Some(53.),
                    Some(209.),
                    Some(200.),
                    None,
                    Some(200.),
                    None,
                    None,
                    Some(143.),
                    None,
                    Some(200.),
                ]
            };
            editor_grid::prepare_table(ui, &name, &columns, &rows, widths, selected.is_none());
            editor_grid::render_table(
                ui,
                &name,
                &columns,
                &rows,
                sorts,
                selected,
                (ui.available_height() - 30.).max(80.),
            )
        })
        .inner;
    if let Some(row) = response.row
        && let Some((_, p)) = parameters.get(row)
    {
        form.parameters.selected = Some(p.clone());
        if response.double_click && p.can_edit() && !read_only {
            form.parameters.edit = Some(Change::new(p.clone()));
        }
    }
}

fn render_change(ctx: &egui::Context, id: &str, form: &mut Form, read_only: bool) -> Option<Plan> {
    let change = form.parameters.edit.as_mut()?;
    let mut start = None;
    let mut cancel = false;
    let response = crate::native_ui::design::modal(ctx, egui::Id::unique(("change-parameter", id)), |ui| {
        ui.set_width((ctx.content_rect().width() - 24.).clamp(240., 662.));
        egui::ScrollArea::vertical()
            .max_height((ctx.content_rect().height() - 150.).max(140.))
            .show(ui, |ui| {
                ui.heading("Change Setting");
                ui.label(&change.parameter.name);
                ui.add_enabled_ui(!form.running, |ui| {
                    ui.group(|ui| {
                        ui.strong("Value");
                        let input_width = (ui.available_width() - 122.).max(100.);
                        egui::Grid::new("parameter-value-fields")
                            .num_columns(2)
                            .spacing([12., 8.])
                            .show(ui, |ui| {
                                ui.add_sized(
                                    [110., 44.],
                                    egui::Label::new("Current Setting:").halign(egui::Align::LEFT),
                                );
                                let mut current = change.parameter.value.clone();
                                ui.add(
                                    egui::TextEdit::multiline(&mut current)
                                        .desired_rows(2)
                                        .desired_width(input_width)
                                        .interactive(false),
                                );
                                ui.end_row();
                                ui.add_sized(
                                    [110., 44.],
                                    egui::Label::new("New Setting:").halign(egui::Align::LEFT),
                                );
                                ui.add_enabled_ui(!change.reset, |ui| {
                                    if change.parameter.data_type == 1 {
                                        egui::ComboBox::from_id_salt("boolean-setting")
                                            .selected_text(&change.value)
                                            .show_ui(ui, |ui| {
                                                for value in ["FALSE", "TRUE"] {
                                                    ui.selectable_value(
                                                        &mut change.value,
                                                        value.into(),
                                                        value,
                                                    );
                                                }
                                            });
                                    } else {
                                        ui.add(
                                            egui::TextEdit::multiline(&mut change.value)
                                                .desired_rows(2)
                                                .desired_width(input_width),
                                        );
                                    }
                                });
                                ui.end_row();
                                ui.add_sized(
                                    [110., 28.],
                                    egui::Label::new("Comment:").halign(egui::Align::LEFT),
                                );
                                ui.add_enabled(
                                    change.system && !change.reset,
                                    theme::text_field(&mut change.comment)
                                        .desired_width(input_width),
                                );
                                ui.end_row();
                            });
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.group(|ui| {
                            ui.vertical(|ui| {
                                ui.set_min_width(185.);
                                ui.strong("Scope");
                                ui.add_enabled(
                                    change.parameter.session && !change.reset,
                                    egui::Checkbox::new(&mut change.session, "SESSION"),
                                );
                                ui.add_enabled(
                                    matches!(
                                        change.parameter.system.as_str(),
                                        "IMMEDIATE" | "DEFERRED"
                                    ),
                                    egui::Checkbox::new(&mut change.system, "SYSTEM"),
                                );
                            });
                        });
                        ui.add_enabled_ui(change.system && !change.reset, |ui| {
                            ui.group(|ui| {
                                ui.vertical(|ui| {
                                    ui.set_min_width(269.);
                                    ui.strong("Apply to");
                                    ui.horizontal(|ui| {
                                        ui.radio_value(
                                            &mut change.apply,
                                            "MEMORY".into(),
                                            "Memory",
                                        );
                                        ui.radio_value(&mut change.apply, "BOTH".into(), "Both");
                                    });
                                    ui.radio_value(&mut change.apply, "SPFILE".into(), "SP File");
                                });
                            });
                        });
                        ui.add_enabled_ui(
                            change.system && change.parameter.instance_modifiable,
                            |ui| {
                                ui.group(|ui| {
                                    ui.vertical(|ui| {
                                        ui.set_min_width(149.);
                                        ui.strong("RAC Apply to");
                                        ui.radio_value(
                                            &mut change.all_instances,
                                            true,
                                            "All Instances",
                                        );
                                        ui.radio_value(
                                            &mut change.all_instances,
                                            false,
                                            "Current Instance",
                                        );
                                    });
                                });
                            },
                        );
                    });
                });
                if let Some(error) = &form.parameters.error {
                    theme::error_banner(ui, error);
                }
                if form.running {
                    ui.spinner();
                    ui.label(
                        "Applying setting. A completed Oracle change cannot be undone by Cancel.",
                    );
                }
            });
        ui.separator();
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    !form.running && change.system,
                    egui::Checkbox::new(&mut change.reset, "Reset parameter value"),
                )
                .changed()
                && change.reset
            {
                change.session = false;
                change.apply = "SPFILE".into();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                cancel = ui.button("Cancel").clicked();
                if ui
                    .add_enabled(!form.running && !read_only, theme::primary_button(ui, "OK"))
                    .clicked()
                {
                    match change.plan(read_only) {
                        Ok(plan) => start = Some(plan),
                        Err(error) => form.parameters.error = Some(error.to_string()),
                    }
                }
            });
        });
    });
    let close_requested = ctx.input(|input| input.viewport().close_requested());
    if close_requested {
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
    }
    let escape = response.is_top_modal
        && !response.any_popup_open
        && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    if cancel || escape || close_requested {
        if form.running {
            if let Some(cancel) = &form.cancel {
                cancel.send_replace(true);
            }
        } else {
            form.parameters.edit = None;
            form.parameters.error = None;
        }
    }
    start
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read_output(value: &str) -> Output {
        let names = [
            "NAME",
            "VALUE",
            "TYPE",
            "SES_MODIFIABLE",
            "SYS_MODIFIABLE",
            "INSTANCE_MODIFIABLE",
            "INSTANCE_NAME",
        ];
        Output {
            grids: vec![(
                "Parameters".into(),
                QueryResult {
                    columns: names
                        .into_iter()
                        .map(|name| crate::models::ColumnMeta {
                            name: name.into(),
                            data_type: "VARCHAR2".into(),
                            nullable: false,
                        })
                        .collect(),
                    rows: vec![vec![
                        json!("NLS_DATE_FORMAT"),
                        json!(value),
                        json!(2),
                        json!("TRUE"),
                        json!("FALSE"),
                        json!("FALSE"),
                        json!(""),
                    ]],
                    rows_affected: 0,
                    elapsed_ms: 1,
                    statement_type: "SELECT".into(),
                    message: String::new(),
                    dbms_output: vec![],
                    auto_trace: vec![],
                    warnings: vec![],
                    editable_table: None,
                },
            )],
            ..Default::default()
        }
    }

    fn form() -> Form {
        let mut form = Form::new(&tools::definition("NLSParameters1").unwrap(), "HR");
        form.parameters.receive(&Ok(read_output("DD-MON-RR")));
        let grid = form.parameters.grid.as_ref().unwrap();
        form.parameters.selected = Parameter::from_row(grid, &grid.rows[0]);
        form.parameters.edit = form.parameters.selected.clone().map(Change::new);
        form
    }

    #[test]
    fn cancel_parameter_edit_keeps_value_and_never_submits_sql() {
        let mut form = form();
        form.parameters.edit.as_mut().unwrap().value = "YYYY-MM-DD".into();
        let ctx = egui::Context::default();
        for events in [
            vec![],
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        ] {
            let mut plan = None;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    plan = render_change(ui.ctx(), "NLSParameters1", &mut form, false);
                },
            );
            output.textures_delta.clear();
            assert!(plan.is_none());
        }
        assert!(form.parameters.edit.is_none());
        assert_eq!(form.parameters.selected.unwrap().value, "DD-MON-RR");
    }

    #[test]
    fn failed_parameter_save_retains_draft_selection_and_original_grid() {
        let mut form = form();
        form.parameters.edit.as_mut().unwrap().value = "YYYY-WHAT".into();
        form.parameters.saving = true;
        form.parameters
            .receive(&Err("ORA-01821: date format not recognized".into()));
        assert_eq!(form.parameters.edit.as_ref().unwrap().value, "YYYY-WHAT");
        assert_eq!(
            form.parameters.selected.as_ref().unwrap().value,
            "DD-MON-RR"
        );
        assert!(
            form.parameters
                .error
                .as_ref()
                .unwrap()
                .contains("ORA-01821")
        );
        assert!(form.parameters.refresh_after_save);
        form.parameters.saving = true;
        form.parameters.receive(&Ok(Output {
            text: "Completed".into(),
            ..Default::default()
        }));
        assert!(form.parameters.edit.is_none());
        assert!(form.parameters.refresh_after_save);
        form.parameters.receive(&Ok(read_output("YYYY-MM-DD")));
        assert_eq!(
            form.parameters.selected.as_ref().unwrap().value,
            "YYYY-MM-DD"
        );
    }

    #[test]
    fn close_request_cancels_the_parameter_dialog_before_the_application() {
        let mut form = form();
        let ctx = egui::Context::default();
        let mut input = egui::RawInput::default();
        input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .events
            .push(egui::ViewportEvent::Close);
        let mut output = ctx.run_ui(input, |ui| {
            assert!(render_change(ui.ctx(), "NLSParameters1", &mut form, false).is_none());
        });
        assert!(output.viewport_output.values().any(|viewport| {
            viewport
                .commands
                .iter()
                .any(|command| matches!(command, egui::ViewportCommand::CancelClose))
        }));
        assert!(form.parameters.edit.is_none());
        assert_eq!(
            form.parameters.selected.as_ref().unwrap().value,
            "DD-MON-RR"
        );
        output.textures_delta.clear();
    }

    #[tokio::test]
    async fn modal_parameter_edit_blocks_mdi_shortcuts_and_is_not_saved_in_workspace() {
        let (mut app, ctx) = super::super::super::tests::make_app();
        app.show_login_modal = false;
        app.open_database_tool("NLSParameters1");
        let mut draft = form();
        draft.parameters.edit.as_mut().unwrap().value = "UNSAVED-DRAFT".into();
        app.workspace
            .database_tools
            .forms
            .insert("NLSParameters1".into(), draft);
        for key in [egui::Key::F4, egui::Key::Tab] {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events: vec![egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::CTRL,
                    }],
                    ..Default::default()
                },
                |ui| app.mdi_window_shortcuts(ui.ctx()),
            );
            output.textures_delta.clear();
            assert_eq!(
                app.workspace.active_window,
                Some(WindowId::DatabaseTool("NLSParameters1"))
            );
            assert!(
                app.workspace.database_tools.forms["NLSParameters1"]
                    .parameters
                    .edit
                    .is_some()
            );
        }
        let saved = app
            .workspace
            .database_tools
            .saved("NLSParameters1")
            .unwrap();
        let text = serde_json::to_string(&saved).unwrap();
        assert!(!text.contains("UNSAVED-DRAFT"));
        app.workspace
            .close(WindowId::DatabaseTool("NLSParameters1"));
        app.restore_database_tool(saved).unwrap();
        assert!(
            app.workspace.database_tools.forms["NLSParameters1"]
                .parameters
                .edit
                .is_none()
        );
    }
}
