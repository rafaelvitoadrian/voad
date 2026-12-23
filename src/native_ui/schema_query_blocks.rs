//! Source spans are byte offsets in the original SQL. Never reconstruct hints,
//! aliases or text outside the selected clause from normalized tokens.
use super::*;
use anyhow::Context;
use std::ops::Range;

#[derive(Default)]
pub(super) struct Browser {
    source: String,
    tree: Vec<Block>,
    selected: (usize, usize),
    draft: String,
    message: String,
    right: bool,
    undo: Vec<String>,
    redo: Vec<String>,
}
struct Block {
    label: String,
    depth: usize,
    clauses: Vec<(String, Range<usize>)>,
}

fn parse(sql: &str) -> Result<Vec<Block>> {
    let body = select_sql(sql).map_err(anyhow::Error::msg)?;
    let start = sql.len() - sql.trim_start().len();
    let mut depth = 0usize;
    let mut tokens = vec![];
    for m in crate::sql_engine::code_tokens(body) {
        let t = m.as_str();
        if t.starts_with("--") || t.starts_with("/*") {
            continue;
        }
        ensure!(
            !matches!(t, "'" | "\""),
            "Unterminated literal or identifier"
        );
        if t == ")" {
            depth = depth
                .checked_sub(1)
                .context("Unexpected closing parenthesis")?;
        }
        tokens.push((
            t.to_ascii_uppercase(),
            start + m.start(),
            start + m.end(),
            depth,
        ));
        if t == "(" {
            depth += 1;
            ensure!(depth <= 128, "Query nesting exceeds 128 levels");
        }
    }
    ensure!(depth == 0, "Unclosed parenthesis");
    let word = |i: usize| tokens.get(i).map_or("", |t| t.0.as_str());
    let mut tree = Vec::new();
    for (i, (kw, _, _, level)) in tokens.iter().enumerate() {
        if kw != "SELECT" {
            continue;
        }
        let prev = |n| if i >= n { word(i - n) } else { "" };
        let label = match prev(1) {
            "ALL" if prev(2) == "UNION" => "UNION ALL".into(),
            "UNION" | "MINUS" | "INTERSECT" => prev(1).to_owned(),
            "(" if prev(2) == "AS" => format!("CTE {}", prev(3)),
            "(" if prev(2) == "EXISTS" => "EXISTS".into(),
            "(" if matches!(prev(2), "FROM" | "JOIN") => "Inline view".into(),
            _ if *level > 0 => "Subquery".into(),
            _ => "SELECT".into(),
        };
        let mut clauses = vec![];
        let mut begin = i;
        let mut name = "SELECT".to_owned();
        let mut j = i + 1;
        loop {
            let w = word(j);
            let end = j == tokens.len()
                || tokens[j].3 < *level
                || (tokens[j].3 == *level && matches!(w, "UNION" | "MINUS" | "INTERSECT"));
            let split = !end
                && tokens[j].3 == *level
                && match w {
                    "WHERE" | "FROM" | "HAVING" | "ON" | "USING" | "OFFSET" | "FETCH"
                    | "QUALIFY" => true,
                    "GROUP" | "ORDER" => word(j + 1) == "BY",
                    "CONNECT" => word(j + 1) == "BY",
                    "START" => word(j + 1) == "WITH",
                    "LEFT" | "FULL" | "RIGHT" | "INNER" | "CROSS" | "NATURAL" => {
                        matches!(word(j + 1), "OUTER" | "JOIN")
                    }
                    "JOIN" => !matches!(
                        word(j - 1),
                        "LEFT" | "RIGHT" | "INNER" | "CROSS" | "FULL" | "OUTER" | "NATURAL"
                    ),
                    _ => false,
                };
            if end || split {
                ensure!(j > begin + 1, "{} needs an expression", name);
                clauses.push((name, tokens[begin].1..tokens[j - 1].2));
                if end {
                    if matches!(w, "UNION" | "MINUS" | "INTERSECT") {
                        ensure!(
                            matches!(
                                word(j + 1 + usize::from(word(j + 1) == "ALL")),
                                "SELECT" | "("
                            ),
                            "Missing query after {w}"
                        );
                    }
                    break;
                }
                begin = j;
                name = match w {
                    "GROUP" | "ORDER" | "CONNECT" => format!("{w} BY"),
                    "START" => "START WITH".into(),
                    "LEFT" | "RIGHT" | "FULL" | "INNER" | "CROSS" | "NATURAL" => {
                        format!("{w} JOIN")
                    }
                    _ => w.into(),
                };
            }
            j += 1;
        }
        tree.push(Block {
            label,
            depth: *level,
            clauses,
        });
    }
    ensure!(tree.iter().any(|b| b.depth == 0), "Missing main SELECT");
    Ok(tree)
}

impl Browser {
    fn reset(&mut self, sql: &str) -> Result<()> {
        self.tree = parse(sql)?;
        self.source = sql.to_owned();
        self.select(0, 0);
        Ok(())
    }
    fn select(&mut self, i: usize, j: usize) {
        self.selected = (i, j);
        self.draft = self.source[self.tree[i].clauses[j].1.clone()].into();
        self.message.clear();
    }
    fn original(&self) -> &str {
        let (i, j) = self.selected;
        &self.source[self.tree[i].clauses[j].1.clone()]
    }
    fn apply(&mut self, sql: &mut String) -> Result<()> {
        ensure!(*sql == self.source, "Source changed. Reload query blocks.");
        let (i, j) = self.selected;
        let mut next = sql.clone();
        next.replace_range(self.tree[i].clauses[j].1.clone(), self.draft.trim());
        let tree = parse(&next)?;
        ensure!(
            tree.get(i)
                .and_then(|b| b.clauses.get(j))
                .is_some_and(|c| c.0 == self.tree[i].clauses[j].0),
            "Keep the clause keyword. Use SQL source to remove a clause."
        );
        self.tree = tree;
        self.source = next.clone();
        self.undo.push(std::mem::replace(sql, next));
        if self.undo.len() > 32 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.select(i, j);
        Ok(())
    }
    fn history(&mut self, sql: &mut String, back: bool) {
        let (from, to) = if back {
            (&mut self.undo, &mut self.redo)
        } else {
            (&mut self.redo, &mut self.undo)
        };
        if let Some(old) = from.pop() {
            to.push(std::mem::replace(sql, old));
            self.reset(sql).expect("previously mapped query");
        }
    }
    pub(super) fn pending(&self, sql: &str) -> bool {
        !self.tree.is_empty() && self.source == sql && self.draft != self.original()
    }
    pub(super) fn map(&mut self, sql: &str) -> Result<()> {
        self.reset(sql)?;
        self.undo.clear();
        self.redo.clear();
        Ok(())
    }
    fn navigator(&mut self, ui: &mut egui::Ui) {
        let mut clicked = None;
        egui::ScrollArea::vertical()
            .id_salt("block-tree")
            .show(ui, |ui| {
                for (i, b) in self.tree.iter().enumerate() {
                    ui.push_id(i, |ui| {
                        ui.horizontal(|ui| {
                            ui.add_space(ui.spacing().indent * b.depth.min(4) as f32);
                            if ui
                                .selectable_label(
                                    self.selected.0 == i,
                                    format!("{}  {}", i + 1, b.label),
                                )
                                .clicked()
                            {
                                clicked = Some((i, 0));
                            }
                        });
                        if self.selected.0 == i {
                            ui.indent("clauses", |ui| {
                                for (j, (name, range)) in b.clauses.iter().enumerate() {
                                    if ui
                                        .selectable_label(j == self.selected.1, name)
                                        .on_hover_text(&self.source[range.clone()])
                                        .clicked()
                                    {
                                        clicked = Some((i, j));
                                    }
                                }
                            });
                        }
                    });
                }
            });
        if let Some((i, j)) = clicked {
            self.select(i, j);
        }
    }
    pub(super) fn show(&mut self, ui: &mut egui::Ui, sql: &mut String) -> bool {
        if (self.source != *sql || self.tree.is_empty())
            && let Err(err) = self.map(sql)
        {
            theme::error_banner(ui, err.to_string());
            return false;
        }
        let mut changed = false;
        let pending = self.pending(sql);
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!("Query Browser · {} blocks", self.tree.len()));
            if ui
                .add_enabled(!pending && !self.undo.is_empty(), egui::Button::new("Undo"))
                .clicked()
            {
                self.history(sql, true);
                changed = true;
            }
            if ui
                .add_enabled(!pending && !self.redo.is_empty(), egui::Button::new("Redo"))
                .clicked()
            {
                self.history(sql, false);
                changed = true;
            }
            ui.checkbox(&mut self.right, "Dock right");
        });
        let height = ui.available_height().max(110.);
        let narrow = ui.available_width() < 470.;
        let mut edit = |ui: &mut egui::Ui, me: &mut Self| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(pending, egui::Button::new("Apply clause"))
                    .clicked()
                {
                    match me.apply(sql) {
                        Ok(()) => changed = true,
                        Err(err) => me.message = err.to_string(),
                    }
                }
                if ui
                    .add_enabled(pending, egui::Button::new("Cancel"))
                    .clicked()
                {
                    me.select(me.selected.0, me.selected.1);
                }
            });
            if !me.message.is_empty() {
                theme::error_banner(ui, &me.message);
            }
            egui::ScrollArea::vertical()
                .id_salt("clause-text")
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut me.draft)
                            .desired_width(f32::INFINITY)
                            .desired_rows(5)
                            .code_editor(),
                    );
                });
        };
        let nav = |ui: &mut egui::Ui, me: &mut Self| {
            ui.add_enabled_ui(!pending, |ui| me.navigator(ui));
        };
        if narrow {
            ui.allocate_ui(vec2(ui.available_width(), height * 0.4), |ui| nav(ui, self));
            edit(ui, self);
        } else {
            ui.horizontal_top(|ui| {
                let side = vec2(180., height);
                let main = vec2(
                    ui.available_width() - side.x - ui.spacing().item_spacing.x,
                    height,
                );
                if self.right {
                    ui.allocate_ui_with_layout(
                        main,
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| edit(ui, self),
                    );
                    ui.allocate_ui_with_layout(
                        side,
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| nav(ui, self),
                    );
                } else {
                    ui.allocate_ui_with_layout(
                        side,
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| nav(ui, self),
                    );
                    ui.allocate_ui_with_layout(
                        main,
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| edit(ui, self),
                    );
                }
            });
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const COMPLEX: &str = "  WITH ids AS (SELECT 1 n FROM dual UNION ALL SELECT 2 n FROM dual) SELECT /*+ no_merge */ a.n, b.n, row_number() over(order by b.n) rn FROM ids a LEFT JOIN ids b ON b.n=a.n WHERE EXISTS(SELECT 1 FROM dual WHERE a.n=1) ORDER BY a.n; ";
    #[test]
    fn narrow_and_wide_query_tree_keep_pending_edits() -> Result<()> {
        let mut b = Browser::default();
        let mut sql = COMPLEX.to_owned();
        b.map(&sql)?;
        b.select(3, 2);
        b.draft = "WHERE a.n=7".into();
        for dark in [false, true] {
            let ctx = egui::Context::default();
            theme::apply_theme(&ctx, dark);
            for width in [340., 680., 1140.] {
                b.right = dark;
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 320.))),
                        ..Default::default()
                    },
                    |ui| {
                        assert!(!b.show(ui, &mut sql));
                    },
                );
                out.textures_delta.clear();
                assert!(
                    !out.shapes.is_empty() && out.shapes.iter().all(|v| v.clip_rect.is_finite())
                );
                assert!(b.pending(&sql));
                assert_eq!(sql, COMPLEX);
            }
        }
        Ok(())
    }
    #[test]
    fn nested_edit_keeps_source_and_can_undo() {
        let mut sql = COMPLEX.to_owned();
        let mut b = Browser::default();
        b.map(&sql).unwrap();
        assert_eq!(b.tree.len(), 4);
        assert_eq!(b.tree[1].label, "UNION ALL");
        assert_eq!(b.tree[2].clauses.len(), 6);
        b.select(3, 2);
        assert_eq!(b.original(), "WHERE a.n=1");
        b.draft = "WHERE a.n=2".into();
        b.apply(&mut sql).unwrap();
        assert_eq!(sql, COMPLEX.replace("a.n=1", "a.n=2"));
        b.history(&mut sql, true);
        assert_eq!(sql, COMPLEX);
        b.history(&mut sql, false);
        assert!(sql.contains("a.n=2"));
        for bad in [
            "SELECT (",
            "SELECT 1; DELETE FROM t",
            "SELECT n INTO v FROM t",
            "SELECT n FROM t FOR UPDATE",
            "SELECT n FROM t UNION",
            "WITH x AS (SELECT 1 FROM t)",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        let src = "SELECT 'ñ WHERE SELECT', q'[SELECT WHERE]', \"FROM\" FROM (SELECT * FROM t /* SELECT ( */) v MINUS SELECT x,y,z FROM q";
        assert_eq!(parse(src).unwrap().len(), 3);
    }
    #[test]
    fn invalid_edit_is_atomic() {
        let mut sql = COMPLEX.to_owned();
        let mut b = Browser::default();
        b.map(&sql).unwrap();
        b.draft = "SELECT 2; DROP TABLE x".into();
        assert!(b.apply(&mut sql).is_err());
        assert_eq!(sql, COMPLEX);
        assert!(b.pending(&sql));
        b.select(0, 0);
        assert!(!b.pending(&sql));
    }
    #[tokio::test]
    #[ignore = "Disposable XE"]
    async fn oracle_blocks50() -> Result<()> {
        use super::super::super::tests::{make_app, oracle_request};
        let (app, _) = make_app();
        let req = oracle_request()?;
        ensure!(
            req.user == "VOAD_QA" && req.host == "127.0.0.1" && req.port == 11548,
            "Fixture only"
        );
        let id = app.sessions.connect(req).await?.session_id;
        let live = app.sessions.get(&id).await?;
        let mut sql = COMPLEX.to_owned();
        let mut b = Browser::default();
        b.map(&sql)?;
        for expected in [1, 2] {
            let r = live
                .backend
                .execute_statement(select_sql(&sql).map_err(anyhow::Error::msg)?, 10)
                .await?;
            assert_eq!(r.rows.len(), 1);
            assert_eq!(r.rows[0][0], expected);
            assert_eq!(r.rows[0][1], expected);
            b.select(3, 2);
            b.draft = "WHERE a.n=2".into();
            b.apply(&mut sql)?;
        }
        Ok(())
    }
}
