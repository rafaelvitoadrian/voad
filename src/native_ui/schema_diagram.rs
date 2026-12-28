//! Local workspace metadata only. A category never changes Oracle objects.
use super::*;
#[path = "diagram_unicode.rs"]
mod unicode;
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Style {
    pub(super) caption: String,
    pub(super) hide_types: bool,
    pub(super) highlight: bool,
    #[serde(default)]
    pub(super) square: bool,
    #[serde(default)]
    pub(super) mono: bool,
    #[serde(default = "default_title")]
    pub(super) title_size: u8,
    #[serde(default)]
    pub(super) accent: Accent,
}
fn default_title() -> u8 {
    13
}
impl Default for Style {
    fn default() -> Self {
        Self {
            title_size: default_title(),
            caption: String::new(),
            hide_types: false,
            highlight: false,
            square: false,
            mono: false,
            accent: Accent::None,
        }
    }
}
#[derive(Default, Clone, Copy, PartialEq, Serialize, Deserialize, Debug)]
pub(super) enum Accent {
    #[default]
    None,
    Blue,
    Green,
    Amber,
    Red,
}
impl Accent {
    pub(super) fn stroke(self, t: theme::ThemeTokens) -> egui::Stroke {
        let color = match self {
            Self::None => return egui::Stroke::new(1., t.border_hairline),
            Self::Blue => t.info,
            Self::Green => t.success,
            Self::Amber => t.warning,
            Self::Red => t.destructive,
        };
        egui::Stroke::new(2., color)
    }
}
fn a4() -> [f32; 2] {
    [210., 297.]
}
fn margins() -> [f32; 4] {
    [11., 11., 7., 7.]
}

use anyhow::Context;
use serde::{Deserialize, Serialize};
#[derive(Clone, Default, Serialize, Deserialize)]
struct Category {
    description: String,
    tables: BTreeSet<String>,
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Model {
    title: String,
    pub(super) note: String,
    #[serde(default)]
    pub(super) note_at: Option<[f32; 2]>,
    #[serde(default)]
    pub(super) styles: BTreeMap<String, Style>,
    #[serde(default = "margins")]
    margins: [f32; 4],
    groups: BTreeMap<String, Category>,
    selected: String,
    layout: BTreeMap<String, [f32; 2]>,
    #[serde(default = "a4")]
    paper: [f32; 2],
    landscape: bool,
    fit: bool,
}
impl Default for Model {
    fn default() -> Self {
        Self {
            title: String::new(),
            note: String::new(),
            note_at: None,
            styles: Default::default(),
            margins: margins(),
            groups: Default::default(),
            selected: String::new(),
            layout: Default::default(),
            paper: a4(),
            landscape: false,
            fit: false,
        }
    }
}
struct Draft {
    original: Option<String>,
    name: String,
    group: Category,
    remove: bool,
}
#[derive(Default)]
pub(super) struct Workspace {
    pub model: Model,
    draft: Option<Draft>,
    style: Option<(String, Style)>,
    title: Option<(String, String)>,
    error: String,
    pdf: super::super::tool_files::Output,
    preview: Option<(Document, usize)>,
    print: Task<String>,
    message: String,
}
impl Model {
    pub(super) fn caption<'a>(&'a self, name: &'a str) -> &'a str {
        self.styles
            .get(name)
            .map(|s| s.caption.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or(name)
    }
    pub(super) fn show_type(&self, name: &str) -> bool {
        self.styles.get(name).is_none_or(|s| !s.hide_types)
    }
    fn paper_points(&self) -> [f32; 2] {
        let mut size = self.paper.map(|mm| (mm * 72. / 25.4).round());
        if self.landscape {
            size.swap(0, 1);
        }
        size
    }
    fn validate(&self) -> Result<()> {
        ensure!(
            self.paper.iter().all(|n| (70.0..=1200.).contains(n)),
            "Paper dimensions must be 70–1200 mm."
        );
        let [w, h] = self.paper_points();
        let [l, r, t, b] = self.margins.map(|v| v * 72. / 25.4);
        ensure!(
            w - l - r >= 100. && h - t - b >= 148.,
            "Reduce margins or choose larger paper."
        );
        ensure!(
            self.styles
                .values()
                .all(|s| (10..=18).contains(&s.title_size)),
            "Invalid title size."
        );
        ensure!(
            self.margins.iter().all(|v| (0.0..=65.).contains(v)),
            "Margins must be between 0 and 65 mm."
        );
        ensure!(
            self.note_at
                .is_none_or(|p| p.iter().all(|v| (0.0..=50000.).contains(v))),
            "Invalid note position."
        );
        Ok(())
    }

    fn apply(&mut self, d: &Draft, c: &Catalog) -> Result<()> {
        let name = d.name.trim();
        if let Some(old) = &d.original {
            ensure!(self.groups.contains_key(old), "Category no longer exists");
        }
        if !d.remove {
            ensure!(
                !name.is_empty() && name.chars().count() <= 80,
                "Use a name of 1–80 characters."
            );
            ensure!(
                !self
                    .groups
                    .keys()
                    .any(|k| Some(k) != d.original.as_ref() && k.eq_ignore_ascii_case(name)),
                "This name is already in use."
            );
            ensure!(
                !d.group.tables.is_empty()
                    && d.group.tables.iter().all(|t| c.tables.contains_key(t)),
                "Select existing tables."
            );
        }
        if let Some(old) = &d.original {
            self.groups.remove(old);
        }
        if d.remove {
            self.selected.clear();
        } else {
            self.groups.insert(name.into(), d.group.clone());
            self.selected = name.into();
        }
        Ok(())
    }
    pub(super) fn snapshot(&self, layout: &BTreeMap<String, Vec2>) -> Self {
        Self {
            layout: layout
                .iter()
                .map(|(k, v)| (k.clone(), [v.x, v.y]))
                .collect(),
            ..self.clone()
        }
    }
    pub(super) fn scope(&self, c: &Catalog, neighbors: bool) -> Option<Catalog> {
        let g = self.groups.get(&self.selected)?;
        let mut names = g.tables.clone();
        if neighbors {
            for r in &c.relations {
                if g.tables.contains(&r.from) || g.tables.contains(&r.to) {
                    names.insert(r.from.clone());
                    names.insert(r.to.clone());
                }
            }
        }
        let mut view = c.clone();
        view.tables.retain(|k, _| names.contains(k));
        view.relations
            .retain(|r| names.contains(&r.from) && names.contains(&r.to));
        Some(view)
    }
}
impl Workspace {
    pub(super) fn restore(
        &mut self,
        m: Model,
        c: &Catalog,
        positions: &mut BTreeMap<String, Vec2>,
    ) -> Result<()> {
        ensure!(
            !m.layout.is_empty()
                || !m.groups.is_empty()
                || !m.title.is_empty()
                || !m.note.is_empty(),
            "No saved model."
        );
        ensure!(
            m.selected.is_empty() || m.groups.contains_key(&m.selected),
            "Unknown category."
        );
        ensure!(
            m.groups
                .values()
                .flat_map(|g| &g.tables)
                .all(|k| c.tables.contains_key(k)),
            "A table in the saved categories is missing."
        );
        let mut layout = BTreeMap::new();
        for (k, &[x, y]) in &m.layout {
            ensure!(
                x.is_finite() && y.is_finite() && x >= 0. && y >= 0.,
                "Invalid layout"
            );
            if c.tables.contains_key(k) {
                layout.insert(k.clone(), vec2(x, y));
            }
        }
        m.validate()?;
        self.style = None;
        self.model = m;
        *positions = layout;
        self.draft = None;
        self.title = None;
        self.preview = None;
        self.error.clear();
        Ok(())
    }
    pub(super) fn controls(&mut self, ui: &mut egui::Ui, c: &Catalog) {
        let m = &mut self.model;
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(self.draft.is_none(), |ui| {
                egui::ComboBox::from_id_salt("erd-cat")
                    .selected_text(if m.selected.is_empty() {
                        "All tables"
                    } else {
                        &m.selected
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut m.selected, String::new(), "All tables");
                        for k in m.groups.keys() {
                            ui.selectable_value(&mut m.selected, k.clone(), k);
                        }
                    });
                if ui.button("Add category").clicked() {
                    self.draft = Some(Draft {
                        original: None,
                        name: String::new(),
                        group: Category::default(),
                        remove: false,
                    });
                }
                if let Some(group) = m.groups.get(&m.selected) {
                    let edit = ui.button("Edit").clicked();
                    let remove = ui.button("Delete…").clicked();
                    if edit || remove {
                        self.draft = Some(Draft {
                            original: Some(m.selected.clone()),
                            name: m.selected.clone(),
                            group: group.clone(),
                            remove,
                        });
                    }
                }
            });
            if ui
                .add_enabled(self.title.is_none(), egui::Button::new("Title and note…"))
                .clicked()
            {
                self.title = Some((m.title.clone(), m.note.clone()));
            }
        });
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("erd-object")
                .selected_text("Format object…")
                .show_ui(ui, |ui| {
                    for k in c.tables.keys() {
                        if ui.selectable_label(false, k).clicked() {
                            self.style =
                                Some((k.clone(), m.styles.get(k).cloned().unwrap_or_default()));
                        }
                    }
                });
            if !m.note.is_empty() {
                let mut placed = m.note_at.is_some();
                if ui.checkbox(&mut placed, "Place note on canvas").changed() {
                    m.note_at = placed.then_some([8., 0.]);
                }
                if let Some(p) = &mut m.note_at {
                    for (v, label) in p.iter_mut().zip(["X ", "Y "]) {
                        ui.add(egui::DragValue::new(v).prefix(label).range(0.0..=50000.0));
                    }
                }
            }
        });
        if let Some((name, style)) = &mut self.style {
            let mut done = false;
            ui.horizontal_wrapped(|ui| {
                ui.strong(name.as_str());
                ui.add(theme::text_field(&mut style.caption).hint_text("Display name"));
                ui.checkbox(&mut style.hide_types, "Hide types");
                ui.checkbox(&mut style.highlight, "Highlight header");
                ui.checkbox(&mut style.square, "Square corners");
                ui.checkbox(&mut style.mono, "Monospace title");
                ui.add(
                    egui::DragValue::new(&mut style.title_size)
                        .range(10..=18)
                        .prefix("Title ")
                        .suffix(" pt"),
                );
                ui.label("Border");
                egui::ComboBox::from_id_salt("diagram-accent")
                    .selected_text(format!("{:?}", style.accent))
                    .show_ui(ui, |ui| {
                        for accent in [
                            Accent::None,
                            Accent::Blue,
                            Accent::Green,
                            Accent::Amber,
                            Accent::Red,
                        ] {
                            ui.selectable_value(&mut style.accent, accent, format!("{accent:?}"));
                        }
                    });
                if ui.button("Apply format").clicked() {
                    m.styles.insert(name.clone(), style.clone());
                    done = true;
                }
                if ui.button("Reset format").clicked() {
                    m.styles.remove(name);
                    done = true;
                }
                done |= ui.button("Cancel").clicked();
            });
            if done {
                self.style = None;
            }
        }
        if let Some(d) = &mut self.draft {
            if d.remove {
                ui.label(format!(
                    "Remove category “{}” from this model? Tables stay in Oracle.",
                    d.name
                ));
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.add(theme::text_field(&mut d.name).hint_text("Name"));
                    ui.add(theme::text_field(&mut d.group.description).hint_text("Description"));
                    if ui.button("All").clicked() {
                        d.group.tables = c.tables.keys().cloned().collect();
                    }
                    if ui.button("None").clicked() {
                        d.group.tables.clear();
                    }
                });
                egui::ScrollArea::vertical()
                    .id_salt("category-tables")
                    .max_height(106.)
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for k in c.tables.keys() {
                                let mut on = d.group.tables.contains(k);
                                if ui.checkbox(&mut on, k).changed() {
                                    if on {
                                        d.group.tables.insert(k.clone());
                                    } else {
                                        d.group.tables.remove(k);
                                    }
                                }
                            }
                        });
                    });
            }
            let mut done = false;
            ui.horizontal(|ui| {
                if ui
                    .button(if d.remove {
                        "Delete category"
                    } else {
                        "Apply category"
                    })
                    .clicked()
                {
                    match m.apply(d, c) {
                        Ok(()) => done = true,
                        Err(e) => self.error = e.to_string(),
                    }
                }
                done |= ui.button("Cancel").clicked();
            });
            if done {
                self.error.clear();
                self.draft = None;
            }
            if !self.error.is_empty() {
                theme::error_banner(ui, &self.error);
            }
        }
        if let Some((title, note)) = &mut self.title {
            let mut done = false;
            ui.horizontal_wrapped(|ui| {
                ui.add(theme::text_field(title).hint_text("Diagram title"));
                ui.add(theme::text_field(note).hint_text("Note"));
                if ui.button("Apply title and note").clicked() {
                    m.title = title.trim().into();
                    m.note = note.trim().into();
                    if m.note.is_empty() {
                        m.note_at = None;
                    }
                    done = true;
                }
                done |= ui.button("Cancel edit").clicked();
            });
            if done {
                self.title = None;
            }
        }
        if !m.title.is_empty() {
            ui.strong(&m.title);
        }
        if !m.note.is_empty() && m.note_at.is_none() {
            ui.label(&m.note);
        }
        if let Some(g) = m.groups.get(&m.selected)
            && !g.description.is_empty()
        {
            ui.weak(&g.description);
        }
    }
}

#[derive(Default, Serialize, Clone)]
struct Page {
    headers: Vec<([f32; 4], [u8; 3])>,
    accents: BTreeMap<usize, [u8; 3]>,
    lines: Vec<[f32; 4]>,
    text: Vec<(f32, f32, f32, String)>,
}
#[derive(Serialize, Clone)]
struct Document {
    w: f32,
    h: f32,
    pages: Vec<Page>,
}
impl Page {
    fn line(&mut self, a: Pos2, b: Pos2) {
        self.lines.push([a.x, a.y, b.x, b.y]);
    }
    fn label(&mut self, p: Pos2, size: f32, text: &str, width: f32) {
        let mut advance = 0.;
        let n = text
            .chars()
            .take_while(|c| {
                advance += size * if c.is_ascii() { 0.61 } else { 1.0 };
                advance <= width
            })
            .count();
        let mut line = text
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .take(n)
            .collect::<String>();
        if text.chars().count() > n && n > 3 {
            for _ in 0..3 {
                line.pop();
            }
            line.push_str("...");
        }
        self.text.push((p.x, p.y, size, line));
    }
}
impl Document {
    fn new(c: &Catalog, layout: &BTreeMap<String, Vec2>, m: &Model) -> Result<Self> {
        ensure!(!c.tables.is_empty(), "Choose tables to print.");
        let [w, h] = m.paper_points();
        m.validate()?;
        let [left, right, top, bottom] = m.margins.map(|v| v * 72. / 25.4);
        let area = vec2(w - left - right, h - top - bottom - 68.);
        let mut size = Vec2::ZERO;
        let mut cards = BTreeMap::new();
        for (name, cols) in &c.tables {
            let p = layout
                .get(name)
                .context("Wait for the diagram layout before printing.")?;
            let rect = Rect::from_min_size(p.to_pos2(), vec2(224., 30. + 24. * cols.len() as f32));
            size = size.max(rect.max.to_vec2() + vec2(28., 18.));
            cards.insert(name, rect);
        }
        if let Some([x, y]) = m.note_at {
            size = size.max(vec2(x + 300., y + 26.));
        }
        let scale = if m.fit {
            (area.x / size.x).min(area.y / size.y).min(1.)
        } else {
            0.72
        };
        ensure!(scale > 0. && size.is_finite(), "Invalid diagram size");
        let grid = size * scale / area;
        let nx = (grid.x - 0.00001).ceil().max(1.) as usize;
        let ny = (grid.y - 0.00001).ceil().max(1.) as usize;
        ensure!(
            nx.saturating_mul(ny) <= 100,
            "More than 100 pages. Select a category or fit to one page."
        );
        let mut pages = vec![];
        let table = |name: &str| c.tables.get(name);
        for n in 0..nx * ny {
            let mut page = Page::default();
            let title = if m.title.is_empty() {
                &c.owner
            } else {
                &m.title
            };
            page.label(pos2(left, top), 14., title, area.x - 96.);
            page.label(
                pos2(w - right - 90., top),
                10.,
                &format!("{} / {}", n + 1, nx * ny),
                90.,
            );
            if m.note_at.is_none() {
                page.label(pos2(left, top + 20.), 10., &m.note, area.x);
            }
            page.label(
                pos2(left, h - bottom - 10.),
                9.,
                &format!(
                    "{}   {}   row {} column {}",
                    c.owner,
                    m.selected,
                    n / nx + 1,
                    n % nx + 1
                ),
                area.x,
            );
            let origin = pos2(left, top + 42.);
            let bounds = Rect::from_min_size(origin, area);
            let offset = origin - vec2((n % nx) as f32, (n / nx) as f32) * area;
            let at = |p: Pos2| offset + p.to_vec2() * scale;
            // All segments are orthogonal, so clipping both ends is exact.
            let line = |page: &mut Page, a: Pos2, b: Pos2| {
                let (a, b) = (at(a), at(b));
                if bounds.intersects(Rect::from_two_pos(a, b)) {
                    page.line(bounds.clamp(a), bounds.clamp(b));
                }
            };
            for r in &c.relations {
                let (Some(a), Some(b)) = (cards.get(&r.from), cards.get(&r.to)) else {
                    continue;
                };
                for (left, right) in &r.columns {
                    let row =
                        |name: &str, col: &str| table(name)?.iter().position(|v| v.name == col);
                    let (Some(i), Some(j)) = (row(&r.from, left), row(&r.to, right)) else {
                        continue;
                    };
                    let (source, dest, elbow) = if b.left() > a.right() {
                        (a.right(), b.left(), (a.right() + b.left()) * 0.5)
                    } else if b.right() < a.left() {
                        (a.left(), b.right(), (a.left() + b.right()) * 0.5)
                    } else {
                        (a.right(), b.right(), a.right().max(b.right()) + 16.)
                    };
                    let p = pos2(source, a.top() + 42. + 24. * i as f32);
                    let q = pos2(dest, b.top() + 42. + 24. * j as f32);
                    let path = [p, pos2(elbow, p.y), pos2(elbow, q.y), q];
                    for s in path.windows(2) {
                        line(&mut page, s[0], s[1]);
                    }
                }
            }
            for (name, r) in &cards {
                let top = r.left_top();
                let bottom = r.right_bottom();
                let ink = theme::ThemeTokens::new(false);
                let style = m.styles.get(*name).cloned().unwrap_or_default();
                let header = Rect::from_min_max(at(top), at(r.right_top() + vec2(0., 30.)))
                    .intersect(bounds);
                if header.is_positive() {
                    let color = if style.highlight {
                        ink.selection
                    } else {
                        ink.bg_chrome
                    };
                    page.headers.push((
                        [header.left(), header.top(), header.width(), header.height()],
                        [color.r(), color.g(), color.b()],
                    ));
                }
                let start = page.lines.len();
                let path = [top, r.right_top(), bottom, r.left_bottom(), top];
                for s in path.windows(2) {
                    line(&mut page, s[0], s[1]);
                }
                line(
                    &mut page,
                    top + vec2(0., 30.),
                    r.right_top() + vec2(0., 30.),
                );
                if style.accent != Accent::None {
                    let c = style.accent.stroke(ink).color;
                    for i in start..page.lines.len() {
                        page.accents.insert(i, [c.r(), c.g(), c.b()]);
                    }
                }
                let mut label = |y: f32, text: &str| {
                    let p = at(top + vec2(6., y));
                    if bounds.contains(p) {
                        page.label(
                            p,
                            if y == 8. {
                                m.styles.get(*name).map_or(12., |s| f32::from(s.title_size)) * scale
                            } else {
                                12. * scale
                            },
                            text,
                            (212. * scale).min(bounds.right() - p.x),
                        );
                    }
                };
                label(8., m.caption(name));
                for (i, col) in c.tables[*name].iter().enumerate() {
                    label(
                        36. + i as f32 * 24.,
                        &format!(
                            "{}{}  {}",
                            if col.primary { "PK " } else { "" },
                            col.name,
                            if m.show_type(name) {
                                &col.data_type
                            } else {
                                ""
                            }
                        ),
                    );
                }
            }
            if let Some([x, y]) = m.note_at {
                let p = at(pos2(x, y));
                if bounds.contains(p) {
                    page.label(
                        p,
                        12. * scale,
                        &m.note,
                        (300. * scale).min(bounds.right() - p.x),
                    );
                }
            }
            pages.push(page);
        }
        Ok(Self { w, h, pages })
    }
    fn pdf(&self) -> Result<String> {
        let mut objects = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            String::new(),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>".into(),
        ];
        let fonts = unicode::Fonts::new(&self.pages, &mut objects)?;
        let mut kids = String::new();
        for p in &self.pages {
            let mut stream = String::from("0.6 w\n");
            for &([x, y, w, h], rgb) in &p.headers {
                let [r, g, b] = rgb.map(|x| x as f32 / 255.);
                writeln!(
                    stream,
                    "q {r:.3} {g:.3} {b:.3} rg {x:.3} {:.3} {w:.3} {h:.3} re f Q",
                    self.h - y - h
                )?;
            }
            for (i, &[a, b, x, y]) in p.lines.iter().enumerate() {
                if let Some(rgb) = p.accents.get(&i) {
                    let [r, g, b] = rgb.map(|x| x as f32 / 255.);
                    writeln!(stream, "q {r:.3} {g:.3} {b:.3} RG 1.2 w")?;
                }
                writeln!(
                    stream,
                    "{a:.3} {:.3} m {x:.3} {:.3} l S",
                    self.h - b,
                    self.h - y
                )?;
                if p.accents.contains_key(&i) {
                    stream.push_str("Q\n");
                }
            }
            for (x, y, size, label) in &p.text {
                let text = fonts.text(label, *size)?;
                writeln!(stream, "BT {x:.3} {:.3} Td {text} ET", self.h - y - size)?;
            }
            write!(kids, "{} 0 R ", objects.len() + 1)?;
            objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << /F1 3 0 R{} >> >> /Contents {} 0 R >>",self.w,self.h,fonts.resources,objects.len()+2));
            objects.push(format!(
                "<< /Length {} >>\nstream\n{stream}endstream",
                stream.len()
            ));
        }
        objects[1] = format!(
            "<< /Type /Pages /Kids [{kids}] /Count {} >>",
            self.pages.len()
        );
        let mut out = "%PDF-1.4\n".to_string();
        let mut xref = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
        for (i, o) in objects.iter().enumerate() {
            writeln!(xref, "{:010} 00000 n ", out.len())?;
            writeln!(out, "{} 0 obj\n{o}\nendobj", i + 1)?;
        }
        let start = out.len();
        writeln!(
            out,
            "{xref}trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF",
            objects.len() + 1
        )?;
        Ok(out)
    }
    fn print(&self) -> Result<String> {
        use std::io::Write;
        use std::process::{Command, Stdio};
        #[cfg(not(windows))]
        let (mut cmd, input) = (Command::new("lp"), self.pdf()?);
        #[cfg(windows)]
        let (mut cmd, input) = {
            use std::os::windows::process::CommandExt;
            let mut cmd = Command::new("powershell.exe");
            cmd.creation_flags(0x08000000).args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                include_str!("diagram_print.ps1"),
            ]);
            (cmd, serde_json::to_string(self)?)
        };
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()?;
        let mut stdin = child.stdin.take().context("Printer unavailable")?;
        let output = std::thread::scope(|s| {
            let w = s.spawn(move || stdin.write_all(input.as_bytes()));
            let result = child.wait_with_output()?;
            ensure!(
                result.status.success(),
                "Printer rejected the job. {}",
                String::from_utf8_lossy(&result.stderr)
            );
            w.join()
                .map_err(|_| anyhow::anyhow!("Printer input failed"))??;
            Ok::<_, anyhow::Error>(result)
        })?;
        ensure!(output.status.success(), "Printing failed");
        Ok(format!(
            "Sent {} page(s) to the default printer.",
            self.pages.len()
        ))
    }
}
impl Workspace {
    pub(super) fn output(
        &mut self,
        ui: &mut egui::Ui,
        c: &Catalog,
        positions: &BTreeMap<String, Vec2>,
    ) {
        ui.horizontal_wrapped(|ui| {
            ui.label("Margins (mm)");
            for (margin, name) in self
                .model
                .margins
                .iter_mut()
                .zip(["Left ", "Right ", "Top ", "Bottom "])
            {
                ui.add(egui::DragValue::new(margin).range(0.0..=65.0).prefix(name));
            }
            if ui.button("Default margins").clicked() {
                self.model.margins = margins();
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Paper");
            for (label, size) in [
                ("A4", a4()),
                ("A3", [297., 420.]),
                ("Letter", [215.9, 279.4]),
                ("Legal", [215.9, 355.6]),
            ] {
                ui.selectable_value(&mut self.model.paper, size, label);
            }
            for (v, label) in self.model.paper.iter_mut().zip(["Width ", "Height "]) {
                ui.add(
                    egui::DragValue::new(v)
                        .range(70.0..=1200.)
                        .prefix(label)
                        .suffix(" mm"),
                );
            }
            ui.checkbox(&mut self.model.landscape, "Landscape");
            ui.checkbox(&mut self.model.fit, "Fit to one page");
            if ui.button("Preview diagram…").clicked() {
                match Document::new(c, positions, &self.model) {
                    Ok(doc) => {
                        self.preview = Some((doc, 0));
                        self.message.clear();
                    }
                    Err(e) => self.message = e.to_string(),
                }
            }
        });
        self.pdf.controls(ui, "pdf", false, || {
            Document::new(c, positions, &self.model)?.pdf()
        });
    }
    pub(super) fn preview(&mut self, ui: &mut egui::Ui, rt: &tokio::runtime::Handle) {
        if let Some(done) = self.print.poll(ui) {
            self.message = done;
        }
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        let Some((doc, i)) = &mut self.preview else {
            return;
        };
        let mut open = true;
        egui::Window::new("Print diagram")
            .open(&mut open)
            .default_size(vec2(610., 520.))
            .show(ui.ctx(), |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(*i > 0, egui::Button::new("Previous"))
                        .clicked()
                    {
                        *i -= 1;
                    }
                    ui.label(format!("{} / {}", *i + 1, doc.pages.len()));
                    if ui
                        .add_enabled(*i + 1 < doc.pages.len(), egui::Button::new("Next"))
                        .clicked()
                    {
                        *i += 1;
                    }
                    if ui
                        .add_enabled(
                            !self.print.running(),
                            egui::Button::new("Print all to default printer"),
                        )
                        .clicked()
                    {
                        let job = doc.clone();
                        self.print.start(rt, ui.ctx(), async move {
                            tokio::task::spawn_blocking(move || job.print())
                                .await
                                .map_err(|e| e.to_string())?
                                .map_err(|e| e.to_string())
                        });
                    }
                });
                egui::ScrollArea::both().show(ui, |ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(vec2(doc.w, doc.h), egui::Sense::hover());
                    let painter = ui.painter_at(rect);
                    let palette = theme::ThemeTokens::new(false);
                    painter.rect_filled(rect, 0., palette.bg_content);
                    let page = &doc.pages[*i];
                    for &([x, y, w, h], [r, g, b]) in &page.headers {
                        painter.rect_filled(
                            Rect::from_min_size(rect.min + vec2(x, y), vec2(w, h)),
                            0.,
                            egui::Color32::from_rgb(r, g, b),
                        );
                    }
                    for (index, &[a, b, x, y]) in page.lines.iter().enumerate() {
                        painter.line_segment(
                            [rect.min + vec2(a, b), rect.min + vec2(x, y)],
                            page.accents.get(&index).map_or(
                                egui::Stroke::new(1., palette.text_muted),
                                |&[r, g, b]| {
                                    egui::Stroke::new(1.2, egui::Color32::from_rgb(r, g, b))
                                },
                            ),
                        );
                    }
                    for (x, y, size, s) in &doc.pages[*i].text {
                        painter.text(
                            rect.min + vec2(*x, *y),
                            egui::Align2::LEFT_TOP,
                            s,
                            egui::FontId::monospace(*size),
                            palette.text_primary,
                        );
                    }
                });
            });
        if !open {
            self.preview = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Catalog {
        let mut c = Catalog {
            owner: "TEST".into(),
            ..Default::default()
        };
        for name in ["A", "B", "C"] {
            c.tables.insert(
                name.into(),
                vec![crate::db::catalog::Column {
                    name: "ID".into(),
                    data_type: "NUMBER".into(),
                    primary: true,
                }],
            );
        }
        c.relations.push(ForeignKey {
            name: "FK".into(),
            from: "B".into(),
            to: "A".into(),
            columns: vec![("ID".into(), "ID".into())],
        });
        c
    }
    #[tokio::test]
    async fn diagram_controls_and_preview_keep_their_model() -> Result<()> {
        let (app, ctx) = crate::native_ui::tests::make_app();
        let c = fixture();
        let mut w = Workspace::default();
        w.model.title = "Sales".into();
        let mut layout = BTreeMap::new();
        for dark in [false, true] {
            theme::apply_theme(&ctx, dark);
            for size in [vec2(680., 480.), vec2(1260., 800.)] {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                        ..Default::default()
                    },
                    |ui| {
                        w.controls(ui, &c);
                        w.preview(ui, &app.rt);
                        draw_diagram(
                            ui,
                            theme::ThemeTokens::of(ui),
                            &c,
                            &mut layout,
                            "",
                            Some(&mut w.model),
                        );
                    },
                );
                out.textures_delta.clear();
                assert_eq!(layout.len(), 3);
                assert!(out.shapes.iter().all(|v| v.clip_rect.is_finite()));
                w.preview = Some((Document::new(&c, &layout, &w.model)?, 0));
            }
        }
        assert_eq!(w.model.title, "Sales");
        Ok(())
    }
    #[test]
    fn drag_note52_then_restore() -> Result<()> {
        let ctx = egui::Context::default();
        let c = fixture();
        for dark in [false, true] {
            theme::apply_theme(&ctx, dark);
            let mut model = Model {
                note: "Local annotation".into(),
                note_at: Some([70., 350.]),
                ..Default::default()
            };
            let mut layout = BTreeMap::new();
            let mut frame = |events| {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(680., 480.))),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        draw_diagram(
                            ui,
                            theme::ThemeTokens::of(ui),
                            &c,
                            &mut layout,
                            "",
                            Some(&mut model),
                        );
                    },
                );
                output.textures_delta.clear();
                output
                    .shapes
                    .into_iter()
                    .find_map(|s| match s.shape {
                        egui::Shape::Text(t) if t.galley.text() == "Local annotation" => {
                            Some(t.visual_bounding_rect().center())
                        }
                        _ => None,
                    })
                    .unwrap()
            };
            let start = frame(vec![]);
            let end = start + vec2(42., 21.);
            let button = |pos, pressed| egui::Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
            };
            frame(vec![egui::Event::PointerMoved(start)]);
            frame(vec![button(start, true)]);
            frame(vec![egui::Event::PointerMoved(start.lerp(end, 0.5))]);
            frame(vec![egui::Event::PointerMoved(end)]);
            frame(vec![button(end, false)]);
            assert!(frame(vec![]).distance(start) > 10.);
            let stored = serde_json::to_string(&model.snapshot(&layout))?;
            let mut workspace = Workspace::default();
            workspace.restore(serde_json::from_str(&stored)?, &c, &mut layout)?;
            assert_eq!(workspace.model.note_at, model.note_at);
        }
        Ok(())
    }
    #[test]
    fn categories_save_restore_rename_and_delete() -> Result<()> {
        let c = fixture();
        let mut m = Model::default();
        let mut d = Draft {
            original: None,
            name: "Orders".into(),
            group: Category::default(),
            remove: false,
        };
        assert!(m.apply(&d, &c).is_err());
        d.group.tables.insert("A".into());
        m.apply(&d, &c)?;
        assert!(m.apply(&d, &c).is_err());
        assert_eq!(m.scope(&c, false).unwrap().tables.len(), 1);
        assert_eq!(m.scope(&c, true).unwrap().relations.len(), 1);
        d.original = Some("Orders".into());
        d.name = "Sales".into();
        m.apply(&d, &c)?;
        let mut w = Workspace::default();
        let mut out = BTreeMap::new();
        let saved = m.snapshot(&BTreeMap::from([("A".into(), vec2(11., 12.))]));
        w.restore(
            serde_json::from_str(&serde_json::to_string(&saved)?)?,
            &c,
            &mut out,
        )?;
        assert_eq!(out["A"], vec2(11., 12.));
        assert!(w.restore(saved, &Catalog::default(), &mut out).is_err());
        assert_eq!(w.model.selected, "Sales");
        d.original = Some("Sales".into());
        d.remove = true;
        w.model.apply(&d, &c)?;
        assert!(w.model.groups.is_empty());
        assert_eq!(c.tables.len(), 3);
        Ok(())
    }
    #[test]
    fn diagram_pdf_is_paginated_and_escapes_text() -> Result<()> {
        let c = fixture();
        let layout = BTreeMap::from([
            ("A".into(), vec2(16., 16.)),
            ("B".into(), vec2(304., 16.)),
            ("C".into(), vec2(810., 16.)),
        ]);
        let mut m = Model {
            title: "Sales (test)".into(),
            ..Default::default()
        };
        assert!(Document::new(&c, &BTreeMap::new(), &m).is_err());
        let doc = Document::new(&c, &layout, &m)?;
        assert_eq!(doc.pages.len(), 2);
        assert!(doc.pages[0].lines.len() > 10);
        // B is to the right of A. The first connector must leave B on its left.
        let [from, _, turn, _] = doc.pages[0].lines[0];
        assert!((from - (11. * 72. / 25.4 + 304. * 0.72)).abs() < 0.01);
        assert!(turn < from && turn > 11. * 72. / 25.4 + 240. * 0.72);
        let pdf = doc.pdf()?;
        assert!(pdf.contains(r"Sales \(test\)"));
        if let Ok(path) = std::env::var("VOAD_QA_DIAGRAM_PDF") {
            std::fs::write(path, pdf)?;
        }
        m.landscape = true;
        m.fit = true;
        assert_eq!(Document::new(&c, &layout, &m)?.pages.len(), 1);
        m.note = "日本語 · café · Москва · Αθήνα".into();
        m.note_at = Some([28., 300.]);
        m.styles.insert(
            "A".into(),
            Style {
                caption: "Pesanan".into(),
                hide_types: true,
                highlight: true,
                accent: Accent::Green,
                ..Style::default()
            },
        );
        m.margins = [16., 10., 12., 12.];
        let doc = Document::new(&c, &layout, &m)?;
        assert!(
            doc.pages[0]
                .text
                .iter()
                .any(|(x, _, _, s)| s == "Pesanan" && *x > 45.)
        );
        let pdf = doc.pdf()?;
        assert!(pdf.contains(" re f Q") && pdf.contains(" RG 1.2 w"));
        assert!(pdf.contains("/ToUnicode") && pdf.contains("/FontFile2"));
        if let Ok(path) = std::env::var("VOAD_QA_UNICODE_PDF") {
            std::fs::write(path, pdf)?;
        }
        m.paper = [300., 440.];
        let custom = Document::new(&c, &layout, &m)?;
        assert!(custom.pdf()?.contains("/MediaBox [0 0 1247 850]"));
        m.paper = [75., 80.];
        m.margins = [55.; 4];
        assert!(Document::new(&c, &layout, &m).is_err());
        let mut legacy = serde_json::to_value(Model::default())?;
        legacy.as_object_mut().unwrap().remove("paper");
        assert_eq!(
            serde_json::from_value::<Model>(legacy)?.paper_points(),
            [595., 842.]
        );
        m.paper = a4();
        m.margins[3] = 99.;
        assert!(Document::new(&c, &layout, &m).is_err());
        Ok(())
    }
}
