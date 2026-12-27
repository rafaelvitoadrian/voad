// A deliberately constrained inverse of visual_query. Unsupported syntax stays in SQL mode.
use super::*;
use anyhow::{Context, bail};
use regex::Match;

pub(super) fn name(s: &str) -> Result<String> {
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
// Term::combine is left-associative. Split the lowest-precedence operator
// last. A right subtree cannot be flattened without changing its meaning.
fn subqueries<'a>(tokens: &'a [&'a str]) -> Result<Vec<(bool, &'a [&'a str])>> {
    let mut rest = tokens;
    let mut result = vec![];
    loop {
        ensure!(
            !rest.is_empty() && result.len() < 128,
            "Incomplete or overlong subquery chain."
        );
        let mut depth = 0;
        let mut op = None;
        let mut wraps = rest.first() == Some(&"(");
        for (i, token) in rest.iter().enumerate() {
            match *token {
                "(" => depth += 1,
                ")" => {
                    depth -= 1;
                    if depth == 0 && i + 1 != rest.len() {
                        wraps = false
                    }
                }
                _ if depth == 0 && token.eq_ignore_ascii_case("or") => op = Some((i, true)),
                _ if depth == 0
                    && token.eq_ignore_ascii_case("and")
                    && !matches!(op, Some((_, true))) =>
                {
                    op = Some((i, false))
                }
                _ => {}
            }
            ensure!(depth >= 0, "Invalid predicate nesting.");
        }
        ensure!(depth == 0, "Invalid predicate nesting.");
        if wraps {
            rest = &rest[1..rest.len() - 1];
            continue;
        }
        if let Some((i, or)) = op {
            let mut right = &rest[i + 1..];
            while matches!(right, ["(", .., ")"]) {
                right = &right[1..right.len() - 1];
            }
            result.push((or, right));
            rest = &rest[..i];
        } else {
            result.push((false, rest));
            break;
        }
    }
    result.reverse();
    Ok(result)
}
pub(super) fn parse(raw: &str, c: &Catalog) -> Result<SavedDesign> {
    let src = select_sql(raw).map_err(anyhow::Error::msg)?;
    let mut tokens = crate::sql_engine::code_tokens(src).collect::<Vec<_>>();
    let mut limit = String::new();
    // code_tokens splits integer literals into individual digits. Only
    // consume contiguous digits, never reconstruct a number across whitespace.
    let suffix = tokens.len().saturating_sub(2);
    let last = tokens.last().map_or("", Match::as_str);
    let fetch = last.eq_ignore_ascii_case("only")
        && matches!(
            tokens
                .get(suffix)
                .map(|m| m.as_str().to_ascii_uppercase())
                .as_deref(),
            Some("ROW" | "ROWS")
        );
    let end = if fetch { suffix } else { tokens.len() };
    let mut start = end;
    while start > 0
        && tokens[start - 1]
            .as_str()
            .bytes()
            .all(|b| b.is_ascii_digit())
    {
        start -= 1;
    }
    if start < end {
        let prefix = &tokens[..start];
        let integer = &src[tokens[start].start()..tokens[end - 1].end()];
        let is_fetch = fetch
            && matches!(prefix,[..,a,b] if a.as_str().eq_ignore_ascii_case("fetch") &&
            matches!(b.as_str().to_ascii_uppercase().as_str(),"FIRST"|"NEXT"));
        let wrapper = !fetch
            && prefix.len() >= 10
            && prefix[..4]
                .iter()
                .map(|m| m.as_str().to_ascii_uppercase())
                .eq(["SELECT", "*", "FROM", "("])
            && prefix[prefix.len() - 5..]
                .iter()
                .map(|m| m.as_str().to_ascii_uppercase())
                .eq([")", "WHERE", "ROWNUM", "<", "="]);
        if is_fetch || wrapper {
            ensure!(integer.parse::<u32>()? > 0, "Use a positive row limit.");
            limit = integer.into();
            if wrapper {
                tokens = tokens[4..start - 5].to_vec();
            } else {
                tokens.truncate(start - 2);
            }
        }
    }
    let t = tokens.iter().map(|m| m.as_str()).collect::<Vec<_>>();
    let k = t.iter().map(|s| s.to_ascii_uppercase()).collect::<Vec<_>>();
    let key = |i: usize| k.get(i).map_or("", String::as_str);
    ensure!(
        key(0) == "SELECT",
        "Use a SELECT without a WITH clause for visual import."
    );
    let mut depth = 0;
    let mut top = vec![];
    let mut in_filter = false;
    for (i, s) in k.iter().enumerate() {
        if depth == 0 && matches!(s.as_str(), "FROM" | "WHERE" | "GROUP" | "HAVING" | "ORDER") {
            in_filter = s == "WHERE";
        }
        ensure!(
            !s.starts_with("--")
                && !s.starts_with("/*")
                && (i == 0 || s != "SELECT" || (in_filter && depth > 0))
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
            "Use query blocks to preserve comments and nested SQL."
        );
        if s == ")" {
            depth -= 1;
        }
        ensure!(
            (0..=128).contains(&depth),
            "Unbalanced parentheses or excessive nesting"
        );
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
        distinct: matches!(key(1), "DISTINCT" | "UNIQUE"),
        limit,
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
            if slot == 0 && k[pos..end].iter().any(|kw| kw == "SELECT") {
                for (or, part) in subqueries(&t[pos..end])? {
                    let mut term =
                        expressions::Term::import_subquery(part, &aliases, &d.tables, c)?;
                    term.join_or(or);
                    d.expr.terms.push(term);
                }
                pos = end;
                continue;
            }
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
    let mut i = 1 + usize::from(d.distinct || key(1) == "ALL");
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
        if alias.is_empty()
            && field.len() >= 2
            && (field[field.len() - 2] == ")"
                || field.len() == 2
                || (field.len() == 4 && field[1] == "."))
        {
            alias = name(field.last().unwrap())?;
            field = &field[..field.len() - 1];
        }
        let mut math = None;
        if field.first() == Some(&"(") && field.last() == Some(&")") {
            let mut depth = 0;
            let op = field
                .iter()
                .enumerate()
                .find_map(|(index, &token)| {
                    match token {
                        "(" => depth += 1,
                        ")" => depth -= 1,
                        "+" | "-" | "*" | "/" if depth == 1 => return Some(index),
                        _ => {}
                    }
                    None
                })
                .context("Expected arithmetic expression")?;
            let value = field[op + 1..field.len() - 1].concat();
            math = Some((field[op].to_owned(), value));
            field = &field[1..op];
        }
        let mut chain = vec![];
        while field.len() >= 4 && field[1] == "(" && field.last() == Some(&")") {
            chain.push(field[0].to_ascii_uppercase());
            field = &field[2..field.len() - 1];
        }
        let grouped = chain.iter().any(|f| AGG.contains(&f.as_str()));
        aggregate |= grouped;
        plain |= !grouped;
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
        // Terms follow regular projections in visual_query. Keep the entire tail
        // in the expression list once an expression or repeated column occurs.
        if math.is_none()
            && d.expr.terms.is_empty()
            && (chain.is_empty() || (chain.len() == 1 && grouped))
            && d.selected_columns.insert(item.clone())
        {
            d.projection_order.push(item.clone());
            d.projections
                .insert(item, (chain.pop().unwrap_or_default(), alias));
        } else {
            d.expr.terms.push(expressions::Term::projection(
                item.0, item.1, alias, chain, math,
            ));
        }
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
        let mut design = Design::default();
        for q in [
            "select * from emp where id in (select id from dept)",
            "select e.id from emp e where e.id not in (select d.id from dept d where d.id is not null and d.id >= 10)",
            "select e.id from emp e where exists (select 1 from dept d where d.id=e.id and d.id <> -1)",
        ] {
            design.restore_design(parse(q, &c)?, &c)?;
            let generated = design.query(&c)?;
            assert_eq!(
                design
                    .expr
                    .terms
                    .iter()
                    .filter(|term| term.sql(&design.tables, &c).unwrap().contains("SELECT"))
                    .count(),
                1
            );
            design.restore_design(parse(&generated, &c)?, &c)?;
            assert_eq!(design.query(&c)?, generated);
        }
        let multi = "select e.id from emp e where (e.id in (select id from dept) or not exists (select 1 from dept d where d.id=e.id)) and e.id not in (select id from dept where id=0)";
        design.restore_design(parse(multi, &c)?, &c)?;
        let generated = design.query(&c)?;
        assert!(generated.contains(") OR (NOT EXISTS") && generated.contains(") AND (t1."));
        design.restore_design(parse(&generated, &c)?, &c)?;
        assert_eq!(generated, design.query(&c)?);
        // A OR (B AND C) needs a different tree. Never convert to (A OR B) AND C.
        assert!(parse("select id from emp where id in (select id from dept) or id in (select id from dept) and id in (select id from dept)",&c).is_err());
        let nested = parse(
            "select unique round(avg(abs(e.id))) total, e.id, max(e.id) as highest from emp e group by e.id order by e.id fetch first 420 rows only",
            &c,
        )?;
        let mut model = Design::default();
        model.restore_design(nested, &c)?;
        let sql = model.query(&c)?;
        assert!(sql.contains(r#"SELECT DISTINCT ROUND(AVG(ABS(t1."ID"))) AS "TOTAL", t1."ID", MAX(t1."ID") AS "HIGHEST""#),"{sql}");
        assert!(sql.ends_with("WHERE ROWNUM <= 420;"));
        model.restore_design(parse(&sql, &c)?, &c)?;
        assert_eq!(model.query(&c)?, sql);
        for bad in [
            "select foo(id) from emp",
            "select avg(sum(id)) from emp",
            "select id from emp fetch next 0 rows only",
        ] {
            assert!(parse(bad, &c).is_err(), "{bad}");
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
            "select * from emp where id in (select bogus from dept)",
            "select * from emp where id in (select id from dept) or id=0",
            "select * from emp where id in (select id from dept where id in (select id from dept))",
            "select * from emp fetch first 1 0 rows only",
            "select a.id, from emp a",
            "select * from emp;delete from emp",
            "select /*+ full(e) */ * from emp e",
        ] {
            assert!(parse(bad, &c).is_err(), "{bad}");
        }
        Ok(())
    }
}
