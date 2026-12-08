use crate::models::{CodeAnalysisReport, CodeAnalysisViolation, NavigatorNode};
use regex::Regex;
use std::collections::HashSet;

const ORACLE_KEYWORDS: &[&str] = &[
    "SELECT", "FROM", "WHERE", "AND", "OR", "NOT", "IN", "EXISTS", "BETWEEN", "LIKE", "IS", "NULL",
    "ORDER", "BY", "GROUP", "HAVING", "JOIN", "INNER", "LEFT", "RIGHT", "FULL", "OUTER", "CROSS",
    "ON", "USING", "UNION", "ALL", "INTERSECT", "MINUS", "INSERT", "INTO", "VALUES", "UPDATE",
    "SET", "DELETE", "MERGE", "WHEN", "MATCHED", "THEN", "ELSE", "END", "CASE", "AS", "DISTINCT",
    "CREATE", "OR", "REPLACE", "TABLE", "VIEW", "INDEX", "SEQUENCE", "SYNONYM", "TRIGGER",
    "PROCEDURE", "FUNCTION", "PACKAGE", "BODY", "TYPE", "ALTER", "DROP", "TRUNCATE", "GRANT",
    "REVOKE", "COMMIT", "ROLLBACK", "SAVEPOINT", "BEGIN", "DECLARE", "EXCEPTION", "LOOP", "FOR",
    "WHILE", "IF", "ELSIF", "RETURN", "CURSOR", "OPEN", "FETCH", "CLOSE", "RAISE", "PRAGMA",
    "PRIMARY", "KEY", "FOREIGN", "REFERENCES", "UNIQUE", "CHECK", "CONSTRAINT", "DEFAULT",
    "VARCHAR2", "NUMBER", "DATE", "TIMESTAMP", "CLOB", "BLOB", "INTEGER", "BOOLEAN", "PLS_INTEGER",
    "EXPLAIN", "PLAN", "WITH", "START", "CONNECT", "PRIOR", "LEVEL", "ROWNUM", "SYSDATE", "DUAL",
    "DESC", "ASC", "NULLS", "FIRST", "LAST", "OVER", "PARTITION", "ROWS", "ONLY",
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
    let mut out = Vec::new();
    let mut current = String::new();
    let mut in_single_quote = false;
    let mut in_block_comment = false;
    let mut in_plsql_block = false;
    let mut plsql_depth: i32 = 0;

    let lines: Vec<&str> = script.lines().collect();
    for raw_line in lines {
        let trimmed = raw_line.trim();
        // Standalone `/` terminates a PL/SQL block or current statement in SQL*Plus / Toad
        if !in_single_quote && !in_block_comment && trimmed == "/" {
            let stmt = current.trim().to_string();
            if !stmt.is_empty() {
                out.push(stmt);
            }
            current.clear();
            in_plsql_block = false;
            plsql_depth = 0;
            continue;
        }

        // Detect PL/SQL header at start of statement
        if current.trim().is_empty() {
            let upper = trimmed.to_uppercase();
            if upper.starts_with("DECLARE")
                || upper.starts_with("BEGIN")
                || upper.starts_with("CREATE OR REPLACE PROCEDURE")
                || upper.starts_with("CREATE OR REPLACE FUNCTION")
                || upper.starts_with("CREATE OR REPLACE PACKAGE")
                || upper.starts_with("CREATE OR REPLACE TRIGGER")
                || upper.starts_with("CREATE OR REPLACE TYPE")
                || upper.starts_with("CREATE PROCEDURE")
                || upper.starts_with("CREATE FUNCTION")
                || upper.starts_with("CREATE PACKAGE")
                || upper.starts_with("CREATE TRIGGER")
            {
                in_plsql_block = true;
            }
        }

        let chars: Vec<char> = raw_line.chars().collect();
        let mut i = 0;
        let mut line_code = String::new();
        while i < chars.len() {
            let c = chars[i];
            let next = chars.get(i + 1).copied();
            if in_block_comment {
                current.push(c);
                if c == '*' && next == Some('/') {
                    current.push('/');
                    i += 2;
                    in_block_comment = false;
                    continue;
                }
                i += 1;
                continue;
            }
            if !in_single_quote && c == '-' && next == Some('-') {
                current.push_str(&raw_line[i..]);
                break;
            }
            if !in_single_quote && c == '/' && next == Some('*') {
                current.push_str("/*");
                in_block_comment = true;
                i += 2;
                continue;
            }
            if c == '\'' {
                in_single_quote = !in_single_quote;
                current.push(c);
                i += 1;
                continue;
            }
            if !in_single_quote && c == ';' && !in_plsql_block {
                let stmt = current.trim().to_string();
                if !stmt.is_empty() {
                    out.push(stmt);
                }
                current.clear();
                line_code.clear();
                i += 1;
                continue;
            }
            current.push(c);
            if !in_single_quote {
                line_code.push(c);
            }
            i += 1;
        }
        current.push('\n');

        if in_plsql_block && !line_code.is_empty() {
            let upper = line_code.to_uppercase();
            for word in upper.split(|ch: char| !ch.is_alphanumeric() && ch != '_') {
                match word {
                    "BEGIN" | "CASE" | "LOOP" => plsql_depth += 1,
                    "END" => {
                        plsql_depth -= 1;
                    }
                    _ => {}
                }
            }
            if plsql_depth <= 0 && upper.trim_end().ends_with(';') && upper.contains("END") {
                // Keep until `/` or end of buffer if user didn't put `/`
            }
        }
    }

    let rem = current.trim().to_string();
    if !rem.is_empty() {
        out.push(rem);
    }
    out
}

/// Formats Oracle SQL/PLSQL with configurable keyword casing and structured indentation (mirrors Toad Formatter).
pub fn format_sql(sql: &str, uppercase_keywords: bool, case_only: bool) -> String {
    let kw_set: HashSet<&str> = ORACLE_KEYWORDS.iter().copied().collect();

    // Tokenize while preserving strings and comments
    let re = Regex::new(r"('(?:''|[^'])*'|--[^\n]*|/\*[\s\S]*?\*/|\b[A-Za-z_][A-Za-z0-9_$#]*\b|[^\s])").unwrap();
    if case_only {
        return re
            .replace_all(sql, |caps: &regex::Captures| {
                let tok = &caps[0];
                if tok.starts_with('\'') || tok.starts_with("--") || tok.starts_with("/*") {
                    tok.to_string()
                } else {
                    let up = tok.to_uppercase();
                    if kw_set.contains(up.as_str()) {
                        if uppercase_keywords {
                            up
                        } else {
                            tok.to_lowercase()
                        }
                    } else {
                        tok.to_string()
                    }
                }
            })
            .to_string();
    }

    // Full structural formatter
    let clause_breaks = [
        "SELECT", "FROM", "WHERE", "GROUP BY", "ORDER BY", "HAVING", "INNER JOIN", "LEFT JOIN",
        "RIGHT JOIN", "FULL OUTER JOIN", "LEFT OUTER JOIN", "CROSS JOIN", "JOIN", "UNION ALL",
        "UNION", "INTERSECT", "MINUS", "SET", "VALUES", "CONNECT BY", "START WITH", "FETCH",
    ];
    let cased = format_sql(sql, uppercase_keywords, true);
    let collapsed = Regex::new(r"[ \t]+").unwrap().replace_all(&cased, " ").to_string();
    let mut formatted = collapsed;
    for clause in clause_breaks {
        let pat = format!(r"(?i)\s+\b{}\b", regex::escape(clause));
        if let Ok(rc) = Regex::new(&pat) {
            let rep = if uppercase_keywords {
                format!("\n{}", clause)
            } else {
                format!("\n{}", clause.to_lowercase())
            };
            formatted = rc.replace_all(&formatted, rep.as_str()).to_string();
        }
    }
    // Indent AND/OR inside WHERE
    let re_and = Regex::new(r"(?i)\s+\b(AND|OR)\b").unwrap();
    formatted = re_and
        .replace_all(&formatted, |c: &regex::Captures| {
            let w = if uppercase_keywords {
                c[1].to_uppercase()
            } else {
                c[1].to_lowercase()
            };
            format!("\n   {}", w)
        })
        .to_string();
    formatted.trim().to_string()
}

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

/// Runs Toad-style Code Analysis (Rules + McCabe Cyclomatic Complexity + Halstead Volume + Maintainability Index).
pub fn analyze_code(sql: &str) -> CodeAnalysisReport {
    let mut violations = Vec::new();
    let lines: Vec<&str> = sql.lines().collect();
    let loc = lines.iter().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with("--")).count();
    let stmts = split_statements(sql);

    let re_select_star = Regex::new(r"(?i)\bSELECT\s+\*\s+FROM\b").unwrap();
    let re_dbms_sql = Regex::new(r"(?i)\bDBMS_SQL\b").unwrap();
    let re_when_others = Regex::new(r"(?i)\bWHEN\s+OTHERS\s+THEN\b").unwrap();
    let re_delete_no_where = Regex::new(r"(?i)^\s*DELETE\s+(?:FROM\s+)?[A-Za-z0-9_$.#]+\s*;?\s*$").unwrap();
    let re_update_no_where = Regex::new(r"(?i)^\s*UPDATE\s+[A-Za-z0-9_$.#]+\s+SET\b").unwrap();
    let re_not_in = Regex::new(r"(?i)\bNOT\s+IN\s*\(\s*SELECT\b").unwrap();
    let re_oracle_join = Regex::new(r"\(\+\)").unwrap();
    let re_commit_loop = Regex::new(r"(?i)\bCOMMIT\b").unwrap();
    let re_branch = Regex::new(r"(?i)\b(IF|ELSIF|WHEN|WHILE|FOR|AND|OR|EXCEPTION)\b").unwrap();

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
        if re_select_star.is_match(line) {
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
            let rest = lines[idx..lines.len().min(idx + 5)].join("\n").to_uppercase();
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
        if re_delete_no_where.is_match(line) {
            violations.push(CodeAnalysisViolation {
                rule_id: 4201,
                severity: "Error".into(),
                category: "Correctness".into(),
                line: ln,
                message: "DELETE statement without a WHERE clause will delete every row in the table.".into(),
                tip: "Add a WHERE predicate or use TRUNCATE TABLE intentionally.".into(),
            });
        }
        if re_update_no_where.is_match(line) && !sql.to_uppercase().contains("WHERE") {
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
                message: "COMMIT inside a LOOP causes excessive redo log sync waits and ORA-01555 risk.".into(),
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
    let mi_raw = 171.0 - 5.2 * halstead_volume.max(1.0).ln() - 0.23 * (cyclomatic as f64) - 16.2 * loc_f.ln();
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
