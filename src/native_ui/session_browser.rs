
use super::*;

impl VoadApp {
    pub(super) fn render_session_browser(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let mut refresh = false;
        let mut copy_csv = false;
        ui.horizontal_wrapped(|ui| {
            refresh |=
                toad_icons::icon_text_btn(ui, toad_icons::REFRESH, "Refresh", false).clicked();
            copy_csv = ui.button("Copy CSV").clicked();
            ui.separator();
            let selection = self
                .workspace
                .sess_selected_sid
                .zip(self.workspace.sess_selected_serial);
            ui.add_enabled_ui(
                selection.is_some() && !self.active_session().is_some_and(|s| s.read_only),
                |ui| {
                    for (id, label) in [
                        ("kill", "Kill Session (IMMEDIATE)"),
                        ("disconnect", "Disconnect"),
                        ("cancel_sql", "Cancel SQL"),
                        ("trace_on", "Trace ON"),
                        ("trace_off", "Trace OFF"),
                    ] {
                        let clicked = if id == "kill" {
                            toad_icons::icon_text_btn(ui, toad_icons::KILL, label, false).clicked()
                        } else {
                            ui.button(label).clicked()
                        };
                        if clicked && let Some((sid, serial)) = selection {
                            if matches!(id, "kill" | "disconnect" | "cancel_sql") {
                                self.workspace.sess_confirm = Some((sid, serial, id));
                            } else {
                                self.run_session_action(ctx, sid, serial, id);
                            }
                        }
                    }
                },
            );
            ui.separator();
            if ui
                .checkbox(&mut self.workspace.sess_auto_refresh, "Auto Refresh")
                .changed()
            {
                self.workspace.sess_refresh_due = None;
            }
            if ui
                .add(
                    egui::DragValue::new(&mut self.workspace.sess_interval)
                        .range(1..=3600)
                        .suffix(" s"),
                )
                .changed()
            {
                self.workspace.sess_refresh_due =
                    Some(Instant::now() + Duration::from_secs(self.workspace.sess_interval));
            }
            if ui
                .checkbox(&mut self.workspace.sess_fetch_details, "Fetch Details")
                .changed()
            {
                self.workspace.sess_detail_request += 1;
                self.workspace.sess_detail = None;
                self.workspace.sess_plan = None;
                if let Some(sid) = self.workspace.sess_selected_sid {
                    self.load_session_detail(ctx, sid);
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            for &(key, label) in SESSION_TOP_TABS {
                ui.selectable_value(&mut self.workspace.sess_top_tab, key.into(), label);
            }
            ui.separator();
            let previous = self.workspace.sess_preset;
            egui::ComboBox::from_id_salt("session_presets")
                .selected_text(previous.label())
                .show_ui(ui, |ui| {
                    for preset in SessionPreset::ALL {
                        ui.selectable_value(
                            &mut self.workspace.sess_preset,
                            preset,
                            preset.label(),
                        );
                    }
                });
            refresh |= previous != self.workspace.sess_preset;
            ui.add(
                egui::TextEdit::singleline(&mut self.workspace.sess_filter)
                    .hint_text("Search rows"),
            );
        });
        if self.workspace.sess_auto_refresh
            && self.active_session_id.is_some()
            && !self.workspace.sess_list_pending
        {
            let now = Instant::now();
            let wait = self
                .workspace
                .sess_refresh_due
                .map_or(Duration::ZERO, |due| due.saturating_duration_since(now));
            if wait.is_zero() {
                refresh = true;
            } else {
                ctx.request_repaint_after(wait);
            }
        }
        if refresh {
            self.load_sessions(ctx);
        }
        ui.separator();

        let selection = self
            .workspace
            .sess_selected_sid
            .zip(self.workspace.sess_selected_serial);
        let mut clicked = None;
        let mut count = 0;
        let top_height = (ui.available_height() * 0.50).max(120.0);
        egui::ScrollArea::both()
            .id_salt("sess_top")
            .max_height(top_height)
            .show(ui, |ui| {
                let Some((cols, rows)) = self
                    .workspace
                    .sess_data
                    .as_ref()
                    .and_then(|data| data.get(&self.workspace.sess_top_tab))
                    .and_then(extract_tabular)
                else {
                    ui.label("Refresh to load Oracle sessions.");
                    return;
                };
                let rows = filter_grid_rows(rows, &self.workspace.sess_filter);
                count = rows.len();
                if copy_csv {
                    ctx.copy_text(rows_to_csv(&cols, &rows));
                }
                let selected = selection.and_then(|key| {
                    rows.iter()
                        .position(|row| session_key(&cols, row) == Some(key))
                });
                if cols.is_empty() {
                    ui.label("This view is unavailable for the current connection.");
                } else if let Some(index) = render_toad_grid(
                    ui,
                    &format!("sessions_{}", self.workspace.sess_top_tab),
                    &cols,
                    &rows,
                    &mut self.workspace.grid_sorts,
                    selected,
                ) {
                    clicked = session_key(&cols, &rows[index]);
                }
            });
        if let Some((sid, serial)) = clicked {
            self.workspace.sess_selected_sid = Some(sid);
            self.workspace.sess_selected_serial = Some(serial);
            self.workspace.sess_detail_request += 1;
            self.workspace.sess_detail = None;
            self.workspace.sess_plan = None;
            self.load_session_detail(ctx, sid);
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            for &(key, label) in SESSION_DETAIL_TABS {
                ui.selectable_value(&mut self.workspace.sess_detail_tab, key.into(), label);
            }
        });
        egui::ScrollArea::both()
            .id_salt("sess_detail")
            .max_height((ui.available_height() - 24.0).max(60.0))
            .show(ui, |ui| {
                let Some(detail) = self.workspace.sess_detail.as_ref() else {
                    ui.label(if self.workspace.sess_fetch_details {
                        "Select a session to load details."
                    } else {
                        "Fetch Details is disabled."
                    });
                    return;
                };
                let tab = self.workspace.sess_detail_tab.as_str();
                if tab == "current_statement" {
                    let sql = detail
                        .get(tab)
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_owned();
                    if sql.trim().is_empty() {
                        ui.label("No statement is available for this session.");
                        return;
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut self.workspace.sess_format, "Format Statement");
                        if ui.button("Explain Plan").clicked() {
                            self.explain_session_statement(ctx, sql.clone());
                        }
                        if ui.button("Send to Editor").clicked() {
                            self.workspace.open_editor("Editor", sql.clone());
                        }
                        if ui.button("Copy SQL").clicked() {
                            ctx.copy_text(if self.workspace.sess_format {
                                sql_engine::format_sql(&sql, true, false)
                            } else {
                                sql.clone()
                            });
                        }
                    });
                    let shown = if self.workspace.sess_format {
                        sql_engine::format_sql(&sql, true, false)
                    } else {
                        sql
                    };
                    ui.add(
                        egui::TextEdit::multiline(&mut shown.as_str())
                            .code_editor()
                            .desired_width(f32::INFINITY),
                    );
                    if let Some(plan) = &self.workspace.sess_plan {
                        ui.separator();
                        ui.code(&plan.dbms_xplan_text);
                    }
                } else if let Some(pairs) = detail.get(tab).and_then(|v| v.as_array()) {
                    egui::Grid::new(format!("session_detail_{tab}"))
                        .striped(true)
                        .show(ui, |ui| {
                            ui.strong("Attribute");
                            ui.strong("Value");
                            ui.end_row();
                            for pair in pairs.iter().filter_map(|v| v.as_array()) {
                                if let [key, value] = pair.as_slice() {
                                    ui.strong(json_cell_to_string(key));
                                    ui.label(json_cell_to_string(value));
                                    ui.end_row();
                                }
                            }
                        });
                } else if let Some((cols, rows)) = detail
                    .get(tab)
                    .and_then(extract_tabular)
                    .filter(|(cols, _)| !cols.is_empty())
                {
                    render_toad_grid(
                        ui,
                        &format!("session_detail_{tab}"),
                        &cols,
                        &rows,
                        &mut self.workspace.grid_sorts,
                        None,
                    );
                } else {
                    ui.label("No detail rows available.");
                }
            });
        ui.horizontal(|ui| {
            ui.label(format!("{count} row(s)"));
            if let Some((sid, serial)) = self
                .workspace
                .sess_selected_sid
                .zip(self.workspace.sess_selected_serial)
            {
                ui.label(format!("SID {sid}, serial {serial}"));
            }
            if !self.workspace.sess_last_refresh.is_empty() {
                ui.label(format!("Last refresh {}", self.workspace.sess_last_refresh));
            }
        });

        if let Some((sid, serial, action)) = self.workspace.sess_confirm {
            egui::Window::new("Confirm Session Action")
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.label(format!(
                        "{} for SID {sid}, serial {serial}?",
                        action.replace('_', " ")
                    ));
                    ui.horizontal(|ui| {
                        if ui.button("Confirm").clicked() {
                            self.workspace.sess_confirm = None;
                            self.run_session_action(ctx, sid, serial, action);
                        }
                        if ui.button("Cancel").clicked() {
                            self.workspace.sess_confirm = None;
                        }
                    });
                });
        }
    }

    fn run_session_action(
        &mut self,
        ctx: &egui::Context,
        target_sid: i64,
        serial: i64,
        action: &'static str,
    ) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.workspace.busy = true;
        self.rt.spawn(async move {
            let res = match sessions.get(&sid).await {
                Ok(live) => live
                    .backend
                    .session_action(target_sid, serial, action)
                    .await
                    .map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(AsyncMsg::Workspace(
                sid,
                WorkspaceMsg::SessionActionDone(res),
            ));
            ctx.request_repaint();
        });
    }
}
