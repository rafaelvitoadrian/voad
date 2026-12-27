//! Typed expressions for the visual designer. Table keys refer to instances,
//! so moving a self-join changes the alias without changing the binding.
use super::*;
use serde::{Deserialize, Serialize};
#[path = "query_subquery_import.rs"]
mod subquery_import;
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
    #[serde(default)]
    wrappers: Vec<String>,
    #[serde(default)]
    joins: Vec<InnerJoin>,
    #[serde(default)]
    predicates: Vec<Predicate>,
}
#[derive(Clone, Default, Serialize, Deserialize)]
struct InnerJoin {
    table: String,
    left: String,
    right: String,
}
#[derive(Clone, Default, Serialize, Deserialize)]
struct Predicate {
    source: usize,
    col: String,
    op: String,
    numeric: bool,
    value: String,
}
fn comparison(op: &str, numeric: bool, value: &str) -> Result<String> {
    ensure!(
        OPS.contains(&op) && !matches!(op, "IN" | "NOT IN" | "EXISTS" | "NOT EXISTS"),
        "Choose a comparison."
    );
    if op.ends_with("NULL") {
        return Ok(op.into());
    }
    let rhs = if numeric {
        number(value)?.to_string()
    } else {
        ensure!(
            !value.is_empty() && !value.contains('\0'),
            "Enter a value or use IS NULL."
        );
        crate::db::sql_literal(&value.into())
    };
    Ok(format!("{op} {rhs}"))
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
    pub(super) fn join_or(&mut self, or: bool) {
        self.or = or;
    }
    fn sub(&self) -> bool {
        self.clause != "SELECT"
            && matches!(self.op.as_str(), "IN" | "NOT IN" | "EXISTS" | "NOT EXISTS")
    }
    fn aggregate(&self) -> bool {
        self.functions().any(|f| AGG.contains(&f))
    }
    fn functions(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.func.as_str())
            .chain(self.wrappers.iter().map(String::as_str))
            .filter(|s| !s.is_empty())
    }
    pub(super) fn projection(
        table: String,
        col: String,
        alias: String,
        mut chain: Vec<String>,
        math: Option<(String, String)>,
    ) -> Self {
        let func = chain.pop().unwrap_or_default();
        chain.reverse();
        let (math, num) = math.unwrap_or_default();
        Self {
            table,
            col,
            alias,
            math,
            num,
            func,
            wrappers: chain,
            clause: "SELECT".into(),
            ..Default::default()
        }
    }
    fn inner_table(&self, index: usize) -> Option<&str> {
        if index == 0 {
            Some(&self.source)
        } else {
            self.joins.get(index - 1).map(|j| j.table.as_str())
        }
    }
    fn available(&self, cat: &Catalog) -> bool {
        let has = |table: &str, field: &str| {
            cat.tables
                .get(table)
                .is_some_and(|cols| cols.iter().any(|v| v.name == field))
        };
        cat.owner == self.owner
            && has(&self.source, &self.field)
            && self
                .joins
                .iter()
                .all(|j| has(&self.source, &j.left) && has(&j.table, &j.right))
            && self
                .predicates
                .iter()
                .all(|f| self.inner_table(f.source).is_some_and(|t| has(t, &f.col)))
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
        ensure!(
            !self.wrappers.iter().any(String::is_empty),
            "Choose an outer function."
        );
        ensure!(
            self.wrappers.len() <= 7 && self.functions().filter(|f| AGG.contains(f)).count() <= 1,
            "Use at most eight functions and one aggregate."
        );
        for f in self.functions() {
            ensure!(FN.contains(&f), "Unsupported function.");
            expr = format!("{f}({expr})");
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
            let mut from = table;
            for (k, j) in self.joins.iter().enumerate() {
                ensure!(
                    valid(&j.table) && valid(&j.left) && valid(&j.right),
                    "Choose both join columns."
                );
                let id = k + 3;
                write!(
                    from,
                    " JOIN {}.{} q{id} ON q2.{} = q{id}.{}",
                    sql_identifier(&self.owner),
                    sql_identifier(&j.table),
                    sql_identifier(&j.left),
                    sql_identifier(&j.right)
                )?;
            }
            let mut filters = vec![];
            let select = if op.ends_with("EXISTS") {
                filters.push(format!("{field} = {expr}"));
                format!("{op} (SELECT 1")
            } else {
                format!("{expr} {op} (SELECT {field}")
            };
            for f in &self.predicates {
                ensure!(
                    self.inner_table(f.source).is_some() && valid(&f.col),
                    "Choose the filter source and column."
                );
                filters.push(format!(
                    "q{}.{} {}",
                    f.source + 2,
                    sql_identifier(&f.col),
                    comparison(&f.op, f.numeric, &f.value)?
                ));
            }
            let tail = if filters.is_empty() {
                String::new()
            } else {
                format!(" WHERE {}", filters.join(" AND "))
            };
            return Ok(format!("{select} FROM {from}{tail})"));
        }
        Ok(format!(
            "{expr} {}",
            comparison(op, self.numeric, &self.value)?
        ))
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
fn inner_editor(ui: &mut egui::Ui, t: &mut Term, c: &Catalog) {
    let columns = |name: &str| {
        c.tables
            .get(name)
            .into_iter()
            .flatten()
            .map(|col| col.name.as_str())
    };
    let mut remove = None;
    for (i, j) in t.joins.iter_mut().enumerate() {
        ui.push_id(("join", i), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("Join q{}", i + 3));
                if pick(
                    ui,
                    "Table",
                    &mut j.table,
                    c.tables.keys().map(String::as_str),
                ) {
                    j.right.clear();
                    for f in &mut t.predicates {
                        if f.source == i + 1 {
                            f.col.clear();
                        }
                    }
                }
                ui.label("on q2");
                pick(ui, "Left column", &mut j.left, columns(&t.source));
                ui.label("=");
                pick(ui, "Right column", &mut j.right, columns(&j.table));
                if ui.small_button("Remove join").clicked() {
                    remove = Some(i);
                }
            })
        });
    }
    if let Some(i) = remove {
        t.joins.remove(i);
        for f in &mut t.predicates {
            if f.source == i + 1 {
                f.source = 0;
                f.col.clear();
            } else if f.source > i + 1 {
                f.source -= 1;
            }
        }
    }
    let sources = std::iter::once(&t.source)
        .chain(t.joins.iter().map(|j| &j.table))
        .collect::<Vec<_>>();
    remove = None;
    for (i, f) in t.predicates.iter_mut().enumerate() {
        ui.push_id(("filter", i), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(if i == 0 { "Filter" } else { "And" });
                egui::ComboBox::from_id_salt("source")
                    .selected_text(format!("q{}", f.source.saturating_add(2)))
                    .show_ui(ui, |ui| {
                        for (n, tab) in sources.iter().enumerate() {
                            if ui
                                .selectable_value(&mut f.source, n, format!("q{} · {tab}", n + 2))
                                .changed()
                            {
                                f.col.clear();
                            }
                        }
                    });
                if let Some(tab) = sources.get(f.source) {
                    pick(ui, "Column", &mut f.col, columns(tab));
                }
                pick(
                    ui,
                    "Operator",
                    &mut f.op,
                    OPS.iter().copied().take_while(|s| *s != "IN"),
                );
                if !f.op.ends_with("NULL") {
                    ui.checkbox(&mut f.numeric, "Number");
                    ui.add(
                        theme::text_field(&mut f.value)
                            .desired_width(115.)
                            .hint_text("Value"),
                    );
                }
                if ui.small_button("Remove filter").clicked() {
                    remove = Some(i);
                }
            })
        });
    }
    if let Some(i) = remove {
        t.predicates.remove(i);
    }
    ui.horizontal_wrapped(|ui| {
        ui.weak(format!("q2 · {}", t.source));
        if ui.button("+ Join").clicked() {
            t.joins.push(InnerJoin::default());
        }
        if ui.button("+ Filter").clicked() {
            t.predicates.push(Predicate {
                op: "=".into(),
                ..Default::default()
            });
        }
    });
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
                let mut remove = None;
                for (i, f) in t.wrappers.iter_mut().enumerate() {
                    ui.push_id(("wrap", i), |ui| {
                        ui.label("then");
                        pick(ui, "Function", f, FN.iter().skip(1).copied());
                        if ui
                            .small_button("×")
                            .on_hover_text("Remove outer function")
                            .clicked()
                        {
                            remove = Some(i);
                        }
                    });
                }
                if let Some(i) = remove {
                    t.wrappers.remove(i);
                }
                if !t.func.is_empty()
                    && t.wrappers.len() < 7
                    && ui.small_button("+ Function").clicked()
                {
                    t.wrappers.push(String::new());
                }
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
                            t.joins.clear();
                            t.predicates.clear();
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
                                t.joins.clear();
                                t.predicates.clear();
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
            if t.sub()
                && let Some(cat) = if t.owner == c.owner {
                    Some(c)
                } else {
                    self.catalog.as_ref().filter(|v| v.owner == t.owner)
                }
                && cat.tables.contains_key(&t.source)
            {
                inner_editor(ui, t, cat);
            }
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
                .is_some_and(|cat| t.available(cat));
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
    fn joins_and_filters54() -> Result<()> {
        let mut d = design();
        let c = |owner: &str, names: &[&str]| {
            let mut cat = Catalog {
                owner: owner.into(),
                ..Default::default()
            };
            for name in names {
                cat.tables.insert(
                    (*name).into(),
                    vec![crate::db::catalog::Column {
                        name: "ID".into(),
                        data_type: "NUMBER".into(),
                        primary: true,
                    }],
                );
            }
            cat
        };
        let outer = c("HR", &["VOAD_RELEASE_TEST"]);
        let inner = c("VOAD_LIMITED", &["QB_PARENT", "Other"]);
        let t = &mut d.expr.terms[1];
        t.joins.push(InnerJoin {
            table: "Other".into(),
            left: "ID".into(),
            right: "ID".into(),
        });
        t.predicates.push(Predicate {
            source: 1,
            col: "ID".into(),
            op: "=".into(),
            value: "O'Neil".into(),
            numeric: false,
        });
        assert!(t.available(&inner));
        assert!(!t.available(&outer));
        let sql = d.query(&outer)?;
        assert!(sql.contains(r#"JOIN "VOAD_LIMITED"."Other" q3 ON q2."ID" = q3."ID" WHERE q2."ID" = t1."ID" AND q3."ID" = 'O''Neil'"#),"{sql}");
        for op in ["IN", "NOT IN", "EXISTS", "NOT EXISTS"] {
            d.expr.terms[1].op = op.into();
            let generated = d.query(&outer)?;
            let mut restored = Design::default();
            restored.restore_design(super::super::import::parse(&generated, &outer)?, &outer)?;
            assert_eq!(restored.query(&outer)?, generated);
        }
        d.expr.terms[1].op = "EXISTS".into();
        let data = serde_json::to_string(&d.saved())?;
        d.restore_design(serde_json::from_str(&data)?, &outer)?;
        assert_eq!(sql, d.query(&outer)?);
        d.expr.terms[1].predicates[0].op = "= 1 OR 1=".into();
        assert!(d.query(&outer).is_err());
        d.expr.terms[1].predicates[0].op = "IS NULL".into();
        d.expr.terms[1].joins.clear();
        assert!(d.query(&outer).is_err());
        Ok(())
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
        d.expr.terms[0].func = "ABS".into();
        d.expr.terms[0].wrappers = vec!["ROUND".into(), "TRUNC".into()];
        d.expr.terms[1].joins.push(InnerJoin {
            table: "QB_PARENT".into(),
            left: "ID".into(),
            right: "ID".into(),
        });
        d.expr.terms[1].predicates.push(Predicate {
            source: 1,
            col: "ID".into(),
            op: "=".into(),
            numeric: true,
            value: "1".into(),
        });
        ensure!(d.expr.terms[1].available(&inner), "Missing inner columns");
        for (op, count) in [("IN", 1), ("NOT IN", 0), ("EXISTS", 1), ("NOT EXISTS", 0)] {
            d.expr.terms[1].op = op.into();
            let sql = d.query(&c)?;
            let mut restored = Design::default();
            restored.restore_design(super::super::import::parse(&sql, &c)?, &c)?;
            assert_eq!(restored.query(&c)?, sql);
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
