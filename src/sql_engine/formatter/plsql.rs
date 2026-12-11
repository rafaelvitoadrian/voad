use super::{FormatterOptions, Token, keyword_case, needs_space};

#[derive(Clone, Copy, PartialEq)]
enum Kind { Block, If, Loop, Case }

struct Frame { kind: Kind, base: usize, declarations: bool, exception: bool }

pub(super) fn layout(sql: &str, tokens: &[Token<'_>], options: &FormatterOptions) -> String {
    let original = || sql[tokens[0].start..tokens.last().unwrap().end].to_owned();
    let eol = if sql.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out = String::new();
    let mut frames: Vec<Frame> = Vec::new();
    let mut indent = 0;
    let mut parentheses = 0usize;
    let mut break_after = false;
    let mut routine = false;
    let mut statement_start = true;
    let mut skip_until = 0;
    for (index, token) in tokens.iter().enumerate() {
        if index < skip_until { continue; }
        let previous = index.checked_sub(1).map(|i| &tokens[i]);
        let prior = previous.map_or("", |token| token.word.as_str());
        let next = tokens.get(index + 1).map_or("", |token| token.word.as_str());
        let word = token.word.as_str();
        let qualified = prior == "." || next == ".";
        let mut new_line = break_after;
        let mut line_indent = indent;
        let pending_break = break_after;
        break_after = false;
        if statement_start && parentheses == 0 && matches!(word, "SELECT" | "WITH" | "INSERT" | "UPDATE" | "DELETE" | "MERGE") {
            let mut depth = 0usize;
            let end = (index..tokens.len()).find(|&i| {
                match tokens[i].text { "(" => depth += 1, ")" => depth = depth.saturating_sub(1), _ => {} }
                depth == 0 && tokens[i].text == ";"
            });
            if let Some(end) = end {
                let formatted = super::layout(sql, &tokens[index..=end], options);
                if !out.is_empty() { out.push_str(eol); out.push_str(&options.indentation(indent)); }
                let ranges = super::lex(&formatted).unwrap();
                for (offset, ch) in formatted.char_indices() {
                    out.push(ch);
                    if ch == '\n' && !ranges.iter().any(|token| token.start <= offset && offset < token.end) {
                        out.push_str(&options.indentation(indent));
                    }
                }
                skip_until = end + 1;
                break_after = true;
                statement_start = true;
                continue;
            }
        }
        if !qualified && !token.comment() && parentheses == 0 {
            match word {
                "PROCEDURE" | "FUNCTION" | "PACKAGE" if prior != "END" => { routine = true; }
                "IS" | "AS" if routine => {
                    routine = false;
                    new_line = true;
                    frames.push(Frame { kind: Kind::Block, base: indent, declarations: true, exception: false });
                    indent += 1;
                    break_after = true;
                }
                "DECLARE" => {
                    new_line = true;
                    frames.push(Frame { kind: Kind::Block, base: indent, declarations: true, exception: false });
                    indent += 1;
                    break_after = true;
                }
                "BEGIN" => {
                    new_line = true;
                    if let Some(frame) = frames.last_mut().filter(|frame| frame.kind == Kind::Block && frame.declarations) {
                        frame.declarations = false;
                        line_indent = frame.base;
                        indent = frame.base + 1;
                    } else {
                        frames.push(Frame { kind: Kind::Block, base: indent, declarations: false, exception: false });
                        indent += 1;
                    }
                    break_after = true;
                }
                "IF" | "CASE" if prior != "END" => {
                    new_line |= word == "IF";
                    frames.push(Frame { kind: if word == "IF" { Kind::If } else { Kind::Case }, base: indent, declarations: false, exception: false });
                }
                "FOR" | "WHILE" if statement_start => { new_line = true; }
                "LOOP" if prior != "END" => {
                    frames.push(Frame { kind: Kind::Loop, base: indent, declarations: false, exception: false });
                    indent += 1;
                    break_after = true;
                }
                "ELSIF" | "ELSE" | "WHEN" => {
                    if let Some(frame) = frames.last() {
                        line_indent = frame.base + usize::from(frame.exception);
                        indent = line_indent;
                        new_line = true;
                        if word == "ELSE" { indent += 1; break_after = true; }
                    }
                }
                "THEN" => {
                    new_line = options.then_on_new_line;
                    if let Some(frame) = frames.last() {
                        line_indent = frame.base + usize::from(frame.exception);
                        indent = line_indent + 1;
                    }
                    break_after = true;
                }
                "EXCEPTION" => {
                    let Some(frame) = frames.last_mut().filter(|frame| frame.kind == Kind::Block) else { return original(); };
                    frame.exception = true;
                    line_indent = frame.base;
                    indent = frame.base + 1;
                    new_line = true;
                    break_after = true;
                }
                "END" => {
                    let expected = match next { "IF" => Kind::If, "LOOP" => Kind::Loop, "CASE" => Kind::Case,
                        _ => if frames.last().is_some_and(|f| f.kind == Kind::Case) { Kind::Case } else { Kind::Block } };
                    let Some(frame) = frames.pop().filter(|frame| frame.kind == expected) else { return original(); };
                    line_indent = frame.base;
                    indent = frame.base;
                    new_line = true;
                }
                ";" => { break_after = true; routine = false; }
                _ => {}
            }
        }
        if token.comment() { break_after |= pending_break; }
        if let Some(previous) = previous {
            let gap = &sql[previous.end..token.start];
            let inline_comment = token.comment() && !gap.contains('\n') && !previous.text.starts_with("--");
            if inline_comment {
                out.push(' ');
            } else if new_line || previous.text.starts_with("--") || ((previous.comment() || token.comment()) && gap.contains('\n')) {
                out.push_str(eol);
                if options.preserve_blank_lines && gap.bytes().filter(|&ch| ch == b'\n').count() > 1 { out.push_str(eol); }
                out.push_str(&options.indentation(line_indent));
            } else if needs_space(previous.text, token.text, gap) { out.push(' '); }
        }
        keyword_case(&mut out, tokens, index, options);
        match word {
            "(" => parentheses += 1,
            ")" => parentheses = parentheses.saturating_sub(1),
            _ => {}
        }
        if !token.comment() {
            statement_start = word == ";" || word == "BEGIN" || word == "THEN" || word == "ELSE" || word == "LOOP";
        }
    }
    if frames.is_empty() { out } else { original() }
}

#[cfg(test)]
mod tests {
    use super::super::*;

    #[test]
    fn formats_nested_blocks_handlers_loops_and_routines_without_changing_tokens() {
        let sql = "create or replace procedure demo is v number := 1; procedure nested is begin null; end nested; begin for i in 1..3 loop if v > 0 then nested; elsif v = 0 then null; else v := case when v < 0 then -1 else 1 end; end if; end loop; exception when others then raise; end demo;\n/";
        let formatted = format_sql(sql, true, false);
        assert!(formatted.contains("IS\n    v NUMBER := 1;\n    PROCEDURE nested\n    IS\n    BEGIN\n        NULL;\n    END nested;"), "{formatted}");
        assert!(formatted.contains("BEGIN\n    FOR i IN 1..3 LOOP\n        IF v > 0 THEN\n            nested;"), "{formatted}");
        assert!(formatted.contains("EXCEPTION\n    WHEN others THEN\n        RAISE;\nEND demo;"), "{formatted}");
        assert!(same_tokens(&lex(sql).unwrap(), &formatted));
        assert_eq!(format_sql(&formatted, true, false), formatted);
    }

    #[test]
    fn preserves_comments_qquotes_unicode_crlf_and_invalid_blocks() {
        let sql = "declare v varchar2(40) := q'[BEGIN -- 'é'; END;]';\r\nbegin -- body\r\nv := 'é'; -- value\r\nexception when others then null; end;\r\n/";
        let formatted = format_sql(sql, true, false);
        assert!(formatted.contains("q'[BEGIN -- 'é'; END;]'"));
        assert!(formatted.contains("-- body\r\n    v := 'é'; -- value\r\nEXCEPTION"), "{formatted}");
        assert_eq!(format_sql(&formatted, true, false), formatted);
        for invalid in ["begin if x then null; end;", "begin x := 'unfinished", "begin x := f(; end;"] {
            assert_eq!(format_sql(invalid, true, false), invalid);
        }
    }

    #[test]
    fn embedded_sql_uses_query_layout_without_reindenting_multiline_literals() {
        let sql = "declare v number; begin select count(*) into v from (select 1 as id from dual) where id = 1; if v <> 1 then raise_application_error(-20001, q'[line\n  exact text]'); end if; end;";
        let formatted = format_sql(sql, true, false);
        assert!(formatted.contains("BEGIN\n    SELECT count(*) INTO v\n    FROM (\n        SELECT 1 AS id\n        FROM DUAL\n    )\n    WHERE id = 1;"), "{formatted}");
        assert!(formatted.contains("q'[line\n  exact text]'"));
        assert_eq!(format_sql(&formatted, true, false), formatted);
        assert!(same_tokens(&lex(sql).unwrap(), &formatted));
    }
}
