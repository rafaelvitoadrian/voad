//! The login dialog owns the viewport while it is open. Do not paint the SQL
//! editor behind it or dispatch worksheet shortcuts into the current session.
use super::super::design::{self as d, ACTION, FIELD, GAP, Glyph, INSET, ROW, Surface, UNIT};
use super::*;
use egui::{Align, Align2, Button, Layout, Rect, RichText, Sense, Stroke, Ui, Vec2, pos2, vec2};

struct FrameLayout {
    card: Rect,
    header: Rect,
    left: Rect,
    right: Rect,
    split: f32,
    inset: f32,
}

impl FrameLayout {
    fn new(view: Rect, manage: bool) -> Self {
        let compact = view.width() < 820. || view.height() < 640.;
        let inset = if compact { 4. * UNIT } else { INSET };
        let size = (view.size() - Vec2::splat(inset * 2.))
            .min(vec2(if manage { 1008. } else { 864. }, 608.));
        let card = Rect::from_center_size(view.center(), size);
        let header = Rect::from_min_size(card.min, vec2(size.x, if compact { 60. } else { 82. }));
        let split = card.left() + size.x * 0.444;
        let y = header.bottom() + inset * 0.75;
        let bottom = card.bottom() - inset;
        let left = Rect::from_min_max(pos2(card.left() + inset, y), pos2(split - inset, bottom));
        let right = Rect::from_min_max(pos2(split + inset, y), pos2(card.right() - inset, bottom));
        Self {
            card,
            header,
            left,
            right,
            split,
            inset,
        }
    }
}

pub(super) fn indices(rows: &[SavedConnection], filter: &str) -> Vec<usize> {
    let needle = filter.to_lowercase();
    rows.iter()
        .enumerate()
        .filter_map(|(index, r)| {
            (needle.is_empty()
                || [&r.user, &r.database, &r.alias]
                    .iter()
                    .any(|s| s.to_lowercase().contains(&needle)))
            .then_some(index)
        })
        .collect()
}

impl VoadApp {
    pub(in crate::native_ui) fn render_database_login(&mut self, root: &mut Ui) {
        let ctx = root.ctx().clone();
        let layout = FrameLayout::new(root.max_rect(), self.login_ui.manage);
        let palette = Surface::new(self.dark_mode);
        Surface::paint_canvas(root);
        let p = root.painter();
        p.rect_filled(layout.card, d::PANEL, palette.base);
        p.rect_stroke(layout.card, d::PANEL, Stroke::new(1., palette.line), egui::StrokeKind::Inside);
        p.hline(
            layout.card.x_range().shrink(UNIT * 3.),
            layout.header.bottom(),
            Stroke::new(1., palette.line),
        );
        if !self.login_ui.manage {
            p.vline(
                layout.split,
                egui::Rangef::new(layout.header.bottom(), layout.card.bottom() - UNIT * 3.),
                Stroke::new(1., palette.line),
            );
        }
        let popup_open = egui::Popup::is_any_open(&ctx);
        let blocked = self.login_ui.dialog.is_some() || self.show_tns_editor;
        let mut base = d::area(root, "login-surface", layout.card);
        if blocked || self.connecting || self.login_ui.testing {
            base.disable();
        }
        self.login_header(&mut base, &layout, palette);
        if self.login_ui.manage {
            let body = Rect::from_min_max(layout.left.min, layout.right.max);
            let mut manager = d::area(&mut base, "profiles", body);
            manager.heading("Manage connections");
            manager.add_space(UNIT);
            self.login_toolbar(&ctx, &mut manager);
            let h = (manager.available_height() - ACTION - GAP * 2.).max(FIELD);
            self.login_table(&ctx, &mut manager, h);
            let footer = Rect::from_min_max(pos2(body.left(), body.bottom() - ACTION), body.max);
            d::area(&mut base, "manager-actions", footer).horizontal(|ui| {
                if palette.button(ui, "Back", 96., false).clicked() {
                    self.login_ui.manage = false;
                }
                self.login_feedback(ui, palette);
            });
        } else {
            self.saved_logins(&mut d::area(&mut base, "saved", layout.left), palette);
            self.login_fields(&mut d::area(&mut base, "signin", layout.right), palette);
        }
        if !blocked
            && !self.connecting
            && self.login_ui.dialog.is_none()
            && !self.show_tns_editor
            && !popup_open
            && !egui::Popup::is_any_open(&ctx)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            if self.login_ui.manage {
                self.login_ui.manage = false;
            } else {
                self.show_login_modal = false;
            }
        }
        if !self.show_login_modal {
            self.login_ui.dismiss();
        } else {
            self.render_login_dialog(&ctx);
        }
    }

    fn login_header(&mut self, root: &mut Ui, layout: &FrameLayout, t: Surface) {
        let mut ui = d::area(
            root,
            "identity",
            layout.header.shrink2(vec2(layout.inset, 0.)),
        );
        let r = ui.max_rect();
        let c = r.left_center() + vec2(18., 0.);
        d::draw(ui.painter(), c, Glyph::Logo, t.ink);
        let word = ui.painter().text(
            c + vec2(28., 0.),
            Align2::LEFT_CENTER,
            "VOAD",
            d::title(23.),
            t.ink,
        );
        ui.painter().text(
            word.right_center() + vec2(GAP, 1.),
            Align2::LEFT_CENTER,
            "for Oracle",
            d::body(),
            t.muted,
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().interact_size = Vec2::splat(32.);
            if t.icon_button(ui, Glyph::Close, "Close login", false)
                .clicked()
            {
                self.show_login_modal = false;
            }
            ui.add_space(GAP);
            self.theme_picker(ui,t);
        });
    }

    fn saved_logins(&mut self, ui: &mut Ui, t: Surface) {
        let ctx = ui.ctx().clone();
        t.apply(ui);
        ui.spacing_mut().interact_size = Vec2::splat(32.);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Saved connections").font(d::title(17.)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if t.icon_button(ui, Glyph::Plus, "Add login record", false)
                    .clicked()
                {
                    self.login_ui.dialog = Some(LoginDialog::Record(Box::new(Record {
                        req: blank_login(self.options.save_passwords_default),
                        more: false,
                        connect: false,
                        details: LoginDetails::default(),
                    })));
                }
            });
        });
        ui.add_space(UNIT);
        let search = ui.add_sized(
            [ui.available_width(), FIELD],
            theme::text_field(&mut self.login_filter)
                .margin(egui::Margin {
                    left: 36,
                    right: 10,
                    top: 5,
                    bottom: 5,
                })
                .hint_text(RichText::new("Search connections").color(t.muted)),
        );
        d::draw(
            ui.painter(),
            search.rect.left_center() + vec2(18., 0.),
            Glyph::Search,
            t.muted,
        );
        ui.add_space(GAP);
        if self
            .login_ui
            .matches
            .as_ref()
            .is_none_or(|(q, _)| q != &self.login_filter)
        {
            self.login_ui.matches = Some((
                self.login_filter.clone(),
                indices(&self.saved_connections, &self.login_filter),
            ));
        }
        let mut selected = None;
        let mut action = None;
        let matches = &self.login_ui.matches.as_ref().unwrap().1;
        let width = ui.available_width();
        let list_height = (ui.available_height() - ACTION - GAP).max(ROW);
        let (rect, _) = ui.allocate_exact_size(vec2(width, list_height), Sense::hover());
        let mut list = d::area(ui, "profiles-list", rect);
        if matches.is_empty() {
            t.message(
                &mut list,
                if self.login_filter.is_empty() {
                    "Use + to add your first connection."
                } else {
                    "No matches. Try another user or database."
                },
                false,
                false,
            );
        } else {
            let row_height = if list_height < ROW * 3. + GAP * 2. {
                (list_height / 3. - GAP).max(52.)
            } else {
                ROW
            };
            d::list(
                &mut list,
                "saved-list",
                row_height,
                matches.len(),
                |ui, range| {
                    for &i in &matches[range] {
                        let r = &self.saved_connections[i];
                        let active = self.login_req.connection_id.as_ref() == Some(&r.id);
                        let (row, response) = ui.allocate_exact_size(
                            vec2(ui.available_width(), row_height),
                            Sense::click(),
                        );
                        let hot = response.hovered() || response.has_focus();
                        t.card(ui, row, active, hot);
                        t.profile_row(ui, row, &r.user, &r.database, r.favorite, active);
                        response.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::Role::Button,
                                ui.is_enabled(),
                                format!("{} @ {}", r.user, r.database),
                            )
                        });
                        if response.double_clicked() {
                            action = Some((r.id.clone(), LoginRowAction::Connect));
                        } else if response.clicked() {
                            selected = Some(r.id.clone());
                        }
                        response.context_menu(|ui| {
                            if let Some(a) = row_menu(ui) {
                                action = Some((r.id.clone(), a));
                            }
                        });
                        response
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(format!(
                                "{}@{}\nDouble-click to connect",
                                r.user, r.database
                            ));
                    }
                },
            );
        }
        if let Some((id, a)) = action {
            self.login_row_action(&ctx, &id, a);
        } else if let Some(id) = selected {
            self.select_login(&id);
        }
        let manage = ui.add_sized(
            [width, ACTION],
            Button::new(
                RichText::new("Manage connections")
                    .font(d::title(13.))
                    .color(t.ink),
            )
            .fill(t.field)
            .stroke(Stroke::new(1., t.line))
            .corner_radius(d::RADIUS),
        );
        d::draw(
            ui.painter(),
            manage.rect.left_center() + vec2(22., 0.),
            Glyph::Settings,
            t.muted,
        );
        if manage.has_focus() || manage.hovered() {
            ui.painter().rect_stroke(
                manage.rect,
                d::RADIUS,
                Stroke::new(1., t.accent),
                egui::StrokeKind::Inside,
            );
        }
        if manage
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            self.login_ui.reveal = false;
            self.login_ui.manage = true;
        }
    }

    fn login_feedback(&self, ui: &mut Ui, t: Surface) {
        let waiting = self.connecting || self.login_ui.testing;
        let message = if self.connecting {
            "Connecting…"
        } else if self.login_ui.testing {
            "Testing connection…"
        } else {
            &self.login_status
        };
        if !message.is_empty() {
            t.message(ui, message, self.login_ui.status_is_error, waiting);
        }
    }

    fn login_fields(&mut self, ui: &mut Ui, t: Surface) {
        let ctx = ui.ctx().clone();
        t.apply(ui);
        let w = ui.available_width();
        let (heading, _) = ui.allocate_exact_size(vec2(w, 32.), Sense::hover());
        ui.painter().text(
            heading.left_center(),
            Align2::LEFT_CENTER,
            "Database login",
            d::title(21.),
            t.ink,
        );
        ui.add_space(UNIT);
        let previous_method = self.login_req.method;
        t.segments(
            ui,
            &mut self.login_req.method,
            &[
                (ConnectMethod::Tns, "TNS"),
                (ConnectMethod::Direct, "Direct"),
                (ConnectMethod::Ldap, "LDAP"),
            ],
        );
        if previous_method != self.login_req.method {
            self.set_login_status(String::new(), false);
        }
        let status_height =
            if self.login_status.is_empty() && !self.login_ui.testing && !self.connecting {
                0.
            } else {
                20.
            };
        let h = (ui.available_height() - ACTION - 2. * GAP - status_height).max(ROW);
        let (form, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
        let mut fields = d::area(ui, "login-form", form);
        let mut submit = false;

        egui::ScrollArea::vertical()
            .id_salt("credentials")
            .auto_shrink([false, false])
            .show(&mut fields, |ui| {
                let compact = h < 260.;
                if compact {
                    ui.spacing_mut().interact_size.y = 32.;
                    ui.spacing_mut().item_spacing.y = UNIT;
                }
                ui.set_width((ui.available_width() - if compact { GAP } else { 0. }).max(180.));
                ui.add_space(UNIT);
                let req = &mut self.login_req;
                let credentials =
                    |ui: &mut Ui, username: bool, req: &mut ConnectRequest, reveal: &mut bool| {
                        if username {
                            let username =
                                ui.label(RichText::new("Username").font(d::small()).color(t.muted));
                            let user = t
                                .input(ui, &mut req.user, "Oracle username", false)
                                .labelled_by(username.id);
                            return user.lost_focus();
                        }
                        let password =
                            ui.label(RichText::new("Password").font(d::small()).color(t.muted));
                        let pass = t.password(ui, &mut req.password, reveal, password.id);
                        pass.lost_focus()
                    };
                let mut lost = false;
                if compact || req.method == ConnectMethod::Direct {
                    ui.columns(2, |cols| {
                        for (i, column) in cols.iter_mut().enumerate() {
                            lost |= credentials(column, i == 0, req, &mut self.login_ui.reveal);
                        }
                    });
                } else {
                    for user in [true, false] {
                        lost |= credentials(ui, user, req, &mut self.login_ui.reveal);
                    }
                }
                submit = lost && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let more = self.login_ui.more;
                connection_fields(ui, req, &self.login_ui.aliases, &mut self.login_ui.more);
                let mut scroll_end = !more && self.login_ui.more;
                if !compact {
                    ui.label(RichText::new("Connect as").font(d::small()).color(t.muted));
                }
                ui.horizontal(|ui| {
                    roles(ui, &mut req.connect_as);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .button(if self.login_ui.advanced {
                                "Less options"
                            } else {
                                "Advanced"
                            })
                            .clicked()
                        {
                            self.login_ui.advanced = !self.login_ui.advanced;
                            scroll_end = self.login_ui.advanced;
                        }
                    });
                });
                if self.login_ui.advanced {
                    ui.add_space(UNIT);
                    ui.label("Connection color");
                    color_picker(ui, &mut req.color);
                    let ldap = req.method == ConnectMethod::Ldap;
                    ui.horizontal(|ui| {
                        if ui
                            .button(if ldap { "LDAP Editor" } else { "SQLNET Editor" })
                            .clicked()
                        {
                            self.open_login_network_editor(if ldap { "ldap" } else { "sqlnet" });
                        }
                        ui.add_enabled(false, Button::new("SSH…"))
                            .on_disabled_hover_text(
                                "SSH tunneling is unavailable in the native Thin client.",
                            );
                    });
                    ui.label("Oracle Home: Voad Thin");
                }
                if scroll_end {
                    ui.scroll_to_cursor(Some(Align::Max));
                }
            });
        if status_height > 0. {
            let (status, _) = ui.allocate_exact_size(vec2(w, status_height), Sense::hover());
            self.login_feedback(&mut d::area(ui, "login-feedback", status), t);
        } else {
            ui.add_space(GAP);
        }
        ui.horizontal(|ui| {
            let busy = self.connecting
                || self.login_ui.testing
                || self.login_ui.dialog.is_some()
                || self.show_tns_editor;
            if busy {
                ui.disable();
            }
            let test_width = (w * 0.34).round();
            if t.button(ui, "Test", test_width, false).clicked() {
                self.test_login(&ctx, self.login_req.clone());
            }
            let connect = t.button(ui, "Connect", w - test_width - GAP, true);
            if !busy
                && !self.login_ui.testing
                && (connect.clicked()
                    || submit
                    || (!ctx.egui_wants_keyboard_input()
                        && ctx.input(|i| i.key_pressed(egui::Key::Enter))))
            {
                self.launch_login(&ctx, self.login_req.clone());
            }
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn split_keeps_both_panes_on_screen() {
        for size in [vec2(680., 460.), vec2(1024., 768.), vec2(1440., 900.)] {
            let layout = FrameLayout::new(Rect::from_min_size(egui::Pos2::ZERO, size), false);
            assert!(
                layout.card.contains_rect(layout.left) && layout.card.contains_rect(layout.right)
            );
            assert!(!layout.left.intersects(layout.right));
            assert!(layout.right.width() > 300. && layout.left.width() > 245.);
        }
    }
    #[test]
    fn closing_resets_sensitive_and_transient_views() {
        let mut state = LoginUi {
            reveal: true,
            manage: true,
            dialog: Some(LoginDialog::Delete("dummy".into())),
            ..Default::default()
        };
        state.dismiss();
        assert!(!state.reveal && !state.manage && state.dialog.is_none());
    }
    #[test]
    fn profile_cache_tracks_grouping_and_invalidates_on_reload() {
        let mut state = LoginUi {
            group: Some(0),
            ..Default::default()
        };
        let mut rows = vec![
            SavedConnection::default(),
            SavedConnection {
                user: "DBA".into(),
                ..Default::default()
            },
        ];
        state.index_table(&rows, "");
        let entries = &state.table.as_ref().unwrap().entries;
        assert!(matches!(&entries[0],ProfileRow::Group(title) if title=="DBA"));
        assert!(matches!(entries[1], ProfileRow::Record(1)));
        state.group = None;
        state.index_table(&rows, "DBA");
        assert!(matches!(
            &state.table.as_ref().unwrap().entries[..],
            [ProfileRow::Record(1)]
        ));
        rows.clear();
        state.invalidate();
        state.index_table(&rows, "DBA");
        assert!(state.table.unwrap().entries.is_empty());
    }
    #[tokio::test]
    async fn login_owns_keyboard_and_does_not_open_a_worksheet() {
        let (mut app, ctx) = crate::native_ui::tests::make_app();
        let saved = app.workspace.editor_tabs.len();
        let key = egui::Event::Key {
            key: egui::Key::N,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::CTRL,
        };
        let mut output = ctx.run_ui(
            egui::RawInput {
                events: vec![key],
                ..Default::default()
            },
            |ui| app.render_ui(ui),
        );
        output.textures_delta.clear();
        assert!(app.show_login_modal);
        assert_eq!(app.workspace.editor_tabs.len(), saved);
    }
    #[test]
    fn filter_uses_alias_user_or_database_only() {
        let r = SavedConnection {
            alias: "Analytics".into(),
            password: "should-not-match".into(),
            ..Default::default()
        };
        let rows = [r];
        assert_eq!(indices(&rows, "LYTI"), [0]);
        assert!(indices(&rows, "should-not-match").is_empty());
        assert!(indices(&rows, "unknown").is_empty());
    }
}
