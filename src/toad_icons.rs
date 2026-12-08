use eframe::egui;

pub const LOGO: (&str, &[u8]) = ("bytes://toad_logo.png", include_bytes!("../assets/toad/toad_logo.png"));
pub const EDITOR: (&str, &[u8]) = ("bytes://ico_editor.png", include_bytes!("../assets/toad/icons/editor.png"));
pub const SCHEMA_BROWSER: (&str, &[u8]) = ("bytes://ico_sb.png", include_bytes!("../assets/toad/icons/schema_browser.png"));
pub const SESSION_BROWSER: (&str, &[u8]) = ("bytes://ico_sess.png", include_bytes!("../assets/toad/icons/session_browser.png"));
pub const DB_BROWSER: (&str, &[u8]) = ("bytes://ico_db.png", include_bytes!("../assets/toad/icons/db_browser.png"));
pub const TABLESPACES: (&str, &[u8]) = ("bytes://ico_ts.png", include_bytes!("../assets/toad/icons/tablespaces.png"));
pub const HEALTH_CHECK: (&str, &[u8]) = ("bytes://ico_hc.png", include_bytes!("../assets/toad/icons/health_check.png"));
pub const QUERY_BUILDER: (&str, &[u8]) = ("bytes://ico_qb.png", include_bytes!("../assets/toad/icons/query_builder.png"));
pub const ER_DIAGRAM: (&str, &[u8]) = ("bytes://ico_erd.png", include_bytes!("../assets/toad/icons/er_diagram.png"));
pub const CREATE_OBJ: (&str, &[u8]) = ("bytes://ico_co.png", include_bytes!("../assets/toad/icons/create_obj.png"));
pub const COMPARE: (&str, &[u8]) = ("bytes://ico_cmp.png", include_bytes!("../assets/toad/icons/compare.png"));
pub const IMPORT_GEN: (&str, &[u8]) = ("bytes://ico_imp.png", include_bytes!("../assets/toad/icons/import_gen.png"));
pub const EXPORT_DDL: (&str, &[u8]) = ("bytes://ico_exp.png", include_bytes!("../assets/toad/icons/export_ddl.png"));
pub const DIAGNOSE: (&str, &[u8]) = ("bytes://ico_diag.png", include_bytes!("../assets/toad/icons/diagnose.png"));
pub const TEAM_CODING: (&str, &[u8]) = ("bytes://ico_tc.png", include_bytes!("../assets/toad/icons/team_coding.png"));
pub const UTPLSQL: (&str, &[u8]) = ("bytes://ico_ut.png", include_bytes!("../assets/toad/icons/utplsql.png"));
pub const AUTOMATION: (&str, &[u8]) = ("bytes://ico_auto.png", include_bytes!("../assets/toad/icons/automation.png"));
pub const OPTIONS: (&str, &[u8]) = ("bytes://ico_opt.png", include_bytes!("../assets/toad/icons/options.png"));
pub const OBJECT_SEARCH: (&str, &[u8]) = ("bytes://ico_search.png", include_bytes!("../assets/toad/icons/object_search.png"));
pub const NEW_CONN: (&str, &[u8]) = ("bytes://ico_newconn.png", include_bytes!("../assets/toad/icons/new_conn.png"));
pub const COMMIT: (&str, &[u8]) = ("bytes://ico_commit.png", include_bytes!("../assets/toad/icons/commit.png"));
pub const ROLLBACK: (&str, &[u8]) = ("bytes://ico_rollback.png", include_bytes!("../assets/toad/icons/rollback.png"));
pub const REFRESH: (&str, &[u8]) = ("bytes://ico_refresh.png", include_bytes!("../assets/toad/icons/refresh.png"));
pub const KILL: (&str, &[u8]) = ("bytes://ico_kill.png", include_bytes!("../assets/toad/icons/kill.png"));
pub const RUN_STMT: (&str, &[u8]) = ("bytes://ico_run.png", include_bytes!("../assets/toad/icons/run_stmt.png"));
pub const RUN_SCRIPT: (&str, &[u8]) = ("bytes://ico_script.png", include_bytes!("../assets/toad/icons/run_script.png"));
pub const EXPLAIN_PLAN: (&str, &[u8]) = ("bytes://ico_xplan.png", include_bytes!("../assets/toad/icons/explain_plan.png"));
pub const ANALYZE: (&str, &[u8]) = ("bytes://ico_analyze.png", include_bytes!("../assets/toad/icons/analyze.png"));
pub const FORMAT: (&str, &[u8]) = ("bytes://ico_format.png", include_bytes!("../assets/toad/icons/format.png"));
pub const RECALL: (&str, &[u8]) = ("bytes://ico_recall.png", include_bytes!("../assets/toad/icons/recall.png"));

pub fn img(icon: (&'static str, &'static [u8]), size: f32) -> egui::Image<'static> {
    egui::Image::from_bytes(icon.0, icon.1).fit_to_exact_size(egui::vec2(size, size))
}

pub fn icon_btn(ui: &mut egui::Ui, icon: (&'static str, &'static [u8]), tooltip: &str) -> egui::Response {
    ui.add(egui::Button::image(img(icon, 16.0)).frame(false))
        .on_hover_text(tooltip)
}

pub fn icon_text_btn(
    ui: &mut egui::Ui,
    icon: (&'static str, &'static [u8]),
    label: &str,
    selected: bool,
) -> egui::Response {
    let btn = egui::Button::image_and_text(img(icon, 16.0), label).selected(selected);
    ui.add(btn)
}
