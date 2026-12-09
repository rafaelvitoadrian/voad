
use std::ops::Range;

use eframe::egui;
use regex::{Regex, RegexBuilder};

pub fn char_to_byte(text: &str, index: usize) -> usize {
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

pub fn find_pattern(needle: &str, case_sensitive: bool) -> Option<Regex> {
    if needle.is_empty() {
        return None;
    }
    RegexBuilder::new(&regex::escape(needle))
        .case_insensitive(!case_sensitive)
        .build()
        .ok()
}

pub fn find_next(text: &str, pattern: &Regex, from: usize) -> Option<Range<usize>> {
    let byte = char_to_byte(text, from);
    let found = pattern.find_at(text, byte).or_else(|| pattern.find(text))?;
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
        assert!(find_next(text, &find_pattern("FOO.", true).unwrap(), 0).is_none());
        assert!(find_pattern("", false).is_none());
        assert_eq!(goto_line(text, 2), Some(7));
        assert_eq!(goto_line(text, 3), None);
    }
}
