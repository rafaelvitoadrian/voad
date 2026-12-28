use std::ops::Range;

use eframe::egui;
#[cfg(test)]
use regex::{Regex, RegexBuilder};

pub fn char_to_byte(text: &str, index: usize) -> usize {
    if text.is_ascii() { return index.min(text.len()); }
    text.char_indices()
        .nth(index)
        .map_or(text.len(), |(byte, _)| byte)
}

pub fn byte_to_char(text: &str, index: usize) -> usize {
    text[..index].chars().count()
}

pub fn cursor_range(ctx: &egui::Context, id: egui::Id) -> Option<Range<usize>> {
    egui::TextEdit::load_state(ctx, id)?
        .cursor
        .char_range()
        .map(|range| {
            let range = range.as_sorted_char_range();
            range.start.0..range.end.0
        })
}

pub(super) fn caret_position(ctx: &egui::Context, id: egui::Id) -> Option<usize> {
    egui::TextEdit::load_state(ctx, id)?
        .cursor.char_range().map(|range| range.primary.index.0)
}

pub fn set_cursor(ctx: &egui::Context, id: egui::Id, range: Range<usize>) {
    let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(range.start),
            egui::text::CCursor::new(range.end),
        )));
    egui::TextEdit::store_state(ctx, id, state);
    ctx.memory_mut(|memory| memory.request_focus(id));
}

pub fn statement_at_cursor(sql: &str, cursor: Option<Range<usize>>) -> String {
    let Some(cursor) = cursor else {
        return crate::sql_engine::split_statements(sql)
            .into_iter()
            .next()
            .unwrap_or_default();
    };
    if !cursor.is_empty() {
        return sql[char_to_byte(sql, cursor.start)..char_to_byte(sql, cursor.end)]
            .trim()
            .to_owned();
    }
    let position = char_to_byte(sql, cursor.start);
    let ranges = crate::sql_engine::statement_ranges(sql);
    ranges
        .iter()
        .find(|range| position <= range.end)
        .or_else(|| ranges.last())
        .map(|range| sql[range.clone()].to_owned())
        .unwrap_or_default()
}

fn identifier_char(ch: char) -> bool {
    ch.is_alphanumeric() || matches!(ch, '_' | '$' | '#')
}

pub fn word_range(sql: &str, position: usize, qualified: bool) -> Range<usize> {
    let byte = char_to_byte(sql, position);
    let valid = |ch| identifier_char(ch) || (qualified && matches!(ch, '.' | '"'));
    let prefix = sql[..byte]
        .chars()
        .rev()
        .take_while(|ch| valid(*ch))
        .count();
    let suffix = sql[byte..].chars().take_while(|ch| valid(*ch)).count();
    position.saturating_sub(prefix)..position + suffix
}

#[cfg(test)]
pub fn find_pattern(needle: &str, case_sensitive: bool) -> Option<Regex> {
    if needle.is_empty() {
        return None;
    }
    RegexBuilder::new(&regex::escape(needle))
        .case_insensitive(!case_sensitive)
        .build()
        .ok()
}

#[cfg(test)]
pub fn find_next(text: &str, pattern: &Regex, from: usize) -> Option<Range<usize>> {
    let byte = char_to_byte(text, from);
    let found = pattern.find_at(text, byte).or_else(|| pattern.find(text))?;
    Some(byte_to_char(text, found.start())..byte_to_char(text, found.end()))
}

#[derive(Default)]
pub(super) struct FindSelection {
    text: String,
    range: Option<Range<usize>>,
}

impl FindSelection {
    pub(super) fn capture(&mut self, text: &str, range: Option<Range<usize>>) {
        self.text = text.into();
        self.range = range.filter(|range| range.start < range.end && range.end <= text.chars().count());
    }

    pub(super) fn range(&self, text: &str) -> Option<Range<usize>> {
        (self.text == text).then(|| self.range.clone()).flatten()
    }

    pub(super) fn updated(&mut self, text: &str, range: Range<usize>) {
        self.text = text.into();
        self.range = Some(range);
    }
}

#[cfg(test)]
pub(super) fn find_in_scope(text: &str, pattern: &Regex, scope: Range<usize>, from: usize, backwards: bool) -> Option<Range<usize>> {
    if scope.start > scope.end || scope.end > text.chars().count() { return None; }
    let start = char_to_byte(text, scope.start);
    let end = char_to_byte(text, scope.end);
    let scoped = &text[start..end];
    let position = from.clamp(scope.start, scope.end) - scope.start;
    let found = if backwards { find_previous(scoped, pattern, position) } else { find_next(scoped, pattern, position) }?;
    Some(scope.start + found.start..scope.start + found.end)
}

#[cfg(test)]
pub(super) fn find_previous(text: &str, pattern: &Regex, from: usize) -> Option<Range<usize>> {
    let byte = char_to_byte(text, from);
    let found = pattern
        .find_iter(text)
        .take_while(|matched| matched.end() <= byte)
        .last()
        .or_else(|| pattern.find_iter(text).last())?;
    Some(byte_to_char(text, found.start())..byte_to_char(text, found.end()))
}

pub fn goto_line(text: &str, line: usize) -> Option<usize> {
    if line == 0 {
        return None;
    }
    let mut position = 0;
    for _ in 1..line {
        position += text[position..].find('\n')? + 1;
    }
    Some(byte_to_char(text, position))
}

pub fn replace_selection(text: &mut String, range: Range<usize>, replacement: &str) -> usize {
    let start = char_to_byte(text, range.start);
    let end = char_to_byte(text, range.end);
    text.replace_range(start..end, replacement);
    range.start + replacement.chars().count()
}

pub(super) fn comment_lines(
    text: &mut String,
    range: Range<usize>,
    uncomment: bool,
) -> Range<usize> {
    let start = char_to_byte(text, range.start);
    let end = char_to_byte(text, range.end);
    let line_start = text[..start].rfind('\n').map_or(0, |pos| pos + 1);
    let line_end = if end > start && text.as_bytes().get(end - 1) == Some(&b'\n') {
        end
    } else {
        text[end..]
            .find('\n')
            .map_or(text.len(), |pos| end + pos + 1)
    };
    let mut replacement = String::new();
    for line in text[line_start..line_end].split_inclusive('\n') {
        if uncomment {
            let trimmed = line.trim_start_matches([' ', '\t']);
            let indent = line.len() - trimmed.len();
            replacement.push_str(&line[..indent]);
            replacement.push_str(trimmed.strip_prefix("--").unwrap_or(trimmed));
        } else {
            replacement.push_str("--");
            replacement.push_str(line);
        }
    }
    let start = byte_to_char(text, line_start);
    let end = start + replacement.chars().count();
    text.replace_range(line_start..line_end, &replacement);
    start..end
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_the_statement_at_the_caret_or_the_unicode_selection() {
        let text = "SELECT 'æ' FROM DUAL;\nSELECT 2 FROM DUAL;";
        assert_eq!(statement_at_cursor(text, Some(8..9)), "æ");
        assert_eq!(
            statement_at_cursor(text, Some(29..29)),
            "SELECT 2 FROM DUAL"
        );
        assert_eq!(statement_at_cursor("   ", None), "");
    }

    #[test]
    fn finds_literal_matches_and_wraps_without_splitting_unicode() {
        let text = "é Foo.\nfoo. suffix";
        let pattern = find_pattern("FOO.", false).unwrap();
        assert_eq!(find_next(text, &pattern, 7), Some(7..11));
        assert_eq!(find_next(text, &pattern, 16), Some(2..6));
        assert_eq!(find_previous(text, &pattern, 7), Some(2..6));
        assert_eq!(find_previous(text, &pattern, 1), Some(7..11));
        assert!(find_previous(text, &find_pattern("missing", false).unwrap(), 4).is_none());
        assert!(find_next(text, &find_pattern("FOO.", true).unwrap(), 0).is_none());
        assert!(find_pattern("", false).is_none());
        assert_eq!(goto_line(text, 2), Some(7));
        assert_eq!(goto_line(text, 3), None);
    }

    #[test]
    fn selected_search_wraps_inside_unicode_scope_and_excludes_partial_matches() {
        let text = "foo é foo\nFOO foo";
        let pattern = find_pattern("foo", false).unwrap();
        assert_eq!(find_in_scope(text, &pattern, 6..13, 0, false), Some(6..9));
        assert_eq!(find_in_scope(text, &pattern, 6..13, 9, false), Some(10..13));
        assert_eq!(find_in_scope(text, &pattern, 6..13, 13, false), Some(6..9));
        assert_eq!(find_in_scope(text, &pattern, 6..13, 6, true), Some(10..13));
        assert_eq!(find_in_scope(text, &pattern, 7..12, 7, false), None);
        assert_eq!(find_in_scope(text, &pattern, 99..100, 0, false), None);
        assert_eq!(find_in_scope(text, &pattern, 6..6, 6, false), None);
    }

    #[test]
    fn selection_scope_is_invalidated_by_external_edits_and_tracks_replacements() {
        let mut selection = FindSelection::default();
        let mut text = "é foo foo tail".to_owned();
        selection.capture(&text, Some(2..9));
        assert_eq!(selection.range(&text), Some(2..9));
        let end = replace_selection(&mut text, 2..5, "$1");
        selection.updated(&text, 2..8);
        assert_eq!(end, 4);
        assert_eq!(text, "é $1 foo tail");
        assert_eq!(selection.range(&text), Some(2..8));
        text.insert(0, 'x');
        assert!(selection.range(&text).is_none());
        selection.capture(&text, Some(0..0));
        assert!(selection.range(&text).is_none());
        selection.capture(&text, Some(1..99));
        assert!(selection.range(&text).is_none());
    }

    #[test]
    fn comment_keeps_unicode_crlf_and_excludes_the_unselected_line() {
        let original = "  SELECT 'é';\r\nSELECT 2;\r\nSELECT 3;";
        let mut sql = original.to_owned();
        let end = goto_line(&sql, 3).unwrap();
        let selected = comment_lines(&mut sql, 3..end, false);
        assert_eq!(sql, "--  SELECT 'é';\r\n--SELECT 2;\r\nSELECT 3;");
        comment_lines(&mut sql, selected, true);
        assert_eq!(sql, original);
        comment_lines(&mut sql, 0..0, true);
        assert_eq!(sql, original);
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum BindType {
    #[default]
    Text,
    Number,
    Date,
    Timestamp,
    Raw,
    Null,
}

pub(super) struct BindInput {
    pub name: String,
    pub text: String,
    pub kind: BindType,
}

impl BindInput {
    pub fn value(&self) -> anyhow::Result<oracle_rs::Value> {
        use oracle_rs::Value;
        Ok(match self.kind {
            BindType::Text => Value::String(self.text.clone()),
            BindType::Number => {
                let text = self.text.trim();
                if let Ok(integer) = text.parse::<i64>() {
                    Value::Integer(integer)
                } else {
                    let number = text
                        .parse::<f64>()
                        .ok()
                        .filter(|n| n.is_finite())
                        .ok_or_else(|| anyhow::anyhow!("{} requires a valid number", self.name))?;
                    Value::Float(number)
                }
            }
            BindType::Raw => {
                let hex = self.text.split_whitespace().collect::<String>();
                anyhow::ensure!(
                    !hex.is_empty()
                        && hex.len().is_multiple_of(2)
                        && hex.bytes().all(|b| b.is_ascii_hexdigit()),
                    "{} requires two hexadecimal digits per byte",
                    self.name
                );
                Value::Bytes(
                    (0..hex.len())
                        .step_by(2)
                        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16))
                        .collect::<Result<Vec<_>, _>>()?,
                )
            }
            BindType::Date | BindType::Timestamp => {
                use chrono::{Datelike, NaiveDate, NaiveDateTime, Timelike};
                use oracle_rs::types::{OracleDate, OracleTimestamp};
                let raw = self.text.trim();
                let dt = NaiveDateTime::parse_from_str(raw, "%Y-%m-%d %H:%M:%S%.f")
                    .or_else(|_| {
                        NaiveDate::parse_from_str(raw, "%Y-%m-%d")
                            .map(|d| d.and_time(chrono::NaiveTime::MIN))
                    })
                    .map_err(|_| {
                        anyhow::anyhow!("{} requires YYYY-MM-DD or YYYY-MM-DD HH:MM:SS", self.name)
                    })?;
                let ns = dt.nanosecond();
                anyhow::ensure!(
                    (1..=9999).contains(&dt.year())
                        && ns < 1_000_000_000
                        && ns.is_multiple_of(1000)
                        && (ns == 0 || self.kind == BindType::Timestamp),
                    "{} requires a valid year and precision (DATE seconds, TIMESTAMP microseconds)",
                    self.name
                );
                let (y, m, d, h, i, sec) = (
                    dt.year(),
                    dt.month() as u8,
                    dt.day() as u8,
                    dt.hour() as u8,
                    dt.minute() as u8,
                    dt.second() as u8,
                );
                if self.kind == BindType::Date {
                    Value::Date(OracleDate::new(y, m, d, h, i, sec))
                } else {
                    Value::Timestamp(OracleTimestamp::new(y, m, d, h, i, sec, ns / 1000))
                }
            }
            BindType::Null => Value::Null,
        })
    }
}

pub(super) fn bind_inputs(sql: &str) -> Vec<BindInput> {
    let mut seen = std::collections::HashSet::new();
    crate::sql_engine::bind_names(sql)
        .into_iter()
        .filter(|n| seen.insert(n.clone()))
        .map(|name| BindInput {
            name,
            text: String::new(),
            kind: BindType::Text,
        })
        .collect()
}

pub(super) fn bind_values(
    sql: &str,
    inputs: &[BindInput],
) -> anyhow::Result<Vec<oracle_rs::Value>> {
    let mut names = crate::sql_engine::bind_names(sql);
    if crate::sql_engine::is_plsql_unit(sql) {
        let mut seen = std::collections::HashSet::new();
        names.retain(|n| seen.insert(n.clone()));
    }
    names
        .iter()
        .map(|name| {
            inputs
                .iter()
                .find(|input| &input.name == name)
                .ok_or_else(|| anyhow::anyhow!("Bind variable {name} has no value"))?
                .value()
        })
        .collect()
}

pub(super) fn argument_placeholders(parameters: &[crate::db::editor::RoutineParameter]) -> (String, Range<usize>) {
    let mut first = 0..0;
    let mut arguments = Vec::with_capacity(parameters.len());
    for parameter in parameters {
        let label = crate::db::sql_identifier(&parameter.name);
        let value = if parameter.mode == "IN" { "NULL".to_owned() }
            else { format!("{}_value", parameter.name.to_lowercase()) };
        if arguments.is_empty() {
            let start = label.chars().count() + " => ".len();
            first = start..start + value.chars().count();
        }
        arguments.push(format!("{label} => {value}"));
    }
    (arguments.join(", "), first)
}

pub(super) struct Completion {
    pub range: Range<usize>,
    pub caret: usize,
    pub scope: crate::db::editor::Scope,
    pub reveal_selection: bool,
    pub entries: Vec<crate::db::editor::Suggestion>,
    pub selected: usize,
}

pub(super) fn completion_request(
    sql: &str,
    caret: usize,
    schema: &str,
    ignore_aliases: bool,
) -> Option<(Range<usize>, String, crate::db::editor::Scope)> {
    use crate::db::editor::Scope;
    let byte = char_to_byte(sql, caret);
    let needs_scan = sql[..byte].contains(['\'', '"']) || sql[..byte].contains("/*") || sql[..byte].contains("--");
    if caret > sql.chars().count() || needs_scan && crate::sql_engine::code_tokens(sql).take_while(|token| token.start() < byte).any(|token| {
        let text = token.as_str();
        token.start() < byte && (
            (byte <= token.end() && text.starts_with("--"))
            || (byte < token.end() && (text.starts_with("/*") || text.contains('\'') || text.starts_with('"')))
            || text == "'" || text == "\""
            || (text == "/" && sql[token.start()..].starts_with("/*"))
        )
    }) {
        return None;
    }
    let range = word_range(sql, caret, false);
    let start = char_to_byte(sql, range.start);
    let prefix = sql[start..byte].to_ascii_uppercase();
    let previous = sql[..start].trim_end();
    use super::completion_scope::identifier;
    if let Some(left) = previous.strip_suffix('.') {
        let expr = left
            .rsplit(|ch: char| !(ch.is_alphanumeric() || matches!(ch, '_' | '$' | '#' | '.' | '"')))
            .next()
            .unwrap_or_default();
        let (owner, name) = expr
            .rsplit_once('.')
            .map(|(owner, name)| (Some(identifier(owner)), identifier(name)))
            .unwrap_or((None, identifier(expr)));
        let before = left.strip_suffix(expr).unwrap_or_default().trim_end();
        let relation_position = before.split_whitespace().next_back().is_some_and(|word| {
            ["FROM", "JOIN", "INTO", "UPDATE", "TABLE"].iter().any(|keyword| word.eq_ignore_ascii_case(keyword))
        });
        if owner.is_none() && !ignore_aliases && !relation_position
            && let Some(scope) = super::completion_scope::resolve(sql, byte, schema, &name)
        {
            return Some((range, prefix, scope));
        }
        return Some((range, prefix, Scope::Qualified { name, owner }));
    }
    let after = previous
        .split_whitespace()
        .next_back()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let scope = if matches!(
        after.as_str(),
        "FROM" | "JOIN" | "INTO" | "UPDATE" | "TABLE"
    ) {
        Scope::Objects
    } else {
        Scope::Any
    };
    Some((range, prefix, scope))
}

pub(super) fn remap_bookmarks(bookmarks: &mut [Option<usize>; 10], before: &str, after: &str) {
    let prefix = before.chars().zip(after.chars()).take_while(|(old, new)| old == new).count();
    let old_tail = &before[char_to_byte(before, prefix)..];
    let new_tail = &after[char_to_byte(after, prefix)..];
    let suffix = old_tail.chars().rev().zip(new_tail.chars().rev())
        .take_while(|(old, new)| old == new).count();
    let old_end = prefix + old_tail.chars().count() - suffix;
    let new_end = prefix + new_tail.chars().count() - suffix;
    for bookmark in bookmarks.iter_mut().flatten() {
        if *bookmark >= old_end {
            *bookmark = new_end + (*bookmark - old_end);
        } else if *bookmark >= prefix {
            *bookmark = prefix;
        }
    }
}

pub(super) fn common_completion_prefix(entries: &[crate::db::editor::Suggestion]) -> Option<&str> {
    let first = entries.first()?.name.as_str();
    if entries.len() < 2 || !first.chars().all(identifier_char) {
        return None;
    }
    let mut remaining = first;
    for entry in &entries[1..] {
        let bytes = remaining.chars().zip(entry.name.chars())
            .take_while(|(left, right)| left.eq_ignore_ascii_case(right))
            .map(|(ch, _)| ch.len_utf8()).sum();
        remaining = &remaining[..bytes];
    }
    Some(remaining)
}

pub(super) fn snippet_at_cursor(sql: &str, cursor: Option<Range<usize>>) -> String {
    let range = snippet_range(sql, cursor);
    sql[char_to_byte(sql, range.start)..char_to_byte(sql, range.end)].to_owned()
}

pub(super) fn snippet_range(sql: &str, cursor: Option<Range<usize>>) -> Range<usize> {
    let ranges = crate::sql_engine::statement_ranges(sql);
    let position = cursor.as_ref().map_or(0, |range| char_to_byte(sql, range.start));
    let statement = ranges.iter().find(|range| position <= range.end)
        .or_else(|| ranges.last()).cloned().unwrap_or(0..0);
    let bytes = match cursor {
        Some(range) if !range.is_empty() => char_to_byte(sql, range.start)..char_to_byte(sql, range.end),
        Some(_) if statement.contains(&position) && crate::sql_engine::is_plsql_unit(&sql[statement.clone()]) => {
            let mut start = None;
            for token in crate::sql_engine::code_tokens(&sql[statement.clone()]) {
                let start_byte = statement.start + token.start();
                if start_byte > position || (start_byte == position && token.as_str() == ";") {
                    break;
                }
                let word = token.as_str().to_ascii_uppercase();
                if word == ";" {
                    start = None;
                } else if matches!(word.as_str(), "SELECT" | "INSERT" | "UPDATE" | "DELETE" | "MERGE")
                    && start.is_none()
                {
                    start = Some(statement.start + token.start());
                }
            }
            if let Some(start) = start {
                let end = crate::sql_engine::code_tokens(&sql[position..statement.end])
                    .find(|token| token.as_str() == ";")
                    .map_or(statement.end, |token| position + token.start());
                start..end
            } else {
                statement
            }
        }
        _ => statement,
    };
    let content = &sql[bytes.clone()];
    let start = bytes.start + (content.len() - content.trim_start().len());
    byte_to_char(sql, start)..byte_to_char(sql, start + content.trim().len())
}

pub(super) fn hex_document(bytes: &[u8]) -> String {
    bytes
        .chunks(16)
        .map(|row| {
            row.iter()
                .map(|byte| format!("{byte:02X}"))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn load_document(path: &str, hex: bool) -> std::io::Result<String> {
    if hex {
        std::fs::read(path).map(|bytes| hex_document(&bytes))
    } else {
        std::fs::read_to_string(path)
    }
}

pub(super) fn save_document(path: &str, text: &str, hex: bool) -> std::io::Result<()> {
    if !hex {
        return std::fs::write(path, text);
    }
    let data = text
        .split_whitespace()
        .map(|byte| {
            if byte.len() != 2 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "Use two hexadecimal digits per byte.",
                ));
            }
            u8::from_str_radix(byte, 16)
                .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidInput, error))
        })
        .collect::<std::io::Result<Vec<_>>>()?;
    std::fs::write(path, data)
}

#[cfg(test)]
mod completion_tests {
    use super::*;
    use crate::db::editor::Scope;
    #[test]
    fn alias_lookup_ignores_literals_and_can_bypass_statement_aliases() {
        let sql = "SELECT e. FROM employees e JOIN departments d ON d.department_id = e.department_id";
        let caret = "SELECT e.".len();
        assert_eq!(completion_request(sql, caret, "HR", false).unwrap().2,
            Scope::Columns { owner: "HR".into(), table: "EMPLOYEES".into() });
        assert_eq!(completion_request(sql, caret, "HR", true).unwrap().2,
            Scope::Qualified { name: "E".into(), owner: None });
        let sql = "SELECT d. FROM employees JOIN departments d ON 1=1";
        assert_eq!(completion_request(sql, caret, "HR", false).unwrap().2,
            Scope::Columns { owner: "HR".into(), table: "DEPARTMENTS".into() });
        let sql = "SELECT e. FROM dual -- FROM employees e";
        assert_eq!(completion_request(sql, caret, "HR", false).unwrap().2,
            Scope::Qualified { name: "E".into(), owner: None });
        for sql in ["SELECT 'unfinished", "SELECT \"unfinished", "SELECT 1 -- EMP", "SELECT /* unfinished"] {
            assert!(completion_request(sql, sql.chars().count(), "HR", false).is_none(), "{sql}");
        }
    }

    #[test]
    fn recognizes_from_context_aliases_and_qualified_names() {
        let sql = "SELECT * FROM ";
        assert_eq!(
            completion_request(sql, sql.len(), "HR", false).unwrap().2,
            Scope::Objects
        );
        let sql = "SELECT t.de FROM VOAD_RELEASE_TEST t";
        let choice = completion_request(sql, 11, "VOAD_QA", false).unwrap();
        assert_eq!(choice.1, "DE");
        assert_eq!(
            choice.2,
            Scope::Columns {
                owner: "VOAD_QA".into(),
                table: "VOAD_RELEASE_TEST".into()
            }
        );
        let sql = "SELECT VOAD_QA.VOAD_RELEASE_TEST.";
        assert_eq!(
            completion_request(sql, sql.len(), "HR", false).unwrap().2,
            Scope::Qualified {
                name: "VOAD_RELEASE_TEST".into(),
                owner: Some("VOAD_QA".into())
            }
        );
        let sql = "SELECT 'do not complete' FROM dual";
        assert!(completion_request(sql, 14, "HR", false).is_none());
    }

    #[test]
    fn binds_ignore_literals_and_validate_numbers() {
        let sql = "SELECT :id, ':ignore', :id FROM dual -- :ignore";
        let mut bind = bind_inputs(sql);
        assert_eq!(bind.len(), 1);
        bind[0].kind = BindType::Number;
        bind[0].text = "99".into();
        assert_eq!(bind_values(sql, &bind).unwrap().len(), 2);
        bind[0].text = "NaN".into();
        assert!(bind_values(sql, &bind).is_err());
    }

    #[test]
    fn typed_binds56_validate_precision_and_raw() {
        let mut b = bind_inputs("select :v from dual").remove(0);
        for (k, raw, bad) in [
            (BindType::Date, "2024-02-29", "2025-02-29"),
            (
                BindType::Timestamp,
                "2025-01-30 23:59:00.123456",
                "2025-01-30 23:59:00.1234567",
            ),
            (BindType::Raw, "00 FF", "0gé"),
        ] {
            b.kind = k;
            b.text = raw.into();
            assert!(b.value().is_ok());
            b.text = bad.into();
            assert!(b.value().is_err());
        }
    }
    #[test]
    fn snippet_selects_embedded_sql_and_hex_is_roundtrip() {
        let sql = "BEGIN\n SELECT 7 FROM DUAL;\nEND;";
        assert_eq!(snippet_at_cursor(sql, Some(13..13)), "SELECT 7 FROM DUAL");
        let path = std::env::temp_dir().join(format!("voad-hex-{}", uuid::Uuid::new_v4()));
        let name = path.to_str().unwrap();
        assert!(save_document(name, "AA GG", true).is_err());
        assert!(!path.exists());
        save_document(name, &hex_document(&[0, 42, 255]), true).unwrap();
        assert_eq!(load_document(name, true).unwrap(), "00 2A FF");
        assert_eq!(
            load_document(name, false).unwrap_err().kind(),
            std::io::ErrorKind::InvalidData
        );
        assert_eq!(std::fs::read(&path).unwrap(), [0, 42, 255]);
        std::fs::remove_file(path).unwrap();
    }
}

#[tokio::test]
#[ignore = "Disposable Oracle XE fixture only"]
async fn oracle_typed_binds56() -> anyhow::Result<()> {
    let (app, _) = crate::native_ui::tests::make_app();
    let req = crate::native_ui::tests::oracle_request()?;
    anyhow::ensure!(
        req.host == "127.0.0.1" && req.port == 11548 && req.user == "VOAD_QA",
        "Fixture only"
    );
    let id = app.sessions.connect(req).await?.session_id;
    let live = app.sessions.get(&id).await?;
    let sql = "SELECT to_char(:d,'YYYY-MM-DD HH24:MI:SS'), to_char(:ts,'YYYY-MM-DD HH24:MI:SS.FF6'), rawtohex(:r) FROM dual";
    let mut args = bind_inputs(sql);
    for (a, (kind, v)) in args.iter_mut().zip([
        (BindType::Date, "2024-02-29 22:10:20"),
        (BindType::Timestamp, "2025-03-05 23:59:59.234567"),
        (BindType::Raw, "FF 00 2A"),
    ]) {
        a.kind = kind;
        a.text = v.into();
    }
    let settings = crate::db::editor::Settings {
        bindings: bind_values(sql, &args)?,
        ..Default::default()
    };
    let (_tx, cancel) = tokio::sync::watch::channel(false);
    let mut rows = vec![];
    live.backend
        .execute_editor(sql, &settings, cancel, &mut |p| rows.extend(p.rows))
        .await?;
    assert_eq!(
        serde_json::json!(rows),
        serde_json::json!([[
            "2024-02-29 22:10:20",
            "2025-03-05 23:59:59.234567",
            "FF002A"
        ]])
    );
    Ok(())
}
