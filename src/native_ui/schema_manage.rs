//! Structured Schema Browser dialogs. The SQL shown and sent comes from the
//! same immutable form snapshot. No stored password or free-form DDL field.
use super::*;
use crate::db::{sql_identifier as ident, sql_literal};

const INTERVAL: &str = "Repeat interval";
const PROGRAM: &str = "PL/SQL block";
const USER_PROFILE: &str = "Profile";
const DURATION: &str = "Duration (minutes)";
const SOURCE: &str = "Source table";

fn literal(text: &str) -> String {
    sql_literal(&serde_json::Value::String(text.into()))
}

fn fields(kind: &str, create: bool) -> Option<&'static [&'static str]> {
    Some(match (kind, create) {
        ("USER", _) => &[USER_PROFILE],
        ("TYPE", true) => &["Attribute", "Data type"],
        ("TYPE", false) => &["New attribute", "Data type"],
        ("INDEX", false) => &[],
        ("PROFILE", _) => &["Sessions per user"],
        ("JOB CLASS", true) => &["Comments"],
        ("MATERIALIZED VIEW", true) => &[SOURCE, "Column"],
        ("DIRECTORY", _) => &["Server path"],
        ("PROCEDURE" | "FUNCTION" | "PACKAGE" | "PACKAGE BODY" | "TYPE BODY" | "TRIGGER", _) => {
            &["Unit definition"]
        }
        ("JAVA SOURCE", _) => &["Java source"],
        ("ROLE" | "WINDOW GROUP", true) => &[],
        ("SEQUENCE", true) => &["Start with", "Increment by"],
        ("SEQUENCE", false) => &["Increment by"],
        ("SCHEDULE", _) => &[INTERVAL],
        ("SCHEDULER JOB", true) => &[PROGRAM, INTERVAL],
        ("SCHEDULER JOB", false) => &[INTERVAL],
        ("PROGRAM", _) => &[PROGRAM],
        ("WINDOW", true) => &["Resource plan", INTERVAL, DURATION],
        ("WINDOW", false) => &[DURATION],
        ("WINDOW GROUP", false) => &["Window"],
        ("TABLE", true) => &["First column", "Data type"],
        ("TABLE", false) => &["New column", "Data type"],
        ("INDEX", true) => &[SOURCE, "Column"],
        ("SYNONYM", _) => &["Target owner", "Target object"],
        ("VIEW", _) => &[SOURCE, "Column"],
        ("ATTRIBUTE DIMENSION", true) => &[
            SOURCE,
            "Child key",
            "Parent key",
            "Child level",
            "Parent level",
        ],
        ("HIERARCHY", true) => &["Dimension", "Child level", "Parent level"],
        ("ANALYTIC VIEW", true) => &[
            SOURCE,
            "Dimension",
            "Fact key",
            "Dimension key",
            "Hierarchy",
            "Measure",
            "Fact column",
        ],
        ("JOB", false) => &["New PL/SQL statement"],
        _ => return None,
    })
}

fn valid(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value.trim() == value
        && !value
            .chars()
            .any(|c| c.is_control() || matches!(c, '"' | ';'))
}

#[derive(Default)]
pub(super) struct Dialog {
    owner: String,
    kind: String,
    name: String,
    create: bool,
    values: Vec<String>,
    remove: bool,
    pub submitted: bool,
}

impl Dialog {
    fn new(owner: &str, kind: &str, name: &str, create: bool) -> Self {
        let values = fields(kind, create)
            .unwrap_or_default()
            .iter()
            .map(|label| {
                match *label {
                    INTERVAL => "FREQ=DAILY;INTERVAL=1",
                    "Resource plan" => "DEFAULT_MAINTENANCE_PLAN",
                    DURATION => "60",
                    "Start with" | "Increment by" => "1",
                    "Data type" => "NUMBER",
                    USER_PROFILE if create => "DEFAULT",
                    "Target owner" => owner,
                    _ => "",
                }
                .to_string()
            })
            .collect();
        Self {
            owner: owner.into(),
            kind: kind.into(),
            name: name.into(),
            create,
            values,
            ..Default::default()
        }
    }

    fn sql(&self) -> Option<String> {
        let kind = self.kind.as_str();
        let labels = fields(kind, self.create)?;
        if !valid(&self.name) || !valid(&self.owner) || labels.len() != self.values.len() {
            return None;
        }
        if matches!(kind, "USER" | "ROLE")
            && (matches!(
                self.name.to_ascii_uppercase().as_str(),
                "SYS" | "SYSTEM" | "PUBLIC"
            ) || self.name.to_ascii_uppercase().starts_with("C##"))
        {
            return None;
        }
        for (label, v) in labels.iter().zip(&self.values) {
            if v.trim().is_empty() || v.contains('\0') {
                return None;
            }
            match *label {
                "Unit definition" | "Java source" => {
                    if v.lines().any(|line| line.trim() == "/")
                        || (kind != "JAVA SOURCE" && !v.trim_end().ends_with(';'))
                    {
                        return None;
                    }
                }
                "Server path" | "Comments" => {
                    if v.len() > 1000 || v.chars().any(char::is_control) {
                        return None;
                    }
                }
                "Sessions per user" => {
                    if v.parse::<u32>().ok()? == 0 {
                        return None;
                    }
                }
                PROGRAM | "New PL/SQL statement" if v.len() <= 3000 => {}
                INTERVAL
                    if v.len() <= 1000 && v.trim().to_ascii_uppercase().starts_with("FREQ=") => {}
                PROGRAM | "New PL/SQL statement" | INTERVAL => return None,
                DURATION => {
                    if !(1..=1440).contains(&v.parse::<u32>().ok()?) {
                        return None;
                    }
                }
                "Increment by" if v.parse::<i64>().ok()? == 0 => return None,
                "Start with" | "Increment by" => {
                    v.parse::<i64>().ok()?;
                }
                "Data type"
                    if !["NUMBER", "VARCHAR2(255)", "DATE", "TIMESTAMP", "CLOB"]
                        .contains(&v.as_str()) =>
                {
                    return None;
                }
                _ if !valid(v) => return None,
                _ => {}
            }
        }
        let v = &self.values;
        let id = |i: usize| ident(&v[i]);
        let lit = |i: usize| literal(&v[i]);
        let local = |i: usize| format!("{}.{}", ident(&self.owner), id(i));
        let obj = super::schema_browser::browser_object_name(&self.owner, kind, &self.name);
        let target = literal(&obj);
        let sched = |call: String| format!("BEGIN DBMS_SCHEDULER.{call}; END;");
        Some(match (kind, self.create) {
            ("USER", true) => format!("CREATE USER {obj} NO AUTHENTICATION PROFILE {}", id(0)),
            ("USER", false) => format!("ALTER USER {obj} PROFILE {}", id(0)),
            ("ROLE", true) => format!("CREATE ROLE {obj}"),
            ("TYPE", true) => format!("CREATE TYPE {obj} AS OBJECT ({} {})", id(0), v[1]),
            ("TYPE", false) => format!(
                "ALTER TYPE {obj} ADD ATTRIBUTE ({} {}) CASCADE",
                id(0),
                v[1]
            ),
            ("INDEX", false) => format!("ALTER INDEX {obj} REBUILD"),
            ("PROFILE", _) if !self.name.eq_ignore_ascii_case("DEFAULT") => format!(
                "{} PROFILE {obj} LIMIT SESSIONS_PER_USER {}",
                if self.create { "CREATE" } else { "ALTER" },
                v[0]
            ),
            ("JOB CLASS", true) => sched(format!(
                "CREATE_JOB_CLASS(job_class_name=>{target},comments=>{})",
                lit(0)
            )),
            ("MATERIALIZED VIEW", true) => format!(
                "CREATE MATERIALIZED VIEW {obj} REFRESH COMPLETE ON DEMAND AS SELECT {} FROM {}",
                id(1),
                local(0)
            ),
            ("DIRECTORY", _) => format!(
                "CREATE {}DIRECTORY {obj} AS {}",
                if self.create { "" } else { "OR REPLACE " },
                lit(0)
            ),
            (
                "PROCEDURE" | "FUNCTION" | "PACKAGE" | "PACKAGE BODY" | "TYPE BODY" | "TRIGGER",
                _,
            ) => format!(
                "CREATE {}{kind} {obj} {}",
                if self.create { "" } else { "OR REPLACE " },
                v[0].trim()
            ),
            ("JAVA SOURCE", _) => format!(
                "CREATE {}AND COMPILE JAVA SOURCE NAMED {obj} AS
{}",
                if self.create { "" } else { "OR REPLACE " },
                v[0]
            ),
            ("SEQUENCE", true) => format!(
                "CREATE SEQUENCE {obj} START WITH {} INCREMENT BY {}",
                v[0], v[1]
            ),
            ("SEQUENCE", false) => format!("ALTER SEQUENCE {obj} INCREMENT BY {}", v[0]),
            ("TABLE", true) => format!("CREATE TABLE {obj} ({} {})", id(0), v[1]),
            ("TABLE", false) => format!("ALTER TABLE {obj} ADD ({} {})", id(0), v[1]),
            ("INDEX", true) => format!("CREATE INDEX {obj} ON {} ({})", local(0), id(1)),
            ("SYNONYM", _) => format!(
                "CREATE {}SYNONYM {obj} FOR {}.{}",
                if self.create { "" } else { "OR REPLACE " },
                id(0),
                id(1)
            ),
            ("VIEW", _) => format!(
                "CREATE {}VIEW {obj} AS SELECT {} FROM {}",
                if self.create { "" } else { "OR REPLACE " },
                id(1),
                local(0)
            ),
            ("SCHEDULE", true) => sched(format!(
                "CREATE_SCHEDULE(schedule_name=>{target},repeat_interval=>{})",
                lit(0)
            )),
            ("SCHEDULER JOB", true) => sched(format!(
                "CREATE_JOB(job_name=>{target},job_type=>'PLSQL_BLOCK',job_action=>{},repeat_interval=>{},enabled=>FALSE,auto_drop=>FALSE)",
                lit(0),
                lit(1)
            )),
            ("SCHEDULE" | "SCHEDULER JOB", false) => sched(format!(
                "SET_ATTRIBUTE({target},'repeat_interval',{})",
                lit(0)
            )),
            ("PROGRAM", true) => sched(format!(
                "CREATE_PROGRAM(program_name=>{target},program_type=>'PLSQL_BLOCK',program_action=>{},enabled=>FALSE)",
                lit(0)
            )),
            ("PROGRAM", false) => sched(format!(
                "SET_ATTRIBUTE({target},'program_action',{})",
                lit(0)
            )),
            ("WINDOW", true) => sched(format!(
                "CREATE_WINDOW(window_name=>{target},resource_plan=>{},repeat_interval=>{},duration=>NUMTODSINTERVAL({},'MINUTE'))",
                lit(0),
                lit(1),
                v[2]
            )),
            ("WINDOW", false) => sched(format!(
                "OPEN_WINDOW(window_name=>{target},duration=>NUMTODSINTERVAL({},'MINUTE'),force=>FALSE)",
                v[0]
            )),
            ("WINDOW GROUP", true) => sched(format!("CREATE_WINDOW_GROUP(group_name=>{target})")),
            ("WINDOW GROUP", false) => sched(format!(
                "{}_WINDOW_GROUP_MEMBER({target},{})",
                if self.remove { "REMOVE" } else { "ADD" },
                literal(&id(0))
            )),
            ("JOB", false) => format!(
                "BEGIN DBMS_JOB.WHAT({},{}); END;",
                self.name.parse::<u64>().ok()?,
                lit(0)
            ),
            ("ATTRIBUTE DIMENSION", true) => format!(
                "CREATE ATTRIBUTE DIMENSION {obj} USING {} ATTRIBUTES ({}, {}) LEVEL {} KEY {} DETERMINES ({}) LEVEL {} KEY {}",
                local(0),
                id(1),
                id(2),
                id(3),
                id(1),
                id(2),
                id(4),
                id(2)
            ),
            ("HIERARCHY", true) => format!(
                "CREATE HIERARCHY {obj} USING {} ({} CHILD OF {})",
                local(0),
                id(1),
                id(2)
            ),
            ("ANALYTIC VIEW", true) => format!(
                "CREATE ANALYTIC VIEW {obj} USING {} DIMENSION BY ({} KEY {} REFERENCES {} HIERARCHIES ({} DEFAULT)) MEASURES ({} FACT {})",
                local(0),
                local(1),
                id(2),
                id(3),
                local(4),
                id(5),
                id(6)
            ),
            _ => return None,
        })
    }

    fn caption(&self) -> &'static str {
        if self.create {
            "Create"
        } else {
            match self.kind.as_str() {
                "WINDOW" => "Open window",
                "WINDOW GROUP" => "Edit membership",
                "TABLE" => "Add column",
                "INDEX" => "Rebuild",
                "TYPE" => "Add attribute",
                "JAVA SOURCE" | "PROCEDURE" | "FUNCTION" | "PACKAGE" | "PACKAGE BODY"
                | "TYPE BODY" | "TRIGGER" | "DIRECTORY" => "Replace",
                "VIEW" | "SYNONYM" => "Replace",
                "JOB" => "Change job action",
                _ => "Alter",
            }
        }
    }
}

impl VoadApp {
    pub(super) fn manage_button(&mut self, ui: &mut egui::Ui, create: bool) {
        let w = &self.workspace;
        let kind = w.sb_object_type.as_str();
        if fields(kind, create).is_none() {
            return;
        }
        let name = if create {
            ""
        } else {
            let Some(n) = w.sb_selected_name.as_deref() else {
                return;
            };
            n
        };
        let available = !w.busy
            && !w.sb_batch.locked()
            && w.sb_manage.is_none()
            && w.sb_confirmation.is_none()
            && self
                .active_session()
                .is_some_and(|s| !s.read_only && !s.is_sandbox);
        let mut dialog = Dialog::new(&w.sb_schema, kind, name, create);
        if ui
            .add_enabled(
                available,
                egui::Button::image_and_text(
                    toad_icons::img(
                        if create {
                            toad_icons::SCHEMA_CREATE
                        } else if kind == "WINDOW" {
                            toad_icons::SCHEMA_OPEN_WINDOW
                        } else {
                            toad_icons::SCHEMA_ALTER
                        },
                        16.,
                    ),
                    format!("{}…", dialog.caption()),
                ),
            )
            .clicked()
        {
            if !create && let Some(d) = &w.sb_detail {
                for (label, value) in fields(kind, false).unwrap().iter().zip(&mut dialog.values) {
                    let key = match *label {
                        "Server path" => "DIRECTORY_PATH",
                        "Java source" | "Unit definition" => {
                            let id = match kind {
                                "TYPE BODY" => "body",
                                _ => "source",
                            };
                            if let Some(source) = d
                                .tabs
                                .iter()
                                .find(|t| t.tab_id == id && t.kind == "code")
                                .and_then(|t| t.text.as_deref())
                            {
                                if kind == "JAVA SOURCE" {
                                    *value = source.into();
                                } else if let Some(tail) = source.trim_start().get(kind.len()..) {
                                    let tail = tail.trim_start();
                                    for prefix in [ident(name), name.to_string()] {
                                        if let Some(fragment) = tail.get(..prefix.len())
                                            && fragment.eq_ignore_ascii_case(&prefix)
                                        {
                                            *value = tail[prefix.len()..].trim_start().into();
                                            break;
                                        }
                                    }
                                }
                            }
                            continue;
                        }
                        INTERVAL => "REPEAT_INTERVAL",
                        USER_PROFILE => "PROFILE",
                        "Increment by" => "INCREMENT_BY",
                        PROGRAM => "PROGRAM_ACTION",
                        "New PL/SQL statement" => "WHAT",
                        _ => continue,
                    };
                    *value = d
                        .tabs
                        .iter()
                        .find_map(|tab| {
                            let pos = tab.columns.iter().position(|c| c.name == key)?;
                            let val = tab.rows.first()?.get(pos)?;
                            (!val.is_null()).then(|| json_cell_to_string(val))
                        })
                        .unwrap_or_default();
                }
            }
            self.workspace.sb_manage = Some(dialog);
            self.workspace.sb_action_error = None;
        }
    }

    pub(super) fn manage_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut form) = self.workspace.sb_manage.take() else {
            return;
        };
        if form.kind != self.workspace.sb_object_type
            || form.owner != self.workspace.sb_schema
            || (!form.create && self.workspace.sb_selected_name.as_ref() != Some(&form.name))
        {
            return;
        }
        let editable = !self.workspace.busy
            && self.workspace.sb_confirmation.is_none()
            && self
                .active_session()
                .is_some_and(|s| !s.read_only && !s.is_sandbox);
        let mut open = true;
        let mut cancel = false;
        let mut send = None;
        super::design::window(format!("{} · {}",form.caption(),form.kind))
            .id(egui::Id::unique(("manage_object",&self.active_session_id)))
            .open(&mut open)
            .show(ctx,|ui|{
                egui::ScrollArea::vertical().max_height(ctx.content_rect().height()*0.68).show(ui,|ui|{
                    ui.add_enabled_ui(!form.submitted,|ui|{
                        ui.label(format!("Schema  {}",form.owner));
                        ui.horizontal_wrapped(|ui|{
                            ui.label("Name");
                            ui.add_enabled(form.create,theme::text_field(&mut form.name));
                        });
                        if form.kind=="WINDOW GROUP"&&!form.create{ui.checkbox(&mut form.remove,"Remove member");}
                        for (label,value) in fields(&form.kind,form.create).unwrap().iter().zip(&mut form.values){
                            ui.horizontal_wrapped(|ui|{
                                ui.label(*label);
                                if *label=="Data type" {
                                    egui::ComboBox::from_id_salt("type").selected_text(value.as_str()).show_ui(ui,|ui|{
                                        for t in ["NUMBER","VARCHAR2(255)","DATE","TIMESTAMP","CLOB"] {ui.selectable_value(value,t.into(),t);}
                                    });
                                }else if matches!(*label,PROGRAM|"New PL/SQL statement"|"Unit definition"|"Java source"){
                                    ui.add(egui::TextEdit::multiline(value).code_editor().desired_rows(3));
                                }else{ui.add(theme::text_field(value));}
                            });
                        }
                    });
                    if form.values.len()==1 && fields(&form.kind,form.create)==Some(&["Unit definition"][..]){ui.label("Enter the definition after the unit name, ending with a semicolon. Omit the SQL*Plus slash.");}
                    if form.kind=="USER"&&form.create{ui.label("Schema only. This account cannot sign in.");}
                    if form.kind=="WINDOW"{ui.label("Windows affect database-wide resource allocation.");}
                    ui.separator();
                    let sql=form.sql();
                    if let Some(ddl)=&sql{
                        ui.add(egui::Label::new(egui::RichText::new(ddl).monospace()).wrap());
                        ui.label("DDL can commit pending work on this connection.");
                    }else{ui.label("Enter exact Oracle names and valid values. Calendar expressions must start with FREQ=.");}
                    if let Some(msg)=&self.workspace.sb_action_error{ui.colored_label(ui.visuals().error_fg_color,msg);}
                    ui.horizontal(|ui|{
                        if ui.add_enabled(editable&&!form.submitted&&sql.is_some(),egui::Button::new("Apply")).clicked(){send=sql;}
                        cancel=ui.add_enabled(!form.submitted,egui::Button::new("Cancel")).clicked();
                    });
                });
            });
        if let Some(ddl) = send {
            let detail = ObjectDetailResponse {
                owner: form.owner.clone(),
                object_type: form.kind.clone(),
                name: form.name.clone(),
                tabs: vec![],
                active_tab: String::new(),
            };
            self.run_schema_change(
                ctx,
                &detail,
                Some(ddl),
                None,
                form.create.then(|| form.name.clone()),
            );
            form.submitted = true;
        }
        if open && !cancel {
            self.workspace.sb_manage = Some(form);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dialog(kind: &str, name: &str, create: bool, params: &[&str]) -> Dialog {
        let mut form = Dialog::new("VOAD_QA", kind, name, create);
        form.values = params.iter().map(|v| v.to_string()).collect();
        form
    }

    #[test]
    fn invalid_parameters_cannot_be_applied() {
        for (kind, name, params) in [
            ("USER", "SYS", vec!["DEFAULT"]),
            ("ROLE", "PUBLIC", vec![]),
            ("TABLE", "T", vec!["C", "NUMBER); DROP TABLE T"]),
            ("SCHEDULE", "S", vec!["garbage"]),
            ("WINDOW", "W", vec!["PLAN", "FREQ=HOURLY", "-1"]),
            ("SEQUENCE", "SEQ", vec!["1", "0"]),
            ("HIERARCHY", "H", vec!["D", "X", ""]),
            ("PROGRAM", "P", vec![]),
        ] {
            assert!(dialog(kind, name, true, &params).sql().is_none(), "{kind}");
        }
        assert!(drop_object_ddl("USER", r#""SYSTEM""#).is_none());
        assert!(drop_object_ddl("SOMETHING", "T").is_none());
        let mut f = dialog("PROGRAM", "P", true, &["BEGIN f('A'); END;"]);
        let before = f.sql().unwrap();
        assert!(before.contains("f(''A'')"));
        f.values[0].clear();
        assert!(f.sql().is_none());
    }

    #[tokio::test]
    #[ignore = "Disposable XE with VOAD_QA, CREATE USER, CREATE ROLE, MANAGE SCHEDULER and analytic privileges"]
    async fn oracle_schema_managed_roundtrip() -> anyhow::Result<()> {
        use anyhow::Context;
        let (app, _) = super::super::tests::make_app();
        let mut req = super::super::tests::oracle_request()?;
        assert_eq!(req.user, "VOAD_QA");
        req.read_only = false;
        let session = app.sessions.connect(req).await?;
        let live = app.sessions.get(&session.session_id).await?;
        let db = live.backend.as_ref();
        let mut drops = vec![];
        let result = async {
            for (kind, name, params, change) in [
                ("USER", "V43_SCHEMA", vec!["DEFAULT"], vec!["DEFAULT"]),
                ("ROLE", "V43_ROLE", vec![], vec![]),
                (
                    "TABLE",
                    "V43_FACT",
                    vec!["CITY_ID", "NUMBER"],
                    vec!["REGION_ID", "NUMBER"],
                ),
                ("INDEX", "V43_IX", vec!["V43_FACT", "CITY_ID"], vec![]),
                ("TYPE","V43_T",vec!["FIELD_A","NUMBER"],vec!["FIELD_B","DATE"]),
                ("PROFILE","V43_PROF",vec!["3"],vec!["4"]),
                ("JOB CLASS","V43_CLASS",vec!["VOAD test"],vec![]),
                ("MATERIALIZED VIEW","V43_MV",vec!["V43_FACT","CITY_ID"],vec![]),
                ("DIRECTORY","V43_DIR",vec!["/tmp/voad43"],vec!["/tmp/voad43b"]),
                ("PROCEDURE","V43_PROC",vec!["AS BEGIN NULL; END;"],vec!["AS BEGIN NULL; NULL; END;"]),
                ("FUNCTION","V43_FUNC",vec!["RETURN NUMBER AS BEGIN RETURN 1; END;"],vec!["RETURN NUMBER AS BEGIN RETURN 2; END;"]),
                ("PACKAGE","V43_PKG",vec!["AS PROCEDURE RUN; END;"],vec![]),
                ("PACKAGE BODY","V43_PKG",vec!["AS PROCEDURE RUN IS BEGIN NULL; END; END;"],vec![]),
                ("TRIGGER","V43_TRIG",vec!["BEFORE INSERT ON V43_FACT BEGIN NULL; END;"],vec![]),
                ("SEQUENCE", "V43_SEQ", vec!["1", "1"], vec!["2"]),
                (
                    "SYNONYM",
                    "V43_SYN",
                    vec!["VOAD_QA", "V43_FACT"],
                    vec!["VOAD_QA", "VOAD_RELEASE_TEST"],
                ),
                (
                    "VIEW",
                    "V43_VIEW",
                    vec!["V43_FACT", "CITY_ID"],
                    vec!["V43_FACT", "REGION_ID"],
                ),
                (
                    "SCHEDULE",
                    "V43_CAL",
                    vec!["FREQ=DAILY"],
                    vec!["FREQ=HOURLY"],
                ),
                (
                    "SCHEDULER JOB",
                    "V43_JOB",
                    vec!["BEGIN NULL; END;", "FREQ=DAILY"],
                    vec!["FREQ=HOURLY"],
                ),
                (
                    "PROGRAM",
                    "V43_PROGRAM",
                    vec!["BEGIN NULL; END;"],
                    vec!["BEGIN NULL; NULL; END;"],
                ),
                (
                    "WINDOW",
                    "V43_WIN",
                    vec![
                        "DEFAULT_MAINTENANCE_PLAN",
                        "FREQ=YEARLY;BYMONTH=3;BYMONTHDAY=7",
                        "1",
                    ],
                    vec![],
                ),
                ("WINDOW GROUP", "V43_GROUP", vec![], vec!["V43_WIN"]),
                (
                    "ATTRIBUTE DIMENSION",
                    "V43_DIM",
                    vec!["V43_FACT", "CITY_ID", "REGION_ID", "CITY", "REGION"],
                    vec![],
                ),
                (
                    "HIERARCHY",
                    "V43_HIER",
                    vec!["V43_DIM", "CITY", "REGION"],
                    vec![],
                ),
                (
                    "ANALYTIC VIEW",
                    "V43_AV",
                    vec![
                        "V43_FACT",
                        "V43_DIM",
                        "CITY_ID",
                        "CITY_ID",
                        "V43_HIER",
                        "SALES",
                        "REGION_ID",
                    ],
                    vec![],
                ),
            ] {
                let sql = dialog(kind, name, true, &params).sql().unwrap();
                db.execute_statement(&sql, 1)
                    .await
                    .with_context(|| sql.clone())?;
                drops.push(
                    drop_object_ddl(
                        kind,
                        &super::super::schema_browser::browser_object_name("VOAD_QA", kind, name),
                    )
                    .unwrap(),
                );
                if !change.is_empty() || kind=="INDEX" {
                    let mut form = dialog(kind, name, false, &change);
                    let sql = form.sql().unwrap();
                    db.execute_statement(&sql, 1)
                        .await
                        .with_context(|| sql.clone())?;
                    if kind == "WINDOW GROUP" {
                        form.remove = true;
                        db.execute_statement(&form.sql().unwrap(), 1).await?;
                    }
                }
                if matches!(kind,"FUNCTION"|"PROCEDURE"|"PACKAGE"|"PACKAGE BODY"|"TYPE"|"TRIGGER"){
                    let validity=db.execute_statement(&format!("SELECT status FROM user_objects WHERE object_name='{name}' AND object_type='{kind}'"),1).await?;
                    anyhow::ensure!(validity.rows.first().is_some_and(|row|row[0]=="VALID"),"{kind} failed to compile");
                }
                if matches!(kind, "SCHEDULE" | "SCHEDULER JOB" | "WINDOW") {
                    let (_,catalog)=crate::db::schema_catalog::catalog("VOAD_QA",kind,name);
                    let info=db.execute_statement(&catalog,1).await.with_context(||kind)?;
                    anyhow::ensure!(info.rows.len()==1,"Missing {kind} info");
                    let times =
                        crate::db::oracle_thin::schema::calendar(kind, "VOAD_QA", name).unwrap();
                    let rows = db
                        .execute_statement(&times, 20)
                        .await
                        .with_context(|| kind)?
                        .rows;
                    anyhow::ensure!(
                        rows.len() == 10 && rows[0][0] != rows[1][0],
                        "{kind} calendar {rows:?}"
                    );
                    if kind != "WINDOW" {
                        let d = db.get_browser_detail("VOAD_QA", kind, name).await?;
                        let tab = d
                            .tabs
                            .iter()
                            .find(|t| t.tab_id.ends_with("run_times"))
                            .unwrap();
                        anyhow::ensure!(tab.rows.len() == 10, "{kind} {:?}", tab.text);
                    }
                }
                if matches!(kind, "HIERARCHY" | "ATTRIBUTE DIMENSION" | "ANALYTIC VIEW") {
                    db.execute_statement(&format!("ALTER {kind} {name} COMPILE"), 1)
                        .await?;
                    let valid = db
                        .execute_statement(
                            &format!("SELECT status FROM user_objects WHERE object_name='{name}'"),
                            1,
                        )
                        .await?;
                    anyhow::ensure!(valid.rows[0][0] == "VALID", "{kind} invalid");
                    for action in
                        super::super::schema_actions::object_actions("VOAD_QA", kind, name)
                    {
                        if let super::super::schema_actions::Action::Query(label, sql) = action {
                            let rows = db
                                .execute_statement(&sql, 20)
                                .await
                                .with_context(|| sql.clone())?
                                .rows;
                            if matches!(label, "Levels" | "Attributes" | "Base measures") {
                                anyhow::ensure!(!rows.is_empty(), "{label}");
                            }
                        }
                    }
                }
            }
            Ok::<_, anyhow::Error>(())
        }
        .await;
        let mut errors = vec![];
        for sql in drops.into_iter().rev() {
            if let Err(e) = db.execute_statement(&sql, 1).await {
                errors.push(format!("{sql} {e:#}"));
            }
        }
        anyhow::ensure!(errors.is_empty(), "Cleanup {errors:?}, result {result:?}");
        result
    }
}
