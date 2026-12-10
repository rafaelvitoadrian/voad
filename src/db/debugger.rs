use anyhow::{Result, ensure};
use tokio::sync::{mpsc, oneshot};

#[derive(Clone, Copy, Debug)]
pub(crate) enum Step {
    Continue,
    Into,
    Over,
    Out,
    Abort,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub(crate) struct Pause {
    pub line: Option<u32>,
    pub owner: Option<String>,
    pub unit: Option<String>,
    pub frame: Option<u32>,
    pub reason: Option<i64>,
    pub terminated: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Breakpoint {
    pub owner: String,
    pub unit: String,
    pub namespace: u8,
    pub line: u32,
}

pub(crate) enum Command {
    Step(Step),
    Breakpoint(Breakpoint),
    ToggleBreakpoint(Breakpoint),
    RunTo(Breakpoint),
    RemoveBreakpoint(u32),
    Watch { name: String, frame: u32 },
    Assign { statement: String, frame: u32 },
    Backtrace,
}

pub(crate) enum Event {
    Paused(Pause),
    Detail(String),
    BreakpointChanged(Breakpoint, bool),
}

pub(crate) struct Session {
    pub bindings: Vec<oracle_rs::Value>,
    pub commands: mpsc::Receiver<Command>,
    pub stop: oneshot::Receiver<()>,
    pub events: mpsc::UnboundedSender<Event>,
}

pub(super) fn executable_block(source: &str) -> Result<&str> {
    let trimmed = source.trim().trim_end_matches('/').trim_end();
    let code = crate::sql_engine::strip_leading_comments(trimmed).trim_start();
    let keyword = code
        .split(|c: char| c.is_whitespace() || c == ';')
        .next()
        .unwrap_or_default();
    ensure!(
        ["BEGIN", "DECLARE"]
            .into_iter()
            .any(|word| keyword.eq_ignore_ascii_case(word)),
        "Debug an anonymous PL/SQL block or call a stored procedure inside BEGIN … END."
    );
    ensure!(
        crate::sql_engine::statement_ranges(trimmed).len() == 1
            && trimmed
                .trim_end_matches(';')
                .trim_end()
                .to_ascii_uppercase()
                .ends_with("END"),
        "Enter one complete PL/SQL block with no trailing statement"
    );
    Ok(trimmed)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn debugger_requires_one_anonymous_block() {
        assert!(executable_block("BEGIN null; END;\n/").is_ok());
        assert!(executable_block("CREATE PROCEDURE p IS BEGIN null; END;").is_err());
        assert!(executable_block("BEGIN run(:x); END;").is_ok());
        assert!(executable_block("BEGIN null; END; DROP TABLE X").is_err());
    }
}
