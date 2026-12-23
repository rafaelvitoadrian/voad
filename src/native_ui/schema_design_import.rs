// A deliberately constrained inverse of visual_query. Unsupported syntax stays in SQL mode.
use super::*;
use anyhow::{Context, bail};
use regex::Match;

fn name(s: &str) -> Result<String> {
    if let Some(s) = s.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        ensure!(!s.is_empty(), "Empty identifier");
        return Ok(s.replace("\"\"", "\""));
    }
    ensure!(
        s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || "_#$".contains(c)),
        "Expected a column or table name, got {s}"
    );
    Ok(s.to_ascii_uppercase())
}
fn rewrite(src: &str, t: &[Match<'_>], aliases: &BTreeMap<String, usize>) -> Result<String> {
    let mut start = t.first().context("Missing clause expression")?.start();
    let mut out = String::new();
    for pair in t.windows(2) {
        if pair[1].as_str() == "."
            && let Ok(k) = name(pair[0].as_str())
        {
            let i = aliases
                .get(&k)
                .context("Use a known table alias in clause expressions")?;
            out.push_str(&src[start..pair[0].start()]);
            write!(out, "t{}", i + 1)?;
            start = pair[0].end();
        }
    }
    out.push_str(&src[start..t.last().unwrap().end()]);
    Ok(out)
}
pub(super) fn parse(raw: &str, c: &Catalog) -> Result<SavedDesign> {
    let src = select_sql(raw).map_err(anyhow::Error::msg)?;
    let tokens = crate::sql_engine::code_tokens(src).collect::<Vec<_>>();
    let t = tokens.iter().map(|m| m.as_str()).collect::<Vec<_>>();
    let k = t.iter().map(|s| s.to_ascii_uppercase()).collect::<Vec<_>>();
    let key = |i: usize| k.get(i).map_or("", String::as_str);
    ensure!(
        key(0) == "SELECT",
        "Use a SELECT without a WITH clause for visual import."
    );
    let mut depth = 0;
    let mut top = vec![];
    for (i, s) in k.iter().enumerate() {
        ensure!(
            !s.starts_with("--")
                && !s.starts_with("/*")
                && (i == 0 || s != "SELECT")
                && !matches!(
                    s.as_str(),
                    "UNION"
                        | "MINUS"
                        | "INTERSECT"
                        | "CONNECT"
                        | "MODEL"
                        | "OFFSET"
                        | "FETCH"
                        | "QUALIFY"
                        | "PIVOT"
                        | "MATCH_RECOGNIZE"
                ),
            "Keep comments, subqueries and advanced SQL in source mode."
        );
        if s == ")" {
            depth -= 1;
        }
        ensure!(depth >= 0, "Unbalanced parentheses");
        top.push(depth == 0);
        if s == "(" {
            depth += 1;
        }
    }
    ensure!(depth == 0, "Unbalanced parentheses");
    let from = (1..t.len())
        .find(|&i| top[i] && key(i) == "FROM")
        .context("Expected FROM")?;
    let mut d = Design {
        distinct: key(1) == "DISTINCT",
        ..Default::default()
    };
    let mut aliases = BTreeMap::new();
    let mut pos = from + 1;
    let boundary = |i: usize| {
        top[i]
            && matches!(
                key(i),
                "JOIN"
                    | "INNER"
                    | "CROSS"
                    | "LEFT"
                    | "RIGHT"
                    | "FULL"
                    | "WHERE"
                    | "GROUP"
                    | "HAVING"
                    | "ORDER"
            )
    };
    let mut clause = 0;
    while pos < t.len() {
        if let Some(slot) = ["WHERE", "GROUP", "HAVING", "ORDER"]
            .iter()
            .position(|v| *v == key(pos))
        {
            ensure!(slot + 1 > clause, "Duplicate or misplaced clause");
            clause = slot + 1;
            pos += 1;
            if matches!(slot, 1 | 3) {
                ensure!(key(pos) == "BY", "Expected BY");
                pos += 1;
            }
            let end = (pos..t.len()).find(|&i| boundary(i)).unwrap_or(t.len());
            let text = rewrite(src, &tokens[pos..end], &aliases)?;
            match slot {
                0 => d.where_clause = text,
                1 => d.group_by = text,
                2 => d.having = text,
                _ => d.order_by = text,
            }
            pos = end;
            continue;
        }
        ensure!(clause == 0, "Unexpected JOIN after filter");
        let kind = if d.tables.is_empty() {
            JoinKind::Inner
        } else {
            let kind = match key(pos) {
                "JOIN" | "INNER" => JoinKind::Inner,
                "LEFT" => JoinKind::Left,
                "FULL" => JoinKind::Full,
                "RIGHT" => JoinKind::Right,
                "CROSS" => JoinKind::Cross,
                _ => bail!("Use explicit JOIN syntax"),
            };
            if key(pos) != "JOIN" {
                pos += 1;
            }
            if key(pos) == "OUTER" {
                pos += 1;
            }
            ensure!(key(pos) == "JOIN", "Expected JOIN");
            pos += 1;
            kind
        };
        let mut table = name(t.get(pos).context("Missing table")?)?;
        pos += 1;
        if key(pos) == "." {
            ensure!(table == c.owner, "Select the source schema first");
            table = name(t.get(pos + 1).context("Missing table")?)?;
            pos += 2;
        }
        ensure!(c.tables.contains_key(&table), "Unknown table {table}");
        let alias = if pos < t.len() && !boundary(pos) && key(pos) != "ON" {
            pos += 1;
            name(t[pos - 1])?
        } else {
            table.clone()
        };
        ensure!(
            aliases.insert(alias, d.tables.len()).is_none(),
            "Repeated alias"
        );
        let condition = if !d.tables.is_empty() && kind != JoinKind::Cross {
            ensure!(key(pos) == "ON", "Expected ON for this join");
            pos += 1;
            let end = (pos..t.len()).find(|&i| boundary(i)).unwrap_or(t.len());
            let text = rewrite(src, &tokens[pos..end], &aliases)?;
            pos = end;
            text
        } else {
            String::new()
        };
        d.tables.push(QueryTable {
            join_kind: kind,
            condition,
            ..QueryTable::create(&table, &d.tables, c)
        });
    }
    ensure!(!d.tables.is_empty(), "Missing table");
    let mut i = 1 + usize::from(d.distinct);
    ensure!(i < from, "Missing SELECT list");
    if i + 1 == from && t[i] == "*" {
        i = from;
    }
    let mut aggregate = false;
    let mut plain = false;
    while i < from {
        let end = (i..from).find(|&j| top[j] && t[j] == ",").unwrap_or(from);
        let mut field = &t[i..end];
        ensure!(!field.is_empty(), "Empty projection");
        let mut alias = String::new();
        if field.len() > 2 && field[field.len() - 2].eq_ignore_ascii_case("AS") {
            alias = name(field.last().unwrap())?;
            field = &field[..field.len() - 2];
        }
        let mut func = String::new();
        if field.len() >= 4 && field[1] == "(" && field.last() == Some(&")") {
            func = field[0].to_ascii_uppercase();
            ensure!(AGG.contains(&func.as_str()), "Unsupported aggregate");
            field = &field[2..field.len() - 1];
            aggregate = true;
        } else {
            plain = true;
        }
        let (idx, col) = match field {
            [col] if d.tables.len() == 1 => (0, name(col)?),
            [a, ".", col] => (
                *aliases.get(&name(a)?).context("Unknown alias")?,
                name(col)?,
            ),
            _ => bail!(
                "Use explicit columns and AS aliases. Keep complex expressions in source mode."
            ),
        };
        let table = &d.tables[idx].name;
        ensure!(
            c.tables[table].iter().any(|x| x.name == col),
            "Unknown column {col}"
        );
        let item = (d.tables[idx].key().to_owned(), col);
        ensure!(
            d.selected_columns.insert(item.clone()),
            "Repeated column in projection"
        );
        d.projection_order.push(item.clone());
        d.projections.insert(item, (func, alias));
        ensure!(end + 1 != from, "Trailing comma");
        i = end + 1;
    }
    ensure!(
        !aggregate || !plain || !d.group_by.is_empty(),
        "Specify GROUP BY for mixed projections"
    );
    d.compound.text = raw.into();
    d.query(c)?;
    Ok(d.saved())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn import_joins_aliases_and_clause_order() -> Result<()> {
        let mut c = Catalog {
            owner: "HR".into(),
            ..Default::default()
        };
        for n in ["EMP", "DEPT"] {
            c.tables.insert(
                n.into(),
                vec![crate::db::catalog::Column {
                    name: "ID".into(),
                    data_type: "NUMBER".into(),
                    primary: true,
                }],
            );
        }
        let s = "select d.id, sum(e.id) as total from hr.emp e left join dept d on d.id=e.id where e.id>0 and 'd.id'='d.id' group by d.id order by d.id";
        let saved = parse(s, &c)?;
        let mut d = Design::default();
        d.restore_design(saved, &c)?;
        let sql = d.visual_query(&c)?;
        assert!(
            sql.starts_with("SELECT t2.\"ID\", SUM(t1.\"ID\") AS \"TOTAL\"")
                && sql.contains("ON t2.id=t1.id")
                && sql.contains("'d.id'='d.id'")
        );
        assert_eq!(parse(&sql, &c)?.tables.len(), 2);
        let same = parse(
            "SELECT a.id AS one, b.id AS two FROM emp a JOIN emp b ON a.id=b.id",
            &c,
        )?;
        let mut model = Design::default();
        model.restore_design(same, &c)?;
        let generated = model.query(&c)?;
        assert!(generated.contains("t1.\"ID\" AS \"ONE\", t2.\"ID\" AS \"TWO\""));
        assert_eq!(generated.matches("\"HR\".\"EMP\"").count(), 2);
        assert!(generated.contains("ON t1.id=t2.id"));
        model.restore_design(model.saved(), &c)?;
        assert_eq!(generated, model.query(&c)?);
        assert!(parse("SELECT a.id FROM emp a JOIN emp a ON a.id=a.id", &c).is_err());
        for bad in [
            "select id from other.emp",
            "select abc from emp",
            "select * from emp join",
            "select * from emp where id in (select id from dept)",
            "select a.id, from emp a",
            "select * from emp;delete from emp",
            "select /*+ full(e) */ * from emp e",
        ] {
            assert!(parse(bad, &c).is_err(), "{bad}");
        }
        Ok(())
    }
}
