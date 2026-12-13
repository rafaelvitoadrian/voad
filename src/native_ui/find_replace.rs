use std::ops::Range;
use std::path::PathBuf;

use eframe::egui;
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};

use super::{editor_tools, theme};
use crate::toad_icons;

const MACRO_FORMAT: &str = "voad-find-replace-macros";
const MACRO_VERSION: u32 = 1;
const MAX_HISTORY: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FindDirection {
    #[default]
    Forward,
    Backward,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FindOrigin {
    FromCursor,
    #[default]
    EntireScope,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FindOptions {
    pub case_sensitive: bool,
    pub whole_words: bool,
    pub regex: bool,
    pub wrap_around: bool,
    pub prompt_on_replace: bool,
    pub replace_template: bool,
    pub direction: FindDirection,
    pub selected_only: bool,
    pub origin: FindOrigin,
    pub stay_on_top: bool,
    pub display_count: bool,
}

impl Default for FindOptions {
    fn default() -> Self {
        Self {
            case_sensitive: false,
            whole_words: false,
            regex: false,
            wrap_around: true,
            prompt_on_replace: false,
            replace_template: false,
            direction: FindDirection::Forward,
            selected_only: false,
            origin: FindOrigin::EntireScope,
            stay_on_top: true,
            display_count: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FindReplaceMacro {
    pub name: String,
    pub find: String,
    pub replace: String,
    pub options: FindOptions,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct MacroFileEnvelope {
    format: String,
    version: u32,
    macros: Vec<FindReplaceMacro>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FindAllMatch {
    pub line: usize,
    pub col: usize,
    pub range: Range<usize>,
    pub preview: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingReplacePrompt {
    pub range: Range<usize>,
    pub matched_text: String,
    pub replacement: String,
    pub step_all: bool,
    pub replaced_so_far: usize,
}

#[derive(Debug, Default)]
pub struct FindDialogState {
    pub replace_mode: bool,
    pub options: FindOptions,
    pub find_history: Vec<String>,
    pub replace_history: Vec<String>,
    pub find_all_results: Vec<FindAllMatch>,
    pub status_message: String,
    pub pending_prompt: Option<PendingReplacePrompt>,
    pub macro_dialog: Option<MacroDialogMode>,
    pub macro_name_input: String,
    pub macro_selected: Option<usize>,
    pub macro_error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacroDialogMode {
    Save,
    Load,
    Edit,
}

impl FindDialogState {
    pub fn record_find_history(&mut self, value: &str) {
        push_history(&mut self.find_history, value);
    }

    pub fn record_replace_history(&mut self, value: &str) {
        push_history(&mut self.replace_history, value);
    }

    pub fn clear_prompt(&mut self) {
        self.pending_prompt = None;
    }
}

fn push_history(history: &mut Vec<String>, value: &str) {
    if value.is_empty() {
        return;
    }
    history.retain(|item| item != value);
    history.insert(0, value.to_owned());
    history.truncate(MAX_HISTORY);
}

pub fn macros_file_path() -> PathBuf {
    crate::paths::voad_data_dir().join("find_replace_macros.json")
}

pub fn load_macros_from(path: &std::path::Path) -> Result<Vec<FindReplaceMacro>, String> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let raw = std::fs::read_to_string(path).map_err(|e| format!("Failed reading macros: {e}"))?;
    let env: MacroFileEnvelope =
        serde_json::from_str(&raw).map_err(|e| format!("Invalid macro file format: {e}"))?;
    if env.format != MACRO_FORMAT {
        return Err(format!("Unknown macro format: {}", env.format));
    }
    if env.version != MACRO_VERSION {
        return Err(format!("Unsupported macro version: {}", env.version));
    }
    for m in &env.macros {
        if m.name.trim().is_empty() {
            return Err("Macro name cannot be empty.".into());
        }
    }
    Ok(env.macros)
}

pub fn save_macros_to(path: &std::path::Path, macros: &[FindReplaceMacro]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Could not create macro dir: {e}"))?;
    }
    let env = MacroFileEnvelope {
        format: MACRO_FORMAT.into(),
        version: MACRO_VERSION,
        macros: macros.to_vec(),
    };
    let json = serde_json::to_string_pretty(&env).map_err(|e| format!("Serialize error: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json).map_err(|e| format!("Write temp macro file failed: {e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("Save macro file failed: {e}"))?;
    Ok(())
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || matches!(ch, '_' | '$' | '#')
}

pub fn is_whole_word_match(text: &str, byte_start: usize, byte_end: usize) -> bool {
    let matched = &text[byte_start..byte_end];
    let first_is_word = matched.chars().next().is_some_and(is_word_char);
    let last_is_word = matched.chars().next_back().is_some_and(is_word_char);
    let prev_ok = !first_is_word || !text[..byte_start].chars().next_back().is_some_and(is_word_char);
    let next_ok = !last_is_word || !text[byte_end..].chars().next().is_some_and(is_word_char);
    prev_ok && next_ok
}

pub fn compile_pattern(needle: &str, opts: &FindOptions) -> Result<Regex, String> {
    if needle.is_empty() {
        return Err("Enter text to find.".into());
    }
    let expr = if opts.regex {
        needle.to_owned()
    } else {
        regex::escape(needle)
    };
    RegexBuilder::new(&expr)
        .case_insensitive(!opts.case_sensitive)
        .multi_line(true)
        .build()
        .map_err(|e| format!("Invalid regular expression: {e}"))
}

fn normalize_template(template: &str) -> String {
    let mut out = String::with_capacity(template.len());
    let mut chars = template.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.peek().copied() {
                Some('n') => {
                    chars.next();
                    out.push('\n');
                }
                Some('r') => {
                    chars.next();
                    out.push('\r');
                }
                Some('t') => {
                    chars.next();
                    out.push('\t');
                }
                Some('\\') => {
                    chars.next();
                    out.push('\\');
                }
                Some(d) if d.is_ascii_digit() => {
                    chars.next();
                    out.push('$');
                    out.push(d);
                }
                _ => out.push(ch),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

pub fn expand_replacement(
    pattern: &Regex,
    matched_text: &str,
    template: &str,
    use_template: bool,
) -> String {
    if !use_template {
        return template.to_owned();
    }
    let normalized = normalize_template(template);
    if let Some(caps) = pattern.captures(matched_text) {
        let mut expanded = String::new();
        caps.expand(&normalized, &mut expanded);
        expanded
    } else {
        normalized
    }
}

fn collect_valid_matches(
    text: &str,
    pattern: &Regex,
    scope: &Range<usize>,
    whole_words: bool,
) -> Vec<(usize, usize)> {
    if scope.start > scope.end || scope.end > text.chars().count() {
        return Vec::new();
    }
    let scope_b_start = editor_tools::char_to_byte(text, scope.start);
    let scope_b_end = editor_tools::char_to_byte(text, scope.end);
    let scoped = &text[scope_b_start..scope_b_end];
    pattern
        .find_iter(scoped)
        .filter(|m| m.start() < m.end())
        .filter(|m| {
            !whole_words
                || is_whole_word_match(text, scope_b_start + m.start(), scope_b_start + m.end())
        })
        .map(|m| (scope_b_start + m.start(), scope_b_start + m.end()))
        .collect()
}

pub fn find_match_in_scope(
    text: &str,
    pattern: &Regex,
    scope: Range<usize>,
    from_char: usize,
    opts: &FindOptions,
    initial_from_origin: bool,
) -> Option<Range<usize>> {
    let matches = collect_valid_matches(text, pattern, &scope, opts.whole_words);
    if matches.is_empty() {
        return None;
    }
    let backwards = opts.direction == FindDirection::Backward;
    let start_char = if initial_from_origin && opts.origin == FindOrigin::EntireScope {
        if backwards { scope.end } else { scope.start }
    } else {
        from_char.clamp(scope.start, scope.end)
    };
    let start_byte = editor_tools::char_to_byte(text, start_char);

    let chosen = if backwards {
        matches
            .iter()
            .rev()
            .find(|(_, end)| *end <= start_byte)
            .or_else(|| opts.wrap_around.then(|| matches.last()).flatten())
    } else {
        matches
            .iter()
            .find(|(start, _)| *start >= start_byte)
            .or_else(|| opts.wrap_around.then(|| matches.first()).flatten())
    }?;

    Some(editor_tools::byte_to_char(text, chosen.0)..editor_tools::byte_to_char(text, chosen.1))
}

pub fn find_all_in_scope(
    text: &str,
    pattern: &Regex,
    scope: Range<usize>,
    whole_words: bool,
) -> Vec<FindAllMatch> {
    let matches = collect_valid_matches(text, pattern, &scope, whole_words);
    matches
        .into_iter()
        .map(|(b_start, b_end)| {
            let line = text[..b_start].bytes().filter(|&b| b == b'\n').count() + 1;
            let line_start = text[..b_start].rfind('\n').map_or(0, |idx| idx + 1);
            let line_end = text[b_start..]
                .find('\n')
                .map_or(text.len(), |idx| b_start + idx);
            let col = text[line_start..b_start].chars().count() + 1;
            let preview = text[line_start..line_end].trim_end_matches('\r').trim().to_owned();
            let c_start = editor_tools::byte_to_char(text, b_start);
            let c_end = editor_tools::byte_to_char(text, b_end);
            FindAllMatch {
                line,
                col,
                range: c_start..c_end,
                preview,
            }
        })
        .collect()
}

pub fn replace_all_in_scope(
    text: &str,
    pattern: &Regex,
    scope: Range<usize>,
    replacement: &str,
    opts: &FindOptions,
) -> (usize, String) {
    if scope.start > scope.end || scope.end > text.chars().count() {
        return (0, String::new());
    }
    let scope_b_start = editor_tools::char_to_byte(text, scope.start);
    let scope_b_end = editor_tools::char_to_byte(text, scope.end);
    let matches = collect_valid_matches(text, pattern, &scope, opts.whole_words);
    if matches.is_empty() {
        return (0, text[scope_b_start..scope_b_end].to_owned());
    }
    let mut out = String::with_capacity(scope_b_end - scope_b_start);
    let mut last = scope_b_start;
    let count = matches.len();
    for (b_start, b_end) in matches {
        out.push_str(&text[last..b_start]);
        let rep = expand_replacement(pattern, &text[b_start..b_end], replacement, opts.replace_template);
        out.push_str(&rep);
        last = b_end;
    }
    out.push_str(&text[last..scope_b_end]);
    (count, out)
}

pub fn macro_icon_save() -> toad_icons::Icon {
    toad_icons::database::indexed(16).unwrap_or(toad_icons::ED_SAVE)
}

pub fn macro_icon_load() -> toad_icons::Icon {
    toad_icons::database::indexed(15).unwrap_or(toad_icons::ED_OPEN)
}

pub fn macro_icon_edit() -> toad_icons::Icon {
    toad_icons::database::indexed(724).unwrap_or(toad_icons::OPTIONS)
}

pub fn render_macro_dialog(
    ctx: &egui::Context,
    dialog_id: egui::Id,
    state: &mut FindDialogState,
    find_text: &mut String,
    replace_text: &mut String,
    macros: &mut Vec<FindReplaceMacro>,
    status_out: &mut String,
) {
    let Some(mode) = state.macro_dialog else {
        return;
    };
    let title = match mode {
        MacroDialogMode::Save => "Save Find/Replace Macro",
        MacroDialogMode::Load => "Load Find/Replace Macro",
        MacroDialogMode::Edit => "Edit Find/Replace Macros",
    };
    let mut open = true;
    let mut close_now = false;
    crate::native_ui::design::window(title)
        .id(dialog_id.with("macro-window"))
        .open(&mut open)
        .collapsible(false)
        .default_width(420.)
        .show(ctx, |ui| {
            if let Some(err) = &state.macro_error {
                theme::error_banner(ui, err);
                ui.add_space(4.);
            }
            match mode {
                MacroDialogMode::Save => {
                    ui.horizontal(|ui| {
                        ui.label("Macro name:");
                        ui.add(
                            theme::text_field(&mut state.macro_name_input)
                                .desired_width(240.)
                                .hint_text("e.g. Strip trailing spaces"),
                        );
                    });
                    ui.add_space(6.);
                    ui.horizontal(|ui| {
                        let name = state.macro_name_input.trim().to_owned();
                        if ui
                            .add_enabled(!name.is_empty(), egui::Button::new("Save"))
                            .clicked()
                        {
                            let entry = FindReplaceMacro {
                                name: name.clone(),
                                find: find_text.clone(),
                                replace: replace_text.clone(),
                                options: state.options.clone(),
                            };
                            if let Some(existing) = macros.iter_mut().find(|m| m.name.eq_ignore_ascii_case(&name)) {
                                *existing = entry;
                            } else {
                                macros.push(entry);
                            }
                            match save_macros_to(&macros_file_path(), macros) {
                                Ok(()) => {
                                    state.macro_error = None;
                                    *status_out = format!("Saved Find/Replace macro '{name}'.");
                                    close_now = true;
                                }
                                Err(e) => state.macro_error = Some(e),
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            close_now = true;
                        }
                    });
                }
                MacroDialogMode::Load | MacroDialogMode::Edit => {
                    if macros.is_empty() {
                        ui.label("No saved Find/Replace macros yet. Click Save... to store current settings.");
                    } else {
                        egui::ScrollArea::vertical().max_height(200.).show(ui, |ui| {
                            for (i, m) in macros.iter().enumerate() {
                                let selected = state.macro_selected == Some(i);
                                let summary = format!(
                                    "{}  [find: {:?}, regex: {}, whole: {}]",
                                    m.name, m.find, m.options.regex, m.options.whole_words
                                );
                                if ui.selectable_label(selected, summary).clicked() {
                                    state.macro_selected = Some(i);
                                    state.macro_name_input = m.name.clone();
                                }
                            }
                        });
                    }
                    if mode == MacroDialogMode::Edit {
                        ui.add_space(6.);
                        ui.horizontal(|ui| {
                            ui.label("Rename:");
                            ui.add(theme::text_field(&mut state.macro_name_input).desired_width(200.));
                        });
                    }
                    ui.add_space(6.);
                    ui.horizontal_wrapped(|ui| {
                        let valid_sel = state.macro_selected.filter(|&i| i < macros.len());
                        if ui
                            .add_enabled(valid_sel.is_some(), egui::Button::new("Load / Apply"))
                            .clicked()
                            && let Some(i) = valid_sel
                        {
                            let m = macros[i].clone();
                            *find_text = m.find;
                            *replace_text = m.replace;
                            state.options = m.options;
                            state.clear_prompt();
                            *status_out = format!("Loaded macro '{}'.", m.name);
                            close_now = true;
                        }
                        if mode == MacroDialogMode::Edit {
                            let new_name = state.macro_name_input.trim().to_owned();
                            if ui
                                .add_enabled(valid_sel.is_some() && !new_name.is_empty(), egui::Button::new("Rename"))
                                .clicked()
                                && let Some(i) = valid_sel
                            {
                                macros[i].name = new_name.clone();
                                match save_macros_to(&macros_file_path(), macros) {
                                    Ok(()) => {
                                        state.macro_error = None;
                                        *status_out = format!("Renamed macro to '{new_name}'.");
                                    }
                                    Err(e) => state.macro_error = Some(e),
                                }
                            }
                            if ui
                                .add_enabled(valid_sel.is_some(), theme::destructive_button(ui, "Delete"))
                                .clicked()
                                && let Some(i) = valid_sel
                            {
                                let removed = macros.remove(i);
                                state.macro_selected = None;
                                match save_macros_to(&macros_file_path(), macros) {
                                    Ok(()) => {
                                        state.macro_error = None;
                                        *status_out = format!("Deleted macro '{}'.", removed.name);
                                    }
                                    Err(e) => state.macro_error = Some(e),
                                }
                            }
                        }
                        if ui.button("Close").clicked() {
                            close_now = true;
                        }
                    });
                }
            }
        });
    if !open || close_now {
        state.macro_dialog = None;
        state.macro_error = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regex_whole_word_direction_origin_wrap_and_template_work_end_to_end() {
        let text = "emp employee EMP_ID emp\r\nSELECT emp FROM dual;";
        let full = 0..text.chars().count();

        // 1. Whole words only (case insensitive) skips "employee" and "EMP_ID"
        let opts_ww = FindOptions {
            whole_words: true,
            case_sensitive: false,
            wrap_around: false,
            ..Default::default()
        };
        let pat = compile_pattern("emp", &opts_ww).unwrap();
        let all = find_all_in_scope(text, &pat, full.clone(), true);
        assert_eq!(all.len(), 3);
        assert_eq!((all[0].line, all[0].col), (1, 1));
        assert_eq!((all[1].line, all[1].col), (1, 21));
        assert_eq!((all[2].line, all[2].col), (2, 8));

        // 2. Wrap around = false stops at end instead of wrapping
        assert_eq!(find_match_in_scope(text, &pat, full.clone(), all[2].range.end, &opts_ww, false), None);

        // 3. Wrap around = true wraps back to first match
        let opts_wrap = FindOptions { wrap_around: true, ..opts_ww.clone() };
        assert_eq!(
            find_match_in_scope(text, &pat, full.clone(), all[2].range.end, &opts_wrap, false),
            Some(all[0].range.clone())
        );

        // 4. Backward + Origin EntireScope starts from end of scope
        let opts_back = FindOptions {
            direction: FindDirection::Backward,
            origin: FindOrigin::EntireScope,
            wrap_around: false,
            ..opts_ww.clone()
        };
        assert_eq!(
            find_match_in_scope(text, &pat, full.clone(), 0, &opts_back, true),
            Some(all[2].range.clone())
        );
        // Backward from cursor=0 with wrap_around=false finds nothing
        let opts_back_cursor = FindOptions { origin: FindOrigin::FromCursor, ..opts_back };
        assert_eq!(find_match_in_scope(text, &pat, full.clone(), 0, &opts_back_cursor, true), None);

        // 5. Regex + Replace with template ($1 / \1 / \t) vs literal
        let opts_rx_tpl = FindOptions {
            regex: true,
            replace_template: true,
            ..Default::default()
        };
        let rx = compile_pattern(r"(\w+)_(\w+)", &opts_rx_tpl).unwrap();
        let (cnt, replaced) = replace_all_in_scope("EMP_ID, DEPT_NAME", &rx, 0..17, r"$2:\1", &opts_rx_tpl);
        assert_eq!(cnt, 2);
        assert_eq!(replaced, "ID:EMP, NAME:DEPT");

        // Same regex with replace_template=false stays strictly literal
        let opts_rx_lit = FindOptions { replace_template: false, ..opts_rx_tpl };
        let (cnt2, replaced2) = replace_all_in_scope("EMP_ID", &rx, 0..6, r"$2:\1", &opts_rx_lit);
        assert_eq!(cnt2, 1);
        assert_eq!(replaced2, r"$2:\1");
    }

    #[test]
    fn negative_invalid_regex_empty_needle_and_bad_macro_files_are_rejected() {
        let opts_rx = FindOptions { regex: true, ..Default::default() };
        assert!(compile_pattern("", &opts_rx).is_err());
        let err = compile_pattern("(unclosed", &opts_rx).unwrap_err();
        assert!(err.contains("Invalid regular expression"));

        // Macro persistence round-trip + negative corrupt/unknown-version rejection
        let dir = std::env::temp_dir().join(format!("voad_macro_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("macros.json");

        let sample = vec![FindReplaceMacro {
            name: "Trim SQL".into(),
            find: r"\s+$".into(),
            replace: "".into(),
            options: FindOptions { regex: true, ..Default::default() },
        }];
        save_macros_to(&path, &sample).unwrap();
        let loaded = load_macros_from(&path).unwrap();
        assert_eq!(loaded, sample);

        // Unknown format rejected
        std::fs::write(&path, r#"{"format":"other","version":1,"macros":[]}"#).unwrap();
        assert!(load_macros_from(&path).unwrap_err().contains("Unknown macro format"));

        // Unknown version rejected
        std::fs::write(&path, r#"{"format":"voad-find-replace-macros","version":99,"macros":[]}"#).unwrap();
        assert!(load_macros_from(&path).unwrap_err().contains("Unsupported macro version"));

        // Unknown field rejected
        std::fs::write(&path, r#"{"format":"voad-find-replace-macros","version":1,"extra":true,"macros":[]}"#).unwrap();
        assert!(load_macros_from(&path).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
