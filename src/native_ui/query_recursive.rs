//! Optional Oracle recursive subquery factoring clauses after the CTE body.
use super::*;
#[derive(Default, Clone, Debug, PartialEq)]
pub(in super::super) struct Recursive {
    pub search: bool,
    breadth: bool,
    pub by: String,
    pub order: String,
    pub cycle: bool,
    pub keys: String,
    pub marker: String,
    pub yes: String,
    pub no: String,
}
fn key_list(names: &[String], list: &str, sort: bool) -> Result<()> {
    let t = tokens(list);
    let mut i = 0;
    let mut seen = BTreeSet::new();
    let at = |i: usize| t.get(i).map_or("", |m| m.as_str());
    loop {
        let key = fresh_name(at(i))?;
        ensure!(
            names.contains(&key) && seen.insert(key),
            "Choose unique columns from the CTE column list."
        );
        i += 1;
        if sort {
            if matches!(at(i).to_ascii_uppercase().as_str(), "ASC" | "DESC") {
                i += 1;
            }
            if at(i).eq_ignore_ascii_case("nulls") {
                ensure!(
                    matches!(at(i + 1).to_ascii_uppercase().as_str(), "FIRST" | "LAST"),
                    "Use NULLS FIRST or NULLS LAST."
                );
                i += 2;
            }
        }
        if i == t.len() {
            break;
        }
        ensure!(at(i) == ",", "Separate columns with commas.");
        i += 1;
    }
    Ok(())
}
impl Recursive {
    pub(super) fn read(s: &str, t: &[regex::Match<'_>], p: &mut usize) -> Result<Self> {
        let at = |i: usize| t.get(i).map_or("", |m| m.as_str());
        let list = |start: usize| -> Result<(String, usize)> {
            let end = (start..t.len())
                .find(|&j| at(j).eq_ignore_ascii_case("SET"))
                .context("Missing SET in SEARCH or CYCLE.")?;
            ensure!(end > start, "Choose at least one column.");
            Ok((s[t[start].start()..t[end - 1].end()].to_owned(), end))
        };
        let mut opt = Self::default();
        if at(*p).eq_ignore_ascii_case("SEARCH") {
            ensure!(
                matches!(
                    at(*p + 1).to_ascii_uppercase().as_str(),
                    "BREADTH" | "DEPTH"
                ) && at(*p + 2).eq_ignore_ascii_case("FIRST")
                    && at(*p + 3).eq_ignore_ascii_case("BY"),
                "Expected DEPTH FIRST BY or BREADTH FIRST BY."
            );
            opt.search = true;
            opt.breadth = at(*p + 1).eq_ignore_ascii_case("BREADTH");
            let (by, set) = list(*p + 4)?;
            opt.by = by;
            opt.order = at(set + 1).to_owned();
            fresh_name(&opt.order)?;
            *p = set + 2;
        }
        if at(*p).eq_ignore_ascii_case("CYCLE") {
            opt.cycle = true;
            let (keys, set) = list(*p + 1)?;
            opt.keys = keys;
            opt.marker = at(set + 1).to_owned();
            fresh_name(&opt.marker)?;
            ensure!(
                at(set + 2).eq_ignore_ascii_case("TO")
                    && at(set + 4).eq_ignore_ascii_case("DEFAULT"),
                "Use CYCLE … SET … TO 'Y' DEFAULT 'N'."
            );
            let literal = |word: &str| -> Result<String> {
                Ok(word
                    .strip_prefix('\'')
                    .and_then(|w| w.strip_suffix('\''))
                    .context("Quote the cycle flag.")?
                    .replace("''", "'"))
            };
            opt.yes = literal(at(set + 3))?;
            opt.no = literal(at(set + 5))?;
            *p = set + 6;
        }
        Ok(opt)
    }
    pub(super) fn sql(&self, names: &[String]) -> Result<String> {
        let mut out = String::new();
        let mut used = names.iter().cloned().collect::<BTreeSet<_>>();
        if self.search {
            key_list(names, &self.by, true)?;
            ensure!(
                used.insert(fresh_name(self.order.trim())?),
                "Choose a new ordering column."
            );
            let mode = if self.breadth { "BREADTH" } else { "DEPTH" };
            write!(
                out,
                "\nSEARCH {mode} FIRST BY {} SET {}",
                self.by.trim(),
                self.order.trim()
            )?;
        }
        if self.cycle {
            key_list(names, &self.keys, false)?;
            ensure!(
                used.insert(fresh_name(self.marker.trim())?),
                "Choose a new cycle column."
            );
            ensure!(
                self.yes != self.no
                    && [&self.yes, &self.no]
                        .iter()
                        .all(|s| s.chars().count() == 1 && !s.chars().any(char::is_control)),
                "Enter two distinct single-character flags."
            );
            let quote = |s: &str| s.replace('\'', "''");
            write!(
                out,
                "\nCYCLE {} SET {} TO '{}' DEFAULT '{}'",
                self.keys.trim(),
                self.marker.trim(),
                quote(&self.yes),
                quote(&self.no)
            )?;
        }
        Ok(out)
    }
    pub fn render(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.search, "Search order");
            if self.search {
                ui.selectable_value(&mut self.breadth, false, "Depth first");
                ui.selectable_value(&mut self.breadth, true, "Breadth first");
                ui.add(theme::text_field(&mut self.by).hint_text("Sort columns"));
                ui.add(theme::text_field(&mut self.order).hint_text("Order column name"));
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.checkbox(&mut self.cycle, "Detect cycles").changed()
                && self.cycle
                && self.yes.is_empty()
                && self.no.is_empty()
            {
                self.yes = "Y".into();
                self.no = "N".into();
            }
            if self.cycle {
                ui.add(theme::text_field(&mut self.keys).hint_text("Key columns"));
                ui.add(theme::text_field(&mut self.marker).hint_text("Flag column name"));
                ui.label("Cycle");
                ui.add(
                    theme::text_field(&mut self.yes).desired_width(ui.spacing().interact_size.x),
                );
                ui.label("Default");
                ui.add(theme::text_field(&mut self.no).desired_width(ui.spacing().interact_size.x));
            }
        });
    }
}
