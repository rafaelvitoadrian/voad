//! Typed expressions for the visual designer. Table keys refer to instances,
//! so moving a self-join changes the alias without changing the binding.
use super::*;
use serde::{Deserialize, Serialize};
const FN: &[&str] = &[
    "", "UPPER", "LOWER", "INITCAP", "TRIM", "LENGTH", "ABS", "ROUND", "TRUNC", "CEIL", "FLOOR",
    "COUNT", "SUM", "AVG", "MIN", "MAX",
];
const OPS: &[&str] = &[
    "=",
    "<>",
    "<",
    "<=",
    ">",
    ">=",
    "LIKE",
    "IS NULL",
    "IS NOT NULL",
    "IN",
    "NOT IN",
    "EXISTS",
    "NOT EXISTS",
];
const MATH: &[&str] = &["", "+", "-", "*", "/"];
#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct Term {
    pub(super) table: String,
    col: String,
    clause: String,
    func: String,
    math: String,
    num: String,
    alias: String,
    or: bool,
    op: String,
    value: String,
    numeric: bool,
    owner: String,
    source: String,
    field: String,
}
fn valid(s: &str) -> bool {
    !s.is_empty() && s.len() <= 128 && !s.chars().any(char::is_control)
}
fn number(s: &str) -> Result<&str> {
    let s = s.trim();
    ensure!(
        s.parse::<f64>().is_ok_and(f64::is_finite)
            && s.bytes().all(|c| b"-+0123456789.eE".contains(&c)),
        "Enter a finite number."
    );
    Ok(s)
}
impl Term {
    fn sub(&self) -> bool {
        self.clause != "SELECT"
            && matches!(self.op.as_str(), "IN" | "NOT IN" | "EXISTS" | "NOT EXISTS")
    }
    fn aggregate(&self) -> bool {
        !self.func.is_empty() && AGG.contains(&self.func.as_str())
    }
    pub(super) fn sql(&self, tables: &[QueryTable], c: &Catalog) -> Result<String> {
        let Some(i) = tables.iter().position(|t| t.key() == self.table) else {
            anyhow::bail!("Choose a table.")
        };
        ensure!(
            c.tables
                .get(&tables[i].name)
                .is_some_and(|cols| cols.iter().any(|v| v.name == self.col)),
            "Choose a column."
        );
        ensure!(
            FN.contains(&self.func.as_str()) && MATH.contains(&self.math.as_str()),
            "Unknown function or operator."
        );
        let mut expr = reference(i, &self.col);
        if !self.func.is_empty() {
            expr = format!("{}({expr})", self.func);
        }
        if !self.math.is_empty() {
            let n = number(&self.num)?;
            ensure!(
                self.math != "/" || n.parse::<f64>()? != 0.,
                "Cannot divide by zero."
            );
            expr = format!("({expr} {} {n})", self.math);
        }
        if self.clause == "SELECT" {
            ensure!(
                self.alias.trim().is_empty() || valid(self.alias.trim()),
                "Choose a valid alias."
            );
            return Ok(expr);
        }
        ensure!(
            matches!(self.clause.as_str(), "WHERE" | "HAVING") && OPS.contains(&self.op.as_str()),
            "Choose a condition."
        );
        ensure!(
            self.clause != "WHERE" || !self.aggregate(),
            "Use HAVING for aggregates."
        );
        let op = &self.op;
        if self.sub() {
            ensure!(
                [&self.owner, &self.source, &self.field]
                    .iter()
                    .all(|v| valid(v)),
                "Choose the subquery schema, table and column."
            );
            let table = format!(
                "{}.{} q2",
                sql_identifier(&self.owner),
                sql_identifier(&self.source)
            );
            let field = format!("q2.{}", sql_identifier(&self.field));
            if op.ends_with("EXISTS") {
                return Ok(format!(
                    "{op} (SELECT 1 FROM {table} WHERE {field} = {expr})"
                ));
            }
            return Ok(format!("{expr} {op} (SELECT {field} FROM {table})"));
        }
        if op.ends_with("NULL") {
            return Ok(format!("{expr} {op}"));
        }
        let rhs = if self.numeric {
            number(&self.value)?.to_string()
        } else {
            ensure!(
                !self.value.is_empty() && !self.value.contains('\0'),
                "Enter a value or use IS NULL."
            );
            crate::db::sql_literal(&self.value.clone().into())
        };
        Ok(format!("{expr} {op} {rhs}"))
    }
}
pub(super) fn combine(current: &mut String, or: bool, new: String) {
    *current = if current.is_empty() {
        new
    } else {
        format!("({current}) {} ({new})", if or { "OR" } else { "AND" })
    };
}
#[derive(Default)]
pub(super) struct Editor {
    pub(super) terms: Vec<Term>,
    draft: Option<(usize, Term)>,
    pub(super) request: Option<String>,
    pub(super) owners: Vec<String>,
    pub(super) load: Task<Catalog>,
    catalog: Option<Catalog>,
}
fn pick<'a>(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    list: impl IntoIterator<Item = &'a str>,
) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt(("expr", label))
        .selected_text(if value.is_empty() {
            label
        } else {
            value.as_str()
        })
        .show_ui(ui, |ui| {
            for v in list {
                if ui
                    .selectable_label(value == v, if v.is_empty() { "None" } else { v })
                    .clicked()
                    && v != value
                {
                    *value = v.to_owned();
                    changed = true;
                }
            }
        });
    changed
}
impl Editor {
    pub(super) fn pending(&self) -> bool {
        self.draft.is_some()
    }
    pub(super) fn build<'a>(
        &'a self,
        tables: &[QueryTable],
        c: &Catalog,
        aliases: &mut BTreeSet<&'a str>,
        plain: &mut Vec<String>,
        agg: &mut bool,
        filters: &mut [String; 2],
    ) -> Result<Vec<String>> {
        let mut fields = vec![];
        for term in &self.terms {
            let mut sql = term.sql(tables, c)?;
            if term.clause == "SELECT" {
                if term.aggregate() {
                    *agg = true
                } else {
                    plain.push(sql.clone());
                }
                let alias = term.alias.trim();
                if !alias.is_empty() {
                    ensure!(aliases.insert(alias), "Duplicate column alias.");
                    write!(sql, " AS {}", sql_identifier(alias))?;
                }
                fields.push(sql);
            } else {
                combine(
                    &mut filters[usize::from(term.clause == "HAVING")],
                    term.or,
                    sql,
                );
            }
        }
        Ok(fields)
    }
    pub(super) fn render(&mut self, ui: &mut egui::Ui, tables: &[QueryTable], c: &Catalog) {
        if tables.is_empty() && self.draft.is_none() && self.terms.is_empty() {
            return;
        }
        let mut remove = None;
        ui.add_enabled_ui(self.draft.is_none(), |ui| {
            if ui
                .add_enabled(!tables.is_empty(), egui::Button::new("Add expression…"))
                .clicked()
            {
                self.draft = Some((
                    self.terms.len(),
                    Term {
                        table: tables[0].key().into(),
                        clause: "SELECT".into(),
                        op: "=".into(),
                        owner: c.owner.clone(),
                        ..Default::default()
                    },
                ));
            }
            for (i, t) in self.terms.iter().enumerate() {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(&t.clause);
                    if t.clause != "SELECT" {
                        ui.label(if t.or { "OR" } else { "AND" });
                    }
                    ui.monospace(t.sql(tables, c).unwrap_or_else(|e| e.to_string()));
                    if t.clause == "SELECT" && !t.alias.is_empty() {
                        ui.label(format!("AS {}", t.alias));
                    }
                    if ui.button("Edit").clicked() {
                        self.draft = Some((i, t.clone()));
                    }
                    if ui.button("Remove").clicked() {
                        remove = Some(i);
                    }
                });
            }
        });
        if let Some(i) = remove {
            self.terms.remove(i);
        }
        let Some((index, t)) = &mut self.draft else {
            return;
        };
        let mut done = false;
        ui.group(|ui| {
            ui.horizontal_wrapped(|ui| {
                pick(ui, "Clause", &mut t.clause, ["SELECT", "WHERE", "HAVING"]);
                if t.clause != "SELECT" {
                    ui.selectable_value(&mut t.or, false, "AND");
                    ui.selectable_value(&mut t.or, true, "OR");
                }
                if pick(
                    ui,
                    "Table",
                    &mut t.table,
                    tables.iter().map(QueryTable::key),
                ) {
                    t.col.clear();
                }
                if let Some(cols) = tables
                    .iter()
                    .find(|v| v.key() == t.table)
                    .and_then(|v| c.tables.get(&v.name))
                {
                    pick(
                        ui,
                        "Column",
                        &mut t.col,
                        cols.iter().map(|v| v.name.as_str()),
                    );
                }
                pick(ui, "Function", &mut t.func, FN.iter().copied());
                pick(ui, "Calculate", &mut t.math, MATH.iter().copied());
                if !t.math.is_empty() {
                    ui.add(theme::text_field(&mut t.num).hint_text("Number"));
                }
                if t.clause == "SELECT" {
                    ui.add(theme::text_field(&mut t.alias).hint_text("Column alias"));
                } else {
                    pick(ui, "Condition", &mut t.op, OPS.iter().copied());
                    if t.sub() {
                        if pick(
                            ui,
                            "Schema",
                            &mut t.owner,
                            self.owners.iter().map(String::as_str),
                        ) {
                            t.source.clear();
                            t.field.clear();
                            self.catalog = None;
                            self.load = Default::default();
                            self.request = (t.owner != c.owner).then(|| t.owner.clone());
                        }
                        if t.owner != c.owner
                            && ui
                                .add_enabled(!self.load.running(), egui::Button::new("Load tables"))
                                .clicked()
                        {
                            self.catalog = None;
                            self.request = Some(t.owner.clone());
                        }
                        if let Some(cat) = self.load.poll(ui)
                            && cat.owner == t.owner
                        {
                            self.catalog = Some(cat);
                        }
                        let catalog = if t.owner == c.owner {
                            Some(c)
                        } else {
                            self.catalog.as_ref().filter(|v| v.owner == t.owner)
                        };
                        if let Some(cat) = catalog {
                            if cat.tables.is_empty() {
                                ui.weak("No accessible tables.");
                            }
                            if pick(
                                ui,
                                "Inner table",
                                &mut t.source,
                                cat.tables.keys().map(String::as_str),
                            ) {
                                t.field.clear();
                            }
                            if let Some(cols) = cat.tables.get(&t.source) {
                                pick(
                                    ui,
                                    "Inner column",
                                    &mut t.field,
                                    cols.iter().map(|v| v.name.as_str()),
                                );
                            }
                        }
                    } else if !t.op.ends_with("NULL") {
                        ui.checkbox(&mut t.numeric, "Number");
                        ui.add(theme::text_field(&mut t.value).hint_text("Value"));
                    }
                }
            });
            let sql = t.sql(tables, c);
            match &sql {
                Ok(text) => {
                    ui.monospace(text);
                }
                Err(e) => {
                    ui.weak(e.to_string());
                }
            }
            let loaded = !t.sub()
                || if t.owner == c.owner {
                    Some(c)
                } else {
                    self.catalog.as_ref().filter(|v| v.owner == t.owner)
                }
                .and_then(|v| v.tables.get(&t.source))
                .is_some_and(|cols| cols.iter().any(|k| k.name == t.field));
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(sql.is_ok() && loaded, egui::Button::new("Apply"))
                    .clicked()
                {
                    if *index == self.terms.len() {
                        self.terms.push(t.clone());
                    } else {
                        self.terms[*index] = t.clone();
                    }
                    done = true;
                }
                done |= ui.button("Cancel").clicked();
            });
        });
        if done {
            self.draft = None;
            self.load = Default::default();
            self.request = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn design() -> Design {
        let mut d = Design {
            tables: vec![QueryTable {
                name: "VOAD_RELEASE_TEST".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let base = Term {
            table: "VOAD_RELEASE_TEST".into(),
            col: "ID".into(),
            ..Default::default()
        };
        d.expr.terms = vec![
            Term {
                clause: "SELECT".into(),
                math: "+".into(),
                num: "41".into(),
                alias: "RESULT".into(),
                ..base.clone()
            },
            Term {
                clause: "WHERE".into(),
                op: "EXISTS".into(),
                owner: "VOAD_LIMITED".into(),
                source: "QB_PARENT".into(),
                field: "ID".into(),
                ..base
            },
        ];
        d
    }
    #[test]
    fn expression52_edit_cancel_apply_remove() {
        let ctx = egui::Context::default();
        let mut c = Catalog::default();
        c.tables.insert(
            "VOAD_RELEASE_TEST".into(),
            vec![crate::db::catalog::Column {
                name: "ID".into(),
                data_type: "NUMBER".into(),
                primary: true,
            }],
        );
        for dark in [false, true] {
            theme::apply_theme(&ctx, dark);
            let mut d = design();
            d.expr.terms.truncate(1);
            let frame = |d: &mut Design, events| {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        events,
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(680., 480.))),
                        ..Default::default()
                    },
                    |ui| {
                        d.expr.render(ui, &d.tables, &c);
                    },
                );
                out.textures_delta.clear();
                out
            };
            let click = |d: &mut Design, label: &str| {
                let pos = frame(d, vec![])
                    .shapes
                    .into_iter()
                    .find_map(|s| match s.shape {
                        egui::Shape::Text(t) if t.galley.text() == label => {
                            Some(t.visual_bounding_rect().center())
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("Missing {label}"));
                frame(d, vec![egui::Event::PointerMoved(pos)]);
                for pressed in [true, false] {
                    frame(
                        d,
                        vec![egui::Event::PointerButton {
                            pos,
                            pressed,
                            button: egui::PointerButton::Primary,
                            modifiers: egui::Modifiers::NONE,
                        }],
                    );
                }
            };
            click(&mut d, "Edit");
            assert!(d.query_pending());
            d.expr.draft.as_mut().unwrap().1.num = "7".into();
            click(&mut d, "Cancel");
            assert_eq!(d.expr.terms[0].num, "41");
            click(&mut d, "Edit");
            d.expr.draft.as_mut().unwrap().1.num = "8".into();
            click(&mut d, "Apply");
            assert_eq!(d.expr.terms[0].num, "8");
            click(&mut d, "Remove");
            assert!(d.expr.terms.is_empty());
        }
    }
    #[test]
    fn expression52_roundtrip() -> Result<()> {
        let mut d = design();
        let mut c = Catalog {
            owner: "VOAD_QA".into(),
            ..Default::default()
        };
        c.tables.insert(
            d.tables[0].name.clone(),
            vec![crate::db::catalog::Column {
                name: "ID".into(),
                data_type: "NUMBER".into(),
                primary: true,
            }],
        );
        d.where_clause = "1=0 OR 1=1".into();
        let mut copy = Design::default();
        copy.restore_design(
            serde_json::from_str(&serde_json::to_string(&d.saved())?)?,
            &c,
        )?;
        assert_eq!(copy.query(&c)?, d.query(&c)?);
        assert!(copy.query(&c)?.contains("(1=0 OR 1=1) AND (EXISTS"));
        d.expr.terms[1].op = "=".into();
        d.expr.terms[1].value = "O'Reilly".into();
        assert!(d.query(&c)?.contains("'O''Reilly'"));
        d.expr.terms[0].num = "0; DROP".into();
        assert!(d.query(&c).is_err());
        d.expr.terms[0].math = "/".into();
        d.expr.terms[0].num = "0".into();
        assert!(d.query(&c).is_err());
        copy.tables.clear();
        assert!(copy.query(&c).is_err());
        Ok(())
    }
    #[tokio::test]
    #[ignore = "Temporary XE 52 only"]
    async fn oracle_expr52() -> Result<()> {
        let (app, _) = crate::native_ui::tests::make_app();
        let req = crate::native_ui::tests::oracle_request()?;
        ensure!(
            req.host == "127.0.0.1" && req.port == 11548 && req.user == "VOAD_QA",
            "Local fixture only"
        );
        let id = app.sessions.connect(req).await?.session_id;
        let live = app.sessions.get(&id).await?;
        let db = live.backend.as_ref();
        let c = db.schema_catalog("VOAD_QA").await?;
        let inner = db.schema_catalog("VOAD_LIMITED").await?;
        assert_eq!(inner.tables["QB_PARENT"][0].name, "ID");
        let mut d = design();
        for (op, count) in [("IN", 1), ("NOT IN", 0), ("EXISTS", 1), ("NOT EXISTS", 0)] {
            d.expr.terms[1].op = op.into();
            let sql = d.query(&c)?;
            let result = db
                .execute_statement(select_sql(&sql).map_err(anyhow::Error::msg)?, 500)
                .await?;
            assert_eq!(result.rows.len(), count);
            if count > 0 {
                assert_eq!(result.rows[0][0], 42);
            }
        }
        Ok(())
    }
}
