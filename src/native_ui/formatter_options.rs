use super::*;
use crate::sql_engine::{FormatterOptions, FormatterProfiles, KeywordCase};
use std::io::{Read, Write};
use std::path::Path;

const KEY: &str = "formatter_profiles_v1";
const EXAMPLE: &str = "create or replace procedure sample is v number := 1; begin if v > 0 then v := v + 1; else null; end if; exception when others then raise; end sample;\n/";
const LOAD: (&str, &[u8]) = ("bytes://formatter_load.png", include_bytes!("../../assets/toad/icons/formatter_load.png"));
const SAVE: (&str, &[u8]) = ("bytes://formatter_save.png", include_bytes!("../../assets/toad/icons/formatter_save.png"));
const SAVE_AS: (&str, &[u8]) = ("bytes://formatter_save_as.png", include_bytes!("../../assets/toad/icons/formatter_save_as.png"));

pub(super) struct State {
    pub open: bool,
    applied: FormatterProfiles,
    draft: FormatterProfiles,
    name: String,
    path: String,
    example: String,
    category: &'static str,
    error: Option<String>,
    file_dialog: Option<(bool, String)>,
}

impl State {
    pub fn load(store: &UserStore) -> Self {
        let profiles: FormatterProfiles = store.load_tool_setting(KEY);
        let error = profiles.validate().err();
        let profiles = if error.is_some() { FormatterProfiles::default() } else { profiles };
        Self { open: false, applied: profiles.clone(), draft: profiles, name: String::new(), path: String::new(),
            example: EXAMPLE.into(), category: "Keywords", error, file_dialog: None }
    }

    pub fn options(&self) -> &FormatterOptions { self.applied.options() }

    fn apply(&mut self, store: &UserStore) -> Result<(), String> {
        self.draft.validate()?;
        store.save_tool_setting(KEY, &self.draft).map_err(|e| format!("Save formatter options: {e:#}"))?;
        self.applied = self.draft.clone();
        Ok(())
    }

    fn cancel(&mut self) { self.draft = self.applied.clone(); self.error = None; self.file_dialog = None; }

    fn new_profile(&mut self, rename: bool) -> Result<(), String> {
        if self.draft.profiles.contains_key(&self.name) { return Err("A profile with that name already exists.".into()); }
        let mut next = self.draft.clone();
        let options = next.options().clone();
        if rename { next.profiles.remove(&next.active); }
        next.profiles.insert(self.name.clone(), options);
        next.active = self.name.clone();
        next.validate()?;
        self.draft = next;
        Ok(())
    }

    fn delete_profile(&mut self) -> Result<(), String> {
        if self.draft.profiles.len() <= 1 { return Err("Keep at least one formatter profile.".into()); }
        self.draft.profiles.remove(&self.draft.active);
        self.draft.active = self.draft.profiles.keys().next().unwrap().clone();
        Ok(())
    }

    fn load_file(&mut self) -> Result<(), String> {
        let file = std::fs::File::open(&self.path).map_err(|e| format!("Load profiles: {e}"))?;
        let mut text = String::new();
        file.take(1_048_577).read_to_string(&mut text).map_err(|e| format!("Read profiles: {e}"))?;
        self.draft = FormatterProfiles::decode(&text)?;
        Ok(())
    }

    fn save_file(&self) -> Result<(), String> {
        self.draft.validate()?;
        let text = serde_json::to_vec_pretty(&self.draft).map_err(|e| e.to_string())?;
        write_file(Path::new(&self.path), &text)
    }

    pub fn render(&mut self, ui: &mut egui::Ui, store: &UserStore, status: &mut String) -> bool {
        ui.strong("Formatter");
        theme::status_label(ui, "Native VOAD profiles · QPS profile files are not supported");
        ui.horizontal_wrapped(|ui| {
            ui.label("Filename");
            ui.add(theme::text_field(&mut self.path).desired_width(280.).min_size(egui::vec2(240., 28.)))
                .on_hover_text("VOAD formatter profile JSON file. Load changes the draft; Apply activates it.");
        });
        let path_ready = !self.path.trim().is_empty();
        ui.horizontal_wrapped(|ui| {
            if toad_icons::toolbar_button(ui, LOAD, "Load…", true).clicked() { self.file_dialog = Some((false, self.path.clone())); }
            if toad_icons::toolbar_button(ui, SAVE, "Save", path_ready).clicked() {
                self.error = self.save_file().err();
                if self.error.is_none() { *status = format!("Formatter profiles saved to {}.", self.path); }
            }
            if toad_icons::toolbar_button(ui, SAVE_AS, "Save As…", true).clicked() { self.file_dialog = Some((true, self.path.clone())); }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Profile");
            egui::ComboBox::from_id_salt("formatter-profile").selected_text(&self.draft.active).show_ui(ui, |ui| {
                for name in self.draft.profiles.keys() { ui.selectable_value(&mut self.draft.active, name.clone(), name); }
            });
            ui.add(theme::text_field(&mut self.name).hint_text("Profile name").desired_width(140.).min_size(egui::vec2(120., 28.)));
            if ui.button("New").clicked() { self.error = self.new_profile(false).err(); }
            if ui.button("Rename").clicked() { self.error = self.new_profile(true).err(); }
            if ui.add_enabled(self.draft.profiles.len() > 1, theme::destructive_button(ui, "Delete")).clicked() {
                self.error = self.delete_profile().err();
            }
        });
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            for label in ["Keywords", "Indenting", "Tabs", "Linefeeds"] { ui.selectable_value(&mut self.category, label, label); }
        });
        let options = self.draft.profiles.get_mut(&self.draft.active).unwrap();
        match self.category {
            "Keywords" => { ui.horizontal(|ui| {
                ui.radio_value(&mut options.keyword_case, KeywordCase::Upper, "Uppercase");
                ui.radio_value(&mut options.keyword_case, KeywordCase::Lower, "Lowercase");
                ui.radio_value(&mut options.keyword_case, KeywordCase::Preserve, "Unchanged");
            }); }
            "Indenting" => { ui.horizontal(|ui| {
                ui.label("Spaces per indentation level");
                ui.add(egui::DragValue::new(&mut options.indent_spaces).range(1..=16));
            }); }
            "Tabs" => { ui.checkbox(&mut options.use_tabs, "Use tabs for indentation"); }
            _ => {
                ui.checkbox(&mut options.vertical_projection, "One SELECT column per line");
                ui.checkbox(&mut options.leading_commas, "Start multiline SELECT items with a comma");
                ui.checkbox(&mut options.then_on_new_line, "THEN on a new line in PL/SQL");
                ui.checkbox(&mut options.preserve_blank_lines, "Preserve blank lines");
                ui.horizontal(|ui| {
                    ui.label("SQL projection width");
                    ui.add(egui::DragValue::new(&mut options.projection_width).range(40..=240));
                });
            }
        }
        ui.collapsing("Editable preview source", |ui| {
            ui.add(egui::TextEdit::multiline(&mut self.example).font(egui::TextStyle::Monospace).desired_rows(4).desired_width(f32::INFINITY));
        });
        ui.label("Preview");
        match sql_engine::format_with_options(&self.example, self.draft.options(), false) {
            Ok(preview) => { egui::ScrollArea::both().id_salt("formatter-preview").max_height(190.).show(ui, |ui| { ui.monospace(preview); }); }
            Err(error) => { theme::error_banner(ui, error); }
        }
        if let Some(error) = &self.error { theme::error_banner(ui, error); }
        if let Some((saving, mut filename)) = self.file_dialog.clone() {
            let mut confirm = false;
            let mut cancel = false;
            let response = crate::native_ui::design::modal(ui.ctx(), ui.scope_id().with("formatter-file"), |ui| {
                    ui.strong(if saving { "Save Formatter Profiles As" } else { "Load Formatter Profiles" });
                    ui.label("VOAD profile filename (.json)");
                    ui.add(theme::text_field(&mut filename).desired_width(320.).min_size(egui::vec2(280., 28.)));
                    ui.horizontal(|ui| {
                        confirm = ui.add_enabled(!filename.trim().is_empty(), egui::Button::new(if saving { "Save" } else { "Load" })).clicked();
                        cancel = ui.button("Cancel").clicked();
                    });
                });
            self.file_dialog = Some((saving, filename.clone()));
            if confirm {
                let old_path = std::mem::replace(&mut self.path, filename);
                self.error = if saving { self.save_file() } else { self.load_file() }.err();
                if self.error.is_none() {
                    *status = if saving { format!("Formatter profiles saved to {}.", self.path) }
                        else { "Profiles loaded into the preview. Apply or OK activates them.".into() };
                    self.file_dialog = None;
                } else { self.path = old_path; }
            } else if cancel || response.should_close() { self.file_dialog = None; }
        }
        ui.separator();
        let mut close = false;
        ui.horizontal_wrapped(|ui| {
            for (label, exit) in [("Apply", false), ("OK", true)] {
                if ui.add(theme::primary_button(ui, label)).clicked() {
                    self.error = self.apply(store).err();
                    if self.error.is_none() { *status = format!("Formatter profile '{}' applied.", self.applied.active); close = exit; }
                }
            }
            if ui.button("Cancel").clicked() { self.cancel(); close = true; }
        });
        close
    }
}

fn write_file(path: &Path, data: &[u8]) -> Result<(), String> {
    let filename = path.file_name().ok_or("Choose a profile filename.")?.to_string_lossy();
    let temporary = path.with_file_name(format!(".{filename}.{}.tmp", uuid::Uuid::new_v4()));
    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&temporary)?;
        file.write_all(data)?;
        file.sync_all()?;
        std::fs::rename(&temporary, path)
    })();
    if result.is_err() { let _ = std::fs::remove_file(&temporary); }
    result.map_err(|e| format!("Save profiles: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn editor_uses_applied_profile_for_selection_and_leaves_other_statements_unchanged() {
        let (mut app, ctx) = super::super::tests::make_app();
        let original = "SELECT 7 FROM DUAL;\nBEGIN IF 1=1 THEN NULL; END IF; END;\nSELECT 9 FROM DUAL;";
        app.workspace.editor_tabs[0].sql = original.into();
        let start = original.find("BEGIN").unwrap();
        let end = original.find("\nSELECT 9").unwrap();
        app.formatter_options.draft.profiles.get_mut("Default").unwrap().keyword_case = KeywordCase::Lower;
        app.formatter_options.draft.profiles.get_mut("Default").unwrap().indent_spaces = 2;
        app.formatter_options.apply(&app.store).unwrap();
        editor_tools::set_cursor(&ctx, app.editor_id(), start..end);
        app.format_active_document(&ctx, false);
        assert_eq!(app.workspace.editor_tabs[0].sql,
            "SELECT 7 FROM DUAL;\nbegin\n  if 1 = 1 then\n    null;\n  end if;\nend;\nSELECT 9 FROM DUAL;");
        assert_eq!(app.workspace.editor_tabs.len(), 1);
        assert!(app.workspace.editor_tabs[0].last_query.is_none());
    }
    #[tokio::test]
    async fn profiles_apply_reload_cancel_import_export_and_reject_bad_files_without_losing_draft() {
        let (app, _) = super::super::tests::make_app();
        let mut state = State::load(&app.store);
        state.name = "Company".into();
        state.new_profile(false).unwrap();
        state.draft.profiles.get_mut("Company").unwrap().indent_spaces = 2;
        state.apply(&app.store).unwrap();
        assert_eq!(State::load(&app.store).options().indent_spaces, 2);
        state.draft.profiles.get_mut("Company").unwrap().indent_spaces = 8;
        state.cancel();
        assert_eq!(state.draft.options().indent_spaces, 2);
        let file = std::env::temp_dir().join(format!("voad-profile-{}.json", uuid::Uuid::new_v4()));
        state.path = file.to_string_lossy().into();
        state.save_file().unwrap();
        state.draft.profiles.get_mut("Company").unwrap().indent_spaces = 6;
        state.load_file().unwrap();
        assert_eq!(state.draft.options().indent_spaces, 2);
        std::fs::write(&file, "QPS 5.439 invalid profile").unwrap();
        assert!(state.load_file().is_err());
        assert_eq!(state.draft.options().indent_spaces, 2);
        state.name = "Company".into();
        assert!(state.new_profile(false).is_err());
        state.name = " ".into();
        assert!(state.new_profile(true).is_err());
        state.name = "Renamed".into();
        state.new_profile(true).unwrap();
        assert!(!state.draft.profiles.contains_key("Company"));
        assert_eq!(state.draft.active, "Renamed");
        state.delete_profile().unwrap();
        assert_eq!(state.draft.active, "Default");
        assert!(state.delete_profile().is_err());
        state.cancel();
        assert_eq!(state.draft.active, "Company");
        state.draft.profiles.get_mut("Company").unwrap().indent_spaces = 0;
        assert!(state.apply(&app.store).is_err());
        assert_eq!(state.options().indent_spaces, 2);
        assert_eq!(State::load(&app.store).options().indent_spaces, 2);
        std::fs::remove_file(file).unwrap();
    }

    #[tokio::test]
    #[ignore = "requires the disposable VOAD_TEST_ORACLE fixture"]
    async fn oracle_formatter_preserves_nested_plsql_and_executable_sql() -> Result<()> {
        let (app, _) = super::super::tests::make_app();
        let mut request = super::super::tests::oracle_request()?;
        assert_eq!(request.user, "VOAD_QA");
        request.read_only=false;
        let info = app.sessions.connect(request).await?;
        let live = app.sessions.get(&info.session_id).await?;
        let source = "declare v number := 0; procedure add_value(p in number) is begin v := v + p; end add_value; begin for i in 1..3 loop if mod(i,2) = 0 then add_value(i); else add_value(1); end if; end loop; begin if v <> 4 then raise_application_error(-20001,'formatter changed result'); end if; exception when no_data_found then null; end; end;";
        live.backend.execute_statement(source, 1).await?;
        for options in [FormatterOptions::default(), FormatterOptions { vertical_projection:true, leading_commas:true, indent_spaces: 2, use_tabs: true, keyword_case: KeywordCase::Lower, then_on_new_line: true, ..Default::default() }] {
            let formatted = sql_engine::format_with_options(source, &options, false).map_err(|e| anyhow::anyhow!("{e}"))?;
            live.backend.execute_statement(&formatted, 1).await?;
            let embedded = "declare v number; begin select count(*) into v from (select 1 as id from dual) where id = 1; if v <> 1 then raise_application_error(-20001, 'wrong query result'); end if; end;";
            let formatted = sql_engine::format_with_options(embedded, &options, false).map_err(|e| anyhow::anyhow!("{e}"))?;
            live.backend.execute_statement(&formatted, 1).await?;
            let query = "select case when 1=1 then q'[Mixed; --text]' else 'other' end as txt, (select count(*) from dual) as n from dual";
            let expected = live.backend.execute_statement(query, 10).await?;
            let formatted = sql_engine::format_with_options(query, &options, false).map_err(|e| anyhow::anyhow!("{e}"))?;
            let actual = live.backend.execute_statement(&formatted, 10).await?;
            assert_eq!(actual.rows, expected.rows);
        }
        assert!(live.backend.execute_statement("BEGIN IF 1=1 THEN NULL; END;", 1).await.is_err());
        live.backend.execute_statement("SELECT 1 FROM DUAL", 1).await?;
        app.sessions.disconnect(&info.session_id).await?;
        Ok(())
    }
}
