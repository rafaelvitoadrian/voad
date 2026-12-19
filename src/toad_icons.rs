use eframe::egui;
pub type Icon = (&'static str, &'static [u8]);
pub mod database;
pub mod windows;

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
    toolbar_button(ui, icon, tooltip, true)
}

pub fn toolbar_button(
    ui: &mut egui::Ui,
    icon: (&'static str, &'static [u8]),
    tooltip: &str,
    enabled: bool,
) -> egui::Response {
    let previous = ui.spacing().button_padding;
    ui.spacing_mut().button_padding.x = 4.;
    let response = ui.add_enabled(
        enabled,
        egui::Button::image(img(icon, 16.))
            .frame_when_inactive(false)
            .min_size(egui::vec2(24., 24.)),
    );
    ui.spacing_mut().button_padding = previous;
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, tooltip));
    response.on_hover_text(tooltip)
}

pub fn split_button(
    ui: &mut egui::Ui,
    icon: (&'static str, &'static [u8]),
    tooltip: &str,
    enabled: bool,
    menu: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    split_control(ui, icon, None, tooltip, enabled, menu)
}

pub fn split_button_with_label(
    ui: &mut egui::Ui,
    icon: (&'static str, &'static [u8]),
    label: &str,
    enabled: bool,
    menu: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    split_control(ui, icon, Some(label), label, enabled, menu)
}

fn split_control(
    ui: &mut egui::Ui,
    icon: (&'static str, &'static [u8]),
    label: Option<&str>,
    tooltip: &str,
    enabled: bool,
    menu: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    let (primary, arrow) = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.;
        let primary = if let Some(label) = label {
            ui.add_enabled(
                enabled,
                egui::Button::image_and_text(img(icon, 16.), label).frame_when_inactive(false),
            )
        } else {
            toolbar_button(ui, icon, tooltip, enabled)
        };
        ui.spacing_mut().button_padding.x = 3.;
        let arrow = ui.add_enabled(
            enabled,
            egui::Button::new("").frame_when_inactive(false).min_size(egui::vec2(12., 24.)),
        );
        let label = format!("{tooltip} options");
        arrow.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, &label));
        let p = arrow.rect.center();
        let text = ui.visuals().text_color();
        let color = if enabled { text } else { ui.visuals().weak_text_color() };
        ui.painter().add(egui::Shape::convex_polygon(
            vec![p + egui::vec2(-3., -1.5), p + egui::vec2(3., -1.5), p + egui::vec2(0., 2.)],
            color,
            egui::Stroke::NONE,
        ));
        (primary, arrow.on_hover_text(label))
    }).inner;
    egui::Popup::menu(&arrow).show(menu);
    primary
}

pub fn icon_text_btn(
    ui: &mut egui::Ui,
    icon: (&'static str, &'static [u8]),
    label: &str,
    selected: bool,
) -> egui::Response {
    let btn = egui::Button::image_and_text(img(icon, 16.0), label)
        .wrap_mode(egui::TextWrapMode::Extend)
        .selected(selected)
        .frame_when_inactive(false);
    ui.add(btn)
}

// Original Toad 14.0 images, indexed by the Session Browser DFM.
pub const SB_CONNECTION: (&str, &[u8]) = ("bytes://session_connection.png", include_bytes!("../assets/toad/icons/session_connection.png"));
pub const SB_REFRESH: (&str, &[u8]) = ("bytes://session_refresh.png", include_bytes!("../assets/toad/icons/session_refresh.png"));
pub const SB_CANCEL: (&str, &[u8]) = ("bytes://session_cancel.png", include_bytes!("../assets/toad/icons/session_cancel.png"));
pub const SB_DISCONNECT: (&str, &[u8]) = ("bytes://session_disconnect.png", include_bytes!("../assets/toad/icons/session_disconnect.png"));
pub const SB_KILL: (&str, &[u8]) = ("bytes://session_kill.png", include_bytes!("../assets/toad/icons/session_kill.png"));
pub const SB_CANCEL_SQL: (&str, &[u8]) = ("bytes://session_cancel_sql.png", include_bytes!("../assets/toad/icons/session_cancel_sql.png"));
pub const SB_TRACE_ON: (&str, &[u8]) = ("bytes://session_trace_on.png", include_bytes!("../assets/toad/icons/session_trace_on.png"));
pub const SB_TRACE_OFF: (&str, &[u8]) = ("bytes://session_trace_off.png", include_bytes!("../assets/toad/icons/session_trace_off.png"));
pub const SB_FILTER: (&str, &[u8]) = ("bytes://session_filter.png", include_bytes!("../assets/toad/icons/session_filter.png"));
pub const SB_GROUP: (&str, &[u8]) = ("bytes://session_group.png", include_bytes!("../assets/toad/icons/session_group.png"));
pub const SB_COLUMNS: (&str, &[u8]) = ("bytes://session_columns.png", include_bytes!("../assets/toad/icons/session_columns.png"));
pub const SB_LAYOUT: (&str, &[u8]) = ("bytes://session_layout.png", include_bytes!("../assets/toad/icons/session_layout.png"));
pub const SB_DETAIL: (&str, &[u8]) = ("bytes://session_detail.png", include_bytes!("../assets/toad/icons/session_detail.png"));
pub const SB_COPY_SQL: (&str, &[u8]) = ("bytes://session_copy_sql.png", include_bytes!("../assets/toad/icons/session_copy_sql.png"));
pub const SB_EDITOR: (&str, &[u8]) = ("bytes://session_editor.png", include_bytes!("../assets/toad/icons/session_editor.png"));
pub const SB_SGA: (&str, &[u8]) = ("bytes://session_sga.png", include_bytes!("../assets/toad/icons/session_sga.png"));
pub const SB_GO_TO: (&str, &[u8]) = ("bytes://session_go_to.png", include_bytes!("../assets/toad/icons/session_go_to.png"));
pub const SB_USER: (&str, &[u8]) = ("bytes://session_user.png", include_bytes!("../assets/toad/icons/session_user.png"));

// Editor images referenced by TFormToadEditor.
pub const ED_STOP: (&str, &[u8]) = ("bytes://ed_stop.png", include_bytes!("../assets/toad/icons/ed_stop.png"));
pub const ED_MESSAGES: (&str, &[u8]) = ("bytes://ed_messages.png", include_bytes!("../assets/toad/icons/ed_messages.png"));
pub const ED_GRID: (&str, &[u8]) = ("bytes://ed_grid.png", include_bytes!("../assets/toad/icons/ed_grid.png"));
pub const GRID_COPY: (&str, &[u8]) = ("bytes://grid_copy.png", include_bytes!("../assets/toad/icons/grid_copy.png"));
pub const GRID_EXPORT: (&str, &[u8]) = ("bytes://grid_export.png", include_bytes!("../assets/toad/icons/grid_export.png"));
pub const ED_TRACE: (&str, &[u8]) = ("bytes://ed_trace.png", include_bytes!("../assets/toad/icons/ed_trace.png"));
pub const ED_DBMS: (&str, &[u8]) = ("bytes://ed_dbms.png", include_bytes!("../assets/toad/icons/ed_dbms.png"));
pub const ED_QUERY_VIEWER: (&str, &[u8]) = ("bytes://ed_query_viewer.png", include_bytes!("../assets/toad/icons/ed_query_viewer.png"));
pub const ED_SQL: (&str, &[u8]) = ("bytes://ed_sql.png", include_bytes!("../assets/toad/icons/ed_sql.png"));
pub const ED_OPEN: (&str, &[u8]) = ("bytes://ed_open.png", include_bytes!("../assets/toad/icons/ed_open.png"));
pub const ED_SAVE: (&str, &[u8]) = ("bytes://ed_save.png", include_bytes!("../assets/toad/icons/ed_save.png"));
pub const ED_NAV: (&str, &[u8]) = ("bytes://ed_nav.png", include_bytes!("../assets/toad/icons/ed_nav.png"));
pub const ED_CONNECTION: (&str, &[u8]) = ("bytes://ed_connection.png", include_bytes!("../assets/toad/icons/ed_connection.png"));
pub const ED_CLOSE_TAB: (&str, &[u8]) = ("bytes://ed_close_tab.png", include_bytes!("../assets/toad/icons/ed_close_tab.png"));
pub const ED_NEW_PLSQL: (&str, &[u8]) = ("bytes://ed_new_plsql.png", include_bytes!("../assets/toad/icons/ed_new_plsql.png"));
pub const ED_RELOAD_FILE: (&str, &[u8]) = ("bytes://ed_reload_file.png", include_bytes!("../assets/toad/icons/ed_reload_file.png"));
pub const ED_SAVE_AS: (&str, &[u8]) = ("bytes://ed_save_as.png", include_bytes!("../assets/toad/icons/ed_save_as.png"));
pub const ED_SAVE_ALL: (&str, &[u8]) = ("bytes://ed_save_all.png", include_bytes!("../assets/toad/icons/ed_save_all.png"));
pub const ED_MAKE_CODE: (&str, &[u8]) = ("bytes://ed_make_code.png", include_bytes!("../assets/toad/icons/ed_make_code.png"));
pub const ED_STRIP_CODE: (&str, &[u8]) = ("bytes://ed_strip_code.png", include_bytes!("../assets/toad/icons/ed_strip_code.png"));
pub const MAIN_DISCONNECT: (&str, &[u8]) = ("bytes://main_disconnect.png", include_bytes!("../assets/toad/icons/main_disconnect.png"));
pub const WORKSPACE_SAVE: (&str, &[u8]) = ("bytes://workspace_save.png", include_bytes!("../assets/toad/icons/workspace_save.png"));

// TFRMUSEROBJECT and TFRMSCHEDULERJOBOBJECT, Toad 14 image indexes.
pub const SCHEMA_CREATE: Icon = ("bytes://schema_052.png", include_bytes!("../assets/toad/icons/schema_052.png"));
pub const SCHEMA_ALTER: Icon = ("bytes://schema_093.png", include_bytes!("../assets/toad/icons/schema_093.png"));
pub const SCHEMA_COLLAPSE: Icon = ("bytes://schema_184.png", include_bytes!("../assets/toad/icons/schema_184.png"));
pub const SCHEMA_EXPAND: Icon = ("bytes://schema_185.png", include_bytes!("../assets/toad/icons/schema_185.png"));
pub const SCHEMA_OPEN_WINDOW: Icon = ("bytes://schema_205.png", include_bytes!("../assets/toad/icons/schema_205.png"));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_split_button_keeps_overflow_and_primary_actions_separate() {
        let ctx = egui::Context::default();
        let draw = |events, enabled| {
            let mut rect = egui::Rect::NOTHING;
            let mut clicked = false;
            let mut menu_visible = false;
            let mut output = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
                let result = split_button(ui, ED_SQL, "New SQL", enabled, |ui| {
                    menu_visible = true;
                    ui.label("New Text");
                });
                rect = result.rect;
                clicked = result.clicked();
            });
            output.textures_delta.clear();
            (rect, clicked, menu_visible)
        };
        let button = draw(vec![], true).0;
        let primary = button.center();
        let arrow = button.right_center() + egui::vec2(6., 0.);
        let pointer = |pos, pressed| egui::Event::PointerButton {
            pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE,
        };
        let press = |pos, enabled| {
            draw(vec![egui::Event::PointerMoved(pos), pointer(pos, true)], enabled);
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
