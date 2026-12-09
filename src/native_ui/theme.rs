use eframe::egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Stroke,
    SystemTheme, Theme, Ui, ViewportCommand, Visuals, epaint::Shadow, style::ScrollStyle, vec2,
};

#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub content: Color32,
    pub gutter: Color32,
    pub sidebar: Color32,
    pub chrome: Color32,
    pub popover: Color32,
    pub muted_fill: Color32,
    pub hover: Color32,
    pub text: Color32,
    pub muted_text: Color32,
    pub border: Color32,
    pub focus: Color32,
    pub selection: Color32,
    pub stripe: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub error: Color32,
}

impl Palette {
    pub(super) fn new(dark: bool) -> Self {
        let rgb = Color32::from_rgb;
        let gray = Color32::from_gray;
        if dark {
            Self {
                content: rgb(19, 20, 22),
                gutter: rgb(23, 23, 25),
                sidebar: rgb(25, 25, 28),
                chrome: rgb(27, 27, 30),
                popover: rgb(30, 30, 32),
                muted_fill: rgb(42, 42, 45),
                hover: rgb(46, 47, 51),
                text: rgb(215, 215, 219),
                muted_text: rgb(151, 152, 157),
                border: Color32::from_rgba_unmultiplied(110, 110, 114, 72),
                focus: rgb(96, 165, 250),
                selection: rgb(34, 49, 66),
                stripe: rgb(23, 24, 27),
                success: rgb(74, 222, 128),
                warning: rgb(251, 191, 36),
                error: rgb(243, 98, 95),
            }
        } else {
            Self {
                content: Color32::WHITE,
                gutter: gray(243),
                sidebar: gray(250),
                chrome: gray(245),
                popover: Color32::WHITE,
                muted_fill: gray(240),
                hover: gray(245),
                text: gray(10),
                muted_text: gray(115),
                border: gray(229),
                focus: rgb(37, 99, 235),
                selection: rgb(223, 234, 254),
                stripe: gray(249),
                success: rgb(22, 163, 74),
                warning: rgb(217, 119, 6),
                error: rgb(231, 0, 11),
            }
        }
    }

    pub(super) fn of(ui: &Ui) -> Self {
        Self::new(ui.visuals().dark_mode)
    }

    pub(super) fn success_text(self) -> Color32 {
        if self.content == Color32::WHITE {
            Color32::from_rgb(22, 101, 52)
        } else {
            self.success
        }
    }

    pub(super) fn warning_text(self) -> Color32 {
        if self.content == Color32::WHITE {
            Color32::from_rgb(146, 64, 14)
        } else {
            self.warning
        }
    }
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
    ctx.set_fonts(fonts);
}

pub(super) fn heading_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD_FONT.into()))
}

pub(super) fn apply(ctx: &Context, dark: bool) {
    let palette = Palette::new(dark);
    let mut visuals = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let border = Stroke::new(1., palette.border);
    let shadow_alpha = if dark { 105 } else { 47 };
    visuals.window_corner_radius = CornerRadius::same(6);
    visuals.menu_corner_radius = CornerRadius::same(6);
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
    visuals.window_fill = palette.popover;
    visuals.window_stroke = border;
    visuals.panel_fill = palette.chrome;
    visuals.extreme_bg_color = palette.content;
    visuals.text_edit_bg_color = Some(palette.content);
    visuals.faint_bg_color = palette.stripe;
    visuals.table.stripe_fill = Some(palette.stripe);
    visuals.table.header_fill = palette.chrome;
    visuals.table.header_stroke = border;
    visuals.table.column_stroke = border;
    visuals.table.resize_stroke = Some(border);
    visuals.table.hovered_row_fill = Some(palette.hover);
    visuals.code.bg_color = palette.gutter;
    visuals.weak_text_color = Some(palette.muted_text);
    visuals.hyperlink_color = palette.focus;
    visuals.warn_fg_color = palette.warning_text();
    visuals.error_fg_color = palette.error;
    visuals.selection.bg_fill = palette.selection;
    visuals.selection.stroke = Stroke::new(1., palette.focus);
    visuals.text_cursor.stroke = Stroke::new(1.5, palette.text);
    for (widget, fill, outline) in [
        (&mut visuals.widgets.noninteractive, palette.chrome, border),
        (&mut visuals.widgets.inactive, palette.muted_fill, border),
        (&mut visuals.widgets.hovered, palette.hover, border),
        (
            &mut visuals.widgets.active,
            palette.selection,
            Stroke::new(1., palette.focus),
        ),
        (&mut visuals.widgets.open, palette.hover, border),
    ] {
        widget.corner_radius = CornerRadius::same(4);
        widget.expansion = 0.;
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = outline;
        widget.fg_stroke.color = palette.text;
    }

    let theme = if dark { Theme::Dark } else { Theme::Light };
    ctx.set_theme(theme);
    ctx.set_visuals_of(theme, visuals);
    ctx.style_mut_of(theme, |style| {
        style.spacing.button_padding = vec2(9., 4.);
        style.spacing.item_spacing = vec2(6., 4.);
        style.spacing.interact_size.y = 26.;
        style.spacing.window_margin = Margin::same(12);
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
    fn theme_switch_updates_surfaces_and_preserves_control_geometry() {
        let ctx = Context::default();
        for dark in [true, false, true] {
            apply(&ctx, dark);
            let style = ctx.style_of(ctx.theme());
            let palette = Palette::new(dark);
            assert_eq!(style.visuals.dark_mode, dark);
            assert_eq!(style.visuals.extreme_bg_color, palette.content);
            assert_eq!(style.visuals.panel_fill, palette.chrome);
            assert_ne!(style.visuals.table.stripe_fill, Some(palette.content));
            assert_eq!(
                style.visuals.widgets.inactive.corner_radius,
                CornerRadius::same(4)
            );
            assert_eq!(style.spacing.button_padding, vec2(9., 4.));
            assert_eq!(style.spacing.interact_size.y, 26.);
            assert!(style.spacing.scroll.floating);
        }
    }
}
