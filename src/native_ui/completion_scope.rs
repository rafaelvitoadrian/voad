use crate::db::editor::Scope;
use crate::sql_engine::{ORACLE_KEYWORDS, code_tokens, statement_ranges};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn identifier(text: &str) -> String {
    if let Some(name) = text.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        name.replace("\"\"", "\"")
    } else {
        text.to_ascii_uppercase()
    }
}

fn is_identifier(text: &str) -> bool {
    let Some(first) = text.chars().next() else {
        return false;
    };
    text.starts_with('"') && text.ends_with('"') && text.len() > 1
        || (first.is_ascii_alphabetic() || first == '_')
            && text
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '$' | '#'))
            && !ORACLE_KEYWORDS.contains(&text.to_ascii_uppercase().as_str())
}

struct Token<'a> {
    text: &'a str,
    byte: usize,
    parent: Option<usize>,
    end: Option<usize>,
}

fn tokenize(sql: &str) -> Vec<Token<'_>> {
    let mut tokens: Vec<Token> = Vec::new();
    let mut stack = Vec::<usize>::new();
    for token in code_tokens(sql) {
        let text = token.as_str();
        if text.starts_with("--") || text.starts_with("/*") {
            continue;
        }
        let index = tokens.len();
        if text == ")"
            && let Some(open) = stack.pop()
        {
            tokens[open].end = Some(index);
        }
        tokens.push(Token {
            text,
            byte: token.start(),
            parent: stack.last().copied(),
            end: None,
        });
        if text == "(" {
            stack.push(index);
        }
    }
    tokens
}

fn top_level<'a>(
    tokens: &'a [Token<'a>],
    parent: Option<usize>,
) -> impl Iterator<Item = (usize, &'a str)> {
    tokens
        .iter()
        .enumerate()
        .filter(move |(_, token)| token.parent == parent)
        .map(|(index, token)| (index, token.text))
}

fn output_columns(tokens: &[Token<'_>], open: usize) -> Vec<String> {
    let mut fields = top_level(tokens, Some(open))
        .skip_while(|(_, name)| !name.eq_ignore_ascii_case("SELECT"))
        .skip(1)
        .take_while(|(_, name)| !name.eq_ignore_ascii_case("FROM"))
        .map(|(_, name)| name)
        .collect::<Vec<_>>();
    if fields.first().is_some_and(|field| {
        field.eq_ignore_ascii_case("DISTINCT") || field.eq_ignore_ascii_case("ALL")
    }) {
        fields.remove(0);
    }
    fields
        .split(|field| *field == ",")
        .filter_map(|expr| {
            let last = expr.last().copied().filter(|name| is_identifier(name))?;
            let prev = expr.get(expr.len().saturating_sub(2)).copied();
            let simple = expr.len() == 1 || expr.len() == 3 && prev == Some(".");
            let alias = prev.is_some_and(|word| {
                word.eq_ignore_ascii_case("AS") || word == ")" || is_identifier(word)
            });
            (simple || alias).then(|| identifier(last))
        })
        .collect()
}

#[derive(Clone)]
enum Projection {
    Names(Vec<String>),
    Source {
        owner: Option<String>,
        relation: String,
    },
    Mixed {
        names: Vec<String>,
        sources: Vec<Projection>,
    },
}

fn projection(tokens: &[Token<'_>], open: usize) -> Projection {
    let level = top_level(tokens, Some(open)).collect::<Vec<_>>();
    let Some(select) = level
        .iter()
        .position(|(_, word)| word.eq_ignore_ascii_case("SELECT"))
    else {
        return Projection::Names(vec![]);
    };
    let names = output_columns(tokens, open);
    let Some(from) = level[select + 1..]
        .iter()
        .position(|(_, word)| word.eq_ignore_ascii_case("FROM"))
        .map(|pos| pos + select + 1)
    else {
        return Projection::Names(names);
    };
    let fields = level[select + 1..from]
        .iter()
        .map(|(_, token)| *token)
        .collect::<Vec<_>>();
    let mut wildcard = BTreeSet::new();
    for field in fields.split(|token| *token == ",") {
        let field = if field.first().is_some_and(|token| {
            token.eq_ignore_ascii_case("DISTINCT") || token.eq_ignore_ascii_case("ALL")
        }) {
            &field[1..]
        } else {
            field
        };
        match field {
            ["*"] => {
                wildcard.insert(None);
            }
            [alias, ".", "*"] if is_identifier(alias) => {
                wildcard.insert(Some(identifier(alias)));
            }
            _ => {}
        }
    }
    if wildcard.is_empty() {
        return Projection::Names(names);
    }
    let sources = level
        .iter()
        .enumerate()
        .skip(from)
        .take_while(|(_, (_, token))| {
            !matches!(
                token.to_ascii_uppercase().as_str(),
                "WHERE"
                    | "GROUP"
                    | "ORDER"
                    | "HAVING"
                    | "FETCH"
                    | "UNION"
                    | "INTERSECT"
                    | "MINUS"
                    | "CONNECT"
                    | "START"
                    | "MODEL"
            )
        })
        .filter_map(|(i, (_, token))| {
            if !token.eq_ignore_ascii_case("FROM")
                && !token.eq_ignore_ascii_case("JOIN")
                && *token != ","
            {
                return None;
            }
            let &(start, name) = level.get(i + 1)?;
            let alias_after = |offset: usize| {
                let token = level.get(offset)?.1;
                let token = if token.eq_ignore_ascii_case("AS") {
                    level.get(offset + 1)?.1
                } else {
                    token
                };
                (is_identifier(token)
                    && !matches!(
                        token.to_ascii_uppercase().as_str(),
                        "JOIN"
                            | "ON"
                            | "USING"
                            | "NATURAL"
                            | "LEFT"
                            | "RIGHT"
                            | "CROSS"
                            | "INNER"
                            | "FULL"
                    ))
                .then(|| identifier(token))
            };
            if name == "(" && tokens[start].end.is_some() {
                let alias = alias_after(i + 3);
                return (wildcard.contains(&None) || alias.is_some() && wildcard.contains(&alias))
                    .then(|| projection(tokens, start));
            }
            if !is_identifier(name) {
                return None;
            }
            let (owner, relation, end) = if let Some(&[(_, "."), (_, relation)]) =
                level.get(i + 2..i + 4)
                && is_identifier(relation)
            {
                (Some(identifier(name)), identifier(relation), i + 4)
            } else {
                (None, identifier(name), i + 2)
            };
            let alias = alias_after(end).unwrap_or_else(|| relation.clone());
            (wildcard.contains(&None) || wildcard.contains(&Some(alias)))
                .then_some(Projection::Source { owner, relation })
        })
        .collect::<Vec<_>>();
    Projection::Mixed { names, sources }
}

fn projection_scope(
    projection: &Projection,
    schema: &str,
    ctes: &BTreeMap<String, Projection>,
) -> Scope {
    fn collect<'a>(
        projection: &'a Projection,
        schema: &str,
        ctes: &'a BTreeMap<String, Projection>,
        visited: &mut BTreeSet<&'a str>,
        names: &mut BTreeSet<String>,
        tables: &mut BTreeSet<(String, String)>,
    ) {
        match projection {
            Projection::Names(columns) => names.extend(columns.iter().cloned()),
            Projection::Source {
                owner: None,
                relation,
            } if ctes.contains_key(relation) => {
                if visited.insert(relation) {
                    collect(&ctes[relation], schema, ctes, visited, names, tables);
                    visited.remove(relation.as_str());
                }
            }
            Projection::Source { owner, relation } => {
                tables.insert((
                    owner.clone().unwrap_or_else(|| schema.into()),
                    relation.clone(),
                ));
            }
            Projection::Mixed {
                names: columns,
                sources,
            } => {
                names.extend(columns.iter().cloned());
                for source in sources {
                    collect(source, schema, ctes, visited, names, tables);
                }
            }
        }
    }
    if let Projection::Names(names) = projection {
        return Scope::Local {
            names: names.clone(),
        };
    }
    let mut names = BTreeSet::new();
    let mut tables = BTreeSet::new();
    collect(
        projection,
        schema,
        ctes,
        &mut BTreeSet::new(),
        &mut names,
        &mut tables,
    );
    let names = names.into_iter().collect::<Vec<_>>();
    let mut tables = tables.into_iter().collect::<Vec<_>>();
    if tables.is_empty() {
        Scope::Local { names }
    } else if names.is_empty() && tables.len() == 1 {
        let (owner, table) = tables.remove(0);
        Scope::Columns { owner, table }
    } else {
        Scope::Projected { names, tables }
    }
}

fn ctes(tokens: &[Token<'_>], parent: Option<usize>) -> BTreeMap<String, Projection> {
    let level = top_level(tokens, parent).collect::<Vec<_>>();
    if !level
        .first()
        .is_some_and(|(_, token)| token.eq_ignore_ascii_case("WITH"))
    {
        return BTreeMap::new();
    }
    let mut ctes = BTreeMap::new();
    let mut i = 1;
    while let Some((_, name)) = level.get(i).filter(|(_, token)| is_identifier(token)) {
        i += 1;
        let mut columns = None;
        if let Some(&(open, "(")) = level.get(i) {
            columns = Some(
                top_level(tokens, Some(open))
                    .filter(|(_, name)| is_identifier(name))
                    .map(|(_, name)| identifier(name))
                    .collect(),
            );
            i += 2;
        }
        if !level
            .get(i)
            .is_some_and(|(_, token)| token.eq_ignore_ascii_case("AS"))
        {
            break;
        }
        let Some(&(open, "(")) = level.get(i + 1) else {
            break;
        };
        ctes.insert(
            identifier(name),
            columns
                .map(Projection::Names)
                .unwrap_or_else(|| projection(tokens, open)),
        );
        i += 3;
        if level.get(i).is_none_or(|(_, token)| *token != ",") {
            break;
        }
        i += 1;
    }
    ctes
}

fn caret_parent(tokens: &[Token<'_>], caret: usize) -> Option<usize> {
    tokens
        .iter()
        .enumerate()
        .rev()
        .find(|(_, token)| {
            token.text == "("
                && token.byte < caret
                && token.end.is_none_or(|end| tokens[end].byte >= caret)
        })
        .map(|(i, _)| i)
}

fn scopes(tokens: &[Token<'_>], caret: usize) -> Vec<Option<usize>> {
    let mut group = caret_parent(tokens, caret);
    let mut levels = Vec::new();
    while let Some(parent) = group {
        if top_level(tokens, group).any(|(_, text)| text.eq_ignore_ascii_case("SELECT")) {
            levels.push(group);
        }
        group = tokens[parent].parent;
    }
    levels.push(None);
    levels
}

fn relation(
    tokens: &[Token<'_>],
    group: Option<usize>,
    qualifier: &str,
    schema: &str,
    known_ctes: &BTreeMap<String, Projection>,
) -> Option<Scope> {
    let words = top_level(tokens, group).collect::<Vec<_>>();
    let mut in_from = false;
    for (pos, (_, word)) in words.iter().enumerate() {
        let word = word.to_ascii_uppercase();
        if matches!(
            word.as_str(),
            "WHERE" | "GROUP" | "ORDER" | "UNION" | "INTERSECT" | "MINUS" | "HAVING"
        ) {
            in_from = false;
        }
        if !matches!(word.as_str(), "FROM" | "JOIN" | "UPDATE" | "INTO")
            && !(in_from && word == ",")
        {
            continue;
        }
        in_from = true;
        let Some(&(token, start)) = words.get(pos + 1) else {
            continue;
        };
        if start == "(" {
            let next = pos + 3;
            let alias = words.get(next).filter(|(_, name)| is_identifier(name));
            if tokens[token].end.is_some()
                && alias.is_some_and(|(_, name)| identifier(name) == qualifier)
            {
                return Some(projection_scope(
                    &projection(tokens, token),
                    schema,
                    known_ctes,
                ));
            }
            continue;
        }
        if !is_identifier(start) {
            continue;
        }
        let (mut next, mut owner, mut table) = (pos + 2, None, identifier(start));
        if words.get(next).is_some_and(|(_, word)| *word == ".")
            && let Some((_, name)) = words.get(next + 1).filter(|(_, name)| is_identifier(name))
        {
            owner = Some(table);
            table = identifier(name);
            next += 2;
        }
        if words
            .get(next)
            .is_some_and(|(_, word)| word.eq_ignore_ascii_case("AS"))
        {
            next += 1;
        }
        let alias = words.get(next).filter(|(_, token)| {
            is_identifier(token)
                && !matches!(
                    token.to_ascii_uppercase().as_str(),
                    "JOIN"
                        | "ON"
                        | "USING"
                        | "WHERE"
                        | "CROSS"
                        | "LEFT"
                        | "RIGHT"
                        | "INNER"
                        | "FULL"
                )
        });
        if alias.is_some_and(|(_, name)| identifier(name) == qualifier)
            || alias.is_none() && table == qualifier
        {
            return Some(match known_ctes.get(&table) {
                Some(fields) if owner.is_none() => projection_scope(fields, schema, known_ctes),
                _ => Scope::Columns {
                    owner: owner.unwrap_or_else(|| schema.into()),
                    table,
                },
            });
        }
    }
    None
}

pub(super) fn resolve(
    sql: &str,
    caret_byte: usize,
    schema: &str,
    qualifier: &str,
) -> Option<Scope> {
    let range = statement_ranges(sql)
        .into_iter()
        .find(|range| range.end >= caret_byte)?;
    let caret = caret_byte.saturating_sub(range.start);
    let tokens = tokenize(&sql[range]);
    let groups = scopes(&tokens, caret);
    let mut known_ctes = BTreeMap::new();
    for group in groups.iter().rev() {
        known_ctes.extend(ctes(&tokens, *group));
    }
    groups
        .into_iter()
        .find_map(|group| relation(&tokens, group, qualifier, schema, &known_ctes))
}

pub(super) fn relation_names(sql: &str, caret_byte: usize) -> Vec<String> {
    let Some(range) = statement_ranges(sql)
        .into_iter()
        .find(|range| range.end >= caret_byte)
    else {
        return vec![];
    };
    let caret = caret_byte.saturating_sub(range.start);
    let tokens = tokenize(&sql[range]);
    let mut names = BTreeSet::new();
    for group in scopes(&tokens, caret) {
        names.extend(ctes(&tokens, group).into_keys());
    }
    names.into_iter().collect()
}

pub(super) fn routine_call(sql: &str, caret: usize) -> Option<(Vec<String>, usize)> {
    if !sql[..caret].contains('(') { return None; }
    let tokens = tokenize(&sql[..caret]);
    let open = tokens
        .iter()
        .rposition(|token| token.text == "(" && token.end.is_none())?;
    let mut parts = Vec::new();
    let mut pos = open.checked_sub(1)?;
    loop {
        let token = tokens.get(pos)?;
        if !is_identifier(token.text) {
            return None;
        }
        parts.insert(0, identifier(token.text));
        let Some(separator) = pos.checked_sub(1) else {
            break;
        };
        if tokens[separator].text != "." {
            break;
        }
        pos = separator.checked_sub(1)?;
    }
    if parts.len() > 3 {
        return None;
    }
    let count = top_level(&tokens, Some(open))
        .filter(|(_, text)| *text == ",")
        .count();
    Some((parts, count + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn respects_projected_names_in_ctes_and_derived_tables() {
        let sql = "WITH c (emp_id, full_name) AS (SELECT id, name FROM people) SELECT c. FROM c";
        let caret = sql.find("c. FROM").unwrap() + 2;
        assert_eq!(
            resolve(sql, caret, "HR", "C"),
            Some(Scope::Local {
                names: vec!["EMP_ID".into(), "FULL_NAME".into()]
            })
        );
        let sql = "SELECT d. FROM (SELECT a.id, a.name AS display FROM people a) d";
        assert_eq!(
            resolve(sql, 9, "HR", "D"),
            Some(Scope::Local {
                names: vec!["ID".into(), "DISPLAY".into()]
            })
        );
    }

    #[test]
    fn wildcard_ctes_forward_single_source_metadata_without_resolving_cycles() {
        let source =
            "WITH a AS (SELECT * FROM hr.employees), b AS (SELECT * FROM a) SELECT b. FROM b";
        let caret = source.find("b. FROM").unwrap() + 2;
        assert_eq!(
            resolve(source, caret, "SCOTT", "B"),
            Some(Scope::Columns {
                owner: "HR".into(),
                table: "EMPLOYEES".into()
            })
        );
        let source = "WITH a AS (SELECT * FROM b), b AS (SELECT * FROM a) SELECT b. FROM b";
        let caret = source.find("b. FROM").unwrap() + 2;
        assert_eq!(
            resolve(source, caret, "HR", "B"),
            Some(Scope::Local { names: vec![] })
        );
    }

    #[test]
    fn mixed_projection_expands_qualified_wildcards_without_sibling_columns() {
        let sql = "SELECT d. FROM (SELECT e.*, j.*, j.job_id AS jid FROM employees e JOIN jobs j ON 1=1 JOIN departments x ON 1=1) d";
        assert_eq!(
            resolve(sql, 9, "HR", "D"),
            Some(Scope::Projected {
                names: vec!["JID".into()],
                tables: vec![
                    ("HR".into(), "EMPLOYEES".into()),
                    ("HR".into(), "JOBS".into())
                ],
            })
        );
    }

    #[test]
    fn nearest_alias_wins_and_sibling_queries_do_not_leak() {
        let sql = "SELECT (SELECT a. FROM departments a) FROM employees a";
        let caret = sql.find("a. FROM").unwrap() + 2;
        assert_eq!(
            resolve(sql, caret, "HR", "A"),
            Some(Scope::Columns {
                owner: "HR".into(),
                table: "DEPARTMENTS".into()
            })
        );
        let sql = "SELECT e. FROM employees e WHERE EXISTS (SELECT 1 FROM jobs j)";
        assert_eq!(resolve(sql, 9, "HR", "J"), None);
    }

    #[test]
    fn argument_slot_ignores_commas_in_nested_expressions_and_strings() {
        let sql = "BEGIN hr.test_api.run(lower('a,b'), ";
        assert_eq!(
            routine_call(sql, sql.len()),
            Some((vec!["HR".into(), "TEST_API".into(), "RUN".into()], 2))
        );
    }
}
