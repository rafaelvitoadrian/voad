//! Query Builder groups four nonfloating panels, grouped by dock site.
//! Persist geometry and tab selection only, never a query, task or result.
use super::*;
use crate::{store::UserStore, voad_icons};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub(super) enum Pane {
    Browser,
    Sql,
    Results,
    Messages,
    #[default]
    Designer,
}
use Pane::*;
const TOOLS: [Pane; 4] = [Browser, Sql, Results, Messages];
impl Pane {
    fn label(self) -> &'static str {
        match self {
            Browser => "Query Browser",
            Sql => "Generated Query",
            Results => "Query Results",
            Messages => "Messages",
            Designer => "Designer",
        }
    }
    fn button(self, ui: &egui::Ui) -> egui::Button<'static> {
        match self {
            Designer => egui::Button::new(self.label()),
            _ => egui::Button::image_and_text(
                match self {
                    Results => voad_icons::img(ui, voad_icons::ED_GRID, 16.),
                    Messages => voad_icons::img(ui, voad_icons::ED_MESSAGES, 16.),
                    Sql => voad_icons::img(ui, voad_icons::ED_SQL, 16.),
                    _ => voad_icons::img(ui, voad_icons::QUERY_BUILDER, 16.),
                },
                self.label(),
            ),
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
enum Site {
    Left,
    Right,
    Top,
    Bottom,
    Hidden,
}
use Site::*;
const EDGES: [Site; 4] = [Left, Right, Top, Bottom];
impl Site {
    fn name(self) -> &'static str {
        match self {
            Left => "Left",
            Right => "Right",
            Top => "Top",
            Bottom => "Bottom",
            Hidden => "Hidden",
        }
    }
    fn horizontal(self) -> bool {
        matches!(self, Top | Bottom)
    }
    fn first(self) -> bool {
        matches!(self, Left | Top)
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Layout {
    sites: [Site; 4],
    size: [f32; 4],
    active: [Pane; 4],
}
impl Default for Layout {
    fn default() -> Self {
        Self {
            sites: [Left, Bottom, Bottom, Bottom],
            size: [0.32, 0.32, 0.36, 0.36],
            active: [Browser, Results, Messages, Sql],
        }
    }
}
impl Layout {
    fn tabs(&self, site: Site) -> Vec<Pane> {
        TOOLS
            .into_iter()
            .filter(|p| self.sites[*p as usize] == site)
            .collect()
    }
    fn selected(&self, site: Site) -> Option<Pane> {
        let current = self.active[site as usize];
        let tabs = self.tabs(site);
        if tabs.contains(&current) {
            Some(current)
        } else {
            tabs.first().copied()
        }
    }
    fn check(&self) -> Result<()> {
        ensure!(
            self.size
                .iter()
                .all(|s| s.is_finite() && (0.05..=0.95).contains(s)),
            "Invalid panel dimensions."
        );
        Ok(())
    }
    fn compact(&self, size: Vec2) -> bool {
        let panels =
            |sites: [Site; 2]| sites.iter().filter(|s| self.sites.contains(s)).count() as f32;
        size.x < 300. + panels([Left, Right]) * 202. || size.y < 146. + panels([Top, Bottom]) * 134.
    }
}
#[derive(Default, Serialize, Deserialize)]
struct Library {
    names: BTreeMap<String, Layout>,
    current: String,
}
const KEY: &str = "query-builder-desktops-v1";
impl Library {
    fn change(
        store: &UserStore,
        name: &str,
        layout: Option<&Layout>,
        replace: bool,
    ) -> Result<Self> {
        let name = name.trim();
        ensure!(
            !name.is_empty() && name.chars().count() <= 60 && !name.chars().any(char::is_control),
            "Enter a desktop name of 1–60 characters."
        );
        let mut lib: Self = store.load_tool_setting(KEY);
        if let Some(v) = layout {
            v.check()?;
            ensure!(
                replace || !lib.names.contains_key(name),
                "Confirm before replacing an existing desktop."
            );
            lib.names.insert(name.into(), v.clone());
            lib.current = name.into();
        } else {
            ensure!(lib.names.remove(name).is_some(), "Desktop not found.");
            if lib.current == name {
                lib.current.clear();
            }
        }
        store.save_tool_setting(KEY, &lib)?;
        Ok(lib)
    }
}
#[derive(Default)]
pub(super) struct Desktop {
    layout: Layout,
    selected: Pane,
    full: Option<Pane>,
    loaded: bool,
    saved: String,
    input: String,
    dialog: bool,
    library: Option<Library>,
    confirm: Option<(String, bool)>,
    notice: String,
    jump: Option<String>,
}
impl Desktop {
    pub(super) fn reveal(&mut self, p: Pane) {
        self.selected = p;
        if p != Designer {
            let site = &mut self.layout.sites[p as usize];
            if *site == Hidden {
                *site = Layout::default().sites[p as usize];
            }
            self.layout.active[*site as usize] = p;
        }
        if self.full.is_some() {
            self.full = Some(p);
        }
    }
    fn move_to(&mut self, p: Pane, site: Site) {
        if p == Designer {
            return;
        }
        self.full = None;
        self.layout.sites[p as usize] = site;
        if site == Hidden {
            if self.selected == p {
                self.selected = Designer;
            }
        } else {
            self.reveal(p);
        }
    }
    fn restore(&mut self, lib: &Library, name: &str) -> Result<()> {
        let layout = lib
            .names
            .get(name)
            .ok_or_else(|| anyhow::anyhow!("No saved desktop selected."))?;
        layout.check()?;
        self.layout = layout.clone();
        self.saved = name.into();
        self.input = name.into();
        self.selected = Designer;
        self.full = None;
        self.confirm = None;
        Ok(())
    }
    fn reset(&mut self) {
        self.layout = Layout::default();
        self.full = None;
        self.selected = Designer;
        self.confirm = None;
    }
    fn toggle(&mut self, p: Pane) {
        if self.full == Some(p) {
            self.full = None
        } else {
            self.reveal(p);
            self.full = Some(p);
        }
    }
    pub(super) fn controls(&mut self, ui: &mut egui::Ui, store: &UserStore) {
        if !self.loaded {
            self.loaded = true;
            let lib: Library = store.load_tool_setting(KEY);
            if !lib.current.is_empty()
                && let Err(e) = self.restore(&lib, &lib.current)
            {
                self.notice = e.to_string();
                self.dialog = true;
            }
        }
        let mut open = self.dialog;
        ui.menu_button("Desktop", |ui| {
            if ui.button("Configure Desktop Layout…").clicked() {
                open = true;
                self.confirm = None;
                self.notice.clear();
                ui.close();
            }
            if ui.button("Restore Default Desktop").clicked() {
                self.reset();
                ui.close();
            }
            ui.separator();
            for p in [Designer, Browser, Sql, Results, Messages] {
                if ui
                    .add(p.button(ui).selected(self.selected == p).frame(false))
                    .clicked()
                {
                    self.full = None;
                    self.reveal(p);
                    ui.close();
                }
            }
            ui.separator();
            for (p, label) in [
                (Designer, "Full Screen Designer"),
                (Sql, "Full Screen Editor"),
                (Results, "Full Screen Grid"),
            ] {
                if ui.selectable_label(self.full == Some(p), label).clicked() {
                    self.toggle(p);
                    ui.close();
                }
            }
        });
        if self.full.is_some() && ui.button("Restore panels").clicked() {
            self.full = None;
        }
        if !open {
            self.dialog = false;
            return;
        }
        let mut lib = self
            .library
            .take()
            .unwrap_or_else(|| store.load_tool_setting::<Library>(KEY));
        egui::Window::new("Configure Desktop Layout")
            .id(ui.scope_id().with("qb-config"))
            .open(&mut open)
            .resizable(true)
            .vscroll(true)
            .show(ui.ctx(), |ui| {
                ui.horizontal_wrapped(|ui| {
                    egui::ComboBox::from_id_salt("desktop-name")
                        .selected_text(if self.saved.is_empty() {
                            "Saved desktops"
                        } else {
                            &self.saved
                        })
                        .show_ui(ui, |ui| {
                            let mut pick = None;
                            for name in lib.names.keys() {
                                if ui.selectable_label(self.saved == *name, name).clicked() {
                                    pick = Some(name.clone());
                                }
                            }
                            if let Some(name) = pick {
                                self.notice = match self.restore(&lib, &name).and_then(|()| {
                                    lib.current = name;
                                    store.save_tool_setting(KEY, &lib)
                                }) {
                                    Ok(()) => String::new(),
                                    Err(e) => e.to_string(),
                                };
                                ui.close();
                            }
                        });
                    if ui
                        .add(
                            theme::text_field(&mut self.input)
                                .desired_width(164.)
                                .hint_text("Desktop name"),
                        )
                        .changed()
                    {
                        self.confirm = None;
                        self.notice.clear();
                    }
                });
                egui::Grid::new("query-panel-locations").show(ui, |ui| {
                    for p in TOOLS {
                        ui.label(p.label());
                        let site = self.layout.sites[p as usize];
                        egui::ComboBox::from_id_salt(p)
                            .selected_text(site.name())
                            .show_ui(ui, |ui| {
                                for edge in EDGES.into_iter().chain([Hidden]) {
                                    if ui.selectable_label(edge == site, edge.name()).clicked() {
                                        self.move_to(p, edge);
                                        self.confirm = None;
                                        ui.close();
                                    }
                                }
                            });
                        ui.end_row();
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Restore Default Desktop").clicked() {
                        self.reset();
                    }
                    if ui
                        .add_enabled(
                            lib.names.contains_key(&self.saved),
                            egui::Button::new("Revert to Last Saved Desktop"),
                        )
                        .clicked()
                    {
                        let key = self.saved.clone();
                        self.notice = self
                            .restore(&lib, &key)
                            .err()
                            .map(|e| e.to_string())
                            .unwrap_or_default();
                    }
                });
                ui.separator();
                let name = self.input.trim().to_owned();
                let exists = lib.names.contains_key(&name);
                let mut action = None;
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            !name.is_empty(),
                            egui::Button::image_and_text(
                                voad_icons::img(ui, voad_icons::WORKSPACE_SAVE, 16.),
                                "Save Desktop",
                            ),
                        )
                        .clicked()
                    {
                        if exists {
                            self.confirm = Some((name.clone(), false));
                        } else {
                            action = Some((false, false));
                        }
                    }
                    if ui
                        .add_enabled(
                            exists,
                            egui::Button::image_and_text(
                                voad_icons::img(ui, voad_icons::DESKTOP_DELETE, 16.),
                                "Delete Desktop…",
                            ),
                        )
                        .clicked()
                    {
                        self.confirm = Some((name.clone(), true));
                    }
                });
                if let Some((target, delete)) = self.confirm.clone() {
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .button(format!(
                                "{} “{}”",
                                if delete { "Delete" } else { "Replace" },
                                target
                            ))
                            .clicked()
                        {
                            action = Some((delete, true));
                        }
                        if ui.button("Cancel").clicked() {
                            self.confirm = None;
                        }
                    });
                }
                if let Some((delete, replace)) = action {
                    self.confirm = None;
                    self.notice = match Library::change(
                        store,
                        &name,
                        (!delete).then_some(&self.layout),
                        replace,
                    ) {
                        Ok(updated) if delete => {
                            lib = updated;
                            if self.saved == name {
                                self.saved.clear();
                            }
                            self.input.clear();
                            "Desktop deleted. Current panels kept.".into()
                        }
                        Ok(updated) => {
                            lib = updated;
                            self.saved = name;
                            "Desktop saved locally.".into()
                        }
                        Err(e) => e.to_string(),
                    };
                }
                if !self.notice.is_empty() {
                    ui.label(&self.notice);
                }
            });
        self.library = open.then_some(lib);
        self.dialog = open;
    }
}

struct Group {
    site: Option<Site>,
    rect: Rect,
    tabs: Vec<Pane>,
    active: Pane,
}
struct Split {
    edge: Site,
    rect: Rect,
    length: f32,
    extent: f32,
    min: f32,
    max: f32,
}
impl Split {
    fn resize(&self, delta: Vec2) -> f32 {
        let offset = if self.edge.horizontal() {
            delta.y
        } else {
            delta.x
        };
        ((self.extent + if self.edge.first() { offset } else { -offset }).clamp(self.min, self.max)
            / self.length)
            .clamp(0.05, 0.95)
    }
}
impl Desktop {
    fn regions(&self, area: Rect) -> (Vec<Group>, Vec<Split>) {
        if let Some(p) = self.full {
            return (
                vec![Group {
                    site: None,
                    rect: area,
                    tabs: vec![p],
                    active: p,
                }],
                vec![],
            );
        }
        if self.layout.compact(area.size()) {
            let mut tabs = vec![Designer];
            tabs.extend(
                TOOLS
                    .into_iter()
                    .filter(|p| self.layout.sites[*p as usize] != Hidden),
            );
            let active = if tabs.contains(&self.selected) {
                self.selected
            } else {
                Designer
            };
            return (
                vec![Group {
                    site: None,
                    rect: area,
                    tabs,
                    active,
                }],
                vec![],
            );
        }
        let mut groups = vec![];
        let mut splits = vec![];
        let mut center = area;
        for edge in [Top, Bottom, Left, Right] {
            let Some(active) = self.layout.selected(edge) else {
                continue;
            };
            let axis = usize::from(edge.horizontal());
            let length = area.size()[axis];
            let min = if edge.horizontal() { 128. } else { 196. };
            let opposite = if edge == Top { Bottom } else { Right };
            let reserve = if edge.first() && self.layout.sites.contains(&opposite) {
                min + 6.
            } else {
                0.
            };
            let max =
                (center.size()[axis] - reserve - 6. - if edge.horizontal() { 146. } else { 300. })
                    .max(min);
            let extent = (length * self.layout.size[edge as usize]).clamp(min, max);
            let mut rect = center;
            let mut divider = center;
            if edge.first() {
                rect.max[axis] = center.min[axis] + extent;
                divider.min[axis] = rect.max[axis];
                center.min[axis] = rect.max[axis] + 6.;
                divider.max[axis] = center.min[axis];
            } else {
                rect.min[axis] = center.max[axis] - extent;
                divider.max[axis] = rect.min[axis];
                center.max[axis] = rect.min[axis] - 6.;
                divider.min[axis] = center.max[axis];
            }
            splits.push(Split {
                edge,
                rect: divider,
                length,
                extent,
                min,
                max,
            });
            groups.push(Group {
                site: Some(edge),
                rect,
                tabs: self.layout.tabs(edge),
                active,
            });
        }
        groups.push(Group {
            site: None,
            rect: center,
            tabs: vec![Designer],
            active: Designer,
        });
        (groups, splits)
    }
    fn divider(&mut self, ui: &mut egui::Ui, s: &Split) {
        let r = ui
            .interact(
                s.rect,
                ui.scope_id().with(("query-divider", s.edge)),
                egui::Sense::click_and_drag(),
            )
            .on_hover_cursor(if s.edge.horizontal() {
                egui::CursorIcon::ResizeVertical
            } else {
                egui::CursorIcon::ResizeHorizontal
            });
        let index = s.edge as usize;
        let palette = theme::ThemeTokens::of(ui);
        if r.double_clicked() {
            self.layout.size[index] = Layout::default().size[index];
        } else if r.dragged() {
            self.layout.size[index] = s.resize(r.drag_delta());
        }
        let color = if r.hovered() || r.dragged() {
            palette.info
        } else {
            palette.border_hairline
        };
        let half = if s.edge.horizontal() {
            vec2(s.rect.width() / 2., 0.)
        } else {
            vec2(0., s.rect.height() / 2.)
        };
        ui.painter().line_segment(
            [s.rect.center() - half, s.rect.center() + half],
            egui::Stroke::new(1., color),
        );
        r.on_hover_text("Drag to resize. Double-click to reset.");
    }
    fn header(&mut self, ui: &mut egui::Ui, g: &Group) -> Pane {
        let mut active = g.active;
        egui::ScrollArea::horizontal()
            .id_salt("pane-tabs")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let key = ui.scope_id().with("tab-in-view");
                    let old = ui.data_mut(|d| {
                        let before = d.get_temp::<Pane>(key);
                        d.insert_temp(key, g.active);
                        before
                    });
                    for &p in &g.tabs {
                        let r = ui.add(
                            p.button(ui)
                                .selected(active == p)
                                .frame(false)
                                .sense(egui::Sense::click_and_drag()),
                        );
                        if p == active && old != Some(p) && g.tabs.len() > 1 {
                            r.scroll_to_me(Some(egui::Align::Center));
                        }
                        if r.clicked() {
                            active = p;
                            self.reveal(p);
                        }
                        if r.double_clicked() {
                            self.toggle(p);
                        }
                        if p != Designer {
                            r.dnd_set_drag_payload(p);
                            r.context_menu(|ui| {
                                for site in EDGES.into_iter().chain([Hidden]) {
                                    if ui
                                        .selectable_label(Some(site) == g.site, site.name())
                                        .clicked()
                                    {
                                        self.move_to(p, site);
                                        ui.close();
                                    }
                                }
                                if ui.button("Full screen").clicked() {
                                    self.toggle(p);
                                    ui.close();
                                }
                            });
                        }
                    }
                });
            });
        active
    }
    fn drop_targets(&mut self, ui: &mut egui::Ui, area: Rect) {
        let Some(p) = egui::DragAndDrop::payload::<Pane>(ui.ctx()) else {
            return;
        };
        let palette = theme::ThemeTokens::of(ui);
        let painter = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            ui.scope_id().with("query-drop"),
        ));
        for site in EDGES {
            let mut r = area;
            let a = usize::from(site.horizontal());
            if site.first() {
                r.max[a] = area.min[a] + area.size()[a] * 0.24;
            } else {
                r.min[a] = area.max[a] - area.size()[a] * 0.24;
            }
            if !site.horizontal() {
                r.min.y += area.height() * 0.24;
                r.max.y -= area.height() * 0.24;
            }
            let over = ui
                .ctx()
                .pointer_hover_pos()
                .is_some_and(|pos| r.contains(pos));
            painter.rect_filled(
                r.shrink(2.),
                3.,
                if over {
                    palette.selection
                } else {
                    palette.bg_popover
                },
            );
            painter.text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                site.name(),
                egui::TextStyle::Button.resolve(ui.style()),
                palette.text_primary,
            );
            if over && ui.input(|i| i.pointer.any_released()) {
                self.move_to(*p, site);
                egui::DragAndDrop::take_payload::<Pane>(ui.ctx());
                ui.ctx().request_repaint();
            }
        }
    }
    pub(super) fn jump_to(&mut self, key: &str, r: &egui::Response) {
        if self.jump.as_deref() == Some(key) {
            r.scroll_to_me(Some(egui::Align::Min));
            r.request_focus();
            self.jump = None;
        }
    }
}

impl Design {
    pub(super) fn query_pending(&self) -> bool {
        self.expr.pending() || self.compound.raw && self.blocks.pending(&self.compound.text)
    }
    pub(super) fn design_menu(
        &mut self,
        ui: &mut egui::Ui,
        catalog: &Catalog,
        store: &UserStore,
        key: &str,
        editor: Option<&str>,
        status: &mut String,
    ) {
        ui.set_max_width(430.);
        let running = self.query_task.running();
        if ui
            .add_enabled(
                !self.tables.is_empty() || self.compound.raw,
                egui::Button::new("Save design"),
            )
            .on_hover_text("Save the design locally for this schema. Result rows are excluded.")
            .clicked()
        {
            *status = match store.save_tool_setting(key, &self.saved()) {
                Ok(()) => "Query design saved locally.".into(),
                Err(e) => e.to_string(),
            };
            ui.close();
        }
        if ui
            .add_enabled(!running, egui::Button::new("Restore saved design"))
            .clicked()
        {
            *status = match self.restore_design(store.load_tool_setting(key), catalog) {
                Ok(()) => "Saved design restored without running SQL.".into(),
                Err(e) => e.to_string(),
            };
            ui.close();
        }
        ui.separator();
        if ui
            .selectable_value(&mut self.compound.raw, false, "Use designer")
            .clicked()
        {
            self.desktop.reveal(Designer);
            ui.close();
        }
        if ui
            .selectable_value(&mut self.compound.raw, true, "Use SQL source")
            .clicked()
        {
            if self.compound.text.is_empty()
                && let Ok(query) = self.visual_query(catalog)
            {
                self.compound.text = query;
            }
            self.desktop.reveal(Sql);
            ui.close();
        }
        if ui
            .add_enabled(
                !running && editor.is_some(),
                egui::Button::new("Import from Editor"),
            )
            .clicked()
            && let Some(text) = editor
        {
            self.import_error.clear();
            self.close_result();
            self.blocks = Default::default();
            text.clone_into(&mut self.compound.text);
            self.compound.raw = true;
            self.desktop.reveal(Sql);
            ui.close();
        }
        if !self.compound.raw
            && ui
                .add_enabled(!running, egui::Button::new("Design query blocks…"))
                .on_hover_text("Edit CTEs, expressions and subqueries in this design.")
                .clicked()
        {
            let base = if self.tables.is_empty() {
                Ok("SELECT * FROM dual".to_string())
            } else {
                self.visual_query(catalog)
            };
            match base.and_then(|text| self.blocks.map(&text).map(|_| text)) {
                Ok(sql) => {
                    self.compound.text = sql;
                    self.compound.raw = true;
                    self.desktop.reveal(Designer);
                    self.close_result();
                    self.import_error.clear();
                    ui.close();
                }
                Err(e) => *status = e.to_string(),
            }
        }
        if self.compound.raw {
            let map=ui.add_enabled(!running&&self.compound.parts.is_empty(),egui::Button::new("Map SQL to designer")).on_hover_text("Replace the current design with the SELECT source. The original text stays in SQL source.").clicked();
            let blocks = ui
                .add_enabled(!running, egui::Button::new("Edit query blocks"))
                .clicked();
            if map || blocks {
                let result = if map {
                    import::parse(&self.compound.text, catalog)
                        .and_then(|d| self.restore_design(d, catalog))
                        .or_else(|e| {
                            self.blocks
                                .map(&self.compound.text)
                                .map_err(|detail| anyhow::anyhow!("{e} {detail}"))
                        })
                } else {
                    self.blocks.map(&self.compound.text)
                };
                match result {
                    Ok(()) => {
                        self.close_result();
                        self.desktop.reveal(Designer);
                        self.import_error.clear();
                        ui.close();
                    }
                    Err(e) => self.import_error = e.to_string(),
                }
            }
            if !self.import_error.is_empty() {
                theme::error_banner(ui, &self.import_error);
            }
        }
        ui.collapsing("Set operations and subqueries", |ui| self.compound.edit(ui));
    }
    fn browser(&mut self, ui: &mut egui::Ui) {
        if self.compound.raw {
            if self.blocks.tree_view(ui, &self.compound.text) {
                self.desktop.reveal(Designer);
            }
            return;
        }
        egui::ScrollArea::both()
            .id_salt("query-outline")
            .show(ui, |ui| {
                if self.tables.is_empty() {
                    ui.weak("Add a table in Designer.");
                }
                for (i, table) in self.tables.iter().enumerate() {
                    let name = table.key();
                    if ui
                        .selectable_label(false, format!("t{}  {}", i + 1, name))
                        .clicked()
                    {
                        self.desktop.jump = Some(format!("table-{i}"));
                        self.desktop.reveal(Designer);
                    }
                    ui.indent(("outline", i), |ui| {
                        if !table.condition.is_empty() {
                            ui.weak(&table.condition);
                        }
                        for key in self.selected_columns.iter().filter(|k| k.0 == name) {
                            let (func, alias) =
                                self.projections.get(key).cloned().unwrap_or_default();
                            let mut label = if func.is_empty() {
                                key.1.clone()
                            } else {
                                format!("{func}({})", key.1)
                            };
                            if !alias.is_empty() {
                                label.push_str(&format!(" AS {alias}"));
                            }
                            if ui.selectable_label(false, label).clicked() {
                                self.desktop.jump = Some(format!("table-{i}"));
                                self.desktop.reveal(Designer);
                            }
                        }
                    });
                }
                ui.separator();
                for (title, value) in [
                    ("WHERE", &self.where_clause),
                    ("GROUP BY", &self.group_by),
                    ("HAVING", &self.having),
                    ("ORDER BY", &self.order_by),
                    ("Row limit", &self.limit),
                ] {
                    if ui.selectable_label(false, title).clicked() {
                        self.desktop.jump = Some(title.into());
                        self.desktop.reveal(Designer);
                    }
                    if !value.trim().is_empty() {
                        ui.weak(value);
                    }
                }
            });
    }
    fn source(&mut self, ui: &mut egui::Ui, c: &Catalog) {
        let locked = self.query_pending() || self.query_task.running();
        if self.query_pending() {
            ui.label("Apply or cancel the clause in Designer to edit the source.");
        }
        egui::ScrollArea::vertical()
            .id_salt("generated-sql")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut validation = self.query(c);
                if let Ok(sql) = &validation {
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Copy SQL").clicked() {
                            ui.ctx().copy_text(sql.clone());
                        }
                        if !self.compound.raw
                            && !locked
                            && ui.button("Edit as source").clicked()
                            && let Ok(text) = self.visual_query(c)
                        {
                            self.compound.raw = true;
                            self.compound.text = text;
                        }
                    });
                }
                if self.compound.raw
                    && ui
                        .add_enabled(
                            !locked,
                            egui::TextEdit::multiline(&mut self.compound.text)
                                .code_editor()
                                .desired_width(f32::INFINITY)
                                .desired_rows(4),
                        )
                        .changed()
                {
                    self.import_error.clear();
                    self.close_result();
                    validation = self.query(c);
                }
                match &validation {
                    Ok(sql) if !self.compound.raw || !self.compound.parts.is_empty() => {
                        ui.add(
                            egui::Label::new(egui::RichText::new(sql).monospace())
                                .selectable(true)
                                .wrap(),
                        );
                    }
                    Err(e) => {
                        ui.label(e.to_string());
                    }
                    _ => {}
                }
                ui.add_enabled_ui(!locked, |ui| {
                    if let Some(text) = self.sql_file.controls(ui, "sql", true, || {
                        validation.map_err(|e| anyhow::anyhow!("{e}"))
                    }) {
                        self.compound = Compound {
                            raw: true,
                            text,
                            ..Default::default()
                        };
                        self.import_error.clear();
                    }
                });
            });
    }
    fn output(
        &self,
        ui: &mut egui::Ui,
        p: Pane,
        sorts: &mut std::collections::HashMap<String, (usize, bool)>,
    ) {
        let mut content = |ui: &mut egui::Ui| {
            if self.query_task.running() {
                ui.label("Running query…");
            } else if let Some(e) = &self.query_task.error {
                if p == Messages {
                    theme::error_banner(ui, e);
                } else {
                    ui.weak("Query failed. See Messages.");
                }
            } else if let Some(data) = &self.result {
                ui.horizontal(|ui| {
                    let count = data.rows.len();
                    let unit = if count == 1 { "row" } else { "rows" };
                    ui.label(format!("{count} {unit} · {} ms", data.elapsed_ms));
                    if p == Results && ui.button("Copy CSV").clicked() {
                        let cols = data
                            .columns
                            .iter()
                            .map(|c| c.name.clone())
                            .collect::<Vec<_>>();
                        ui.ctx().copy_text(rows_to_csv(&cols, &data.rows));
                    }
                });
                if p == Results {
                    let cols = data
                        .columns
                        .iter()
                        .map(|c| c.name.clone())
                        .collect::<Vec<_>>();
                    render_voad_grid(ui, "builder_result", &cols, &data.rows, sorts, None);
                } else {
                    ui.label(&data.message);
                    for msg in &data.warnings {
                        ui.label(msg);
                    }
                }
            } else {
                ui.weak("Run the design to preview its rows.");
            }
            if p == Messages && !self.submitted.is_empty() {
                ui.code(&self.submitted);
            }
        };
        if p == Messages {
            egui::ScrollArea::both()
                .id_salt("query-output")
                .show(ui, content);
        } else {
            content(ui);
        }
    }
    pub(super) fn panels(
        &mut self,
        ui: &mut egui::Ui,
        c: &Catalog,
        filter: &str,
        sorts: &mut std::collections::HashMap<String, (usize, bool)>,
    ) -> Option<String> {
        let area = ui.available_rect_before_wrap();
        if !area.is_positive() {
            return None;
        }
        ui.allocate_space(area.size());
        let (groups, splits) = self.desktop.regions(area);
        for s in splits {
            self.desktop.divider(ui, &s);
        }
        let mut send = None;
        for g in groups {
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(("query-group", g.site))
                    .max_rect(g.rect)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            child.set_clip_rect(g.rect.intersect(ui.clip_rect()));
            let pane = self.desktop.header(&mut child, &g);
            child.separator();
            let rect = child.available_rect_before_wrap();
            if !rect.is_positive() {
                continue;
            }
            let mut body = child.new_child(
                egui::UiBuilder::new()
                    .id_salt(pane)
                    .max_rect(rect)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            body.set_clip_rect(rect.intersect(child.clip_rect()));
            match pane {
                Designer if self.compound.raw => {
                    body.add_enabled_ui(!self.query_task.running(), |ui| {
                        if self.blocks.show(ui, &mut self.compound.text, c) {
                            self.close_result();
                        }
                    });
                }
                Designer => send = render_builder(&mut body, self, c, filter),
                Browser => self.browser(&mut body),
                Sql => self.source(&mut body, c),
                Messages | Results => self.output(&mut body, pane, sorts),
            }
        }
        self.desktop.drop_targets(ui, area);
        send
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native_ui::tests::{make_app, oracle_request};
    fn area(width: f32, height: f32) -> Rect {
        Rect::from_min_size(pos2(22., 72.), vec2(width, height))
    }
    #[test]
    fn mouse_resize_and_drag_query_browser_to_the_other_side() {
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx, false);
        let mut design = Design::default();
        let mut bounds = Rect::NOTHING;
        let mut frame = |d: &mut Design, events: Vec<egui::Event>| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1040., 690.))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    bounds = ui.available_rect_before_wrap();
                    d.panels(ui, &Catalog::default(), "", &mut Default::default());
                },
            );
            out.textures_delta.clear();
            bounds
        };
        let area = frame(&mut design, vec![]);
        let (groups, splits) = design.desktop.regions(area);
        let mut drag = |d: &mut Design, start: Pos2, end: Pos2| {
            let button = |pos, pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(d, vec![egui::Event::PointerMoved(start)]);
            frame(d, vec![button(start, true)]);
            frame(d, vec![egui::Event::PointerMoved(start.lerp(end, 0.5))]);
            frame(d, vec![egui::Event::PointerMoved(end)]);
            frame(d, vec![button(end, false)]);
            frame(d, vec![]);
        };
        let split = splits
            .iter()
            .find(|s| s.edge == Left)
            .unwrap()
            .rect
            .center();
        drag(&mut design, split, split + vec2(72., 0.));
        assert!(design.desktop.layout.size[Left as usize] > 0.34);
        let browser = groups.iter().find(|g| g.active == Browser).unwrap().rect;
        drag(
            &mut design,
            browser.min + vec2(49., 10.),
            area.right_center() - vec2(45., 0.),
        );
        assert_eq!(design.desktop.layout.sites[Browser as usize], Right);
    }

    #[test]
    fn layout_matrix_keeps_visible_panels_accessible_and_inside_the_window() {
        let sites = [Left, Right, Top, Bottom, Hidden];
        let mut desktop = Desktop::default();
        for n in 0..625 {
            desktop.layout.sites = std::array::from_fn(|i| sites[n / 5usize.pow(i as u32) % 5]);
            for rect in [
                area(320., 120.),
                area(680., 320.),
                area(706., 414.),
                area(1320., 760.),
            ] {
                let (groups, splits) = desktop.regions(rect);
                let mut panes = vec![];
                for (i, g) in groups.iter().enumerate() {
                    assert!(g.rect.is_positive() && rect.contains_rect(g.rect));
                    assert!(g.tabs.contains(&g.active));
                    assert!(!groups[..i].iter().any(|x| x.rect.intersects(g.rect)));
                    panes.extend_from_slice(&g.tabs);
                }
                assert!(panes.contains(&Designer));
                for p in TOOLS {
                    assert_eq!(
                        panes.contains(&p),
                        desktop.layout.sites[p as usize] != Hidden
                    );
                }
                for s in splits {
                    assert!(rect.contains_rect(s.rect));
                    for delta in [-5000., 5000.] {
                        let value = s.resize(Vec2::splat(delta));
                        assert!((0.05..=0.95).contains(&value));
                    }
                }
            }
        }
    }
    #[test]
    fn a_hidden_result_reopens_and_compact_mode_preserves_splits() {
        let mut d = Desktop::default();
        assert_eq!(d.layout.selected(Bottom), Some(Sql));
        d.move_to(Results, Right);
        d.move_to(Messages, Top);
        let original = d.layout.clone();
        assert_eq!(d.regions(area(1200., 740.)).0.len(), 5);
        assert_eq!(d.regions(area(360., 220.)).0.len(), 1);
        assert_eq!(original, d.layout);
        d.move_to(Results, Hidden);
        d.reveal(Results);
        assert_eq!(d.layout.selected(Bottom), Some(Results));
        d.toggle(Results);
        assert_eq!(d.regions(area(1200., 740.)).0.len(), 1);
        d.toggle(Results);
        assert!(d.full.is_none());
        d.reset();
        assert_eq!(d.layout, Layout::default());
    }
    #[tokio::test]
    async fn saved_desktops_validate_rename_conflicts_and_exclude_sql() -> Result<()> {
        let (app, _) = make_app();
        let store = &app.store;
        let mut d = Desktop::default();
        d.move_to(Browser, Right);
        d.layout.size[1] = 0.41;
        let expected = d.layout.clone();
        assert!(Library::change(store, " ", Some(&d.layout), false).is_err());
        let lib = Library::change(store, "Review", Some(&d.layout), false)?;
        assert!(!serde_json::to_string(&lib)?.contains("submitted"));
        d.reset();
        assert!(Library::change(store, "Review", Some(&d.layout), false).is_err());
        d.restore(&store.load_tool_setting(KEY), "Review")?;
        assert_eq!(d.layout, expected);
        d.layout.size[1] = f32::NAN;
        assert!(Library::change(store, "Bad", Some(&d.layout), false).is_err());
        d.reset();
        Library::change(store, "Review", Some(&d.layout), true)?;
        let mut restored = Desktop::default();
        restored.restore(&store.load_tool_setting(KEY), "Review")?;
        assert_eq!(restored.layout, Layout::default());
        let empty = Library::change(store, "Review", None, false)?;
        assert!(empty.names.is_empty() && empty.current.is_empty());
        assert!(restored.restore(&empty, "Review").is_err());
        Ok(())
    }
    fn frame(app: &mut VoadApp, ctx: &egui::Context, size: Vec2) {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                ..Default::default()
            },
            |ui| {
                app.render_schema_design(ctx, ui, false);
            },
        );
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty() && output.shapes.iter().all(|s| s.clip_rect.is_finite()));
    }
    async fn exercise(
        app: &mut VoadApp,
        ctx: &egui::Context,
        source: &str,
        bad: &str,
    ) -> Result<()> {
        let sid = app.active_session_id.clone().unwrap();
        let live = app.sessions.get(&sid).await?;
        let owner = live.info.read().await.user.clone();
        let editor = app.workspace.editor_tabs[0].sql.clone();
        let design = &mut app.workspace.schema_design;
        design.owner = owner.clone();
        design.catalog = Some(Catalog {
            owner,
            ..Default::default()
        });
        design.compound.raw = true;
        for (sql, pane) in [(source, Results), (bad, Messages), (source, Results)] {
            let d = &mut app.workspace.schema_design;
            d.desktop.move_to(pane, Hidden);
            d.compound.text = sql.into();
            d.run = true;
            frame(app, ctx, vec2(1280., 820.));
            for _ in 0..400 {
                if !app.workspace.schema_design.query_task.running() {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                frame(app, ctx, vec2(1280., 820.));
            }
            let d = &app.workspace.schema_design;
            assert!(!d.query_task.running());
            assert_eq!(d.desktop.selected, pane, "{:?}", d.query_task.error);
            assert!(d.submitted.starts_with(sql));
            if pane == Messages {
                assert!(d.query_task.error.is_some() && d.result.is_none());
            } else {
                assert!(d.query_task.error.is_none());
                assert_eq!(d.result.as_ref().unwrap().rows[0][0], 42);
            }
            for dark in [false, true] {
                theme::apply_theme(ctx, dark);
                for size in [vec2(680., 480.), vec2(1440., 900.)] {
                    frame(app, ctx, size);
                }
            }
            assert_eq!(app.workspace.editor_tabs[0].sql, editor);
        }
        app.workspace.schema_design.close_result();
        assert!(app.workspace.schema_design.result.is_none());
        Ok(())
    }
    #[tokio::test]
    async fn sandbox_docking_routes_success_failure_and_retry() -> Result<()> {
        let (mut app, ctx) = make_app();
        let mut req = app.login_req.clone();
        req.method = crate::models::ConnectMethod::Sandbox;
        let info = app.sessions.connect(req).await?;
        app.active_session_id = Some(info.session_id.clone());
        app.active_sessions.push(info);
        exercise(
            &mut app,
            &ctx,
            "SELECT 42 AS answer FROM EMPLOYEES",
            "SELECT MISSING_COLUMN FROM EMPLOYEES",
        )
        .await
    }
    #[tokio::test]
    #[ignore = "Disposable XEPDB1 only"]
    async fn oracle_docking51() -> Result<()> {
        let (mut app, ctx) = make_app();
        let req = oracle_request()?;
        ensure!(
            req.user == "VOAD_QA"
                && req.service_name.eq_ignore_ascii_case("XEPDB1")
                && req.host == "127.0.0.1"
                && req.port == 11548,
            "Fixture only"
        );
        let info = app.sessions.connect(req).await?;
        app.active_session_id = Some(info.session_id.clone());
        app.active_sessions.push(info);
        exercise(
            &mut app,
            &ctx,
            "WITH t AS (SELECT 42 n FROM dual) SELECT n FROM t",
            "SELECT VOAD_INVALID_COLUMN FROM dual",
        )
        .await
    }
}
