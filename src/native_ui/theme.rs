use super::design::{self, Surface};
use eframe::egui;
use eframe::egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Stroke,
    SystemTheme, Theme, Ui, ViewportCommand, Visuals, epaint::Shadow, style::ScrollStyle, vec2,
};

#[derive(Clone, Copy)]
pub(super) struct ThemeTokens {
    pub bg_content: Color32,
    pub bg_gutter: Color32,
    pub bg_sidebar: Color32,
    pub bg_editor_toolbar: Color32,
    pub bg_chrome: Color32,
    pub bg_popover: Color32,
    pub bg_muted: Color32,
    pub bg_hover: Color32,
    pub text_primary: Color32,
    pub text_muted: Color32,
    pub text_muted_on_chrome: Color32,
    pub border_hairline: Color32,
    pub border_input: Color32,
    pub string_literal: Color32,
    pub info: Color32,
    pub selection: Color32,
    pub stripe: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub destructive: Color32,
}

impl ThemeTokens {
    pub(super) fn new(dark: bool) -> Self {
        let rgb = Color32::from_rgb;
        let surface = Surface::new(dark);
        let tone = |night, day| if dark { night } else { day };
        Self {
            bg_content: tone(rgb(15, 24, 40), Color32::WHITE),
            bg_gutter: tone(rgb(21, 34, 54), rgb(241, 247, 255)),
            bg_sidebar: surface.base,
            bg_editor_toolbar: surface.base,
            bg_chrome: tone(rgb(23, 37, 58), rgb(226, 238, 253)),
            bg_popover: tone(rgb(23, 35, 56), rgb(249, 252, 255)),
            bg_muted: tone(rgb(36, 53, 78), rgb(241, 247, 255)),
            bg_hover: tone(rgb(47, 70, 102), rgb(213, 231, 255)),
            text_primary: surface.ink,
            text_muted: surface.muted,
            text_muted_on_chrome: surface.muted,
            border_hairline: surface.line,
            border_input: tone(rgb(67, 89, 119), rgb(187, 207, 232)),
            string_literal: tone(rgb(255, 175, 188), rgb(159, 18, 57)),
            info: surface.accent,
            selection: tone(rgb(34, 66, 107), rgb(204, 226, 255)),
            stripe: tone(rgb(19, 31, 51), rgb(244, 248, 255)),
            success: tone(rgb(94, 226, 180), rgb(15, 129, 86)),
            warning: tone(rgb(255, 206, 120), rgb(164, 85, 9)),
            destructive: surface.danger,
        }
    }

    pub(super) fn of(ui: &Ui) -> Self {
        Self::new(ui.visuals().dark_mode)
    }

    pub(super) fn success_text(self) -> Color32 {
        if self.bg_content == Color32::WHITE {
            Color32::from_rgb(22, 101, 52)
        } else {
            self.success
        }
    }

    pub(super) fn warning_text(self) -> Color32 {
        if self.bg_content == Color32::WHITE {
            Color32::from_rgb(146, 64, 14)
        } else {
            self.warning
        }
    }
}

pub(super) const CONTROL_HEIGHT: f32 = 28.;

pub(super) fn text_field(text: &mut dyn egui::TextBuffer) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(text).align(egui::Align2::LEFT_CENTER)
}
const TAB_HEIGHT: f32 = 28.;

pub(super) fn sheet(ui: &Ui, compact: bool) -> egui::Frame {
    let t = ThemeTokens::of(ui);
    egui::Frame::new()
        .fill(t.bg_content)
        .stroke(Stroke::new(1., t.border_hairline))
        .corner_radius(if compact {
            design::RADIUS
        } else {
            design::RADIUS + 5
        })
        .inner_margin(Margin::same(if compact { 4 } else { 10 }))
        .outer_margin(Margin::symmetric(if compact { 3 } else { 10 }, 3))
}

pub(super) fn content_frame(ui: &Ui) -> egui::Frame {
    egui::Frame::central_panel(ui.style()).fill(ThemeTokens::of(ui).bg_content)
}

pub(super) fn toolbar_separator(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(9., 16.), egui::Sense::hover());
    let x = ui.painter().round_to_pixel_center(rect.center().x);
    ui.painter().vline(
        x,
        rect.y_range(),
        Stroke::new(1., ThemeTokens::of(ui).border_hairline),
    );
}

pub(super) fn tab_strip<T>(
    ui: &mut Ui,
    state: &mut T,
    tabs: impl FnOnce(&mut Ui, &mut T),
    actions: impl FnOnce(&mut Ui, &mut T),
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.;
        let width = (ui.available_width() - 62.).max(0.);
        ui.allocate_ui_with_layout(
            vec2(width, TAB_HEIGHT),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(width);
                tabs(ui, state);
            },
        );
        actions(ui, state);
    });
}

pub(super) fn tab_selection_changed<T: Copy + PartialEq + Send + Sync + 'static>(
    ui: &Ui,
    selection: Option<T>,
) -> bool {
    let id = ui.scope_id().with("selected-tab");
    ui.data_mut(|data| {
        let previous = data.get_temp::<T>(id);
        if let Some(selected) = selection {
            data.insert_temp(id, selected);
        } else {
            data.remove::<T>(id);
        }
        previous != selection
    })
}

// Reserve controls before choosing a contiguous set of whole tabs.
// The menu still contains every tab, including those outside this range.
fn visible_range(widths: &[f32], selected: usize, budget: f32) -> std::ops::Range<usize> {
    if widths.is_empty() {
        return 0..0;
    }
    let mut start = selected.min(widths.len() - 1);
    let mut end = start + 1;
    let mut left = budget - widths[start];
    while start > 0 && widths[start - 1] <= left {
        start -= 1;
        left -= widths[start];
    }
    while end < widths.len() && widths[end] <= left {
        left -= widths[end];
        end += 1;
    }
    start..end
}

pub(super) fn fitting_tabs(
    ui: &mut Ui,
    labels: &[&str],
    selected: usize,
    icons: bool,
) -> std::ops::Range<usize> {
    let widths = ui.fonts_mut(|fonts| {
        labels
            .iter()
            .map(|label| {
                let text = fonts.layout_no_wrap(
                    (*label).into(),
                    FontId::proportional(12.5),
                    Color32::WHITE,
                );
                (text.size().x + if icons { 40. } else { 20. })
                    .min(196.)
                    .ceil()
                    + 3.
            })
            .collect::<Vec<_>>()
    });
    visible_range(&widths, selected, ui.available_width())
}

pub(super) fn object_tabs(ui: &mut Ui, entries: &[(&str, &str)], current: &mut String) {
    let mut key = current.as_str();
    choice_tabs(ui, entries, &mut key, "All tabs");
    if key != current {
        *current = key.to_owned();
    }
}

/// Move focus in the complete logical order, including entries outside the visible strip.
pub(super) fn tab_target(ui: &Ui, tab: &egui::Response, i: usize, len: usize) -> Option<usize> {
    use egui::{Key, Modifiers};
    let focus = ui.scope_id().with("keyboard-tab");
    if ui.data_mut(|d| d.get_temp::<usize>(focus)) == Some(i) {
        ui.data_mut(|d| d.remove::<usize>(focus));
        tab.request_focus();
    }
    if tab.clicked() {
        return Some(i);
    }
    if tab.has_focus() {
        for (key, target) in [
            (Key::ArrowLeft, i.checked_sub(1).unwrap_or(len - 1)),
            (Key::ArrowRight, (i + 1) % len),
            (Key::Home, 0),
            (Key::End, len - 1),
        ] {
            if ui.input_mut(|input| input.consume_key(Modifiers::NONE, key)) {
                ui.data_mut(|d| d.insert_temp(focus, target));
                ui.ctx().request_repaint();
                return Some(target);
            }
        }
    }
    None
}

pub(super) fn choice_tabs<T: Copy + PartialEq>(
    ui: &mut Ui,
    entries: &[(T, &str)],
    current: &mut T,
    menu: &str,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.;
        let width = (ui.available_width() - 34.).max(0.);
        let selected = entries
            .iter()
            .position(|(k, _)| *k == *current)
            .unwrap_or_default();
        let labels = entries.iter().map(|(_, name)| *name).collect::<Vec<_>>();
        ui.allocate_ui_with_layout(
            vec2(width, TAB_HEIGHT),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_width(width);
                for i in fitting_tabs(ui, &labels, selected, false) {
                    let (key, label) = entries[i];
                    let tab = modern_tab(ui, None, label, key == *current, None).0;
                    if let Some(target) = tab_target(ui, &tab, i, entries.len()) {
                        *current = entries[target].0;
                    }
                }
            },
        );
        tab_menu(ui, "⌄", menu, |ui| {
            let choices = entries
                .iter()
                .map(|&(key, name)| (key, name.to_owned(), None, key == *current));
            if let Some(key) = pick_tab(ui, choices) {
                *current = key;
            }
        });
    });
}

#[derive(Clone, Default)]
struct TabSearch {
    last_frame: u64,
    query: String,
    index: usize,
    refocus: bool,
}

pub(super) fn pick_tab<T>(
    ui: &mut Ui,
    choices: impl Iterator<Item = (T, String, Option<crate::voad_icons::Icon>, bool)>,
) -> Option<T> {
    use egui::{Key, Modifiers};
    let id = ui.scope_id().with("tab-search");
    let frame = ui.ctx().cumulative_frame_nr();
    let saved = ui
        .data_mut(|d| d.get_temp::<TabSearch>(id))
        .filter(|s| frame.saturating_sub(s.last_frame) <= 1);
    let opening = saved.is_none();
    let mut search = saved.unwrap_or_default();
    search.last_frame = frame;
    let field = id.with("query");
    // The click opening the popup may clear focus after its sizing pass.
    if opening || search.refocus {
        search.refocus = opening;
        ui.memory_mut(|m| m.request_focus(field));
    }
    let focused = ui.memory(|m| m.has_focus(field));
    let pressed = |key| focused && ui.input_mut(|i| i.consume_key(Modifiers::NONE, key));
    let (up, down, enter) = (
        pressed(Key::ArrowUp),
        pressed(Key::ArrowDown),
        pressed(Key::Enter),
    );
    let page_up = pressed(Key::PageUp);
    let page_down = pressed(Key::PageDown);
    let changed = ui
        .add(
            text_field(&mut search.query)
                .id(field)
                .desired_width(206.)
                .hint_text("Find tab…"),
        )
        .changed();
    let query = search.query.trim().to_lowercase();
    let matches = choices
        .filter(|(_, label, _, _)| label.to_lowercase().contains(&query))
        .collect::<Vec<_>>();
    if opening || changed {
        search.index = if query.is_empty() {
            matches.iter().position(|entry| entry.3).unwrap_or(0)
        } else {
            0
        };
    }
    if up {
        search.index = search.index.saturating_sub(1);
    }
    if down {
        search.index += 1;
    }
    if page_up || page_down {
        let page = (ui.clip_rect().height()
            / (ui.spacing().interact_size.y + ui.spacing().item_spacing.y))
            .floor()
            .max(1.) as usize;
        search.index = if page_up {
            search.index.saturating_sub(page)
        } else {
            search.index.saturating_add(page)
        };
    }
    search.index = search.index.min(matches.len().saturating_sub(1));
    if matches.is_empty() {
        ui.weak("No matching tabs");
    }
    ui.set_max_width(320.);
    let mut picked = None;
    for (i, (key, label, icon, active)) in matches.into_iter().enumerate() {
        let highlighted = if focused { i == search.index } else { active };
        let button = match icon {
            Some(icon) => egui::Button::image_and_text(crate::voad_icons::img(ui, icon, 16.), &label),
            None => egui::Button::new(&label),
        };
        let response = ui
            .add(button.selected(highlighted).truncate())
            .on_hover_text(label);
        if highlighted && (up || down || page_up || page_down || changed || opening) {
            response.scroll_to_me(None);
        }
        if response.clicked() || (enter && highlighted) {
            picked = Some(key);
            ui.close();
        }
    }
    ui.data_mut(|d| d.insert_temp(id, search));
    picked
}

pub(super) fn tab_menu(ui: &mut Ui, symbol: &str, label: &str, contents: impl FnOnce(&mut Ui)) {
    let response = ui.add_sized(
        [28., TAB_HEIGHT],
        egui::Button::new(symbol).frame_when_inactive(false),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let response = response.on_hover_text(label);
    let mut menu = egui::Popup::menu(&response);
    if symbol == "⌄" {
        menu = menu.close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    }
    menu.show(|ui| {
        egui::ScrollArea::vertical()
            .max_height(320.)
            .show(ui, contents);
    });
}

pub(super) fn modern_tab(
    ui: &mut Ui,
    icon: Option<crate::voad_icons::Icon>,
    text: &str,
    active: bool,
    close_label: Option<&str>,
) -> (egui::Response, bool) {
    let palette = ThemeTokens::of(ui);
    let mut budget = ui.clip_rect().width();
    if close_label.is_none() {
        budget = budget.min(ui.available_width());
    }
    let tab = egui::Frame::new()
        .fill(if active {
            palette.selection
        } else {
            Color32::TRANSPARENT
        })
        .corner_radius(design::RADIUS)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.;
                ui.spacing_mut().button_padding.x = 10.;
                let label = egui::RichText::new(text).color(if active {
                    palette.info
                } else {
                    palette.text_muted_on_chrome
                });
                let button = match icon {
                    Some(icon) => {
                        egui::Button::image_and_text(crate::voad_icons::img(ui, icon, 16.), label)
                    }
                    None => egui::Button::new(label),
                };
                let close_width = if close_label.is_some() { 26. } else { 0. };
                let available = (budget - close_width).clamp(24., 196.);
                let width = ui.fonts_mut(|fonts| {
                    fonts
                        .layout_no_wrap(
                            text.to_owned(),
                            FontId::proportional(12.5),
                            palette.text_primary,
                        )
                        .size()
                        .x
                }) + 20.
                    + if icon.is_some() { 20. } else { 0. };
                let response = ui.add_sized(
                    [width.min(available), TAB_HEIGHT],
                    button.truncate().frame_when_inactive(false),
                );
                ui.spacing_mut().button_padding.x = 4.;
                let close = close_label.is_some_and(|label| {
                    let response = ui.add_sized(
                        [26., TAB_HEIGHT],
                        egui::Button::new(
                            egui::RichText::new("×").color(palette.text_muted_on_chrome),
                        )
                        .frame_when_inactive(false),
                    );
                    response
                        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
                    response.on_hover_text(label).clicked()
                });
                let close = close || (close_label.is_some() && response.middle_clicked());
                (response.on_hover_text(text), close)
            })
            .inner
        });
    tab.inner
}

pub(super) fn primary_button(ui: &Ui, label: &str) -> egui::Button<'static> {
    Surface::new(ui.visuals().dark_mode).action(label, true, CONTROL_HEIGHT)
}

pub(super) fn destructive_button(ui: &Ui, label: &str) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(label).color(ThemeTokens::of(ui).destructive))
        .frame_when_inactive(false)
}

fn error_frame(ui: &Ui) -> egui::Frame {
    let palette = ThemeTokens::of(ui);
    egui::Frame::new()
        .fill(palette.destructive.gamma_multiply(0.12))
        .stroke(Stroke::new(1., palette.destructive.gamma_multiply(0.35)))
        .corner_radius(6)
        .inner_margin(Margin::symmetric(10, 7))
}

pub(super) fn error_banner(ui: &mut Ui, message: impl Into<egui::WidgetText>) {
    error_frame(ui).show(ui, |ui| {
        ui.add(egui::Label::new(message).wrap());
    });
}

pub(super) fn inline_error(ui: &mut Ui, message: &str) {
    error_frame(ui).show(ui, |ui| {
        ui.add(egui::Label::new(message).truncate())
            .on_hover_text(message);
    });
}

pub(super) fn status_label(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(egui::RichText::new(text).size(11.5).weak()).truncate())
        .on_hover_text(text);
}

const BOLD_FONT: &str = "DejaVu Sans Bold";

pub(super) fn install_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        BOLD_FONT.into(),
        FontData::from_static(include_bytes!("../../assets/fonts/DejaVuSans-Bold.ttf")).into(),
    );
    let mut family = fonts.families[&FontFamily::Proportional].clone();
    family.insert(0, BOLD_FONT.into());
    fonts
        .families
        .insert(FontFamily::Name(BOLD_FONT.into()), family);
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .push(BOLD_FONT.into());
    for (key, data) in [
        (
            "Inter",
            include_bytes!("../../assets/fonts/Inter-Regular.otf").as_slice(),
        ),
        (
            "Inter Semibold",
            include_bytes!("../../assets/fonts/Inter-SemiBold.otf").as_slice(),
        ),
    ] {
        fonts
            .font_data
            .insert(key.into(), FontData::from_static(data).into());
        let mut fallback = fonts.families[&FontFamily::Proportional].clone();
        fallback.insert(0, key.into());
        fonts
            .families
            .insert(FontFamily::Name(key.into()), fallback);
    }
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "Inter".into());
    ctx.set_fonts(fonts);
}

pub(super) fn heading_font(size: f32) -> FontId {
    design::title(size)
}

pub(super) fn apply_preference(ctx: &Context, choice: &str, dark: bool) {
    apply_theme(ctx, dark);
    if !matches!(choice, "light" | "dark") {
        ctx.send_viewport_cmd(ViewportCommand::SetTheme(SystemTheme::SystemDefault));
    }
}

pub(super) fn apply_theme(ctx: &Context, dark: bool) {
    let palette = ThemeTokens::new(dark);
    let mut visuals = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let border = Stroke::new(1., palette.border_hairline);
    let shadow_alpha = if dark { 105 } else { 47 };
    visuals.window_corner_radius = CornerRadius::same(design::RADIUS + 6);
    visuals.menu_corner_radius = CornerRadius::same(design::RADIUS);
    visuals.window_shadow = Shadow {
        offset: [0, 7],
        blur: 20,
        spread: 0,
        color: Color32::from_black_alpha(shadow_alpha),
    };
    visuals.popup_shadow = Shadow {
        offset: [0, 4],
        blur: 12,
        spread: 0,
        color: Color32::from_black_alpha(shadow_alpha),
    };
    visuals.window_fill = palette.bg_popover;
    visuals.window_stroke = border;
    visuals.panel_fill = palette.bg_chrome;
    visuals.extreme_bg_color = palette.bg_content;
    visuals.override_text_color = Some(palette.text_primary);
    visuals.text_edit_bg_color = Some(palette.bg_content);
    visuals.faint_bg_color = palette.stripe;
    visuals.table.stripe_fill = Some(palette.stripe);
    visuals.table.header_fill = palette.bg_chrome;
    visuals.table.header_stroke = border;
    visuals.table.column_stroke = border;
    visuals.table.resize_stroke = Some(border);
    visuals.table.hovered_row_fill = Some(palette.bg_hover);
    visuals.code.bg_color = palette.bg_gutter;
    visuals.weak_text_color = Some(palette.text_muted_on_chrome);
    visuals.hyperlink_color = palette.info;
    visuals.warn_fg_color = palette.warning_text();
    visuals.error_fg_color = palette.destructive;
    visuals.selection.bg_fill = palette.selection;
    visuals.selection.stroke = Stroke::new(1., palette.info);
    visuals.text_cursor.stroke = Stroke::new(1.5, palette.text_primary);
    for (widget, fill, outline) in [
        (
            &mut visuals.widgets.noninteractive,
            palette.bg_chrome,
            border,
        ),
        (
            &mut visuals.widgets.inactive,
            palette.bg_muted,
            Stroke::new(1., palette.border_input),
        ),
        (
            &mut visuals.widgets.hovered,
            palette.bg_hover,
            Stroke::new(1., palette.info),
        ),
        (
            &mut visuals.widgets.active,
            palette.selection,
            Stroke::new(1., palette.info),
        ),
        (&mut visuals.widgets.open, palette.bg_hover, border),
    ] {
        widget.corner_radius = CornerRadius::same(design::RADIUS - 3);
        widget.expansion = 0.;
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = outline;
        widget.fg_stroke.color = palette.text_primary;
    }

    let theme = if dark { Theme::Dark } else { Theme::Light };
    ctx.set_theme(theme);
    ctx.set_visuals_of(theme, visuals);
    ctx.style_mut_of(theme, |style| {
        style.animation_time = design::motion();
        style.spacing.button_padding = vec2(8., 5.);
        style.spacing.item_spacing = vec2(6., 4.);
        style.spacing.interact_size.y = CONTROL_HEIGHT;
        style.spacing.window_margin = Margin::same(12);
        for text_style in [egui::TextStyle::Body, egui::TextStyle::Button] {
            style
                .text_styles
                .insert(text_style, FontId::proportional(12.5));
        }
        style
            .text_styles
            .insert(egui::TextStyle::Heading, heading_font(16.));
        style
            .text_styles
            .insert(egui::TextStyle::Small, FontId::proportional(11.));
        style
            .text_styles
            .insert(egui::TextStyle::Monospace, FontId::monospace(12.5));
        style.spacing.scroll = ScrollStyle {
            bar_width: 7.,
            floating_width: 4.,
            floating_allocated_width: 5.,
            bar_inner_margin: 3.,
            dormant_handle_opacity: 0.65,
            foreground_color: true,
            ..ScrollStyle::floating()
        };
    });
    ctx.send_viewport_cmd(ViewportCommand::SetTheme(if dark {
        SystemTheme::Dark
    } else {
        SystemTheme::Light
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboard_search_filters_and_selects_the_original_tab_id() {
        use egui::{Event, Key, Modifiers};
        let ctx = Context::default();
        let key = |key| Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let render = |events| {
            let mut chosen = None;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    chosen = pick_tab(
                        ui,
                        [
                            (7, "Session".into(), None, true),
                            (9, "SQL α".into(), None, false),
                            (12, "SQL β".into(), None, false),
                        ]
                        .into_iter(),
                    );
                },
            );
            output.textures_delta.clear();
            chosen
        };
        render(vec![]);
        render(vec![Event::Text("sql".into())]);
        render(vec![key(Key::PageDown)]);
        assert_eq!(render(vec![key(Key::Enter)]), Some(12));
        render(vec![key(Key::PageUp)]);
        assert_eq!(render(vec![key(Key::Enter)]), Some(9));
        render(vec![key(Key::ArrowDown)]);
        assert_eq!(render(vec![key(Key::Enter)]), Some(12));
        render(vec![Event::Text("missing".into())]);
        assert_eq!(render(vec![key(Key::Enter)]), None);
    }

    #[test]
    fn tab_range_never_loses_selection_or_leaves_a_partial_neighbor() {
        assert_eq!(visible_range(&[], 0, 90.), 0..0);
        assert_eq!(visible_range(&[65., 78., 144., 60.], 2, 222.), 1..3);
        assert_eq!(visible_range(&[65., 78., 144., 60.], 2, 48.), 2..3);
        assert_eq!(visible_range(&[65., 78., 144., 60.], 0, 222.), 0..2);
    }

    #[test]
    fn theme_switch_updates_surfaces_and_preserves_control_geometry() {
        let ctx = Context::default();
        for dark in [true, false, true] {
            apply_theme(&ctx, dark);
            let style = ctx.style_of(ctx.theme());
            let palette = ThemeTokens::new(dark);
            assert_eq!(style.visuals.dark_mode, dark);
            assert_eq!(style.visuals.extreme_bg_color, palette.bg_content);
            assert_eq!(style.visuals.panel_fill, palette.bg_chrome);
            assert_ne!(style.visuals.table.stripe_fill, Some(palette.bg_content));
            assert_eq!(
                style.visuals.widgets.inactive.corner_radius,
                CornerRadius::same(design::RADIUS - 3)
            );
            assert_eq!(style.spacing.button_padding, vec2(8., 5.));
            assert_eq!(style.spacing.interact_size.y, CONTROL_HEIGHT);
            assert!(style.spacing.scroll.floating);
        }
    }
}
