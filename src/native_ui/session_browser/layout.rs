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
    fn duplicate_caption(&self) -> bool {
        let mut seen = BTreeSet::new();
        self.detail_order
            .iter()
            .filter(|k| !self.hidden_details.contains(*k))
            .any(|k| !seen.insert(self.caption(k).to_lowercase()))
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
                self.cursor_split = 0.5;
                self.wait_split = 0.5;
                self.internal_splits=initial_splits();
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
        if let Some(next) = resize_grip(ui, handle, "sessions-divider", axis) {
            prefs.split[axis] = next.map_or(0.5, |pos| {
                dragged_fraction(length, pos - area.min[axis], stacked, reverse)
            });
        }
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
                    let conflict = draft.duplicate_caption();
                    ok = ui
                        .add_enabled(!conflict, theme::primary_button(ui, "OK"))
                        .clicked();
                    if conflict {
                        ui.colored_label(
                            ui.visuals().error_fg_color,
                            "Use distinct names for visible tabs.",
                        );
                    }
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

// No event, reset, or a new leading edge in screen coordinates.
fn resize_grip(
    ui: &mut egui::Ui,
    handle: egui::Rect,
    id: &str,
    axis: usize,
) -> Option<Option<f32>> {
    let res = ui
        .interact(
            handle,
            ui.scope_id().with(id),
            egui::Sense::click_and_drag(),
        )
        .on_hover_cursor(if axis == 1 {
            egui::CursorIcon::ResizeVertical
        } else {
            egui::CursorIcon::ResizeHorizontal
        })
        .on_hover_text("Drag or use arrow keys to resize · Home or double-click to reset");
    let tokens = theme::ThemeTokens::of(ui);
    ui.painter().rect_filled(handle, 0., tokens.bg_sidebar);
    let bar = if axis == 1 {
        egui::vec2(48., 3.)
    } else {
        egui::vec2(3., 48.)
    };
    ui.painter().rect_filled(
        egui::Rect::from_center_size(handle.center(), bar),
        2.,
        if res.hovered() || res.dragged() || res.has_focus() {
            tokens.info
        } else {
            tokens.text_muted_on_chrome
        },
    );
    if res.clicked() {res.request_focus();}
    if res.has_focus(){
        use egui::{Key,Modifiers};
        let (minus,plus)=if axis==1{(Key::ArrowUp,Key::ArrowDown)}else{(Key::ArrowLeft,Key::ArrowRight)};
        for (key,delta) in [(minus,-12.),(plus,12.),(Key::Home,0.)]{
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE,key)){
                ui.ctx().request_repaint();
                return Some((delta!=0.).then_some(handle.min[axis]+delta));
            }
        }
    }
    if res.double_clicked() {
        Some(None)
    } else if res.dragged() {
        ui.ctx().request_repaint();
        res.interact_pointer_pos()
            .map(|pos| Some(pos[axis] - handle.size()[axis] * 0.5))
    } else {
        None
    }
}

// Keep the same targets as the master/detail grip. The two detail views
// have independent fractions, even when the outer dock changes sides.
const DETAIL_GRIP: f32 = 10.;

pub(super) fn detail_panes(
    ui: &mut egui::Ui,
    id: &'static str,
    ratio: &mut f32,
    second: &mut bool,
    labels: [&str; 2],
    controls: impl FnOnce(&mut egui::Ui),
) -> [Option<egui::Ui>; 2] {
    let row = theme::CONTROL_HEIGHT + ui.spacing().item_spacing.y;
    let minimum = row * 3.;
    let compact = ui.available_height() < row + 2. * minimum + DETAIL_GRIP;
    ui.horizontal_wrapped(|ui| {
        if compact {
            for (index, label) in labels.iter().enumerate() {
                if theme::modern_tab(ui, None, label, *second == (index == 1), None)
                    .0
                    .clicked()
                {
                    *second = index == 1;
                }
            }
        }
        controls(ui);
    });
    let area = ui.available_rect_before_wrap();
    ui.allocate_rect(area, egui::Sense::hover());
    let mut bounds = [area; 2];
    if !compact && area.height()>DETAIL_GRIP {
        let height = area.height() - DETAIL_GRIP;
        let min = minimum.min(height * 0.5);
        let extent = |h: f32| h.clamp(min, height - min);
        let mut grip = area;
        grip.min.y += extent(*ratio * height);
        grip.max.y = grip.min.y + DETAIL_GRIP;
        if let Some(next) = resize_grip(ui, grip, id, 1) {
            *ratio = next.map_or(0.5, |pos| extent(pos - area.top()) / height);
        }
        bounds[0].max.y = grip.top();
        bounds[1].min.y = grip.bottom();
    }
    std::array::from_fn(|index| {
        if compact && (*second != (index == 1)) {
            return None;
        }
        let rect = bounds[index];
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt((id, index)).max_rect(rect));
        child.set_clip_rect(rect.intersect(ui.clip_rect()));
        Some(child)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicate_visible_names56() {
        let mut p = Preferences::default();
        p.normalize();
        let id = p.detail_order[1].clone();
        p.detail_labels.insert(
            id.clone(),
            format!(" {} ", p.caption(&p.detail_order[0]).to_lowercase()),
        );
        assert!(p.duplicate_caption());
        p.hidden_details.insert(id);
        assert!(!p.duplicate_caption());
    }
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
    fn internal_splits54_restore_and_migrate() {
        let mut state = State::default();
        state.prefs.internal_splits = [0.25, 0.7, 0.33];
        let mut serialized = serde_json::to_value(state.save_layout()).unwrap();
        let mut restored = State::default();
        restored.restore_layout(serde_json::from_value(serialized.clone()).unwrap());
        assert_eq!(restored.prefs.internal_splits, [0.25, 0.7, 0.33]);
        serialized
            .as_object_mut()
            .unwrap()
            .remove("internal_splits");
        restored.restore_layout(serde_json::from_value(serialized).unwrap());
        assert_eq!(restored.prefs.internal_splits, [0.5; 3]);
    }

    #[test]
    fn detail_grip_clamps_resets_and_persists_independently() {
        let ctx = egui::Context::default();
        let mut prefs: Preferences = serde_json::from_str(r#"{"vertical":true}"#).unwrap();
        assert_eq!([prefs.cursor_split, prefs.wait_split], [0.5; 2]);
        let mut now = 1.;
        let mut frame = |ratio: &mut f32, events| {
            now += 0.06;
            let mut handle = egui::Pos2::ZERO;
            let mut out = ctx.run_ui(
                egui::RawInput {
                    time: Some(now),
                    events,
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(640., 540.),
                    )),
                    ..Default::default()
                },
                |ui| {
                    let [Some(a), Some(b)] =
                        detail_panes(ui, "detail", ratio, &mut false, ["A", "B"], |_| {})
                    else {
                        panic!("expected two panes")
                    };
                    let a = a.clip_rect();
                    let b = b.clip_rect();
                    assert_eq!(b.top() - a.bottom(), DETAIL_GRIP);
                    assert!(
                        a.height() >= 3. * theme::CONTROL_HEIGHT
                            && b.height() >= 3. * theme::CONTROL_HEIGHT
                    );
                    handle = a.center_bottom() + egui::vec2(0., DETAIL_GRIP / 2.);
                },
            );
            out.textures_delta.clear();
            handle
        };
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let p = frame(&mut prefs.cursor_split, vec![]);
        frame(
            &mut prefs.cursor_split,
            vec![egui::Event::PointerMoved(p), button(p, true)],
        );
        let q = p + egui::vec2(0., 400.);
        frame(&mut prefs.cursor_split, vec![egui::Event::PointerMoved(q)]);
        frame(&mut prefs.cursor_split, vec![button(q, false)]);
        let restored: Preferences =
            serde_json::from_str(&serde_json::to_string(&prefs).unwrap()).unwrap();
        assert!(restored.cursor_split > 0.6 && restored.cursor_split < 0.9);
        assert_eq!(restored.wait_split, 0.5);
        assert_eq!(restored.split, [0.5; 2]);
        let p = frame(&mut prefs.cursor_split, vec![]);
        for _ in 0..2 {
            frame(
                &mut prefs.cursor_split,
                vec![egui::Event::PointerMoved(p), button(p, true)],
            );
            frame(&mut prefs.cursor_split, vec![button(p, false)]);
        }
        assert_eq!(prefs.cursor_split, 0.5);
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
