use super::*;
use crate::db::OracleBackend;
use crate::models::{ScriptExecutionResult, ScriptStatementResult};
use std::{
    collections::BTreeMap,
    fmt::Write as _,
    path::{Path, PathBuf},
    time::Instant,
};

struct Unit {
    line: usize,
    text: String,
    directory: PathBuf,
}

fn units(sql: &str, dir: &Path, first_line: usize) -> Vec<Unit> {
    static DIRECTIVE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?im)^[\t ]*(?:@@?\S.*|(?:PROMPT|DEFINE|UNDEFINE|SET|WHENEVER|SPOOL|START|REM|REMARK|ACCEPT|EXIT|QUIT)\b[^\r\n]*)").unwrap()
    });
    let tokens: Vec<_> = crate::sql_engine::code_tokens(sql).collect();
    let mut result = Vec::new();
    let mut offset = 0;
    let add_sql = |start: usize, end: usize, result: &mut Vec<Unit>| {
        for range in crate::sql_engine::statement_ranges(&sql[start..end]) {
            let line = first_line
                + sql[..start + range.start]
                    .bytes()
                    .filter(|b| *b == b'\n')
                    .count();
            result.push(Unit {
                line,
                text: sql[start + range.start..start + range.end].into(),
                directory: dir.to_owned(),
            });
        }
    };
    for item in DIRECTIVE.find_iter(sql) {
        let first = item.start() + item.as_str().len() - item.as_str().trim_start().len();
        if tokens
            .iter()
            .any(|token| token.start() < first && first < token.end())
        {
            continue;
        }
        let pending = sql[offset..item.start()].trim_end();
        if !crate::sql_engine::strip_leading_comments(pending).is_empty()
            && !(pending.ends_with('/') || pending.ends_with(';'))
        {
            continue;
        }
        add_sql(offset, item.start(), &mut result);
        result.push(Unit {
            line: first_line + sql[..item.start()].bytes().filter(|b| *b == b'\n').count(),
            text: item.as_str().trim().into(),
            directory: dir.to_owned(),
        });
        offset = item.end();
    }
    add_sql(offset, sql.len(), &mut result);
    result
}

pub fn substitution_names(sql: &str) -> Vec<String> {
    static VARIABLE: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"(?i)&&?([A-Z0-9_$#]+)\.?").unwrap());
    let mut result = Vec::new();
    let mut defined = std::collections::BTreeSet::new();
    let mut enabled = true;
    for unit in units(sql, Path::new("."), 1) {
        let (command, arg) = unit
            .text
            .split_once(char::is_whitespace)
            .unwrap_or((&unit.text, ""));
        if enabled {
            for item in VARIABLE.captures_iter(&unit.text) {
                let name = item[1].to_ascii_uppercase();
                if !defined.contains(&name) && !result.contains(&name) {
                    result.push(name);
                }
            }
        }
        let mut words = arg.split_whitespace().map(str::to_ascii_uppercase);
        match command.to_ascii_uppercase().as_str() {
            "SET" if words.next().as_deref() == Some("DEFINE") => {
                enabled = words.next().as_deref() == Some("ON")
            }
            "ACCEPT" => {
                if let Some(n) = words.next() {
                    if !result.contains(&n) {
                        result.push(n.clone());
                    }
                    defined.insert(n);
                }
            }
            "DEFINE" => {
                if let Some((n, _)) = arg.split_once('=') {
                    defined.insert(n.trim().to_ascii_uppercase());
                }
            }
            "UNDEFINE" => {
                for n in words {
                    defined.remove(&n);
                }
            }
            _ => {}
        }
    }
    result
}

fn substitute(
    text: &str,
    env: &BTreeMap<String, String>,
    prompts: &BTreeMap<String, String>,
) -> anyhow::Result<String> {
    static VARIABLE: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"(?i)&&?([A-Z0-9_$#]+)\.?").unwrap());
    let mut result = String::new();
    let mut start = 0;
    for item in VARIABLE.captures_iter(text) {
        let part = item.get(0).unwrap();
        result.push_str(&text[start..part.start()]);
        let name = item[1].to_ascii_uppercase();
        let value = env
            .get(&name)
            .or_else(|| prompts.get(&name))
            .ok_or_else(|| anyhow::anyhow!("Substitution variable {name} is undefined"))?;
        result.push_str(value);
        start = part.end();
    }
    result.push_str(&text[start..]);
    Ok(result)
}

pub async fn run_script(
    backend: &dyn OracleBackend,
    sql: &str,
    settings: &Settings,
    cancel: Cancel,
) -> (ScriptExecutionResult, bool) {
    let base = settings
        .script_path
        .as_ref()
        .and_then(|path| path.parent())
        .map(Path::to_owned)
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."));
    let mut pending: Vec<_> = units(sql, &base, 1)
        .into_iter()
        .rev()
        .map(|u| (u, 0u8))
        .collect();
    let start = Instant::now();
    let mut report = ScriptExecutionResult {
        environment: Default::default(),
        statements: vec![],
        script_output: String::new(),
        dbms_output: vec![],
        total_elapsed_ms: 0,
        error_count: 0,
    };
    let mut spool: Option<PathBuf> = None;
    let mut define = true;
    let mut echo = false;
    let mut on_error = None;
    let mut env = settings.substitutions.clone();
    let mut output_settings = settings.clone();
    let mut cancelled = false;
    while let Some((unit, depth)) = pending.pop() {
        if *cancel.borrow() {
            cancelled = true;
            break;
        }
        let offset = report.script_output.len();
        let mut rows = Vec::new();
        let mut cols = Vec::new();
        let mut more = false;
        let mut outcome = Outcome::default();
        let mut exit = false;
        let result: anyhow::Result<()> = async {
            let sql = if define {
                substitute(&unit.text, &env, &settings.substitutions)?
            } else {
                unit.text.clone()
            };
            let (command, arg) = sql.split_once(char::is_whitespace).unwrap_or((&sql, ""));
            let command = command.to_ascii_uppercase();
            let arg = arg.trim();
            match command.as_str() {
                "PROMPT" => {
                    writeln!(report.script_output, "{arg}")?;
                }
                "REM" | "REMARK" => {}
                "DEFINE" => {
                    let (name, value) = arg
                        .split_once('=')
                        .ok_or_else(|| anyhow::anyhow!("Expected DEFINE name = value"))?;
                    env.insert(
                        name.trim().to_ascii_uppercase(),
                        value.trim().trim_matches(['\'', '"']).into(),
                    );
                }
                "UNDEFINE" => {
                    for name in arg.split_whitespace().map(str::to_ascii_uppercase) {
                        env.remove(&name);
                    }
                }
                "ACCEPT" => {
                    let name = arg
                        .split_whitespace()
                        .next()
                        .unwrap_or_default()
                        .to_ascii_uppercase();
                    if let Some(input) = settings.substitutions.get(&name) {
                        env.insert(name.clone(), input.clone());
                    }
                    anyhow::ensure!(
                        env.contains_key(&name),
                        "Enter a value for {name} before running the script"
                    );
                }
                "WHENEVER" => {
                    let arg = arg.to_ascii_uppercase();
                    if arg.starts_with("SQLERROR EXIT") {
                        on_error = Some(arg);
                    } else if arg.starts_with("SQLERROR CONTINUE") {
                        on_error = None;
                    } else {
                        anyhow::bail!("Unsupported WHENEVER clause");
                    }
                }
                "SET" => {
                    let words: Vec<_> = arg
                        .split_whitespace()
                        .map(str::to_ascii_uppercase)
                        .collect();
                    let enabled = words.get(1).is_some_and(|s| s == "ON");
                    match words.first().map(String::as_str) {
                        Some("DEFINE") => define = enabled,
                        Some("ECHO") => echo = enabled,
                        Some("SERVEROUTPUT") => output_settings.dbms_output = enabled,
                        Some("AUTOCOMMIT") => output_settings.auto_commit = enabled,
                        _ => anyhow::bail!("Unsupported script option {arg}"),
                    }
                }
                "SPOOL" => {
                    if arg.eq_ignore_ascii_case("OFF") {
                        spool = None;
                    } else {
                        let path = unit.directory.join(arg.trim_matches(['\'', '"']));
                        std::fs::File::create(&path)?;
                        spool = Some(path);
                    }
                }
                "EXIT" | "QUIT" => exit = true,
                _ if command.starts_with('@') || command == "START" => {
                    let filename = if command == "START" {
                        arg
                    } else {
                        sql.trim_start_matches('@').trim()
                    };
                    let path = unit.directory.join(filename.trim_matches(['\'', '"']));
                    anyhow::ensure!(depth < 12, "Nested script depth exceeded");
                    let child = std::fs::read_to_string(&path)?;
                    let dir = path.parent().unwrap_or(&unit.directory);
                    pending.extend(
                        units(&child, dir, 1)
                            .into_iter()
                            .rev()
                            .map(|u| (u, depth + 1)),
                    );
                }
                _ => {
                    if echo {
                        writeln!(report.script_output, "{sql}")?;
                    }
                    outcome = backend
                        .execute_editor(&sql, &output_settings, cancel.clone(), &mut |page| {
                            if !page.columns.is_empty() {
                                cols = page.columns;
                            }
                            more = page.more;
                            rows.extend(page.rows);
                        })
                        .await?;
                    if !cols.is_empty() {
                        writeln!(
                            report.script_output,
                            "{}",
                            cols.iter()
                                .map(|col| col.name.as_str())
                                .collect::<Vec<_>>()
                                .join(" | ")
                        )?;
                        for row in &rows {
                            writeln!(
                                report.script_output,
                                "{}",
                                row.iter()
                                    .map(crate::db::session_browser::text)
                                    .collect::<Vec<_>>()
                                    .join(" | ")
                            )?;
                        }
                    }
                    for line in &outcome.dbms_output {
                        writeln!(report.script_output, "{line}")?;
                    }
                    report
                        .dbms_output
                        .extend(outcome.dbms_output.iter().cloned());
                    if !outcome.message.is_empty() {
                        writeln!(report.script_output, "{}", outcome.message)?;
                    }
                }
            }
            Ok(())
        }
        .await;
        cancelled = outcome.cancelled;
        let partial = more && (result.is_err() || cancelled);
        if partial {
            let _ = writeln!(
                report.script_output,
                "Line {} · Partial result · {} rows received.",
                unit.line,
                rows.len()
            );
        }
        let lost = result
            .as_ref()
            .err()
            .is_some_and(crate::db::oracle_thin::session_lost);
        let rejected_packet = result.as_ref().err().is_some_and(|error| {
            matches!(
                error.downcast_ref::<oracle_rs::Error>(),
                Some(oracle_rs::Error::OracleError { code: 3137, .. })
            )
        });
        let mut error = result
            .err()
            .map(|error| format!("Line {} · {}", unit.line, execution_error(&error)));
        // Never run an exit transaction on a replacement connection. Keep both
        // diagnostics if the exit action itself loses its reply.
        if !lost
            && !rejected_packet
            && let (Some(message), Some(action)) = (&mut error, &on_error)
        {
            let transaction = match action.split_whitespace().last() {
                Some("COMMIT") => backend.commit().await,
                Some("ROLLBACK") => backend.rollback().await,
                _ => Ok(String::new()),
            };
            if let Err(failure) = transaction {
                let _ = write!(
                    message,
                    "\nWHENEVER {action} · {}",
                    execution_error(&failure)
                );
            }
        }
        if let Some(error) = &error {
            report.error_count += 1;
            let _ = writeln!(report.script_output, "{error}");
        }
        if lost {
            let _ = writeln!(
                report.script_output,
                "Script stopped after losing the Oracle connection."
            );
        } else if rejected_packet {
            let _ = writeln!(
                report.script_output,
                "Script stopped after the TTC protocol error."
            );
        }
        if let Some(path) = &spool {
            use std::io::Write;
            if let Err(error) = std::fs::OpenOptions::new()
                .append(true)
                .open(path)
                .and_then(|mut file| {
                    file.write_all(
                        report
                            .script_output
                            .as_bytes()
                            .get(offset..)
                            .unwrap_or_default(),
                    )
                })
            {
                report.error_count += 1;
                let _ = writeln!(report.script_output, "Spool failed: {error}");
                spool = None;
            }
        }
        if !cols.is_empty() || error.is_some() || !outcome.message.is_empty() {
            report.statements.push(ScriptStatementResult {
                partial,
                cancelled,
                index: unit.line,
                sql: unit.text,
                ok: error.is_none() && !cancelled,
                elapsed_ms: outcome.elapsed_ms,
                message: error.clone().unwrap_or(outcome.message),
                rows_affected: outcome.rows_affected,
                row_count: rows.len(),
                columns: cols,
                rows,
            });
        }
        if lost || rejected_packet || (error.is_some() && on_error.is_some()) || exit || cancelled {
            break;
        }
    }
    report.environment = env;
    report.total_elapsed_ms = start.elapsed().as_millis() as u64;
    (report, cancelled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_directives_and_preserves_plsql_and_string_literals() {
        let script = "PROMPT ready\nSELECT 'text;value' FROM DUAL;\nBEGIN\n NULL;\nEND;\n/\nWHENEVER SQLERROR EXIT";
        let items = units(script, Path::new("."), 1);
        assert_eq!(items.len(), 4);
        assert_eq!(items[0].text, "PROMPT ready");
        assert!(items[1].text.contains("'text;value'"));
        assert!(items[2].text.contains("NULL;"));
        assert_eq!(items[3].line, 7);
    }

    #[test]
    fn expands_known_variables_and_errors_on_undefined_names() {
        let env = BTreeMap::from([("TAB".into(), "EMP".into())]);
        assert_eq!(
            substitute("SELECT * FROM &TAB.;", &env, &env).unwrap(),
            "SELECT * FROM EMP;"
        );
        assert!(substitute("&MISSING", &env, &env).is_err());
        assert_eq!(
            substitution_names("ACCEPT name\nDEFINE number=1\nSELECT &name, &number FROM DUAL;"),
            vec!["NAME"]
        );
    }
}

#[test]
fn script56_order_and_define_switches() {
    assert_eq!(
        substitution_names(
            "SET DEFINE OFF\nPROMPT &literal\nSET DEFINE ON\nPROMPT &before\nDEFINE before=4\nDEFINE a=1\nDEFINE b=2\nUNDEFINE a b\nPROMPT &b &a"
        ),
        vec!["BEFORE", "B", "A"]
    );
}
