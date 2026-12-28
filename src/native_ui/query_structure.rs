//! Structural edits splice only the chosen span. All offsets refer to the
//! unmodified SQL, including whitespace, case, comments and quoted literals.
use super::super::import::name;
use super::*;
use anyhow::bail;
#[path = "query_recursive.rs"]
mod recursive;
pub(super) use recursive::Recursive;

#[derive(Clone, Debug)]
pub(super) struct Cte {
    pub options: Recursive,
    pub name: String,
    pub columns: String,
    pub body: Range<usize>,
    full: Range<usize>,
}
#[derive(Default)]
pub(super) struct With {
    pub entries: Vec<Cte>,
    pub(super) main: usize,
    first: usize,
}
pub(super) fn tokens(s: &str) -> Vec<regex::Match<'_>> {
    crate::sql_engine::code_tokens(s)
        .filter(|m| !m.as_str().starts_with("--") && !m.as_str().starts_with("/*"))
        .collect()
}
// Preserve aliases referenced by outer fields or correlated subqueries
// when swapping a simple FROM source through the picker.
pub(super) fn source_alias(src: &str) -> Option<&str> {
    let t = tokens(src);
    let alias = match &t[..] {
        [table, a] if name(table.as_str()).is_ok() => a,
        [owner, dot, table, a]
            if dot.as_str() == "."
                && name(owner.as_str()).is_ok()
                && name(table.as_str()).is_ok() =>
        {
            a
        }
        _ => return None,
    };
    name(alias.as_str()).ok().map(|_| alias.as_str())
}
fn fresh_name(s: &str) -> Result<String> {
    let id = name(s)?;
    ensure!(
        tokens(s).len() == 1
            && id.len() <= 128
            && !id.chars().any(char::is_control)
            && (s.starts_with('"')
                || !matches!(
                    id.as_str(),
                    "SELECT"
                        | "FROM"
                        | "WHERE"
                        | "JOIN"
                        | "AS"
                        | "WITH"
                        | "ORDER"
                        | "GROUP"
                        | "UNION"
                        | "TABLE"
                        | "BY"
                        | "AND"
                        | "OR"
                        | "NOT"
                        | "NULL"
                        | "IN"
                )),
        "Use one valid identifier. Quote reserved names."
    );
    Ok(id)
}
fn column_list(s: &str) -> Result<Vec<String>> {
    if s.trim().is_empty() {
        return Ok(vec![]);
    }
    let t = tokens(s);
    ensure!(t.len() % 2 == 1, "Expected a list of column names.");
    let mut out = vec![];
    for (i, m) in t.iter().enumerate() {
        if i % 2 == 1 {
            ensure!(m.as_str() == ",", "Separate column names with commas.");
        } else {
            let n = fresh_name(m.as_str())?;
            ensure!(!out.contains(&n), "Duplicate column name.");
            out.push(n);
        }
    }
    Ok(out)
}
impl With {
    pub fn read(s: &str) -> Result<Self> {
        let t = tokens(s);
        let w = |i: usize| t.get(i).map_or("", |m| m.as_str());
        let first = t.first().context("Enter a SELECT.")?.start();
        let mut result = Self {
            first,
            main: first,
            ..Default::default()
        };
        if !w(0).eq_ignore_ascii_case("WITH") {
            return Ok(result);
        }
        let mut pos = 1;
        let mut names = BTreeSet::new();
        loop {
            let raw = w(pos);
            ensure!(names.insert(fresh_name(raw)?), "Duplicate CTE name.");
            let start = t[pos].start();
            pos += 1;
            let mut columns = String::new();
            if w(pos) == "(" {
                let end = (pos + 1..t.len())
                    .find(|&i| w(i) == ")")
                    .context("Unclosed CTE column list.")?;
                columns = s[t[pos].end()..t[end].start()].trim().to_owned();
                ensure!(!column_list(&columns)?.is_empty(), "Empty CTE column list.");
                pos = end + 1;
            }
            ensure!(
                w(pos).eq_ignore_ascii_case("AS") && w(pos + 1) == "(",
                "Expected AS (SELECT …)."
            );
            pos += 2;
            let left = t[pos - 1].end();
            ensure!(
                w(pos).eq_ignore_ascii_case("SELECT") || w(pos).eq_ignore_ascii_case("WITH"),
                "A CTE needs a SELECT."
            );
            let mut depth = 0;
            while pos < t.len() {
                match w(pos) {
                    "(" => depth += 1,
                    ")" if depth == 0 => break,
                    ")" => depth -= 1,
                    _ => {}
                }
                pos += 1;
            }
            let close = t.get(pos).context("Unclosed CTE.")?;
            pos += 1;
            let options = Recursive::read(s, &t, &mut pos)?;
            result.entries.push(Cte {
                options,
                name: raw.into(),
                columns,
                body: left..close.start(),
                full: start..t[pos - 1].end(),
            });
            if w(pos) != "," {
                break;
            }
            pos += 1;
        }
        ensure!(
            w(pos).eq_ignore_ascii_case("SELECT"),
            "Expected a main SELECT after WITH."
        );
        result.main = t[pos].start();
        Ok(result)
    }

    pub fn change(
        &self,
        s: &str,
        index: Option<usize>,
        id: &str,
        definition: (&str, &str, &Recursive),
        remove: bool,
    ) -> Result<String> {
        let (columns, query, options) = definition;
        let old = index
            .map(|i| self.entries.get(i).context("Select a CTE."))
            .transpose()?;
        let id = id.trim();
        let columns = columns.trim();
        let mut sql = s.to_owned();
        let mut item = String::new();
        if !remove {
            let key = fresh_name(id)?;
            for (j, c) in self.entries.iter().enumerate() {
                ensure!(
                    Some(j) == index || name(&c.name)? != key,
                    "This CTE already exists."
                );
            }
            let names = column_list(columns)?;
            let body = select_sql(query).map_err(anyhow::Error::msg)?;
            let tree = parse(body)?;
            let main = tree
                .iter()
                .find(|b| b.depth == 0)
                .context("Missing SELECT.")?;
            if !names.is_empty() {
                let parts = items(body, &main.clauses[0])?;
                if !parts.iter().any(|r| body[r.clone()].trim().ends_with('*')) {
                    ensure!(
                        parts.len() == names.len(),
                        "Column count must match the SELECT list."
                    );
                }
            }
            let list = if names.is_empty() {
                String::new()
            } else {
                format!(" ({columns})")
            };
            if options.search || options.cycle {
                ensure!(
                    tree.iter().any(|b| b.depth == 0 && b.label == "UNION ALL")
                        && !names.is_empty(),
                    "Recursive CTEs require a column list and UNION ALL."
                );
            }
            let suffix = options.sql(&names)?;
            item = format!("{id}{list} AS (\n{body}\n){suffix}");
        }
        if let (Some(i), Some(old)) = (index, old) {
            let key = name(&old.name)?;
            let rename = !remove && key != name(id)?;
            if remove || rename {
                let t = tokens(s);
                let mut refs = vec![];
                for (j, m) in t.iter().enumerate() {
                    if old.full.contains(&m.start()) || name(m.as_str()).ok().as_ref() != Some(&key)
                    {
                        continue;
                    }
                    let prev = j
                        .checked_sub(1)
                        .and_then(|p| t.get(p))
                        .map_or("", |v| v.as_str())
                        .to_ascii_uppercase();
                    let next = t.get(j + 1).map_or("", |v| v.as_str());
                    ensure!(
                        !remove,
                        "This name is still in use. Review its references first."
                    );
                    ensure!(
                        m.start() >= old.full.end
                            && matches!(prev.as_str(), "FROM" | "JOIN")
                            && next != "."
                            && next != "@",
                        "Ambiguous reference. Use explicit table aliases before renaming."
                    );
                    refs.push(m.range());
                }
                ensure!(
                    !rename
                        || !tokens(query)
                            .iter()
                            .any(|m| name(m.as_str()).ok().as_ref() == Some(&key)),
                    "Review self references before renaming."
                );
                for r in refs.into_iter().rev() {
                    sql.replace_range(r, id);
                }
            }
            let r = if !remove {
                old.full.clone()
            } else if self.entries.len() == 1 {
                self.first..old.full.end
            } else if i == 0 {
                old.full.start..self.entries[1].full.start
            } else {
                self.entries[i - 1].full.end..old.full.end
            };
            if !remove && id == old.name && columns == old.columns && options == &old.options {
                sql.replace_range(
                    old.body.clone(),
                    &format!("\n{}\n", select_sql(query).map_err(anyhow::Error::msg)?),
                );
            } else {
                sql.replace_range(r, &item);
            }
        } else {
            ensure!(!remove, "Select a CTE.");
            if let Some(last) = self.entries.last() {
                sql.insert_str(last.full.end, &format!(",\n{item}"));
            } else {
                sql.insert_str(self.first, &format!("WITH {item}\n"));
            }
        }
        Self::read(&sql)?;
        Ok(sql)
    }
}

pub fn items(sql: &str, clause: &(String, Range<usize>)) -> Result<Vec<Range<usize>>> {
    let (tag, r) = clause;
    let t = tokens(&sql[r.clone()]);
    let mut begin = match tag.as_str() {
        "SELECT" => {
            1 + usize::from(t.get(1).is_some_and(|m| {
                matches!(
                    m.as_str().to_ascii_uppercase().as_str(),
                    "DISTINCT" | "ALL" | "UNIQUE"
                )
            }))
        }
        "GROUP BY" | "ORDER BY" => 2,
        "WHERE" | "ON" | "HAVING" => 1,
        _ => return Ok(vec![]),
    };
    let predicate = matches!(tag.as_str(), "WHERE" | "ON" | "HAVING");
    let mut out = vec![];
    let (mut depth, mut case, mut between) = (0, 0, false);
    let first = begin;
    for i in first..=t.len() {
        let word = t.get(i).map(|m| m.as_str().to_ascii_uppercase());
        let sep = match word.as_deref() {
            None => true,
            Some("(") => {
                depth += 1;
                false
            }
            Some(")") => {
                depth -= 1;
                false
            }
            _ if depth != 0 => false,
            Some("CASE") => {
                case += 1;
                false
            }
            Some("END") if case > 0 => {
                case -= 1;
                false
            }
            _ if case != 0 => false,
            Some("BETWEEN") => {
                between = true;
                false
            }
            Some("AND") if between => {
                between = false;
                false
            }
            Some("AND" | "OR") => predicate,
            Some(",") => !predicate,
            _ => false,
        };
        if sep {
            ensure!(begin < i, "Missing expression in {tag}.");
            out.push(r.start + t[begin].start()..r.start + t[i - 1].end());
            begin = i + 1;
        }
    }
    ensure!(
        case == 0 && depth == 0 && !between,
        "Incomplete CASE, BETWEEN or parentheses."
    );
    Ok(out)
}

pub fn field_change(
    sql: &str,
    clause: &(String, Range<usize>),
    index: Option<usize>,
    value: &str,
    remove: bool,
) -> Result<String> {
    let list = items(sql, clause)?;
    let mut next = sql.to_owned();
    let value = value.trim();
    ensure!(remove || !value.is_empty(), "Enter an expression.");
    match index {
        Some(i) => {
            let r = list.get(i).context("Select an expression.")?.clone();
            if remove {
                if list.len() == 1 && matches!(clause.0.as_str(), "WHERE" | "HAVING" | "ORDER BY") {
                    next.replace_range(clause.1.clone(), "");
                    return Ok(next);
                }
                ensure!(list.len() > 1, "Keep at least one expression.");
                let range = if i == 0 {
                    r.start..list[1].start
                } else {
                    list[i - 1].end..r.end
                };
                next.replace_range(range, "");
            } else {
                next.replace_range(r, value);
            }
        }
        None => {
            ensure!(
                !remove && matches!(clause.0.as_str(), "SELECT" | "GROUP BY" | "ORDER BY"),
                "Choose a projection or sort list."
            );
            if clause.0 == "SELECT" && list.len() == 1 && &sql[list[0].clone()] == "*" {
                // Oracle disallows SELECT *, expr. Qualify the wildcard only
                // when one simple source supplies all of the original columns.
                let tree = parse(sql)?;
                let block = tree
                    .iter()
                    .find(|b| b.clauses[0].1 == clause.1)
                    .context("Select a block.")?;
                let from = block
                    .clauses
                    .get(1)
                    .filter(|c| c.0 == "FROM")
                    .context("Choose a table first.")?;
                let src = tokens(&sql[from.1.clone()]);
                let first = if src.get(2).is_some_and(|m| m.as_str() == ".") {
                    3
                } else {
                    1
                };
                let last = src.last().context("Missing source.")?.as_str();
                ensure!(
                    !block.clauses.iter().any(|c| c.0.ends_with("JOIN"))
                        && (src.len() == first + 1 || src.len() == first + 2)
                        && name(last).is_ok()
                        && src.get(first).is_some_and(|m| name(m.as_str()).is_ok()),
                    "Qualify * or select explicit columns before adding an expression."
                );
                next.replace_range(list[0].clone(), &format!("{last}.*, {value}"));
            } else {
                next.insert_str(clause.1.end, &format!(", {value}"));
            }
        }
    }
    Ok(next)
}

pub fn subquery(
    s: &str,
    b: &Block,
    kind: &str,
    lhs: &str,
    query: &str,
    or: bool,
) -> Result<String> {
    let body = select_sql(query).map_err(anyhow::Error::msg)?;
    let tree = parse(body)?;
    if !kind.ends_with("EXISTS") {
        let root = tree
            .iter()
            .find(|b| b.depth == 0)
            .context("Expected SELECT.")?;
        ensure!(
            items(body, &root.clauses[0])?.len() == 1,
            "Select a single value in the subquery."
        );
    }
    let mut next = s.to_owned();
    let prefix = match kind {
        "IN" | "NOT IN" | "= ANY" | "> ALL" | "=" => {
            ensure!(
                !lhs.trim().is_empty(),
                "Select a column or enter an expression."
            );
            format!("{} {kind}", lhs.trim())
        }
        "EXISTS" | "NOT EXISTS" => kind.into(),
        "Scalar" => {
            let scalar = format!("(\n{body}\n)");
            let field = if lhs.trim().is_empty() {
                scalar
            } else {
                format!("{scalar} AS {}", fresh_sql_alias(lhs.trim())?)
            };
            return field_change(s, &b.clauses[0], None, &field, false);
        }
        _ => bail!("Choose a subquery type."),
    };
    let condition = format!("{prefix} (\n{body}\n)");
    if let Some(c) = b.clauses.iter().find(|c| c.0 == "WHERE") {
        let start = c.1.start + "WHERE".len();
        let prior = &s[start..c.1.end];
        let op = if or { "OR" } else { "AND" };
        next.replace_range(start..c.1.end, &format!(" ({prior}\n) {op} {condition}"));
    } else {
        let at = b
            .clauses
            .iter()
            .take_while(|c| {
                matches!(c.0.as_str(), "SELECT" | "FROM" | "ON" | "USING") || c.0.ends_with("JOIN")
            })
            .last()
            .context("Select a query.")?
            .1
            .end;
        next.insert_str(at, &format!("\nWHERE {condition}"));
    }
    Ok(next)
}
fn fresh_sql_alias(id: &str) -> Result<&str> {
    fresh_name(id)?;
    Ok(id)
}

pub(super) fn output_names(s: &str, c: &Cte) -> Vec<String> {
    if !c.columns.is_empty() {
        let mut columns = column_list(&c.columns).unwrap_or_default();
        if c.options.search
            && let Ok(alias) = name(&c.options.order)
        {
            columns.push(alias);
        }
        if c.options.cycle
            && let Ok(alias) = name(&c.options.marker)
        {
            columns.push(alias);
        }
        return columns;
    }
    let body = &s[c.body.clone()];
    let Ok(tree) = parse(body) else { return vec![] };
    let Some(main) = tree.iter().find(|b| b.depth == 0) else {
        return vec![];
    };
    items(body, &main.clauses[0])
        .unwrap_or_default()
        .into_iter()
        .filter_map(|r| {
            let t = tokens(&body[r]);
            let last = t.last()?;
            if t.len() > 1 {
                let prev = t[t.len() - 2];
                if prev.as_str() != "."
                    && (prev.end() == last.start()
                        || matches!(prev.as_str(), "+" | "-" | "*" | "/" | "|"))
                {
                    return None;
                }
            }
            name(last.as_str()).ok()
        })
        .collect()
}

pub fn columns(sql: &str, tree: &[Block], selected: usize, catalog: &Catalog) -> Vec<String> {
    let mut cols = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let with = With::read(sql).unwrap_or_default();
    let mut level = usize::MAX;
    let anchor = tree[selected].clauses[0].1.start;
    for b in tree[..=selected].iter().rev() {
        if b.depth >= level || b.clauses.last().is_none_or(|c| c.1.end < anchor) {
            continue;
        }
        level = b.depth;
        for (tag, span) in &b.clauses {
            if tag != "FROM" && !tag.ends_with("JOIN") {
                continue;
            }
            let t = tokens(&sql[span.clone()]);
            let Some(mut pos) = t
                .iter()
                .position(|m| matches!(m.as_str().to_ascii_uppercase().as_str(), "FROM" | "JOIN"))
                .map(|i| i + 1)
            else {
                continue;
            };
            let word = |j| t.get(j).map_or("", |m: &regex::Match<'_>| m.as_str());
            let qualified = word(pos + 1) == ".";
            if qualified {
                if name(word(pos)).ok().as_ref() != Some(&catalog.owner) {
                    continue;
                }
                pos += 2;
            }
            let Ok(table) = name(word(pos)) else { continue };
            let alias = if name(word(pos + 1)).is_ok() {
                word(pos + 1)
            } else {
                word(pos)
            };
            if !seen.insert(name(alias).ok()) {
                continue;
            }
            if !qualified
                && let Some(cte) = with
                    .entries
                    .iter()
                    .find(|c| name(&c.name).ok().as_ref() == Some(&table))
            {
                for column in output_names(sql, cte) {
                    cols.insert(format!("{alias}.{}", sql_identifier(&column)));
                }
            } else if let Some(fields) = catalog.tables.get(&table) {
                for col in fields {
                    cols.insert(format!("{alias}.{}", sql_identifier(&col.name)));
                }
            }
        }
    }
    cols.into_iter().collect()
}
