
use super::*;

impl VoadApp {
    pub(super) fn render_tablespaces(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let mut copy = false;
        ui.horizontal_wrapped(|ui| {
            if toad_icons::icon_text_btn(ui, toad_icons::REFRESH, "Refresh", false).clicked() {
                self.load_tablespaces(ctx);
            }
            copy = ui.button("Copy CSV").clicked();
            ui.add(
                theme::text_field(&mut self.workspace.tablespaces_filter)
                    .hint_text("Filter tablespaces/files"),
            );
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            for &(key, label) in TABLESPACE_TABS {
                let active = self.workspace.tablespaces_tab == key;
                if theme::modern_tab(ui, None, label, active, None).0.clicked() {
                    self.workspace.tablespaces_tab = key.into();
                }
            }
        });
        let selected_tablespace = self.workspace.tablespaces_selection.clone();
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
            let file = self.workspace.tablespaces_file.trim().to_owned();
            let size = self.workspace.tablespaces_size_mb;
            if ui
                .add_enabled(!file.is_empty(), egui::Button::new("Generate Resize DDL"))
                .clicked()
                && let Some(ddl) = tablespace_ddl(None, &file, size, temporary)
            {
                self.workspace.open_editor("Editor", ddl);
            }
            if ui
                .add_enabled(
                    selected_tablespace.is_some() && !file.is_empty(),
                    egui::Button::new("Generate Add Datafile DDL"),
                )
                .clicked()
                && let Some(ddl) =
                    tablespace_ddl(selected_tablespace.as_deref(), &file, size, temporary)
            {
                self.workspace.open_editor("Editor", ddl);
            }
        });
        ui.separator();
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
            if let Some(index) = render_toad_grid(
                ui,
                &format!("tablespaces_{tab}"),
                &cols,
                &rows,
                &mut self.workspace.grid_sorts,
                selected,
            ) {
                let row = &rows[index];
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
