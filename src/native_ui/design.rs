//! Shared control metrics, semantic surfaces and desktop interaction states.
use super::theme;
use eframe::egui::*;

pub(super) const UNIT: f32 = 4.;
pub(super) const GAP: f32 = UNIT * 2.;
pub(super) const INSET: f32 = UNIT * 8.;
pub(super) const FIELD: f32 = UNIT * 10.;
pub(super) const ROW: f32 = UNIT * 17.;
pub(super) const ACTION: f32 = UNIT * 11.;
pub(super) const RADIUS: u8 = 12;
pub(super) const PANEL: u8 = 32;
pub(super) fn motion() -> f32 {
    static DURATION: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *DURATION.get_or_init(|| {
        if std::env::var_os("VOAD_REDUCE_MOTION").is_some() {
            0.
        } else {
            0.12
        }
    })
}

#[derive(Clone, Copy)]
pub(super) struct Surface {
    pub ink: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub line: Color32,
    pub base: Color32,
    pub field: Color32,
    pub hover: Color32,
    pub selected: Color32,
    pub primary: Color32,
    pub on_primary: Color32,
    pub danger: Color32,
    pub favorite: Color32,
    pub track: Color32,
    pub icon_bg: Color32,
}
pub(super) fn is_dark(choice: &str, system: Option<Theme>) -> bool {
    match choice {
        "light" => false,
        "dark" => true,
        _ => system == Some(Theme::Dark),
    }
}
pub(super) fn title(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Inter Semibold".into()))
}
pub(super) fn body() -> FontId {
    FontId::new(14., FontFamily::Name("Inter".into()))
}
pub(super) fn small() -> FontId {
    FontId::new(13., FontFamily::Name("Inter".into()))
}

impl Surface {
    pub fn new(dark: bool) -> Self {
        let rgb = Color32::from_rgb;
        let rgba = Color32::from_rgba_unmultiplied;
        if dark {
            Self {
                ink: rgb(246, 249, 255),
                muted: rgb(184, 199, 222),
                accent: rgb(140, 195, 255),
                line: rgba(193, 216, 255, 45),
                base: rgb(19, 29, 48),
                field: rgba(144, 181, 234, 25),
                hover: rgba(166, 206, 255, 42),
                selected: rgba(59, 131, 226, 70),
                primary: Color32::WHITE,
                on_primary: rgb(12, 21, 35),
                danger: rgb(255, 155, 157),
                favorite: rgb(255, 207, 110),
                track: rgba(0, 8, 22, 116),
                icon_bg: rgba(151, 194, 255, 32),
            }
        } else {
            Self {
                ink: rgb(14, 33, 59),
                muted: rgb(60, 84, 115),
                accent: rgb(17, 86, 180),
                line: rgba(21, 58, 99, 39),
                base: rgb(241, 249, 255),
                field: rgba(255, 255, 255, 175),
                hover: rgba(255, 255, 255, 142),
                selected: rgba(255, 255, 255, 211),
                primary: rgb(12, 26, 45),
                on_primary: Color32::WHITE,
                danger: rgb(150, 26, 43),
                favorite: rgb(181, 108, 0),
                track: rgba(44, 84, 128, 25),
                icon_bg: rgba(54, 121, 207, 28),
            }
        }
    }
    pub fn paint_canvas(ui: &Ui) {
        ui.painter()
            .rect_filled(ui.max_rect(), 0, theme::ThemeTokens::of(ui).bg_chrome);
    }

    pub fn apply(self, ui: &mut Ui) {
        let style = ui.style_mut();
        style.animation_time = motion();
        style.spacing.item_spacing = vec2(GAP, GAP);
        style.spacing.interact_size.y = FIELD;
        style.spacing.button_padding = vec2(12., 6.);
        style.text_styles.insert(TextStyle::Body, body());
        style.text_styles.insert(TextStyle::Button, body());
        style.text_styles.insert(TextStyle::Small, small());
        let v = &mut style.visuals;
        v.override_text_color = Some(self.ink);
        v.extreme_bg_color = self.field;
        v.text_edit_bg_color = Some(self.field);
        v.faint_bg_color = self.track;
        v.hyperlink_color = self.accent;
        v.weak_text_color = Some(self.muted);
        let w = &mut v.widgets;
        for (widget, bg, edge) in [
            (&mut w.inactive, self.field, self.line),
            (&mut w.hovered, self.hover, self.accent),
            (&mut w.active, self.selected, self.accent),
            (&mut w.open, self.selected, self.accent),
        ] {
            widget.corner_radius = RADIUS.into();
            widget.bg_stroke = Stroke::new(1., edge);
            widget.weak_bg_fill = bg;
            widget.bg_fill = bg;
            widget.fg_stroke.color = self.ink;
        }
    }
    pub fn action(self, caption: &str, primary: bool, height: f32) -> Button<'static> {
        let (fill, ink, edge) = if primary {
            (self.primary, self.on_primary, Color32::TRANSPARENT)
        } else {
            (self.field, self.ink, self.line)
        };
        Button::new(
            RichText::new(caption)
                .font(title(if height >= FIELD { 14. } else { 12.5 }))
                .color(ink),
        )
        .fill(fill)
        .stroke(Stroke::new(1., edge))
        .corner_radius(height / 2.)
    }
    pub fn button(self, ui: &mut Ui, caption: &str, width: f32, primary: bool) -> Response {
        let response = ui.add_sized([width, ACTION], self.action(caption, primary, ACTION));
        if response.hovered() || response.has_focus() {
            ui.painter().rect_stroke(
                response.rect.expand(2.),
                ACTION / 2. + 2.,
                Stroke::new(1.5, self.accent),
                StrokeKind::Outside,
            );
        }
        response.on_hover_cursor(CursorIcon::PointingHand)
    }
    pub fn input(self, ui: &mut Ui, value: &mut String, hint: &str, secret: bool) -> Response {
        ui.add_sized(
            [ui.available_width(), FIELD],
            theme::text_field(value)
                .password(secret)
                .margin(Margin::symmetric(12, 6))
                .hint_text(RichText::new(hint).color(self.muted)),
        )
    }
    pub fn card(self, ui: &Ui, rect: Rect, selected: bool, hot: bool) {
        if hot || selected {
            ui.painter().rect(
                rect,
                RADIUS,
                if selected { self.selected } else { self.hover },
                Stroke::new(
                    1.,
                    if selected {
                        self.accent.gamma_multiply(0.52)
                    } else {
                        self.line
                    },
                ),
                StrokeKind::Inside,
            );
        }
    }
    pub fn message(self, ui: &mut Ui, text: &str, error: bool, loading: bool) {
        ui.spacing_mut().interact_size.y = 18.;
        ui.horizontal_wrapped(|ui| {
            if loading {
                ui.add(Spinner::new().size(16.).color(self.accent));
            }
            ui.add(
                Label::new(RichText::new(text).font(small()).color(if error {
                    self.danger
                } else {
                    self.muted
                }))
                .truncate(),
            )
            .on_hover_text(text);
        });
    }
    pub fn profile_row(
        self,
        ui: &Ui,
        row: Rect,
        name_text: &str,
        subtitle: &str,
        favorite: bool,
        active: bool,
    ) {
        let t = self;
        let p = ui.painter();
        let c = row.left_center() + vec2(32., 0.);
        let icon = Rect::from_center_size(c, Vec2::splat(38.));
        p.rect_filled(icon, RADIUS, t.icon_bg);
        draw(p, c, Glyph::Database, t.accent);
        let label = c + vec2(31., -10.);
        let text = p.with_clip_rect(
            Rect::from_min_max(pos2(label.x, row.top()), row.max - vec2(40., 0.))
                .intersect(ui.clip_rect()),
        );
        let name = text.text(label, Align2::LEFT_CENTER, name_text, title(15.), t.ink);
        if favorite {
            draw(
                &text,
                name.right_center() + vec2(15., 0.),
                Glyph::Star,
                t.favorite,
            );
        }
        text.text(
            label + vec2(0., 21.),
            Align2::LEFT_CENTER,
            subtitle,
            small(),
            t.muted,
        );
        if active {
            draw(
                p,
                row.right_center() - vec2(20., 0.),
                Glyph::Check,
                t.accent,
            );
        }
    }
    pub fn password(
        self,
        ui: &mut Ui,
        value: &mut String,
        reveal: &mut bool,
        label: Id,
    ) -> Response {
        let t = self;
        let pass = ui
            .add_sized(
                [ui.available_width(), FIELD],
                theme::text_field(value)
                    .margin(Margin {
                        left: 12,
                        right: 44,
                        top: 5,
                        bottom: 5,
                    })
                    .password(!*reveal)
                    .hint_text("Password"),
            )
            .labelled_by(label);

        let bounds =
            Rect::from_center_size(pass.rect.right_center() - vec2(22., 0.), Vec2::splat(32.));
        let mut eye = area(ui, "reveal", bounds);
        eye.spacing_mut().interact_size = Vec2::splat(32.);
        let (symbol, tip) = if *reveal {
            (Glyph::Hidden, "Hide password")
        } else {
            (Glyph::Eye, "Show password")
        };
        if t.icon_button(&mut eye, symbol, tip, false).clicked() {
            *reveal = !*reveal;
        }
        pass
    }
    pub fn segments<T: Copy + PartialEq>(self, ui: &mut Ui, value: &mut T, items: &[(T, &str)]) {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), FIELD), Sense::hover());
        ui.painter().rect_filled(rect, RADIUS, self.track);
        let previous = ui.spacing().interact_size;
        ui.spacing_mut().interact_size.y = FIELD - 2. * UNIT;
        let width = (rect.width() - 2. * UNIT) / items.len() as f32;
        for (i, (key, caption)) in items.iter().enumerate() {
            let slot = Rect::from_min_size(
                rect.min + vec2(UNIT + i as f32 * width, UNIT),
                vec2(width, FIELD - UNIT * 2.),
            );
            let response = ui.place(
                slot,
                Button::new(
                    RichText::new(*caption)
                        .font(title(13.))
                        .color(if *key == *value { self.ink } else { self.muted }),
                )
                .fill(if *key == *value {
                    self.selected
                } else {
                    Color32::TRANSPARENT
                })
                .stroke(Stroke::NONE)
                .corner_radius(RADIUS - 3)
                .min_size(slot.size()),
            );
            if response.has_focus() || response.hovered() {
                ui.painter().rect_stroke(
                    slot,
                    RADIUS - 3,
                    Stroke::new(1., self.accent),
                    StrokeKind::Inside,
                );
            }
            if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                *value = *key;
            }
        }
        ui.spacing_mut().interact_size = previous;
    }
    pub fn icon_button(self, ui: &mut Ui, icon: Glyph, caption: &str, chosen: bool) -> Response {
        let button = ui.add(
            Button::new("")
                .min_size(Vec2::splat(32.))
                .fill(if chosen {
                    self.selected
                } else {
                    Color32::TRANSPARENT
                })
                .stroke(Stroke::NONE)
                .corner_radius(9),
        );
        let hot = button.hovered() || button.has_focus();
        if hot {
            ui.painter().rect_stroke(
                button.rect,
                9,
                Stroke::new(1., self.accent),
                StrokeKind::Inside,
            );
        }
        draw(
            ui.painter(),
            button.rect.center(),
            icon,
            if chosen || hot { self.ink } else { self.muted },
        );
        button.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), caption));
        button
            .on_hover_text(caption)
            .on_hover_cursor(CursorIcon::PointingHand)
    }
}

pub(super) fn area(ui: &mut Ui, id: &str, rect: Rect) -> Ui {
    let mut child = ui.new_child(
        UiBuilder::new()
            .id_salt(id)
            .max_rect(rect)
            .layout(Layout::top_down(Align::Min)),
    );
    child.set_clip_rect(ui.clip_rect().intersect(rect.expand(3.)));
    child
}
pub(super) fn window<'a>(caption: impl IntoAtoms<'a>) -> Window<'a> {
    Window::new(caption).title_bar(true)
}

pub(super) fn empty(ui: &mut Ui, title_text: &str, detail: &str) -> Response {
    let t = Surface::new(ui.visuals().dark_mode);
    let h = ui.available_height().clamp(30., 180.);
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width().max(1.), h),
        Sense::focusable_noninteractive(),
    );
    let p = ui.painter_at(rect);
    let mut c = rect.center();
    if h > 99. {
        p.circle_filled(c - vec2(0., 29.), 19., t.icon_bg);
        draw(&p, c - vec2(0., 29.), Glyph::Database, t.accent);
        c.y += 19.;
    }
    if h >= 52. {
        p.text(
            c - vec2(0., 10.),
            Align2::CENTER_CENTER,
            title_text,
            title(14.),
            t.ink,
        );
        c.y += 12.;
    }
    p.text(c, Align2::CENTER_CENTER, detail, small(), t.muted);
    response.on_hover_text(detail)
}

pub(super) fn list(
    ui: &mut Ui,
    id: &str,
    row_height: f32,
    rows: usize,
    draw: impl FnMut(&mut Ui, std::ops::Range<usize>),
) {
    ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink([false, false])
        .show_rows(ui, row_height, rows, draw);
}
pub(super) fn table(ui: &mut Ui) -> egui_extras::TableBuilder<'_> {
    egui_extras::TableBuilder::new(ui).striped(true)
}
pub(super) fn modal(ctx: &Context, id: Id, body: impl FnOnce(&mut Ui)) -> ModalResponse<()> {
    Modal::new(id).show(ctx, body)
}

#[derive(Clone, Copy)]
pub(super) enum Glyph {
    Plus,
    Close,
    Search,
    Sun,
    Moon,
    Monitor,
    Database,
    Check,
    Star,
    Settings,
    Eye,
    Hidden,
    Logo,
    Down,
}
pub(super) fn draw(p: &Painter, c: Pos2, g: Glyph, color: Color32) {
    use crate::voad_icons as icons;
    let (model, size) = match g {
        Glyph::Logo => (icons::LOGO, 36.),
        Glyph::Plus => (icons::SCHEMA_CREATE, 20.),
        Glyph::Close => (icons::CLOSE, 18.),
        Glyph::Search => (icons::OBJECT_SEARCH, 19.),
        Glyph::Sun => (icons::SUN, 20.),
        Glyph::Moon => (icons::MOON, 20.),
        Glyph::Monitor => (icons::MONITOR, 20.),
        Glyph::Database => (icons::DATABASE, 22.),
        Glyph::Check => (icons::CHECK, 19.),
        Glyph::Star => (icons::STAR, 17.),
        Glyph::Settings => (icons::SETTINGS, 20.),
        Glyph::Eye => (icons::EYE, 20.),
        Glyph::Hidden => (icons::HIDDEN, 20.),
        Glyph::Down => (icons::DROPDOWN, 16.),
    };
    let img = model.image(p.ctx().global_style().visuals.dark_mode, size);
    if let Ok(eframe::egui::load::TexturePoll::Ready { texture }) =
        img.load_for_size(p.ctx(), Vec2::splat(size))
    {
        p.image(
            texture.id,
            Rect::from_center_size(c, Vec2::splat(size)),
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::from_white_alpha(color.a()),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_theme_overrides_system_and_classic_tracks_it() {
        assert!(is_dark("classic", Some(Theme::Dark)));
        assert!(!is_dark("system", Some(Theme::Light)));
        assert!(is_dark("dark", Some(Theme::Light)));
        assert!(!is_dark("light", Some(Theme::Dark)));
        assert!(!is_dark("system", None));
    }
}
