use super::*;

// History is sampled on successful refreshes of this connection, never across databases.
fn with_history(old: Option<&serde_json::Value>, mut data: serde_json::Value) -> serde_json::Value {
    let now = chrono::Utc::now()
        .format("%Y-%m-%d %H:%M:%S UTC")
        .to_string();
    for (source, page) in [("space", "space_history"), ("io_stats", "io_history")] {
        let (mut cols, rows) = extract_tabular(&data[source]).unwrap_or_default();
        let prior = old.and_then(|v| extract_tabular(&v[page]));
        if cols.is_empty() {
            if let Some(old) = old {
                data[page] = old[page].clone();
            }
            continue;
        }
        cols.insert(0, "SAMPLE_TIME".into());
        let mut samples = rows
            .into_iter()
            .map(|mut r| {
                r.insert(0, now.clone().into());
                r
            })
            .collect::<Vec<_>>();
        if let Some((fields, history)) = prior
            && fields == cols
        {
            samples.extend(history);
        }
        samples.truncate(2000);
        data[page] = serde_json::json!({"columns":cols,"rows":samples});
    }
    data
}
#[derive(Default)]
pub(super) struct Growth {
    auto: bool,
    managed: bool,
    next: u32,
    max: u32,
    unlimited: bool,
}
impl Growth {
    fn clause(&self, size: u64) -> Option<String> {
        if !self.auto {
            return Some("AUTOEXTEND OFF".into());
        }
        if self.next == 0 || (!self.unlimited && u64::from(self.max) < size) {
            return None;
        }
        let max = if self.unlimited {
            "UNLIMITED".to_owned()
        } else {
            format!("{}M", self.max)
        };
        Some(format!("AUTOEXTEND ON NEXT {}M MAXSIZE {max}", self.next))
    }
    fn controls(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.managed, "Add Oracle Managed File")
                .on_hover_text("Uses DB_CREATE_FILE_DEST on the server.");
            ui.checkbox(&mut self.auto, "Auto Extend");
            if self.auto {
                ui.label("Next extent");
                ui.add(
                    egui::DragValue::new(&mut self.next)
                        .range(1..=u32::MAX)
                        .suffix(" MB"),
                );
                ui.checkbox(&mut self.unlimited, "Unlimited");
                if !self.unlimited {
                    ui.label("Maximum size");
                    ui.add(
                        egui::DragValue::new(&mut self.max)
                            .range(1..=u32::MAX)
                            .suffix(" MB"),
                    );
                }
            }
        });
    }
}
fn bigfile_sql(name: &str, operation: &str) -> String {
    format!(
        "ALTER TABLESPACE {} {operation};",
        crate::db::sql_identifier(name)
    )
}
impl VoadApp {
    pub(super) fn render_tablespaces(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        if let Some(note) = self.workspace.monitor.apply.poll(ui) {
            self.workspace.monitor.result = note;
            self.load_tablespaces(ctx);
        }
        if let Some(data) = self.workspace.monitor.space.poll(ui) {
            self.workspace.tablespaces_data =
                Some(with_history(self.workspace.tablespaces_data.as_ref(), data));
            if !self.workspace.monitor.result.is_empty() {
                self.workspace.monitor.result =
                    "File change applied. Tablespaces refreshed.".into();
            }
            self.workspace.monitor.preview = None;
        }
        if !self.workspace.monitor.result.is_empty() {
            ui.label(&self.workspace.monitor.result);
        }
        let spool = self.tool_spool();
        let writable = self
            .active_session()
            .is_some_and(|a| !a.read_only && !a.is_sandbox)
            && !self.workspace.busy
            && !self.workspace.monitor.apply.running()
            && !self.workspace.monitor.manager.busy()
            && !self.workspace.monitor.space.running()
            && self.workspace.monitor.space.error.is_none();
        let mut copy = false;
        ui.horizontal_wrapped(|ui| {
            if voad_icons::icon_text_btn(ui, voad_icons::REFRESH, "Refresh", false).clicked() && !self.workspace.monitor.manager.busy() {
                self.workspace.monitor.manager.invalidate();
                self.load_tablespaces(ctx);
            }
            for (id, title) in [
                ("mTablespace", "Create Tablespace"),
                ("TablespaceMap1", "Tablespace Map"),
            ] {
                let button = match voad_icons::database::menu_icon(id) {
                    Some(icon) => egui::Button::image_and_text(voad_icons::img(ui, icon, 16.), title),
                    None => egui::Button::new(title),
                };
                if ui
                    .add_enabled(writable || id == "TablespaceMap1", button)
                    .clicked()
                {
                    self.open_database_tool(id);
                }
            }
            copy = ui.button("Copy CSV").clicked();
            ui.add(
                theme::text_field(&mut self.workspace.tablespaces_filter)
                    .hint_text("Filter tablespaces/files"),
            );
        });
        theme::object_tabs(ui, TABLESPACE_TABS, &mut self.workspace.tablespaces_tab);
        if self.space_manager(ui,ctx,writable){return;}
        let selected_tablespace = self.workspace.tablespaces_selection.clone();
        let meta = self
            .workspace
            .tablespaces_data
            .as_ref()
            .and_then(|v| extract_tabular(&v["space"]))
            .and_then(|(cols, rows)| {
                rows.iter()
                    .find(|r| {
                        column_value(&cols, r, "TABLESPACE_NAME").and_then(|v| v.as_str())
                            == selected_tablespace.as_deref()
                    })
                    .map(|r| {
                        column_value(&cols, r, "BIGFILE").and_then(|v| v.as_str()) == Some("YES")
                    })
            });
        let big = meta == Some(true);
        let temporary = self
            .workspace
            .tablespaces_data
            .as_ref()
            .and_then(|data| data.get("space"))
            .and_then(extract_tabular)
            .is_some_and(|(columns, rows)| {
                rows.iter().any(|row| {
                    column_value(&columns, row, "TABLESPACE_NAME").and_then(|value| value.as_str())
                        == selected_tablespace.as_deref()
                        && column_value(&columns, row, "CONTENTS").and_then(|value| value.as_str())
                            == Some("TEMPORARY")
                })
            });
        ui.horizontal_wrapped(|ui| {
            if let Some(name) = &selected_tablespace {
                ui.label(name);
                if big {
                    ui.strong("BIGFILE");
                }
            }
            ui.add(
                theme::text_field(&mut self.workspace.tablespaces_file)
                    .desired_width(280.0)
                    .hint_text("Datafile path on Oracle server"),
            );
            ui.add(
                egui::DragValue::new(&mut self.workspace.tablespaces_size_mb)
                    .range(1..=u32::MAX as u64)
                    .suffix(" MB"),
            );
        });
        let w = &mut self.workspace;
        let file = w.tablespaces_file.trim();
        let exists = w
            .tablespaces_data
            .as_ref()
            .and_then(|v| extract_tabular(&v["files"]))
            .is_some_and(|(cols, rows)| {
                rows.iter().any(|r| {
                    column_value(&cols, r, "TABLESPACE_NAME").and_then(|v| v.as_str())
                        == selected_tablespace.as_deref()
                        && column_value(&cols, r, "FILE_NAME").and_then(|v| v.as_str())
                            == Some(file)
                })
            });
        let valid = file.len() <= 512 && !file.chars().any(char::is_control);
        let size = w.tablespaces_size_mb;
        let m = &mut w.monitor;
        let g = &mut m.growth;
        g.controls(ui);
        let mut resize = tablespace_ddl(None, file, size, temporary)
            .filter(|_| valid && exists && meta.is_some() && !g.managed);
        if big
            && let Some(name) = selected_tablespace.as_deref()
            && !g.managed
        {
            resize = Some(bigfile_sql(name, &format!("RESIZE {size}M")));
        }
        let mut add = None;
        let mut growth = None;
        if let Some(name) = selected_tablespace.as_deref()
            && meta.is_some()
        {
            let kind = if temporary { "TEMPFILE" } else { "DATAFILE" };
            let allocated = w
                .tablespaces_data
                .as_ref()
                .and_then(|v| extract_tabular(&v["files"]))
                .and_then(|(cols, rows)| {
                    rows.iter()
                        .find(|r| {
                            column_value(&cols, r, "TABLESPACE_NAME").and_then(|v| v.as_str())
                                == Some(name)
                                && (big
                                    || column_value(&cols, r, "FILE_NAME").and_then(|v| v.as_str())
                                        == Some(file))
                        })
                        .and_then(|r| column_value(&cols, r, "TOTAL_MB")?.as_f64())
                        .map(|v| v.ceil() as u64)
                });
            if let Some(clause) = g.clause(size)
                && !big
            {
                add = if g.managed {
                    Some(bigfile_sql(
                        name,
                        &format!("ADD {kind} SIZE {size}M {clause}"),
                    ))
                } else if valid && !exists {
                    tablespace_ddl(Some(name), file, size, temporary)
                        .map(|sql| format!("{} {clause};", sql.trim_end_matches(';')))
                } else {
                    None
                };
            }
            if let Some(current) = allocated
                && !g.managed
                && let Some(clause) = g.clause(current)
            {
                if big {
                    growth = Some(bigfile_sql(name, &clause));
                } else if exists && valid {
                    growth = Some(format!(
                        "ALTER DATABASE {kind} {} {clause};",
                        crate::db::sql_literal(&serde_json::json!(file))
                    ));
                }
            }
            if g.auto && g.clause(size).is_none() {
                ui.label("Set a positive next extent and a maximum at least as large as the file.");
            }
        }
        if m.preview.is_some() && m.preview != resize && m.preview != add && m.preview != growth {
            m.preview = None;
        }
        ui.horizontal_wrapped(|ui| {
            for (name, cmd) in [
                ("Resize…", resize),
                ("Add file…", add),
                ("Change autoextend…", growth),
            ] {
                if ui
                    .add_enabled(cmd.is_some() && !m.apply.running(), egui::Button::new(name))
                    .clicked()
                {
                    m.preview = cmd;
                    m.result.clear();
                }
            }
        });
        let mut editor_sql = None;
        if let Some(ddl) = m.preview.clone() {
            ui.code(&ddl);
            ui.label("Oracle DDL commits pending changes on this connection. Verify the server path and size.");
            ui.horizontal_wrapped(|ui| {
                if ui.button("Open in Editor").clicked() {
                    editor_sql = Some(ddl.clone());
                    m.preview = None;
                }
                if ui.button("Copy SQL").clicked() {
                    ctx.copy_text(ddl.clone());
                }
                if ui
                    .add_enabled(writable, egui::Button::new("Apply"))
                    .clicked()
                    && let Some(id) = self.active_session_id.clone()
                {
                    let sessions = self.sessions.clone();
                    m.preview = None;
                    m.apply.start(&self.rt, ctx, async move {
                        let live = sessions.get(&id).await.map_err(|e| e.to_string())?;
                        spool
                            .observe(crate::db::monitor::traced(
                                &ddl,
                                live.backend.execute_statement(ddl.trim_end_matches(';'), 1),
                            ))
                            .await
                            .map(|_| "File change applied. Refreshing tablespaces…".into())
                            .map_err(|e| e.to_string())
                    });
                }
                if ui.button("Cancel").clicked() {
                    m.preview = None;
                }
            });
        }
        ui.separator();
        if let Some(sql) = editor_sql {
            self.workspace.open_editor("Tablespace DDL", sql);
            return;
        }
        let page = &self.workspace.tablespaces_tab;
        if page.ends_with("_history") {
            ui.weak("Samples from refreshes on this connection · latest 2,000 rows");
        }
        if let Some(err) = self
            .workspace
            .tablespaces_data
            .as_ref()
            .and_then(|data| data["errors"][page].as_str())
        {
            theme::error_banner(ui, err);
            return;
        }
        let Some((cols, rows)) = self
            .workspace
            .tablespaces_data
            .as_ref()
            .and_then(|data| data.get(&self.workspace.tablespaces_tab))
            .and_then(extract_tabular)
        else {
            ui.label("Refresh to load tablespaces.");
            return;
        };
        let rows = filter_grid_rows(rows, &self.workspace.tablespaces_filter);
        if copy {
            ctx.copy_text(rows_to_csv(&cols, &rows));
        }
        if cols.is_empty() {
            ui.label("This view is unavailable for the current connection.");
            return;
        }
        if rows.len() == 200 {
            ui.weak("This catalog view returns up to 200 rows.");
        }
        let tab = self.workspace.tablespaces_tab.as_str();
        let selected = rows.iter().position(|row| {
            if tab == "files" {
                column_value(&cols, row, "FILE_NAME").and_then(|value| value.as_str())
                    == Some(self.workspace.tablespaces_file.as_str())
            } else {
                selected_tablespace.as_deref().is_some_and(|name| {
                    column_value(&cols, row, "TABLESPACE_NAME").and_then(|value| value.as_str())
                        == Some(name)
                })
            }
        });
        egui::ScrollArea::both().show(ui, |ui| {
            if let Some(index) = render_voad_grid(
                ui,
                &format!("tablespaces_{tab}"),
                &cols,
                &rows,
                &mut self.workspace.grid_sorts,
                selected,
            ) {
                let row = &rows[index];
                self.workspace.monitor.preview = None;
                self.workspace.monitor.growth = Growth {
                    auto: column_value(&cols, row, "AUTOEXTENSIBLE").and_then(|v| v.as_str())
                        == Some("YES"),
                    next: 1,
                    max: column_value(&cols, row, "MAX_MB")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.) as u32,
                    ..Default::default()
                };
                self.workspace.tablespaces_file.clear();
                if let Some(mb) = column_value(&cols, row, "TOTAL_MB").and_then(|v| v.as_f64())
                    && tab == "files"
                {
                    self.workspace.tablespaces_size_mb = mb.ceil().max(1.) as u64;
                }
                if let Some(name) =
                    column_value(&cols, row, "TABLESPACE_NAME").and_then(|value| value.as_str())
                {
                    self.workspace.tablespaces_selection = Some(name.to_owned());
                }
                if let Some(file) =
                    column_value(&cols, row, "FILE_NAME").and_then(|value| value.as_str())
                {
                    self.workspace.tablespaces_file = file.to_owned();
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn growth_validates_limits_and_quoted_bigfile_names() {
        let mut g = Growth {
            auto: true,
            next: 4,
            max: 8,
            ..Default::default()
        };
        assert_eq!(g.clause(9), None);
        assert_eq!(g.clause(7).unwrap(), "AUTOEXTEND ON NEXT 4M MAXSIZE 8M");
        g.unlimited = true;
        assert!(g.clause(10).unwrap().ends_with("UNLIMITED"));
        g.next = 0;
        assert_eq!(g.clause(1), None);
        assert_eq!(
            bigfile_sql("A B", "RESIZE 8M"),
            "ALTER TABLESPACE \"A B\" RESIZE 8M;"
        );
    }
    #[test]
    fn create_uses_managed_files_and_validated_limits() {
        let tool = crate::db::database_tools::definition("mTablespace").unwrap();
        let mut values = tool.defaults("HR");
        for (k, v) in [
            ("name", "TMP_A"),
            ("size", "18"),
            ("space_type", "TEMPORARY"),
            ("space_file", "BIGFILE"),
            ("storage", "Oracle managed"),
        ] {
            values.insert(k.into(), v.into());
        }
        let text = tool.build(&values, "Create").unwrap().preview();
        assert!(
            text.contains("BIGFILE TEMPORARY TABLESPACE")
                && text.contains("TEMPFILE SIZE 18M AUTOEXTEND ON")
        );
        values.insert("max_mb".into(), "7".into());
        assert!(tool.build(&values, "Create").is_err());
        values.insert("max_mb".into(), "20".into());
        values.insert("storage".into(), "Server path".into());
        assert!(tool.build(&values, "Create").is_err());
    }
    #[test]
    fn samples_belong_to_one_connection_and_ignore_missing_stats() {
        let sample = serde_json::json!({"space":{"columns":["TABLESPACE_NAME","TOTAL_MB"],"rows":[["DEMO",10]]}});
        let first = with_history(None, sample.clone());
        let second = with_history(Some(&first), sample.clone());
        assert_eq!(second["space_history"]["rows"].as_array().unwrap().len(), 2);
        assert!(second["io_history"].is_null());
        assert_eq!(
            with_history(None, sample)["space_history"]["rows"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }
}
