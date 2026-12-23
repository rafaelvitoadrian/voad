use super::*;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Profiles {
    name: String,
    keys: Vec<String>,
    loaded: bool,
    confirm: Option<(String, bool)>,
    message: String,
}

impl Profiles {
    fn update<T: serde::Serialize + serde::de::DeserializeOwned>(
        store: &UserStore,
        key: &str,
        name: &str,
        value: Option<T>,
        replace: bool,
    ) -> anyhow::Result<Vec<String>> {
        let name = name.trim();
        anyhow::ensure!(
            !name.is_empty() && name.chars().count() <= 60,
            "Use 1–60 characters for the preset name."
        );
        let mut entries: BTreeMap<String, T> = store.load_tool_setting(key);
        if let Some(v) = value {
            anyhow::ensure!(
                replace || !entries.contains_key(name),
                "Preset exists. Confirm replacement first."
            );
            entries.insert(name.into(), v);
        } else {
            anyhow::ensure!(entries.remove(name).is_some(), "Preset no longer exists.");
        }
        store.save_tool_setting(key, &entries)?;
        Ok(entries.into_keys().collect())
    }
    pub(super) fn show<T: serde::Serialize + serde::de::DeserializeOwned>(
        &mut self,
        ui: &mut egui::Ui,
        store: &UserStore,
        key: &str,
        current: impl Fn() -> T,
    ) -> Option<T> {
        let mut load = None;
        let entries = || store.load_tool_setting::<BTreeMap<String, T>>(key);
        ui.push_id(key, |ui| {
            ui.horizontal_wrapped(|ui| {
                if !self.loaded {
                    self.keys = entries().into_keys().collect();
                    self.loaded = true;
                }
                let old = self.name.clone();
                egui::ComboBox::from_id_salt("profiles")
                    .selected_text("Shared presets")
                    .show_ui(ui, |ui| {
                        for name in &self.keys {
                            ui.selectable_value(&mut self.name, name.clone(), name);
                        }
                    });
                ui.add(
                    theme::text_field(&mut self.name)
                        .desired_width(140.)
                        .hint_text("Preset name"),
                );
                if old != self.name {
                    self.confirm = None;
                    self.message.clear();
                }
                let name = self.name.trim();
                let exists = self.keys.iter().any(|s| s == name);
                if ui
                    .add_enabled(exists, egui::Button::new("Load preset"))
                    .clicked()
                {
                    load = entries().remove(name);
                    self.confirm = None;
                    self.message = if load.is_some() {
                        "Preset loaded."
                    } else {
                        "Preset no longer exists."
                    }
                    .into();
                }
                let mut update = None;
                if ui
                    .add_enabled(!name.is_empty(), egui::Button::new("Save preset"))
                    .clicked()
                {
                    if exists {
                        self.confirm = Some((name.into(), false))
                    } else {
                        update = Some((false, false));
                    }
                }
                if ui
                    .add_enabled(exists, egui::Button::new("Delete preset…"))
                    .clicked()
                {
                    self.confirm = Some((name.into(), true));
                }
                if ui.button("Reload list").clicked() {
                    self.loaded = false;
                    self.confirm = None;
                }
                if let Some((n, remove)) = &self.confirm {
                    if ui
                        .button(format!(
                            "{} “{}”",
                            if *remove { "Delete" } else { "Replace" },
                            n
                        ))
                        .clicked()
                    {
                        update = Some((*remove, true));
                    }
                    if ui.button("Cancel").clicked() {
                        self.confirm = None;
                    }
                }
                if let Some((remove, replace)) = update {
                    self.confirm = None;
                    self.message =
                        match Self::update(store, key, name, (!remove).then(current), replace) {
                            Ok(keys) => {
                                self.keys = keys;
                                if remove {
                                    "Preset deleted."
                                } else {
                                    "Preset saved locally for all connections."
                                }
                                .into()
                            }
                            Err(e) => e.to_string(),
                        };
                }
                if !self.message.is_empty() {
                    ui.weak(&self.message);
                }
            });
        });
        load
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn profiles_are_shared_by_tool_and_require_explicit_overwrite() -> anyhow::Result<()> {
        let (app, _) = crate::native_ui::tests::make_app();
        let store = &app.store;
        let put = |n: &str, v, replace| Profiles::update(store, "checks", n, v, replace);
        assert!(put(" ", Some(91), false).is_err());
        put("Prod", Some(85), false)?;
        assert!(put("Prod", Some(10), false).is_err());
        assert!(
            store
                .load_tool_setting::<BTreeMap<String, i32>>("analysis")
                .is_empty()
        );
        put("Prod", Some(95), true)?;
        assert_eq!(
            store.load_tool_setting::<BTreeMap<String, i32>>("checks")["Prod"],
            95
        );
        assert!(put("Prod", None, false)?.is_empty());
        assert!(put("Prod", None, false).is_err());
        Ok(())
    }
}
