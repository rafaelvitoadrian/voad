use super::{ORACLE_KEYWORDS, is_plsql_unit};
use regex::{Match, Regex};
use std::ops::Range;
use std::sync::LazyLock;

mod profile;
mod plsql;
pub use profile::{FormatterOptions, FormatterProfiles, KeywordCase};

static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r#"--[^\r\n]*|/\*[\s\S]*?\*/|(?i:n?q)'|(?:[nN])?'(?:''|[^'])*'|"(?:""|[^"])*"|"#,
        r#"&&?[\p{L}\p{N}_$#]+\.?|:[\p{L}\p{N}_$#]+|[\p{L}_][\p{L}\p{N}\p{M}_$#]*|"#,
        r#"(?i:[0-9]+\.[0-9]+(?:e[+-]?[0-9]+)?[fd]?|(?:[0-9]+|\.[0-9]+)(?:e[+-]?[0-9]+)?[fd]?)|"#,
        r#"\(\+\)|\|\||:=|=>|<=|>=|<>|!=|\^=|~=|\*\*|\.\.|\S"#,
    ))
    .unwrap()
});

struct Token<'a> {
    text: &'a str,
    word: String,
    start: usize,
    end: usize,
}

impl Token<'_> {
    fn comment(&self) -> bool {
        self.text.starts_with("--") || self.text.starts_with("/*")
    }
}

pub(super) fn token_ranges(sql: &str) -> impl Iterator<Item = Option<Range<usize>>> {
    let mut offset = 0;
    std::iter::from_fn(move || {
        let found = TOKEN.find_at(sql, offset)?;
        let end = match found.as_str() {
            "q'" | "Q'" | "nq'" | "nQ'" | "Nq'" | "NQ'" => quoted_literal_end(sql, found),
            "'" | "\"" => None,
            "/" if sql[found.end()..].starts_with('*') => None,
            _ => Some(found.end()),
        };
        offset = end.unwrap_or(sql.len());
        Some(end.map(|end| found.start()..end))
    })
}

fn lex(sql: &str) -> Option<Vec<Token<'_>>> {
    token_ranges(sql)
        .map(|range| {
            let range = range?;
            let text = &sql[range.clone()];
            Some(Token {
                text,
                word: text.to_ascii_uppercase(),
                start: range.start,
                end: range.end,
            })
        })
        .collect()
}

fn quoted_literal_end(sql: &str, opening: Match<'_>) -> Option<usize> {
    let delimiter = sql[opening.end()..].chars().next()?;
    let closing = match delimiter {
        '[' => ']',
        '(' => ')',
        '{' => '}',
        '<' => '>',
        ch => ch,
    };
    let start = opening.end() + delimiter.len_utf8();
    let end = sql[start..].find(&format!("{closing}'"))?;
    Some(start + end + closing.len_utf8() + 1)
}

fn starts_line(sql: &str, offset: usize) -> bool {
    sql[..offset]
        .rsplit('\n')
        .next()
        .is_some_and(|line| line.trim().is_empty())
}

fn line_command(token: &Token<'_>) -> bool {
    matches!(
        token.word.as_str(),
        "DESC"
            | "DESCRIBE"
            | "PROMPT"
            | "SET"
            | "SPOOL"
            | "DEFINE"
            | "UNDEFINE"
            | "ACCEPT"
            | "WHENEVER"
            | "REM"
            | "REMARK"
            | "COLUMN"
            | "CONNECT"
            | "EXEC"
            | "EXECUTE"
            | "SHOW"
            | "PRINT"
            | "VARIABLE"
            | "VAR"
            | "EXIT"
            | "QUIT"
            | "START"
            | "HOST"
            | "PAUSE"
            | "TTITLE"
            | "BTITLE"
            | "@"
            | "/"
    )
}

/// Formats a worksheet without rewriting literals, SQL*Plus directives or statement boundaries.
#[cfg(test)]
pub fn format_sql(sql: &str, uppercase_keywords: bool, case_only: bool) -> String {
    let options = FormatterOptions { keyword_case: if uppercase_keywords { KeywordCase::Upper } else { KeywordCase::Lower }, ..Default::default() };
    format_with_options(sql, &options, case_only).unwrap_or_else(|_| sql.to_owned())
}

pub fn format_with_options(sql: &str, options: &FormatterOptions, case_only: bool) -> Result<String, String> {
    options.validate()?;
    let Some(tokens) = lex(sql) else {
        return Ok(sql.to_owned());
    };
    let tokens = &tokens[..];
    let mut result = String::with_capacity(sql.len());
    let mut cursor = 0;
    let mut start = 0;
    while start < tokens.len() {
        let Some(first) = (start..tokens.len()).find(|&index| !tokens[index].comment()) else {
            break;
        };
        let first_token = &tokens[first];
        let start_byte = tokens[start].start;
        result.push_str(&sql[cursor..start_byte]);
        if line_command(first_token)
            && (starts_line(sql, first_token.start) || first_token.text == "/")
        {
            let end = sql[first_token.end..]
                .find('\n')
                .map_or(sql.len(), |pos| first_token.end + pos);
            let count = tokens[first..].partition_point(|token| token.start < end);
            start = first + count;
            cursor = tokens[start - 1].end.max(end);
            result.push_str(&sql[start_byte..cursor]);
            continue;
        }

        let plsql = (matches!(first_token.word.as_str(), "CREATE" | "BEGIN" | "DECLARE")
            && is_plsql_unit(&sql[first_token.start..]))
            || matches!(first_token.word.as_str(), "PROCEDURE" | "FUNCTION" | "PACKAGE");
        let slash = |token: &Token<'_>| {
            token.text == "/"
                && starts_line(sql, token.start)
                && sql[token.end..]
                    .split('\n')
                    .next()
                    .is_some_and(|line| line.trim().is_empty())
        };
        let separator = (first..tokens.len())
            .find(|&index| slash(&tokens[index]) || (!plsql && tokens[index].text == ";"));
        let end = separator.map_or(tokens.len(), |index| index + 1);
        cursor = tokens[end - 1].end;
        let body_end = separator
            .filter(|&index| slash(&tokens[index]))
            .unwrap_or(end);
        let segment = &tokens[start..body_end];
        let body_end_byte = segment.last().map_or(start_byte, |token| token.end);
        let statement = &sql[start_byte..body_end_byte];
        let structured = !plsql
            && matches!(
                first_token.word.as_str(),
                "SELECT" | "WITH" | "INSERT" | "UPDATE" | "DELETE" | "MERGE"
            );
        if structured && !case_only && balanced_parentheses(segment) {
            let formatted = layout(sql, segment, options);
            if same_tokens(segment, &formatted) {
                result.push_str(&formatted);
            } else {
                result.push_str(statement);
            }
        } else if plsql && !case_only && !balanced_parentheses(segment) {
            result.push_str(statement);
        } else if plsql && !case_only {
            let formatted = plsql::layout(sql, segment, options);
            if same_tokens(segment, &formatted) { result.push_str(&formatted); }
            else { result.push_str(statement); }
        } else if !segment.is_empty() {
            write_case(sql, segment, options, &mut result);
        }
        result.push_str(&sql[body_end_byte..cursor]);
        start = end;
    }
    result.push_str(&sql[cursor..]);
    Ok(result)
}

fn balanced_parentheses(tokens: &[Token<'_>]) -> bool {
    let mut depth = 0usize;
    for token in tokens {
        match token.text {
            "(" => depth += 1,
            ")" if depth == 0 => return false,
            ")" => depth -= 1,
            _ => {}
        }
    }
    depth == 0
}

fn same_tokens(original: &[Token<'_>], formatted: &str) -> bool {
    lex(formatted).is_some_and(|tokens| {
        original.len() == tokens.len()
            && original
                .iter()
                .zip(tokens)
                .all(|(old, new)| old.text == new.text
                    || (ORACLE_KEYWORDS.contains(&old.word.as_str()) && old.text.eq_ignore_ascii_case(new.text)))
    })
}

fn keyword_case(out: &mut String, tokens: &[Token<'_>], index: usize, options: &FormatterOptions) {
    let token = &tokens[index];
    let previous = index.checked_sub(1).map(|i| tokens[i].text);
    let next = tokens.get(index + 1).map(|token| token.text);
    if previous != Some(".") && next != Some(".") && ORACLE_KEYWORDS.contains(&token.word.as_str())
    {
        match options.keyword_case {
            KeywordCase::Upper => out.push_str(&token.word),
            KeywordCase::Lower => out.push_str(&token.text.to_ascii_lowercase()),
            KeywordCase::Preserve => out.push_str(token.text),
        }
    } else {
        out.push_str(token.text);
    }
}

fn write_case(sql: &str, tokens: &[Token<'_>], options: &FormatterOptions, out: &mut String) {
    let mut end = tokens[0].start;
    for (index, token) in tokens.iter().enumerate() {
        out.push_str(&sql[end..token.start]);
        keyword_case(out, tokens, index, options);
        end = token.end;
    }
}

#[derive(Default)]
struct Level {
    indent: usize,
    query: bool,
    list: bool,
    projection: bool,
    on: bool,
    case_depth: usize,
    between: bool,
}

impl Level {
    fn content_indent(&self) -> usize {
        self.indent + usize::from(self.list || self.on) + self.case_depth
    }
}

fn multiline_projection(tokens: &[Token<'_>], width_limit: usize) -> bool {
    let mut depth = 0usize;
    let mut width = 0usize;
    for token in tokens {
        match token.word.as_str() {
            "FROM" | "INTO" | ";" | ")" if depth == 0 => break,
            "," | "CASE" if depth == 0 => return true,
            "(" => depth += 1,
            ")" => depth -= 1,
            _ => {}
        }
        width += token.text.len() + 1;
        if width > width_limit {
            return true;
        }
    }
    false
}

fn layout(sql: &str, tokens: &[Token<'_>], options: &FormatterOptions) -> String {
    let mut out = String::new();
    let eol = if sql.contains("\r\n") { "\r\n" } else { "\n" };
    let mut levels = vec![Level {
        query: true,
        ..Level::default()
    }];
    let mut break_after = false;
    for (index, token) in tokens.iter().enumerate() {
        let previous = index.checked_sub(1).map(|index| &tokens[index]);
        let next = tokens
            .get(index + 1)
            .map_or("", |token| token.word.as_str());
        let word = token.word.as_str();
        let prior = previous.map_or("", |token| token.word.as_str());
        let mut close_query = None;
        if word == ")" {
            let closed = levels.pop().unwrap();
            if closed.query {
                close_query = Some(closed.indent - 1);
            }
        }
        let level = levels.last_mut().unwrap();
        let qualified = prior == "." || next == ".";
        let modifier = matches!(word, "ALL" | "DISTINCT" | "UNIQUE") && prior == "SELECT";
        let previous_break = break_after && !modifier;
        if !modifier {
            break_after = false;
        }
        let mut indent = level.content_indent();
        let mut new_line = previous_break;
        if let Some(close) = close_query {
            indent = close;
            new_line = true;
        } else if !qualified && !token.comment() {
            match word {
                "SELECT" => {
                    new_line = prior != "(" || level.query;
                    indent = level.indent;
                    level.projection = true;
                    level.list = options.vertical_projection || multiline_projection(&tokens[index + 1..], options.projection_width);
                    level.on = false;
                    break_after = level.list;
                }
                "CASE" => level.case_depth += 1,
                "WHEN" | "ELSE" if level.case_depth > 0 => new_line = true,
                "END" if level.case_depth > 0 => {
                    level.case_depth -= 1;
                    indent = level.content_indent();
                    new_line = true;
                }
                "BETWEEN" => level.between = true,
                "AND" if level.between => level.between = false,
                "AND" | "OR"
                    if level.query
                        && level.case_depth == 0
                        && !(word == "OR" && next == "REPLACE") =>
                {
                    indent = level.content_indent() + 1;
                    new_line = true;
                }
                "ON" if level.query && level.case_depth == 0 => {
                    level.on = true;
                    indent = level.content_indent();
                    new_line = true;
                }
                _ if level.query && level.case_depth == 0 && clause(word, prior, next) => {
                    level.projection = false;
                    level.list = word == "SET";
                    level.on = false;
                    level.between = false;
                    indent = level.indent;
                    new_line = true;
                }
                "," if level.list && level.case_depth == 0 => {
                    if level.projection && options.leading_commas {
                        new_line = true;
                    } else {
                        break_after = true;
                    }
                }
                _ => {}
            }
        }
        if let Some(previous) = previous {
            let gap = &sql[previous.end..token.start];
            let inline_comment = token.comment() && !gap.contains('\n');
            let hint = token.text.starts_with("/*+") || token.text.starts_with("--+");
            if inline_comment && !previous.text.starts_with("--") {
                out.push(' ');
                break_after |= previous_break;
            } else if new_line
                || previous.text.starts_with("--")
                || ((previous.comment() || token.comment()) && gap.contains('\n'))
            {
                out.push_str(eol);
                if options.preserve_blank_lines && gap.bytes().filter(|&ch| ch == b'\n').count() > 1 {
                    out.push_str(eol);
                }
                out.push_str(&options.indentation(indent));
            } else if needs_space(previous.text, token.text, gap) {
                out.push(' ');
            }
            if hint && inline_comment {
                break_after |= level.list && prior == "SELECT";
            }
        }
        keyword_case(&mut out, tokens, index, options);
        if word == "(" {
            let query = tokens[index + 1..]
                .iter()
                .find(|item| !item.comment())
                .is_some_and(|item| matches!(item.word.as_str(), "SELECT" | "WITH"));
            levels.push(Level {
                indent: if query { indent + 1 } else { indent },
                query,
                ..Level::default()
            });
            break_after = query;
        }
    }
    out
}

fn clause(word: &str, prior: &str, next: &str) -> bool {
    match word {
        "FROM" | "WHERE" | "HAVING" | "UNION" | "INTERSECT" | "MINUS" | "VALUES" | "RETURNING"
        | "FETCH" | "OFFSET" | "SET" => true,
        "GROUP" | "CONNECT" => next == "BY",
        "ORDER" => matches!(next, "BY" | "SIBLINGS"),
        "PIVOT" | "UNPIVOT" => matches!(next, "(" | "XML" | "INCLUDE" | "EXCLUDE"),
        "SEARCH" => matches!(next, "BREADTH" | "DEPTH"),
        "START" => next == "WITH",
        "FOR" => next == "UPDATE",
        "INNER" | "LEFT" | "RIGHT" | "FULL" | "CROSS" | "NATURAL" => {
            matches!(next, "JOIN" | "OUTER") && prior != "NATURAL"
        }
        "JOIN" => !matches!(
            prior,
            "INNER" | "LEFT" | "RIGHT" | "FULL" | "OUTER" | "CROSS" | "NATURAL"
        ),
        _ => false,
    }
}

fn needs_space(left: &str, right: &str, gap: &str) -> bool {
    if matches!(right, "," | ";" | ")" | "." | "@")
        || matches!(left, "(" | "." | "@" | "%")
        || right == "%"
        || right == "(+)"
    {
        return false;
    }
    if matches!(
        left,
        "=" | "!=" | "<>" | "<" | ">" | "<=" | ">=" | ":=" | "=>" | "||"
    ) || matches!(
        right,
        "=" | "!=" | "<>" | "<" | ">" | "<=" | ">=" | ":=" | "=>" | "||"
    ) || left == ","
    {
        return true;
    }
    !gap.is_empty()
}

pub(crate) fn map_formatted_offsets<const N: usize>(
    before: &str,
    after: &str,
    offsets: [usize; N],
) -> [usize; N] {
    let (Some(old), Some(new)) = (lex(before), lex(after)) else {
        return offsets;
    };
    offsets.map(|offset| {
        let index = old.partition_point(|token| token.end < offset);
        match (old.get(index), new.get(index)) {
            (Some(old), Some(new)) if offset >= old.start => new.start + offset - old.start,
            (Some(_), Some(new)) => new.start,
            _ => after
                .len()
                .saturating_sub(before.len().saturating_sub(offset)),
        }
    })
}

#[cfg(test)]
mod corpus_tests {
    use super::*;

    #[test]
    fn original_toad_examples_preserve_tokens_and_reach_a_stable_layout() {
        macro_rules! examples { ($($name:literal),*) => { [$(($name, include_bytes!(concat!("../../tests/fixtures/formatter/toad/", $name)).as_slice())),*] }; }
        for (name, bytes) in examples!("Commas.sql", "ParamDecls.sql", "Parens.sql", "Linefeeds.sql", "Tabs.sql", "AndOr.sql", "DML.sql", "AddMul.sql", "Variables.sql", "VarDecls.sql", "Assign.sql", "Params.sql", "Styles.sql", "Indenting.sql", "Keywords.sql", "Comments.sql", "Margin.sql", "OtherLists.sql") {
            let original = String::from_utf8_lossy(bytes);
            let formatted = format_sql(&original, true, false);
            assert!(same_tokens(&lex(&original).unwrap(), &formatted), "{name}");
            assert_eq!(format_sql(&formatted, true, false), formatted, "{name}");
        }
    }

    #[test]
    fn profile_options_control_case_indentation_tabs_and_then_without_modifying_literals() {
        let sql = "DECLARE v VARCHAR2(20) := 'MiXeD'; BEGIN IF v IS NOT NULL THEN NULL; END IF; END;";
        let options = FormatterOptions { keyword_case: KeywordCase::Lower, indent_spaces: 2, then_on_new_line: true, ..Default::default() };
        let formatted = format_with_options(sql, &options, false).unwrap();
        assert!(formatted.contains("declare\n  v varchar2(20) := 'MiXeD';\nbegin\n  if v is not null\n  then\n    null;"), "{formatted}");
        let tabbed = FormatterOptions { use_tabs: true, keyword_case: KeywordCase::Preserve, ..options.clone() };
        assert!(format_with_options(sql, &tabbed, false).unwrap().contains("\n\tv VARCHAR2(20) := 'MiXeD';"));
        let case_only = format_with_options(sql, &options, true).unwrap();
        assert_eq!(case_only, "declare v varchar2(20) := 'MiXeD'; begin if v is not null then null; end if; end;");
        assert_eq!(format_with_options(sql, &FormatterOptions { keyword_case: KeywordCase::Preserve, ..options }, true).unwrap(), sql);
        assert!(format_with_options(sql, &FormatterOptions { indent_spaces: 0, ..Default::default() }, false).is_err());
    }
}

#[test]
fn profile_select_lists_keep_function_arguments_and_comments() {
    let profile = FormatterOptions { vertical_projection:true, leading_commas:true, ..Default::default() };
    let sql="select a, coalesce(b, 0) as b, 'x,y' as c from t where a between 1 and 3 and b is not null";
    let output=format_with_options(sql,&profile,false).unwrap();
    assert_eq!(output.lines().filter(|s|s.trim_start().starts_with(',')).count(),2,"{output}");
    assert_eq!(format_with_options(&output,&profile,false).unwrap(),output);
    let old: FormatterOptions=serde_json::from_str(r#"{"keyword_case":"Upper","indent_spaces":4,"use_tabs":false,"projection_width":88,"then_on_new_line":false,"preserve_blank_lines":true}"#).unwrap();
    assert_eq!(old,FormatterOptions::default());
    assert_eq!(format_with_options("select 'unterminated",&profile,false).unwrap(),"select 'unterminated");
}

#[test]
fn format56_hierarchical_and_analytic_clauses() {
    let sql = "select t.depth, sum(x) over (order by x rows between unbounded preceding and current row) from t start with id=1 connect by nocycle prior id=pid order siblings by id";
    let out = format_sql(sql, true, false);
    assert!(
        out.contains("t.depth")
            && out.contains("UNBOUNDED PRECEDING AND CURRENT ROW")
            && out.contains("ORDER SIBLINGS BY id"),
        "{out}"
    );
    assert_eq!(out, format_sql(&out, true, false));
}
