use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum KeywordCase {
    #[default]
    Upper,
    Lower,
    Preserve,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FormatterOptions {
    pub keyword_case: KeywordCase,
    pub indent_spaces: usize,
    pub use_tabs: bool,
    #[serde(default)]
    pub vertical_projection: bool,
    #[serde(default)]
    pub leading_commas: bool,
    pub projection_width: usize,
    pub then_on_new_line: bool,
    pub preserve_blank_lines: bool,
}

impl Default for FormatterOptions {
    fn default() -> Self {
        Self { keyword_case: KeywordCase::Upper, indent_spaces: 4, use_tabs: false,
            vertical_projection: false, leading_commas: false, projection_width: 88, then_on_new_line: false, preserve_blank_lines: true }
    }
}

impl FormatterOptions {
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=16).contains(&self.indent_spaces) { return Err("Indent must be between 1 and 16 spaces.".into()); }
        if !(40..=240).contains(&self.projection_width) { return Err("Projection width must be between 40 and 240 columns.".into()); }
        Ok(())
    }

    pub(super) fn indentation(&self, level: usize) -> String {
        if self.use_tabs { "\t".repeat(level) } else { " ".repeat(self.indent_spaces * level) }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FormatterProfiles {
    pub format: String,
    pub version: u32,
    pub active: String,
    pub profiles: BTreeMap<String, FormatterOptions>,
}

impl Default for FormatterProfiles {
    fn default() -> Self {
        Self { format: "voad-formatter-profiles".into(), version: 1, active: "Default".into(),
            profiles: BTreeMap::from([("Default".into(), FormatterOptions::default())]) }
    }
}

impl FormatterProfiles {
    pub fn validate(&self) -> Result<(), String> {
        if self.format != "voad-formatter-profiles" || self.version != 1 {
            return Err("Unsupported formatter profile format/version. Native QPS files are not supported.".into());
        }
        if self.profiles.is_empty() || self.profiles.len() > 100 || !self.profiles.contains_key(&self.active) {
            return Err("Select an existing profile; between 1 and 100 profiles are required.".into());
        }
        for (name, options) in &self.profiles {
            if name.trim() != name || name.is_empty() || name.len() > 120 || name.chars().any(char::is_control) {
                return Err("Profile names must contain 1–120 characters without surrounding whitespace or control characters.".into());
            }
            options.validate()?;
        }
        Ok(())
    }

    pub fn options(&self) -> &FormatterOptions { &self.profiles[&self.active] }

    pub fn decode(text: &str) -> Result<Self, String> {
        if text.len() > 1_048_576 { return Err("Profile file exceeds 1 MiB.".into()); }
        let profiles: Self = serde_json::from_str(text).map_err(|error| format!("Invalid VOAD profile file: {error}"))?;
        profiles.validate()?;
        Ok(profiles)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profiles_round_trip_and_reject_unknown_formats_options_and_invalid_active_profile() {
        let mut profiles = FormatterProfiles::default();
        profiles.profiles.insert("Company".into(), FormatterOptions { indent_spaces: 2, use_tabs: true, ..Default::default() });
        profiles.active = "Company".into();
        let encoded = serde_json::to_string(&profiles).unwrap();
        assert_eq!(FormatterProfiles::decode(&encoded).unwrap().options(), profiles.options());
        assert!(FormatterProfiles::decode(&encoded.replace("voad-formatter-profiles", "QPS 5.439")).is_err());
        assert!(FormatterProfiles::decode(&encoded.replace("\"version\":1", "\"version\":99")).is_err());
        assert!(FormatterProfiles::decode(&encoded.replace("\"indent_spaces\":2", "\"indent_spaces\":0")).is_err());
        assert!(FormatterProfiles::decode(&encoded.replace("\"projection_width\":88", "\"unsupported_rule\":88")).is_err());
        profiles.active = "Missing".into();
        assert!(profiles.validate().is_err());
        assert!(FormatterProfiles::decode("QPS native settings").is_err());
    }
}
