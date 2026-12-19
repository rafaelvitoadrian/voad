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

fn system_choices(kind: &str) -> impl Iterator<Item = &'static str> + '_ {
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

#[derive(Default, Debug)]
pub(super) struct Draft {
    page: String,
    principal: String,
    privilege: String,
    option: String,
    kind: String,
    owner: String,
    object: String,
    search: String,
    pub tree: bool,
}

fn object_sql(
    kind: &str,
    owner: &str,
    name: &str,
    privilege: &str,
    grantee: &str,
    option: &str,
    revoke: bool,
) -> Option<String> {
    if !choices(kind).contains(&privilege)
        || !valid(grantee)
        || !valid(name)
        || (!matches!(kind, "DIRECTORY" | "EDITION") && !valid(owner))
        || !matches!(option, "" | "GRANT")
    {
        return None;
    }
    let obj = super::schema_browser::browser_object_name(owner, kind, name);
    if kind == "QUEUE" {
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
        "DIRECTORY"
        | "EDITION"
        | "ATTRIBUTE DIMENSION"
        | "JAVA CLASS"
        | "JAVA SOURCE"
        | "JAVA RESOURCE" => {
            format!("{kind} {obj}")
        }
        _ => obj,
    };
    Some(statement(
        &format!("{privilege} ON {target}"),
        &ident(grantee),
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

    fn sql(&self, d: &ObjectDetailResponse, revoke: bool) -> Option<String> {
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
            "grants" => object_sql(
                kind,
                &d.owner,
                &d.name,
                &self.privilege,
                role,
                option,
                revoke,
            ),
            "object_grants" if matches!(kind, "ROLE" | "USER") => object_sql(
                &self.kind,
                &self.owner,
                &self.object,
                &self.privilege,
                &d.name,
                option,
                revoke,
            ),
            "role_grants" | "granted_to" if matches!(kind, "ROLE" | "USER") => {
                let (what, who) = if self.page == "granted_to" && kind == "ROLE" {
                    (d.name.as_str(), role)
                } else {
                    (role, d.name.as_str())
                };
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
        match self.page.as_str() {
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
    ) -> Option<(String, String)> {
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
                    }
                    let needle = self.search.trim().to_ascii_uppercase();
                    let filtered: Vec<_> = system_choices(kind)
                        .filter(|name| name.contains(&needle))
                        .collect();
                    select(ui, "Privilege", &mut self.privilege, &filtered);
                }
                let available = match id {
                    "grants" => choices(kind),
                    "object_grants" => choices(&self.kind),
                    _ => &[],
                };
                if !available.is_empty() {
                    select(ui, "Privilege", &mut self.privilege, available);
                }
                for &opt in self.options(kind) {
                    let mut on = self.option == opt;
                    if ui.checkbox(&mut on, format!("With {opt} option")).changed() {
                        self.option = if on { opt.into() } else { String::new() };
                    }
                }
                for (revoke, label) in [(false, "Grant"), (true, "Revoke")] {
                    let sql = self.sql(d, revoke);
                    if ui
                        .add_enabled(sql.is_some(), egui::Button::new(label))
                        .clicked()
                        && let Some(sql) = sql
                    {
                        change = Some((sql, label.into()));
                    }
                }
            })
        });
        change
    }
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
        let mut hidden_below = None;
        for (i, row) in tab.rows.iter().enumerate() {
            if row.len() < 6 {
                continue;
            }
            let Some(role) = row.first().and_then(Value::as_str) else {
                continue;
            };
            let depth = role_depth(row);
            if hidden_below.is_some_and(|level| depth > level) {
                continue;
            }
            hidden_below = None;
            let children = tab.rows.get(i + 1).is_some_and(|r| role_depth(r) > depth);
            let id = ui.make_persistent_id(("role_path", i, &row[5]));
            ui.horizontal(|ui| {
                ui.add_space((depth.saturating_sub(1).min(12) as f32) * ui.spacing().indent);
                if children {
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
                    self.principal = role.into();
                    self.option.clear();
                }
                if depth > 1 {
                    ui.weak("Inherited");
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
