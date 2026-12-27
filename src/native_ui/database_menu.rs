#[path="spool_archives.rs"]
mod archives;
use super::database_menu_data::DATABASE;
use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Action {
    Branch,
    View(ActiveView),
    Analyze,
    Quest,
    Explain,
    SpoolScreen,
    SpoolFile,
    Workflow(&'static str),
}

pub(super) struct Entry {
    pub id: &'static str,
    pub label: &'static str,
    pub path: &'static str,
    pub begin_group: bool,
    pub action: Action,
    pub coverage: &'static str,
    pub children: &'static [Entry],
}

impl Entry {
    fn needs_connection(&self) -> bool {
        !matches!(
            self.action,
            Action::SpoolScreen
                | Action::SpoolFile
                | Action::Analyze
                | Action::Quest
                | Action::View(ActiveView::Editor)
        )
    }

    pub(super) fn enabled(&self, connected: bool) -> bool {
        connected || !self.needs_connection()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ExchangeMode {
    Export,
    Csv,
    Generate,
}

#[derive(Default)]
pub(super) struct State {
    screen: bool,
    print:Option<super::grid_analysis::PrintPreview>,
    select: std::collections::BTreeSet<String>,
    export: super::tool_files::Output,
    archives: archives::Archives,
    min_ms:u64,
    session:String,
    filter: String,
    offset: usize,
    confirm_clear: bool,
    clearing:std::collections::BTreeSet<String>,
    append: bool,
    rotate_mb: u32,
    last_read: Option<std::time::Instant>,
    entries: Vec<crate::models::SpoolEntry>,
    read_error: Option<String>,
    file_dialog: bool,
    file_path: String,
    file_error: Option<String>,
}

fn draw(
    ui: &mut egui::Ui,
    entries: &[Entry],
    connected: bool,
    screen: bool,
    file: bool,
) -> Option<&'static str> {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let text_color = ui.visuals().text_color();
    let width = entries
        .iter()
        .map(|entry| {
            ui.fonts_mut(|fonts| {
                fonts
                    .layout_no_wrap(entry.label.into(), font.clone(), text_color)
                    .size()
                    .x
                    + 68.
            })
        })
        .fold(160., f32::max);
    ui.set_min_width(width.min((ui.ctx().content_rect().width() - 40.).clamp(160., 620.)));
    let mut picked = None;
    for entry in entries {
        if entry.begin_group {
            ui.separator();
        }
        if entry.action == Action::Branch {
            egui::containers::menu::SubMenuButton::new((menu_gutter(), entry.label)).ui(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(entry.id)
                    .max_height((ui.ctx().content_rect().height() - 80.).clamp(120., 500.))
                    .show(ui, |ui| {
                        picked = draw(ui, entry.children, connected, screen, file);
                    });
            });
            continue;
        }
        if leaf_button(ui, entry, connected, screen, file).clicked() {
            picked = Some(entry.id);
            ui.close();
        }
    }
    picked
}

fn menu_gutter() -> egui::Atom<'static> {
    egui::Atom::paint(egui::vec2(16., 16.), |_, _| {})
}

fn leaf_button(
    ui: &mut egui::Ui,
    entry: &Entry,
    connected: bool,
    screen: bool,
    file: bool,
) -> egui::Response {
    let checked = match entry.action {
        Action::SpoolScreen => screen,
        Action::SpoolFile => file,
        _ => false,
    };
    let label = egui::RichText::new(entry.label);
    let button = match voad_icons::database::menu_icon(entry.id) {
        Some(icon) => egui::Button::image_and_text(voad_icons::img(ui, icon, 16.), label),
        None => egui::Button::new((menu_gutter(), label)),
    }
    .wrap_mode(egui::TextWrapMode::Truncate)
    .selected(checked);
    let reason = if !entry.enabled(connected) {
        "Connect to a database first."
    } else {
        entry.coverage
    };
    ui.add_enabled(entry.enabled(connected), button)
        .on_hover_text(format!("{}\n{reason}", entry.path))
}

fn find(entries: &'static [Entry], id: &str) -> Option<&'static Entry> {
    entries.iter().find_map(|entry| {
        if entry.id == id {
            Some(entry)
        } else {
            find(entry.children, id)
        }
    })
}

pub(super) fn entry(id: &str) -> Option<&'static Entry> {
    find(DATABASE.children, id)
}

impl VoadApp {
    pub(super) fn render_database_menu(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let connected = self.active_session_id.is_some();
        let mut picked = None;
        ui.menu_button(DATABASE.label, |ui| {
            picked = draw(
                ui,
                DATABASE.children,
                connected,
                self.options.spool_sql_to_screen,
                self.options.spool_sql_to_file,
            );
        });
        if let Some(id) = picked {
            self.dispatch_database_menu(ctx, id);
        }
    }

    pub(super) fn dispatch_database_menu(&mut self, ctx: &egui::Context, id: &str) {
        let Some(entry) = find(DATABASE.children, id) else {
            return;
        };
        if !entry.enabled(self.active_session_id.is_some()) {
            self.workspace.status_text = "Connect to a database first.".into();
            return;
        }
        match entry.action {
            Action::View(view) => self.switch_view(ctx, view),
            Action::Analyze => {
                let tab = &mut self.workspace.editor_tabs[self.workspace.active_editor_idx];
                tab.analyze();
                tab.bottom_tab = EditorBottomTab::CodeAnalysis;
                tab.tools.results_pane = ResultsPane::Docked;
                let id = tab.id;
                self.workspace.activate(WindowId::Editor(id));
            }
            Action::Quest => self.open_quest_for_editor(ctx),
            Action::Explain => {
                let id = self.workspace.editor_tabs[self.workspace.active_editor_idx].id;
                self.workspace.activate(WindowId::Editor(id));
                self.run_explain(ctx);
            }
            Action::SpoolScreen => {
                let mut options = self.options.clone();
                options.spool_sql_to_screen = !self.database_menu.screen;
                self.database_menu.last_read = None;
                match self.store.save_options(&options) {
                    Ok(()) => {
                        self.options = options;
                        self.database_menu.screen = self.options.spool_sql_to_screen;
                    }
                    Err(error) => {
                        self.workspace.status_text = format!("Save spool settings failed. {error}")
                    }
                }
            }
            Action::SpoolFile => {
                if self.options.spool_sql_to_file {
                    let mut options = self.options.clone();
                    options.spool_sql_to_file = false;
                    match self.store.save_options(&options) {
                        Ok(()) => self.options = options,
                        Err(error) => {
                            self.workspace.status_text =
                                format!("Save spool settings failed. {error}")
                        }
                    }
                } else {
                    self.database_menu.append = false;
                    self.database_menu.rotate_mb = self.options.spool_rotate_mb;
                    self.database_menu.file_path = self.options.spool_file_path.clone();
                    self.database_menu.file_error = None;
                    self.database_menu.file_dialog = true;
                }
            }
            Action::Workflow(id) => self.open_database_tool(id),
            Action::Branch => {}
        }
    }

    pub(super) fn render_database_menu_windows(&mut self, ctx: &egui::Context) {
        if let Ok(mut message) = self.store.capture_error.try_lock()
            && let Some(e) = message.take()
        {
            self.workspace.status_text = format!("Internal SQL recording failed. {e}");
        }
        if self.database_menu.file_dialog {
            let mut open = true;
            let mut enable = false;
            crate::native_ui::design::window("Spool SQL to File")
                .open(&mut open)
                .resizable(true)
                .show(ctx, |ui| {
                    ui.label("Record Editor and tool SQL. Statements can contain sensitive data.");
                    ui.label("File path");
                    if ui
                        .add(
                            theme::text_field(&mut self.database_menu.file_path)
                                .desired_width(420.),
                        )
                        .changed()
                    {
                        self.database_menu.append = false;
                        self.database_menu.file_error = None;
                    }
                    ui.checkbox(
                        &mut self.database_menu.append,
                        "Allow appending to an existing SQL, log or text file",
                    );
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Archive at");
                        ui.add(
                            egui::DragValue::new(&mut self.database_menu.rotate_mb)
                                .range(0..=102400)
                                .suffix(" MB"),
                        );
                        ui.weak("0 keeps a single file. Archives stay in the same folder.");
                    });
                    ui.collapsing("Archive history",|ui|{
                        self.database_menu.archives.show(ui,&self.database_menu.file_path,&self.rt);
                    });
                    if let Some(error) = &self.database_menu.file_error {
                        theme::error_banner(ui, error);
                    }
                    enable = ui
                        .add_enabled(
                            !self.database_menu.file_path.trim().is_empty(),
                            egui::Button::new("Enable"),
                        )
                        .clicked();
                });
            if enable {
                let path = spool_path(&self.database_menu.file_path);
                let result = path.and_then(|path| {
                    validate_target(&path, self.database_menu.append)?;
                    let mut options = self.options.clone();
                    options.spool_file_path = self.database_menu.file_path.trim().into();
                    options.spool_sql_to_file = true;
                    options.spool_rotate_mb = self.database_menu.rotate_mb;
                    self.store.save_options(&options)?;
                    self.options = options;
                    Ok(())
                });
                match result {
                    Ok(()) => open = false,
                    Err(error) => self.database_menu.file_error = Some(error.to_string()),
                }
            }
            self.database_menu.file_dialog = open;
        }
        let mut send = None;
        if self.database_menu.screen {
            super::grid_analysis::PrintPreview::show(ctx,egui::Id::unique("spool-print"),&mut self.database_menu.print);
            let mut open = true;
            crate::native_ui::design::window("Spool SQL")
                .open(&mut open)
                .default_size([680., 400.])
                .show(ctx, |ui| {
                    let m = &mut self.database_menu;
                    ui.collapsing("Spool options",|ui|{
                        let mut opts=self.options.clone();
                        let mut elapsed=!opts.spool_hide_elapsed;
                        let mut count=!opts.spool_hide_rows;
                        let mut changed=ui.checkbox(&mut elapsed,"Elapsed Time").changed();
                        changed|=ui.checkbox(&mut count,"Row Counts").changed();
                        changed|=ui.checkbox(&mut opts.spool_internal,"Include other Oracle catalog queries").changed();
                        changed|=ui.checkbox(&mut opts.spool_bind_values,"Substitute scalar Editor binds into SQL").changed();
                        ui.weak("Recorded values may contain sensitive data. Credential statements, sensitive bind names and unsupported types are excluded.");
                        if changed{
                            opts.spool_hide_elapsed = !elapsed;
                            opts.spool_hide_rows = !count;
                            match self.store.save_options(&opts){Ok(())=>self.options=opts,Err(e)=>m.read_error=Some(e.to_string())}
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add(
                                theme::text_field(&mut m.filter)
                                    .hint_text("SQL, session or status"),
                            )
                            .changed()
                        {
                            m.offset = 0;m.select.clear();m.confirm_clear=false;
                            m.last_read = None;
                        }
                        let session=ui.add(theme::text_field(&mut m.session).desired_width(124.).hint_text("Exact session")).changed();
                        let elapsed=ui.add(egui::DragValue::new(&mut m.min_ms).range(0..=86_400_000).prefix("Min ").suffix(" ms")).changed();
                        if session||elapsed{m.offset=0;m.select.clear();m.confirm_clear=false;m.last_read=None;}
                        if ui
                            .add_enabled(m.offset > 0, egui::Button::new("Newer"))
                            .clicked()
                        {
                            m.offset = m.offset.saturating_sub(100);
                            m.last_read = None;
                        }
                        if ui
                            .add_enabled(m.entries.len() > 100, egui::Button::new("Older"))
                            .clicked()
                        {
                            m.offset += 100;
                            m.last_read = None;
                        }
                        if ui.button("Refresh").clicked() {
                            m.last_read = None;
                        }
                        if ui.add_enabled(!m.select.is_empty(),egui::Button::new("Remove selected…")).clicked(){
                            m.clearing=m.select.clone();m.confirm_clear=true;
                        }
                        if ui.button("Clear history…").clicked() {
                            m.clearing.clear();
                            m.confirm_clear = true;
                        }
                    });
                    if m.confirm_clear {
                        ui.horizontal_wrapped(|ui| {
                            let all=m.clearing.is_empty();
                            if all{ui.label("Clear all local spool entries across sessions? Files are kept.");}
                            else{ui.label(format!("Remove {} selected entries? Log files are kept.",m.clearing.len()));}
                            if ui.button(if all{"Clear all"}else{"Remove entries"}).clicked() {
                                let result=if all{self.store.clear_spool()}else{self.store.clear_selected_spool(&m.clearing)};
                                match result {
                                    Ok(()) => {
                                        m.offset = 0;m.select.clear();
                                        m.last_read = None;
                                    }
                                    Err(e) => m.read_error = Some(e.to_string()),
                                }
                                m.confirm_clear = false;
                            }
                            if ui.button("Cancel").clicked() {
                                m.confirm_clear = false;
                            }
                        });
                    }
                    if m.last_read
                        .is_none_or(|time| m.offset == 0 && time.elapsed().as_secs() >= 1)
                    {
                        m.last_read = Some(std::time::Instant::now());
                        match self.store.spool_filtered(&m.filter,m.session.trim(),m.min_ms, m.offset, 101) {
                            Ok(rows) => {
                                m.entries = rows;
                                m.read_error = None;
                            }
                            Err(e) => {
                                m.entries.clear();
                                m.read_error = Some(e.to_string());
                            }
                        }
                    }
                    if m.offset == 0 {
                        ctx.request_repaint_after(std::time::Duration::from_secs(1));
                    }
                    if let Some(e) = &m.read_error {
                        theme::error_banner(ui, e);
                    }
                    if m.entries.is_empty() {
                        ui.weak("No matching statements.");
                    } else {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(format!(
                                "Entries {}–{}",
                                m.offset + 1,
                                m.offset + m.entries.len().min(100)
                            ));
                            if ui.button("Print page…").clicked(){
                                let entries=m.entries.iter().take(100).map(|e|format!("{}  {}  {}\n{}\n",e.timestamp,e.session_label,e.status,e.sql)).collect::<Vec<_>>();
                                m.print=Some(super::grid_analysis::PrintPreview::text("Spool SQL",entries.iter().flat_map(|s|s.lines())));
                            }
                            if ui.button("Copy page").clicked() {
                                ctx.copy_text(
                                    m.entries
                                        .iter()
                                        .take(100)
                                        .map(|e| e.sql.as_str())
                                        .collect::<Vec<_>>()
                                        .join("\n\n"),
                                );
                            }
                        });
                    }
                    let load=|selected:bool|->anyhow::Result<String>{
                        let mut entries=self.store.spool_filtered(&m.filter,m.session.trim(),m.min_ms,0,100_001)?;
                        anyhow::ensure!(entries.len()<=100_000,"Narrow the filter to fewer than 100,001 entries.");
                        entries.reverse();
                        let rows=entries.into_iter().filter(|e|!selected||m.select.contains(&e.id)).map(|e|e.sql).collect::<Vec<_>>();
                        anyhow::ensure!(!rows.is_empty(),"No statements selected.");
                        Ok(rows.join("\n\n"))
                    };
                    ui.horizontal_wrapped(|ui|{
                        let connected=self.active_session_id.is_some();
                        if ui.add_enabled(connected&&!m.entries.is_empty(),egui::Button::new("Send all to Editor")).clicked(){send=Some(load(false));}
                        if ui.add_enabled(connected&&!m.select.is_empty(),egui::Button::new(format!("Send selected ({})",m.select.len()))).clicked(){send=Some(load(true));}
                        if ui.add_enabled(connected&&!m.entries.is_empty(),egui::Button::new("Send last to Editor")).clicked(){
                            send=Some(self.store.spool_filtered(&m.filter,m.session.trim(),m.min_ms,0,1).and_then(|rows|rows.into_iter().next().map(|e|e.sql).ok_or_else(||anyhow::anyhow!("No matching statement."))));
                        }
                    });
                    ui.collapsing("Save filtered history",|ui|{
                        if ui.add_enabled(!m.select.is_empty(),egui::Button::new("Copy selected SQL")).clicked(){
                            match load(true){Ok(sql)=>ctx.copy_text(sql),Err(e)=>m.read_error=Some(e.to_string())}
                        }
                        m.export.controls(ui,"sql",false,||load(false));
                    });
                    egui::ScrollArea::both().show(ui, |ui| {
                        for entry in m.entries.iter().take(100) {
                            ui.horizontal(|ui| {
                                let mut checked=m.select.contains(&entry.id);
                                if ui.checkbox(&mut checked,"").changed(){if checked{m.select.insert(entry.id.clone());}else{m.select.remove(&entry.id);}}
                                let mut label=format!("{} · {} · {}",entry.timestamp,entry.session_label,entry.status);
                                if !self.options.spool_hide_elapsed{label.push_str(&format!(" · {} ms",entry.elapsed_ms));}
                                if !self.options.spool_hide_rows&&!entry.rows_info.is_empty(){label.push_str(&format!(" · {}",entry.rows_info));}
                                ui.weak(label);
                                if ui.small_button("Copy").clicked() {
                                    ctx.copy_text(entry.sql.clone());
                                }
                            });
                            ui.code(&entry.sql);
                            ui.separator();
                        }
                    });
                });
            self.database_menu.screen = open;
            if let Some(result) = send {
                match result {
                    Ok(sql) => self.workspace.open_editor("Spool SQL", sql),
                    Err(e) => self.database_menu.read_error = Some(e.to_string()),
                }
            }
        }
    }
}

fn validate_target(path: &std::path::Path, append: bool) -> anyhow::Result<()> {
    anyhow::ensure!(
        path.extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "sql" | "log" | "txt")),
        "Choose a .sql, .log or .txt file."
    );
    if let Ok(meta) = path.symlink_metadata() {
        anyhow::ensure!(
            meta.is_file() && append,
            "Choose a new file or allow appending to an existing file."
        );
    }
    std::fs::OpenOptions::new()
        .create(true)
        .create_new(!append)
        .append(true)
        .open(path)?;
    Ok(())
}

pub(super) fn spool_path(input: &str) -> anyhow::Result<std::path::PathBuf> {
    let input = input.trim();
    anyhow::ensure!(!input.is_empty(), "Enter a file path.");
    if let Some(rest) = input
        .strip_prefix("~/")
        .or_else(|| input.strip_prefix("~\\"))
    {
        return Ok(dirs::home_dir()
            .ok_or_else(|| anyhow::anyhow!("Home directory is unavailable."))?
            .join(rest));
    }
    Ok(input.into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn spool_rotation_preserves_original_and_hides_credential_statements() -> anyhow::Result<()> {
        let store = UserStore::from_connection(rusqlite::Connection::open_in_memory()?)?;
        let mut opts = store.get_options()?;
        let dir = std::env::temp_dir().join(format!("voad-rotate-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir)?;
        let log = dir.join("test.sql");
        std::fs::write(&log, "a".repeat(1024 * 1024))?;
        opts.spool_file_path = log.to_string_lossy().into();
        opts.spool_sql_to_file = true;
        opts.spool_internal = true;
        opts.spool_rotate_mb = 1;
        opts.spool_hide_rows = true;
        opts.spool_hide_elapsed = true;
        store.save_options(&opts)?;
        store.add_spool(
            "QA",
            "alter user u identified by DO_NOT_LOG",
            6,
            "OK",
            "42 rows",
        )?;
        let text = std::fs::read_to_string(&log)?;
        assert!(
            text.contains("omitted")
                && !text.contains("DO_NOT_LOG")
                && !text.contains("42 rows")
                && !text.contains("6 ms")
        );
        assert_eq!(std::fs::read_dir(&dir)?.count(), 2);
        assert!(!store.list_spool()?[0].sql.contains("DO_NOT_LOG"));
        let locked=std::fs::File::options().read(true).write(true).open(&log)?;
        locked.try_lock()?;
        assert!(store.add_spool("QA","select 1 from dual",1,"OK","").is_err());
        drop(locked);
        assert_eq!(std::fs::read_to_string(&log)?,text);
        let entries=store.list_spool()?;
        assert_eq!(entries.len(),2);
        store.clear_selected_spool(&[entries[0].id.clone()].into_iter().collect())?;
        assert_eq!(store.list_spool()?[0].id,entries[1].id);
        assert!(store.clear_selected_spool(&Default::default()).is_err());
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }
    #[test]
    fn independent_spool_destinations_and_paging() -> anyhow::Result<()> {
        let store = UserStore::from_connection(rusqlite::Connection::open_in_memory()?)?;
        let mut opts = store.get_options()?;
        opts.spool_sql_to_screen = true;
        opts.spool_sql_to_file = false;
        store.save_options(&opts)?;
        for i in 0..306 {
            store.add_spool(
                "QA",
                &format!("select {i}"),
                0,
                if i == 0 { "ERROR" } else { "OK" },
                "",
            )?;
        }
        assert_eq!(store.spool_page("qa", 305, 1)?[0].sql, "select 0");
        let entry=store.spool_page("",0,1)?.remove(0);
        assert!(store.spool_filtered("",&entry.session_label,entry.elapsed_ms,0,1)?.len()==1);
        assert!(store.spool_filtered("","qa-not-present",0,0,1)?.is_empty());
        assert!(store.spool_filtered("","",86_400_000,0,1)?.is_empty());
        assert_eq!(store.spool_page("error", 0, 100)?.len(), 1);
        let path = std::env::temp_dir().join(format!("voad-{}.log", uuid::Uuid::new_v4()));
        assert!(validate_target(&path.with_extension("exe"), true).is_err());
        validate_target(&path, false)?;
        assert!(validate_target(&path, false).is_err());
        validate_target(&path, true)?;
        opts.spool_sql_to_screen = false;
        opts.spool_sql_to_file = true;
        opts.spool_file_path = path.to_string_lossy().into();
        store.save_options(&opts)?;
        store.add_spool("QA", "select 999", 1, "OK", "")?;
        assert!(store.spool_page("999", 0, 1)?.is_empty());
        store.clear_spool()?;
        assert!(store.list_spool()?.is_empty());
        assert!(std::fs::read_to_string(&path)?.contains("select 999"));
        std::fs::remove_file(path)?;
        Ok(())
    }

    use super::*;

    fn flatten<'a>(entries: &'a [Entry], output: &mut Vec<&'a Entry>) {
        for entry in entries {
            output.push(entry);
            flatten(entry.children, output);
        }
    }

    #[test]
    fn database_menu_matches_all_dfm_rows_and_separator_positions() {
        let mut entries = vec![&DATABASE];
        flatten(DATABASE.children, &mut entries);
        let inventory = include_str!("../../docs/toad_database_menu_inventory.tsv");
        let rows: Vec<_> = inventory.lines().skip(1).collect();
        assert_eq!(rows.len(), 144);
        assert_eq!(entries.len(), rows.len());
        let mut ids = std::collections::HashSet::new();
        for (entry, row) in entries.into_iter().zip(rows) {
            let fields: Vec<_> = row.split('\t').collect();
            assert_eq!(entry.path, fields[0]);
            assert_eq!(entry.id, fields[2]);
            assert_eq!(entry.label, fields[3]);
            assert_eq!(entry.begin_group, fields[7] == "true");
            assert_eq!(entry.children.is_empty(), fields[8] != "submenu");
            assert!(ids.insert(entry.id));
        }
        assert_eq!(
            DATABASE
                .children
                .iter()
                .map(|entry| entry.label)
                .collect::<Vec<_>>(),
            [
                "Editor",
                "Schema Browser",
                "Administer",
                "Compare",
                "Create",
                "Diagnose",
                "Export",
                "Import",
                "Monitor",
                "Optimize",
                "Report",
                "Spool SQL"
            ]
        );
    }

    async fn exercise_command(id: &str) {
        let (mut app, ctx) = super::super::tests::make_app();
        app.show_login_modal = false;
        let entry = find(DATABASE.children, id).unwrap();
        assert!(entry.children.is_empty());
        let original_sql = app.workspace.editor_tabs[0].sql.clone();
        let windows = app.workspace.windows.clone();
        app.dispatch_database_menu(&ctx, id);
        if !entry.enabled(false) {
            assert_eq!(app.workspace.windows, windows);
            assert_eq!(app.workspace.editor_tabs[0].sql, original_sql);
            assert!(app.workspace.status_text.contains("Connect"));
        }
        let mut request = app.login_req.clone();
        request.method = ConnectMethod::Sandbox;
        app.connect_request(&ctx, request);
        tokio::time::timeout(Duration::from_secs(5), async {
            while app.active_session_id.is_none() {
                tokio::time::sleep(Duration::from_millis(5)).await;
                app.poll_async(&ctx);
            }
        })
        .await
        .unwrap();
        app.dispatch_database_menu(&ctx, id);
        match entry.action {
            Action::View(view) => assert_eq!(app.workspace.view(), Some(view)),
            Action::Analyze => assert!(app.workspace.editor_tabs[0].last_analysis.is_some()),
            Action::Quest => {
                assert!(app.workspace.quest_handoff.is_some());
                assert_eq!(app.workspace.view(), Some(ActiveView::AdvancedOptimizer));
            }
            Action::SpoolFile => assert!(app.database_menu.file_dialog),
            Action::SpoolScreen => assert_eq!(
                app.store.get_options().unwrap().spool_sql_to_screen,
                app.options.spool_sql_to_screen
            ),
            Action::Explain => {}
            Action::Workflow(id) => {
                assert!(crate::db::database_tools::definition(id).is_some());
                assert_eq!(
                    app.workspace.active_window,
                    Some(WindowId::DatabaseTool(id))
                );
            }
            Action::Branch => unreachable!(),
        }
        assert_eq!(app.workspace.editor_tabs[0].sql, original_sql);
    }

    #[test]
    fn every_leaf_button_respects_pointer_input_and_connection_state() {
        let mut entries = Vec::new();
        flatten(DATABASE.children, &mut entries);
        for entry in entries
            .into_iter()
            .filter(|entry| entry.children.is_empty())
        {
            for dark in [true, false] {
                for connected in [true, false] {
                    let ctx = egui::Context::default();
                    theme::apply_theme(&ctx, dark);
                    let mut rect = egui::Rect::NOTHING;
                    let mut clicked = false;
                    let mut frame = |events| {
                        let mut output = ctx.run_ui(
                            egui::RawInput {
                                screen_rect: Some(egui::Rect::from_min_size(
                                    egui::Pos2::ZERO,
                                    egui::vec2(680., 480.),
                                )),
                                events,
                                ..Default::default()
                            },
                            |ui| {
                                let response = leaf_button(ui, entry, connected, false, false);
                                rect = response.rect;
                                clicked = response.clicked();
                            },
                        );
                        output.textures_delta.clear();
                        assert!(
                            output
                                .shapes
                                .iter()
                                .all(|shape| shape.clip_rect.is_finite())
                        );
                        (rect, clicked)
                    };
                    let (rect, _) = frame(vec![]);
                    let pos = rect.center();
                    let pointer = |pressed| egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    };
                    frame(vec![egui::Event::PointerMoved(pos), pointer(true)]);
                    let (_, clicked) = frame(vec![pointer(false)]);
                    assert_eq!(clicked, entry.enabled(connected), "{}", entry.path);
                }
            }
        }
    }

    #[tokio::test]
    async fn editor_jobs_record_spool_and_errors_stay_with_the_source_editor() {
        let (mut app, ctx) = super::super::tests::make_app();
        app.show_login_modal = false;
        let mut request = app.login_req.clone();
        request.method = ConnectMethod::Sandbox;
        app.connect_request(&ctx, request);
        tokio::time::timeout(Duration::from_secs(5), async {
            while app.active_session_id.is_none() {
                tokio::time::sleep(Duration::from_millis(5)).await;
                app.poll_async(&ctx);
            }
        })
        .await
        .unwrap();
        app.options.spool_sql_to_screen = true;
        app.options.spool_sql_to_file = false;
        app.store.save_options(&app.options).unwrap();
        let id = app.workspace.editor_tabs[0].id;
        app.workspace.editor_tabs[0].sql = "SELECT 7 FROM DUAL".into();
        app.launch_editor_job(
            &ctx,
            "SELECT 7 FROM DUAL".into(),
            vec![],
            false,
            Default::default(),
        );
        tokio::time::timeout(Duration::from_secs(5), async {
            while app.store.list_spool().unwrap().is_empty() {
                tokio::time::sleep(Duration::from_millis(5)).await;
                app.poll_async(&ctx);
            }
        })
        .await
        .unwrap();
        let entries = app.store.list_spool().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].sql, "SELECT 7 FROM DUAL");
        assert_eq!(entries[0].status, "OK");
        app.workspace.open_editor("Editor", "other".into());
        let session = app.active_session_id.clone().unwrap();
        app.receive_workspace_msg(
            &ctx,
            &session,
            WorkspaceMsg::SpoolError(id, 1, "Access denied".into()),
        );
        assert!(
            app.workspace.editor_tabs[0]
                .tools
                .diagnostics
                .iter()
                .any(|entry| entry.operation == "SQL spool"
                    && entry.message.contains("Access denied"))
        );
        assert!(
            !app.workspace.editor_tabs[1]
                .tools
                .diagnostics
                .iter()
                .any(|entry| entry.operation == "SQL spool"
                    && entry.message.contains("Access denied"))
        );
    }

    #[tokio::test]
    async fn unknown_action_does_not_change_the_workspace() {
        let (mut app, ctx) = super::super::tests::make_app();
        let sql = app.workspace.editor_tabs[0].sql.clone();
        let status = app.workspace.status_text.clone();
        app.dispatch_database_menu(&ctx, "unknown-command");
        assert_eq!(app.workspace.editor_tabs[0].sql, sql);
        assert_eq!(app.workspace.status_text, status);
    }

    #[test]
    fn spool_preserves_sql_and_reports_file_failure() -> anyhow::Result<()> {
        let store = UserStore::from_connection(rusqlite::Connection::open_in_memory()?)?;
        let mut options = store.get_options()?;
        options.spool_sql_to_file = false;
        store.save_options(&options)?;
        store.add_spool("test", "select 'a;b' from dual", 10, "OK", "1")?;
        assert_eq!(store.list_spool()?[0].sql, "select 'a;b' from dual");
        let directory =
            std::env::temp_dir().join(format!("voad-menu-spool-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&directory)?;
        options.spool_file_path = directory.join("spool.sql").to_string_lossy().into();
        options.spool_sql_to_file = true;
        store.save_options(&options)?;
        let sql = "BEGIN\n  NULL;\nEND;\n/";
        store.add_spool("test", sql, 1, "OK", "")?;
        let written = std::fs::read_to_string(&options.spool_file_path)?;
        assert!(written.contains(sql));
        assert!(!written.contains("/;"));
        options.spool_file_path = directory.to_string_lossy().into();
        store.save_options(&options)?;
        assert!(store.add_spool("test", "select 1", 1, "OK", "").is_err());
        assert!(spool_path("  ").is_err());
        assert_eq!(spool_path("a~b.sql")?, std::path::PathBuf::from("a~b.sql"));
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }
    #[tokio::test]
    async fn command_mprocedureeditor() {
        exercise_command("mProcedureEditor").await;
    }

    #[tokio::test]
    async fn command_objects1() {
        exercise_command("Objects1").await;
    }

    #[tokio::test]
    async fn command_asmmanager1() {
        exercise_command("ASMManager1").await;
    }

    #[tokio::test]
    async fn command_auditobjects1() {
        exercise_command("AuditObjects1").await;
    }

    #[tokio::test]
    async fn command_auditsql1() {
        exercise_command("AuditSQL1").await;
    }

    #[tokio::test]
    async fn command_mmultipleobjectprivs() {
        exercise_command("mMultipleObjectPrivs").await;
    }

    #[tokio::test]
    async fn command_nlsparameters1() {
        exercise_command("NLSParameters1").await;
    }

    #[tokio::test]
    async fn command_oracleparameters1() {
        exercise_command("OracleParameters1").await;
    }

    #[tokio::test]
    async fn command_redologmanager1() {
        exercise_command("RedoLogManager1").await;
    }

    #[tokio::test]
    async fn command_tablespaces1() {
        exercise_command("TableSpaces1").await;
    }

    #[tokio::test]
    async fn command_mdatacompare() {
        exercise_command("mDataCompare").await;
    }

    #[tokio::test]
    async fn command_mcomparemultipletables() {
        exercise_command("mCompareMultipleTables").await;
    }

    #[tokio::test]
    async fn command_mcomparedatabases() {
        exercise_command("mCompareDatabases").await;
    }

    #[tokio::test]
    async fn command_tableduplicates1() {
        exercise_command("TableDuplicates1").await;
    }

    #[tokio::test]
    async fn command_bbcomparemultipleschemas() {
        exercise_command("bbCompareMultipleSchemas").await;
    }

    #[tokio::test]
    async fn command_msingleobjectcompare() {
        exercise_command("mSingleObjectCompare").await;
    }

    #[tokio::test]
    async fn command_mconstraint() {
        exercise_command("mConstraint").await;
    }

    #[tokio::test]
    async fn command_mdblink() {
        exercise_command("mDBLink").await;
    }

    #[tokio::test]
    async fn command_mindex() {
        exercise_command("mIndex").await;
    }

    #[tokio::test]
    async fn command_mtable() {
        exercise_command("mTable").await;
    }

    #[tokio::test]
    async fn command_mtablespace() {
        exercise_command("mTablespace").await;
    }

    #[tokio::test]
    async fn command_muser() {
        exercise_command("mUser").await;
    }

    #[tokio::test]
    async fn command_mview() {
        exercise_command("mView").await;
    }

    #[tokio::test]
    async fn command_mschedulerchains() {
        exercise_command("mSchedulerChains").await;
    }

    #[tokio::test]
    async fn command_job1() {
        exercise_command("Job1").await;
    }

    #[tokio::test]
    async fn command_mschedulerjobs() {
        exercise_command("mSchedulerJobs").await;
    }

    #[tokio::test]
    async fn command_mschedulerjobclasses() {
        exercise_command("mSchedulerJobClasses").await;
    }

    #[tokio::test]
    async fn command_mschedulerprograms() {
        exercise_command("mSchedulerPrograms").await;
    }

    #[tokio::test]
    async fn command_mschedulerschedules() {
        exercise_command("mSchedulerSchedules").await;
    }

    #[tokio::test]
    async fn command_mschedulerwindows() {
        exercise_command("mSchedulerWindows").await;
    }

    #[tokio::test]
    async fn command_mschedulerwindowgroups() {
        exercise_command("mSchedulerWindowGroups").await;
    }

    #[tokio::test]
    async fn command_manalyticview() {
        exercise_command("mAnalyticView").await;
    }

    #[tokio::test]
    async fn command_mattributedimension() {
        exercise_command("mAttributeDimension").await;
    }

    #[tokio::test]
    async fn command_mauditpolicy() {
        exercise_command("mAuditPolicy").await;
    }

    #[tokio::test]
    async fn command_mcluster() {
        exercise_command("mCluster").await;
    }

    #[tokio::test]
    async fn command_collection1() {
        exercise_command("Collection1").await;
    }

    #[tokio::test]
    async fn command_mcontext() {
        exercise_command("mContext").await;
    }

    #[tokio::test]
    async fn command_mdimension() {
        exercise_command("mDimension").await;
    }

    #[tokio::test]
    async fn command_mhierarchy() {
        exercise_command("mHierarchy").await;
    }

    #[tokio::test]
    async fn command_minmemoryjoingroup() {
        exercise_command("mInMemoryJoinGroup").await;
    }

    #[tokio::test]
    async fn command_mmaterializedview() {
        exercise_command("mMaterializedView").await;
    }

    #[tokio::test]
    async fn command_msnapshotlog() {
        exercise_command("mSnapshotLog").await;
    }

    #[tokio::test]
    async fn command_object1() {
        exercise_command("Object1").await;
    }

    #[tokio::test]
    async fn command_mpolicy() {
        exercise_command("mPolicy").await;
    }

    #[tokio::test]
    async fn command_mpolicygroup() {
        exercise_command("mPolicyGroup").await;
    }

    #[tokio::test]
    async fn command_mqueue() {
        exercise_command("mQueue").await;
    }

    #[tokio::test]
    async fn command_mqueuetable() {
        exercise_command("mQueueTable").await;
    }

    #[tokio::test]
    async fn command_mrefreshgroup() {
        exercise_command("mRefreshGroup").await;
    }

    #[tokio::test]
    async fn command_mredactionpolicy() {
        exercise_command("mRedactionPolicy").await;
    }

    #[tokio::test]
    async fn command_msequence() {
        exercise_command("mSequence").await;
    }

    #[tokio::test]
    async fn command_msynonym() {
        exercise_command("mSynonym").await;
    }

    #[tokio::test]
    async fn command_mtransformation() {
        exercise_command("mTransformation").await;
    }

    #[tokio::test]
    async fn command_mtrigger() {
        exercise_command("mTrigger").await;
    }

    #[tokio::test]
    async fn command_mzonemaps() {
        exercise_command("mZoneMaps").await;
    }

    #[tokio::test]
    async fn command_mcdbresourceplan() {
        exercise_command("mCDBResourcePlan").await;
    }

    #[tokio::test]
    async fn command_mcredential() {
        exercise_command("mCredential").await;
    }

    #[tokio::test]
    async fn command_mdirectory() {
        exercise_command("mDirectory").await;
    }

    #[tokio::test]
    async fn command_medition() {
        exercise_command("mEdition").await;
    }

    #[tokio::test]
    async fn command_mflashbackarchive() {
        exercise_command("mFlashbackArchive").await;
    }

    #[tokio::test]
    async fn command_mlibrary() {
        exercise_command("mLibrary").await;
    }

    #[tokio::test]
    async fn command_bbcreatepluggabledatabase() {
        exercise_command("bbCreatePluggableDatabase").await;
    }

    #[tokio::test]
    async fn command_mprofile() {
        exercise_command("mProfile").await;
    }

    #[tokio::test]
    async fn command_mresourcegroup() {
        exercise_command("mResourceGroup").await;
    }

    #[tokio::test]
    async fn command_mresourceplan() {
        exercise_command("mResourcePlan").await;
    }

    #[tokio::test]
    async fn command_mrole() {
        exercise_command("mRole").await;
    }

    #[tokio::test]
    async fn command_mrollbacksegment() {
        exercise_command("mRollbackSegment").await;
    }

    #[tokio::test]
    async fn command_munifiedauditpolicy() {
        exercise_command("mUnifiedAuditPolicy").await;
    }

    #[tokio::test]
    async fn command_malertlogviewer() {
        exercise_command("mAlertLogViewer").await;
    }

    #[tokio::test]
    async fn command_miruncodexpert() {
        exercise_command("miRunCodeXpert").await;
    }

    #[tokio::test]
    async fn command_healthcheck1() {
        exercise_command("HealthCheck1").await;
    }

    #[tokio::test]
    async fn command_mlogminer() {
        exercise_command("mLogMiner").await;
    }

    #[tokio::test]
    async fn command_mlogswitchfrequencymap() {
        exercise_command("mLogSwitchFrequencyMap").await;
    }

    #[tokio::test]
    async fn command_msegmentadvisor() {
        exercise_command("mSegmentAdvisor").await;
    }

    #[tokio::test]
    async fn command_dxbbprojectlucy() {
        exercise_command("dxbbProjectLucy").await;
    }

    #[tokio::test]
    async fn command_tablespacemap1() {
        exercise_command("TablespaceMap1").await;
    }

    #[tokio::test]
    async fn command_dxbarbutton3() {
        exercise_command("dxBarButton3").await;
    }

    #[tokio::test]
    async fn command_bbtracefilebrowser() {
        exercise_command("bbTraceFileBrowser").await;
    }

    #[tokio::test]
    async fn command_mundoadvisor() {
        exercise_command("mUndoAdvisor").await;
    }

    #[tokio::test]
    async fn command_dxbarbutton17() {
        exercise_command("dxBarButton17").await;
    }

    #[tokio::test]
    async fn command_mdatasubsetwizard() {
        exercise_command("mDataSubsetWizard").await;
    }

    #[tokio::test]
    async fn command_bbexportddl() {
        exercise_command("bbExportDDL").await;
    }

    #[tokio::test]
    async fn command_dxexportfilebrowser() {
        exercise_command("dxExportFileBrowser").await;
    }

    #[tokio::test]
    async fn command_mexportwizard() {
        exercise_command("mExportWizard").await;
    }

    #[tokio::test]
    async fn command_mgeneratedatabasescript() {
        exercise_command("mGenerateDatabaseScript").await;
    }

    #[tokio::test]
    async fn command_mgenerateschemascript() {
        exercise_command("mGenerateSchemaScript").await;
    }

    #[tokio::test]
    async fn command_exporttableasflatfile1() {
        exercise_command("ExportTableasFlatFile1").await;
    }

    #[tokio::test]
    async fn command_dxbarbutton18() {
        exercise_command("dxBarButton18").await;
    }

    #[tokio::test]
    async fn command_bbgeneratedata() {
        exercise_command("bbGenerateData").await;
    }

    #[tokio::test]
    async fn command_importtabledata() {
        exercise_command("ImportTableData").await;
    }

    #[tokio::test]
    async fn command_importutilitywizard1() {
        exercise_command("ImportUtilityWizard1").await;
    }

    #[tokio::test]
    async fn command_msqlloaderinterface() {
        exercise_command("mSQLLoaderInterface").await;
    }

    #[tokio::test]
    async fn command_datapumpmanager() {
        exercise_command("DataPumpManager").await;
    }

    #[tokio::test]
    async fn command_addmreport1() {
        exercise_command("AddmReport1").await;
    }

    #[tokio::test]
    async fn command_bbashbrowser() {
        exercise_command("bbASHBrowser").await;
    }

    #[tokio::test]
    async fn command_bbawrbrowser() {
        exercise_command("bbAWRBrowser").await;
    }

    #[tokio::test]
    async fn command_dxbarbutton8() {
        exercise_command("dxBarButton8").await;
    }

    #[tokio::test]
    async fn command_instancemonitor1() {
        exercise_command("InstanceMonitor1").await;
    }

    #[tokio::test]
    async fn command_dxbarbutton10() {
        exercise_command("dxBarButton10").await;
    }

    #[tokio::test]
    async fn command_mindexmonitoring() {
        exercise_command("mIndexMonitoring").await;
    }

    #[tokio::test]
    async fn command_databasemonitor1() {
        exercise_command("DatabaseMonitor1").await;
    }

    #[tokio::test]
    async fn command_dxbarbutton14() {
        exercise_command("dxBarButton14").await;
    }

    #[tokio::test]
    async fn command_traceoptimization1() {
        exercise_command("TraceOptimization1").await;
    }

    #[tokio::test]
    async fn command_dxbbstatspackbrowser() {
        exercise_command("dxbbStatsPackBrowser").await;
    }

    #[tokio::test]
    async fn command_dxbarbutton21() {
        exercise_command("dxBarButton21").await;
    }

    #[tokio::test]
    async fn command_mtopsessionfinder() {
        exercise_command("mTopSessionFinder").await;
    }

    #[tokio::test]
    async fn command_dxbarbutton24() {
        exercise_command("dxBarButton24").await;
    }

    #[tokio::test]
    async fn command_bbanalyzeobjects() {
        exercise_command("bbAnalyzeObjects").await;
    }

    #[tokio::test]
    async fn command_bbsinglestatementtuner() {
        exercise_command("bbSingleStatementTuner").await;
    }

    #[tokio::test]
    async fn command_bbautoindex() {
        exercise_command("bbAutoIndex").await;
    }

    #[tokio::test]
    async fn command_dxbarbutton19() {
        exercise_command("dxBarButton19").await;
    }

    #[tokio::test]
    async fn command_estimatetablesize1() {
        exercise_command("EstimateTableSize1").await;
    }

    #[tokio::test]
    async fn command_explainplanwindow1() {
        exercise_command("ExplainPlanWindow1").await;
    }

    #[tokio::test]
    async fn command_bboracletuningadvisor() {
        exercise_command("bbOracleTuningAdvisor").await;
    }

    #[tokio::test]
    async fn command_pinnedcode1() {
        exercise_command("PinnedCode1").await;
    }

    #[tokio::test]
    async fn command_profileranalysis1() {
        exercise_command("ProfilerAnalysis1").await;
    }

    #[tokio::test]
    async fn command_mrebuildmultipleindexes() {
        exercise_command("mRebuildMultipleIndexes").await;
    }

    #[tokio::test]
    async fn command_rebuildtable1() {
        exercise_command("RebuildTable1").await;
    }

    #[tokio::test]
    async fn command_manalyzechainedrows() {
        exercise_command("mAnalyzeChainedRows").await;
    }

    #[tokio::test]
    async fn command_dxbarbutton15() {
        exercise_command("dxBarButton15").await;
    }

    #[tokio::test]
    async fn command_coderoadmap() {
        exercise_command("CodeRoadMap").await;
    }

    #[tokio::test]
    async fn command_erdiagram() {
        exercise_command("ERDiagram").await;
    }

    #[tokio::test]
    async fn command_bbcxmetricshistory() {
        exercise_command("bbCXMetricsHistory").await;
    }

    #[tokio::test]
    async fn command_dxbarbutton4() {
        exercise_command("dxBarButton4").await;
    }

    #[tokio::test]
    async fn command_dxbarbutton1() {
        exercise_command("dxBarButton1").await;
    }

    #[tokio::test]
    async fn command_databrowser1() {
        exercise_command("DataBrowser1").await;
    }

    #[tokio::test]
    async fn command_sqlbuilder1() {
        exercise_command("SQLBuilder1").await;
    }

    #[tokio::test]
    async fn command_dxbarbutton20() {
        exercise_command("dxBarButton20").await;
    }

    #[tokio::test]
    async fn command_dxbarbutton29() {
        exercise_command("dxBarButton29").await;
    }

    #[tokio::test]
    async fn command_toscreen() {
        exercise_command("ToScreen").await;
    }

    #[tokio::test]
    async fn command_tofile() {
        exercise_command("ToFile").await;
    }
}
