// Inverse of Term::sql for one IN/EXISTS predicate. Keep other query blocks in source mode.
use super::super::import::name;
use super::*;
use anyhow::Context;

struct Input<'a>(&'a [&'a str]);

impl Input<'_> {
    fn eat(&mut self, token: &str) -> bool {
        if self
            .0
            .first()
            .is_some_and(|s| s.eq_ignore_ascii_case(token))
        {
            self.0 = &self.0[1..];
            true
        } else {
            false
        }
    }
    fn expect(&mut self, token: &str) -> Result<()> {
        ensure!(self.eat(token), "Expected {token} in subquery.");
        Ok(())
    }
    fn ident(&mut self) -> Result<String> {
        let (first, rest) = self.0.split_first().context("Missing identifier")?;
        self.0 = rest;
        name(first)
    }
    fn field(&mut self) -> Result<(Option<String>, String)> {
        let n = self.ident()?;
        Ok(if self.eat(".") {
            (Some(n), self.ident()?)
        } else {
            (None, n)
        })
    }
    fn source(&mut self, default_owner: &str) -> Result<(String, String, String)> {
        let (owner, table) = self.field()?;
        let alias = if self.0.first().is_some_and(|s| {
            !matches!(
                s.to_ascii_uppercase().as_str(),
                "JOIN" | "INNER" | "WHERE" | "ON" | ")"
            )
        }) {
            self.ident()?
        } else {
            table.clone()
        };
        Ok((owner.unwrap_or_else(|| default_owner.into()), table, alias))
    }
    fn filter(&mut self, aliases: &[String]) -> Result<Predicate> {
        let (alias, col) = self.field()?;
        let source = match alias {
            None if aliases.len() == 1 => 0,
            Some(a) => aliases
                .iter()
                .position(|x| *x == a)
                .context("Unknown filter source")?,
            _ => anyhow::bail!("Qualify the filter column."),
        };
        let mut p = Predicate {
            source,
            col,
            ..Default::default()
        };
        if self.eat("IS") {
            p.op = if self.eat("NOT") {
                "IS NOT NULL"
            } else {
                "IS NULL"
            }
            .into();
            self.expect("NULL")?;
        } else {
            p.op = if self.eat("LIKE") {
                "LIKE"
            } else if self.eat("=") {
                "="
            } else if self.eat("<") {
                if self.eat("=") {
                    "<="
                } else if self.eat(">") {
                    "<>"
                } else {
                    "<"
                }
            } else {
                self.expect(">")?;
                if self.eat("=") { ">=" } else { ">" }
            }
            .into();
            let first = self.0.first().context("Missing filter value")?;
            if let Some(v) = first.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
                p.value = v.replace("''", "'");
                self.0 = &self.0[1..];
            } else {
                let end = self
                    .0
                    .iter()
                    .position(|t| *t == ")" || t.eq_ignore_ascii_case("AND"))
                    .context("Expected end of filter")?;
                p.numeric = true;
                p.value = self.0[..end].concat();
                number(&p.value)?;
                self.0 = &self.0[end..];
            }
        }
        Ok(p)
    }
}
impl Term {
    pub(in super::super) fn import_subquery(
        tokens: &[&str],
        outer: &BTreeMap<String, usize>,
        tables: &[QueryTable],
        c: &Catalog,
    ) -> Result<Self> {
        let mut input = Input(tokens);
        let exists = matches!(tokens,[a,..] if a.eq_ignore_ascii_case("EXISTS"))
            || matches!(tokens,[a,b,..] if a.eq_ignore_ascii_case("NOT")&&b.eq_ignore_ascii_case("EXISTS"));
        let mut lhs = if exists { None } else { Some(input.field()?) };
        let neg = input.eat("NOT");
        let op = if exists { "EXISTS" } else { "IN" };
        input.expect(op)?;
        input.expect("(")?;
        input.expect("SELECT")?;
        let mut projection = if exists {
            input.expect("1")?;
            None
        } else {
            Some(input.field()?)
        };
        input.expect("FROM")?;
        let (owner, source, alias) = input.source(&c.owner)?;
        let mut aliases = vec![alias];
        let mut term = Self {
            owner,
            source,
            clause: "WHERE".into(),
            op: if neg { format!("NOT {op}") } else { op.into() },
            ..Default::default()
        };
        loop {
            if input.eat("INNER") {
                input.expect("JOIN")?
            } else if !input.eat("JOIN") {
                break;
            }
            let (schema, table, id) = input.source(&c.owner)?;
            ensure!(
                schema == term.owner && !aliases.contains(&id),
                "Use one inner schema with distinct aliases."
            );
            input.expect("ON")?;
            let (a, left) = input.field()?;
            input.expect("=")?;
            let (b, right) = input.field()?;
            ensure!(
                a.as_ref() == aliases.first() && b.as_ref() == Some(&id),
                "Join each source from the first subquery table."
            );
            term.joins.push(InnerJoin { table, left, right });
            aliases.push(id);
        }
        let mut more = input.eat("WHERE");
        if exists {
            ensure!(more, "Expected a correlated EXISTS.");
            projection = Some(input.field()?);
            input.expect("=")?;
            lhs = Some(input.field()?);
            more = input.eat("AND");
        }
        while more {
            term.predicates.push(input.filter(&aliases)?);
            more = input.eat("AND");
        }
        input.expect(")")?;
        ensure!(input.0.is_empty(), "Keep compound filters in source mode.");
        let (a, col) = lhs.context("Expected outer column")?;
        let table = match a {
            None if !exists && tables.len() == 1 => 0,
            Some(a) if !exists || !aliases.contains(&a) => {
                *outer.get(&a).context("Unknown outer table")?
            }
            _ => anyhow::bail!("Use a unique outer alias."),
        };
        term.table = tables[table].key().into();
        term.col = col;
        let (id, field) = projection.context("Missing inner column")?;
        ensure!(
            id.as_ref() == aliases.first() || (id.is_none() && aliases.len() == 1),
            "Select a column from the first inner table."
        );
        term.field = field;
        ensure!(
            term.owner != c.owner || term.available(c),
            "Unknown subquery table or column."
        );
        Ok(term)
    }
}
