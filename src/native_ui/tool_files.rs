use super::*;
use crate::models::ExplainPlanNode;
use anyhow::{Result, ensure};
use std::fmt::Write as _;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

#[derive(Default)]
pub(super) struct Output {
    path: String,
    message: String,
    pending: Option<Receiver<Result<Option<String>>>>,
}
impl Output {
    pub(super) fn controls(
        &mut self,
        ui: &mut egui::Ui,
        ext: &str,
        allow_load: bool,
        make: impl FnOnce() -> Result<String>,
    ) -> Option<String> {
        let mut data = None;
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => {
                    ui.spinner();
                }
                result => {
                    self.pending = None;
                    self.message = match result {
                        Ok(Ok(None)) => "Saved.".into(),
                        Ok(Ok(Some(text))) => {
                            data = Some(text);
                            String::new()
                        }
                        Ok(Err(e)) => e.to_string(),
                        _ => "File worker stopped.".into(),
                    };
                }
            }
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    self.pending.is_none(),
                    theme::text_field(&mut self.path).hint_text(format!("Absolute path (.{ext})")),
                )
                .changed()
            {
                self.message.clear();
            }
            let enabled = self.pending.is_none() && !self.path.trim().is_empty();
            let save = ui
                .add_enabled(
                    enabled,
                    egui::Button::new(format!("Save {}", ext.to_uppercase())),
                )
                .clicked();
            let open = allow_load && ui.add_enabled(enabled, egui::Button::new("Load")).clicked();
            if save || open {
                let path = std::path::PathBuf::from(self.path.trim());
                if !path.is_absolute()
                    || !path
                        .extension()
                        .is_some_and(|s| s.eq_ignore_ascii_case(ext))
                {
                    self.message = format!("Enter an absolute .{ext} path.");
                } else {
                    let content = if save { make().map(Some) } else { Ok(None) };
                    let ctx = ui.ctx().clone();
                    let (tx, rx) = channel();
                    self.pending = Some(rx);
                    self.message.clear();
                    std::thread::spawn(move || {
                        let _ = tx.send(content.and_then(|v| transfer(&path, v)));
                        ctx.request_repaint();
                    });
                }
            }
            if !self.message.is_empty() {
                ui.label(&self.message);
            }
        });
        data
    }
}
fn transfer(path: &Path, content: Option<String>) -> Result<Option<String>> {
    if let Some(text) = content {
        std::fs::File::create_new(path)?.write_all(text.as_bytes())?;
        Ok(None)
    } else {
        ensure!(path.is_file(), "Choose a regular file.");
        let mut s = String::new();
        std::fs::File::open(path)?
            .take(8_388_609)
            .read_to_string(&mut s)?;
        ensure!(s.len() <= 8_388_608, "File exceeds 8 MiB.");
        Ok(Some(s))
    }
}

pub(super) fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\r', "&#13;")
}
fn plan_xml(plan: &ExplainPlanResult) -> Result<String> {
    let mut xml = format!(
        "<voad-plan version=\"1\" ms=\"{}\"><sql>{}</sql><display>{}</display>",
        plan.elapsed_ms,
        escape(&plan.sql),
        escape(&plan.dbms_xplan_text)
    );
    for node in &plan.nodes {
        xml.push_str("<step>");
        for (field, value) in serde_json::to_value(node)?.as_object().unwrap() {
            let text = if let Some(s) = value.as_str() {
                escape(s)
            } else {
                value.to_string()
            };
            write!(xml, "<{field}>{text}</{field}>")?;
        }
        xml.push_str("</step>");
    }
    xml.push_str("</voad-plan>");
    Ok(xml)
}
fn parse_plan(xml: &str) -> Result<ExplainPlanResult> {
    let doc = roxmltree::Document::parse_with_options(
        xml,
        roxmltree::ParsingOptions {
            nodes_limit: 100_000,
            ..Default::default()
        },
    )?;
    let root = doc.root_element();
    ensure!(
        root.has_tag_name("voad-plan") && root.attribute("version") == Some("1"),
        "Expected VOAD plan XML version 1."
    );
    let text = |key: &str| {
        root.children()
            .find(|n| n.has_tag_name(key))
            .and_then(|n| n.text())
            .unwrap_or("")
            .to_string()
    };
    let mut nodes = vec![];
    let mut ids = std::collections::HashSet::new();
    for step in root.children().filter(|n| n.has_tag_name("step")) {
        let mut fields = serde_json::Map::new();
        for f in step.children().filter(|n| n.is_element()) {
            let name = f.tag_name().name();
            let s = f.text().unwrap_or("");
            let value = match name {
                "id" | "parent_id" | "depth" | "cost" | "bytes" | "cardinality" | "cpu_cost"
                | "io_cost" => serde_json::from_str(s)?,
                _ => serde_json::Value::from(s),
            };
            ensure!(
                fields.insert(name.into(), value).is_none(),
                "Duplicate plan field."
            );
        }
        let n: ExplainPlanNode = serde_json::from_value(fields.into())?;
        ensure!(
            nodes.len() < 1000 && n.depth <= 500 && ids.insert(n.id),
            "Invalid or oversized plan."
        );
        nodes.push(n);
    }
    ensure!(!nodes.is_empty(), "No plan steps.");
    Ok(ExplainPlanResult {
        sql: text("sql"),
        dbms_xplan_text: text("display"),
        elapsed_ms: root.attribute("ms").unwrap_or("0").parse()?,
        nodes,
    })
}
#[derive(Default)]
pub(super) struct PlanTools {
    xml: Output,
    pub svg: Output,
    pub loaded: Option<ExplainPlanResult>,
    error: Option<String>,
    pub imported: bool,
}
impl PlanTools {
    pub(super) fn select(
        &mut self,
        ui: &mut egui::Ui,
        current: Option<&ExplainPlanResult>,
        step: &mut Option<usize>,
    ) {
        ui.collapsing("Plan files", |ui| {
            if self.loaded.is_some()
                && ui
                    .checkbox(&mut self.imported, "View loaded plan")
                    .changed()
            {
                *step = None;
            }
            let source = if self.imported {
                self.loaded.as_ref()
            } else {
                current
            };
            if let Some(text) = self.xml.controls(ui, "xml", true, || {
                plan_xml(source.ok_or_else(|| anyhow::anyhow!("Generate a plan first."))?)
            }) {
                match parse_plan(&text) {
                    Ok(plan) => {
                        self.loaded = Some(plan);
                        self.imported = true;
                        self.error = None;
                        *step = None;
                    }
                    Err(e) => self.error = Some(e.to_string()),
                }
            }
            if let Some(msg) = &self.error {
                theme::error_banner(ui, msg);
            }
        });
        if self.imported {
            ui.weak("Viewing a loaded plan · SQL was not executed");
        }
    }
    pub(super) fn graphic(
        svg: &mut Output,
        ui: &mut egui::Ui,
        plan: &ExplainPlanResult,
        horizontal: bool,
        step: &mut Option<usize>,
    ) {
        let palette = theme::ThemeTokens::of(ui);
        let mut boxes = Vec::new();
        let mut edges = Vec::new();
        let mut size = egui::vec2(1., 1.);
        let font = egui::TextStyle::Body.resolve(ui.style());
        let h = ui.text_style_height(&egui::TextStyle::Body) + ui.spacing().button_padding.y * 2.;
        let pad = ui.spacing().item_spacing.x;
        let col = h * 10.;
        for (i, n) in plan.nodes.iter().enumerate() {
            let depth = n.depth as f32;
            let x = if horizontal {
                depth * (col + h)
            } else {
                depth * h
            };
            let y = i as f32 * (h * 2. + pad);
            let rect =
                egui::Rect::from_min_size(egui::pos2(x + pad, y + pad), egui::vec2(col, h * 2.));
            size = size.max(rect.max.to_vec2() + egui::vec2(pad, pad));
            boxes.push(rect);
        }
        for (i, n) in plan.nodes.iter().enumerate() {
            if let Some(parent) = plan.nodes.iter().position(|p| Some(p.id) == n.parent_id)
                && i != parent
            {
                let a = if horizontal {
                    boxes[parent].right_center()
                } else {
                    boxes[parent].left_bottom() + egui::vec2(h / 2., 0.)
                };
                let b = boxes[i].left_center();
                let bend = if horizontal { a.x + pad } else { a.x };
                edges.push([a, egui::pos2(bend, a.y), egui::pos2(bend, b.y), b]);
            }
        }
        svg.controls(ui, "svg", false, || {
            let mut xml = svg_head(size);
            for edge in &edges {
                svg_edge(&mut xml, edge);
            }
            for (n, rect) in plan.nodes.iter().zip(&boxes) {
                svg_card(
                    &mut xml,
                    *rect,
                    &[
                        format!("{} {} {}", n.id, n.operation, n.options),
                        format!(
                            "{} · cost {} · {} rows",
                            n.object_name, n.cost, n.cardinality
                        ),
                    ],
                );
            }
            Ok(xml + "</svg>")
        });
        egui::ScrollArea::both().show(ui, |ui| {
            let (area, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            let origin = area.min.to_vec2();
            let painter = ui.painter_at(area);
            for edge in edges {
                painter.add(egui::Shape::line(
                    edge.into_iter().map(|p| p + origin).collect(),
                    egui::Stroke::new(1., palette.text_muted),
                ));
            }
            for (i, (n, r)) in plan.nodes.iter().zip(boxes).enumerate() {
                let r = r.translate(origin);
                if !ui.is_rect_visible(r) {
                    continue;
                }
                let title = format!("{}  {} {}", n.id, n.operation, n.options);
                let note = format!(
                    "{} · cost {} · {} rows",
                    n.object_name, n.cost, n.cardinality
                );
                let resp = ui
                    .interact(
                        r,
                        ui.scope_id().with(("plan-step", i)),
                        egui::Sense::click(),
                    )
                    .on_hover_text(format!(
                        "{title}\n{note}\n{}\n{}",
                        n.access_predicates, n.filter_predicates
                    ));
                if resp.clicked() {
                    *step = Some(i);
                }
                painter.rect_filled(
                    r,
                    ui.visuals().widgets.inactive.corner_radius,
                    if *step == Some(i) || resp.hovered() {
                        palette.bg_hover
                    } else {
                        palette.bg_muted
                    },
                );
                let clip = painter.with_clip_rect(r.intersect(ui.clip_rect()));
                for (line, s) in [title, note].iter().enumerate() {
                    clip.text(
                        r.min + egui::vec2(pad, h * (line as f32 + 0.5)),
                        egui::Align2::LEFT_CENTER,
                        s,
                        font.clone(),
                        if line == 0 {
                            palette.text_primary
                        } else {
                            palette.text_muted
                        },
                    );
                }
            }
        });
    }
}
pub(super) fn svg_head(size: egui::Vec2) -> String {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {} {}" font-family="sans-serif" font-size="12">"#,
        size.x.ceil(),
        size.y.ceil()
    )
}
pub(super) fn svg_edge(out: &mut String, points: &[egui::Pos2]) {
    out.push_str(r#"<polyline fill="none" stroke="currentColor" points=""#);
    for p in points {
        let _ = write!(out, "{},{} ", p.x, p.y);
    }
    out.push_str("\"/>");
}
pub(super) fn svg_card(out: &mut String, r: egui::Rect, lines: &[String]) {
    let _ = write!(
        out,
        r#"<rect x="{}" y="{}" width="{}" height="{}" fill="white" stroke="currentColor"/>"#,
        r.min.x,
        r.min.y,
        r.width(),
        r.height()
    );
    for (i, line) in lines.iter().enumerate() {
        let pos = r.min + egui::vec2(6., r.height() * (i as f32 + 0.7) / lines.len() as f32);
        let width = if line.chars().count() as f32 * 7.0 > r.width() - 12. {
            format!(
                " textLength=\"{}\" lengthAdjust=\"spacingAndGlyphs\"",
                r.width() - 12.
            )
        } else {
            String::new()
        };
        let _ = write!(
            out,
            r#"<text x="{}" y="{}"{}>{}</text>"#,
            pos.x,
            pos.y,
            width,
            escape(line)
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn file_roundtrip_and_invalid_inputs() {
        let p = std::env::temp_dir().join(format!("voad-{}.xml", uuid::Uuid::new_v4()));
        let plan = ExplainPlanResult {
            sql: "select '<&>' from dual".into(),
            dbms_xplan_text: "a\nb".into(),
            elapsed_ms: 42,
            nodes: vec![ExplainPlanNode {
                id: 0,
                parent_id: None,
                depth: 0,
                operation: "SELECT STATEMENT".into(),
                object_owner: "H&R".into(),
                cost: 43,
                cardinality: 19,
                options: String::new(),
                object_name: "T".into(),
                object_type: "TABLE".into(),
                bytes: 128,
                cpu_cost: 39,
                io_cost: 2,
                access_predicates: "a > 1".into(),
                filter_predicates: "b < 2".into(),
                optimizer: "ALL_ROWS".into(),
            }],
        };
        let xml = plan_xml(&plan).unwrap();
        transfer(&p, Some(xml.clone())).unwrap();
        assert!(transfer(&p, Some(String::new())).is_err());
        let other = parse_plan(&transfer(&p, None).unwrap().unwrap()).unwrap();
        assert_eq!(
            serde_json::to_value(&plan).unwrap(),
            serde_json::to_value(other).unwrap()
        );
        assert!(parse_plan(&xml.replace("<depth>0", "<depth>9000")).is_err());
        assert!(parse_plan("<plan/>").is_err());
        std::fs::remove_file(&p).unwrap();
        let ctx = egui::Context::default();
        for dark in [true, false] {
            theme::apply_theme(&ctx, dark);
            for horizontal in [true, false] {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(680., 480.),
                        )),
                        ..Default::default()
                    },
                    |ui| {
                        PlanTools::graphic(
                            &mut Output::default(),
                            ui,
                            &plan,
                            horizontal,
                            &mut None,
                        );
                    },
                );
                out.textures_delta.clear();
                assert!(out.shapes.iter().all(|s| s.clip_rect.is_finite()));
            }
        }
    }
}
