use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::models::SchemaObjectSummary;
use crate::toad_icons;

const PREFS_FORMAT: &str = "voad-schema-browser-prefs";
const PREFS_VERSION: u32 = 1;
const MAX_NAV_HISTORY: usize = 64;
const MAX_QUICK_FILTER_HISTORY: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LhsStyle {
    #[default]
    Dropdown,
    TabbedSingle,
    TabbedMulti,
    TreeView,
}

impl LhsStyle {
    pub const ALL: [Self; 4] = [
        Self::Dropdown,
        Self::TabbedSingle,
        Self::TabbedMulti,
        Self::TreeView,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Dropdown => "Dropdown",
            Self::TabbedSingle => "Tabbed (single row of tabs)",
            Self::TabbedMulti => "Tabbed (multi line tabs)",
            Self::TreeView => "Treeview",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedSchemaFilter {
    pub name: String,
    pub pattern: String,
    pub case_sensitive: bool,
    pub invert: bool,
    pub invalid_only: bool,
    pub object_type: Option<String>,
}

impl SavedSchemaFilter {
    pub fn matches(&self, obj: &SchemaObjectSummary) -> bool {
        if let Some(ot) = &self.object_type
            && !ot.is_empty()
            && !obj.object_type.eq_ignore_ascii_case(ot)
        {
            return false;
        }
        if self.invalid_only && !obj.status.eq_ignore_ascii_case("INVALID") {
            return false;
        }
        let pat = self.pattern.trim();
        let text_match = if pat.is_empty() {
            true
        } else if self.case_sensitive {
            obj.name.contains(pat) || obj.owner.contains(pat)
        } else {
            let needle = pat.to_lowercase();
            obj.name.to_lowercase().contains(&needle) || obj.owner.to_lowercase().contains(&needle)
        };
        if self.invert { !text_match } else { text_match }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SchemaBrowserPrefs {
    pub lhs_style: LhsStyle,
    pub show_lhs_tab_icons: bool,
    pub show_lhs_item_images: bool,
    pub show_lhs_item_hints: bool,
    pub show_lhs_toolbars: bool,
    pub show_rhs: bool,
    pub only_schemas_with_objects: bool,
    pub hidden_object_types: Vec<String>,
    pub hidden_rhs_tabs: Vec<String>,
    pub saved_filters: Vec<SavedSchemaFilter>,
    pub quick_filter_history: Vec<String>,
}

impl Default for SchemaBrowserPrefs {
    fn default() -> Self {
        Self {
            lhs_style: LhsStyle::Dropdown,
            show_lhs_tab_icons: true,
            show_lhs_item_images: true,
            show_lhs_item_hints: true,
            show_lhs_toolbars: true,
            show_rhs: true,
            only_schemas_with_objects: false,
            hidden_object_types: Vec::new(),
            hidden_rhs_tabs: Vec::new(),
            saved_filters: Vec::new(),
            quick_filter_history: Vec::new(),
        }
    }
}

impl SchemaBrowserPrefs {
    pub fn is_object_type_visible(&self, object_type: &str) -> bool {
        !self
            .hidden_object_types
            .iter()
            .any(|hidden| hidden.eq_ignore_ascii_case(object_type))
    }

    pub fn set_object_type_visible(&mut self, object_type: &str, visible: bool) {
        self.hidden_object_types
            .retain(|hidden| !hidden.eq_ignore_ascii_case(object_type));
        if !visible {
            self.hidden_object_types.push(object_type.to_owned());
        }
    }

    pub fn is_rhs_tab_visible(&self, tab_id: &str) -> bool {
        !self
            .hidden_rhs_tabs
            .iter()
            .any(|hidden| hidden.eq_ignore_ascii_case(tab_id))
    }

    pub fn set_rhs_tab_visible(&mut self, tab_id: &str, visible: bool) {
        self.hidden_rhs_tabs
            .retain(|hidden| !hidden.eq_ignore_ascii_case(tab_id));
        if !visible {
            self.hidden_rhs_tabs.push(tab_id.to_owned());
        }
    }

    pub fn record_quick_filter(&mut self, value: &str) {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return;
        }
        self.quick_filter_history.retain(|item| item != trimmed);
        self.quick_filter_history.insert(0, trimmed.to_owned());
        self.quick_filter_history.truncate(MAX_QUICK_FILTER_HISTORY);
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PrefsFileEnvelope {
    format: String,
    version: u32,
    prefs: SchemaBrowserPrefs,
}

pub fn prefs_file_path() -> PathBuf {
    crate::paths::voad_data_dir().join("schema_browser_prefs.json")
}

pub fn load_prefs_from(path: &std::path::Path) -> Result<SchemaBrowserPrefs, String> {
    if !path.exists() {
        return Ok(SchemaBrowserPrefs::default());
    }
    let raw = std::fs::read_to_string(path)
        .map_err(|e| format!("Failed reading schema browser preferences: {e}"))?;
    let env: PrefsFileEnvelope = serde_json::from_str(&raw)
        .map_err(|e| format!("Invalid schema browser preferences file: {e}"))?;
    if env.format != PREFS_FORMAT {
        return Err(format!("Unknown schema browser prefs format: {}", env.format));
    }
    if env.version != PREFS_VERSION {
        return Err(format!("Unsupported schema browser prefs version: {}", env.version));
    }
    for f in &env.prefs.saved_filters {
        if f.name.trim().is_empty() {
            return Err("Saved filter name cannot be empty.".into());
        }
    }
    Ok(env.prefs)
}

pub fn save_prefs_to(path: &std::path::Path, prefs: &SchemaBrowserPrefs) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Could not create schema browser prefs dir: {e}"))?;
    }
    let env = PrefsFileEnvelope {
        format: PREFS_FORMAT.into(),
        version: PREFS_VERSION,
        prefs: prefs.clone(),
    };
    let json = serde_json::to_string_pretty(&env).map_err(|e| format!("Serialize error: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json).map_err(|e| format!("Write temp prefs failed: {e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("Save schema browser prefs failed: {e}"))?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaLocation {
    pub schema: String,
    pub object_type: String,
    pub object_name: Option<String>,
}

#[derive(Debug, Default, Clone)]
pub struct SchemaNavHistory {
    back: Vec<SchemaLocation>,
    forward: Vec<SchemaLocation>,
    current: Option<SchemaLocation>,
}

impl SchemaNavHistory {
    pub fn visit(&mut self, loc: SchemaLocation) {
        if self.current.as_ref() == Some(&loc) {
            return;
        }
        if let Some(prev) = self.current.replace(loc) {
            self.back.push(prev);
            if self.back.len() > MAX_NAV_HISTORY {
                self.back.remove(0);
            }
        }
        self.forward.clear();
    }

    pub fn current_is_none(&self) -> bool {
        self.current.is_none()
    }

    pub fn can_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn can_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    pub fn go_back(&mut self) -> Option<SchemaLocation> {
        let target = self.back.pop()?;
        if let Some(cur) = self.current.replace(target.clone()) {
            self.forward.push(cur);
        }
        Some(target)
    }

    pub fn go_forward(&mut self) -> Option<SchemaLocation> {
        let target = self.forward.pop()?;
        if let Some(cur) = self.current.replace(target.clone()) {
            self.back.push(cur);
        }
        Some(target)
    }

    pub fn can_browse_up(current_object: Option<&str>, current_type: &str) -> bool {
        current_object.is_some() || !current_type.eq_ignore_ascii_case("TABLE")
    }

    pub fn browse_up(&mut self, schema: &str, object_type: &str, object_name: Option<&str>) -> Option<SchemaLocation> {
        if object_name.is_some() {
            let up = SchemaLocation {
                schema: schema.to_owned(),
                object_type: object_type.to_owned(),
                object_name: None,
            };
            self.visit(up.clone());
            Some(up)
        } else if !object_type.eq_ignore_ascii_case("TABLE") {
            let up = SchemaLocation {
                schema: schema.to_owned(),
                object_type: "TABLE".into(),
                object_name: None,
            };
            self.visit(up.clone());
            Some(up)
        } else {
            None
        }
    }
}

// Exact TFRMOBJECTS.dfm toolbar icons from TFRMBITMAPS
pub fn icon_change_session() -> toad_icons::Icon {
    toad_icons::database::indexed(17).unwrap_or(toad_icons::SB_CONNECTION)
}
pub fn icon_back() -> toad_icons::Icon {
    toad_icons::database::indexed(130).unwrap_or(toad_icons::REFRESH)
}
pub fn icon_forward() -> toad_icons::Icon {
    toad_icons::database::indexed(131).unwrap_or(toad_icons::REFRESH)
}
pub fn icon_browse_up() -> toad_icons::Icon {
    toad_icons::database::indexed(253).unwrap_or(toad_icons::SCHEMA_BROWSER)
}
pub fn icon_refresh_all() -> toad_icons::Icon {
    toad_icons::database::indexed(241).unwrap_or(toad_icons::REFRESH)
}
pub fn icon_refresh_current() -> toad_icons::Icon {
    toad_icons::database::indexed(245).unwrap_or(toad_icons::REFRESH)
}
pub fn icon_clear_filters() -> toad_icons::Icon {
    toad_icons::database::indexed(68).unwrap_or(toad_icons::SB_FILTER)
}
pub fn icon_refresh_rhs() -> toad_icons::Icon {
    toad_icons::database::indexed(67).unwrap_or(toad_icons::REFRESH)
}
pub fn icon_legend() -> toad_icons::Icon {
    toad_icons::database::indexed(242).unwrap_or(toad_icons::SCHEMA_BROWSER)
}
pub fn icon_options() -> toad_icons::Icon {
    toad_icons::database::indexed(135).unwrap_or(toad_icons::OPTIONS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_obj(owner: &str, kind: &str, name: &str, status: &str) -> SchemaObjectSummary {
        SchemaObjectSummary {
            owner: owner.into(),
            object_type: kind.into(),
            name: name.into(),
            status: status.into(),
            created: String::new(),
            last_ddl: String::new(),
            extra: String::new(),
        }
    }

    #[test]
    fn nav_history_supports_back_forward_browse_up_and_clears_forward_on_new_visit() {
        let mut nav = SchemaNavHistory::default();
        assert!(!nav.can_back());
        assert!(!nav.can_forward());

        let loc1 = SchemaLocation { schema: "HR".into(), object_type: "TABLE".into(), object_name: Some("EMPLOYEES".into()) };
        let loc2 = SchemaLocation { schema: "HR".into(), object_type: "VIEW".into(), object_name: Some("EMP_DETAILS_VIEW".into()) };
        let loc3 = SchemaLocation { schema: "SCOTT".into(), object_type: "TABLE".into(), object_name: Some("DEPT".into()) };

        nav.visit(loc1.clone());
        nav.visit(loc1.clone()); // duplicate ignored
        assert!(!nav.can_back());

        nav.visit(loc2.clone());
        assert!(nav.can_back());
        assert!(!nav.can_forward());

        assert_eq!(nav.go_back(), Some(loc1.clone()));
        assert!(!nav.can_back());
        assert!(nav.can_forward());

        assert_eq!(nav.go_forward(), Some(loc2.clone()));
        assert!(!nav.can_forward());

        // Browse up from selected object steps to object type list
        let up = nav.browse_up("HR", "VIEW", Some("EMP_DETAILS_VIEW")).unwrap();
        assert_eq!(up.object_type, "VIEW");
        assert_eq!(up.object_name, None);

        // Browse up from non-TABLE type steps to TABLE root
        let up2 = nav.browse_up("HR", "VIEW", None).unwrap();
        assert_eq!(up2.object_type, "TABLE");
        assert_eq!(up2.object_name, None);

        // Browse up at TABLE root returns None
        assert_eq!(nav.browse_up("HR", "TABLE", None), None);

        // New visit after going back clears forward stack
        assert!(nav.go_back().is_some());
        assert!(nav.can_forward());
        nav.visit(loc3);
        assert!(!nav.can_forward());
    }

    #[test]
    fn saved_filters_and_prefs_persistence_handle_positive_and_negative_cases() {
        let emp = sample_obj("HR", "TABLE", "EMPLOYEES", "VALID");
        let bad_pkg = sample_obj("HR", "PACKAGE", "BROKEN_PKG", "INVALID");

        let inv_filter = SavedSchemaFilter {
            name: "Invalid Only".into(),
            invalid_only: true,
            ..Default::default()
        };
        assert!(!inv_filter.matches(&emp));
        assert!(inv_filter.matches(&bad_pkg));

        let inverted = SavedSchemaFilter {
            name: "Exclude EMP".into(),
            pattern: "emp".into(),
            invert: true,
            ..Default::default()
        };
        assert!(!inverted.matches(&emp));
        assert!(inverted.matches(&bad_pkg));

        let case_sensitive = SavedSchemaFilter {
            name: "Exact lower".into(),
            pattern: "emp".into(),
            case_sensitive: true,
            ..Default::default()
        };
        assert!(!case_sensitive.matches(&emp));

        let dir = std::env::temp_dir().join(format!("voad_sb_prefs_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sb_prefs.json");

        let mut prefs = SchemaBrowserPrefs {
            lhs_style: LhsStyle::TreeView,
            show_rhs: false,
            only_schemas_with_objects: true,
            saved_filters: vec![inv_filter.clone()],
            ..Default::default()
        };
        prefs.set_object_type_visible("EDITION", false);
        prefs.set_rhs_tab_visible("grants", false);
        prefs.record_quick_filter("EMP");
        assert!(!prefs.is_object_type_visible("EDITION"));
        assert!(!prefs.is_rhs_tab_visible("grants"));

        save_prefs_to(&path, &prefs).unwrap();
        let loaded = load_prefs_from(&path).unwrap();
        assert_eq!(loaded, prefs);

        // Negative: corrupt format / wrong version / empty filter name rejected
        std::fs::write(&path, r#"{"format":"bad","version":1,"prefs":{}}"#).unwrap();
        assert!(load_prefs_from(&path).is_err());

        std::fs::write(&path, r#"{"format":"voad-schema-browser-prefs","version":99,"prefs":{}}"#).unwrap();
        assert!(load_prefs_from(&path).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
