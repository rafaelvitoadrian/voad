use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Change {
    Cte(Option<usize>),
    Item(Option<usize>),
    Condition,
    Subquery,
    From,
}
pub(super) struct Edit {
    kind: Change,
    id: String,
    fields: String,
    text: String,
    op: &'static str,
    or: bool,
    remove: bool,
    cols: Vec<String>,
    picker: Picker,
    options: structure::Recursive,
    palette: palette::Palette,
}
impl Browser {
    fn begin(&mut self, kind: Change, c: &Catalog) -> Result<()> {
        let (i, j) = self.selected;
        let clause = &self.tree[i].clauses[j];
        let mut e = Edit {
            kind,
            id: String::new(),
            fields: String::new(),
            text: String::new(),
            op: "EXISTS",
            or: false,
            remove: false,
            cols: structure::columns(&self.source, &self.tree, i, c),
            palette: Default::default(),
            picker: Default::default(),
            options: Default::default(),
        };
        match kind {
            Change::Cte(Some(idx)) => {
                let with = structure::With::read(&self.source)?;
                let item = with.entries.get(idx).context("Choose a CTE.")?;
                e.id = item.name.clone();
                e.options = item.options.clone();
                e.fields = item.columns.clone();
                e.text = self.source[item.body.clone()].trim().to_owned();
            }
            Change::Condition => {
                ensure!(
                    matches!(clause.0.as_str(), "ON" | "WHERE" | "HAVING"),
                    "Select a condition."
                );
                e.text = self.source[clause.1.clone()][clause.0.len()..]
                    .trim()
                    .to_owned();
            }
            Change::Item(Some(idx)) => {
                let items = structure::items(&self.source, clause)?;
                e.text = self.source[items.get(idx).context("Choose an expression.")?.clone()]
                    .to_owned();
            }
            Change::From => {
                let src = self.tree[i]
                    .clauses
                    .iter()
                    .find(|c| c.0 == "FROM")
                    .context("Choose a SELECT with FROM.")?;
                e.text = self.source[src.1.clone()]["FROM".len()..].trim().to_owned();
            }
            _ => {}
        }
        self.message.clear();
        self.edit = Some(e);
        Ok(())
    }
    fn apply_edit(&mut self, sql: &mut String) -> Result<()> {
        ensure!(self.source == *sql, "SQL changed. Reopen this edit.");
        let e = self.edit.as_ref().context("No pending edit.")?;
        let (i, j) = self.selected;
        let b = &self.tree[i];
        let next = match e.kind {
            Change::Cte(idx) => structure::With::read(sql)?.change(
                sql,
                idx,
                &e.id,
                (&e.fields, &e.text, &e.options),
                e.remove,
            )?,
            Change::Condition => {
                ensure!(!e.text.trim().is_empty(), "Enter a condition.");
                let (tag, span) = &b.clauses[j];
                let mut next = sql.clone();
                next.replace_range(
                    span.start + tag.len()..span.end,
                    &format!(" {}", e.text.trim()),
                );
                next
            }
            Change::Item(idx) => {
                structure::field_change(sql, &b.clauses[j], idx, &e.text, e.remove)?
            }
            Change::Subquery => structure::subquery(sql, b, e.op, &e.id, &e.text, e.or)?,
            Change::From => {
                let src = b
                    .clauses
                    .iter()
                    .find(|c| c.0 == "FROM")
                    .context("Missing FROM.")?;
                ensure!(!e.text.trim().is_empty(), "Choose a source.");
                let mut next = sql.clone();
                next.replace_range(src.1.clone(), &format!("FROM {}", e.text.trim()));
                next
            }
        };
        let tree = parse(&next)?;
        let (ni, nj) = if let Change::Cte(idx) = e.kind {
            let with = structure::With::read(&next)?;
            let at = if e.remove {
                with.main
            } else {
                with.entries[idx.unwrap_or(with.entries.len() - 1)]
                    .body
                    .start
            };
            (
                tree.iter()
                    .position(|b| b.clauses[0].1.start >= at)
                    .unwrap_or(0),
                0,
            )
        } else {
            let block = tree.get(i).context("Keep the current query block.")?;
            if e.kind == Change::Condition {
                ensure!(
                    b.clauses
                        .iter()
                        .map(|c| &c.0)
                        .eq(block.clauses.iter().map(|c| &c.0))
                        && tree.iter().filter(|q| q.depth <= b.depth).count()
                            == self.tree.iter().filter(|q| q.depth <= b.depth).count(),
                    "Keep the surrounding query unchanged."
                );
                structure::items(&next, &block.clauses[j])?;
            }
            if let Change::Item(idx) = e.kind {
                let orig = &b.clauses[j];
                if e.remove && block.clauses.len() + 1 == b.clauses.len() {
                    self.commit(sql, next, tree, (i, 0));
                    return Ok(());
                }
                let clause = block.clauses.get(j).context("Keep the clause.")?;
                ensure!(
                    orig.0 == clause.0 && block.clauses.len() == b.clauses.len(),
                    "Edit one expression at a time."
                );
                let before = structure::items(sql, orig)?.len();
                let after = structure::items(&next, clause)?.len();
                ensure!(
                    after + usize::from(e.remove) == before + usize::from(idx.is_none()),
                    "Enter a single expression. Group compound conditions in parentheses."
                );
            }
            let section = match e.kind {
                Change::Subquery if e.op == "Scalar" => "SELECT",
                Change::Subquery => "WHERE",
                Change::From => "FROM",
                _ => b.clauses[j].0.as_str(),
            };
            (
                i,
                if matches!(e.kind, Change::Item(_) | Change::Condition) {
                    j
                } else {
                    block
                        .clauses
                        .iter()
                        .position(|c| c.0 == section)
                        .context("Missing target clause.")?
                },
            )
        };
        self.commit(sql, next, tree, (ni, nj));
        Ok(())
    }
    pub(super) fn commit(
        &mut self,
        sql: &mut String,
        next: String,
        tree: Vec<Block>,
        selection: (usize, usize),
    ) {
        self.tree = tree;
        self.source = next.clone();
        self.undo.push(std::mem::replace(sql, next));
        if self.undo.len() > 32 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.select(selection.0, selection.1);
    }
    pub(super) fn tools(&mut self, ui: &mut egui::Ui, sql: &str, c: &Catalog) {
        let mut action = None;
        let (i, j) = self.selected;
        let block = &self.tree[i];
        let clause = &block.clauses[j];
        ui.horizontal_wrapped(|ui| {
            ui.menu_button("CTEs", |ui| match structure::With::read(sql) {
                Ok(list) => {
                    if ui.button("Add CTE…").clicked() {
                        action = Some(Change::Cte(None));
                        ui.close();
                    }
                    for (idx, cte) in list.entries.iter().enumerate() {
                        if ui.button(format!("Edit {}", cte.name)).clicked() {
                            action = Some(Change::Cte(Some(idx)));
                            ui.close();
                        }
                    }
                }
                Err(e) => {
                    ui.label(e.to_string());
                }
            });
            if block.clauses.iter().any(|c| c.0 == "FROM") && ui.button("Source…").clicked() {
                action = Some(Change::From);
            }
            if ui.button("Add subquery…").clicked() {
                action = Some(Change::Subquery);
            }
            if matches!(
                clause.0.as_str(),
                "SELECT" | "ORDER BY" | "GROUP BY" | "WHERE" | "HAVING" | "ON"
            ) {
                ui.menu_button("Expressions", |ui| {
                    if matches!(clause.0.as_str(), "SELECT" | "ORDER BY" | "GROUP BY")
                        && ui.button("Add expression…").clicked()
                    {
                        action = Some(Change::Item(None));
                        ui.close();
                    }
                    if matches!(clause.0.as_str(), "WHERE" | "HAVING" | "ON")
                        && ui.button("Edit all conditions…").clicked()
                    {
                        action = Some(Change::Condition);
                        ui.close();
                    }
                    match structure::items(sql, clause) {
                        Ok(list) => {
                            egui::ScrollArea::vertical()
                                .id_salt("expression-list")
                                .show(ui, |ui| {
                                    for (idx, r) in list.into_iter().enumerate() {
                                        let label = &sql[r];
                                        if ui
                                            .button(format!(
                                                "{}. {}",
                                                idx + 1,
                                                label.chars().take(52).collect::<String>()
                                            ))
                                            .on_hover_text(label)
                                            .clicked()
                                        {
                                            action = Some(Change::Item(Some(idx)));
                                            ui.close();
                                        }
                                    }
                                });
                        }
                        Err(e) => {
                            ui.label(e.to_string());
                        }
                    }
                });
            }
        });
        if let Some(kind) = action
            && let Err(e) = self.begin(kind, c)
        {
            self.message = e.to_string();
        }
    }

    pub(super) fn form(&mut self, ui: &mut egui::Ui, sql: &mut String, c: &Catalog) -> bool {
        let e = self.edit.as_mut().unwrap();
        let mut apply = false;
        let mut cancel = false;
        ui.horizontal_wrapped(|ui| {
            ui.strong(match e.kind {
                Change::Cte(Some(_)) => "Edit CTE",
                Change::Cte(None) => "New CTE",
                Change::Subquery => "New subquery",
                Change::From => "Table or CTE",
                Change::Item(Some(_)) => "Edit expression",
                Change::Item(None) => "New expression",
                Change::Condition => "Edit conditions",
            });
            apply = ui
                .button(if e.remove { "Confirm removal" } else { "Apply" })
                .clicked();
            cancel = ui.button("Cancel").clicked();
            if matches!(e.kind, Change::Cte(Some(_)) | Change::Item(Some(_))) {
                ui.checkbox(&mut e.remove, "Remove");
                if !e.remove
                    && matches!(e.kind, Change::Cte(Some(_)))
                    && ui.button("Duplicate").clicked()
                {
                    e.kind = Change::Cte(None);
                    e.id.clear();
                    self.message.clear();
                }
            }
        });
        if !self.message.is_empty() {
            theme::error_banner(ui, &self.message);
        }
        if e.remove {
            ui.label("Remove this item from the query?");
            ui.code(if e.id.is_empty() { &e.text } else { &e.id });
        } else {
            match e.kind {
                Change::Cte(_) => {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Name");
                        ui.add(theme::text_field(&mut e.id).hint_text("CTE name"));
                        ui.label("Columns");
                        ui.add(theme::text_field(&mut e.fields).hint_text("Optional column names"));
                    });
                    egui::CollapsingHeader::new("Recursive query")
                        .default_open(e.options.search || e.options.cycle)
                        .show(ui, |ui| e.options.render(ui));
                }
                Change::Subquery => {
                    ui.horizontal_wrapped(|ui| {
                        egui::ComboBox::from_id_salt("subquery-type")
                            .selected_text(e.op)
                            .show_ui(ui, |ui| {
                                for op in [
                                    "EXISTS",
                                    "NOT EXISTS",
                                    "IN",
                                    "NOT IN",
                                    "=",
                                    "= ANY",
                                    "> ALL",
                                    "Scalar",
                                ] {
                                    ui.selectable_value(&mut e.op, op, op);
                                }
                            });
                        if e.op != "Scalar"
                            && self.tree[self.selected.0]
                                .clauses
                                .iter()
                                .any(|c| c.0 == "WHERE")
                        {
                            ui.selectable_value(&mut e.or, false, "AND");
                            ui.selectable_value(&mut e.or, true, "OR");
                        }
                        if !e.op.ends_with("EXISTS") {
                            ui.add(theme::text_field(&mut e.id).hint_text(if e.op == "Scalar" {
                                "Optional output alias"
                            } else {
                                "Outer column or expression"
                            }));
                            if e.op != "Scalar" && !e.cols.is_empty() {
                                ui.menu_button("Column", |ui| {
                                    egui::ScrollArea::vertical().show(ui, |ui| {
                                        for col in &e.cols {
                                            if ui.button(col).clicked() {
                                                e.id.clone_from(col);
                                                ui.close();
                                            }
                                        }
                                    });
                                });
                            }
                        }
                    });
                }
                _ => {}
            }
            if matches!(e.kind, Change::Cte(_) | Change::Subquery | Change::From) {
                ui.horizontal_wrapped(|ui| {
                    if !matches!(e.kind, Change::From) {
                        ui.label("Query");
                    }
                    let at = self.tree[self.selected.0].clauses[0].1.start;
                    e.pick_source(ui, c, sql, at);
                });
                if ui
                    .add(
                        egui::TextEdit::multiline(&mut e.text)
                            .code_editor()
                            .desired_width(f32::INFINITY)
                            .desired_rows(4),
                    )
                    .changed()
                {
                    e.picker = Picker::default();
                }
            } else {
                e.palette.edit(ui, &mut e.text, &e.cols);
            }
        }
        if cancel {
            self.select(self.selected.0, self.selected.1);
        } else if apply {
            match self.apply_edit(sql) {
                Ok(()) => return true,
                Err(err) => self.message = err.to_string(),
            }
        }
        false
    }
}

#[derive(Default)]
struct Picker {
    filter: String,
    source: String,
    cols: Vec<String>,
    selection: Vec<String>,
}
impl Edit {
    fn regenerate(&mut self) {
        let p = &self.picker;
        let fields = if p.selection.is_empty() {
            "*".to_owned()
        } else {
            p.selection.join(", ")
        };
        self.text = if self.kind == Change::From {
            match structure::source_alias(&self.text) {
                Some(alias) => format!("{} {alias}", p.source),
                None => p.source.clone(),
            }
        } else {
            format!("SELECT {fields} FROM {}", p.source)
        };
    }
    fn pick_source(&mut self, ui: &mut egui::Ui, c: &Catalog, sql: &str, at: usize) {
        ui.menu_button("Choose source", |ui| {
            ui.add(theme::text_field(&mut self.picker.filter).hint_text("Filter tables or CTEs"));
            let needle = self.picker.filter.to_uppercase();
            let list = structure::With::read(sql).unwrap_or_default();
            let count = match self.kind {
                Change::Cte(Some(j)) => j,
                Change::Cte(None) => list.entries.len(),
                _ => list.entries.iter().take_while(|v| v.body.end < at).count(),
            };
            let tables = c
                .tables
                .keys()
                .filter(|name| needle.is_empty() || name.to_uppercase().contains(&needle))
                .collect::<Vec<_>>();
            let sources = list
                .entries
                .iter()
                .take(count)
                .filter(|e| e.name.to_uppercase().contains(&needle))
                .collect::<Vec<_>>();
            let row = ui.spacing().interact_size.y;
            let mut selected = None;
            egui::ScrollArea::vertical().show_rows(
                ui,
                row,
                tables.len() + sources.len(),
                |ui, range| {
                    for i in range {
                        if let Some(v) = sources.get(i) {
                            if ui.button(format!("CTE  {}", v.name)).clicked() {
                                selected = Some((v.name.clone(), structure::output_names(sql, v)));
                            }
                        } else {
                            let table = tables[i - sources.len()];
                            if ui.button(table).clicked() {
                                selected = Some((
                                    format!(
                                        "{}.{}",
                                        sql_identifier(&c.owner),
                                        sql_identifier(table)
                                    ),
                                    c.tables[table].iter().map(|col| col.name.clone()).collect(),
                                ));
                            }
                        }
                    }
                },
            );
            if let Some((source, cols)) = selected {
                self.picker = Picker {
                    source,
                    cols,
                    ..Default::default()
                };
                self.regenerate();
                ui.close();
            }
        });
        if self.kind == Change::From || self.picker.cols.is_empty() {
            return;
        }
        ui.menu_button("Select columns", |ui| {
            let p = &mut self.picker;
            let mut changed = false;
            let one = self.kind == Change::Subquery && !self.op.ends_with("EXISTS");
            egui::ScrollArea::vertical().show(ui, |ui| {
                for name in &p.cols {
                    let id = sql_identifier(name);
                    let mut enabled = p.selection.contains(&id);
                    if ui.checkbox(&mut enabled, name).changed() {
                        changed = true;
                        if enabled {
                            if one {
                                p.selection.clear();
                            }
                            p.selection.push(id);
                        } else {
                            p.selection.retain(|x| x != &id);
                        }
                    }
                }
            });
            if changed {
                self.regenerate();
            }
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    const BASE: &str = "  SELECT /*+ no_merge */ a.n AS n FROM ids a ORDER BY a.n;";
    fn add(
        b: &mut Browser,
        s: &mut String,
        kind: Change,
        id: &str,
        query: &str,
        op: &'static str,
        or: bool,
    ) -> Result<()> {
        b.begin(kind, &Catalog::default())?;
        let e = b.edit.as_mut().unwrap();
        e.id = id.into();
        e.text = query.into();
        e.op = op;
        e.or = or;
        b.apply_edit(s)
    }
    fn complex() -> Result<(String, Browser)> {
        let mut b = Browser::default();
        let mut sql = BASE.to_string();
        b.map(&sql)?;
        add(
            &mut b,
            &mut sql,
            Change::Cte(None),
            "seed",
            "SELECT 1 n FROM dual UNION ALL SELECT 2 n FROM dual UNION ALL SELECT 3 n FROM dual",
            "",
            false,
        )?;
        add(
            &mut b,
            &mut sql,
            Change::Cte(None),
            "ids",
            "SELECT n FROM seed p",
            "",
            false,
        )?;
        let root = b.tree.iter().position(|b| b.depth == 0).unwrap();
        b.select(root, 0);
        add(
            &mut b,
            &mut sql,
            Change::Item(None),
            "",
            "CASE WHEN a.n BETWEEN 1 AND 2 THEN COALESCE(NULLIF(a.n, 1), 7) ELSE 99 END AS fee",
            "",
            false,
        )?;
        add(
            &mut b,
            &mut sql,
            Change::Item(None),
            "",
            "SUM(a.n) OVER (ORDER BY a.n) running",
            "",
            false,
        )?;
        add(
            &mut b,
            &mut sql,
            Change::Subquery,
            "total",
            "SELECT COUNT(*) FROM seed d WHERE d.n <= a.n",
            "Scalar",
            false,
        )?;
        add(
            &mut b,
            &mut sql,
            Change::Subquery,
            "a.n",
            "SELECT n FROM ids WHERE n < 3",
            "IN",
            false,
        )?;
        add(
            &mut b,
            &mut sql,
            Change::Subquery,
            "",
            "SELECT 1 FROM seed d WHERE d.n=a.n AND d.n=2",
            "NOT EXISTS",
            false,
        )?;
        add(
            &mut b,
            &mut sql,
            Change::Subquery,
            "",
            "SELECT 1 FROM seed d WHERE d.n=a.n AND d.n=3",
            "EXISTS",
            true,
        )?;
        Ok((sql, b))
    }
    #[test]
    fn conditions56_preserve_siblings_and_reject_extra_clauses() -> Result<()> {
        let mut b = Browser::default();
        let mut sql = "select a from t where a=1 OR b=2 AND c=3 order by a".to_string();
        b.map(&sql)?;
        b.select(0, 2);
        b.begin(Change::Condition, &Catalog::default())?;
        b.edit.as_mut().unwrap().text = "(a=1 OR b=2) AND c=3".into();
        b.apply_edit(&mut sql)?;
        assert_eq!(sql, "select a from t where (a=1 OR b=2) AND c=3 order by a");
        let saved = sql.clone();
        b.begin(Change::Condition, &Catalog::default())?;
        b.edit.as_mut().unwrap().text = "a=1 UNION SELECT 2 FROM dual".into();
        assert!(b.apply_edit(&mut sql).is_err());
        assert_eq!(sql, saved);
        Ok(())
    }
    #[test]
    fn multi_cte55_roundtrip_nested_and_atomic() -> Result<()> {
        let (mut s, mut b) = complex()?;
        assert!(s.contains("/*+ no_merge */") && s.ends_with("ORDER BY a.n;"));
        assert_eq!(b.tree.len(), 9);
        let root = b.tree.iter().position(|b| b.depth == 0).unwrap();
        assert_eq!(
            structure::columns(&s, &b.tree, root, &Catalog::default()),
            vec!["a.\"N\""]
        );
        assert_eq!(structure::items(&s, &b.tree[root].clauses[0])?.len(), 4);
        let old = s.clone();
        add(
            &mut b,
            &mut s,
            Change::Cte(Some(0)),
            "origin",
            "SELECT 1 n FROM dual",
            "",
            false,
        )?;
        assert!(s.contains("FROM origin p") && s.contains("FROM origin d"));
        b.history(&mut s, true);
        assert_eq!(s, old);
        b.begin(Change::Cte(Some(0)), &Catalog::default())?;
        b.edit.as_mut().unwrap().remove = true;
        assert!(b.apply_edit(&mut s).is_err() && b.pending(&s));
        b.select(root, 0);
        assert!(
            add(
                &mut b,
                &mut s,
                Change::Cte(None),
                "IDS",
                "select 4 from dual",
                "",
                false
            )
            .is_err()
        );
        b.select(root, 0);
        assert!(add(&mut b, &mut s, Change::Item(Some(0)), "", "1,2", "", false).is_err());
        b.select(root, 0);
        assert!(
            add(
                &mut b,
                &mut s,
                Change::Subquery,
                "",
                "select 1 from dual; delete from t",
                "IN",
                false
            )
            .is_err()
        );
        assert_eq!(s, old);
        b.select(root, 0);
        let mut d = Design::default();
        d.compound.raw = true;
        d.compound.text = s.clone();
        let mut d2 = Design::default();
        d2.restore_design(
            serde_json::from_str(&serde_json::to_string(&d.saved())?)?,
            &Catalog::default(),
        )?;
        assert_eq!(
            d.query(&Catalog::default())?,
            d2.query(&Catalog::default())?
        );
        assert!(d2.result.is_none() && !d2.query_task.running());
        Ok(())
    }
    #[test]
    fn items55_keep_literals_predicates_and_cursor() -> Result<()> {
        let mut s = String::from(
            "select distinct q'[x,FROM]', 'ä', sum(case when x between 1 and 3 then n else 0 end) over (partition by a,b) z from emp where n between 1 and 2 and x='y or z' or exists(select 1 from dual)",
        );
        let mut b = Browser::default();
        b.map(&s)?;
        assert_eq!(structure::items(&s, &b.tree[0].clauses[0])?.len(), 3);
        assert_eq!(structure::items(&s, &b.tree[0].clauses[2])?.len(), 3);
        b.begin(Change::Item(Some(1)), &Catalog::default())?;
        b.edit.as_mut().unwrap().remove = true;
        b.apply_edit(&mut s)?;
        assert!(s.starts_with("select distinct q'[x,FROM]', sum("));
        add(
            &mut b,
            &mut s,
            Change::Cte(None),
            "tmp",
            "SELECT 1 x FROM dual",
            "",
            false,
        )?;
        b.begin(Change::Cte(Some(0)), &Catalog::default())?;
        b.edit.as_mut().unwrap().remove = true;
        b.apply_edit(&mut s)?;
        assert!(!s.contains("tmp"));
        let mut text = "ä列 + sal".to_owned();
        assert_eq!(palette::insert(&mut text, 5..8, "NVL(·, 0)", true), 12);
        assert_eq!(text, "ä列 + NVL(sal, 0)");
        Ok(())
    }
    #[test]
    fn source55_wildcard_picker_and_predicate_removal() -> Result<()> {
        let mut sql="WITH ids(n) AS (SELECT 2 FROM dual) SELECT * FROM ids a WHERE EXISTS (SELECT 1 FROM dual) ORDER BY n".to_owned();
        let mut b = Browser::default();
        b.map(&sql)?;
        b.select(1, 0);
        b.begin(Change::From, &Catalog::default())?;
        let picker = b.edit.as_mut().unwrap();
        picker.picker.source = "other_source".into();
        picker.regenerate();
        assert_eq!(picker.text, "other_source a");
        b.select(1, 0);
        b.begin(Change::Subquery, &Catalog::default())?;
        let draft = b.edit.as_mut().unwrap();
        draft.op = "IN";
        draft.id = "a.n".into();
        draft.picker.source = "ids".into();
        draft.picker.selection = vec!["n".into()];
        draft.regenerate();
        assert_eq!(draft.text, "SELECT n FROM ids");
        b.select(1, 0);
        add(
            &mut b,
            &mut sql,
            Change::Item(None),
            "",
            "NVL(a.n, 0) AS value",
            "",
            false,
        )?;
        assert!(sql.contains("SELECT a.*, NVL(a.n, 0) AS value FROM ids a"));
        b.select(1, 2);
        b.begin(Change::Item(Some(0)), &Catalog::default())?;
        b.edit.as_mut().unwrap().remove = true;
        b.apply_edit(&mut sql)?;
        assert!(!sql.contains("WHERE") && sql.ends_with("ORDER BY n"));
        b.history(&mut sql, true);
        assert!(sql.contains("WHERE EXISTS"));
        Ok(())
    }
    fn recursive_sql() -> Result<String> {
        let mut b = Browser::default();
        let mut sql = "SELECT n, flagged FROM nums ORDER BY traversal".to_owned();
        b.map(&sql)?;
        b.begin(Change::Cte(None), &Catalog::default())?;
        let e = b.edit.as_mut().unwrap();
        e.id = "nums".into();
        e.fields = "n".into();
        e.text = "SELECT 1 FROM dual UNION ALL SELECT n+1 FROM nums WHERE n<3".into();
        e.options.search = true;
        e.options.by = "n ASC".into();
        e.options.order = "traversal".into();
        e.options.cycle = true;
        e.options.keys = "n".into();
        e.options.marker = "flagged".into();
        e.options.yes = "Y".into();
        e.options.no = "N".into();
        b.apply_edit(&mut sql)?;
        Ok(sql)
    }
    #[test]
    fn recursive55_preserves_clauses() -> Result<()> {
        let mut sql = recursive_sql()?;
        let mut b = Browser::default();
        b.map(&sql)?;
        assert_eq!(b.tree.len(), 3);
        assert_eq!(
            structure::columns(&sql, &b.tree, 2, &Catalog::default()).len(),
            3
        );
        b.begin(Change::Cte(Some(0)), &Catalog::default())?;
        let e = b.edit.as_mut().unwrap();
        assert!(e.options.search && e.options.cycle);
        e.options.by = "unknown".into();
        assert!(b.apply_edit(&mut sql).is_err());
        assert_eq!(sql, recursive_sql()?);
        b.edit.as_mut().unwrap().options.by = "n DESC".into();
        b.apply_edit(&mut sql)?;
        assert!(
            sql.contains("DEPTH FIRST BY n DESC SET traversal")
                && sql.contains("CYCLE n SET flagged TO 'Y' DEFAULT 'N'")
        );
        b.history(&mut sql, true);
        assert_eq!(sql, recursive_sql()?);
        Ok(())
    }

    #[test]
    fn forms55_render_and_cancel() -> Result<()> {
        let (mut sql, mut b) = complex()?;
        let original = sql.clone();
        let c = Catalog::default();
        for width in [320., 660., 1024.] {
            for dark in [true, false] {
                let ctx = egui::Context::default();
                theme::apply_theme(&ctx, dark);
                for mode in [
                    Change::Cte(Some(0)),
                    Change::Item(Some(0)),
                    Change::From,
                    Change::Subquery,
                ] {
                    b.select(4, 0);
                    b.begin(mode, &c)?;
                    assert!(b.pending(&sql));
                    let mut out = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 420.))),
                            ..Default::default()
                        },
                        |ui| {
                            assert!(!b.show(ui, &mut sql, &c));
                        },
                    );
                    out.textures_delta.clear();
                    assert!(out.shapes.iter().all(|v| v.clip_rect.is_finite()));
                    b.select(4, 0);
                    assert!(!b.pending(&sql));
                    assert_eq!(sql, original);
                }
            }
        }
        Ok(())
    }
    #[tokio::test]
    #[ignore = "Oracle XE disposable fixture"]
    async fn oracle_blocks55() -> Result<()> {
        use crate::native_ui::tests::{make_app, oracle_request};
        let (app, _) = make_app();
        let req = oracle_request()?;
        ensure!(
            req.user == "VOAD_QA" && req.host == "127.0.0.1" && req.port == 11548,
            "Fixture only"
        );
        let id = app.sessions.connect(req).await?.session_id;
        let live = app.sessions.get(&id).await?;
        let recursive = recursive_sql()?;
        let rows = live
            .backend
            .execute_statement(select_sql(&recursive).map_err(anyhow::Error::msg)?, 10)
            .await?
            .rows;
        assert_eq!(
            serde_json::json!(rows),
            serde_json::json!([[1, "N"], [2, "N"], [3, "N"]])
        );
        let mut cycle = recursive.replace("DEPTH FIRST", "BREADTH FIRST");
        let mut browser = Browser::default();
        browser.map(&cycle)?;
        browser.begin(Change::Cte(Some(0)), &Catalog::default())?;
        browser.edit.as_mut().unwrap().text =
            "SELECT 1 FROM dual UNION ALL SELECT CASE WHEN n=3 THEN 1 ELSE n+1 END FROM nums"
                .into();
        browser.apply_edit(&mut cycle)?;
        let rows = live
            .backend
            .execute_statement(select_sql(&cycle).map_err(anyhow::Error::msg)?, 10)
            .await?
            .rows;
        assert_eq!(
            serde_json::json!(rows),
            serde_json::json!([[1, "N"], [2, "N"], [3, "N"], [1, "Y"]])
        );
        let c = live.backend.schema_catalog("VOAD_QA").await?;
        let raw = "SELECT a.id FROM voad_release_test a WHERE (a.id IN (SELECT id FROM voad_release_test) OR NOT EXISTS (SELECT 1 FROM voad_release_test d WHERE d.id=a.id)) AND a.id NOT IN (SELECT id FROM voad_release_test WHERE id=0)";
        let mut design = Design::default();
        design.restore_design(super::super::super::import::parse(raw, &c)?, &c)?;
        let generated = design.query(&c)?;
        for text in [raw, generated.as_str()] {
            let rows = live
                .backend
                .execute_statement(select_sql(text).map_err(anyhow::Error::msg)?, 10)
                .await?
                .rows;
            assert_eq!(serde_json::json!(rows), serde_json::json!([[1]]));
        }
        let (mut sql, mut b) = complex()?;
        for expected in [7, 8, 7] {
            let result = live
                .backend
                .execute_statement(select_sql(&sql).map_err(anyhow::Error::msg)?, 500)
                .await?;
            assert_eq!(
                serde_json::json!(result.rows),
                serde_json::json!([[1, expected, 1, 1], [3, 99, 4, 3]])
            );
            if expected == 7 {
                b.select(4, 0);
                add(
                    &mut b,
                    &mut sql,
                    Change::Item(Some(1)),
                    "",
                    "DECODE(a.n, 1, NVL(NULL, 8), 99) fee",
                    "",
                    false,
                )?;
            } else {
                b.history(&mut sql, true);
            }
        }
        Ok(())
    }
}
