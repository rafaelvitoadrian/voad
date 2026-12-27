use super::*;
use crate::toad_icons;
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
    hints
        .into_iter()
        .take(limit.min(48))
        .map(|hint| {
            let mut query = template.clone();
            query.replace_range(idx + 4..idx + 12, &hint);
            (hint, query)
        })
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
                        toad_icons::img(toad_icons::database::indexed(26).unwrap(), 16.),
                        "Find plans",
                    ),
                )
                .on_hover_text(
                    "Explain the original and candidate hints. Does not fetch query results.",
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
