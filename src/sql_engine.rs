use crate::models::{CodeAnalysisReport, CodeAnalysisViolation, NavigatorNode};
use regex::Regex;
use std::collections::HashSet;

pub(crate) const ORACLE_KEYWORDS: &[&str] = &[
    "SELECT",
    "FROM",
    "WHERE",
    "AND",
    "OR",
    "NOT",
    "IN",
    "EXISTS",
    "BETWEEN",
    "LIKE",
    "IS",
    "NULL",
    "ORDER",
    "BY",
    "GROUP",
    "HAVING",
    "JOIN",
    "INNER",
    "LEFT",
    "RIGHT",
    "FULL",
    "OUTER",
    "CROSS",
    "ON",
    "USING",
    "UNION",
    "ALL",
    "INTERSECT",
    "MINUS",
    "INSERT",
    "INTO",
    "VALUES",
    "UPDATE",
    "SET",
    "DELETE",
    "MERGE",
    "WHEN",
    "MATCHED",
    "THEN",
    "ELSE",
    "END",
    "CASE",
    "AS",
    "DISTINCT",
    "CREATE",
    "OR",
    "REPLACE",
    "TABLE",
    "VIEW",
    "INDEX",
    "SEQUENCE",
    "SYNONYM",
    "TRIGGER",
    "PROCEDURE",
    "FUNCTION",
    "PACKAGE",
    "BODY",
    "TYPE",
    "ALTER",
    "DROP",
    "TRUNCATE",
    "GRANT",
    "REVOKE",
    "COMMIT",
    "ROLLBACK",
    "SAVEPOINT",
    "BEGIN",
    "DECLARE",
    "EXCEPTION",
    "LOOP",
    "FOR",
    "WHILE",
    "IF",
    "ELSIF",
    "RETURN",
    "CURSOR",
    "OPEN",
    "FETCH",
    "CLOSE",
    "RAISE",
    "PRAGMA",
    "PRIMARY",
    "KEY",
    "FOREIGN",
    "REFERENCES",
    "UNIQUE",
    "CHECK",
    "CONSTRAINT",
    "DEFAULT",
    "VARCHAR2",
    "NUMBER",
    "DATE",
    "TIMESTAMP",
    "CLOB",
    "BLOB",
    "INTEGER",
    "BOOLEAN",
    "PLS_INTEGER",
    "EXPLAIN",
    "PLAN",
    "WITH",
    "START",
    "CONNECT",
    "PRIOR",
    "LEVEL",
    "ROWNUM",
    "SYSDATE",
    "DUAL",
    "DESC",
    "ASC",
    "NULLS",
    "FIRST",
    "LAST",
    "OVER",
    "PARTITION",
    "ROWS",
    "ONLY",
    "ADD",
    "CHAR",
    "VARCHAR",
    "RETURNING",
    "OFFSET",
    "NATURAL",
    "SEARCH",
    "DEPTH",
    "BREADTH",
    "CYCLE",
    "TO",
    "UNBOUNDED",
    "PRECEDING",
    "FOLLOWING",
    "RANGE",
    "CURRENT",
    "ROW",
    "PIVOT",
    "UNPIVOT",
    "WITHIN",
    "KEEP",
    "SIBLINGS",
    "NOCYCLE",
];

/// Strips leading SQL line (`--`) and block (`/* ... */`) comments so statement classifiers
/// accurately detect SELECT / WITH / BEGIN / DECLARE / DESCRIBE statements.
pub fn strip_leading_comments(sql: &str) -> &str {
    let mut s = sql.trim_start();
    loop {
        if let Some(rest) = s.strip_prefix("--") {
            if let Some(nl) = rest.find('\n') {
                s = rest[nl + 1..].trim_start();
                continue;
            }
            return "";
        }
        if let Some(rest) = s.strip_prefix("/*") {
            if let Some(end) = rest.find("*/") {
                s = rest[end + 2..].trim_start();
                continue;
            }
            return "";
        }
        return s;
    }
}

/// Splits an Oracle SQL/PLSQL script into executable statements, respecting PL/SQL blocks (`BEGIN..END; /`),
/// single-quoted strings, `--` comments, and `/* */` comments.
pub fn split_statements(script: &str) -> Vec<String> {
    statement_ranges(script)
        .into_iter()
        .map(|range| script[range].to_owned())
        .collect()
}

pub(crate) fn statement_ranges(script: &str) -> Vec<std::ops::Range<usize>> {
    let mut ranges = Vec::new();
    let mut start = 0;
    for token in formatter::token_ranges(script).map_while(|range| range) {
        let end = token.start;
        if end < start {
            continue;
        }
        let word = &script[token.clone()];
        if (word.eq_ignore_ascii_case("DESC") || word.eq_ignore_ascii_case("DESCRIBE"))
            && strip_leading_comments(&script[start..end]).is_empty()
        {
            let line_end = script[token.end..].find('\n')
                .map_or(script.len(), |newline| token.end + newline);
            push_statement_range(script, start, line_end, &mut ranges);
            start = line_end;
            continue;
        }
        let standalone_slash = word == "/"
            && script[..end]
                .rsplit('\n')
                .next()
                .is_some_and(|part| part.trim().is_empty())
            && script[token.end..]
                .split('\n')
                .next()
                .is_some_and(|part| part.trim().is_empty());
        let sql_separator = word == ";" && !is_plsql_unit(&script[start..end]);
        if standalone_slash || sql_separator {
            push_statement_range(script, start, end, &mut ranges);
            start = token.end;
        }
    }
    push_statement_range(script, start, script.len(), &mut ranges);
    ranges
}

fn push_statement_range(
    script: &str,
    start: usize,
    end: usize,
    ranges: &mut Vec<std::ops::Range<usize>>,
) {
    let text = &script[start..end];
    if strip_leading_comments(text).is_empty() {
        return;
    }
    ranges.push((start + text.len() - text.trim_start().len())..(start + text.trim_end().len()));
}

pub(crate) fn is_plsql_unit(sql: &str) -> bool {
    let mut words = strip_leading_comments(sql)
        .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
        .filter(|word| !word.is_empty())
        .map(str::to_ascii_uppercase);
    match words.next().as_deref() {
        Some("BEGIN" | "DECLARE") => true,
        Some("CREATE") => {
            let mut kind = words.next();
            if kind.as_deref() == Some("OR") && words.next().as_deref() == Some("REPLACE") {
                kind = words.next();
            }
            if matches!(kind.as_deref(), Some("EDITIONABLE" | "NONEDITIONABLE")) {
                kind = words.next();
            }
            matches!(
                kind.as_deref(),
                Some("FUNCTION" | "PROCEDURE" | "PACKAGE" | "TRIGGER" | "TYPE")
            )
        }
        _ => false,
    }
}

static SQL_TOKEN: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
    Regex::new(concat!(
        r#"(?i:q)'(?:\[[^\]]*\]|\{[^}]*\}|\([^)]*\)|<[^>]*>)'|"#,
        r#"(?:[nN])?'(?:''|[^'])*'|"(?:""|[^"])*"|--[^\r\n]*|/\*[\s\S]*?\*/|"#,
        r#"[:][A-Za-z_][A-Za-z0-9_$#]*|[A-Za-z_][A-Za-z0-9_$#]*|[^\s]"#,
    ))
    .unwrap()
});

mod formatter;
#[cfg(test)]
pub use formatter::format_sql;
pub(crate) use formatter::{format_with_options, FormatterOptions, FormatterProfiles, KeywordCase};
pub(crate) use formatter::map_formatted_offsets;

/// Converts text case (`upper`, `lower`, `initcap`).
pub fn transform_case(text: &str, mode: &str) -> String {
    match mode {
        "upper" => text.to_uppercase(),
        "lower" => text.to_lowercase(),
        "initcap" => {
            let mut out = String::with_capacity(text.len());
            let mut cap_next = true;
            for ch in text.chars() {
                if ch.is_alphanumeric() {
                    if cap_next {
                        out.extend(ch.to_uppercase());
                        cap_next = false;
                    } else {
                        out.extend(ch.to_lowercase());
                    }
                } else {
                    out.push(ch);
                    cap_next = true;
                }
            }
            out
        }
        _ => text.to_string(),
    }
}

/// Toad's "Make Code Statement" — wraps SQL into a host programming language literal.
pub fn make_code(sql: &str, lang: &str) -> String {
    let lines: Vec<&str> = sql.lines().collect();
    match lang.to_lowercase().as_str() {
        "rust" => {
            let mut s = String::from("let sql = r#\"\n");
            s.push_str(sql.trim());
            s.push_str("\n\"#;");
            s
        }
        "java" | "csharp" | "c#" => {
            let mut s = String::from("StringBuilder sql = new StringBuilder();\n");
            for l in lines {
                let esc = l.replace('\\', "\\\\").replace('"', "\\\"");
                s.push_str(&format!("sql.append(\"{} \\n\");\n", esc));
            }
            s
        }
        "python" => {
            let mut s = String::from("sql = \"\"\"\n");
            s.push_str(sql.trim());
            s.push_str("\n\"\"\"");
            s
        }
        "plsql" => {
            let mut s = String::from("v_sql := \n");
            for (i, l) in lines.iter().enumerate() {
                let esc = l.replace('\'', "''");
                let sep = if i + 1 < lines.len() { " || CHR(10) ||\n" } else { ";\n" };
                s.push_str(&format!("  '{}'{}", esc, sep));
            }
            s
        }
        _ => sql.to_string(),
    }
}

/// Toad's "Strip Code Statement" — extracts raw SQL out of wrapped Rust/Java/Python/PLSQL string code.
pub fn strip_code(code: &str) -> String {
    let re_append = Regex::new(r#"(?i)sql\.append\(\s*"((?:\\.|[^"])*)"\s*\)\s*;?"#).unwrap();
    let mut parts = Vec::new();
    for cap in re_append.captures_iter(code) {
        parts.push(cap[1].replace("\\n", "").replace("\\\"", "\"").trim_end().to_string());
    }
    if !parts.is_empty() {
        return parts.join("\n");
    }
    let trimmed = code.trim();
    if let Some(rest) = trimmed.strip_prefix("let sql = r#\"") {
        if let Some(inner) = rest.strip_suffix("\"#;") {
            return inner.trim().to_string();
        }
    }
    if let Some(rest) = trimmed.strip_prefix("sql = \"\"\"") {
        if let Some(inner) = rest.strip_suffix("\"\"\"") {
            return inner.trim().to_string();
        }
    }
    let re_plsql = Regex::new(r"'((?:''|[^'])*)'").unwrap();
    let mut pl = Vec::new();
    for cap in re_plsql.captures_iter(code) {
        pl.push(cap[1].replace("''", "'"));
    }
    if !pl.is_empty() && code.contains("v_sql") {
        return pl.join("\n");
    }
    code.to_string()
}

/// Extracts bind variables (`:var`) and substitution variables (`&var`) from SQL.
pub fn extract_variables(sql: &str) -> Vec<String> {
    let re = Regex::new(r"(?:'(?:''|[^'])*')|([:&][A-Za-z_][A-Za-z0-9_$#]*)").unwrap();
    let mut seen = HashSet::new();
    let mut vars = Vec::new();
    for cap in re.captures_iter(sql) {
        if let Some(m) = cap.get(1) {
            let v = m.as_str().to_string();
            let up = v.to_uppercase();
            if up != ":NEW" && up != ":OLD" && seen.insert(up) {
                vars.push(v);
            }
        }
    }
    vars
}

/// Builds the Toad Editor Navigator Panel AST outline (procedures, functions, cursors, tables, CTEs, variables).
pub fn build_navigator_tree(sql: &str) -> Vec<NavigatorNode> {
    let mut root_nodes = Vec::new();
    let re_proc = Regex::new(r"(?i)^\s*(?:CREATE\s+(?:OR\s+REPLACE\s+)?)?(PROCEDURE|FUNCTION|PACKAGE(?:\s+BODY)?|TRIGGER|TYPE(?:\s+BODY)?)\s+([A-Za-z0-9_$.#]+)").unwrap();
    let re_cursor = Regex::new(r"(?i)^\s*CURSOR\s+([A-Za-z0-9_$#]+)").unwrap();
    let re_cte = Regex::new(r"(?i)\b(?:WITH|,)\s+([A-Za-z0-9_$#]+)\s+AS\s*\(").unwrap();
    let re_table = Regex::new(r"(?i)\b(?:FROM|JOIN|INTO|UPDATE)\s+([A-Za-z0-9_$.#]+)").unwrap();
    let re_var = Regex::new(r"(?i)^\s*([a-z][A-Za-z0-9_$#]*)\s+(VARCHAR2|NUMBER|DATE|INTEGER|BOOLEAN|CLOB|BLOB|PLS_INTEGER|TIMESTAMP)\b").unwrap();

    let mut tables_seen = HashSet::new();
    let mut table_children = Vec::new();
    let mut var_children = Vec::new();
    let mut cursor_children = Vec::new();

    for (idx, line) in sql.lines().enumerate() {
        let ln = idx + 1;
        if let Some(c) = re_proc.captures(line) {
            root_nodes.push(NavigatorNode {
                kind: c[1].to_uppercase(),
                name: c[2].to_string(),
                line: ln,
                detail: format!("Line {}", ln),
                children: Vec::new(),
            });
        }
        if let Some(c) = re_cursor.captures(line) {
            cursor_children.push(NavigatorNode {
                kind: "CURSOR".into(),
                name: c[1].to_string(),
                line: ln,
                detail: format!("Line {}", ln),
                children: Vec::new(),
            });
        }
        if let Some(c) = re_var.captures(line) {
            var_children.push(NavigatorNode {
                kind: "VARIABLE".into(),
                name: c[1].to_string(),
                line: ln,
                detail: c[2].to_uppercase(),
                children: Vec::new(),
            });
        }
        for c in re_cte.captures_iter(line) {
            root_nodes.push(NavigatorNode {
                kind: "CTE".into(),
                name: c[1].to_string(),
                line: ln,
                detail: format!("Subquery factoring (Line {})", ln),
                children: Vec::new(),
            });
        }
        for c in re_table.captures_iter(line) {
            let t = c[1].to_uppercase();
            if t != "SELECT" && t != "DUAL" && tables_seen.insert(t.clone()) {
                table_children.push(NavigatorNode {
                    kind: "TABLE".into(),
                    name: t,
                    line: ln,
                    detail: format!("Referenced at line {}", ln),
                    children: Vec::new(),
                });
            }
        }
    }

    if !table_children.is_empty() {
        root_nodes.push(NavigatorNode {
            kind: "FOLDER".into(),
            name: format!("Referenced Objects ({})", table_children.len()),
            line: 1,
            detail: "Tables & Views".into(),
            children: table_children,
        });
    }
    if !cursor_children.is_empty() {
        root_nodes.push(NavigatorNode {
            kind: "FOLDER".into(),
            name: format!("Cursors ({})", cursor_children.len()),
            line: 1,
            detail: "PL/SQL Cursors".into(),
            children: cursor_children,
        });
    }
    if !var_children.is_empty() {
        root_nodes.push(NavigatorNode {
            kind: "FOLDER".into(),
            name: format!("Variables ({})", var_children.len()),
            line: 1,
            detail: "Declarations".into(),
            children: var_children,
        });
    }
    root_nodes
}

pub(crate) const RULES: &[(u32, &str)] = &[
    (2006, "Dynamic SQL"),
    (2104, "SELECT *"),
    (2110, "Exception handling"),
    (4201, "DELETE without WHERE"),
    (4202, "UPDATE without WHERE"),
    (5809, "NOT IN subquery"),
    (5812, "Legacy outer join"),
    (6102, "Commit in loop"),
    (9001, "NULL comparison"),
    (9002, "Unqualified Cartesian join"),
    (9003, "Implicit INSERT column list"),
    (9004, "Redundant DISTINCT with UNION"),
    (9005, "ROLLBACK in loop"),
    (9006, "Ignored exception"),
    (9007, "ROWNUM lower bound"),
    (9008, "Positional sort"),
];

/// Runs Toad-style Code Analysis (Rules + McCabe Cyclomatic Complexity + Halstead Volume + Maintainability Index).
pub fn analyze_code(sql: &str) -> CodeAnalysisReport {
    let mut violations = Vec::new();
    // Preserve line numbers while keeping literals, comments and quoted names out of rule matching.
    let mut masked = sql.as_bytes().to_vec();
    for token in code_tokens(sql) {
        let t = token.as_str();
        if t.starts_with("--") || t.starts_with("/*") || t.contains('\'') || t.starts_with('"') {
            for byte in &mut masked[token.range()] {
                if *byte != b'\n' {
                    *byte = b' ';
                }
            }
            if t.starts_with('"') {
                masked[token.start()] = b'X';
            }
        }
    }
    let code = String::from_utf8(masked).expect("whole tokens replaced with ASCII");
    let lines: Vec<_> = code.lines().collect();
    let mut unsafe_dml = std::collections::BTreeSet::new();
    let mut line_no = 1;
    for stmt in code.split_inclusive(';') {
        let mut words = code_tokens(stmt);
        if let Some(head) = words.next()
            && matches!(
                head.as_str().to_ascii_uppercase().as_str(),
                "UPDATE" | "DELETE"
            )
        {
            let mut depth = 0i32;
            let mut guarded = false;
            for word in words {
                match word.as_str() {
                    "(" => depth += 1,
                    ")" => depth -= 1,
                    w if depth == 0 && w.eq_ignore_ascii_case("WHERE") => {
                        guarded = true;
                        break;
                    }
                    _ => (),
                }
            }
            if !guarded {
                unsafe_dml.insert((
                    line_no + stmt[..head.start()].matches('\n').count(),
                    head.as_str().eq_ignore_ascii_case("UPDATE"),
                ));
            }
        }
        line_no += stmt.matches('\n').count();
    }
    let loc = lines
        .iter()
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with("--"))
        .count();
    let stmts = split_statements(sql);

    static PATTERNS: std::sync::LazyLock<[Regex; 7]> = std::sync::LazyLock::new(|| {
        [
            r"(?i)\bSELECT\s+\*\s+FROM\b",
            r"(?i)\bDBMS_SQL\b",
            r"(?i)\bWHEN\s+OTHERS\s+THEN\b",
            r"(?i)\bNOT\s+IN\s*\(\s*SELECT\b",
            r"\(\+\)",
            r"(?i)\bCOMMIT\b",
            r"(?i)\b(IF|ELSIF|WHEN|WHILE|FOR|AND|OR|EXCEPTION)\b",
        ]
        .map(|p| Regex::new(p).unwrap())
    });
    let [
        re_select_star,
        re_dbms_sql,
        re_when_others,
        re_not_in,
        re_oracle_join,
        re_commit_loop,
        re_branch,
    ] = &*PATTERNS;
    let mut stars = std::collections::BTreeSet::new();
    let (mut offset, mut row) = (0, 1);
    for star in re_select_star.find_iter(&code) {
        row += code[offset..star.start()].matches('\n').count();
        stars.insert(row);
        offset = star.start();
    }

    type ReviewRule = (u32, Regex, &'static str, &'static str);
    static CHECKS: std::sync::LazyLock<[ReviewRule; 8]> = std::sync::LazyLock::new(|| {
        [
            (
                9001,
                r"(?i)(?:=|<>|!=)\s*NULL\b",
                "Comparisons to NULL do not evaluate to TRUE.",
                "Use IS NULL or IS NOT NULL.",
            ),
            (
                9002,
                r"(?i)\bCROSS\s+JOIN\b",
                "A cross join combines every pair of rows.",
                "Verify that a Cartesian product is intended.",
            ),
            (
                9003,
                r"(?i)\bINSERT\s+INTO\s+[\w.$#]+\s+(VALUES|SELECT)\b",
                "INSERT depends on table column order.",
                "List the target columns explicitly.",
            ),
            (
                9004,
                r"(?i)\bUNION\s+SELECT\s+DISTINCT\b",
                "UNION already eliminates duplicates.",
                "Check whether the branch needs DISTINCT.",
            ),
            (
                9006,
                r"(?i)\bWHEN\s+OTHERS\s+THEN\s+NULL\s*;",
                "The exception handler discards every error.",
                "Handle expected exceptions explicitly or log the failure and re-raise.",
            ),
            (
                9007,
                r"(?i)\bROWNUM\s*(?:>\s*[1-9][0-9]*|>=\s*(?:[2-9]|[1-9][0-9]+))\b",
                "A lower bound above one on ROWNUM cannot be reached in this query block.",
                "Filter an outer query on ROW_NUMBER() or use OFFSET.",
            ),
            (
                9008,
                r"(?i)\bORDER\s+BY\s+[1-9][0-9]*\s*(?:,|;|$|\b(?:ASC|DESC|NULLS|FETCH|OFFSET)\b)",
                "A positional sort depends on the projection order.",
                "Use a stable column name or alias.",
            ),
            (
                9005,
                r"(?i)\bROLLBACK\b",
                "ROLLBACK inside a loop also affects earlier work.",
                "Review transaction boundaries and savepoints.",
            ),
        ]
        .map(|(id, pat, msg, tip)| (id, Regex::new(pat).unwrap(), msg, tip))
    });
    let checks = &*CHECKS;
    let mut multiline = std::collections::BTreeMap::<usize, Vec<usize>>::new();
    for (idx, (rule, re, _, _)) in checks.iter().enumerate() {
        if *rule == 9005 {
            continue;
        }
        let (mut last, mut row) = (0, 1);
        for hit in re.find_iter(&code) {
            if *rule == 9007 {
                let rest = code[hit.end()..].trim_start();
                if !rest.is_empty()
                    && !rest.starts_with([';', ')'])
                    && !matches!(
                        rest.split(|c: char| !c.is_alphabetic())
                            .next()
                            .unwrap_or("")
                            .to_ascii_uppercase()
                            .as_str(),
                        "OR" | "AND"
                            | "ORDER"
                            | "GROUP"
                            | "CONNECT"
                            | "START"
                            | "UNION"
                            | "MINUS"
                            | "INTERSECT"
                            | "FETCH"
                            | "FOR"
                            | "THEN"
                    )
                {
                    continue;
                }
            }
            row += code[last..hit.start()].matches('\n').count();
            last = hit.start();
            let items = multiline.entry(row).or_default();
            if !items.contains(&idx) {
                items.push(idx)
            }
        }
    }
    let mut in_loop = false;
    let mut cyclomatic = 1usize;

    for (idx, line) in lines.iter().enumerate() {
        let ln = idx + 1;
        let upper = line.to_uppercase();
        if upper.contains("LOOP") && !upper.contains("END LOOP") {
            in_loop = true;
        }
        if upper.contains("END LOOP") {
            in_loop = false;
        }

        for (index, (rule, re, msg, tip)) in checks.iter().enumerate() {
            if (*rule == 9005 && in_loop && re.is_match(line))
                || multiline
                    .get(&ln)
                    .is_some_and(|rules| rules.contains(&index))
            {
                violations.push(CodeAnalysisViolation {
                    rule_id: *rule,
                    severity: if *rule == 9001 { "Warning" } else { "Advisory" }.into(),
                    line: ln,
                    category: "SQL review".into(),
                    message: (*msg).into(),
                    tip: (*tip).into(),
                });
            }
        }
        cyclomatic += re_branch.find_iter(line).count();

        if re_dbms_sql.is_match(line) {
            violations.push(CodeAnalysisViolation {
                rule_id: 2006,
                severity: "Warning".into(),
                category: "Program Structure".into(),
                line: ln,
                message: "Use Native Dynamic SQL (EXECUTE IMMEDIATE) instead of DBMS_SQL.".into(),
                tip: "Native Dynamic SQL is cleaner, faster, and supported since Oracle 8i.".into(),
            });
        }
        if stars.contains(&ln) {
            violations.push(CodeAnalysisViolation {
                rule_id: 2104,
                severity: "Advisory".into(),
                category: "Performance & Maintainability".into(),
                line: ln,
                message: "Avoid SELECT * in production queries; enumerate required columns explicitly.".into(),
                tip: "Explicit column lists prevent breakage on schema changes and reduce network I/O.".into(),
            });
        }
        if re_when_others.is_match(line) {
            let rest = lines[idx..lines.len().min(idx + 5)]
                .join("\n")
                .to_uppercase();
            if !rest.contains("RAISE") {
                violations.push(CodeAnalysisViolation {
                    rule_id: 2110,
                    severity: "Error".into(),
                    category: "Exception Handling".into(),
                    line: ln,
                    message: "WHEN OTHERS exception handler without RAISE or RAISE_APPLICATION_ERROR.".into(),
                    tip: "Swallowing unexpected exceptions hides bugs and leaves transactions inconsistent.".into(),
                });
            }
        }
        if unsafe_dml.contains(&(ln, false)) {
            violations.push(CodeAnalysisViolation {
                rule_id: 4201,
                severity: "Error".into(),
                category: "Correctness".into(),
                line: ln,
                message:
                    "DELETE statement without a WHERE clause will delete every row in the table."
                        .into(),
                tip: "Add a WHERE predicate or use TRUNCATE TABLE intentionally.".into(),
            });
        }
        if unsafe_dml.contains(&(ln, true)) {
            violations.push(CodeAnalysisViolation {
                rule_id: 4202,
                severity: "Warning".into(),
                category: "Correctness".into(),
                line: ln,
                message: "UPDATE statement appears to lack a WHERE clause.".into(),
                tip: "Verify whether all rows should be updated.".into(),
            });
        }
        if re_not_in.is_match(line) {
            violations.push(CodeAnalysisViolation {
                rule_id: 5809,
                severity: "Warning".into(),
                category: "SQL Optimization".into(),
                line: ln,
                message: "NOT IN (SELECT ...) can return 0 rows if subquery yields NULL; prefer NOT EXISTS.".into(),
                tip: "NOT EXISTS is NULL-safe and allows Oracle anti-join optimization.".into(),
            });
        }
        if re_oracle_join.is_match(line) {
            violations.push(CodeAnalysisViolation {
                rule_id: 5812,
                severity: "Advisory".into(),
                category: "Readability".into(),
                line: ln,
                message: "Legacy Oracle outer join operator (+) detected; prefer ANSI LEFT/RIGHT OUTER JOIN.".into(),
                tip: "ANSI join syntax separates join conditions from filter predicates clearly.".into(),
            });
        }
        if in_loop && re_commit_loop.is_match(line) {
            violations.push(CodeAnalysisViolation {
                rule_id: 6102,
                severity: "Warning".into(),
                category: "Transactions & Performance".into(),
                line: ln,
                message:
                    "COMMIT inside a LOOP causes excessive redo log sync waits and ORA-01555 risk."
                        .into(),
                tip: "Commit outside the loop or batch commits using FORALL / BULK COLLECT.".into(),
            });
        }
    }

    let tokens: Vec<&str> = sql.split_whitespace().collect();
    let distinct: HashSet<&str> = tokens.iter().copied().collect();
    let n_total = tokens.len().max(1) as f64;
    let n_vocab = distinct.len().max(2) as f64;
    let halstead_volume = (n_total * n_vocab.log2() * 10.0).round() / 10.0;
    let loc_f = (loc.max(1)) as f64;
    let mi_raw = 171.0
        - 5.2 * halstead_volume.max(1.0).ln()
        - 0.23 * (cyclomatic as f64)
        - 16.2 * loc_f.ln();
    let mi = (mi_raw.clamp(0.0, 100.0) * 10.0).round() / 10.0;
    let rating = if mi >= 80.0 && violations.iter().all(|v| v.severity != "Error") {
        "Excellent (A)"
    } else if mi >= 65.0 {
        "Good (B)"
    } else if mi >= 45.0 {
        "Moderate (C)"
    } else {
        "Needs Refactoring (D)"
    };

    CodeAnalysisReport {
        violations,
        statements_count: stmts.len(),
        lines_of_code: loc,
        cyclomatic_complexity: cyclomatic,
        halstead_volume,
        maintainability_index: mi,
        rating: rating.into(),
    }
}

#[cfg(test)]
mod formatter_tests {
    use super::*;

    #[test]
    fn long_worksheet_formats_nested_queries_without_changing_script_units() {
        let mut sql = "-- Intro with café\nselect 1 from dual;\n".repeat(140);
        sql.push_str(concat!(
            "select /*+ leading(t) */ t.id, case when t.val between 1 and 2 then 'Top' else 'Other' end as label, ",
            "(select count(*) from dual where 1=1) as n from t left join u on t.id = u.id ",
            "where t.flag = 1 and t.id not in (select a.id from a) order by t.id;\n",
            "select n from t,u where t.id = u.id(+);\n",
            "WHERE ;\n",
            "select q'!a; it's a literal!', nq'[x ] y ; z]', 1e-5, 3.14, :b, &&table., a.id@remote from dual;\n",
            "DESC dual\n",
            "select * from dual\n/\n",
            "BEGIN\n   dbms_output.put_line('a;b');\nEND;\n/\n",
            "alter table t add (x varchar2(120 char\n);\n",
            "select id, name from t;ORDER BY 1 DESC;\n",
        ));
        let formatted = format_sql(&sql, true, false);
        assert_eq!(format_sql(&formatted, true, false), formatted);
        let original_units = split_statements(&sql);
        let formatted_units = split_statements(&formatted);
        assert_eq!(original_units.len(), formatted_units.len());
        for snippet in [
            "SELECT /*+ leading(t) */\n    t.id,\n    CASE\n        WHEN",
            "BETWEEN 1 AND 2 THEN 'Top'",
            "(\n        SELECT count(*)\n        FROM DUAL\n        WHERE 1 = 1\n    ) AS n",
            "LEFT JOIN u\n    ON t.id = u.id\nWHERE t.flag = 1\n    AND",
            "u.id(+)",
            "q'!a; it's a literal!'",
            "nq'[x ] y ; z]'",
            "1e-5",
            "3.14",
            "&&table.",
            "a.id@remote",
            "WHERE ;",
            "DESC dual\nSELECT *\nFROM DUAL\n/\n",
            "BEGIN\n    dbms_output.put_line('a;b');\nEND;\n/\n",
            "ALTER TABLE t ADD (x VARCHAR2(120 CHAR\n);",
            "FROM t;ORDER BY 1 DESC;",
        ] {
            assert!(formatted.contains(snippet), "{snippet}\n{}", formatted.lines()
                .rev().take(42).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n"));
        }
    }

    #[test]
    fn script_boundaries_distinguish_alternative_quotes_and_describe_commands() {
        let sql = "describe dual\nselect q'!it's one literal; still inside!' from dual;\nselect 2 from dual;";
        assert_eq!(split_statements(sql), [
            "describe dual",
            "select q'!it's one literal; still inside!' from dual",
            "select 2 from dual",
        ]);
        let unfinished = "select 1 from dual;\nselect 'missing closing quote; where n = 1;";
        assert_eq!(split_statements(unfinished), ["select 1 from dual", "select 'missing closing quote; where n = 1;"]);
    }

    #[test]
    fn formatter_keeps_incomplete_literals_and_formats_case_without_reflow() {
        let broken = "select q'[unfinished from dual;\nselect 2 from dual;";
        assert_eq!(format_sql(broken, true, false), broken);
        let sql = " select  id, 'select', :from   from dual; \r\n";
        assert_eq!(format_sql(sql, true, true), " SELECT  id, 'select', :from   FROM DUAL; \r\n");
        let sql = "select id, name from t\r\nwhere id=1;\r\n";
        assert_eq!(format_sql(sql, true, false), "SELECT\r\n    id,\r\n    name\r\nFROM t\r\nWHERE id = 1;\r\n");
    }

    #[test]
    fn formatter_preserves_literal_values_and_comments() {
        let sql = "select 'a  from  b', q'[where and]', \"Some Where\", :where from dual -- select a  from b\nwhere 1=1";
        let result = format_sql(sql, true, false);
        assert!(result.starts_with("SELECT\n"));
        for unchanged in [
            "'a  from  b'",
            "q'[where and]'",
            "\"Some Where\"",
            ":where",
            "-- select a  from b",
        ] {
            assert!(result.contains(unchanged), "{unchanged}");
        }
        assert!(result.contains("\nFROM DUAL"));
        assert!(result.contains("\nWHERE 1 = 1"));
        assert_eq!(format_sql("", true, false), "");
    }
}

pub(crate) fn bind_names(sql: &str) -> Vec<String> {
    SQL_TOKEN.find_iter(sql).filter_map(|token| {
        let name = token.as_str().strip_prefix(':')?;
        (!name.is_empty() && !matches!(name.to_ascii_uppercase().as_str(), "NEW" | "OLD"))
            .then(|| name.to_ascii_uppercase())
    }).collect()
}

pub(crate) fn code_tokens(sql: &str) -> impl Iterator<Item = regex::Match<'_>> {
    SQL_TOKEN.find_iter(sql)
}

#[test]
fn review56_multiline_and_literals() {
    let report = analyze_code(
        "select 'rownum > 2' from dual where rownum >= 1; select 1 from dual where rownum > 2 - 2;\nselect a from t where rownum > 1 order by 1;\nbegin null; exception when others then\n null; end;",
    );
    for id in [9006, 9007, 9008] {
        assert_eq!(
            report.violations.iter().filter(|v| v.rule_id == id).count(),
            1
        );
    }
}
