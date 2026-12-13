//! Keep a single editable buffer and global character offsets. Only visible
//! lines need glyph meshes. Keeping the same TextEdit preserves IME, undo,
//! clipboard, keyboard selection and split-pane behavior.
use super::{
    editor_grid,
    editor_prefs::{self, EditorPrefs, FoldRegion},
    egui, sql_engine,
};
use crate::models::NavigatorNode;
use egui::{Galley, Rect, Vec2};
use std::{
    collections::HashMap,
    sync::{Arc, mpsc},
};

const LARGE: usize = 64 * 1024;

#[derive(Default)]
pub(super) struct Outline {
    source: Arc<str>,
    navigator: bool,
    folding: bool,
    pub nodes: Vec<NavigatorNode>,
    pub folds: Vec<FoldRegion>,
    pending: Option<mpsc::Receiver<Index>>,
}

type Index = (Arc<str>, Vec<NavigatorNode>, Vec<FoldRegion>);

impl Outline {
    pub fn sync(
        &mut self,
        ctx: &egui::Context,
        sql: &str,
        navigator: bool,
        folding: bool,
        folded: bool,
    ) {
        if let Some(rx) = &self.pending
            && let Ok((source, nodes, folds)) = rx.try_recv()
        {
            self.pending = None;
            if Arc::ptr_eq(&self.source, &source) {
                self.nodes = nodes;
                self.folds = folds;
            }
        }
        if self.source.as_ref() == sql
            && self.navigator == navigator
            && self.folding == folding
            && (!folded || self.pending.is_none())
        {
            return;
        }
        // Never show a stale jump target or use stale offsets to splice folded SQL.
        self.nodes.clear();
        self.folds.clear();
        self.source = Arc::from(sql);
        self.navigator = navigator;
        self.folding = folding;
        let build = move |text: &str| {
            let nodes = if navigator {
                sql_engine::build_navigator_tree(text)
            } else {
                vec![]
            };
            let folds = if folding {
                editor_prefs::detect_fold_regions(text)
            } else {
                vec![]
            };
            (nodes, folds)
        };
        if sql.len() < LARGE || folded {
            self.pending = None;
            (self.nodes, self.folds) = build(sql);
        } else if self.pending.is_none() {
            let (send, recv) = mpsc::channel();
            self.pending = Some(recv);
            let ctx = ctx.clone();
            let src = self.source.clone();
            std::thread::spawn(move || {
                let (nodes, folds) = build(&src);
                let _ = send.send((src, nodes, folds));
                ctx.request_repaint();
            });
        } else {
            // Coalesce edits during an outstanding job. Re-index the newest
            // revision when the worker wakes the next frame.
            self.source = Arc::from("");
        }
    }
    pub fn loading(&self) -> bool {
        self.pending.is_some()
    }
}

// Keep the last unwrapped viewport only. Asking egui for the same base
// galley also invalidates this entry when the font atlas is rebuilt.
#[derive(Clone)]
struct Viewport {
    base: Arc<Galley>,
    text: Arc<Galley>,
    top: f32,
    bottom: f32,
    lexer: editor_prefs::LexerSettings,
}

pub(super) fn layout(
    ui: &egui::Ui,
    text: &str,
    dark: bool,
    prefs: &EditorPrefs,
    wrap: Option<f32>,
) -> Arc<Galley> {
    let clip = ui
        .clip_rect()
        .translate(-ui.cursor().min.to_vec2())
        .expand(80.);
    let cache_id = egui::Id::unique("active_sql_viewport");
    let large = text.len() >= LARGE && wrap.is_none() && text.contains('\n');
    let previous = ui.data_mut(|data| data.remove_temp::<Option<Viewport>>(cache_id).flatten());
    let mut next = None;
    let result = ui.fonts_mut(|fonts| {
        let styled = |s: &str| editor_grid::sql_colors_with_prefs(s, dark, prefs, wrap);
        if !large {
            return fonts.layout_job(styled(text));
        }
        // Offscreen ASCII rows of the same length share their fixed-pitch
        // cursor geometry. Tabs and fallback fonts need exact advances.
        let font = egui::FontId::monospace(prefs.lexer.font_size.clamp(8., 28.));
        let base = fonts.layout_job(egui::text::LayoutJob::simple(
            String::new(),
            font.clone(),
            super::theme::ThemeTokens::new(dark).text_primary,
            f32::INFINITY,
        ));
        if let Some(last) = previous
            && Arc::ptr_eq(&base, &last.base)
            && last.top == clip.top()
            && last.bottom == clip.bottom()
            && last.lexer == prefs.lexer
            && last.text.text() == text
        {
            let hit = last.text.clone();
            next = Some(last);
            return hit;
        }
        let mut galley = (*base).clone();
        let mut geometry = HashMap::new();
        galley.rows.clear();
        let job = Arc::make_mut(&mut galley.job);
        job.text = text.to_string();
        job.sections[0].byte_range = egui::text::ByteIndex(0)..egui::text::ByteIndex(text.len());
        let mut y = 0.;
        let mut width = 0_f32;
        let mut start = None;
        let mut end = 0;
        let mut offset = 0;
        let height = fonts.row_height(&font);
        for line in text.split('\n') {
            let onscreen = y + height >= clip.top() && y <= clip.bottom();
            let mut row = if onscreen || !line.is_ascii() || line.contains('\t') {
                if onscreen {
                    start.get_or_insert((offset, galley.rows.len()));
                    end = offset + line.len();
                }
                fonts
                    .layout_job(egui::text::LayoutJob::simple(
                        line.to_owned(),
                        font.clone(),
                        super::theme::ThemeTokens::new(dark).text_primary,
                        f32::INFINITY,
                    ))
                    .rows[0]
                    .clone()
            } else {
                geometry
                    .entry(line.len())
                    .or_insert_with(|| {
                        let mut row = fonts
                            .layout_job(egui::text::LayoutJob::simple(
                                line.to_owned(),
                                font.clone(),
                                super::theme::ThemeTokens::new(dark).text_primary,
                                f32::INFINITY,
                            ))
                            .rows[0]
                            .clone();
                        let layout = Arc::make_mut(&mut row.row);
                        layout.visuals = Default::default();
                        for glyph in &mut layout.glyphs {
                            glyph.first_vertex = 0;
                        }
                        row
                    })
                    .clone()
            };
            row.pos.y = y;
            row.ends_with_newline = offset + line.len() < text.len();
            offset += line.len() + 1;
            width = width.max(row.size.x);
            y += row.size.y;
            galley.rows.push(row);
        }
        // Include the surrounding token if scrolling into a multiline literal
        // or block comment. Keep global offsets and the exact original text.
        if let Some((lo, index)) = start {
            let mut a = lo;
            let mut b = end;
            if (lo != 0 || end != text.len()) && (text.contains(['\'', '"']) || text.contains("/*"))
            {
                for token in sql_engine::code_tokens(text).take_while(|t| t.start() < end) {
                    if token.end() > lo {
                        a = a.min(token.start());
                        b = b.max(token.end());
                    }
                }
            }
            let skip = text[a..lo].bytes().filter(|&c| c == b'\n').count();
            let visible = fonts.layout_job(styled(&text[a..b]));
            for (target, src) in galley.rows[index..]
                .iter_mut()
                .zip(visible.rows.iter().skip(skip))
            {
                target.row = src.row.clone();
                let mesh = &src.visuals.mesh;
                galley.num_vertices += mesh.vertices.len();
                galley.num_indices += mesh.indices.len();
            }
        }
        galley.rect = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(width, y));
        galley.mesh_bounds = galley.rect;
        let text = Arc::new(galley);
        next = Some(Viewport {
            base,
            text: text.clone(),
            top: clip.top(),
            bottom: clip.bottom(),
            lexer: prefs.lexer.clone(),
        });
        text
    });
    if let Some(entry) = next {
        ui.data_mut(|data| data.insert_temp(cache_id, Some(entry)));
    }
    result
}

// egui normally clones each selected row to insert a colored quad into its mesh.
// For Select All this can duplicate the entire document. Keep the full range
// between frames and for editing commands, drawing just visible row bands on
// selection-only frames. TextEdit still owns edits, undo, IME and drag selection.
pub(super) struct Highlight {
    range: egui::text::CCursorRange,
    layer: egui::layers::ShapeIdx,
    reveal: bool,
}
impl Highlight {
    pub fn begin(ui: &egui::Ui, id: egui::Id, text: &str) -> Option<Self> {
        use egui::{Event, Key, text::CCursorRange};
        if text.len() < LARGE || !ui.memory(|m| m.has_focus(id)) {
            return None;
        }
        let mut state = egui::TextEdit::load_state(ui.ctx(), id)?;
        let all = CCursorRange::select_all_str(text);
        let already = state
            .cursor
            .char_range()
            .is_some_and(|r| r.as_sorted_char_range() == all.as_sorted_char_range());
        let (select, copy, edit) = ui.input(|i| {
            let mut select = false;
            let mut copy = false;
            let mut edit = i.pointer.any_down();
            for event in &i.events {
                match event {
                    Event::Key {
                        key: Key::A,
                        pressed: true,
                        modifiers,
                        ..
                    } if modifiers.command => select = true,
                    // Winit can deliver a physical modifier and its shortcut together.
                    // A modifier alone does not edit the buffer or move its cursor.
                    Event::Key {
                        key:
                            Key::ControlLeft
                            | Key::ControlRight
                            | Key::SuperLeft
                            | Key::SuperRight
                            | Key::ShiftLeft
                            | Key::ShiftRight
                            | Key::AltLeft
                            | Key::AltRight,
                        ..
                    } => {}
                    Event::Copy => copy = true,
                    Event::Key { pressed: true, .. }
                    | Event::Text(_)
                    | Event::Paste(_)
                    | Event::Cut
                    | Event::Ime(_)
                    | Event::PointerButton { .. } => edit = true,
                    _ => {}
                }
            }
            (select, copy, edit)
        });
        let primary = id.with("pending_primary");
        let publish = ui
            .data_mut(|data| data.remove_temp::<bool>(primary))
            .unwrap_or(false);
        if edit || (!already && !select) {
            return None;
        }
        if select {
            ui.input_mut(|i| i.events.retain(|e| !matches!(e, Event::Key{key:Key::A,pressed:true,modifiers,..} if modifiers.command)));
            // Present the selection before sending a large X11 primary selection.
            ui.data_mut(|data| data.insert_temp(primary, true));
            ui.ctx().request_repaint();
        } else if publish && already {
            ui.ctx()
                .send_cmd(egui::OutputCommand::TextSelectionSettled(text.to_owned()));
        }
        if copy {
            ui.input_mut(|i| i.events.retain(|e| !matches!(e, Event::Copy)));
            ui.ctx().copy_text(text.to_owned());
        }
        let range = if select {
            all
        } else {
            state.cursor.char_range()?
        };
        state
            .cursor
            .set_char_range(Some(CCursorRange::one(range.primary)));
        egui::TextEdit::store_state(ui.ctx(), id, state);
        Some(Self {
            range,
            layer: ui.painter().add(egui::Shape::Noop),
            reveal: select,
        })
    }

    pub fn finish(self, ui: &egui::Ui, output: &mut egui::text_edit::TextEditOutput) {
        if !output.response.has_focus() || output.response.changed() {
            return;
        }
        output.state.cursor.set_char_range(Some(self.range));
        output.cursor_range = Some(self.range);
        egui::TextEdit::store_state(ui.ctx(), output.response.id, output.state.clone());
        let base = output.galley_pos.to_vec2();
        let clip = output.text_clip_rect.intersect(ui.clip_rect());
        let rows = &output.galley.rows;
        let first = rows.partition_point(|row| row.rect().bottom() + base.y < clip.top());
        let mut bands = vec![];
        for row in &rows[first..] {
            let mut rect = row.rect().translate(base);
            if rect.top() > clip.bottom() {
                break;
            }
            if row.ends_with_newline {
                rect.max.x += rect.height() * 0.5;
            }
            let visible = rect.intersect(clip);
            if visible.is_positive() {
                bands.push(egui::Shape::rect_filled(
                    visible,
                    0.,
                    ui.visuals().selection.bg_fill,
                ));
            }
        }
        ui.painter().set(self.layer, egui::Shape::Vec(bands));
        if self.reveal {
            ui.scroll_to_rect(
                output
                    .galley
                    .pos_from_cursor(self.range.primary)
                    .translate(base),
                None,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_worksheet_preserves_unicode_cursor_and_skips_hidden_meshes() {
        let text = "select 1 from dual;\n".repeat(4_000) + "select '東京' from dual;\n";
        let mut output = egui::Context::default().run_ui(Default::default(), |ui| {
            ui.set_clip_rect(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(640., 360.)));
            let g = layout(ui, &text, false, &EditorPrefs::default(), None);
            assert_eq!(g.text(), text);
            assert_eq!(g.rows.len(), 4_002);
            let again = layout(ui, &text, false, &EditorPrefs::default(), None);
            assert!(Arc::ptr_eq(&g, &again));
            let switched = layout(ui, &text, true, &EditorPrefs::default(), None);
            assert!(!Arc::ptr_eq(&g, &switched));
            let edited = layout(ui, &format!("{text}x"), true, &EditorPrefs::default(), None);
            assert!(edited.text().ends_with('x'));
            assert_eq!(g.end().index.0, text.chars().count());
            let drawn = g
                .rows
                .iter()
                .filter(|row| !row.visuals.mesh.vertices.is_empty())
                .count();
            assert!((1..100).contains(&drawn));
        });
        output.textures_delta.clear();
    }

    #[test]
    fn wrapped_sql_still_uses_full_line_breaks() {
        let mut output = egui::Context::default().run_ui(Default::default(), |ui| {
            let text = "select employee_id, salary from employees";
            let prefs = EditorPrefs {
                word_wrap: true,
                ..Default::default()
            };
            assert_eq!(layout(ui, text, true, &prefs, None).rows.len(), 1);
            let g = layout(ui, text, true, &prefs, Some(90.));
            assert_eq!(g.text(), text);
            assert!(g.rows.len() > 1);
        });
        output.textures_delta.clear();
    }

    #[test]
    fn physical_control_in_same_frame_keeps_fast_selection_and_real_edits() {
        let text = "select 1 from dual;\n".repeat(4_000);
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let id = egui::Id::unique("sql large selection");
            ui.memory_mut(|m| m.request_focus(id));
            egui::TextEdit::store_state(ui.ctx(), id, Default::default());
            let event = |key| egui::Event::Key {
                key,
                pressed: true,
                physical_key: Some(key),
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            };
            ui.input_mut(|i| i.events = vec![event(egui::Key::ControlLeft), event(egui::Key::A)]);
            let chosen = Highlight::begin(ui, id, &text).expect("Ctrl+A");
            let range = chosen.range.as_sorted_char_range();
            assert_eq!((range.start.0, range.end.0), (0, text.chars().count()));
            ui.input_mut(|i| i.events = vec![event(egui::Key::A), egui::Event::Text("x".into())]);
            assert!(Highlight::begin(ui, id, &text).is_none());
        });
        output.textures_delta.clear();
    }
}
