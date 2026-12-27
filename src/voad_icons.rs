//! Original VOAD icons. Blender is only needed to rebuild the assets.
use eframe::egui;
pub mod database;

type Source = (&'static str, &'static [u8]);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Icon {
    pub name: &'static str,
    light: Source,
    dark: Source,
}
macro_rules! source {
    ($path:literal) => {
        (
            concat!("bytes://voad/", $path, ".png"),
            include_bytes!(concat!("../assets/icons/", $path, ".png")),
        )
    };
}
macro_rules! catalog {
    ($($id:ident => $file:literal),* $(,)?) => {
        $(pub const $id: Icon = Icon {
            name: $file,
            light: (concat!("bytes://voad/light/", $file, ".png"),include_bytes!(concat!("../assets/icons/light/",$file,".png"))),
            dark: (concat!("bytes://voad/dark/", $file, ".png"),include_bytes!(concat!("../assets/icons/dark/",$file,".png"))),
        };)*
        #[cfg(test)]
        const ALL:&[Icon]=&[$($id),*];
    };
}

pub const LOGO: Icon = Icon {
    name: "voad",
    light: source!("voad"),
    dark: source!("voad"),
};
pub fn window_png() -> &'static [u8] {
    LOGO.light.1
}

catalog! {
    EDITOR => "editor",
    SCHEMA_BROWSER => "schema_browser",
    SESSION_BROWSER => "session_browser",
    DB_BROWSER => "db_browser",
    TABLESPACES => "tablespaces",
    HEALTH_CHECK => "health_check",
    QUERY_BUILDER => "query_builder",
    ER_DIAGRAM => "er_diagram",
    CREATE_OBJ => "create_obj",
    COMPARE => "compare",
    IMPORT_GEN => "import_gen",
    EXPORT_DDL => "export_ddl",
    DIAGNOSE => "diagnose",
    TEAM_CODING => "team_coding",
    UTPLSQL => "utplsql",
    AUTOMATION => "automation",
    OPTIONS => "options",
    OBJECT_SEARCH => "object_search",
    NEW_CONN => "new_conn",
    COMMIT => "commit",
    ROLLBACK => "rollback",
    REFRESH => "refresh",
    RUN_STMT => "run_stmt",
    RUN_SCRIPT => "run_script",
    EXPLAIN_PLAN => "explain_plan",
    ANALYZE => "analyze",
    FORMAT => "format",
    RECALL => "recall",
    ED_STOP => "ed_stop",
    ED_MESSAGES => "ed_messages",
    ED_GRID => "ed_grid",
    GRID_COPY => "grid_copy",
    GRID_EXPORT => "grid_export",
    ED_TRACE => "ed_trace",
    ED_DBMS => "ed_dbms",
    ED_QUERY_VIEWER => "ed_query_viewer",
    ED_SQL => "ed_sql",
    ED_OPEN => "ed_open",
    ED_SAVE => "ed_save",
    ED_NAV => "ed_nav",
    ED_CONNECTION => "ed_connection",
    ED_CLOSE_TAB => "ed_close_tab",
    ED_NEW_PLSQL => "ed_new_plsql",
    ED_RELOAD_FILE => "ed_reload_file",
    ED_SAVE_AS => "ed_save_as",
    ED_SAVE_ALL => "ed_save_all",
    ED_MAKE_CODE => "ed_make_code",
    ED_STRIP_CODE => "ed_strip_code",
    MAIN_DISCONNECT => "main_disconnect",
    WORKSPACE_SAVE => "workspace_save",
    SCHEMA_CREATE => "schema_create",
    SCHEMA_ALTER => "schema_alter",
    SCHEMA_COLLAPSE => "schema_collapse",
    SCHEMA_EXPAND => "schema_expand",
    SCHEMA_OPEN_WINDOW => "schema_open_window",
    SESSION_CANCEL => "session_cancel",
    SESSION_KILL => "session_kill",
    SESSION_CANCEL_SQL => "session_cancel_sql",
    SESSION_TRACE_ON => "session_trace_on",
    SESSION_TRACE_OFF => "session_trace_off",
    SESSION_FILTER => "session_filter",
    SESSION_GROUP => "session_group",
    SESSION_COLUMNS => "session_columns",
    SESSION_LAYOUT => "session_layout",
    SESSION_DETAIL => "session_detail",
    SESSION_COPY_SQL => "session_copy_sql",
    SESSION_EDITOR => "session_editor",
    SESSION_SGA => "session_sga",
    SESSION_GO_TO => "session_go_to",
    SESSION_USER => "session_user",
    LOGIN_ADD => "login_add",
    LOGIN_EDIT => "login_edit",
    LOGIN_FIELDS => "login_fields",
    LOGIN_DELETE => "login_delete",
    LOGIN_TEST => "login_test",
    LOGIN_VIEW => "login_view",
    LOGIN_ORDER => "login_order",
    LOGIN_EXPORT => "login_export",
    LOGIN_IMPORT => "login_import",
    LOGIN_PING => "login_ping",
    ASM => "asm",
    AUDIT_OBJECTS => "audit_objects",
    AUDIT_SQL => "audit_sql",
    PRIVILEGES => "privileges",
    NLS => "nls",
    PARAMETERS => "parameters",
    REDO => "redo",
    DATA_COMPARE => "data_compare",
    TABLE_COMPARE => "table_compare",
    DATABASE_COMPARE => "database_compare",
    DUPLICATES => "duplicates",
    SCHEMA_COMPARE => "schema_compare",
    OBJECT_COMPARE => "object_compare",
    ALERT => "alert",
    LOG_MINER => "log_miner",
    LOG_MAP => "log_map",
    CLOUD => "cloud",
    SPACE_MAP => "space_map",
    TKPROF => "tkprof",
    TRACE_FILES => "trace_files",
    UNDO_ADVISOR => "undo_advisor",
    PUMP_EXPORT => "pump_export",
    EXPORT_FILES => "export_files",
    EXPORT_WIZARD => "export_wizard",
    DB_SCRIPT => "db_script",
    SCHEMA_SCRIPT => "schema_script",
    FLAT_FILE => "flat_file",
    PUMP_IMPORT => "pump_import",
    GENERATE_DATA => "generate_data",
    IMPORT_TABLE => "import_table",
    IMPORT_WIZARD => "import_wizard",
    INSTANCE_MONITOR => "instance_monitor",
    PROBE => "probe",
    INDEX_MONITOR => "index_monitor",
    DATABASE_MONITOR => "database_monitor",
    TRACE_OPT => "trace_opt",
    SQL_TRACKER => "sql_tracker",
    TOP_SESSIONS => "top_sessions",
    OPTIMIZATION => "optimization",
    ANALYZE_OBJECTS => "analyze_objects",
    TUNER => "tuner",
    AUTO_INDEX => "auto_index",
    REDEFINE => "redefine",
    ESTIMATE => "estimate",
    ADVISOR => "advisor",
    PINNED => "pinned",
    PROFILER => "profiler",
    REBUILD_INDEXES => "rebuild_indexes",
    REBUILD_TABLE => "rebuild_table",
    CHAINED_ROWS => "chained_rows",
    RESOURCE_SCHEDULE => "resource_schedule",
    CODE_ROADMAP => "code_roadmap",
    METRICS_HISTORY => "metrics_history",
    SCHEMA_DOC => "schema_doc",
    DATABASE_DOC => "database_doc",
    MASTER_DETAIL => "master_detail",
    REPORTS => "reports",
    SENSITIVE => "sensitive",
    FIND_PLANS => "find_plans",
    RETEST => "retest",
    CALCULATE => "calculate",
    SHRINK => "shrink",
    INDENT => "indent",
    UNINDENT => "unindent",
    BACK => "back",
    UP => "up",
    ADD_PDB => "add_pdb",
    NEW_SNAPSHOT => "new_snapshot",
    DROP_SNAPSHOT => "drop_snapshot",
    CLEAR_FILTERS => "clear_filters",
    REFRESH_DETAIL => "refresh_detail",
    REFRESH_ALL => "refresh_all",
    LEGEND => "legend",
    REFRESH_CURRENT => "refresh_current",
    DESKTOP_DELETE => "desktop_delete",
    FORECAST => "forecast",
    SPACE_LAUNCH => "space_launch",
    AWR => "awr",
    DROPDOWN => "dropdown",
    SETTINGS => "settings",
    EYE => "eye",
    HIDDEN => "hidden",
    SUN => "sun",
    MOON => "moon",
    MONITOR => "monitor",
    CHECK => "check",
    CLOSE => "close",
    STAR => "star",
    DATABASE => "database",
    VIEW => "view",
    DIRECTORY => "directory",
    ROLE => "role",
    LINK => "link",
    INDEX => "index",
    PACKAGE => "package",
    FUNCTION => "function",
    TRIGGER => "trigger",
    JOB => "job",
    SCHEDULE => "schedule",
    PROCEDURE => "procedure",
}
impl Icon {
    pub fn image(self, dark: bool, size: f32) -> egui::Image<'static> {
        let (uri, bytes) = if dark { self.dark } else { self.light };
        egui::Image::from_bytes(uri, bytes).fit_to_exact_size(egui::Vec2::splat(size))
    }
}
pub fn img(ui: &egui::Ui, icon: Icon, size: f32) -> egui::Image<'static> {
    icon.image(ui.visuals().dark_mode, size)
}
pub fn icon_btn(ui: &mut egui::Ui, icon: Icon, tooltip: &str) -> egui::Response {
    toolbar_button(ui, icon, tooltip, true)
}

pub fn toolbar_button(
    ui: &mut egui::Ui,
    icon: Icon,
    tooltip: &str,
    enabled: bool,
) -> egui::Response {
    let previous = ui.spacing().button_padding;
    ui.spacing_mut().button_padding.x = 4.;
    let response = ui.add_enabled(
        enabled,
        egui::Button::image(img(ui, icon, 16.))
            .frame_when_inactive(false)
            .min_size(egui::vec2(24., 24.)),
    );
    ui.spacing_mut().button_padding = previous;
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, tooltip));
    response.on_hover_text(tooltip)
}

pub fn split_button(
    ui: &mut egui::Ui,
    icon: Icon,
    tooltip: &str,
    enabled: bool,
    menu: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    split_control(ui, icon, None, tooltip, enabled, menu)
}

pub fn split_button_with_label(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    enabled: bool,
    menu: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    split_control(ui, icon, Some(label), label, enabled, menu)
}

fn split_control(
    ui: &mut egui::Ui,
    icon: Icon,
    label: Option<&str>,
    tooltip: &str,
    enabled: bool,
    menu: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    let (primary, arrow) = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            let primary = if let Some(label) = label {
                ui.add_enabled(
                    enabled,
                    egui::Button::image_and_text(img(ui, icon, 16.), label)
                        .frame_when_inactive(false),
                )
            } else {
                toolbar_button(ui, icon, tooltip, enabled)
            };
            ui.spacing_mut().button_padding.x = 3.;
            let arrow = ui.add_enabled(
                enabled,
                egui::Button::new("")
                    .frame_when_inactive(false)
                    .min_size(egui::vec2(12., 24.)),
            );
            let label = format!("{tooltip} options");
            arrow.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, &label));
            let alpha = if enabled { 255 } else { 120 };
            img(ui, DROPDOWN, 11.)
                .tint(egui::Color32::from_white_alpha(alpha))
                .paint_at(
                    ui,
                    egui::Rect::from_center_size(arrow.rect.center(), egui::Vec2::splat(11.)),
                );
            (primary, arrow.on_hover_text(label))
        })
        .inner;
    egui::Popup::menu(&arrow).show(menu);
    primary
}

pub fn icon_text_btn(ui: &mut egui::Ui, icon: Icon, label: &str, selected: bool) -> egui::Response {
    let btn = egui::Button::image_and_text(img(ui, icon, 16.0), label)
        .wrap_mode(egui::TextWrapMode::Extend)
        .selected(selected)
        .frame_when_inactive(false);
    ui.add(btn)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_complete_and_switches_themes_without_reusing_a_texture() {
        use sha2::{Digest, Sha256};
        let manifest: serde_json::Value =
            serde_json::from_str(include_str!("../assets/icons/manifest.json")).unwrap();
        let hashes = manifest["sha256"].as_object().unwrap();
        assert_eq!(hashes.len(), ALL.len() * 2);
        let mut seen = std::collections::HashSet::new();
        for icon in ALL {
            assert_ne!(icon.light.1, icon.dark.1, "{}", icon.name);
            for (theme, (uri, data)) in [("light", icon.light), ("dark", icon.dark)] {
                let key = format!("{theme}/{}.png", icon.name);
                assert_eq!(uri, format!("bytes://voad/{key}"));
                assert!(seen.insert(uri));
                assert_eq!(hashes[&key], format!("{:x}", Sha256::digest(data)));
                let png = image::load_from_memory(data).unwrap().to_rgba8();
                assert_eq!(png.dimensions(), (32, 32));
                assert!(png.pixels().any(|p| p[3] > 192), "{key}");
                assert_eq!(png.get_pixel(0, 0)[3], 0, "{key}");
            }
        }
    }

    #[test]
    fn desktop_icon_matches_the_window_at_full_size_and_has_dpi_variants() {
        let ico = include_bytes!("../assets/windows/voad.ico");
        assert_eq!(&ico[..6], &[0, 0, 1, 0, 10, 0]);
        for (i, size) in [16, 20, 24, 32, 40, 48, 64, 96, 128, 256]
            .into_iter()
            .enumerate()
        {
            let entry = &ico[6 + 16 * i..][..16];
            assert_eq!(&entry[..2], &[size as u8; 2]);
            let offset = u32::from_le_bytes(entry[12..].try_into().unwrap()) as usize;
            assert_eq!(&ico[offset + 4..offset + 8], &(size as u32).to_le_bytes());
        }
        let png = image::load_from_memory(window_png()).unwrap().to_rgba8();
        assert_eq!(png.dimensions(), (256, 256));
        assert!(image::load_from_memory(ico).unwrap().to_rgba8() == png);
    }

    #[test]
    fn native_split_button_keeps_overflow_and_primary_actions_separate() {
        let ctx = egui::Context::default();
        let draw = |events, enabled| {
            let mut rect = egui::Rect::NOTHING;
            let mut clicked = false;
            let mut menu_visible = false;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    let result = split_button(ui, ED_SQL, "New SQL", enabled, |ui| {
                        menu_visible = true;
                        ui.label("New Text");
                    });
                    rect = result.rect;
                    clicked = result.clicked();
                },
            );
            output.textures_delta.clear();
            (rect, clicked, menu_visible)
        };
        let button = draw(vec![], true).0;
        let primary = button.center();
        let arrow = button.right_center() + egui::vec2(6., 0.);
        let pointer = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let press = |pos, enabled| {
            draw(
                vec![egui::Event::PointerMoved(pos), pointer(pos, true)],
                enabled,
            );
            draw(vec![pointer(pos, false)], enabled)
        };
        let (_, clicked, menu_visible) = press(primary, true);
        assert!(clicked);
        assert!(!menu_visible);
        let (_, clicked, menu_visible) = press(arrow, true);
        assert!(!clicked);
        assert!(menu_visible);
        egui::Popup::close_all(&ctx);
        let (_, clicked, menu_visible) = press(primary, false);
        assert!(!clicked);
        assert!(!menu_visible);
    }
}
