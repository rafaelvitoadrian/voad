use std::collections::BTreeSet;
use std::ops::Range;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::editor_tools;
use crate::toad_icons;

const PREFS_FORMAT: &str = "voad-editor-prefs";
const PREFS_VERSION: u32 = 1;
const RECOVERY_FORMAT: &str = "voad-editor-recovery";
const RECOVERY_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TabMode {
    #[default]
    Spaces,
    Tab,
    Smart,
}

impl TabMode {
    pub const ALL: [Self; 3] = [Self::Spaces, Self::Tab, Self::Smart];

    pub fn label(self) -> &'static str {
        match self {
            Self::Spaces => "Spaces",
            Self::Tab => "Tab",
            Self::Smart => "Smart",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WordWrapMode {
    Character,
    Whitespace,
    #[default]
    Word,
}

impl WordWrapMode {
    pub const ALL: [Self; 3] = [Self::Character, Self::Whitespace, Self::Word];

    pub fn label(self) -> &'static str {
        match self {
            Self::Character => "Character",
            Self::Whitespace => "Whitespace",
            Self::Word => "Word",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FoldingStyle {
    Arrow,
    PlusMinus,
    #[default]
    BoxTree,
    CircleTree,
}

impl FoldingStyle {
    pub const ALL: [Self; 4] = [
        Self::Arrow,
        Self::PlusMinus,
        Self::BoxTree,
        Self::CircleTree,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Arrow => "Arrow",
            Self::PlusMinus => "Plus/Minus",
            Self::BoxTree => "Box Tree",
            Self::CircleTree => "Circle Tree",
        }
    }

    pub fn glyph(self, folded: bool) -> &'static str {
        match (self, folded) {
            (Self::Arrow, true) => "▸",
            (Self::Arrow, false) => "▾",
            (Self::PlusMinus, true) => "+",
            (Self::PlusMinus, false) => "−",
            (Self::BoxTree, true) => "[+]",
            (Self::BoxTree, false) => "[−]",
            (Self::CircleTree, true) => "⊕",
            (Self::CircleTree, false) => "⊖",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum EdgeMode {
    None,
    #[default]
    Line,
    Background,
}

impl EdgeMode {
    pub const ALL: [Self; 3] = [Self::None, Self::Line, Self::Background];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Line => "Line",
            Self::Background => "Background",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LexerLanguage {
    #[default]
    SqlPlSql,
    PlainText,
}

impl LexerLanguage {
    pub const ALL: [Self; 2] = [Self::SqlPlSql, Self::PlainText];

    pub fn label(self) -> &'static str {
        match self {
            Self::SqlPlSql => "Oracle SQL / PL/SQL",
            Self::PlainText => "Plain Text",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LexerCharCase {
    #[default]
    Unchanged,
    Upper,
    Lower,
    InitialCaps,
}

impl LexerCharCase {
    pub const ALL: [Self; 4] = [
        Self::Unchanged,
        Self::Upper,
        Self::Lower,
        Self::InitialCaps,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Unchanged => "Unchanged",
            Self::Upper => "Upper",
            Self::Lower => "Lower",
            Self::InitialCaps => "Initial Caps",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TokenKind {
    #[default]
    Keyword,
    Comment,
    StringLiteral,
    Number,
    Identifier,
    Operator,
    ObjectName,
}

impl TokenKind {
    pub const ALL: [Self; 7] = [
        Self::Keyword,
        Self::Comment,
        Self::StringLiteral,
        Self::Number,
        Self::Identifier,
        Self::Operator,
        Self::ObjectName,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Keyword => "Keywords",
            Self::Comment => "Comments",
            Self::StringLiteral => "Strings",
            Self::Number => "Numbers",
            Self::Identifier => "Identifiers",
            Self::Operator => "Operators / Symbols",
            Self::ObjectName => "Database Objects",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TokenStyle {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub char_case: LexerCharCase,
    pub squiggles: bool,
    pub use_default_font_style: bool,
}

impl Default for TokenStyle {
    fn default() -> Self {
        Self {
            bold: false,
            italic: false,
            underline: false,
            char_case: LexerCharCase::Unchanged,
            squiggles: false,
            use_default_font_style: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LexerSettings {
    pub language: LexerLanguage,
    pub extensions: String,
    pub font_size: f32,
    pub highlight_tables: bool,
    pub highlight_views: bool,
    pub highlight_procedures: bool,
    pub keyword: TokenStyle,
    pub comment: TokenStyle,
    pub string_literal: TokenStyle,
    pub number: TokenStyle,
    pub identifier: TokenStyle,
    pub operator: TokenStyle,
    pub object_name: TokenStyle,
}

impl Default for LexerSettings {
    fn default() -> Self {
        Self {
            language: LexerLanguage::SqlPlSql,
            extensions: ".sql,.pls,.pks,.pkb,.prc,.fnc,.trg,.vw".into(),
            font_size: 12.5,
            highlight_tables: true,
            highlight_views: true,
            highlight_procedures: true,
            keyword: TokenStyle {
                bold: false,
                use_default_font_style: true,
                ..Default::default()
            },
            comment: TokenStyle {
                italic: true,
                use_default_font_style: false,
                ..Default::default()
            },
            string_literal: TokenStyle::default(),
            number: TokenStyle::default(),
            identifier: TokenStyle::default(),
            operator: TokenStyle::default(),
            object_name: TokenStyle {
                bold: true,
                use_default_font_style: false,
                ..Default::default()
            },
        }
    }
}

impl LexerSettings {
    pub fn style_mut(&mut self, kind: TokenKind) -> &mut TokenStyle {
        match kind {
            TokenKind::Keyword => &mut self.keyword,
            TokenKind::Comment => &mut self.comment,
            TokenKind::StringLiteral => &mut self.string_literal,
            TokenKind::Number => &mut self.number,
            TokenKind::Identifier => &mut self.identifier,
            TokenKind::Operator => &mut self.operator,
            TokenKind::ObjectName => &mut self.object_name,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum EscapePolicy {
    #[default]
    Prompt,
    Always,
    Never,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EditorPrefs {
    pub query_escape: EscapePolicy,
    pub standard_toolbar: bool,
    pub file_toolbar: bool,
    // Tabs & Indentation (TFRMOPTIONS GroupBox35)
    pub tab_mode: TabMode,
    pub tab_stops: usize,
    pub auto_indent: bool,
    pub smart_home: bool,
    pub smart_end: bool,
    // Word Wrap (TFRMOPTIONS GroupBox30 & GroupBox52)
    pub word_wrap: bool,
    pub word_wrap_mode: WordWrapMode,
    pub show_word_wrap_indicator: bool,
    // Folding (TFRMOPTIONS GroupBox34)
    pub folding_enabled: bool,
    pub folding_style: FoldingStyle,
    // Display & Whitespace (TFRMOPTIONS GroupBox52 & GroupBox26)
    pub show_line_numbers: bool,
    pub show_whitespace: bool,
    pub show_eol: bool,
    pub show_indent_guides: bool,
    pub edge_mode: EdgeMode,
    pub edge_column: usize,
    // Backup / Autosave & Recovery (TFRMOPTIONS GroupBox47)
    pub autosave_enabled: bool,
    pub autosave_interval_mins: u32,
    // Lexer & Styling (TFORMCONFIGURELEXERS)
    pub lexer: LexerSettings,
}

impl Default for EditorPrefs {
    fn default() -> Self {
        Self {
            tab_mode: TabMode::Spaces,
            tab_stops: 2,
            auto_indent: true,
            smart_home: true,
            smart_end: false,
            word_wrap: false,
            word_wrap_mode: WordWrapMode::Word,
            show_word_wrap_indicator: true,
            folding_enabled: true,
            folding_style: FoldingStyle::BoxTree,
            query_escape: EscapePolicy::default(),
            standard_toolbar: false,
            file_toolbar: false,
            show_line_numbers: true,
            show_whitespace: false,
            show_eol: false,
            show_indent_guides: false,
            edge_mode: EdgeMode::Line,
            edge_column: 80,
            autosave_enabled: true,
            autosave_interval_mins: 3,
            lexer: LexerSettings::default(),
        }
    }
}

impl EditorPrefs {
    pub fn normalized(mut self) -> Self {
        self.tab_stops = self.tab_stops.clamp(1, 16);
        self.edge_column = self.edge_column.clamp(1, 300);
        self.autosave_interval_mins = self.autosave_interval_mins.clamp(1, 60);
        self.lexer.font_size = self.lexer.font_size.clamp(8.0, 28.0);
        self
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PrefsEnvelope {
    format: String,
    version: u32,
    prefs: EditorPrefs,
}

pub fn prefs_file_path() -> PathBuf {
    crate::paths::voad_data_dir().join("editor_prefs.json")
}

pub fn load_prefs_from(path: &Path) -> Result<EditorPrefs, String> {
    if !path.exists() {
        return Ok(EditorPrefs::default());
    }
    let raw = std::fs::read_to_string(path)
        .map_err(|e| format!("Failed reading editor preferences: {e}"))?;
    let env: PrefsEnvelope = serde_json::from_str(&raw)
        .map_err(|e| format!("Invalid editor preferences format: {e}"))?;
    if env.format != PREFS_FORMAT {
        return Err(format!("Unknown editor preferences format: {}", env.format));
    }
    if env.version != PREFS_VERSION {
        return Err(format!("Unsupported editor preferences version: {}", env.version));
    }
    Ok(env.prefs.normalized())
}

pub fn save_prefs_to(path: &Path, prefs: &EditorPrefs) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Could not create editor prefs dir: {e}"))?;
    }
    let env = PrefsEnvelope {
        format: PREFS_FORMAT.into(),
        version: PREFS_VERSION,
        prefs: prefs.clone().normalized(),
    };
    let json = serde_json::to_string_pretty(&env).map_err(|e| format!("Serialize error: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json).map_err(|e| format!("Write temp editor prefs failed: {e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("Save editor prefs failed: {e}"))?;
    Ok(())
}

// ============================================================================
// Autosave & Recovery snapshots (TFRMOPTIONS cbUseBackupEngine)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryTabSnapshot {
    pub title: String,
    pub tab_kind: String,
    pub file_path: Option<String>,
    pub connection_label: String,
    pub sql: String,
    pub saved_at_epoch_secs: u64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RecoveryEnvelope {
    format: String,
    version: u32,
    tabs: Vec<RecoveryTabSnapshot>,
}

pub fn recovery_file_path() -> PathBuf {
    crate::paths::voad_data_dir().join("editor_recovery.json")
}

pub fn load_recovery_from(path: &Path) -> Result<Vec<RecoveryTabSnapshot>, String> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let raw = std::fs::read_to_string(path)
        .map_err(|e| format!("Failed reading editor recovery snapshot: {e}"))?;
    let env: RecoveryEnvelope = serde_json::from_str(&raw)
        .map_err(|e| format!("Invalid editor recovery snapshot: {e}"))?;
    if env.format != RECOVERY_FORMAT {
        return Err(format!("Unknown recovery format: {}", env.format));
    }
    if env.version != RECOVERY_VERSION {
        return Err(format!("Unsupported recovery version: {}", env.version));
    }
    Ok(env
        .tabs
        .into_iter()
        .filter(|t| !t.sql.trim().is_empty())
        .collect())
}

pub fn save_recovery_to(path: &Path, tabs: &[RecoveryTabSnapshot]) -> Result<(), String> {
    let non_empty: Vec<RecoveryTabSnapshot> = tabs
        .iter()
        .filter(|t| !t.sql.trim().is_empty())
        .cloned()
        .collect();
    if non_empty.is_empty() {
        if path.exists() {
            let _ = std::fs::remove_file(path);
        }
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Could not create recovery dir: {e}"))?;
    }
    let env = RecoveryEnvelope {
        format: RECOVERY_FORMAT.into(),
        version: RECOVERY_VERSION,
        tabs: non_empty,
    };
    let json = serde_json::to_string_pretty(&env).map_err(|e| format!("Serialize error: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json).map_err(|e| format!("Write temp recovery file failed: {e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("Save recovery file failed: {e}"))?;
    Ok(())
}

pub fn clear_recovery_at(path: &Path) -> Result<(), String> {
    if path.exists() {
        std::fs::remove_file(path).map_err(|e| format!("Could not clear recovery file: {e}"))?;
    }
    Ok(())
}

// ============================================================================
// Smart Tabs, Auto-Indent, Block Indent / Unindent, Smart Home / End
// ============================================================================

fn line_start_char(text: &str, pos: usize) -> usize {
    let b = editor_tools::char_to_byte(text, pos);
    let ls_b = text[..b].rfind('\n').map_or(0, |i| i + 1);
    editor_tools::byte_to_char(text, ls_b)
}

fn line_end_char(text: &str, pos: usize) -> usize {
    let b = editor_tools::char_to_byte(text, pos);
    let le_b = text[b..]
        .find('\n')
        .map_or(text.len(), |off| b + off);
    let trimmed = if le_b > 0 && text.as_bytes()[le_b - 1] == b'\r' {
        le_b - 1
    } else {
        le_b
    };
    editor_tools::byte_to_char(text, trimmed)
}

/// Computes what a Tab key should insert at `caret` for Spaces / Tab / Smart mode.
pub fn tab_insertion(text: &str, caret: usize, prefs: &EditorPrefs) -> String {
    let stops = prefs.tab_stops.clamp(1, 16);
    match prefs.tab_mode {
        TabMode::Tab => "\t".to_owned(),
        TabMode::Spaces => {
            let ls = line_start_char(text, caret);
            let col = caret.saturating_sub(ls);
            let count = stops - (col % stops);
            " ".repeat(count)
        }
        TabMode::Smart => {
            let ls = line_start_char(text, caret);
            let col = caret.saturating_sub(ls);
            let ls_b = editor_tools::char_to_byte(text, ls);
            // Look upward for the nearest previous non-empty line and find the next word/token column > col
            let prev_region = &text[..ls_b];
            for prev_line in prev_region.lines().rev() {
                let line = prev_line.trim_end_matches('\r');
                if line.trim().is_empty() {
                    continue;
                }
                let chars: Vec<char> = line.chars().collect();
                let mut i = col;
                // If inside non-whitespace, advance past current token first
                while i < chars.len() && !chars[i].is_whitespace() {
                    i += 1;
                }
                // Advance past whitespace to next token start
                while i < chars.len() && chars[i].is_whitespace() {
                    i += 1;
                }
                if i > col && i < chars.len() {
                    return " ".repeat(i - col);
                }
                // Otherwise align to leading indent if caret is before it
                let lead = chars.iter().take_while(|c| c.is_whitespace()).count();
                if lead > col {
                    return " ".repeat(lead - col);
                }
                break;
            }
            let count = stops - (col % stops);
            " ".repeat(count)
        }
    }
}

/// Computes newline + auto-indent string when pressing Enter at `caret`.
pub fn auto_indent_newline(text: &str, caret: usize, prefs: &EditorPrefs) -> String {
    let ls = line_start_char(text, caret);
    let ls_b = editor_tools::char_to_byte(text, ls);
    let caret_b = editor_tools::char_to_byte(text, caret);
    let line_prefix = &text[ls_b..caret_b];
    if !prefs.auto_indent {
        return "\n".to_owned();
    }
    let leading: String = line_prefix
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect();
    let trimmed = line_prefix.trim_end();
    let upper = trimmed.to_ascii_uppercase();
    let last_word = upper
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .rfind(|w| !w.is_empty())
        .unwrap_or("");
    let extra = if matches!(
        last_word,
        "BEGIN" | "DECLARE" | "THEN" | "LOOP" | "ELSE" | "EXCEPTION" | "IS" | "AS"
    ) || trimmed.ends_with('(')
    {
        if prefs.tab_mode == TabMode::Tab {
            "\t".to_owned()
        } else {
            " ".repeat(prefs.tab_stops.clamp(1, 16))
        }
    } else {
        String::new()
    };
    format!("\n{leading}{extra}")
}

/// Indents or unindents all lines intersecting `selection`. Returns new `(text, new_selection)`.
pub fn indent_lines(
    text: &str,
    selection: Range<usize>,
    unindent: bool,
    prefs: &EditorPrefs,
) -> (String, Range<usize>) {
    let total_chars = text.chars().count();
    let sel_start = selection.start.min(total_chars);
    let sel_end = selection.end.min(total_chars);
    let block_start = line_start_char(text, sel_start);
    // If selection ends at column 0 of a later line (not empty), don't include that trailing line
    let effective_end = if sel_end > sel_start && sel_end == line_start_char(text, sel_end) {
        sel_end.saturating_sub(1)
    } else {
        sel_end
    };
    let block_end = line_end_char(text, effective_end);

    let b0 = editor_tools::char_to_byte(text, block_start);
    let b1 = editor_tools::char_to_byte(text, block_end);
    let slice = &text[b0..b1];
    let stops = prefs.tab_stops.clamp(1, 16);
    let unit = if prefs.tab_mode == TabMode::Tab {
        "\t".to_owned()
    } else {
        " ".repeat(stops)
    };

    let mut new_slice = String::with_capacity(slice.len() + 32);
    let mut first_line_delta: isize = 0;
    let mut total_delta: isize = 0;
    for (idx, part) in slice.split_inclusive('\n').enumerate() {
        if unindent {
            let removed = if let Some(rest) = part.strip_prefix('\t') {
                new_slice.push_str(rest);
                1usize
            } else {
                let spaces = part.chars().take(stops).take_while(|&c| c == ' ').count();
                new_slice.push_str(&part[spaces..]);
                spaces
            };
            if idx == 0 {
                first_line_delta = -(removed as isize);
            }
            total_delta -= removed as isize;
        } else {
            new_slice.push_str(&unit);
            new_slice.push_str(part);
            let added = unit.chars().count() as isize;
            if idx == 0 {
                first_line_delta = added;
            }
            total_delta += added;
        }
    }
    if slice.is_empty() && !unindent {
        new_slice.push_str(&unit);
        first_line_delta = unit.chars().count() as isize;
        total_delta = first_line_delta;
    }

    let mut out = String::with_capacity(text.len() + new_slice.len());
    out.push_str(&text[..b0]);
    out.push_str(&new_slice);
    out.push_str(&text[b1..]);

    let new_start = ((sel_start as isize) + first_line_delta).max(block_start as isize) as usize;
    let new_end = ((sel_end as isize) + total_delta).max(new_start as isize) as usize;
    (out, new_start..new_end)
}

/// Smart Home target: toggles between first non-whitespace character and column 0.
pub fn smart_home_target(text: &str, caret: usize) -> usize {
    let ls = line_start_char(text, caret);
    let le = line_end_char(text, caret);
    let b0 = editor_tools::char_to_byte(text, ls);
    let b1 = editor_tools::char_to_byte(text, le);
    let first_non_ws = text[b0..b1]
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .count();
    let target = ls + first_non_ws;
    if caret == target { ls } else { target }
}

/// Smart End target: toggles between last non-whitespace character and line end.
pub fn smart_end_target(text: &str, caret: usize) -> usize {
    let ls = line_start_char(text, caret);
    let le = line_end_char(text, caret);
    let b0 = editor_tools::char_to_byte(text, ls);
    let b1 = editor_tools::char_to_byte(text, le);
    let trailing_ws = text[b0..b1]
        .chars()
        .rev()
        .take_while(|c| *c == ' ' || *c == '\t')
        .count();
    let trimmed_end = le.saturating_sub(trailing_ws);
    if caret == trimmed_end { le } else { trimmed_end }
}

// ============================================================================
// Code Folding Engine (TFRMOPTIONS GroupBox34 & TFORMTOADEDITOR FoldAll/UnfoldAll)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoldRegion {
    /// 0-based start line index
    pub start_line: usize,
    /// 0-based inclusive end line index (> start_line)
    pub end_line: usize,
    pub label: &'static str,
}

/// Detects foldable SQL/PL/SQL blocks (`BEGIN..END`, `IF..END IF`, `LOOP..END LOOP`,
/// `CASE..END`, `/* .. */`, and multi-line parenthesized blocks).
pub fn detect_fold_regions(text: &str) -> Vec<FoldRegion> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut regions = Vec::new();
    let mut stack: Vec<(usize, &'static str)> = Vec::new();
    let mut paren_stack: Vec<usize> = Vec::new();
    let mut comment_start: Option<usize> = None;

    for (line_idx, raw) in lines.iter().enumerate() {
        let line = raw.trim_end_matches('\r');
        // Handle multi-line block comments
        if let Some(cs) = comment_start {
            if line.contains("*/") {
                if line_idx > cs {
                    regions.push(FoldRegion {
                        start_line: cs,
                        end_line: line_idx,
                        label: "comment",
                    });
                }
                comment_start = None;
            }
            continue;
        }
        let trimmed = line.trim();
        if trimmed.starts_with("--") {
            continue;
        }
        if let Some(open_pos) = line.find("/*")
            && !line[open_pos + 2..].contains("*/")
        {
            comment_start = Some(line_idx);
            continue;
        }

        // Strip inline comments and single-quoted strings for keyword scanning
        let code = strip_strings_and_line_comment(line);
        let upper = code.to_ascii_uppercase();
        let words: Vec<&str> = upper
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .filter(|w| !w.is_empty())
            .collect();

        // Check END closers first
        if words.first().copied() == Some("END") {
            let closer = words.get(1).copied().unwrap_or("");
            let target = match closer {
                "IF" => Some("IF"),
                "LOOP" => Some("LOOP"),
                "CASE" => Some("CASE"),
                _ => None,
            };
            let popped = if let Some(kind) = target {
                stack
                    .iter()
                    .rposition(|(_, k)| *k == kind)
                    .map(|pos| stack.remove(pos))
            } else {
                stack.pop()
            };
            if let Some((start, label)) = popped
                && line_idx > start
            {
                regions.push(FoldRegion {
                    start_line: start,
                    end_line: line_idx,
                    label,
                });
            }
        } else {
            // Openers
            let first = words.first().copied().unwrap_or("");
            let last = words.last().copied().unwrap_or("");
            if first == "BEGIN" || (first == "DECLARE" && !words.contains(&"BEGIN")) {
                stack.push((line_idx, "BEGIN"));
            } else if first == "IF" || (first == "ELSIF" && false) {
                if !words.contains(&"END") {
                    stack.push((line_idx, "IF"));
                }
            } else if first == "LOOP" || last == "LOOP" {
                stack.push((line_idx, "LOOP"));
            } else if first == "CASE" || words.contains(&"CASE") && !words.contains(&"END") {
                stack.push((line_idx, "CASE"));
            }
        }

        // Track multi-line parentheses
        for ch in code.chars() {
            if ch == '(' {
                paren_stack.push(line_idx);
            } else if ch == ')'
                && let Some(p_start) = paren_stack.pop()
                && line_idx > p_start
                && !regions.iter().any(|r| r.start_line == p_start)
            {
                regions.push(FoldRegion {
                    start_line: p_start,
                    end_line: line_idx,
                    label: "(...)",
                });
            }
        }
    }

    regions.sort_by_key(|r| (r.start_line, std::cmp::Reverse(r.end_line)));
    regions.dedup_by_key(|r| r.start_line);
    regions
}

fn strip_strings_and_line_comment(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    let mut in_str = false;
    while let Some(ch) = chars.next() {
        if in_str {
            if ch == '\'' {
                if chars.peek() == Some(&'\'') {
                    chars.next();
                } else {
                    in_str = false;
                }
            }
            out.push(' ');
        } else if ch == '\'' {
            in_str = true;
            out.push(' ');
        } else if ch == '-' && chars.peek() == Some(&'-') {
            break;
        } else {
            out.push(ch);
        }
    }
    out
}

#[derive(Debug, Clone)]
pub struct FoldedSpan {
    pub marker: String,
    pub start_line: usize,
    pub hidden_lines: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct FoldedView {
    pub display_text: String,
    /// Maps each 0-based display line index -> 0-based original source line index
    pub display_to_source_line: Vec<usize>,
    pub spans: Vec<FoldedSpan>,
}

/// Builds a lossless folded display projection of `source`.
pub fn build_folded_view(
    source: &str,
    regions: &[FoldRegion],
    folded_starts: &BTreeSet<usize>,
) -> FoldedView {
    let src_lines: Vec<&str> = source.split('\n').collect();
    if folded_starts.is_empty() || regions.is_empty() {
        return FoldedView {
            display_text: source.to_owned(),
            display_to_source_line: (0..src_lines.len()).collect(),
            spans: Vec::new(),
        };
    }

    let mut out_lines: Vec<String> = Vec::with_capacity(src_lines.len());
    let mut line_map: Vec<usize> = Vec::with_capacity(src_lines.len());
    let mut spans: Vec<FoldedSpan> = Vec::new();
    let mut i = 0;

    while i < src_lines.len() {
        if folded_starts.contains(&i)
            && let Some(reg) = regions
                .iter()
                .find(|r| r.start_line == i && r.end_line < src_lines.len() && r.end_line > i)
        {
            let hidden_count = reg.end_line - i;
            let marker = format!("  /* … {} line(s) folded [L{}] … */", hidden_count, i + 1);
            let head = src_lines[i].trim_end_matches('\r');
            out_lines.push(format!("{head}{marker}"));
            line_map.push(i);
            spans.push(FoldedSpan {
                marker,
                start_line: i,
                hidden_lines: src_lines[i + 1..=reg.end_line]
                    .iter()
                    .map(|s| (*s).to_owned())
                    .collect(),
            });
            i = reg.end_line + 1;
            continue;
        }
        out_lines.push(src_lines[i].to_owned());
        line_map.push(i);
        i += 1;
    }

    FoldedView {
        display_text: out_lines.join("\n"),
        display_to_source_line: line_map,
        spans,
    }
}

/// Losslessly splices edits made to `edited_display` back into full SQL.
/// If a fold marker is untouched, its hidden lines are preserved and the fold remains active.
/// If a fold marker was modified/deleted by the user, its hidden lines are automatically restored
/// (unfolded) so ZERO characters are ever lost!
pub fn splice_folded_edit(
    view: &FoldedView,
    edited_display: &str,
    folded_starts: &BTreeSet<usize>,
) -> (String, BTreeSet<usize>) {
    if view.spans.is_empty() {
        return (edited_display.to_owned(), folded_starts.clone());
    }
    let mut remaining_folds = folded_starts.clone();
    let mut result_lines: Vec<String> = Vec::new();
    let mut matched_span_starts = BTreeSet::new();

    for line in edited_display.split('\n') {
        if let Some(span) = view.spans.iter().find(|s| line.contains(&s.marker)) {
            let cleaned = line.replace(&span.marker, "");
            result_lines.push(cleaned);
            result_lines.extend(span.hidden_lines.iter().cloned());
            matched_span_starts.insert(span.start_line);
        } else {
            result_lines.push(line.to_owned());
        }
    }

    // Safety net: if the user edited/deleted a fold marker line, unfold it and keep its hidden lines
    for span in &view.spans {
        if !matched_span_starts.contains(&span.start_line) {
            remaining_folds.remove(&span.start_line);
            let insert_at = span.start_line.saturating_add(1).min(result_lines.len());
            for (offset, hidden) in span.hidden_lines.iter().enumerate() {
                result_lines.insert(insert_at + offset, hidden.clone());
            }
        }
    }

    (result_lines.join("\n"), remaining_folds)
}

// ============================================================================
// Exact Toad TFORMTOADEDITOR Icons (actIndent = 119, actUnindent = 120)
// ============================================================================

pub fn icon_indent() -> toad_icons::Icon {
    toad_icons::database::indexed(119).unwrap_or(toad_icons::FORMAT)
}

pub fn icon_unindent() -> toad_icons::Icon {
    toad_icons::database::indexed(120).unwrap_or(toad_icons::FORMAT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smart_tabs_spaces_tab_and_auto_indent_work_accurately() {
        let mut prefs = EditorPrefs {
            tab_stops: 4,
            tab_mode: TabMode::Spaces,
            ..Default::default()
        };

        // Spaces mode pads to next multiple of 4
        assert_eq!(tab_insertion("SELECT", 6, &prefs), "  ");
        assert_eq!(tab_insertion("SELECT  ", 8, &prefs), "    ");

        // Tab mode inserts literal tab
        prefs.tab_mode = TabMode::Tab;
        assert_eq!(tab_insertion("SELECT", 6, &prefs), "\t");

        // Smart mode aligns to next token column on previous non-empty line
        prefs.tab_mode = TabMode::Smart;
        let sql = "SELECT emp_id, last_name\nFROM";
        // On line 2 after "FROM" (col 4), previous line's next token after col 4 is "emp_id" at col 7 -> 3 spaces
        assert_eq!(tab_insertion(sql, sql.len(), &prefs), "   ");

        // Auto-indent copies indent and adds one level after BEGIN
        prefs.tab_mode = TabMode::Spaces;
        prefs.tab_stops = 2;
        assert_eq!(auto_indent_newline("  BEGIN", 7, &prefs), "\n    ");
        assert_eq!(auto_indent_newline("  SELECT 1", 10, &prefs), "\n  ");
        prefs.auto_indent = false;
        assert_eq!(auto_indent_newline("  BEGIN", 7, &prefs), "\n");
    }

    #[test]
    fn block_indent_unindent_and_smart_home_end_preserve_selection() {
        let prefs = EditorPrefs {
            tab_mode: TabMode::Spaces,
            tab_stops: 2,
            ..Default::default()
        };
        let sql = "SELECT a\nFROM dual";
        let (indented, sel) = indent_lines(sql, 0..sql.len(), false, &prefs);
        assert_eq!(indented, "  SELECT a\n  FROM dual");
        assert_eq!(sel, 2..indented.len());

        let (unindented, _) = indent_lines(&indented, sel, true, &prefs);
        assert_eq!(unindented, sql);

        // Smart Home toggles between first non-ws and col 0
        let line = "    SELECT 1   ";
        assert_eq!(smart_home_target(line, 10), 4);
        assert_eq!(smart_home_target(line, 4), 0);
        // Smart End toggles between last non-ws and EOL
        assert_eq!(smart_end_target(line, 0), 12);
        assert_eq!(smart_end_target(line, 12), 15);
    }

    #[test]
    fn folding_detects_plsql_blocks_and_preserves_hidden_lines_across_edits() {
        let sql = "DECLARE\n  v NUMBER := 1;\nBEGIN\n  IF v = 1 THEN\n    NULL;\n  END IF;\nEND;\nSELECT 1 FROM dual;";
        let regions = detect_fold_regions(sql);
        assert!(regions.iter().any(|r| r.start_line == 2 && r.end_line == 6));
        assert!(regions.iter().any(|r| r.start_line == 3 && r.end_line == 5));

        let mut folded = BTreeSet::new();
        folded.insert(2);
        let view = build_folded_view(sql, &regions, &folded);
        assert!(view.display_text.contains("4 line(s) folded"));
        assert!(!view.display_text.contains("NULL;"));
        assert_eq!(view.display_to_source_line, vec![0, 1, 2, 7]);

        // Positive: editing outside folded region preserves every hidden line losslessly
        let edited = view.display_text.replace("SELECT 1", "SELECT 2");
        let (restored, still_folded) = splice_folded_edit(&view, &edited, &folded);
        assert!(still_folded.contains(&2));
        assert!(restored.contains("NULL;"));
        assert!(restored.contains("SELECT 2 FROM dual;"));

        // Negative: deleting fold marker line auto-unfolds and NEVER loses hidden lines
        let corrupted = view
            .display_text
            .lines()
            .filter(|l| !l.contains("folded"))
            .collect::<Vec<_>>()
            .join("\n");
        let (recovered, folds_after) = splice_folded_edit(&view, &corrupted, &folded);
        assert!(!folds_after.contains(&2));
        assert!(recovered.contains("NULL;"));
        assert!(recovered.contains("END;"));
    }

    #[test]
    fn prefs_and_recovery_persistence_roundtrip_and_reject_corrupt_files() {
        let dir = std::env::temp_dir().join(format!("voad_edprefs_{}", uuid::Uuid::new_v4()));
        let prefs_path = dir.join("editor_prefs.json");
        let rec_path = dir.join("editor_recovery.json");

        // Positive prefs roundtrip + clamping
        let mut p = EditorPrefs {
            tab_mode: TabMode::Smart,
            tab_stops: 99, // should clamp to 16
            word_wrap: true,
            show_whitespace: true,
            show_eol: true,
            show_indent_guides: true,
            folding_style: FoldingStyle::CircleTree,
            autosave_interval_mins: 5,
            ..Default::default()
        };
        p.lexer.keyword.bold = true;
        save_prefs_to(&prefs_path, &p).unwrap();
        let loaded = load_prefs_from(&prefs_path).unwrap();
        assert_eq!(loaded.tab_mode, TabMode::Smart);
        assert_eq!(loaded.tab_stops, 16);
        assert!(loaded.word_wrap && loaded.show_whitespace && loaded.show_eol);
        assert!(loaded.lexer.keyword.bold);

        // Negative: corrupt prefs format/version rejected
        std::fs::write(&prefs_path, r#"{"format":"wrong","version":1,"prefs":{}}"#).unwrap();
        assert!(load_prefs_from(&prefs_path).is_err());
        std::fs::write(&prefs_path, r#"{"format":"voad-editor-prefs","version":99,"prefs":{}}"#).unwrap();
        assert!(load_prefs_from(&prefs_path).is_err());

        // Positive recovery roundtrip + empty tabs filtered out
        let tabs = vec![
            RecoveryTabSnapshot {
                title: "Tab 1".into(),
                tab_kind: "SQL".into(),
                file_path: None,
                connection_label: "HR@XE".into(),
                sql: "SELECT 42 FROM dual;".into(),
                saved_at_epoch_secs: 1_700_000_000,
            },
            RecoveryTabSnapshot {
                title: "Empty".into(),
                tab_kind: "SQL".into(),
                file_path: None,
                connection_label: "HR@XE".into(),
                sql: "   ".into(),
                saved_at_epoch_secs: 1_700_000_000,
            },
        ];
        save_recovery_to(&rec_path, &tabs).unwrap();
        let rec = load_recovery_from(&rec_path).unwrap();
        assert_eq!(rec.len(), 1);
        assert_eq!(rec[0].sql, "SELECT 42 FROM dual;");

        clear_recovery_at(&rec_path).unwrap();
        assert!(!rec_path.exists());

        // Negative: invalid recovery JSON rejected
        std::fs::write(&rec_path, "{not valid json").unwrap();
        assert!(load_recovery_from(&rec_path).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
