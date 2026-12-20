//! Typed privilege changes for Schema Browser. All writes go through the
//! existing confirmation, read-only check and connection-owned refresh.
use super::{ObjectDetailResponse, theme};
use crate::db::{sql_identifier as ident, sql_literal};
use eframe::egui;
use serde_json::{Value, json};

const OBJECTS: &[&str] = &[
    "TABLE",
    "VIEW",
    "MATERIALIZED VIEW",
    "SEQUENCE",
    "PROCEDURE",
    "FUNCTION",
    "PACKAGE",
    "TYPE",
    "DIRECTORY",
    "EDITION",
    "JAVA CLASS",
    "JAVA SOURCE",
    "JAVA RESOURCE",
    "JOB CLASS",
    "LIBRARY",
    "PROGRAM",
    "QUEUE",
    "SCHEDULE",
    "SCHEDULER JOB",
    "ANALYTIC VIEW",
    "ATTRIBUTE DIMENSION",
    "HIERARCHY",
];
// Names from SYS.SYSTEM_PRIVILEGE_MAP (XE 21c). Keep password-file
// administration and BECOME USER out of standard object workflows.
// Only these static tokens can enter SQL. The server checks eligibility.
const SYSTEM: &str = include_str!("system_privileges.txt");
const UNITS: &[&str] = &["PROCEDURE", "FUNCTION", "PACKAGE"];

pub(super) fn system_choices(kind: &str) -> impl Iterator<Item = &'static str> + '_ {
    SYSTEM
        .lines()
        .filter(move |name| !(kind == "ROLE" && *name == "UNLIMITED TABLESPACE"))
}

fn choices(kind: &str) -> &'static [&'static str] {
    match kind {
        "TABLE" => &[
            "SELECT",
            "READ",
            "INSERT",
            "UPDATE",
            "DELETE",
            "ALTER",
            "INDEX",
            "REFERENCES",
            "FLASHBACK",
            "DEBUG",
        ],
        "VIEW" => &[
            "SELECT",
            "READ",
            "INSERT",
            "UPDATE",
            "DELETE",
            "REFERENCES",
            "DEBUG",
            "FLASHBACK",
        ],
        "MATERIALIZED VIEW" => &["SELECT", "READ", "ALTER", "FLASHBACK"],
        "SEQUENCE" => &["SELECT", "ALTER"],
        "PROCEDURE" | "FUNCTION" | "PACKAGE" | "PACKAGE BODY" | "JAVA CLASS" | "JAVA SOURCE"
        | "JAVA RESOURCE" => &["EXECUTE", "DEBUG"],
        "TYPE" | "TYPE BODY" => &["EXECUTE", "DEBUG", "UNDER"],
        "DIRECTORY" => &["READ", "WRITE", "EXECUTE"],
        "EDITION" => &["USE"],
        "LIBRARY" | "JOB CLASS" => &["EXECUTE"],
        "PROGRAM" => &["EXECUTE", "ALTER"],
        "SCHEDULE" | "SCHEDULER JOB" => &["ALTER"],
        "QUEUE" => &["ENQUEUE", "DEQUEUE"],
        "ANALYTIC VIEW" | "ATTRIBUTE DIMENSION" | "HIERARCHY" => &["SELECT"],
        _ => &[],
    }
}

pub(super) fn page(kind: &str) -> Option<&'static str> {
    match kind {
        "USER" => Some("role_grants"),
        "ROLE" => Some("granted_to"),
        _ if !choices(kind).is_empty() => Some("grants"),
        _ => None,
    }
}

fn valid(s: &str) -> bool {
    !s.is_empty()
        && s.trim() == s
        && s.len() <= 128
        && !s.chars().any(|c| c.is_control() || matches!(c, '"' | ';'))
        && !s.eq_ignore_ascii_case("PUBLIC")
}

#[derive(Default, Debug, Clone)]
pub(super) struct Draft {
    page: String,
    principal: String,
    privilege: String,
    extra: Vec<String>,
    targets: Vec<String>,
    option: String,
    kind: String,
    owner: String,
    object: String,
    search: String,
    others: Vec<String>,
    by_column: bool,
    columns: Vec<String>,
    pub tree: bool,
}

pub(super) fn object_sql(
    kind: &str,
    owner: &str,
    name: &str,
    privilege: &str,
    grantees: &[String],
    option: &str,
    revoke: bool,
) -> Option<String> {
    if !choices(kind).contains(&privilege)
        || grantees.is_empty()
        || grantees.iter().any(|g| !valid(g))
        || !valid(name)
        || (!matches!(kind, "DIRECTORY" | "EDITION") && !valid(owner))
        || !matches!(option, "" | "GRANT")
    {
        return None;
    }
    let obj = super::schema_browser::browser_object_name(owner, kind, name);
    if kind == "QUEUE" {
        let [grantee] = grantees else { return None };
        let queue = sql_literal(&json!(obj));
        let recipient = sql_literal(&json!(grantee));
        return Some(if revoke {
            format!(
                "BEGIN DBMS_AQADM.REVOKE_QUEUE_PRIVILEGE('{privilege}', {queue}, {recipient}); END;"
            )
        } else {
            let grantable = if option == "GRANT" { "TRUE" } else { "FALSE" };
            format!(
                "BEGIN DBMS_AQADM.GRANT_QUEUE_PRIVILEGE('{privilege}', {queue}, {recipient}, {grantable}); END;"
            )
        });
    }
    let target = match kind {
        "JOB CLASS" => format!("{}.{}", ident("SYS"), ident(name)),
        "DIRECTORY" | "EDITION" | "ATTRIBUTE DIMENSION" | "JAVA SOURCE" | "JAVA RESOURCE" => {
            format!("{kind} {obj}")
        }
        _ => obj,
    };
    Some(statement(
        &format!("{privilege} ON {target}"),
        &grantees
            .iter()
            .map(|v| ident(v))
            .collect::<Vec<_>>()
            .join(", "),
        option,
        revoke,
    ))
}

fn statement(what: &str, who: &str, option: &str, revoke: bool) -> String {
    if revoke {
        return format!("REVOKE {what} FROM {who}");
    }
    let suffix = if option.is_empty() {
        String::new()
    } else {
        format!(" WITH {option} OPTION")
    };
    format!("GRANT {what} TO {who}{suffix}")
}

impl Draft {
    fn options(&self, kind: &str) -> &'static [&'static str] {
        match self.page.as_str() {
            "granted_to" => &["ADMIN", "DELEGATE"],
            "role_grants" if kind == "USER" => &["ADMIN", "DELEGATE"],
            "role_grants" | "system_privileges" => &["ADMIN"],
            "object_grants" if kind == "ROLE" => &[],
            "grants" | "object_grants" => &["GRANT"],
            _ => &[],
        }
    }

    fn toggle_recipient(&mut self, name: &str, selected: bool) {
        if selected {
            if self.principal.is_empty() {
                self.principal = name.into();
            } else if let Some(empty) = self.others.iter_mut().find(|s| s.is_empty()) {
                *empty = name.into();
            } else {
                self.others.push(name.into());
            }
        } else {
            self.others.retain(|s| s != name);
            if self.principal == name {
                self.principal = if self.others.is_empty() {
                    String::new()
                } else {
                    self.others.remove(0)
                };
            }
        }
    }

    fn recipients(&self) -> Option<Vec<String>> {
        let mut names = vec![self.principal.clone()];
        names.extend(self.others.iter().cloned());
        if names
            .iter()
            .enumerate()
            .any(|(i, n)| !valid(n) || names[..i].contains(n))
        {
            return None;
        }
        Some(names)
    }

    fn supports_columns(&self, kind: &str) -> bool {
        matches!(kind, "TABLE" | "VIEW")
            && matches!(self.privilege.as_str(), "INSERT" | "UPDATE" | "REFERENCES")
    }

    fn grant_sql(&self, d: &ObjectDetailResponse, option: &str, revoke: bool) -> Option<String> {
        let names = self.recipients()?;
        let sql = object_sql(
            &d.object_type,
            &d.owner,
            &d.name,
            &self.privilege,
            &names,
            option,
            revoke,
        )?;
        if !self.by_column {
            return Some(sql);
        }
        // Oracle REVOKE has no column list. Never silently widen a request.
        if revoke || !self.supports_columns(&d.object_type) || self.columns.is_empty() {
            return None;
        }
        let available = column_names(d);
        if self
            .columns
            .iter()
            .any(|c| !available.contains(&c.as_str()))
        {
            return None;
        }
        let list = self
            .columns
            .iter()
            .map(|c| ident(c))
            .collect::<Vec<_>>()
            .join(", ");
        let rest = sql.strip_prefix(&format!("GRANT {} ON ", self.privilege))?;
        Some(format!("GRANT {} ({list}) ON {rest}", self.privilege))
    }

    // Build each right through the same typed validator before combining it.
    // No tokenization of quoted object names or parsing SQL supplied by a user.
    fn sql(&self, d: &ObjectDetailResponse, revoke: bool) -> Option<String> {
        let first = self.single_sql(d, revoke)?;
        if self.extra.is_empty() {
            return Some(first);
        }
        if !matches!(
            self.page.as_str(),
            "grants" | "object_grants" | "system_privileges"
        ) || d.object_type == "QUEUE"
            || self.kind == "QUEUE"
        {
            return None;
        }
        let verb = if revoke { "REVOKE " } else { "GRANT " };
        let suffix = first.strip_prefix(verb)?.strip_prefix(&self.privilege)?;
        let mut rights = vec![self.privilege.clone()];
        let mut one = self.clone();
        one.extra.clear();
        for privilege in &self.extra {
            if rights.contains(privilege) {
                return None;
            }
            one.privilege.clone_from(privilege);
            if one.single_sql(d, revoke)? != format!("{verb}{privilege}{suffix}") {
                return None;
            }
            rights.push(privilege.clone());
        }
        let columns = if self.by_column {
            format!(
                " ({})",
                self.columns
                    .iter()
                    .map(|n| ident(n))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        } else {
            String::new()
        };
        let rest = suffix.strip_prefix(&columns)?;
        Some(format!(
            "{verb}{}{rest}",
            rights
                .iter()
                .map(|r| format!("{r}{columns}"))
                .collect::<Vec<_>>()
                .join(", ")
        ))
    }

    fn plan(
        &self,
        d: &ObjectDetailResponse,
        objects: &[crate::models::SchemaObjectSummary],
        revoke: bool,
    ) -> Option<Vec<String>> {
        let mut list = vec![self.sql(d, revoke)?];
        if !self.targets.is_empty() {
            if self.page != "grants" || self.by_column {
                return None;
            }
            for name in &self.targets {
                if !objects.iter().any(|o| {
                    o.owner == d.owner && o.object_type == d.object_type && o.name == *name
                }) {
                    return None;
                }
                let other = ObjectDetailResponse {
                    owner: d.owner.clone(),
                    name: name.clone(),
                    object_type: d.object_type.clone(),
                    tabs: vec![],
                    active_tab: String::new(),
                };
                let sql = self.sql(&other, revoke)?;
                if !list.contains(&sql) {
                    list.push(sql);
                }
            }
        }
        Some(list)
    }

    fn single_sql(&self, d: &ObjectDetailResponse, revoke: bool) -> Option<String> {
        let kind = d.object_type.as_str();
        let option = if revoke { "" } else { self.option.as_str() };
        if !option.is_empty() && !self.options(kind).contains(&option) {
            return None;
        }
        if self.page == "object_grants"
            && kind == "ROLE"
            && matches!(self.privilege.as_str(), "INDEX" | "REFERENCES")
        {
            return None;
        }
        let role = self.principal.as_str();
        match self.page.as_str() {
            "grants" => self.grant_sql(d, option, revoke),
            "granted_to" if kind == "ROLE" => {
                let recipients = self.recipients()?;
                for who in &recipients {
                    super::schema_browser::role_change(&d.name, who, revoke)?;
                }
                Some(statement(
                    &ident(&d.name),
                    &recipients
                        .iter()
                        .map(|s| ident(s))
                        .collect::<Vec<_>>()
                        .join(", "),
                    option,
                    revoke,
                ))
            }
            "object_grants" if matches!(kind, "ROLE" | "USER") => object_sql(
                &self.kind,
                &self.owner,
                &self.object,
                &self.privilege,
                std::slice::from_ref(&d.name),
                option,
                revoke,
            ),
            "role_grants" if matches!(kind, "USER" | "ROLE") => {
                let (what, who) = (role, d.name.as_str());
                let mut sql = super::schema_browser::role_change(what, who, revoke)?;
                if !option.is_empty() {
                    sql.push_str(&format!(" WITH {option} OPTION"))
                }
                Some(sql)
            }
            "system_privileges"
                if matches!(kind, "ROLE" | "USER")
                    && valid(&d.name)
                    && system_choices(kind).any(|name| name == self.privilege) =>
            {
                Some(statement(&self.privilege, &ident(&d.name), option, revoke))
            }
            "code_role_grants" => {
                let (role, unit, owner, name) = match kind {
                    "USER" => (role, self.kind.as_str(), &d.name, &self.object),
                    "ROLE" => (
                        d.name.as_str(),
                        self.kind.as_str(),
                        &self.owner,
                        &self.object,
                    ),
                    _ => (role, kind.trim_end_matches(" BODY"), &d.owner, &d.name),
                };
                if !UNITS.contains(&unit) || !valid(role) || !valid(owner) || !valid(name) {
                    return None;
                }
                let target = super::schema_browser::browser_object_name(owner, unit, name);
                Some(statement(
                    &ident(role),
                    &format!("{unit} {target}"),
                    "",
                    revoke,
                ))
            }
            _ => None,
        }
    }

    pub fn pick(&mut self, tab: &crate::models::ObjectDetailTab, row: &[Value]) {
        let cell = |key: &str| {
            tab.columns
                .iter()
                .position(|c| c.name == key)
                .and_then(|i| row.get(i))
                .and_then(Value::as_str)
                .unwrap_or_default()
        };
        self.option.clear();
        self.others.clear();
        self.extra.clear();
        self.targets.clear();
        self.columns.clear();
        self.by_column = false;
        if self.page == "grants" && !cell("COLUMN_NAME").is_empty() {
            self.by_column = true;
            self.columns.push(cell("COLUMN_NAME").into());
        }
        match self.page.as_str() {
            "granted_to" if role_depth(row) > 1 => self.principal.clear(),
            "granted_to" | "grants" => self.principal = cell("GRANTEE").into(),
            "role_grants" => {
                self.principal = if role_depth(row) == 1 {
                    cell("GRANTED_ROLE").into()
                } else {
                    String::new()
                };
            }
            "code_role_grants" => {
                self.principal = cell("ROLE").into();
                self.kind = cell("OBJECT_TYPE").into();
                self.owner = cell("OWNER").into();
                self.object = cell("OBJECT_NAME").into();
            }
            "object_grants" => {
                if cell("DIRECTION") == "Made" {
                    self.object.clear();
                    return;
                }
                self.owner = cell("OWNER").into();
                self.object = cell("TABLE_NAME").into();
                self.kind = cell("TYPE").into();
            }
            _ => {}
        }
        self.privilege = cell("PRIVILEGE").into();
    }

    pub fn controls(
        &mut self,
        ui: &mut egui::Ui,
        d: &ObjectDetailResponse,
        id: &str,
        editable: bool,
        objects: &[crate::models::SchemaObjectSummary],
    ) -> Option<Vec<String>> {
        if id != self.page {
            *self = Self {
                page: id.into(),
                ..Default::default()
            };
        }
        let kind = d.object_type.as_str();
        let principal = match id {
            "granted_to" | "grants" => Some("User or role"),
            "role_grants" => Some("Role"),
            "code_role_grants"
                if matches!(kind, "PROCEDURE" | "FUNCTION" | "PACKAGE" | "PACKAGE BODY") =>
            {
                Some("Role")
            }
            "code_role_grants" if kind == "USER" => Some("Role"),
            "code_role_grants" if kind == "ROLE" => None,
            "system_privileges" | "object_grants" => None,
            _ => return None,
        };
        if id == "grants" && choices(kind).is_empty() {
            return None;
        }
        let mut change = None;
        ui.add_enabled_ui(editable, |ui| {
            ui.horizontal_wrapped(|ui| {
                let width = ui.spacing().text_edit_width * 0.75;
                if let Some(label) = principal {
                    ui.label(label);
                    ui.add(
                        theme::text_field(&mut self.principal)
                            .desired_width(width)
                            .hint_text("Exact Oracle name"),
                    );
                }
                if matches!(id, "grants" | "granted_to") && kind != "QUEUE" {
                    checklist(
                        ui,
                        "Recipients",
                        "Recipients",
                        || {
                            d.tabs
                                .iter()
                                .filter(|t| t.tab_id == id)
                                .flat_map(|t| {
                                    let pos = t.columns.iter().position(|c| c.name == "GRANTEE");
                                    t.rows.iter().filter_map(move |row| row.get(pos?)?.as_str())
                                })
                                .filter(|n| valid(n))
                                .collect::<std::collections::BTreeSet<_>>()
                                .into_iter()
                                .collect()
                        },
                        |ui, name| {
                            let mut selected =
                                self.principal == name || self.others.iter().any(|n| n == name);
                            if ui.checkbox(&mut selected, name).changed() {
                                self.toggle_recipient(name, selected);
                            }
                        },
                    );
                    let mut remove = None;
                    for (idx, name) in self.others.iter_mut().enumerate() {
                        ui.add(
                            theme::text_field(name)
                                .desired_width(width)
                                .hint_text("User or role"),
                        );
                        if ui
                            .small_button("×")
                            .on_hover_text("Remove recipient")
                            .clicked()
                        {
                            remove = Some(idx);
                        }
                    }
                    if let Some(idx) = remove {
                        self.others.remove(idx);
                    }
                    if ui
                        .add_enabled(
                            self.recipients().is_some(),
                            egui::Button::new("+ Recipient"),
                        )
                        .clicked()
                    {
                        self.others.push(String::new());
                    }
                    if self.others.iter().any(|n| n == &self.principal)
                        || self
                            .others
                            .iter()
                            .enumerate()
                            .any(|(i, n)| self.others[..i].contains(n))
                    {
                        ui.label("Enter each recipient once.");
                    }
                }
                if id == "code_role_grants" && matches!(kind, "USER" | "ROLE") {
                    select(ui, "Code type", &mut self.kind, UNITS);
                    if kind == "ROLE" {
                        ui.add(
                            theme::text_field(&mut self.owner)
                                .desired_width(width)
                                .hint_text("Owner"),
                        );
                    }
                    ui.add(
                        theme::text_field(&mut self.object)
                            .desired_width(width)
                            .hint_text("Object name"),
                    );
                }
                if id == "object_grants" {
                    if select(ui, "Object type", &mut self.kind, OBJECTS) {
                        self.privilege.clear();
                        self.extra.clear();
                    }
                    if self.kind == "JOB CLASS" {
                        self.owner = "SYS".into();
                        ui.label("SYS");
                    } else if !matches!(self.kind.as_str(), "DIRECTORY" | "EDITION") {
                        ui.add(
                            theme::text_field(&mut self.owner)
                                .desired_width(width)
                                .hint_text("Owner"),
                        );
                    }
                    ui.add(
                        theme::text_field(&mut self.object)
                            .desired_width(width)
                            .hint_text("Object name"),
                    );
                }
                if id == "system_privileges" {
                    if ui
                        .add(
                            theme::text_field(&mut self.search)
                                .desired_width(width)
                                .hint_text("Find a privilege"),
                        )
                        .changed()
                    {
                        self.privilege.clear();
                        self.extra.clear();
                    }
                    let needle = self.search.trim().to_ascii_uppercase();
                    let filtered: Vec<_> = system_choices(kind)
                        .filter(|name| name.contains(&needle))
                        .collect();
                    if select(ui, "Privilege", &mut self.privilege, &filtered) {
                        self.extra.clear();
                    }
                }
                let available = match id {
                    "grants" => choices(kind),
                    "object_grants" => choices(&self.kind),
                    _ => &[],
                };
                if !available.is_empty() && select(ui, "Privilege", &mut self.privilege, available)
                {
                    self.extra.clear();
                    if !self.supports_columns(kind) {
                        self.by_column = false;
                        self.columns.clear();
                    }
                }
                if !self.privilege.is_empty()
                    && kind != "QUEUE"
                    && self.kind != "QUEUE"
                    && (available.len() > 1 || id == "system_privileges")
                {
                    let primary = &self.privilege;
                    let extra = &mut self.extra;
                    checklist(
                        ui,
                        "Privileges",
                        &format!("Privileges ({})", 1 + extra.len()),
                        || {
                            if id == "system_privileges" {
                                system_choices(kind).collect()
                            } else {
                                available.to_vec()
                            }
                        },
                        |ui, name| {
                            let mut checked = name == primary || extra.iter().any(|n| n == name);
                            if ui
                                .add_enabled(
                                    name != primary,
                                    egui::Checkbox::new(&mut checked, name),
                                )
                                .changed()
                            {
                                if checked {
                                    extra.push(name.into())
                                } else {
                                    extra.retain(|n| n != name)
                                }
                            }
                        },
                    );
                }
                if id == "grants" && !self.by_column && objects.len() > 1 {
                    checklist(
                        ui,
                        "Objects",
                        &format!("Objects ({})", 1 + self.targets.len()),
                        || {
                            objects
                                .iter()
                                .filter(|o| o.owner == d.owner && o.object_type == d.object_type)
                                .map(|o| o.name.as_str())
                                .collect()
                        },
                        |ui, name| {
                            let mut checked =
                                name == d.name || self.targets.iter().any(|n| n == name);
                            if ui
                                .add_enabled(
                                    name != d.name,
                                    egui::Checkbox::new(&mut checked, name),
                                )
                                .changed()
                            {
                                if checked {
                                    self.targets.push(name.into())
                                } else {
                                    self.targets.retain(|n| n != name)
                                }
                            }
                        },
                    );
                }
                if id == "grants"
                    && self.targets.is_empty()
                    && (self.supports_columns(kind) || self.by_column)
                {
                    if ui
                        .checkbox(&mut self.by_column, "Specific columns")
                        .changed()
                    {
                        self.columns.clear();
                    }
                    if self.by_column {
                        checklist(
                            ui,
                            "Columns",
                            &format!("Columns ({})", self.columns.len()),
                            || column_names(d),
                            |ui, c| {
                                let mut on = self.columns.iter().any(|v| v == c);
                                if ui.checkbox(&mut on, c).changed() {
                                    if on {
                                        self.columns.push(c.into());
                                    } else {
                                        self.columns.retain(|v| v != c);
                                    }
                                }
                            },
                        );
                        ui.weak("Oracle can only revoke this privilege for all columns.");
                    }
                }
                for &opt in self.options(kind) {
                    let mut on = self.option == opt;
                    if ui.checkbox(&mut on, format!("With {opt} option")).changed() {
                        self.option = if on { opt.into() } else { String::new() };
                    }
                }
                for (revoke, label) in [(false, "Grant"), (true, "Revoke")] {
                    let sql = self.plan(d, objects, revoke);
                    if ui
                        .add_enabled(sql.is_some(), egui::Button::new(label))
                        .clicked()
                        && let Some(sql) = sql
                    {
                        change = Some(sql);
                    }
                }
            })
        });
        change
    }
}

// The label and the positions of preceding fields can both change after a click.
// Anchor popup state to the logical picker within this connection, object and page.
fn checklist<'a>(
    ui: &mut egui::Ui,
    key: &'static str,
    label: &str,
    choices: impl FnOnce() -> Vec<&'a str>,
    mut row: impl FnMut(&mut egui::Ui, &str),
) {
    let button = ui.button(label);
    let id = ui.make_persistent_id(("privilege_picker", key));
    egui::Popup::menu(&button)
        .id(id)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            let choices = choices();
            let mut filter = ui
                .data(|data| data.get_temp::<String>(id))
                .unwrap_or_default();
            if choices.len() > 8 {
                ui.add(
                    theme::text_field(&mut filter)
                        .hint_text(format!("Find {}", key.to_lowercase())),
                );
            } else {
                filter.clear();
            }
            let needle = filter.trim().to_lowercase();
            egui::ScrollArea::vertical()
                .max_height(ui.spacing().interact_size.y * 8.)
                .show(ui, |ui| {
                    let mut any = false;
                    for value in choices {
                        if needle.is_empty() || value.to_lowercase().contains(&needle) {
                            row(ui, value);
                            any = true;
                        }
                    }
                    if !any {
                        ui.weak(if needle.is_empty() {
                            "No entries available."
                        } else {
                            "No matches."
                        });
                    }
                });
            ui.separator();
            if ui.button("Done").clicked() {
                ui.close();
            }
            ui.data_mut(|data| data.insert_temp(id, filter));
        });
    if !egui::Popup::is_id_open(ui.ctx(), id) {
        ui.data_mut(|data| data.remove::<String>(id));
    }
}

fn column_names(d: &ObjectDetailResponse) -> Vec<&str> {
    let Some(tab) = d
        .tabs
        .iter()
        .find(|t| t.tab_id == "columns" && t.kind == "grid")
    else {
        return vec![];
    };
    let Some(pos) = tab.columns.iter().position(|c| c.name == "COLUMN_NAME") else {
        return vec![];
    };
    tab.rows
        .iter()
        .filter_map(|row| row.get(pos)?.as_str())
        .collect()
}

fn select(ui: &mut egui::Ui, label: &str, current: &mut String, values: &[&str]) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt(label)
        .selected_text(if current.is_empty() {
            label
        } else {
            current.as_str()
        })
        .show_ui(ui, |ui| {
            for &v in values {
                if ui.selectable_label(current == v, v).clicked() {
                    *current = v.into();
                    changed = true;
                }
            }
        });
    changed
}

// Rows arrive in depth-first order from CONNECT BY ... ORDER SIBLINGS BY.
// Use an iterative traversal so deep role hierarchies do not recurse in the UI.
impl Draft {
    pub fn show_tree(
        &mut self,
        ui: &mut egui::Ui,
        tab: &crate::models::ObjectDetailTab,
        editable: bool,
    ) {
        let search_id=ui.make_persistent_id("role_path_search");
        let mut search=ui.data(|d| d.get_temp::<String>(search_id).unwrap_or_default());
        let mut set_folded = None;
        ui.horizontal_wrapped(|ui| {
            if ui.add(super::theme::text_field(&mut search).hint_text("Find role or grant path")).changed(){
                ui.data_mut(|d| d.insert_temp(search_id,search.clone()));
            }
            for (folded, label, icon) in [
                (false, "Expand nodes", crate::toad_icons::SCHEMA_EXPAND),
                (true, "Collapse nodes", crate::toad_icons::SCHEMA_COLLAPSE),
            ] {
                if crate::toad_icons::icon_text_btn(ui, icon, label, false).clicked() {
                    set_folded = Some(folded);
                }
            }
        });
        let search=search.trim().to_uppercase();
        let mut hidden_below = None;
        for (i, row) in tab.rows.iter().enumerate() {
            if row.len() < 6 {
                continue;
            }
            let Some(role) = row.first().and_then(Value::as_str) else {
                continue;
            };
            let depth = role_depth(row);
            let id = ui.make_persistent_id(("role_path", i, &row[5]));
            if let Some(folded) = set_folded {
                ui.data_mut(|d| d.insert_temp(id, folded));
            }
            let path=row[5].as_str().unwrap_or(role);
            if if search.is_empty(){hidden_below.is_some_and(|level| depth > level)}else{!path.to_uppercase().contains(&search) && !role.to_uppercase().contains(&search)} {
                continue;
            }
            hidden_below = None;
            let children = tab.rows.get(i + 1).is_some_and(|r| role_depth(r) > depth);
            ui.horizontal(|ui| {
                ui.add_space((depth.saturating_sub(1).min(12) as f32) * ui.spacing().indent);
                if children && search.is_empty() {
                    let mut folded = ui.data(|d| d.get_temp::<bool>(id).unwrap_or(false));
                    if ui.small_button(if folded { "▸" } else { "▾" }).clicked() {
                        folded = !folded;
                        ui.data_mut(|d| d.insert_temp(id, folded));
                    }
                    if folded {
                        hidden_below = Some(depth)
                    }
                }
                if ui
                    .selectable_label(depth == 1 && self.principal == role, role)
                    .on_hover_text(row[5].as_str().unwrap_or(role))
                    .clicked()
                    && editable
                    && depth == 1
                {
                    self.pick(tab, row);
                }
                if depth > 1 {
                    ui.weak("Inherited");
                    if ui.small_button("Copy path").clicked(){ui.ctx().copy_text(path.to_owned());}
                    if !search.is_empty(){ui.label(path);}
                }
                if row[1] == "YES" {
                    ui.label("Admin");
                }
                if row.get(6).and_then(Value::as_str) == Some("YES") {
                    ui.label("Delegate");
                }
            });
        }
    }
}
fn role_depth(row: &[Value]) -> usize {
    row.get(3)
        .and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse().ok()))
        .unwrap_or(1) as usize
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    #[ignore = "Disposable VOAD_QA, VOAD_AUX and Oracle JVM"]
    async fn oracle_schema_java_roundtrip() -> anyhow::Result<()> {
        use anyhow::Context;
        let (app, _) = super::super::tests::make_app();
        let mut req = super::super::tests::oracle_request()?;
        assert_eq!(req.user, "VOAD_QA");
        req.read_only = false;
        let session = app.sessions.connect(req).await?;
        let live = app.sessions.get(&session.session_id).await?;
        let db = live.backend.as_ref();
        let name = "VoadProbe43";
        let resource = "VoadProbe43.txt";
        db.execute_statement(
            r#"CREATE AND COMPILE JAVA SOURCE NAMED "VOAD_QA"."VoadProbe43" AS
            public class VoadProbe43 {public static int version(){return 43;}}"#,
            1,
        )
        .await?;
        let result=async{
            db.execute_statement(r#"CREATE JAVA RESOURCE NAMED "VOAD_QA"."VoadProbe43.txt" USING BLOB (SELECT TO_BLOB(UTL_RAW.CAST_TO_RAW('resource')) FROM DUAL)"#,1).await?;
            for (kind,obj) in [("JAVA SOURCE",name),("JAVA CLASS",name),("JAVA RESOURCE",resource)]{
                for op in super::super::schema_actions::object_actions("VOAD_QA",kind,obj) {
                    if let super::super::schema_actions::Action::Execute(_,sql)=op {
                        db.execute_statement(&sql,1).await.with_context(||sql.clone())?;
                    }
                }
                let objects=db.list_objects("VOAD_QA",kind,Some("VoadProbe43")).await?;
                anyhow::ensure!(objects.iter().any(|o|o.name==obj&&o.status=="VALID"),"{kind}: {objects:?}");
                let d=db.get_browser_detail("VOAD_QA",kind,obj).await?;
                anyhow::ensure!(d.tabs.iter().all(|t|t.kind!="error"),"{kind}: {:?}",d.tabs);
                let src=d.tabs.iter().find(|t|t.tab_id=="source").unwrap();
                if kind=="JAVA RESOURCE"{
                    anyhow::ensure!(src.rows.len()==1 && src.rows[0][0]==resource,"{src:?}");
                }else{anyhow::ensure!(src.text.as_deref().unwrap_or_default().contains("return 43"),"{kind}: {src:?}");}
                let draft=Draft{page:"grants".into(),privilege:"EXECUTE".into(),extra:vec!["DEBUG".into()],principal:"VOAD_AUX".into(),..Default::default()};
                let sql=draft.sql(&d,false).unwrap();
                db.execute_statement(&sql,1).await.with_context(||sql.clone())?;
                let detail=db.get_browser_detail("VOAD_QA",kind,obj).await?;
                let tab=detail.tabs.iter().find(|t|t.tab_id=="grants").unwrap();
                anyhow::ensure!(tab.rows.iter().filter(|r|r[0]=="VOAD_AUX").count()==2,"{kind} {tab:?}");
            }
            for (kind,obj) in [("JAVA RESOURCE",resource),("JAVA CLASS",name),("JAVA SOURCE",name)]{
                let d=db.get_browser_detail("VOAD_QA",kind,obj).await?;
                let draft=Draft{page:"grants".into(),privilege:"EXECUTE".into(),extra:vec!["DEBUG".into()],principal:"VOAD_AUX".into(),..Default::default()};
                let sql=draft.sql(&d,true).unwrap();
                db.execute_statement(&sql,1).await.with_context(||sql.clone())?;
                let detail=db.get_browser_detail("VOAD_QA",kind,obj).await?;
                anyhow::ensure!(detail.tabs.iter().find(|t|t.tab_id=="grants").unwrap().rows.is_empty(),"{kind}");
            }
            Ok::<_,anyhow::Error>(())
        }.await;
        let resource_drop = db
            .execute_statement(r#"DROP JAVA RESOURCE "VOAD_QA"."VoadProbe43.txt""#, 1)
            .await;
        db.execute_statement(r#"DROP JAVA SOURCE "VOAD_QA"."VoadProbe43""#, 1)
            .await?;
        result?;
        resource_drop?;
        Ok(())
    }
    #[test]
    fn combined_grants_validate_every_target_and_right() {
        let mut draft = Draft {
            page: "grants".into(),
            principal: "ONE".into(),
            others: vec!["TWO".into()],
            privilege: "SELECT".into(),
            extra: vec!["UPDATE".into()],
            targets: vec!["Second".into()],
            ..Default::default()
        };
        let d = item("TABLE", "First");
        let mut objects = [crate::models::SchemaObjectSummary {
            owner: "VOAD_QA".into(),
            name: "Second".into(),
            object_type: "TABLE".into(),
            status: String::new(),
            created: String::new(),
            last_ddl: String::new(),
            extra: String::new(),
        }];
        assert_eq!(
            draft.plan(&d, &objects, false).unwrap(),
            [
                r#"GRANT SELECT, UPDATE ON "VOAD_QA"."First" TO "ONE", "TWO""#,
                r#"GRANT SELECT, UPDATE ON "VOAD_QA"."Second" TO "ONE", "TWO""#
            ]
        );
        assert_eq!(
            draft.plan(&d, &objects, true).unwrap()[1],
            r#"REVOKE SELECT, UPDATE ON "VOAD_QA"."Second" FROM "ONE", "TWO""#
        );
        objects[0].owner = "OTHER".into();
        assert!(draft.plan(&d, &objects, false).is_none());
        draft.extra.push("EXECUTE".into());
        assert!(draft.sql(&d, false).is_none());
        draft.extra = vec!["UPDATE".into()];
        draft.by_column = true;
        assert!(draft.plan(&d, &objects, true).is_none());
        assert!(draft.plan(&d, &objects, false).is_none());
    }
    use super::*;
    fn item(k: &str, n: &str) -> ObjectDetailResponse {
        ObjectDetailResponse {
            owner: "VOAD_QA".into(),
            object_type: k.into(),
            name: n.into(),
            tabs: vec![],
            active_tab: "grants".into(),
        }
    }

    #[test]
    fn multiple_choices_stay_open_until_done_or_outside_click() {
        for (dark, width) in [(false, 1440.), (true, 680.)] {
            let ctx = egui::Context::default();
            theme::apply_theme(&ctx, dark);
            let mut d = item("TABLE", "T");
            for (id, col, options) in [
                ("grants", "GRANTEE", ["USER_A", "USER_B"]),
                ("columns", "COLUMN_NAME", ["FIELD_A", "FIELD_B"]),
            ] {
                d.tabs.push(crate::models::ObjectDetailTab {
                    tab_id: id.into(),
                    label: id.into(),
                    kind: "grid".into(),
                    columns: vec![crate::models::ColumnMeta {
                        name: col.into(),
                        data_type: "VARCHAR2".into(),
                        nullable: false,
                    }],
                    rows: options.iter().map(|v| vec![json!(v)]).collect(),
                    text: None,
                    kv: vec![],
                });
            }
            let mut draft = Draft {
                page: "grants".into(),
                privilege: "UPDATE".into(),
                by_column: true,
                ..Default::default()
            };
            let mut frame = |events| {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(width, 480.),
                        )),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        assert!(draft.controls(ui, &d, "grants", true, &[]).is_none());
                    },
                );
                out.textures_delta.clear();
                out.shapes
                    .into_iter()
                    .filter_map(|s| {
                        if let egui::Shape::Text(t) = s.shape {
                            let p = t.visual_bounding_rect().center();
                            if s.clip_rect.contains(p) {
                                return Some((t.galley.text().to_owned(), p));
                            }
                        }
                        None
                    })
                    .collect::<Vec<_>>()
            };
            for label in [
                "Recipients",
                "USER_A",
                "USER_B",
                "Done",
                "Columns (0)",
                "FIELD_A",
                "FIELD_B",
                "outside",
            ] {
                frame(vec![]);
                let painted = frame(vec![]);
                let pos = if label == "outside" {
                    assert!(painted.iter().any(|(l, _)| l == "Done"));
                    egui::pos2(10., 465.)
                } else {
                    painted
                        .iter()
                        .rev()
                        .find(|(l, _)| l == label)
                        .unwrap_or_else(|| panic!("Missing {label}: {painted:?}"))
                        .1
                };
                let pointer = |pressed| egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                };
                frame(vec![egui::Event::PointerMoved(pos), pointer(true)]);
                frame(vec![pointer(false)]);
                if matches!(label, "Done" | "outside") {
                    assert!(!frame(vec![]).iter().any(|(l, _)| l == "Done"));
                }
            }
            assert_eq!(
                draft.sql(&d, false).unwrap(),
                r#"GRANT UPDATE ("FIELD_A", "FIELD_B") ON "VOAD_QA"."T" TO "USER_A", "USER_B""#
            );
            assert!(draft.sql(&d, true).is_none());
        }
    }

    #[test]
    fn picker_search_keeps_previous_choices_and_clears_on_close() {
        let ctx = egui::Context::default();
        let mut selected = vec!["ALPHA"];
        let mut frame = |events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    checklist(
                        ui,
                        "Columns",
                        "Columns",
                        || vec!["ALPHA", "B", "C", "D", "E", "F", "G", "H", "OMEGA"],
                        |ui, name| {
                            let mut checked = selected.contains(&name);
                            if ui.checkbox(&mut checked, name).changed() && name == "OMEGA" {
                                selected.push("OMEGA");
                            }
                        },
                    );
                },
            );
            out.textures_delta.clear();
            out.shapes
                .into_iter()
                .filter_map(|s| match s.shape {
                    egui::Shape::Text(t) => Some((
                        t.galley.text().to_owned(),
                        t.visual_bounding_rect().center(),
                    )),
                    _ => None,
                })
                .collect::<std::collections::HashMap<_, _>>()
        };
        for label in ["Columns", "Find columns", "OMEGA", "Done", "Columns"] {
            frame(vec![]);
            let painted = frame(vec![]);
            let pos = painted[label];
            let pointer = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(vec![egui::Event::PointerMoved(pos), pointer(true)]);
            frame(vec![pointer(false)]);
            if label == "Find columns" {
                frame(vec![egui::Event::Text("ome".into())]);
                assert!(!frame(vec![]).contains_key("ALPHA"));
            }
        }
        frame(vec![]);
        assert!(frame(vec![]).contains_key("ALPHA"));
        assert_eq!(selected, ["ALPHA", "OMEGA"]);
    }

    #[test]
    fn drafts_survive_page_changes_but_not_new_objects() {
        let mut ws = super::super::ConnectionWorkspace::new("HR");
        let role = item("ROLE", "R");
        let ctx = egui::Context::default();
        for (i, id) in ["granted_to", "role_grants", "granted_to"]
            .into_iter()
            .enumerate()
        {
            let draft = ws.sb_privileges.entry(id.into()).or_default();
            ctx.run_ui(Default::default(), |ui| {
                draft.controls(ui, &role, id, true, &[]);
            })
            .textures_delta
            .clear();
            if i < 2 {
                draft.principal = id.to_uppercase();
            }
        }
        assert_eq!(ws.sb_privileges["granted_to"].principal, "GRANTED_TO");
        assert_eq!(ws.sb_privileges["role_grants"].principal, "ROLE_GRANTS");
        ws.clear_schema_selection();
        assert!(ws.sb_privileges.is_empty());
    }

    #[test]
    fn column_grants_are_explicit_and_never_widen_revoke() {
        let mut selection = Draft::default();
        selection.toggle_recipient("A", true);
        selection.toggle_recipient("B", true);
        selection.toggle_recipient("A", false);
        assert_eq!(selection.recipients().unwrap(), vec!["B"]);
        selection.toggle_recipient("B", false);
        assert!(selection.recipients().is_none());
        let mut d = item("TABLE", "T");
        let mut tab = crate::models::ObjectDetailTab {
            tab_id: "columns".into(),
            label: "Columns".into(),
            kind: "grid".into(),
            columns: vec![crate::models::ColumnMeta {
                name: "COLUMN_NAME".into(),
                data_type: "VARCHAR2".into(),
                nullable: false,
            }],
            rows: vec![],
            text: None,
            kv: vec![],
        };
        tab.rows.push(vec![json!("Mixed Case")]);
        d.tabs.push(tab);
        let mut draft = Draft {
            page: "grants".into(),
            principal: "A,B".into(),
            others: vec!["C".into()],
            by_column: true,
            privilege: "UPDATE".into(),
            ..Default::default()
        };
        assert!(draft.sql(&d, false).is_none());
        draft.columns.push("Mixed Case".into());
        assert_eq!(
            draft.sql(&d, false).unwrap(),
            r#"GRANT UPDATE ("Mixed Case") ON "VOAD_QA"."T" TO "A,B", "C""#
        );
        assert!(draft.sql(&d, true).is_none());
        draft.columns.push("missing".into());
        assert!(draft.sql(&d, false).is_none());
        draft.columns.pop();
        draft.privilege = "SELECT".into();
        assert!(draft.sql(&d, false).is_none());
        draft.by_column = false;
        for invalid in ["A,B", "PUBLIC", "", "bad;name"] {
            draft.others[0] = invalid.into();
            assert!(draft.sql(&d, false).is_none());
        }
        draft.others[0] = "D".into();
        draft.page = "granted_to".into();
        assert_eq!(
            draft.sql(&item("ROLE", "R"), true).unwrap(),
            r#"REVOKE "R" FROM "A,B", "D""#
        );
    }

    #[tokio::test]
    #[ignore = "Disposable VOAD_QA with two dedicated accounts VOAD_AUX and VOAD_TWO"]
    async fn oracle_schema_column_recipients() -> anyhow::Result<()> {
        let (app, _) = super::super::tests::make_app();
        let mut req = super::super::tests::oracle_request()?;
        assert_eq!(req.user, "VOAD_QA");
        req.read_only = false;
        let session = app.sessions.connect(req).await?;
        let live = app.sessions.get(&session.session_id).await?;
        let db = &live.backend;
        let name = "VOAD_RELEASE_TEST";
        let d = db.get_browser_detail("VOAD_QA", "TABLE", name).await?;
        for priv_name in ["UPDATE", "INSERT", "REFERENCES"] {
            let mut draft = Draft {
                page: "grants".into(),
                principal: "VOAD_AUX".into(),
                others: vec!["VOAD_TWO".into()],
                by_column: true,
                columns: vec!["SEQ".into(), "NAME".into()],
                privilege: priv_name.into(),
                ..Default::default()
            };
            for revoke in [false, true] {
                draft.by_column = !revoke;
                let sql = draft.sql(&d, revoke).unwrap();
                db.execute_statement(&sql, 1).await?;
                let detail = db.get_browser_detail("VOAD_QA", "TABLE", name).await?;
                let tab = detail.tabs.iter().find(|t| t.tab_id == "grants").unwrap();
                assert_eq!(tab.kind, "grid", "{:?}", tab.text);
                for who in ["VOAD_AUX", "VOAD_TWO"] {
                    for col in ["SEQ", "NAME"] {
                        let row = tab
                            .rows
                            .iter()
                            .find(|r| r[0] == who && r[2] == priv_name && r[4] == col);
                        assert_eq!(row.is_some(), !revoke, "{:?}", tab.rows);
                        if let Some(r) = row {
                            let mut selected = Draft {
                                page: "grants".into(),
                                ..Default::default()
                            };
                            selected.pick(tab, r);
                            assert!(selected.sql(&d, true).is_none());
                        }
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn privileges_follow_object_kind_and_validate_inputs() {
        let mut draft = Draft {
            page: "grants".into(),
            principal: "VOAD_GRANTEE".into(),
            ..Default::default()
        };
        for &kind in super::super::ALL_55_OBJECT_TYPES {
            let obj = item(kind, "Mixed Case");
            draft.privilege = "SELECT".into();
            if choices(kind).is_empty() {
                assert!(draft.sql(&obj, false).is_none());
                continue;
            }
            for &privilege in choices(kind) {
                draft.privilege = privilege.into();
                for revoke in [false, true] {
                    let sql = draft.sql(&obj, revoke).unwrap();
                    assert!(
                        sql.contains("Mixed Case")
                            && sql.contains(privilege)
                            && sql.contains("VOAD_GRANTEE"),
                        "{kind}"
                    );
                    assert_eq!(sql.contains("REVOKE"), revoke);
                }
            }
        }
        draft.privilege = "SELECT".into();
        let d = item("TABLE", "T");
        for name in ["", "PUBLIC", "A;B", "a\"b", " x", "\n"] {
            draft.principal = name.into();
            assert!(draft.sql(&d, false).is_none());
        }
        draft.principal = "GRANTEE".into();
        draft.privilege = "DELETE, UPDATE".into();
        assert!(draft.sql(&d, false).is_none());
        draft.privilege = "SELECT".into();
        draft.option = "ADMIN".into();
        assert!(draft.sql(&d, false).is_none());
        draft.option = "GRANT".into();
        assert_eq!(
            draft.sql(&d, false).unwrap(),
            r#"GRANT SELECT ON "VOAD_QA"."T" TO "GRANTEE" WITH GRANT OPTION"#
        );
        assert!(!draft.sql(&d, true).unwrap().contains("OPTION"));
        assert!(draft.sql(&item("PROCEDURE", "P"), false).is_none());
        draft.page = "role_grants".into();
        draft.option = "DELEGATE".into();
        assert!(draft.sql(&item("ROLE", "OTHER"), false).is_none());
        assert!(
            draft
                .sql(&item("USER", "OTHER"), false)
                .unwrap()
                .ends_with("WITH DELEGATE OPTION")
        );
    }

    #[test]
    fn system_and_code_grants_restrict_targets() {
        let user = item("USER", "TEST_USER");
        let role = item("ROLE", "TEST_ROLE");
        let mut d = Draft {
            page: "system_privileges".into(),
            ..Default::default()
        };
        for name in system_choices("USER") {
            assert!(
                name.bytes().all(|b| b.is_ascii_uppercase()
                    || b.is_ascii_digit()
                    || b == b' '
                    || b == b'_')
            );
            d.privilege = name.into();
            assert!(d.sql(&user, false).is_some());
        }
        for name in [
            "SYSDBA",
            "SYSOPER",
            "CREATE SESSION, DBA",
            "X; DROP USER SYS",
        ] {
            d.privilege = name.into();
            assert!(d.sql(&user, false).is_none());
        }
        d.privilege = "UNLIMITED TABLESPACE".into();
        assert!(d.sql(&role, true).is_none());
        d.page = "code_role_grants".into();
        d.owner = "TEST_USER".into();
        d.principal = "TEST_ROLE".into();
        d.object = "F".into();
        d.kind = "FUNCTION".into();
        assert_eq!(d.sql(&role, true).unwrap(), d.sql(&user, true).unwrap());
        d.kind = "TABLE".into();
        assert!(d.sql(&role, false).is_none());
    }

    #[tokio::test]
    #[ignore = "Disposable VOAD_QA, VOAD_LIMITED, VOAD_GRANTEE and VOAD_FAST fixtures only"]
    async fn oracle_schema_privilege_roundtrip() -> anyhow::Result<()> {
        use anyhow::Context;
        let (app, _) = super::super::tests::make_app();
        let mut req = super::super::tests::oracle_request()?;
        assert_eq!(req.user, "VOAD_QA");
        req.read_only = false;
        let session = app.sessions.connect(req.clone()).await?;
        let live = app.sessions.get(&session.session_id).await?;
        let db = &live.backend;
        for (kind, obj, privilege) in [
            ("TABLE", "VOAD_RELEASE_TEST", "SELECT"),
            ("VIEW", "VOAD_VIEW", "SELECT"),
            ("MATERIALIZED VIEW", "VOAD_MV", "SELECT"),
            ("SEQUENCE", "VOAD_SEQ", "SELECT"),
            ("PACKAGE", "VOAD_CODE", "EXECUTE"),
            ("PACKAGE BODY", "VOAD_CODE", "EXECUTE"),
            ("FUNCTION", "VOAD_FUN", "EXECUTE"),
            ("PROCEDURE", "VOAD_PROC", "EXECUTE"),
            ("TYPE BODY", "VOAD_BASE2", "EXECUTE"),
            ("SCHEDULER JOB", "VOAD_SCHED", "ALTER"),
            ("SCHEDULE", "VOAD_SCHEDULE", "ALTER"),
            ("LIBRARY", "VOAD_LIBRARY", "EXECUTE"),
            ("JOB CLASS", "VOAD_TEST_CLASS", "EXECUTE"),
            ("DIRECTORY", "VOAD_TEST_DIR", "READ"),
            ("EDITION", "VOAD_TEST_ED", "USE"),
            ("QUEUE", "VOAD_TEST_QUEUE", "ENQUEUE"),
            ("TYPE", "VOAD_BASE", "EXECUTE"),
            ("PROGRAM", "VOAD_SINGLE", "EXECUTE"),
            ("ANALYTIC VIEW", "VOAD_SALES_AV", "SELECT"),
            ("ATTRIBUTE DIMENSION", "VOAD_GEO_DIM", "SELECT"),
            ("HIERARCHY", "VOAD_GEO_HIER", "SELECT"),
        ] {
            assert!(choices(kind).contains(&privilege));
            for &privilege in choices(kind) {
                let draft = Draft {
                    page: "grants".into(),
                    principal: "VOAD_RECEIVER".into(),
                    privilege: privilege.into(),
                    ..Default::default()
                };
                for revoke in [false, true] {
                    let mut target = item(kind, obj);
                    if matches!(kind, "JOB CLASS" | "DIRECTORY" | "EDITION") {
                        target.owner = "SYS".into();
                    }
                    let sql = draft.sql(&target, revoke).unwrap();
                    db.execute_statement(&sql, 1)
                        .await
                        .with_context(|| sql.clone())?;
                    let detail = db.get_browser_detail("VOAD_QA", kind, obj).await?;
                    let grants = detail
                        .tabs
                        .iter()
                        .find(|t| t.tab_id == "grants")
                        .context("missing Grants")?;
                    assert_eq!(grants.kind, "grid", "{sql}: {:?}", grants.text);
                    assert_eq!(
                        grants
                            .rows
                            .iter()
                            .any(|r| r[0] == "VOAD_RECEIVER" && r[2] == privilege),
                        !revoke,
                        "{sql}: {:?}",
                        grants.rows
                    );
                }
            }
        }
        for target in [item("USER", "VOAD_QA"), item("ROLE", "VOAD_GRANTEE")] {
            let draft = Draft {
                page: "code_role_grants".into(),
                principal: "VOAD_GRANTEE".into(),
                owner: "VOAD_QA".into(),
                object: "VOAD_CODE".into(),
                kind: "PACKAGE".into(),
                ..Default::default()
            };
            for revoke in [false, true] {
                let sql = draft.sql(&target, revoke).unwrap();
                db.execute_statement(&sql, 1).await?;
                let detail = db
                    .get_browser_detail("VOAD_QA", &target.object_type, &target.name)
                    .await?;
                let tab = detail
                    .tabs
                    .iter()
                    .find(|t| t.tab_id == "code_role_grants")
                    .unwrap();
                assert_eq!(tab.kind, "grid", "{:?}", tab.text);
                let found = tab
                    .rows
                    .iter()
                    .find(|row| row.iter().any(|v| v == "VOAD_CODE"));
                assert_eq!(found.is_some(), !revoke);
                if let Some(row) = found {
                    let mut selected = Draft {
                        page: "code_role_grants".into(),
                        ..Default::default()
                    };
                    selected.pick(tab, row);
                    assert_eq!(selected.sql(&target, true), draft.sql(&target, true));
                }
            }
        }
        for (target, tab, principal, privilege, option, check) in [
            (
                item("TABLE", "VOAD_RELEASE_TEST"),
                "grants",
                "VOAD_CHILD_OWNER",
                "SELECT",
                "GRANT",
                "SELECT grantable FROM user_tab_privs_made WHERE table_name='VOAD_RELEASE_TEST' AND privilege='SELECT' AND grantee='VOAD_CHILD_OWNER'",
            ),
            (
                item("USER", "VOAD_CHILD_OWNER"),
                "system_privileges",
                "",
                "CREATE SYNONYM",
                "ADMIN",
                "SELECT admin_option FROM dba_sys_privs WHERE grantee='VOAD_CHILD_OWNER' AND privilege='CREATE SYNONYM'",
            ),
            (
                item("ROLE", "VOAD_GRANTEE"),
                "granted_to",
                "VOAD_CHILD_OWNER",
                "",
                "ADMIN",
                "SELECT admin_option FROM dba_role_privs WHERE grantee='VOAD_CHILD_OWNER' AND granted_role='VOAD_GRANTEE'",
            ),
            (
                item("USER", "VOAD_CHILD_OWNER"),
                "role_grants",
                "VOAD_GRANTEE",
                "",
                "DELEGATE",
                "SELECT delegate_option FROM dba_role_privs WHERE grantee='VOAD_CHILD_OWNER' AND granted_role='VOAD_GRANTEE'",
            ),
            (
                item("PACKAGE", "VOAD_CODE"),
                "code_role_grants",
                "VOAD_GRANTEE",
                "",
                "",
                "SELECT 'YES' FROM user_code_role_privs WHERE object_name='VOAD_CODE' AND role='VOAD_GRANTEE'",
            ),
        ] {
            let draft = Draft {
                page: tab.into(),
                principal: principal.into(),
                privilege: privilege.into(),
                option: option.into(),
                ..Default::default()
            };
            assert!(db.execute_statement(check, 1).await?.rows.is_empty());
            for revoke in [false, true] {
                let sql = draft.sql(&target, revoke).unwrap();
                db.execute_statement(&sql, 1)
                    .await
                    .with_context(|| sql.clone())?;
                let rows = db.execute_statement(check, 1).await?.rows;
                if revoke {
                    assert!(rows.is_empty())
                } else {
                    assert_eq!(rows[0][0], "YES", "{sql}")
                }
            }
        }
        let first = db
            .get_browser_grid("VOAD_QA", "TABLE", "VOAD_CHILD_UNIQUE", "constraints")
            .await?;
        let refs = db
            .get_browser_grid("VOAD_QA", "TABLE", "VOAD_RELEASE_TEST", "referential")
            .await?;
        assert_eq!(
            refs.columns
                .iter()
                .map(|c| c.name.as_str())
                .collect::<Vec<_>>(),
            [
                "OWNER",
                "TABLE_NAME",
                "CONSTRAINT_NAME",
                "DELETE_RULE",
                "STATUS"
            ]
        );
        for fk in ["VOAD_FAST_FK", "OTHER_FK"] {
            assert!(refs.rows.iter().any(|r| r[2] == fk));
        }
        let empty = db
            .get_browser_grid("VOAD_QA", "TABLE", "VOAD_CASE", "referential")
            .await?;
        assert!(empty.rows.is_empty() && empty.kind == "grid");
        let unique = db
            .get_browser_grid("VOAD_QA", "TABLE", "VOAD_PARENT_UNIQUE", "referential")
            .await?;
        assert_eq!(unique.rows.len(), 1);
        assert_eq!(unique.rows[0][2], "VOAD_FK_UNIQUE");
        let large = db
            .get_browser_grid("VOAD_QA", "TABLE", "VOAD_CHILD_UNIQUE", "constraints")
            .await?;
        assert_eq!(large.rows.len(), 41, "{:?}", large.text);
        assert_eq!(first.rows.len(), large.rows.len());
        for row in &first.rows {
            assert!(large.rows.contains(row));
        }
        assert!(
            first
                .columns
                .iter()
                .map(|c| &c.name)
                .eq(large.columns.iter().map(|c| &c.name))
        );
        for i in 1..=40 {
            assert!(large.rows.iter().any(|r| r[0] == format!("VOAD_MULTI_{i}")));
        }
        req.read_only = true;
        let reader = app.sessions.connect(req).await?;
        let live = app.sessions.get(&reader.session_id).await?;
        assert!(
            live.backend
                .execute_statement(
                    "GRANT SELECT ON VOAD_QA.VOAD_RELEASE_TEST TO VOAD_GRANTEE",
                    1
                )
                .await
                .is_err()
        );
        Ok(())
    }
}
