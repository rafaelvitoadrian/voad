use super::*;

impl Preferences {
    pub(super) fn normalize(&mut self) {
        let mut seen = BTreeSet::new();
        self.detail_order.retain(|key| {
            SESSION_DETAIL_TABS.iter().any(|(k, _)| k == key) && seen.insert(key.clone())
        });
        for &(key, _) in SESSION_DETAIL_TABS {
            if !seen.contains(key) {
                self.detail_order.push(key.into());
            }
        }
        if self
            .detail_order
            .iter()
            .all(|k| self.hidden_details.contains(k))
        {
            self.hidden_details.clear();
        }
    }
    pub(super) fn caption<'a>(&'a self, key: &'a str) -> &'a str {
        self.detail_labels
            .get(key)
            .map(|v| v.trim())
            .filter(|v| !v.is_empty())
            .or_else(|| {
                SESSION_DETAIL_TABS
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map(|(_, v)| *v)
            })
            .unwrap_or(key)
    }
    pub(super) fn dock_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Details", |ui| {
            for (stacked, left, label) in [
                (false, false, "Dock right"),
                (false, true, "Dock left"),
                (true, false, "Dock below"),
            ] {
                if ui
                    .selectable_label(
                        self.vertical == stacked && (stacked || self.details_left == left),
                        label,
                    )
                    .clicked()
                {
                    self.vertical = stacked;
                    if !stacked {
                        self.details_left = left;
                    }
                    ui.close();
                }
            }
            if ui.button("Reset split").clicked() {
                self.split = [0.5; 2];
                ui.close();
            }
        });
    }
}

// The stored fraction always belongs to the list, including when it is on the right.
fn extent(length: f32, fraction: f32, stacked: bool) -> f32 {
    let min = if stacked {
        // At the minimum window size, keep a group and its first session visible
        // while leaving enough room for the SQL actions and three text lines.
        (length * 0.4).clamp(130., 172.)
    } else {
        280.0_f32
    }
    .min(length * 0.5);
    (length * fraction).clamp(min, length - min)
}

fn dragged_fraction(length: f32, first: f32, stacked: bool, reverse: bool) -> f32 {
    let fraction = if reverse {
        1. - first / length
    } else {
        first / length
    };
    extent(length, fraction, stacked) / length
}

impl VoadApp {
    pub(super) fn session_split(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let prefs = &mut self.workspace.session_browser.prefs;
        let area = ui.available_rect_before_wrap();
        let stacked = prefs.vertical;
        let reverse = !stacked && prefs.details_left;
        let axis = usize::from(stacked);
        let total = area.size()[axis];
        let grip = 9_f32.min(total);
        let length = total - grip;
        if length < 2. {
            return;
        }
        let list = extent(length, prefs.split[axis], stacked);
        let mut a = area;
        let mut b = area;
        let mut handle = area;
        a.max[axis] = area.min[axis] + if reverse { length - list } else { list };
        b.min[axis] = a.max[axis] + grip;
        handle.min[axis] = a.max[axis];
        handle.max[axis] = b.min[axis];
        ui.allocate_rect(area, egui::Sense::hover());
        let res = ui
            .interact(
                handle,
                ui.scope_id().with("sessions-divider"),
                egui::Sense::click_and_drag(),
            )
            .on_hover_cursor(if stacked {
                egui::CursorIcon::ResizeVertical
            } else {
                egui::CursorIcon::ResizeHorizontal
            })
            .on_hover_text("Drag to resize · Double-click to reset");
        if res.double_clicked() {
            prefs.split[axis] = 0.5;
        } else if res.dragged()
            && let Some(pos) = res.interact_pointer_pos()
        {
            let first = pos[axis] - area.min[axis] - grip * 0.5;
            prefs.split[axis] = dragged_fraction(length, first, stacked, reverse);
            ctx.request_repaint();
        }
        let tokens = theme::ThemeTokens::of(ui);
        ui.painter().rect_filled(handle, 0., tokens.bg_sidebar);
        let bar = if stacked {
            egui::vec2(48., 3.)
        } else {
            egui::vec2(3., 48.)
        };
        ui.painter().rect_filled(
            egui::Rect::from_center_size(handle.center(), bar),
            2.,
            if res.hovered() || res.dragged() {
                tokens.info
            } else {
                tokens.text_muted_on_chrome
            },
        );
        let (master, detail) = if reverse { (b, a) } else { (a, b) };
        for (is_list, rect) in [(true, master), (false, detail)] {
            let mut pane = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(("session-pane", is_list))
                    .max_rect(rect),
            );
            pane.set_clip_rect(ui.clip_rect().intersect(rect));
            pane.spacing_mut().item_spacing.y = 3.;
            if is_list {
                self.render_sessions(ctx, &mut pane);
            } else {
                self.render_details(ctx, &mut pane);
            }
        }
    }
}

impl State {
    pub(super) fn apply_tabs(&mut self, mut draft: Preferences) -> bool {
        draft.normalize();
        self.prefs.detail_order = draft.detail_order;
        self.prefs.hidden_details = draft.hidden_details;
        self.prefs.detail_labels = draft.detail_labels;
        if self.prefs.hidden_details.contains(&self.detail) {
            self.detail = self
                .prefs
                .detail_order
                .iter()
                .find(|k| !self.prefs.hidden_details.contains(*k))
                .unwrap()
                .clone();
            self.reset_details();
            self.sql_tab = SqlTab::Statement;
            return true;
        }
        false
    }

    pub(in crate::native_ui) fn configuring_tabs(&self) -> bool {
        self.show_details
    }

    pub(super) fn configure_tabs(&mut self, ctx: &egui::Context) -> bool {
        if !self.show_details {
            return false;
        }
        if self.detail_draft.is_none() {
            self.detail_row.clone_from(&self.detail);
        }
        let selected = &mut self.detail_row;
        let draft = self.detail_draft.get_or_insert_with(|| self.prefs.clone());
        let mut ok = false;
        let mut cancel = false;
        design::window("Configure Detail Tabs")
            .open(&mut self.show_details)
            .default_width(580.)
            .collapsible(false)
            .resizable(true)
            .show(ctx, |ui| {
                ctx.memory_mut(|m| m.set_modal_layer(ui.layer_id()));
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Show all").clicked() {
                        draft.hidden_details.clear();
                    }
                    if ui
                        .button("Only Session")
                        .on_hover_text("Show only the default Session tab")
                        .clicked()
                    {
                        draft.hidden_details = draft
                            .detail_order
                            .iter()
                            .filter(|key| *key != SESSION_DETAIL_TABS[0].0)
                            .cloned()
                            .collect();
                    }
                    if ui.button("Alphabetize").clicked() {
                        let mut sorted = draft.detail_order.clone();
                        sorted.sort_by_cached_key(|id| draft.caption(id).to_lowercase());
                        draft.detail_order = sorted;
                    }
                    if ui.button("Reset names").clicked() {
                        draft.detail_labels.clear();
                    }
                    if ui.button("Reset order").clicked() {
                        draft.detail_order = Preferences::default().detail_order;
                    }
                    if ui.button("Defaults").clicked() {
                        *draft = Preferences::default();
                    }
                });
                ui.separator();
                let last = draft.detail_order.len() - 1;
                let mut movement = draft
                    .detail_order
                    .iter()
                    .position(|id| id == selected)
                    .and_then(|row| {
                        ctx.input_mut(|i| {
                            for (key, dest) in [
                                (Key::ArrowUp, row.saturating_sub(1)),
                                (Key::ArrowDown, (row + 1).min(last)),
                                (Key::T, 0),
                                (Key::B, last),
                            ] {
                                if i.consume_key(egui::Modifiers::CTRL, key) {
                                    return Some((row, dest));
                                }
                            }
                            None
                        })
                    });
                let reveal = ui.scope_id().with("moved-detail");
                let scroll = ui
                    .data_mut(|d| d.remove_temp::<bool>(reveal))
                    .unwrap_or_default();
                let visible_count = draft
                    .detail_order
                    .iter()
                    .filter(|id| !draft.hidden_details.contains(*id))
                    .count();
                egui::ScrollArea::both()
                    .max_height(
                        (ui.available_height()
                            .min(ctx.content_rect().height() - 130.)
                            - 50.)
                            .clamp(75., 370.),
                    )
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        egui::Grid::new("detail-settings")
                            .striped(true)
                            .show(ui, |ui| {
                                for heading in ["Show", "Original name", "New name", "Move"] {
                                    ui.strong(heading);
                                }
                                ui.end_row();
                                for (i, id) in draft.detail_order.iter().enumerate() {
                                    let original = SESSION_DETAIL_TABS
                                        .iter()
                                        .find(|(key, _)| *key == id)
                                        .unwrap()
                                        .1;
                                    let mut show = !draft.hidden_details.contains(id);
                                    if ui
                                        .add_enabled(
                                            !show || visible_count > 1,
                                            egui::Checkbox::without_text(&mut show),
                                        )
                                        .changed()
                                    {
                                        selected.clone_from(id);
                                        if show {
                                            draft.hidden_details.remove(id);
                                        } else {
                                            draft.hidden_details.insert(id.clone());
                                        }
                                    }
                                    let name = if self.detail == *id {
                                        egui::RichText::new(original).strong()
                                    } else {
                                        original.into()
                                    };
                                    let row =
                                        ui.selectable_label(*selected == *id, name).on_hover_text(
                                            "Ctrl+↑ / ↓ to move · Ctrl+T / B for first or last",
                                        );
                                    if row.clicked() {
                                        selected.clone_from(id);
                                    }
                                    if scroll && *selected == *id {
                                        row.scroll_to_me(None);
                                    }
                                    let rename = ui.add_sized(
                                        [144., theme::CONTROL_HEIGHT],
                                        theme::text_field(
                                            draft.detail_labels.entry(id.clone()).or_default(),
                                        )
                                        .id(ui.scope_id().with(("rename", id)))
                                        .desired_width(144.)
                                        .hint_text(original)
                                        .char_limit(64),
                                    );
                                    if rename.gained_focus() || rename.clicked() {
                                        selected.clone_from(id);
                                    }
                                    ui.horizontal(|ui| {
                                        for (label, target) in [
                                            ("First", 0),
                                            ("Up", i.saturating_sub(1)),
                                            ("Down", (i + 1).min(last)),
                                            ("Last", last),
                                        ] {
                                            if ui
                                                .add_enabled(
                                                    i != target,
                                                    egui::Button::new(label).small(),
                                                )
                                                .clicked()
                                            {
                                                movement = Some((i, target));
                                            }
                                        }
                                    });
                                    ui.end_row();
                                }
                            });
                    });
                if let Some((from, to)) = movement {
                    let value = draft.detail_order.remove(from);
                    selected.clone_from(&value);
                    draft.detail_order.insert(to, value);
                    ui.data_mut(|d| d.insert_temp(reveal, true));
                    ctx.request_repaint();
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ok = ui.add(theme::primary_button(ui, "OK")).clicked();
                    cancel = ui.button("Cancel").clicked();
                });
            });
        if ok || cancel || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
            self.show_details = false;
        }
        if !self.show_details
            && let Some(draft) = self.detail_draft.take()
            && ok
        {
            return self.apply_tabs(draft);
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keyboard_moves_only_the_draft_and_escape_discards_it() {
        let mut state = State {
            show_details: true,
            detail: "io".into(),
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let render = |state: &mut State, key: Key, modifiers| {
            let events = vec![egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers,
            }];
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(680., 480.),
                    )),
                    ..Default::default()
                },
                |_| {
                    state.configure_tabs(&ctx);
                },
            );
            output.textures_delta.clear();
        };
        let original = state.prefs.detail_order.clone();
        for (key, row) in [
            (Key::T, 0),
            (Key::ArrowDown, 1),
            (Key::B, 10),
            (Key::ArrowUp, 9),
        ] {
            render(&mut state, key, egui::Modifiers::CTRL);
            assert_eq!(state.detail_draft.as_ref().unwrap().detail_order[row], "io");
            assert_eq!(state.prefs.detail_order, original);
        }
        render(&mut state, Key::Escape, egui::Modifiers::NONE);
        assert!(state.detail_draft.is_none() && !state.show_details);
        assert_eq!(state.prefs.detail_order, original);
    }

    #[test]
    fn layout_migrates_and_guards_both_panes() {
        let old: Preferences = serde_json::from_str(r#"{"vertical":true}"#).unwrap();
        assert!(old.vertical);
        assert!(!Preferences::default().vertical);
        assert_eq!(dragged_fraction(1000., 400., false, false), 0.4);
        assert_eq!(dragged_fraction(1000., 400., false, true), 0.6);
        assert_eq!(dragged_fraction(600., 150., true, false), 172. / 600.);
        assert_eq!(dragged_fraction(800., 200., true, false), 0.25);
        assert_eq!(extent(1000., 0., false), 280.);
        assert_eq!(extent(1000., 1., false), 720.);
        assert_eq!(extent(170., 0.9, true), 85.);
        assert_eq!(extent(310., 0., true), 130.);
        assert_eq!(extent(310., 1., true), 180.);
        assert_eq!(extent(310., 0.5, true), 155.);
    }
    #[test]
    fn draft_does_not_change_live_state_and_commit_rehomes_hidden_selection() {
        let mut s = State::default();
        let mut draft = s.prefs.clone();
        draft.detail_order = vec!["io".into(), "io".into(), "obsolete".into()];
        draft.hidden_details.insert(s.detail.clone());
        draft.detail_labels.insert("io".into(), "Disk".into());
        assert_eq!(s.prefs.caption("io"), "IO");
        assert!(s.apply_tabs(draft));
        assert_eq!(s.detail, "io");
        assert_eq!(s.prefs.detail_order.len(), 11);
        let restored: Preferences =
            serde_json::from_str(&serde_json::to_string(&s.prefs).unwrap()).unwrap();
        assert_eq!(restored.caption("io"), "Disk");
        assert!(!s.apply_tabs(restored));
    }
}
