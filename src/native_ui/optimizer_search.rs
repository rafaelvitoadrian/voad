use super::*;
use crate::voad_icons;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

// Restrict targeted hints to simple aliases in the outer SELECT block.
// Do not interpolate arbitrary SQL tokens into hint comments.
fn aliases(sql: &str) -> Vec<String> {
    let mut depth = 0usize;
    let mut outer = Vec::new();
    for tok in crate::sql_engine::code_tokens(sql) {
        let t = tok.as_str();
        match t {
            "(" => {
                if depth == 0 {
                    outer.push("(".into());
                }
                depth += 1;
            }
            ")" => depth = depth.saturating_sub(1),
            _ if depth == 0 && !t.starts_with("--") && !t.starts_with("/*") => {
                let word = t.to_ascii_uppercase();
                if matches!(
                    word.as_str(),
                    "UNION"
                        | "INTERSECT"
                        | "MINUS"
                        | "WHERE"
                        | "GROUP"
                        | "ORDER"
                        | "CONNECT"
                        | "MODEL"
                        | "FETCH"
                ) {
                    break;
                }
                outer.push(word);
            }
            _ => {}
        }
    }
    let mut names = vec![];
    let valid = |t: &str| {
        t.len() <= 128
            && t.starts_with(|c: char| c.is_ascii_alphabetic())
            && t.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_$#".contains(&b))
    };
    for (i, s) in outer.iter().enumerate() {
        if s != "FROM" && s != "JOIN" {
            continue;
        }
        let mut pos = i + 1;
        if outer.get(pos + 1).is_some_and(|v| v == ".") {
            pos += 2;
        }
        let Some(table) = outer.get(pos).filter(|v| valid(v)) else {
            continue;
        };
        let alias = match outer.get(pos + 1) {
            Some(next)
                if matches!(
                    next.as_str(),
                    "ON" | "JOIN"
                        | "INNER"
                        | "LEFT"
                        | "RIGHT"
                        | "FULL"
                        | "CROSS"
                        | "NATURAL"
                        | "USING"
                        | ","
                ) =>
            {
                table
            }
            Some(next) if valid(next) => next,
            None => table,
            _ => continue,
        };
        if !names.contains(alias) {
            names.push(alias.clone());
        }
    }
    names
}
// Only replace an entire, single outer predicate. Never scan inside literals,
// hints, joins, subqueries or PL/SQL, and never duplicate a function or bind.
fn predicate_alternative(sql: &str) -> Option<(String, String)> {
    let mut depth = 0usize;
    let mut start = None;
    let mut end = None;
    for tok in crate::sql_engine::code_tokens(sql) {
        let t = tok.as_str();
        if t == "(" {
            depth += 1;
        }
        if t == ")" {
            depth = depth.checked_sub(1)?;
        }
        if depth != 0 {
            continue;
        }
        match t.to_ascii_uppercase().as_str() {
            "WHERE" => {
                if start.is_some() {
                    return None;
                }
                start = Some(tok.end());
            }
            "GROUP" | "ORDER" | "FETCH" | "OFFSET" | "HAVING" | ";" if start.is_some() => {
                end = Some(tok.start());
                break;
            }
            "UNION" | "MINUS" | "INTERSECT" | "CONNECT" | "MODEL" => return None,
            _ => {}
        }
    }
    let start = start?;
    let end = end.unwrap_or(sql.len());
    let raw = sql[start..end].trim();
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
        r"(?ix)\A([a-z][a-z0-9_$]*(?:\.[a-z][a-z0-9_$]*)?)\s*(?:=\s*(-?[0-9]+)\s+or\s+([a-z][a-z0-9_$.]*)\s*=\s*(-?[0-9]+)|\s+in\s*\(\s*(-?[0-9]+(?:\s*,\s*-?[0-9]+){1,7})\s*\)|\s+between\s+(-?[0-9]+)\s+and\s+(-?[0-9]+)|>=\s*(-?[0-9]+)\s+and\s+([a-z][a-z0-9_$.]*)\s*<=\s*(-?[0-9]+)|\s+not\s+in\s*\(\s*(-?[0-9]+(?:\s*,\s*-?[0-9]+){1,7})\s*\)|\s+not\s+between\s+(-?[0-9]+)\s+and\s+(-?[0-9]+)|<>\s*(-?[0-9]+)\s+and\s+([a-z][a-z0-9_$.]*)\s*<>\s*(-?[0-9]+)|<\s*(-?[0-9]+)\s+or\s+([a-z][a-z0-9_$.]*)\s*>\s*(-?[0-9]+))\z"
    ).expect("predicate grammar")
    });
    let m = RE.captures(raw)?;
    let col = &m[1];
    if [
        "ROWNUM",
        "SYSDATE",
        "SYSTIMESTAMP",
        "CURRENT_DATE",
        "LEVEL",
        "USER",
        "NEXTVAL",
        "CURRVAL",
    ]
    .contains(&col.rsplit('.').next()?.to_ascii_uppercase().as_str())
    {
        return None;
    }
    let (label, alt) = if let Some(other) = m.get(3) {
        if !other.as_str().eq_ignore_ascii_case(col) {
            return None;
        }
        ("OR to IN", format!("{col} IN ({}, {})", &m[2], &m[4]))
    } else if let Some(values) = m.get(5) {
        let list = values
            .as_str()
            .split(',')
            .map(|v| format!("{col} = {}", v.trim()))
            .collect::<Vec<_>>();
        ("IN to OR", format!("({})", list.join(" OR ")))
    } else if let Some(lo) = m.get(6) {
        (
            "BETWEEN to range",
            format!("({col} >= {} AND {col} <= {})", lo.as_str(), &m[7]),
        )
    } else if let Some(values) = m.get(11) {
        let terms = values
            .as_str()
            .split(',')
            .map(|v| format!("{col} <> {}", v.trim()))
            .collect::<Vec<_>>();
        ("NOT IN to AND", format!("({})", terms.join(" AND ")))
    } else if let Some(lo) = m.get(12) {
        (
            "NOT BETWEEN to outside range",
            format!("({col} < {} OR {col} > {})", lo.as_str(), &m[13]),
        )
    } else if let Some(x) = m.get(14) {
        if !m[15].eq_ignore_ascii_case(col) {
            return None;
        }
        (
            "AND to NOT IN",
            format!("{col} NOT IN ({}, {})", x.as_str(), &m[16]),
        )
    } else if let Some(x) = m.get(17) {
        if !m[18].eq_ignore_ascii_case(col) {
            return None;
        }
        (
            "Outside range to NOT BETWEEN",
            format!("{col} NOT BETWEEN {} AND {}", x.as_str(), &m[19]),
        )
    } else {
        if !m[9].eq_ignore_ascii_case(col) {
            return None;
        }
        (
            "Range to BETWEEN",
            format!("{col} BETWEEN {} AND {}", &m[8], &m[10]),
        )
    };
    let mut candidate = sql.to_string();
    let at = start + sql[start..end].find(raw)?;
    candidate.replace_range(at..at + raw.len(), &alt);
    Some((label.into(), candidate))
}
pub(super) fn candidates(sql: &str, limit: usize) -> Vec<(String, String)> {
    let Some(template) = hinted(sql, "ALL_ROWS") else {
        return vec![];
    };
    let Some(idx) = template
        .find("/*+ ALL_ROWS */")
        .filter(|_| !sql.contains("/*+ ALL_ROWS */"))
    else {
        return vec![];
    };
    let mut hints = vec![
        "ALL_ROWS".to_string(),
        "FIRST_ROWS(10)".into(),
        "NO_PARALLEL".into(),
        "NO_QUERY_TRANSFORMATION".into(),
    ];
    let names = aliases(sql);
    if names.len() >= 2 {
        for pair in names.windows(2).take(4) {
            for (first, second) in [(&pair[0], &pair[1]), (&pair[1], &pair[0])] {
                for method in ["USE_HASH", "USE_NL", "USE_MERGE"] {
                    hints.push(format!("LEADING({first} {second}) {method}({second})"));
                }
            }
        }
    }
    for hint in [
        "FIRST_ROWS(1)",
        "FIRST_ROWS(100)",
        "FIRST_ROWS(1000)",
        "NO_MERGE",
        "NO_UNNEST",
        "NO_EXPAND",
        "USE_CONCAT",
        "ORDERED",
        "NO_RESULT_CACHE",
        "NO_INDEX_FFS",
    ] {
        hints.push(hint.into());
    }
    for goal in ["ALL_ROWS", "FIRST_ROWS(10)", "FIRST_ROWS(100)"] {
        for rule in [
            "NO_PARALLEL",
            "NO_QUERY_TRANSFORMATION",
            "NO_MERGE",
            "NO_EXPAND",
            "NO_UNNEST",
            "ORDERED",
        ] {
            hints.push(format!("{goal} {rule}"));
        }
    }
    predicate_alternative(sql)
        .into_iter()
        .chain(hints.into_iter().map(|hint| {
            let mut query = template.clone();
            query.replace_range(idx + 4..idx + 12, &hint);
            (hint, query)
        }))
        .take(limit.min(48))
        .collect()
}
pub(super) struct Estimate {
    label: String,
    sql: String,
    cost: Option<i64>,
    summary: String,
}
pub(super) async fn estimate(
    db: &dyn crate::db::OracleBackend,
    items: Vec<(String, String)>,
    stop: Arc<AtomicBool>,
) -> Result<Vec<Estimate>, String> {
    let mut rows = vec![];
    for (label, sql) in items {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let (cost, summary) = match db
            .explain_plan(super::super::menu_tools::select_sql(&sql)?)
            .await
        {
            Ok(plan) => (
                plan.nodes.iter().min_by_key(|n| n.id).map(|n| n.cost),
                plan.nodes
                    .iter()
                    .take(6)
                    .map(|n| {
                        format!("{} {} {}", n.operation, n.options, n.object_name)
                            .trim()
                            .to_string()
                    })
                    .collect::<Vec<_>>()
                    .join(" → "),
            ),
            Err(e) => (None, e.to_string()),
        };
        rows.push(Estimate {
            label,
            sql,
            cost,
            summary,
        });
    }
    rows.sort_by_key(|r| r.cost.unwrap_or(i64::MAX));
    Ok(rows)
}
#[derive(Default)]
pub(super) struct Search {
    pub(super) limit: usize,
    pub(super) task: super::super::menu_tools::Task<Vec<Estimate>>,
    rows: Vec<Estimate>,
    stop: Arc<AtomicBool>,
}
impl Drop for Search {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
impl Search {
    pub(super) fn running(&self) -> bool {
        self.task.running()
    }
    pub(super) fn render(
        &mut self,
        ui: &mut egui::Ui,
        sql: &str,
        enabled: bool,
        saved: &mut Vec<String>,
        candidate: &mut String,
    ) -> (bool, Option<Arc<AtomicBool>>) {
        let mut start = None;
        let mut changed = false;
        if self.limit == 0 {
            self.limit = 12
        }
        if let Some(done) = self.task.poll(ui) {
            self.rows = done;
        }
        ui.horizontal_wrapped(|ui| {
            if self.task.running() {
                if ui.button("Stop after current plan").clicked() {
                    self.stop.store(true, Ordering::Relaxed);
                }
                return;
            }
            ui.label("Alternatives");
            ui.add(egui::DragValue::new(&mut self.limit).range(1..=48));
            if ui
                .add_enabled(
                    enabled,
                    egui::Button::image_and_text(
                        voad_icons::img(ui, voad_icons::FIND_PLANS, 16.),
                        "Find plans",
                    ),
                )
                .on_hover_text(
                    "Explain the original, predicate rewrites and candidate hints. Does not fetch query results.",
                )
                .clicked()
            {
                self.rows.clear();
                self.stop = Arc::default();
                start = Some(self.stop.clone());
            }
            if !self.rows.is_empty() && ui.button("Clear search").clicked() {
                self.rows.clear();
            }
        });
        if !self.rows.is_empty() {
            ui.weak("Sorted by estimated cost. Oracle may ignore hints. Benchmark saved alternatives to compare actual samples.");
            egui::ScrollArea::both()
                .id_salt("plan-results")
                .max_height(ui.spacing().interact_size.y * 6.)
                .show(ui, |ui| {
                    egui::Grid::new("plan-candidates")
                        .striped(true)
                        .show(ui, |ui| {
                            for r in &self.rows {
                                ui.label(r.cost.map_or_else(|| "—".into(), |n| n.to_string()));
                                if ui
                                    .selectable_label(*candidate == r.sql, &r.label)
                                    .on_hover_text(&r.sql)
                                    .clicked()
                                {
                                    candidate.clone_from(&r.sql);
                                    changed = true;
                                }
                                if ui
                                    .add_enabled(
                                        r.cost.is_some() && r.sql != sql && !saved.contains(&r.sql),
                                        egui::Button::new("Keep"),
                                    )
                                    .clicked()
                                {
                                    saved.push(r.sql.clone());
                                    changed = true;
                                }
                                ui.label(&r.summary);
                                ui.end_row();
                            }
                        });
                });
        }
        (changed, start)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn predicate54_only_rewrites_complete_outer_ranges() {
        for (a, b) in [
            ("t.id=1 OR T.ID=-2", "t.id IN (1, -2)"),
            ("id in (1,2, 3)", "(id = 1 OR id = 2 OR id = 3)"),
            ("id between 1 and 8", "(id >= 1 AND id <= 8)"),
            ("id not in (1,-2,3)", "(id <> 1 AND id <> -2 AND id <> 3)"),
            ("id NOT BETWEEN 2 AND 5", "(id < 2 OR id > 5)"),
            ("id<>1 and id<>2", "id NOT IN (1, 2)"),
            ("id<3 OR id>7", "id NOT BETWEEN 3 AND 7"),
            ("id>=-7 and id<=0", "id BETWEEN -7 AND 0"),
        ] {
            let sql = format!("select 'where' from emp t where {a} order by id;");
            let v = candidates(&sql, 1);
            assert_eq!(
                v[0].1,
                format!("select 'where' from emp t where {b} order by id;")
            );
        }
        for bad in [
            "x=1 or y=2",
            "id not in (1,NULL)",
            "a<>1 AND b<>4",
            "x<1 OR y>3",
            "id in (select x from t)",
            "x between 1 and 4 or z=1",
            "x in (:a,:b)",
            "seq.nextval in (1,2)",
            "login(1,2)",
            "idbetween 1 and 2",
            "f(x) in (1,2)",
            "x in (1,2) /*tail*/",
            "rownum in (1,2)",
        ] {
            assert!(
                predicate_alternative(&format!("select x from t where {bad}")).is_none(),
                "{bad}"
            );
        }
    }
    #[test]
    fn search52_preserves_ctes_and_uses_outer_aliases() {
        let sql = "WITH x AS (SELECT id FROM hr.secret z) SELECT x.id FROM x JOIN hr.emp e ON e.id=x.id WHERE x.id=5";
        let v = candidates(sql, 12);
        assert_eq!(v.len(), 12);
        assert_eq!(aliases(sql), vec!["X", "E"]);
        assert!(
            v.iter()
                .any(|(_, s)| s.contains("LEADING(E X) USE_HASH(X)"))
        );
        for (h, s) in v {
            assert_eq!(s, hinted(sql, &h).unwrap());
        }
        assert!(candidates("select /*+ FULL(t) */ * from t", 20).is_empty());
        assert!(candidates("DELETE FROM t", 20).is_empty());
    }
}

#[tokio::test]
#[ignore = "Temporary XE 52 only"]
async fn oracle_search52() -> Result<()> {
    let (app, _) = crate::native_ui::tests::make_app();
    let req = crate::native_ui::tests::oracle_request()?;
    ensure!(
        req.host == "127.0.0.1" && req.port == 11548 && req.user == "VOAD_QA",
        "Local fixture only"
    );
    let id = app.sessions.connect(req).await?.session_id;
    let live = app.sessions.get(&id).await?;
    let db = live.backend.as_ref();
    let sql = "SELECT x.id FROM voad_release_test x JOIN voad_limited.qb_parent y ON x.id=y.id";
    for predicate in [
        "x.id=1 OR x.id=2",
        "x.id IN (1,2)",
        "x.id BETWEEN 1 AND 4",
        "x.id>=1 AND x.id<=4",
        "x.id NOT IN (2,3)",
        "x.id NOT BETWEEN 3 AND 8",
        "x.id<>3 AND x.id<>4",
        "x.id<2 OR x.id>7",
    ] {
        let original = format!("{sql} WHERE {predicate}");
        let candidate = predicate_alternative(&original).unwrap().1;
        let values = trials(db, original, vec![candidate]).await.unwrap();
        ensure!(values.len() == 2 && values[1].matched, "Sample mismatch");
    }
    let items = candidates(sql, 12);
    let stop = Arc::new(AtomicBool::new(true));
    assert!(estimate(db, items.clone(), stop).await.unwrap().is_empty());
    let rows = estimate(db, items, Arc::default()).await.unwrap();
    assert_eq!(rows.len(), 12);
    for row in &rows {
        ensure!(row.cost.is_some(), "{}", row.summary);
    }
    let times = trials(
        db,
        sql.into(),
        rows.into_iter().take(3).map(|r| r.sql).collect(),
    )
    .await
    .unwrap();
    assert_eq!(times.len(), 4);
    assert!(times.iter().all(|r| r.matched));
    Ok(())
}
