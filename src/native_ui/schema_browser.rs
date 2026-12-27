use super::*;

#[derive(Default)]
pub(super) struct Inspection {
    request: usize,
    label: Option<&'static str>,
    sql: String,
    running: bool,
    result: Option<Result<QueryResult, String>>,
}

impl Inspection {
    pub(super) fn label_is_absent(&self) -> bool { self.label.is_none() }

    pub(super) fn clear(&mut self) {
        self.request += 1;
        self.label = None;
        self.sql.clear();
        self.running = false;
        self.result = None;
    }

    fn start(&mut self, label: &'static str, sql: String) -> usize {
        self.clear();
        self.label = Some(label);
        self.sql = sql;
        self.running = true;
        self.request
    }

    pub(super) fn receive(&mut self, request: usize, result: Result<QueryResult, String>) {
        if self.request == request && self.label.is_some() {
            self.running = false;
            self.result = Some(result);
        }
    }
}

enum BrowserAction {
    Privileges(&'static str),
    Describe,
    Rename,
    Ddl,
    Favorites,
    CompareData,
    TestPackage,
    Editor(String),
    Inspect(&'static str, String),
    Confirm(String, String),
}

fn rename_supported(kind: &str) -> bool {
    matches!(
        kind,
        "TABLE"
            | "INDEX"
            | "TRIGGER"
            | "CONSTRAINT"
            | "VIEW"
            | "SEQUENCE"
            | "SYNONYM"
            | "TABLESPACE"
            | "ANALYTIC VIEW"
            | "ATTRIBUTE DIMENSION"
            | "HIERARCHY"
    )
}

fn constraint_table(detail: &ObjectDetailResponse) -> Option<String> {
    if detail.object_type != "CONSTRAINT" {
        return None;
    }
    let info = detail
        .tabs
        .iter()
        .find(|t| t.tab_id == "info" && t.kind == "grid")?;
    let [row] = info.rows.as_slice() else {
        return None;
    };
    let value = |key: &str| {
        row.get(info.columns.iter().position(|c| c.name == key)?)?
            .as_str()
    };
    if value("OWNER")? != detail.owner || value("CONSTRAINT_NAME")? != detail.name {
        return None;
    }
    Some(qualified_name(&detail.owner, value("TABLE_NAME")?))
}

fn constraint_state(detail: &ObjectDetailResponse, enable: bool) -> Option<String> {
    let verb = if enable { "ENABLE" } else { "DISABLE" };
    Some(format!(
        "ALTER TABLE {} {verb} CONSTRAINT {}",
        constraint_table(detail)?,
        crate::db::sql_identifier(&detail.name)
    ))
}

fn rename_sql(detail: &ObjectDetailResponse, name: &str) -> Option<String> {
    if !rename_supported(&detail.object_type)
        || name == detail.name
        || name.trim().is_empty()
        || name.trim() != name
        || name.len() > 128
        || name
            .chars()
            .any(|c| c.is_control() || matches!(c, '"' | ';'))
    {
        return None;
    }
    if detail.object_type == "TABLESPACE" {
        return Some(format!("ALTER TABLESPACE {} RENAME TO {}",
            crate::db::sql_identifier(&detail.name),crate::db::sql_identifier(name)));
    }
    if matches!(detail.object_type.as_str(),"VIEW" | "SEQUENCE" | "SYNONYM") {
        if detail.owner.eq_ignore_ascii_case("PUBLIC") {return None;}
        // Oracle RENAME accepts only an unqualified name. Guard both identities
        // in the same server call so switching the schema cannot retarget it.
        let owner=crate::db::sql_literal(&serde_json::json!(detail.owner));
        let sql=format!("RENAME {} TO {}",crate::db::sql_identifier(&detail.name),crate::db::sql_identifier(name));
        let ddl=crate::db::sql_literal(&serde_json::json!(sql));
        return Some(format!("BEGIN
  IF SYS_CONTEXT('USERENV','SESSION_USER') <> {owner} OR SYS_CONTEXT('USERENV','CURRENT_SCHEMA') <> {owner} THEN
    RAISE_APPLICATION_ERROR(-20001, 'Rename requires the signed-in owner and matching current schema.');
  END IF;
  EXECUTE IMMEDIATE {ddl};
END;"));
    }
    if detail.object_type == "CONSTRAINT" {
        return Some(format!(
            "ALTER TABLE {} RENAME CONSTRAINT {} TO {}",
            constraint_table(detail)?,
            crate::db::sql_identifier(&detail.name),
            crate::db::sql_identifier(name)
        ));
    }
    Some(format!(
        "ALTER {} {} RENAME TO {}",
        detail.object_type,
        qualified_name(&detail.owner, &detail.name),
        crate::db::sql_identifier(name)
    ))
}

pub(super) fn role_change(role: &str, grantee: &str, revoke: bool) -> Option<String> {
    if [role, grantee].iter().any(|s| {
        s.trim().is_empty()
            || s.trim() != *s
            || s.len() > 128
            || s.chars().any(|c| c.is_control() || matches!(c, '"' | ';'))
            || s.eq_ignore_ascii_case("PUBLIC")
    }) || role == grantee
    {
        return None;
    }
    let role = crate::db::sql_identifier(role);
    let grantee = crate::db::sql_identifier(grantee);
    Some(if revoke {
        format!("REVOKE {role} FROM {grantee}")
    } else {
        format!("GRANT {role} TO {grantee}")
    })
}

fn database_wide(kind: &str) -> bool {
    matches!(
        kind,
        "USER"
            | "ROLE"
            | "TABLESPACE"
            | "PROFILE"
            | "DIRECTORY"
            | "EDITION"
            | "CONTEXT"
            | "RESOURCE PLAN"
            | "UNIFIED AUDIT POLICY"
            | "WINDOW GROUP"
            | "WINDOW"
            | "JOB CLASS"
            | "SQL PROFILE"
    )
}

pub(super) fn browser_object_name(owner: &str, kind: &str, name: &str) -> String {
    if database_wide(kind) {
        crate::db::sql_identifier(name)
    } else {
        qualified_name(owner, name)
    }
}

pub(super) fn browser_drop(owner:&str,kind:&str,name:&str)->Option<String>{
    let lit=|v:&str|crate::db::sql_literal(&serde_json::json!(v));
    match kind{
        "TABLESPACE"|"RESOURCE PLAN"|"SQL PROFILE"=>return schema_manage::drop_sql(kind,name),
        "TRANSFORM"=>return Some(format!("BEGIN DBMS_TRANSFORM.DROP_TRANSFORMATION({},{}); END;",lit(owner),lit(name))),
        "OUTLINE"|"XML SCHEMA"|"JOB"=>{
            let cmd=match kind{
                "OUTLINE"=>format!("EXECUTE IMMEDIATE {}",lit(&format!("DROP OUTLINE {}",crate::db::sql_identifier(name)))),
                "XML SCHEMA"=>format!("DBMS_XMLSCHEMA.DELETESCHEMA({})",lit(name)),
                _=>format!("DBMS_JOB.REMOVE({})",name.parse::<u64>().ok()?),
            };
            let schema=lit(owner);
            return Some(format!("BEGIN IF SYS_CONTEXT('USERENV','SESSION_USER') <> {schema} OR SYS_CONTEXT('USERENV','CURRENT_SCHEMA') <> {schema} THEN RAISE_APPLICATION_ERROR(-20002,'Select the signed-in schema.'); END IF; {cmd}; END;"));
        }
        "DATABASE LINK"=>return schema_manage::link_statement(owner,name,None),
        _=>{}
    }
    if kind=="CONSTRAINT"{return Some(schema_manage::constraint_action(owner,name,"DROP"));}
    drop_object_ddl(kind,&browser_object_name(owner,kind,name))
}

fn schema_object_menu(response: &egui::Response, object: (&str, &str, &str), writable: bool) -> Option<BrowserAction> {
    let (owner, kind, name) = object;
    let mut action = None;
    response.context_menu(|ui| {
        let qualified = browser_object_name(owner, kind, name);
        if ui.button("Describe").clicked() { action = Some(BrowserAction::Describe); }
        if let Some(page) = schema_privileges::page(kind)
            && ui.button("View/Edit Privileges…").clicked()
        {
            action = Some(BrowserAction::Privileges(page));
        }
        if ui.button("Open DDL in Editor").clicked() { action = Some(BrowserAction::Ddl); }
        if ui.button("Copy Qualified Name").clicked() { ui.ctx().copy_text(qualified.clone()); ui.close(); }
        if ui.button("Add to Favorite Folder").clicked() { action = Some(BrowserAction::Favorites); }
        if matches!(kind, "TABLE" | "VIEW" | "MATERIALIZED VIEW")
            && ui.button("Compare Data…").clicked()
        { action = Some(BrowserAction::CompareData); }
        if kind == "PACKAGE" && ui.button("Run Unit Tests…").clicked() {
            action = Some(BrowserAction::TestPackage);
        }
        if matches!(kind, "TABLE" | "VIEW" | "MATERIALIZED VIEW" | "SYNONYM" | "HIERARCHY" | "ANALYTIC VIEW") {
            if ui.button("Select rows in Editor").clicked() {
                action = Some(BrowserAction::Editor(format!("SELECT * FROM {qualified};")));
            }
            if ui.button("Count rows in Editor").clicked() {
                action = Some(BrowserAction::Editor(format!("SELECT COUNT(*) FROM {qualified};")));
            }
        }
        ui.menu_button("Inspect", |ui| {
            for command in super::schema_actions::object_actions(owner, kind, name) {
                if let super::schema_actions::Action::Query(label, sql) = command
                    && ui.button(label).clicked()
                {
                    action = Some(BrowserAction::Inspect(label, sql));
                    ui.close();
                }
            }
        });
        for command in super::schema_actions::object_actions(owner, kind, name) {
            if let super::schema_actions::Action::Execute(label, sql) = command
                && ui.add_enabled(writable, egui::Button::new(label)).clicked()
            {
                action = Some(BrowserAction::Confirm(sql, qualified.clone()));
            }
        }
        if rename_supported(kind) && ui.add_enabled(writable,egui::Button::new("Rename…")).clicked(){
            action=Some(BrowserAction::Rename);
        }
        let compilation = match kind {
            "PACKAGE BODY" => Some(format!("ALTER PACKAGE {qualified} COMPILE BODY")),
            "TYPE BODY" => Some(format!("ALTER TYPE {qualified} COMPILE BODY")),
            "PACKAGE" | "TYPE" | "TRIGGER" | "PROCEDURE" | "FUNCTION" | "VIEW" | "MATERIALIZED VIEW" | "SYNONYM" | "DIMENSION" | "ANALYTIC VIEW" | "HIERARCHY" | "ATTRIBUTE DIMENSION" => Some(format!("ALTER {kind} {qualified} COMPILE")),
            _ => None,
        };
        if let Some(sql) = compilation && ui.add_enabled(writable, egui::Button::new("Compile")).clicked() {
            action = Some(BrowserAction::Confirm(sql, qualified.clone()));
        }
        if kind == "TABLE" && ui.add_enabled(writable, theme::destructive_button(ui, "Truncate")).clicked() {
            action = Some(BrowserAction::Confirm(format!("TRUNCATE TABLE {qualified}"), qualified.clone()));
        }
        if let Some(ddl) = browser_drop(owner,kind,name)
            && ui.add_enabled(writable, theme::destructive_button(ui, "Drop")).clicked()
        {
            action = Some(BrowserAction::Confirm(ddl, qualified));
        }
        if action.is_some() { ui.close(); }
    });
    action
}

fn object_type_icon(object_type: &str) -> voad_icons::Icon {
    use voad_icons as i;
    match object_type.to_ascii_uppercase().as_str() {
        "TABLE" | "EXTERNAL TABLE" => i::ED_GRID,
        "VIEW" | "MATERIALIZED VIEW" => i::VIEW,
        "INDEX" | "INDEX PARTITION" => i::INDEX,
        "PACKAGE" | "PACKAGE BODY" | "TYPE" | "TYPE BODY" => i::PACKAGE,
        "FUNCTION" => i::FUNCTION,
        "PROCEDURE" => i::PROCEDURE,
        "TRIGGER" => i::TRIGGER,
        "TABLESPACE" => i::TABLESPACES,
        "USER" | "PROFILE" => i::SESSION_USER,
        "ROLE" => i::ROLE,
        "DB LINK" | "DATABASE LINK" => i::LINK,
        "DIRECTORY" => i::DIRECTORY,
        "JOB" | "SCHEDULER JOB" | "SCHEDULER PROGRAM" => i::JOB,
        "SCHEDULE" | "SCHEDULER SCHEDULE" => i::SCHEDULE,
        _ => i::SCHEMA_BROWSER,
    }
}

fn data_limit(ui: &mut egui::Ui, limit: &mut usize) {
    let height = ui.spacing().interact_size.y;
    let width = height * 3.;
    let font = egui::TextStyle::Body.resolve(ui.style());
    let label = "Limit";
    let caption = ui.painter().layout_no_wrap(label.into(), font, ui.visuals().text_color());
    let size = egui::vec2(caption.size().x + ui.spacing().item_spacing.x + width, height);
    ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), |ui| {
        let label = ui.label(label);
        egui::ComboBox::from_id_salt("sb_data_limit_cb")
            .width(width)
            .selected_text(limit.to_string())
            .show_ui(ui, |ui| {
                for opt in [100usize, 500, 1000, 5000] {
                    ui.selectable_value(limit, opt, opt.to_string());
                }
            }).response.labelled_by(label.id);
    });
}

// The Thin driver may prefix a server message that already includes its code.
fn data_error(message: &str) -> &str {
    if let Some((code, rest)) = message.split_once(": ")
        && let Some(digits) = code.strip_prefix("ORA-")
        && digits.len() == 5 && digits.bytes().all(|b| b.is_ascii_digit())
        && rest.strip_prefix(code).is_some_and(|suffix| suffix.starts_with(':'))
    {
        return rest;
    }
    message
}

fn rhs_filter(ui: &mut egui::Ui, value: &mut String) {
    let spacing = ui.spacing();
    let label = "RHS Filter";
    let font = egui::TextStyle::Body.resolve(ui.style());
    let label_width = ui.painter().layout_no_wrap(label.into(), font, ui.visuals().text_color()).size().x;
    let control = spacing.interact_size.y;
    let gap = spacing.item_spacing.x;
    let width = (label_width + ui.spacing().text_edit_width + control + gap * 3.)
        .min(ui.max_rect().width());
    // Reserve one wrapping unit so the caption never stays on the previous line.
    ui.allocate_ui_with_layout(egui::vec2(width, control), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        let caption = (width > label_width + control * 4. + gap * 2.).then(|| ui.label(label));
        let field = ui.add(theme::text_field(value)
            .desired_width((ui.available_width() - control - gap * 2.).max(control))
            .hint_text("Filter RHS grid"));
        if let Some(caption) = caption {
            field.labelled_by(caption.id);
        }
        if !value.is_empty() && ui.small_button("×").on_hover_text("Clear RHS filter").clicked() {
            value.clear();
        }
    });
}

const COMMON_RHS_TABS: &[(&str, &str)] = &[
    ("columns", "Columns"),
    ("indexes", "Indexes"),
    ("constraints", "Constraints"),
    ("triggers", "Triggers"),
    ("data", "Data"),
    ("script", "Script"),
    ("grants", "Grants"),
    ("stats", "Stats/Size"),
    ("partitions", "Partitions"),
    ("uses", "Uses"),
    ("used_by", "Used By"),
    ("dependencies", "Used By / Dependencies"),
    ("synonyms", "Synonyms"),
    ("source", "Source / Code"),
    ("info", "Info"),
    ("parameters", "Parameters"),
    ("errors", "Errors"),
];

fn row_matches_filter(row: &[serde_json::Value], needle_lower: &str) -> bool {
    if needle_lower.is_empty() {
        return true;
    }
    row.iter()
        .any(|cell| json_cell_to_string(cell).to_lowercase().contains(needle_lower))
}

fn render_filtered_object_detail(
    ui: &mut egui::Ui,
    tab: &crate::models::ObjectDetailTab,
    filter: &str,
    sorts: &mut HashMap<String, (usize, bool)>,
    mut pick: impl FnMut(&[serde_json::Value]),
) {
    if tab.kind=="lazy_script" {
        script_loading(ui);
        return;
    }
    if tab.kind=="error" {
        let message = tab.text.as_deref().unwrap_or("Unable to load object details.");
        if let Some((label, reason)) = message.split_once(" · ") {
            theme::error_banner(ui, format!("{label} · {}", data_error(reason)));
        } else {
            theme::error_banner(ui, data_error(message));
        }
        return;
    }
    let needle = filter.trim().to_lowercase();
    if let Some(text) = &tab.text {
        if needle.is_empty() {
            ui.add(
                egui::TextEdit::multiline(&mut text.as_str())
                    .code_editor()
                    .desired_width(f32::INFINITY),
            );
        } else {
            let filtered = text
                .lines()
                .filter(|line| line.to_lowercase().contains(&needle))
                .collect::<Vec<_>>()
                .join("\n");
            ui.add(
                egui::TextEdit::multiline(&mut filtered.as_str())
                    .code_editor()
                    .desired_width(f32::INFINITY),
            );
        }
    } else if !tab.kv.is_empty() {
        let rows = tab
            .kv
            .iter()
            .filter(|(k, v)| {
                needle.is_empty()
                    || k.to_lowercase().contains(&needle)
                    || v.to_lowercase().contains(&needle)
            })
            .map(|(key, value)| vec![serde_json::json!(key), serde_json::json!(value)])
            .collect::<Vec<_>>();
        render_toad_grid(
            ui,
            &format!("detail_kv_{}", tab.tab_id),
            &["Property".into(), "Value".into()],
            &rows,
            sorts,
            None,
        );
    } else if !tab.columns.is_empty() {
        let columns: Vec<_> = tab.columns.iter().map(|column| column.name.clone()).collect();
        if needle.is_empty() {
            if let Some(index)=render_toad_grid(
                ui,
                &format!("detail_{}", tab.tab_id),
                &columns,
                &tab.rows,
                sorts,
                None,
            ) && let Some(row)=tab.rows.get(index){pick(row);}
        } else {
            let filtered_rows: Vec<Vec<serde_json::Value>> = tab
                .rows
                .iter()
                .filter(|row| row_matches_filter(row, &needle))
                .cloned()
                .collect();
            ui.label(
                egui::RichText::new(format!(
                    "Filtered: {} / {} row(s)",
                    filtered_rows.len(),
                    tab.rows.len()
                ))
                .small()
                .color(theme::ThemeTokens::of(ui).text_muted),
            );
            if let Some(index)=render_toad_grid(
                ui,
                &format!("detail_{}", tab.tab_id),
                &columns,
                &filtered_rows,
                sorts,
                None,
            ) && let Some(row)=filtered_rows.get(index){pick(row);}
        }
    } else {
        ui.label("No rows");
    }
}

pub(super) fn script_loading(ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label("Loading script…");
    });
}

pub(super) fn grid_loading(ui: &mut egui::Ui, label: &str) -> bool {
    ui.horizontal_wrapped(|ui| {
        ui.spinner();
        ui.label(format!("Loading {label}…"));
        ui.button("Cancel").clicked()
    })
    .inner
}

impl ConnectionWorkspace {
    pub(super) fn finish_schema_grid(
        &mut self,
        request: usize,
        page: &str,
        result: Result<crate::models::ObjectDetailTab, String>,
    ) {
        if self.sb_object_request != request || self.sb_grid_pending.remove(page).is_none() {
            return;
        }
        let Some(detail) = self.sb_detail.as_mut() else {
            return;
        };
        let Some(tab) = Arc::make_mut(detail)
            .tabs
            .iter_mut()
            .find(|tab| tab.tab_id == page && tab.kind == "lazy_grid")
        else {
            return;
        };
        match result {
            Ok(grid) => *tab = grid,
            Err(error) => {
                tab.kind = "error".into();
                tab.text = Some(format!("{} · {}", tab.label, data_error(&error)));
            }
        }
    }

    fn cancel_schema_grid(&mut self, page: &str) {
        self.finish_schema_grid(
            self.sb_object_request,
            page,
            Err("Request cancelled. Use Refresh RHS to retry.".into()),
        );
    }
}

impl VoadApp {
    fn request_schema_grid(&mut self, ctx: &egui::Context, page: &str) {
        let Some(detail) = self.workspace.sb_detail.as_ref() else {
            return;
        };
        if self.workspace.sb_grid_pending.contains_key(page)
            || !detail
                .tabs
                .iter()
                .any(|tab| tab.tab_id == page && tab.kind == "lazy_grid")
        {
            return;
        }
        let (owner, kind, name) = (
            detail.owner.clone(),
            detail.object_type.clone(),
            detail.name.clone(),
        );
        let request = self.workspace.sb_object_request;
        let (pending, mut cancelled) = tokio::sync::oneshot::channel();
        self.workspace.sb_grid_pending.insert(page.into(), pending);
        let Some(sid) = self.active_session_id.clone() else {
            self.workspace.finish_schema_grid(
                request,
                page,
                Err("Connect to load metadata.".into()),
            );
            return;
        };
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let page = page.to_owned();
        let gate = self.workspace.sb_detail_gate.clone();
        self.rt.spawn(async move {
            // Skip abandoned queued reads. In-flight Oracle replies still need draining.
            let _guard = tokio::select! {
                biased;
                _ = &mut cancelled => return,
                guard = gate.lock() => guard,
            };
            let result = async {
                let live = sessions.get(&sid).await?;
                live.backend
                    .get_browser_grid(&owner, &kind, &name, &page)
                    .await
            }
            .await
            .map_err(|error| format!("{error:#}"));
            let _ = tx.send(AsyncMsg::Workspace(
                sid,
                WorkspaceMsg::SchemaGridLoaded(request, page, result),
            ));
            ctx.request_repaint();
        });
    }
}

impl ConnectionWorkspace {
    pub(super) fn finish_schema_script(&mut self, request: usize, result: Result<String, String>) {
        if self.sb_script_request != request || self.sb_script_pending.take().is_none() {
            return;
        }
        let send = std::mem::take(&mut self.sb_show_ddl);
        let Some(detail) = self.sb_detail.as_mut() else {
            return;
        };
        let Some(tab) = Arc::make_mut(detail)
            .tabs
            .iter_mut()
            .find(|tab| tab.kind == "lazy_script")
        else {
            return;
        };
        let editor_sql = if send {
            result.as_ref().ok().cloned()
        } else {
            None
        };
        if let Err(error) = &result {
            self.status_text = format!("Script · {}", data_error(error));
            if send {
                self.sb_active_tab = "script".into();
            }
        }
        tab.set_script(result);
        if let Some(sql) = editor_sql {
            self.open_editor("Object DDL", sql);
        }
    }
}

impl VoadApp {
    fn script_progress(&mut self, ui: &mut egui::Ui) {
        if self.workspace.sb_script_pending.is_none() {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            if self.workspace.sb_active_tab != "script" || !self.sb_prefs.show_rhs {
                script_loading(ui);
            }
            if ui.button("Cancel").clicked() {
                self.workspace.sb_show_ddl = false;
                let request = self.workspace.sb_script_request;
                self.workspace.finish_schema_script(
                    request,
                    Err("Script request cancelled. Use Refresh RHS to retry.".into()),
                );
            }
        });
    }

    fn request_schema_script(&mut self, ctx: &egui::Context) {
        if self.workspace.sb_script_pending.is_some() {
            return;
        }
        let Some(detail) = &self.workspace.sb_detail else {
            return;
        };
        if !detail.tabs.iter().any(|tab| tab.kind == "lazy_script") {
            return;
        }
        let (owner, kind, name) = (
            detail.owner.clone(),
            detail.object_type.clone(),
            detail.name.clone(),
        );
        self.workspace.sb_script_request += 1;
        let request = self.workspace.sb_script_request;
        let (pending, mut cancelled) = tokio::sync::oneshot::channel();
        self.workspace.sb_script_pending = Some(pending);
        let Some(sid) = self.active_session_id.clone() else {
            self.workspace
                .finish_schema_script(request, Err("Connect to load the script.".into()));
            return;
        };
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let gate = self.workspace.sb_detail_gate.clone();
        self.rt.spawn(async move {
            // Skip cancelled reads in the queue. A started Oracle read must drain its reply.
            let _guard = tokio::select! {
                biased;
                _=&mut cancelled=>return,
                guard=gate.lock()=>guard,
            };
            let result = async {
                let live = sessions.get(&sid).await?;
                live.backend.get_browser_script(&owner, &kind, &name).await
            }
            .await
            .map_err(|error| data_error(&format!("{error:#}")).to_owned());
            let _ = tx.send(AsyncMsg::Workspace(
                sid,
                WorkspaceMsg::SchemaScriptLoaded(request, result),
            ));
            ctx.request_repaint();
        });
    }

    fn save_sb_prefs(&mut self) {
        if let Some(path) = &self.sb_prefs_path
            && let Err(err) = schema_browser_prefs::save_prefs_to(path, &self.sb_prefs)
        {
            self.workspace.status_text = err;
        }
    }

    fn visible_object_types(&self) -> Vec<&'static str> {
        let mut out: Vec<&'static str> = ALL_55_OBJECT_TYPES
            .iter()
            .copied()
            .filter(|t| self.sb_prefs.is_object_type_visible(t))
            .collect();
        if out.is_empty() {
            out.push("TABLE");
        }
        out
    }

    fn record_sb_location(&mut self) {
        self.workspace.sb_nav.visit(schema_browser_prefs::SchemaLocation {
            schema: self.workspace.sb_schema.clone(),
            object_type: self.workspace.sb_object_type.clone(),
            object_name: self.workspace.sb_selected_name.clone(),
        });
    }

    fn apply_sb_location(&mut self, ctx: &egui::Context, loc: schema_browser_prefs::SchemaLocation) {
        let list_changed =
            self.workspace.sb_schema != loc.schema || self.workspace.sb_object_type != loc.object_type;
        self.workspace.sb_schema = loc.schema;
        self.workspace.sb_object_type = loc.object_type;
        if list_changed {
            self.workspace.sb_objects.clear();
            self.refresh_schema_objects(ctx);
        }
        if let Some(name) = loc.object_name {
            self.load_object_detail(ctx, name);
        } else {
            self.workspace.clear_schema_selection();
        }
    }

    pub(super) fn refresh_sb_rhs_only(&mut self, ctx: &egui::Context) {
        if self.workspace.sb_active_tab == "inspection"
            && let Some(label) = self.workspace.sb_inspection.label
        {
            let sql = self.workspace.sb_inspection.sql.clone();
            self.inspect_schema_object(ctx, label, sql);
            return;
        }
        if self.workspace.sb_active_tab == "data" && self.workspace.sb_detail.is_some() {
            self.load_schema_data(ctx);
            return;
        }
        if let Some(name) = self.workspace.sb_selected_name.clone() {
            let keep_tab = self.workspace.sb_active_tab.clone();
            self.load_object_detail(ctx, name);
            if !keep_tab.is_empty() {
                self.workspace.sb_active_tab = keep_tab;
            }
        }
    }

    fn clear_all_sb_filters(&mut self, ctx: &egui::Context) {
        self.workspace.sb_filter.clear();
        self.workspace.sb_active_filter_name = None;
        self.workspace.sb_where.clear();
        self.workspace.sb_rhs_grid_filter.clear();
        self.workspace.grid_sorts.retain(|k, _| {
            !k.starts_with("detail_") && k != "schema_data_rows" && k != "schema-inspection"
        });
        self.refresh_schema_objects(ctx);
        if self.workspace.sb_active_tab == "data" && self.workspace.sb_detail.is_some() {
            self.load_schema_data(ctx);
        }
        self.workspace.status_text = "Cleared all Schema Browser filters.".into();
    }

    fn filtered_sb_objects(&self) -> Vec<SchemaObjectSummary> {
        let active_saved = self.workspace.sb_active_filter_name.as_deref().and_then(|name| {
            self.sb_prefs
                .saved_filters
                .iter()
                .find(|f| f.name.eq_ignore_ascii_case(name))
        });
        let quick = self.workspace.sb_filter.trim().to_lowercase();
        self.workspace
            .sb_objects
            .iter()
            .filter(|obj| {
                if let Some(saved) = active_saved {
                    saved.matches(obj)
                } else if !quick.is_empty() {
                    obj.name.to_lowercase().contains(&quick)
                        || obj.owner.to_lowercase().contains(&quick)
                } else {
                    true
                }
            })
            .cloned()
            .collect()
    }

    pub(super) fn render_schema_browser(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        // F12 shortcut matching TFRMOBJECTS.dfm bbToggleRHSVisibility (ShortCut = 123)
        if !ctx.egui_wants_keyboard_input()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F12))
        {
            self.sb_prefs.show_rhs = !self.sb_prefs.show_rhs;
            self.save_sb_prefs();
        }

        // Seed initial nav location if empty
        if !self.workspace.sb_schema.is_empty() && self.workspace.sb_nav.current_is_none() {
            self.record_sb_location();
        }

        let writable = self.active_session().is_some_and(|session| !session.read_only);
        if self.workspace.sb_batch.refresh && !self.workspace.busy {
            self.workspace.sb_batch.refresh=false;
            if std::mem::take(&mut self.workspace.sb_batch.refresh_accounts)&&matches!(self.workspace.sb_object_type.as_str(),"USER"|"ROLE"){
                self.refresh_schema_objects(ctx);
            }else{self.refresh_sb_rhs_only(ctx);}
        }
        self.render_sb_top_toolbar(ctx, ui, writable);
        ui.separator();

        let visible_types = self.visible_object_types();
        let style = self.sb_prefs.lhs_style;
        let show_rhs = self.sb_prefs.show_rhs;

        let sidebar =
            egui::Frame::side_top_panel(ui.style()).fill(theme::ThemeTokens::of(ui).bg_sidebar);
        let max_lhs = if show_rhs {
            (ui.available_width() * 0.44).max(160.)
        } else {
            (ui.available_width() - 40.).max(220.)
        };
        let default_lhs = if show_rhs {
            (ui.available_width() * 0.26).clamp(170., 290.)
        } else {
            (ui.available_width() * 0.85).max(220.)
        };
        egui::Panel::left("sb_lhs")
            .frame(sidebar)
            .resizable(true)
            .default_size(default_lhs)
            .size_range(140.0..=max_lhs)
            .show(ui, |ui| {
                self.render_sb_lhs_panel(ctx, ui, &visible_types, style, writable);
            });

        egui::CentralPanel::default()
            .frame(theme::content_frame(ui))
            .show(ui, |ui| {
                if !self.sb_prefs.show_rhs {
                    // Open DDL in Editor is also reachable from the left list alone.
                    if self.workspace.sb_show_ddl {
                        self.request_schema_script(ctx);
                        self.script_progress(ui);
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.label("RHS panel is hidden (F12).");
                        if ui.button("Show RHS (F12)").clicked() {
                            self.sb_prefs.show_rhs = true;
                            self.save_sb_prefs();
                        }
                    });
                } else {
                    self.render_sb_rhs_panel(ctx, ui);
                }
            });

        self.render_sb_modals(ctx);
        self.manage_dialog(ctx);
        self.privilege_preview(ctx);
    }

    fn render_sb_top_toolbar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, writable: bool) {
        let palette = theme::ThemeTokens::of(ui);
        egui::Frame::new()
            .fill(palette.bg_editor_toolbar)
            .inner_margin(egui::Margin::symmetric(5, 3))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.;

                    self.manage_button(ui,true);
                    self.workspace.sb_batch.toolbar(ui);
                    // Change Session (TFRMOBJECTS bbChangeSessions idx=17)
                    let active_sessions = self.active_sessions.clone();
                    let active_sid = self.active_session_id.clone();
                    ui.menu_button(
                        egui::WidgetText::from("Session ▾"),
                        |ui| {
                            if active_sessions.is_empty() {
                                ui.label("No active connections");
                            } else {
                                for sess in &active_sessions {
                                    let is_cur = active_sid.as_deref() == Some(sess.session_id.as_str());
                                    let lbl = format!("{}@{}", sess.user, sess.database);
                                    if ui.selectable_label(is_cur, lbl).clicked() {
                                        self.select_connection(Some(sess.session_id.clone()), &sess.user);
                                        ui.close();
                                    }
                                }
                            }
                        },
                    )
                    .response
                    .on_hover_text("Change Session for Schema Browser (Toad bbChangeSessions)");
                    ui.add(voad_icons::img(ui, schema_browser_prefs::icon_change_session(), 14.));

                    theme::toolbar_separator(ui);

                    // Back / Forward / Browse Up (TFRMOBJECTS idx 130, 131, 253)
                    let can_back = self.workspace.sb_nav.can_back();
                    if voad_icons::toolbar_button(
                        ui,
                        schema_browser_prefs::icon_back(),
                        "Back to previous Schema Browser location",
                        can_back,
                    )
                    .clicked()
                        && let Some(loc) = self.workspace.sb_nav.go_back()
                    {
                        self.apply_sb_location(ctx, loc);
                    }
                    let can_fwd = self.workspace.sb_nav.can_forward();
                    if voad_icons::toolbar_button(
                        ui,
                        schema_browser_prefs::icon_forward(),
                        "Forward to next Schema Browser location",
                        can_fwd,
                    )
                    .clicked()
                        && let Some(loc) = self.workspace.sb_nav.go_forward()
                    {
                        self.apply_sb_location(ctx, loc);
                    }
                    let can_up = schema_browser_prefs::SchemaNavHistory::can_browse_up(
                        self.workspace.sb_selected_name.as_deref(),
                        &self.workspace.sb_object_type,
                    );
                    if voad_icons::toolbar_button(
                        ui,
                        schema_browser_prefs::icon_browse_up(),
                        "Browse Up (Object -> Object Type -> Tables)",
                        can_up,
                    )
                    .clicked()
                    {
                        let schema = self.workspace.sb_schema.clone();
                        let kind = self.workspace.sb_object_type.clone();
                        let name = self.workspace.sb_selected_name.clone();
                        if let Some(loc) =
                            self.workspace.sb_nav.browse_up(&schema, &kind, name.as_deref())
                        {
                            self.apply_sb_location(ctx, loc);
                        }
                    }

                    theme::toolbar_separator(ui);

                    // Refresh All (241) / Refresh Current Type (245) / Refresh RHS (67) / Clear All Filters (68)
                    if voad_icons::toolbar_button(
                        ui,
                        schema_browser_prefs::icon_refresh_all(),
                        "Refresh All (Schemas, LHS object list, and RHS detail)",
                        true,
                    )
                    .clicked()
                    {
                        if let Some(sid) = self.active_session_id.clone() {
                            self.load_schemas(ctx, sid);
                        }
                        self.refresh_schema_objects(ctx);
                        self.refresh_sb_rhs_only(ctx);
                    }
                    if voad_icons::toolbar_button(
                        ui,
                        schema_browser_prefs::icon_refresh_current(),
                        "Refresh current object type (LHS)",
                        true,
                    )
                    .clicked()
                    {
                        self.refresh_schema_objects(ctx);
                    }
                    let has_rhs_target = self.workspace.sb_selected_name.is_some()
                        || !self.workspace.sb_inspection.label_is_absent();
                    if voad_icons::toolbar_button(
                        ui,
                        schema_browser_prefs::icon_refresh_rhs(),
                        "Refresh RHS (detail / data / inspection only)",
                        has_rhs_target,
                    )
                    .clicked()
                    {
                        self.refresh_sb_rhs_only(ctx);
                    }
                    if voad_icons::toolbar_button(
                        ui,
                        schema_browser_prefs::icon_clear_filters(),
                        "Clear all Schema Browser and datagrid filters",
                        true,
                    )
                    .clicked()
                    {
                        self.clear_all_sb_filters(ctx);
                    }

                    theme::toolbar_separator(ui);

                    // Icon Legend (242) + Schema Browser Options / Style Menu (135)
                    if voad_icons::toolbar_button(
                        ui,
                        schema_browser_prefs::icon_legend(),
                        "Schema Browser Icon Legend",
                        true,
                    )
                    .clicked()
                    {
                        self.workspace.sb_legend_open = true;
                    }

                    let mut prefs_changed = false;
                    let mut reload_schemas_now = false;
                    ui.add(voad_icons::img(ui, schema_browser_prefs::icon_options(), 14.));
                    ui.menu_button("Options ▾", |ui| {
                        ui.strong("Browser Style (LHS)");
                        for style in schema_browser_prefs::LhsStyle::ALL {
                            if ui
                                .radio_value(&mut self.sb_prefs.lhs_style, style, style.label())
                                .changed()
                            {
                                prefs_changed = true;
                            }
                        }
                        ui.separator();
                        ui.strong("LHS / RHS Display");
                        if ui
                            .checkbox(
                                &mut self.sb_prefs.show_lhs_tab_icons,
                                "Show LHS Tab/Dropdown Images",
                            )
                            .changed()
                        {
                            prefs_changed = true;
                        }
                        if ui
                            .checkbox(&mut self.sb_prefs.show_lhs_item_images, "Show Item Images")
                            .changed()
                        {
                            prefs_changed = true;
                        }
                        if ui
                            .checkbox(&mut self.sb_prefs.show_lhs_item_hints, "Show Item Hints")
                            .changed()
                        {
                            prefs_changed = true;
                        }
                        if ui
                            .checkbox(&mut self.sb_prefs.show_lhs_toolbars, "Show LHS Toolbars")
                            .changed()
                        {
                            prefs_changed = true;
                        }
                        if ui
                            .checkbox(&mut self.sb_prefs.show_rhs, "Show RHS Panel (F12)")
                            .changed()
                        {
                            prefs_changed = true;
                        }
                        ui.separator();
                        if ui.button("Configure LHS Object Types…").clicked() {
                            self.workspace.sb_config_lhs_open = true;
                            ui.close();
                        }
                        if ui.button("Configure RHS Tabs…").clicked() {
                            self.workspace.sb_config_rhs_open = true;
                            ui.close();
                        }
                        ui.separator();
                        ui.strong("Users to Load");
                        if ui
                            .radio_value(
                                &mut self.sb_prefs.only_schemas_with_objects,
                                false,
                                "Load all users",
                            )
                            .changed()
                        {
                            prefs_changed = true;
                            reload_schemas_now = true;
                        }
                        if ui
                            .radio_value(
                                &mut self.sb_prefs.only_schemas_with_objects,
                                true,
                                "Load only users that own objects",
                            )
                            .changed()
                        {
                            prefs_changed = true;
                            reload_schemas_now = true;
                        }
                    });
                    if prefs_changed {
                        self.save_sb_prefs();
                    }
                    if reload_schemas_now && let Some(sid) = self.active_session_id.clone() {
                        self.load_schemas(ctx, sid);
                    }

                    theme::toolbar_separator(ui);

                    // Schema selector
                    ui.label("Schema:");
                    let mut sc = self.workspace.sb_schema.clone();
                    egui::ComboBox::from_id_salt("sb_schema_cb")
                        .selected_text(&sc)
                        .show_ui(ui, |ui| {
                            for s in &self.workspace.schemas {
                                ui.selectable_value(&mut sc, s.clone(), s);
                            }
                        });
                    if sc != self.workspace.sb_schema {
                        self.workspace.sb_schema = sc;
                        self.workspace.clear_schema_selection();
                        self.workspace.sb_objects.clear();
                        self.record_sb_location();
                        self.refresh_schema_objects(ctx);
                    }

                    // Quick Filter + Quick Filter History dropdown + Saved Filters menu
                    let qf_resp = ui.add(
                        theme::text_field(&mut self.workspace.sb_filter)
                            .desired_width(135.0)
                            .hint_text("Quick Filter"),
                    );
                    if qf_resp.changed() {
                        self.workspace.sb_active_filter_name = None;
                        self.refresh_schema_objects(ctx);
                    }
                    if (qf_resp.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)))
                        && !self.workspace.sb_filter.trim().is_empty()
                    {
                        let val = self.workspace.sb_filter.clone();
                        self.sb_prefs.record_quick_filter(&val);
                        self.save_sb_prefs();
                    }
                    if !self.sb_prefs.quick_filter_history.is_empty() {
                        ui.menu_button("▾", |ui| {
                            for hist in self.sb_prefs.quick_filter_history.clone() {
                                if ui.button(&hist).clicked() {
                                    self.workspace.sb_filter = hist;
                                    self.workspace.sb_active_filter_name = None;
                                    self.refresh_schema_objects(ctx);
                                    ui.close();
                                }
                            }
                        })
                        .response
                        .on_hover_text("Quick Filter History");
                    }

                    let active_filter_label = self
                        .workspace
                        .sb_active_filter_name
                        .as_deref()
                        .map(|n| format!("Filter: {n} ▾"))
                        .unwrap_or_else(|| "Saved Filters ▾".to_owned());
                    ui.menu_button(active_filter_label, |ui| {
                        if ui
                            .selectable_label(
                                self.workspace.sb_active_filter_name.is_none(),
                                "(None — show all)",
                            )
                            .clicked()
                        {
                            self.workspace.sb_active_filter_name = None;
                            ui.close();
                        }
                        if !self.sb_prefs.saved_filters.is_empty() {
                            ui.separator();
                            for sf in self.sb_prefs.saved_filters.clone() {
                                let selected = self
                                    .workspace
                                    .sb_active_filter_name
                                    .as_deref()
                                    .is_some_and(|n| n.eq_ignore_ascii_case(&sf.name));
                                let desc = if sf.invalid_only {
                                    format!("{} [INVALID]", sf.name)
                                } else {
                                    sf.name.clone()
                                };
                                if ui.selectable_label(selected, desc).clicked() {
                                    self.workspace.sb_active_filter_name = Some(sf.name.clone());
                                    if let Some(ot) = &sf.object_type
                                        && !ot.is_empty()
                                        && ot != &self.workspace.sb_object_type
                                    {
                                        self.workspace.sb_object_type = ot.clone();
                                        self.workspace.sb_objects.clear();
                                        self.refresh_schema_objects(ctx);
                                    }
                                    ui.close();
                                }
                            }
                        }
                        ui.separator();
                        if ui.button("Save Current Filter…").clicked() {
                            self.workspace.sb_filter_draft =
                                schema_browser_prefs::SavedSchemaFilter {
                                    name: String::new(),
                                    pattern: self.workspace.sb_filter.clone(),
                                    case_sensitive: false,
                                    invert: false,
                                    invalid_only: false,
                                    object_type: Some(self.workspace.sb_object_type.clone()),
                                };
                            self.workspace.sb_filter_dialog = true;
                            ui.close();
                        }
                        if ui.button("Manage Saved Filters…").clicked() {
                            self.workspace.sb_filter_dialog = true;
                            ui.close();
                        }
                    });

                    if ui
                        .checkbox(&mut self.workspace.sb_favorites_only, "Favorites")
                        .changed()
                        && !self.workspace.sb_favorites_only
                    {
                        self.workspace.sb_objects.clear();
                        self.refresh_schema_objects(ctx);
                    }

                    if ui
                        .add_enabled(writable, egui::Button::new("Compile Invalid"))
                        .clicked()
                        && let Some(sid) = self.active_session_id.clone()
                    {
                        let schema = self.workspace.sb_schema.clone();
                        let sessions = self.sessions.clone();
                        let tx = self.tx.clone();
                        let ctx = ctx.clone();
                        self.workspace.busy = true;
                        self.rt.spawn(async move {
                            let res = match sessions.get(&sid).await {
                                Ok(live) => live
                                    .backend
                                    .compile_invalid_objects(&schema)
                                    .await
                                    .map_err(|e| e.to_string()),
                                Err(e) => Err(e.to_string()),
                            };
                            let _ = tx.send(AsyncMsg::Workspace(
                                sid,
                                WorkspaceMsg::CompileInvalidDone(res),
                            ));
                            ctx.request_repaint();
                        });
                    }
                });
            });
    }

    fn select_sb_object_type(&mut self, ctx: &egui::Context, new_type: String) {
        if self.workspace.sb_object_type != new_type {
            self.workspace.sb_object_type = new_type;
            self.workspace.clear_schema_selection();
            self.workspace.sb_objects.clear();
            self.record_sb_location();
            self.refresh_schema_objects(ctx);
        }
    }

    fn render_sb_lhs_panel(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        visible_types: &[&'static str],
        style: schema_browser_prefs::LhsStyle,
        writable: bool,
    ) {
        if let Some(error)=&self.workspace.sb_list_error {
            theme::error_banner(ui, data_error(error));
        }
        let filtered_objects = self.filtered_sb_objects();

        // Optional LHS mini-toolbar (TFRMOBJECTS bbLHSToolbars)
        if self.sb_prefs.show_lhs_toolbars {
            ui.horizontal_wrapped(|ui| {
                if voad_icons::toolbar_button(
                    ui,
                    schema_browser_prefs::icon_refresh_current(),
                    "Refresh current object type",
                    true,
                )
                .clicked()
                {
                    self.refresh_schema_objects(ctx);
                }
                if voad_icons::toolbar_button(
                    ui,
                    schema_browser_prefs::icon_clear_filters(),
                    "Clear LHS filter",
                    !self.workspace.sb_filter.is_empty()
                        || self.workspace.sb_active_filter_name.is_some(),
                )
                .clicked()
                {
                    self.workspace.sb_filter.clear();
                    self.workspace.sb_active_filter_name = None;
                    self.refresh_schema_objects(ctx);
                }
                if ui.small_button("Filter…").clicked() {
                    self.workspace.sb_filter_dialog = true;
                }
                ui.label(
                    egui::RichText::new(format!("{} obj", filtered_objects.len()))
                        .small()
                        .color(theme::ThemeTokens::of(ui).text_muted),
                );
            });
            ui.separator();
        }

        // Render object-type selector according to the 4 Toad LHS styles
        match style {
            schema_browser_prefs::LhsStyle::Dropdown => {
                ui.horizontal(|ui| {
                    if self.sb_prefs.show_lhs_tab_icons {
                        ui.add(voad_icons::img(ui,
                            object_type_icon(&self.workspace.sb_object_type),
                            14.,
                        ));
                    }
                    let mut ot = self.workspace.sb_object_type.clone();
                    egui::ComboBox::from_id_salt("sb_type_cb")
                        .width((ui.available_width() - 8.).max(110.))
                        .selected_text(&ot)
                        .show_ui(ui, |ui| {
                            for &t in visible_types {
                                ui.selectable_value(&mut ot, t.to_string(), t);
                            }
                        });
                    if ot != self.workspace.sb_object_type {
                        self.select_sb_object_type(ctx, ot);
                    }
                });
                ui.separator();
                self.render_sb_object_list(ctx, ui, &filtered_objects, writable);
            }
            schema_browser_prefs::LhsStyle::TabbedSingle => {
                let mut picked_type = None;
                egui::ScrollArea::horizontal()
                    .id_salt("sb_lhs_tabs_single")
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.;
                            for &t in visible_types {
                                let selected = self.workspace.sb_object_type == t;
                                let icon = self
                                    .sb_prefs
                                    .show_lhs_tab_icons
                                    .then(|| object_type_icon(t));
                                if theme::modern_tab(ui, icon, t, selected, None).0.clicked() {
                                    picked_type = Some(t.to_string());
                                }
                            }
                        });
                    });
                if let Some(ot) = picked_type {
                    self.select_sb_object_type(ctx, ot);
                }
                ui.separator();
                self.render_sb_object_list(ctx, ui, &filtered_objects, writable);
            }
            schema_browser_prefs::LhsStyle::TabbedMulti => {
                let mut picked_type = None;
                egui::ScrollArea::vertical()
                    .id_salt("sb_lhs_tabs_multi")
                    .max_height(130.)
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(3., 3.);
                            for &t in visible_types {
                                let selected = self.workspace.sb_object_type == t;
                                let icon = self
                                    .sb_prefs
                                    .show_lhs_tab_icons
                                    .then(|| object_type_icon(t));
                                if theme::modern_tab(ui, icon, t, selected, None).0.clicked() {
                                    picked_type = Some(t.to_string());
                                }
                            }
                        });
                    });
                if let Some(ot) = picked_type {
                    self.select_sb_object_type(ctx, ot);
                }
                ui.separator();
                self.render_sb_object_list(ctx, ui, &filtered_objects, writable);
            }
            schema_browser_prefs::LhsStyle::TreeView => {
                let mut switch_to_type = None;
                let mut clicked = None;
                let mut action = None;
                let show_icons = self.sb_prefs.show_lhs_item_images;
                let show_tab_icons = self.sb_prefs.show_lhs_tab_icons;
                let show_hints = self.sb_prefs.show_lhs_item_hints;
                egui::ScrollArea::vertical()
                    .id_salt("sb_lhs_treeview")
                    .show(ui, |ui| {
                        if self.workspace.sb_favorites_only {
                            self.render_sb_favorites_items(
                                ui,
                                writable,
                                show_icons,
                                show_hints,
                                &mut clicked,
                                &mut action,
                            );
                        } else {
                            for &t in visible_types {
                                let is_active = self.workspace.sb_object_type == t;
                                let header_label = if is_active {
                                    format!("{t} ({})", filtered_objects.len())
                                } else {
                                    t.to_string()
                                };
                                let resp = egui::CollapsingHeader::new(&header_label)
                                    .id_salt(("sb_tree", t))
                                    .default_open(is_active)
                                    .show(ui, |ui| {
                                        if is_active {
                                            if filtered_objects.is_empty() {
                                                ui.weak("(empty)");
                                            }
                                            for object in &filtered_objects {
                                                render_sb_object_row(
                                                    ui,
                                                    object,
                                                    &self.workspace,
                                                    writable,
                                                    show_icons,
                                                    show_hints,
                                                    &mut clicked,
                                                    &mut action,
                                                );
                                            }
                                        } else if ui.small_button(format!("Load {t}…")).clicked() {
                                            switch_to_type = Some(t.to_string());
                                        }
                                    });
                                if resp.header_response.clicked() && !is_active {
                                    switch_to_type = Some(t.to_string());
                                }
                                if show_tab_icons && resp.header_response.hovered() {
                                    resp.header_response.on_hover_text(format!("Object Type: {t}"));
                                }
                            }
                        }
                    });
                if let Some(ot) = switch_to_type {
                    self.select_sb_object_type(ctx, ot);
                }
                if let Some((owner, kind, name)) = clicked {
                    self.handle_sb_object_click(ctx, owner, kind, name, action);
                }
            }
        }
    }

    fn render_sb_favorites_items(
        &self,
        ui: &mut egui::Ui,
        writable: bool,
        show_icons: bool,
        show_hints: bool,
        clicked: &mut Option<(String, String, String)>,
        action: &mut Option<BrowserAction>,
    ) {
        let filter = self.workspace.sb_filter.to_lowercase();
        let mut folders = std::collections::BTreeMap::<&str, Vec<_>>::new();
        for favorite in &self.favorites {
            let folder = favorite["folder"].as_str().unwrap_or("Favorites");
            let owner = favorite["schema"].as_str().unwrap_or_default();
            let kind = favorite["object_type"].as_str().unwrap_or_default();
            let name = favorite["object_name"].as_str().unwrap_or_default();
            let label = format!("{owner}.{name} ({kind})");
            if label.to_lowercase().contains(&filter) || folder.to_lowercase().contains(&filter) {
                folders
                    .entry(folder)
                    .or_default()
                    .push((owner, kind, name, label));
            }
        }
        for (folder, entries) in folders {
            egui::CollapsingHeader::new(folder).default_open(true).show(ui, |ui| {
                for (owner, kind, name, label) in entries {
                    let selected = self.workspace.sb_selected_name.as_deref() == Some(name)
                        && (database_wide(kind) || self.workspace.sb_schema == owner)
                        && self.workspace.sb_object_type == kind;
                    let response = ui
                        .horizontal(|ui| {
                            if show_icons {
                                ui.add(voad_icons::img(ui, object_type_icon(kind), 13.));
                            }
                            let btn = ui.add_sized([ui.available_width(),theme::CONTROL_HEIGHT],egui::Button::selectable(selected, &label).truncate().right_text(""));
                            if show_hints {
                                btn.on_hover_text(&label)
                            } else {
                                btn
                            }
                        })
                        .inner;
                    let object_action = schema_object_menu(&response, (owner, kind, name), writable);
                    if response.clicked() || object_action.is_some() {
                        *clicked = Some((owner.to_owned(), kind.to_owned(), name.to_owned()));
                        *action = object_action;
                    }
                }
            });
        }
    }

    fn render_sb_object_list(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        filtered_objects: &[SchemaObjectSummary],
        writable: bool,
    ) {
        ui.strong(format!(
            "{} ({})",
            self.workspace.sb_object_type,
            filtered_objects.len()
        ));
        ui.separator();
        let mut clicked = None;
        let mut action = None;
        let show_icons = self.sb_prefs.show_lhs_item_images;
        let show_hints = self.sb_prefs.show_lhs_item_hints;
        if self.workspace.sb_favorites_only {
            egui::ScrollArea::vertical().id_salt("sb_lhs_favorite_list").show(ui, |ui| {
                self.render_sb_favorites_items(ui, writable, show_icons, show_hints, &mut clicked, &mut action);
            });
        } else if self.workspace.sb_list_error.is_some(){
            if ui.button("Retry").clicked(){self.refresh_schema_objects(ctx);}
        } else if filtered_objects.is_empty() {
            design::Surface::new(ui.visuals().dark_mode).message(ui, "No matching objects", false, self.workspace.busy);
        } else {
            design::list(ui,"sb_lhs_objects_list",theme::CONTROL_HEIGHT,filtered_objects.len(),|ui,range| {
                for object in &filtered_objects[range] {
                    render_sb_object_row(ui, object, &self.workspace, writable, show_icons, show_hints, &mut clicked, &mut action);
                }
            });
        }
        if let Some((owner, kind, name)) = clicked {
            self.handle_sb_object_click(ctx, owner, kind, name, action);
        }
    }

    fn handle_sb_object_click(
        &mut self,
        ctx: &egui::Context,
        owner: String,
        kind: String,
        name: String,
        action: Option<BrowserAction>,
    ) {
        if !database_wide(&kind){ self.workspace.sb_schema.clone_from(&owner); }
        self.workspace.sb_object_type.clone_from(&kind);
        if matches!(&action, Some(BrowserAction::Inspect(..))) {
            self.workspace.clear_schema_selection();
            self.workspace.sb_selected_name = Some(name.clone());
        } else {
            self.load_object_detail(ctx, name.clone());
        }
        self.record_sb_location();
        match action {
            Some(BrowserAction::Privileges(page)) => {
                self.sb_prefs.show_rhs = true;
                self.sb_prefs.set_rhs_tab_visible(page, true);
                self.workspace.sb_active_tab = page.into();
            }
            Some(BrowserAction::Rename) => self.workspace.sb_rename=Some(name.clone()),
            Some(BrowserAction::Describe) => {
                self.workspace.sb_describe_tab = String::new();
                self.workspace.sb_describe = true;
            }
            Some(BrowserAction::Ddl) => self.workspace.sb_show_ddl = true,
            Some(BrowserAction::Favorites) => {
                let folder = self.workspace.sb_favorite_folder.trim();
                if folder.is_empty() {
                    self.workspace.status_text =
                        "Enter a favorite folder name in the object details.".into();
                } else if self.favorites.iter().any(|item| {
                    item["folder"] == folder
                        && item["schema"] == owner
                        && item["object_type"] == kind
                        && item["object_name"] == name
                }) {
                    self.workspace.status_text = format!("Already in {folder}.");
                } else {
                    match self
                        .store
                        .add_favorite(folder, &owner, &kind, &name)
                        .and_then(|_| self.store.list_favorites())
                    {
                        Ok(favorites) => {
                            self.favorites = favorites;
                            self.workspace.status_text = format!("Added to {folder}.");
                        }
                        Err(error) => {
                            self.workspace.status_text = format!("Add favorite: {error:#}")
                        }
                    }
                }
            }
            Some(BrowserAction::CompareData) => {
                self.open_database_tool_for_object("mDataCompare", owner, name);
            }
            Some(BrowserAction::TestPackage) => {
                self.workspace.testing.set_suite(format!("{owner}.{name}"));
                self.switch_view(ctx, ActiveView::UnitTesting);
            }
            Some(BrowserAction::Editor(sql)) => self.workspace.open_editor("Editor", sql),
            Some(BrowserAction::Inspect(label, sql)) => {
                self.inspect_schema_object(ctx, label, sql)
            }
            Some(BrowserAction::Confirm(sql, title)) => {
                self.workspace.sb_confirmation = Some((sql, title))
            }
            None => {}
        }
    }

    fn render_sb_rhs_panel(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        if let Some(detail) = self.workspace.sb_detail.clone() {
            let qualified = browser_object_name(&detail.owner, &detail.object_type, &detail.name);
            let readonly = self.active_session().is_some_and(|session| session.read_only);
            let is_table = detail.object_type == "TABLE";
            let selectable = matches!(
                detail.object_type.as_str(),
                "TABLE" | "VIEW" | "MATERIALIZED VIEW" | "SYNONYM" | "HIERARCHY" | "ANALYTIC VIEW"
            );
            let deferred=detail.tabs.iter().any(|tab|tab.kind=="lazy_script");
            let script = detail
                .tabs
                .iter()
                .find(|tab| tab.tab_id == "script" && tab.kind != "error")
                .and_then(|tab| tab.text.as_ref())
                .filter(|sql| !sql.trim_start().starts_with("--"));
            let favorite = self
                .favorites
                .iter()
                .find(|item| {
                    item["schema"] == detail.owner
                        && item["object_type"] == detail.object_type
                        && item["object_name"] == detail.name
                })
                .and_then(|item| item["id"].as_str())
                .map(str::to_owned);

            let compact = ui.available_height() < ui.spacing().interact_size.y * 16.
                || ui.available_width() < ui.spacing().text_edit_width * 2.;
            let actions = |app: &mut Self, ui: &mut egui::Ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Favorite folder");
                    ui.add(
                        theme::text_field(&mut app.workspace.sb_favorite_folder)
                            .hint_text("Folder name")
                            .desired_width(140.),
                    );
                    if let Some(id) = &favorite
                        && ui
                            .add_enabled(
                                !app.workspace.sb_favorite_folder.trim().is_empty(),
                                egui::Button::new("Move favorite"),
                            )
                            .clicked()
                    {
                        let result = app
                            .store
                            .move_favorite(id, app.workspace.sb_favorite_folder.trim())
                            .and_then(|()| app.store.list_favorites());
                        match result {
                            Ok(items) => app.favorites = items,
                            Err(error) => {
                                app.workspace.status_text = format!("Move favorite: {error}")
                            }
                        }
                    }
                    if !compact {
                        rhs_filter(ui, &mut app.workspace.sb_rhs_grid_filter);
                    }
                    if let Some(page) = schema_privileges::page(&detail.object_type)
                        && ui.button("View/Edit Privileges…").clicked()
                    {
                        app.sb_prefs.set_rhs_tab_visible(page, true);
                        app.workspace.sb_active_tab = page.into();
                    }
                });

                ui.horizontal_wrapped(|ui| {
                    if database_wide(&detail.object_type) {
                        ui.strong(format!("{} ({})", detail.name,detail.object_type));
                    } else {
                        ui.strong(format!("{}.{} ({})", detail.owner, detail.name, detail.object_type));
                    }
                    if voad_icons::icon_text_btn(
                        ui,
                        schema_browser_prefs::icon_refresh_rhs(),
                        "Refresh RHS",
                        false,
                    )
                    .clicked()
                    {
                        app.refresh_sb_rhs_only(ctx);
                    }
                    if ui
                        .add_enabled(
                            favorite.is_some()
                                || !app.workspace.sb_favorite_folder.trim().is_empty(),
                            egui::Button::new(if favorite.is_some() {
                                "Remove Favorite"
                            } else {
                                "Add Favorite"
                            }),
                        )
                        .clicked()
                    {
                        let result = if let Some(id) = &favorite {
                            app.store.delete_favorite(id)
                        } else {
                            app.store
                                .add_favorite(
                                    app.workspace.sb_favorite_folder.trim(),
                                    &detail.owner,
                                    &detail.object_type,
                                    &detail.name,
                                )
                                .map(|_| ())
                        };
                        match result.and_then(|()| app.store.list_favorites()) {
                            Ok(items) => app.favorites = items,
                            Err(error) => {
                                app.workspace.status_text = format!("Favorites error: {error}")
                            }
                        }
                    }
                    if selectable && ui.button("Select * in Editor")
                        .clicked()
                    {
                        app.workspace
                            .open_editor("Editor", format!("SELECT * FROM {qualified};"));
                    }
                    if ui
                        .add_enabled(script.is_some() || (deferred && !app.workspace.sb_show_ddl), egui::Button::new("Send Script to Editor"))
                        .clicked()
                    {
                        if let Some(sql)=script {
                            app.workspace.open_editor("Editor", sql.clone());
                        }else{
                            app.workspace.sb_show_ddl=true;
                        }
                    }
                    if ui.button("Describe").clicked() {
                        app.workspace.sb_describe_tab = detail.active_tab.clone();
                        app.workspace.sb_describe = true;
                    }
                    if detail.object_type=="CONSTRAINT" {
                        for verb in ["ENABLE", "DISABLE"] {
                            let writable = !readonly && !app.workspace.busy && app.workspace.sb_confirmation.is_none();
                            let sql = constraint_state(&detail,verb=="ENABLE");
                            if ui.add_enabled(writable && sql.is_some(), egui::Button::new(verb)).clicked()
                                && let Some(sql)=sql {
                                app.workspace.sb_confirmation=Some((sql,qualified.clone()));
                            }
                        }
                    }
                    app.manage_button(ui,false);
                    if rename_supported(&detail.object_type) && ui.add_enabled(!readonly && !app.workspace.busy && app.workspace.sb_confirmation.is_none(),egui::Button::new("Rename…")).clicked(){
                        app.workspace.sb_rename=Some(detail.name.clone());
                    }
                    if let Some(drop) = browser_drop(&detail.owner,&detail.object_type,&detail.name)
                        && ui
                            .add_enabled(!readonly, theme::destructive_button(ui, "Drop"))
                            .clicked()
                    {
                        app.workspace.sb_confirmation = Some((drop, qualified.clone()));
                    }
                    if is_table && ui
                        .add_enabled(
                            !readonly,
                            theme::destructive_button(ui, "Truncate"),
                        )
                        .clicked()
                    {
                        app.workspace.sb_confirmation =
                            Some((format!("TRUNCATE TABLE {qualified}"), qualified.clone()));
                    }
                });
            };
            if compact {
                ui.horizontal(|ui| {
                    ui.menu_button("Actions", |ui| {
                        ui.set_width(ui.spacing().text_edit_width);
                        actions(self, ui);
                    })
                    .response
                    .on_hover_text(&qualified);
                    ui.horizontal_wrapped(|ui| {
                        rhs_filter(ui, &mut self.workspace.sb_rhs_grid_filter)
                    });
                });
            } else {
                actions(self, ui);
            }

            if let Some(error) = &self.workspace.sb_action_error {
                theme::error_banner(ui, data_error(error));
            }
            if let Some(mut draft) = self.workspace.sb_rename.take() {
                let mut open = true;
                let mut keep = true;
                crate::native_ui::design::window(format!("Rename {qualified}"))
                    .id(ui.scope_id().with("rename"))
                    .open(&mut open)
                    .show(ctx, |ui| {
                        ui.label("New name (case sensitive)");
                        ui.add(theme::text_field(&mut draft));
                        let sql = rename_sql(&detail, &draft);
                        if let Some(sql) = &sql {
                            ui.code(sql);
                        } else if draft != detail.name {
                            ui.label("Enter a valid name without quotes or semicolons.");
                        }
                        ui.label(
                            "Oracle DDL can commit pending changes and invalidate dependencies.",
                        );
                        ui.horizontal(|ui| {
                            if ui
                                .add_enabled(
                                    sql.is_some()
                                        && !readonly
                                        && !self.workspace.busy
                                        && self.workspace.sb_confirmation.is_none(),
                                    egui::Button::new("Rename"),
                                )
                                .clicked()
                            {
                                keep = false;
                                self.run_schema_change(
                                    ctx,
                                    &detail,
                                    sql,
                                    None,
                                    Some(draft.clone()),
                                );
                            }
                            if ui.button("Cancel").clicked() {
                                keep = false;
                            }
                        });
                    });
                if open && keep {
                    self.workspace.sb_rename = Some(draft);
                }
            }
            if let Some((sql, title)) = self.workspace.sb_confirmation.clone() {
                let mut open = true;
                crate::native_ui::design::window(format!("Confirm {title}"))
                    .id(ui.scope_id().with("ddl"))
                    .open(&mut open)
                    .show(ctx, |ui| {
                        egui::ScrollArea::vertical().max_height(ctx.content_rect().height()*0.4).show(ui, |ui|{
                            ui.code(&sql);
                        });
                        if sql.starts_with("REVOKE ") && matches!(detail.object_type.as_str(),"TABLE"|"VIEW") {
                            ui.label("This revokes the privilege across the object, including column grants.");
                        }
                        if sql.starts_with("DROP TABLESPACE"){ui.label("Only empty tablespaces can be dropped. Oracle-managed files may be deleted automatically.");}
                        if sql.contains("DBMS_SQLTUNE.DROP_SQL_PROFILE"){ui.label("Dropping a SQL Profile requires Oracle Tuning Pack rights.");}
                        ui.label("Oracle DDL can commit pending changes on this connection.");
                        if ui
                            .add_enabled(
                                !readonly && !self.workspace.busy,
                                egui::Button::new("Confirm"),
                            )
                            .clicked()
                        {
                            self.workspace.sb_confirmation = None;
                            self.run_schema_change(ctx, &detail, Some(sql.clone()), None, None);
                        }
                        if ui.button("Cancel").clicked() {
                            self.workspace.sb_confirmation = None;
                        }
                    });
                if !open {
                    self.workspace.sb_confirmation = None;
                }
            }

            let visible_tabs: Vec<&crate::models::ObjectDetailTab> = detail
                .tabs
                .iter()
                .filter(|t| self.sb_prefs.is_rhs_tab_visible(&t.tab_id))
                .collect();
            if self.workspace.sb_active_tab != "inspection"
                && !visible_tabs
                    .iter()
                    .any(|t| t.tab_id == self.workspace.sb_active_tab)
                && let Some(first) = visible_tabs.first()
            {
                self.workspace.sb_active_tab = first.tab_id.clone();
            }

            let mut entries = visible_tabs
                .iter()
                .map(|tab| (tab.tab_id.as_str(), tab.label.as_str()))
                .collect::<Vec<_>>();
            if let Some(label) = self.workspace.sb_inspection.label {
                entries.push(("inspection", label));
            }
            theme::object_tabs(ui, &entries, &mut self.workspace.sb_active_tab);
            ui.separator();

            self.script_progress(ui);
            if self.workspace.sb_active_tab == "inspection" {
                self.render_schema_inspection(ctx, ui);
            } else if visible_tabs.is_empty() {
                ui.horizontal(|ui| {
                    ui.label("All RHS tabs are hidden by configuration.");
                    if ui.button("Configure RHS Tabs…").clicked() {
                        self.workspace.sb_config_rhs_open = true;
                    }
                });
            } else if self.workspace.sb_active_tab == "data" {
                self.render_schema_data(ctx, ui, &detail, readonly);
            } else if let Some(tab) = visible_tabs
                .iter()
                .find(|tab| tab.tab_id == self.workspace.sb_active_tab)
            {
                if tab.kind == "error"
                    && tab
                        .text
                        .as_deref()
                        .is_some_and(|s| s.contains("ORA-00942") || s.contains("ORA-01031"))
                {
                    ui.label("Check the catalog view and your access to it.");
                }
                if tab.kind == "grid" {
                    if tab.tab_id == "system_privileges" {
                        ui.label(format!("Direct grants to {}", detail.name));
                    }
                    if tab.rows.is_empty() {
                        ui.label(format!("No entries in {} for {}.", tab.label, detail.name));
                    } else if tab.rows.len() >= crate::db::SCHEMA_DETAIL_LIMIT {
                        ui.label(format!("{} entries shown. More may be available.",tab.rows.len()));
                    }
                }
                let can_edit = !readonly && !self.workspace.busy
                    && self.workspace.sb_confirmation.is_none() && self.workspace.sb_manage.is_none() && !self.workspace.sb_batch.locked()
                    && self.active_session().is_some_and(|s| !s.is_sandbox);
                let live_grid = tab.kind == "grid"
                    && matches!(tab.tab_id.as_str(), "grants" | "granted_to" | "role_grants"
                        | "code_role_grants" | "system_privileges" | "object_grants")
                    && self.active_session().is_some_and(|s| !s.is_sandbox);
                let scope = (&self.active_session_id, self.workspace.sb_object_request, &tab.tab_id);
                let draft = self.workspace.sb_privileges.entry(tab.tab_id.clone()).or_default();
                if live_grid
                    && let Some(change) = ui.push_id(scope, |ui| {
                        draft.controls(ui, &detail, &tab.tab_id, can_edit, &self.workspace.sb_objects)
                    }).inner
                {
                    self.workspace.sb_batch.review(change);
                }
                let role_tree = matches!(detail.object_type.as_str(),"USER"|"ROLE") && matches!(tab.tab_id.as_str(),"role_grants"|"granted_to")
                    && tab.columns.iter().any(|c|c.name=="GRANT_DEPTH");
                if role_tree {
                    ui.horizontal_wrapped(|ui| {
                        ui.selectable_value(&mut draft.tree, false, "List");
                        ui.selectable_value(&mut draft.tree, true, "Tree");
                        if !self.workspace.sb_rhs_grid_filter.is_empty() {
                            ui.weak("Filtered roles appear as a list.");
                        }
                    });
                }
                if role_tree && draft.tree && self.workspace.sb_rhs_grid_filter.is_empty() {
                    egui::ScrollArea::both().show(ui, |ui| {
                        ui.push_id(scope,|ui|draft.show_tree(ui,tab,can_edit && self.workspace.sb_confirmation.is_none()));
                    });
                } else if tab.kind == "lazy_grid" {
                    if grid_loading(ui, &tab.label) {
                        self.workspace.cancel_schema_grid(&tab.tab_id);
                    } else {
                        self.request_schema_grid(ctx, &tab.tab_id);
                    }
                } else {
                    let rhs_filter = self.workspace.sb_rhs_grid_filter.clone();
                    egui::ScrollArea::both().show(ui, |ui| {
                        render_filtered_object_detail(
                            ui,
                            tab,
                            &rhs_filter,
                            &mut self.workspace.grid_sorts,
                            |row| {
                                if live_grid && can_edit && self.workspace.sb_confirmation.is_none() {
                                    draft.pick(tab, row);
                                }
                            },
                        )
                    });
                }

            }

            let scope = egui::Id::unique(("schema_window", &self.active_session_id));
            if self.workspace.sb_describe {
                let (open, cancelled) = render_description(
                    ctx,
                    scope.with("describe"),
                    &detail,
                    &mut self.workspace.sb_describe_tab,
                    &mut self.workspace.grid_sorts,
                );
                self.workspace.sb_describe = open;
                if let Some(page) = cancelled {
                    self.workspace.cancel_schema_grid(&page);
                } else if open {
                    self.request_schema_grid(ctx, &self.workspace.sb_describe_tab.clone());
                }
            }

            if deferred
                && (self.workspace.sb_show_ddl
                    || (self.workspace.sb_active_tab == "script"
                        && visible_tabs.iter().any(|tab| tab.tab_id == "script"))
                    || (self.workspace.sb_describe && self.workspace.sb_describe_tab == "script"))
            {
                self.request_schema_script(ctx);
            }

            render_export_dialog(
                ctx,
                scope.with("export"),
                &mut self.workspace.sb_export_file,
                &mut self.workspace.status_text,
            );
        } else if !self.workspace.sb_inspection.label_is_absent() {
            self.render_schema_inspection(ctx, ui);
        } else if let Some(name) = self.workspace.sb_selected_name.clone() {
            let object = browser_object_name(&self.workspace.sb_schema, &self.workspace.sb_object_type, &name);
            if self.workspace.sb_detail_pending.is_some() {
                ui.horizontal_wrapped(|ui| {
                    ui.spinner();
                    ui.strong("Loading details…");
                    if ui.button("Cancel").on_hover_text("Discard this request. An Oracle read already in progress may finish.").clicked() {
                        self.workspace.clear_schema_selection();
                    }
                });
                ui.add(egui::Label::new(object).wrap());
            } else {
                ui.add(egui::Label::new(object).wrap());
                if ui.button("Reload details").clicked() {
                    self.refresh_sb_rhs_only(ctx);
                }
                if let Some(error) = &self.workspace.sb_detail_error {
                    egui::ScrollArea::vertical().show(ui, |ui| theme::error_banner(ui, error));
                }
            }
        } else {
            design::empty(ui, "Object details", "Select a schema object to inspect it.");
        }
    }

    fn render_sb_modals(&mut self, ctx: &egui::Context) {
        // 1. Saved Filters Manager (TFRMOBJECTS bbmLHSFilter)
        if self.workspace.sb_filter_dialog {
            let mut open = true;
            let mut save_prefs = false;
            let mut apply_filter_name: Option<String> = None;
            let mut delete_idx: Option<usize> = None;
            crate::native_ui::design::window("Schema Browser Saved Filters")
                .id(egui::Id::unique("sb-saved-filters-modal"))
                .open(&mut open)
                .collapsible(false)
                .default_width(440.)
                .show(ctx, |ui| {
                    if !self.sb_prefs.saved_filters.is_empty() {
                        ui.strong("Saved Filters");
                        egui::ScrollArea::vertical().max_height(130.).show(ui, |ui| {
                            for (idx, sf) in self.sb_prefs.saved_filters.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    let active = self
                                        .workspace
                                        .sb_active_filter_name
                                        .as_deref()
                                        .is_some_and(|n| n.eq_ignore_ascii_case(&sf.name));
                                    let summary = format!(
                                        "{} (pattern: {:?}{}{})",
                                        sf.name,
                                        sf.pattern,
                                        if sf.invert { ", invert" } else { "" },
                                        if sf.invalid_only { ", invalid-only" } else { "" }
                                    );
                                    if ui.selectable_label(active, summary).clicked() {
                                        self.workspace.sb_filter_draft = sf.clone();
                                    }
                                    if ui.small_button("Apply").clicked() {
                                        apply_filter_name = Some(sf.name.clone());
                                    }
                                    if ui.small_button("Delete").clicked() {
                                        delete_idx = Some(idx);
                                    }
                                });
                            }
                        });
                        ui.separator();
                    }

                    ui.strong("Create / Edit Filter");
                    egui::Grid::new("sb_filter_draft_grid")
                        .spacing([8., 6.])
                        .show(ui, |ui| {
                            ui.label("Filter name:");
                            ui.add(
                                theme::text_field(&mut self.workspace.sb_filter_draft.name)
                                    .desired_width(240.)
                                    .hint_text("e.g. Invalid HR Objects"),
                            );
                            ui.end_row();
                            ui.label("Name pattern:");
                            ui.add(
                                theme::text_field(&mut self.workspace.sb_filter_draft.pattern)
                                    .desired_width(240.)
                                    .hint_text("Substring to match"),
                            );
                            ui.end_row();
                        });
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(
                            &mut self.workspace.sb_filter_draft.case_sensitive,
                            "Case sensitive",
                        );
                        ui.checkbox(&mut self.workspace.sb_filter_draft.invert, "Invert match");
                        ui.checkbox(
                            &mut self.workspace.sb_filter_draft.invalid_only,
                            "Invalid objects only",
                        );
                    });
                    let mut scoped_to_type = self
                        .workspace
                        .sb_filter_draft
                        .object_type
                        .as_deref()
                        .is_some_and(|t| !t.is_empty());
                    if ui
                        .checkbox(
                            &mut scoped_to_type,
                            format!(
                                "Limit to object type ({})",
                                self.workspace.sb_object_type
                            ),
                        )
                        .changed()
                    {
                        self.workspace.sb_filter_draft.object_type =
                            scoped_to_type.then(|| self.workspace.sb_object_type.clone());
                    }

                    ui.add_space(6.);
                    ui.horizontal(|ui| {
                        let name = self.workspace.sb_filter_draft.name.trim().to_owned();
                        if ui
                            .add_enabled(!name.is_empty(), egui::Button::new("Save & Apply"))
                            .clicked()
                        {
                            let mut entry = self.workspace.sb_filter_draft.clone();
                            entry.name = name.clone();
                            if let Some(existing) = self
                                .sb_prefs
                                .saved_filters
                                .iter_mut()
                                .find(|f| f.name.eq_ignore_ascii_case(&name))
                            {
                                *existing = entry;
                            } else {
                                self.sb_prefs.saved_filters.push(entry);
                            }
                            apply_filter_name = Some(name);
                            save_prefs = true;
                        }
                        if ui.button("Clear Active Filter").clicked() {
                            self.workspace.sb_active_filter_name = None;
                        }
                    });
                });

            if let Some(idx) = delete_idx
                && idx < self.sb_prefs.saved_filters.len()
            {
                let removed = self.sb_prefs.saved_filters.remove(idx);
                if self
                    .workspace
                    .sb_active_filter_name
                    .as_deref()
                    .is_some_and(|n| n.eq_ignore_ascii_case(&removed.name))
                {
                    self.workspace.sb_active_filter_name = None;
                }
                save_prefs = true;
            }
            if let Some(name) = apply_filter_name {
                self.workspace.sb_active_filter_name = Some(name.clone());
                if let Some(sf) = self
                    .sb_prefs
                    .saved_filters
                    .iter()
                    .find(|f| f.name.eq_ignore_ascii_case(&name))
                    && let Some(ot) = sf.object_type.clone()
                    && !ot.is_empty()
                    && ot != self.workspace.sb_object_type
                {
                    self.select_sb_object_type(ctx, ot);
                }
            }
            if save_prefs {
                self.save_sb_prefs();
            }
            if !open {
                self.workspace.sb_filter_dialog = false;
            }
        }

        // 2. Configure LHS Object Types (TFRMOBJECTS bbConfigureLHSObjectTypes)
        if self.workspace.sb_config_lhs_open {
            let mut open = true;
            let mut changed = false;
            crate::native_ui::design::window("Configure LHS Object Types")
                .id(egui::Id::unique("sb-config-lhs-modal"))
                .open(&mut open)
                .collapsible(false)
                .default_width(360.)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        if ui.button("Show All 55").clicked() {
                            self.sb_prefs.hidden_object_types.clear();
                            changed = true;
                        }
                    });
                    ui.separator();
                    let visible_count = self.visible_object_types().len();
                    egui::ScrollArea::vertical().max_height(300.).show(ui, |ui| {
                        for &t in ALL_55_OBJECT_TYPES {
                            let mut visible = self.sb_prefs.is_object_type_visible(t);
                            let can_toggle = !visible || visible_count > 1;
                            if ui
                                .add_enabled(can_toggle, egui::Checkbox::new(&mut visible, t))
                                .changed()
                            {
                                self.sb_prefs.set_object_type_visible(t, visible);
                                changed = true;
                            }
                        }
                    });
                });
            if changed {
                self.save_sb_prefs();
            }
            if !open {
                self.workspace.sb_config_lhs_open = false;
            }
        }

        // 3. Configure RHS Tabs (TFRMOBJECTS bbConfigureRHSTabs)
        if self.workspace.sb_config_rhs_open {
            let mut open = true;
            let mut changed = false;
            crate::native_ui::design::window("Configure RHS Tabs")
                .id(egui::Id::unique("sb-config-rhs-modal"))
                .open(&mut open)
                .collapsible(false)
                .default_width(340.)
                .show(ctx, |ui| {
                    if ui.button("Show All Tabs").clicked() {
                        self.sb_prefs.hidden_rhs_tabs.clear();
                        changed = true;
                    }
                    ui.separator();
                    let mut entries: Vec<(String, String)> = COMMON_RHS_TABS
                        .iter()
                        .map(|(id, label)| ((*id).to_owned(), (*label).to_owned()))
                        .collect();
                    if let Some(detail) = &self.workspace.sb_detail {
                        for tab in &detail.tabs {
                            if !entries
                                .iter()
                                .any(|(id, _)| id.eq_ignore_ascii_case(&tab.tab_id))
                            {
                                entries.push((tab.tab_id.clone(), tab.label.clone()));
                            }
                        }
                    }
                    egui::ScrollArea::vertical().max_height(280.).show(ui, |ui| {
                        for (id, label) in &entries {
                            let mut visible = self.sb_prefs.is_rhs_tab_visible(id);
                            if ui.checkbox(&mut visible, label).changed() {
                                self.sb_prefs.set_rhs_tab_visible(id, visible);
                                changed = true;
                            }
                        }
                    });
                });
            if changed {
                self.save_sb_prefs();
            }
            if !open {
                self.workspace.sb_config_rhs_open = false;
            }
        }

        // 4. Schema Browser Icon Legend (TFRMOBJECTS bbIconLegend)
        if self.workspace.sb_legend_open {
            let mut open = true;
            crate::native_ui::design::window("Schema Browser Icon Legend")
                .id(egui::Id::unique("sb-icon-legend-modal"))
                .open(&mut open)
                .collapsible(false)
                .default_width(360.)
                .show(ctx, |ui| {
                    egui::Grid::new("sb_icon_legend_grid")
                        .spacing([10., 6.])
                        .show(ui, |ui| {
                            for (icon, desc) in [
                                (
                                    schema_browser_prefs::icon_change_session(),
                                    "Change Session for Schema Browser",
                                ),
                                (schema_browser_prefs::icon_back(), "Back (navigation history)"),
                                (
                                    schema_browser_prefs::icon_forward(),
                                    "Forward (navigation history)",
                                ),
                                (
                                    schema_browser_prefs::icon_browse_up(),
                                    "Browse Up (Object -> Type -> Tables)",
                                ),
                                (schema_browser_prefs::icon_refresh_all(), "Refresh All"),
                                (
                                    schema_browser_prefs::icon_refresh_current(),
                                    "Refresh current object type",
                                ),
                                (
                                    schema_browser_prefs::icon_refresh_rhs(),
                                    "Refresh RHS detail / data only",
                                ),
                                (
                                    schema_browser_prefs::icon_clear_filters(),
                                    "Clear all Schema Browser filters",
                                ),
                                (
                                    schema_browser_prefs::icon_options(),
                                    "Browser Style & Display Options",
                                ),
                                (voad_icons::ED_GRID, "Table / Materialized View"),
                                (voad_icons::EDITOR, "PL/SQL Program Unit / Trigger"),
                                (voad_icons::SESSION_USER, "User / Role / Profile"),
                            ] {
                                ui.add(voad_icons::img(ui, icon, 16.));
                                ui.label(desc);
                                ui.end_row();
                            }
                        });
                    ui.separator();
                    ui.label("Objects marked [INVALID] have STATUS = 'INVALID' in Oracle.");
                });
            if !open {
                self.workspace.sb_legend_open = false;
            }
        }
    }

    fn inspect_schema_object(&mut self, ctx: &egui::Context, label: &'static str, sql: String) {
        let Some(sid) = self.active_session_id.clone() else { return; };
        let request = self.workspace.sb_inspection.start(label, sql.clone());
        self.workspace.sb_active_tab = "inspection".into();
        let (sessions, tx, ctx) = (self.sessions.clone(), self.tx.clone(), ctx.clone());
        self.rt.spawn(async move {
            let result = match sessions.get(&sid).await {
                Ok(live) => live.backend.execute_statement(&sql, crate::db::SCHEMA_DETAIL_LIMIT).await.map_err(|e| format!("{e:#}")),
                Err(error) => Err(format!("{error:#}")),
            };
            let _ = tx.send(AsyncMsg::Workspace(sid, WorkspaceMsg::SchemaInspectionLoaded(request, result)));
            ctx.request_repaint();
        });
    }

    fn render_schema_inspection(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let inspection = &self.workspace.sb_inspection;
        let Some(label) = inspection.label else { return; };
        let running = inspection.running;
        let sql = inspection.sql.clone();
        let mut refresh = false;
        let mut close = false;
        ui.strong(format!("{} — {label}",browser_object_name(&self.workspace.sb_schema,&self.workspace.sb_object_type,self.workspace.sb_selected_name.as_deref().unwrap_or_default())));
        ui.horizontal(|ui| {
            refresh = ui.add_enabled(!running, egui::Button::new("Refresh")).clicked();
            close = ui.button("Close inspection").clicked();
            if running { ui.spinner(); theme::status_label(ui, "Reading object metadata…"); }
        });
        if let Some(result) = &inspection.result {
            match result {
                Ok(grid) => {
                    theme::status_label(ui, &format!("{} row(s) · {} ms · maximum {} rows", grid.rows.len(), grid.elapsed_ms,crate::db::SCHEMA_DETAIL_LIMIT));
                    for warning in &grid.warnings { ui.label(warning); }
                    let columns = grid.columns.iter().map(|column| column.name.clone()).collect::<Vec<_>>();
                    let needle = self.workspace.sb_rhs_grid_filter.trim().to_lowercase();
                    if needle.is_empty() {
                        render_toad_grid(ui, "schema-inspection", &columns, &grid.rows, &mut self.workspace.grid_sorts, None);
                    } else {
                        let rows: Vec<Vec<serde_json::Value>> = grid
                            .rows
                            .iter()
                            .filter(|r| row_matches_filter(r, &needle))
                            .cloned()
                            .collect();
                        render_toad_grid(ui, "schema-inspection", &columns, &rows, &mut self.workspace.grid_sorts, None);
                    }
                }
                Err(error) => { theme::error_banner(ui, format!("{label} — {}.{}: {error}", self.workspace.sb_schema,
                    self.workspace.sb_selected_name.as_deref().unwrap_or_default())); }
            }
        }
        if close {
            self.workspace.sb_inspection.clear();
            self.workspace.sb_active_tab = self.workspace.sb_detail.as_ref().map(|detail| detail.active_tab.clone()).unwrap_or_default();
        } else if refresh {
            self.inspect_schema_object(ctx, label, sql);
        }
    }

    pub(super) fn load_schema_data(&mut self, ctx: &egui::Context) {
        self.workspace.reset_schema_data();
        let Some(sid) = self.active_session_id.clone() else {
            self.workspace.sb_data_error = Some("Connect to load data.".into());
            return;
        };
        let Some(object) = self.workspace.sb_detail.as_ref() else {
            return;
        };
        let owner = object.owner.clone();
        let name = object.name.clone();
        let table = object.object_type == "TABLE";
        let filter = self.workspace.sb_where.trim();
        let mut sql = format!("SELECT * FROM {}", qualified_name(&owner, &name));
        if !filter.is_empty() {
            sql.push_str(&format!(" WHERE ({filter})"));
        }
        let max_rows = self.options.fetch_limit.max(100);
        sql.push_str(if filter.is_empty() {" WHERE "}else{" AND "});
        sql.push_str(&format!("ROWNUM <= {max_rows}"));
        let gate = self.workspace.sb_detail_gate.clone();
        let (pending, mut cancelled) = tokio::sync::oneshot::channel();
        self.workspace.sb_data_pending = Some(pending);
        let request = self.workspace.sb_data_request;
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let _guard = tokio::select! {
                biased;
                _ = &mut cancelled => return,
                guard = gate.lock() => guard,
            };
            let result = async {
                let live = sessions.get(&sid).await?;
                let query = live.backend.execute_statement(&sql, max_rows).await?;
                let keys = if table {
                    live.backend.primary_key_columns(&owner, &name).await?
                } else {
                    vec![]
                };
                Ok::<_, anyhow::Error>((query, keys))
            }
            .await
            .map_err(|error| data_error(&format!("{error:#}")).to_owned());
            let _ = tx.send(AsyncMsg::Workspace(
                sid,
                WorkspaceMsg::TableDataLoaded(request, result),
            ));
            ctx.request_repaint();
        });
    }

    fn render_schema_data(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        object: &ObjectDetailResponse,
        readonly: bool,
    ) {
        let mut refresh = false;
        let mut edit = None;
        ui.horizontal_wrapped(|ui| {
            ui.label("WHERE");
            let width = (ui.available_width() - ui.spacing().interact_size.y * 10.)
                .clamp(ui.spacing().interact_size.y * 3., ui.spacing().text_edit_width);
            let filter = ui.add(theme::text_field(&mut self.workspace.sb_where).desired_width(width));
            refresh = ui.button("Refresh").clicked()
                || (filter.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)));
            if (!self.workspace.sb_where.is_empty() || !self.workspace.sb_rhs_grid_filter.is_empty())
                && ui.button("Clear Filter").clicked()
            {
                self.workspace.sb_where.clear();
                self.workspace.sb_rhs_grid_filter.clear();
                refresh = true;
            }
            let mut limit = self.options.fetch_limit.max(100);
            data_limit(ui, &mut limit);
            if limit != self.options.fetch_limit {
                self.options.fetch_limit = limit;
                refresh = true;
            }
            if object.object_type != "TABLE" {
                return;
            }
            let has_keys = self
                .workspace
                .sb_table_data
                .as_ref()
                .is_some_and(|(_, keys)| !keys.is_empty());
            let writable = !readonly
                && object.object_type == "TABLE"
                && self.workspace.sb_table_data.is_some();
            for (label, action) in [
                ("Insert Row", "insert"),
                ("Update Row", "update"),
                ("Delete Row", "delete"),
            ] {
                let available = writable
                    && (action == "insert" || (has_keys && self.workspace.sb_row.is_some()));
                if ui
                    .add_enabled(available, egui::Button::new(label))
                    .clicked()
                {
                    edit = Some(action);
                }
            }
        });
        if refresh || (self.workspace.sb_table_data.is_none()
            && self.workspace.sb_data_pending.is_none() && self.workspace.sb_data_error.is_none()) {
            self.load_schema_data(ctx);
        }
        if self.workspace.sb_data_pending.is_some() {
            ui.horizontal_wrapped(|ui| {
                ui.spinner();
                ui.label("Loading data…");
                if ui.button("Cancel").on_hover_text("Ignore this result. An active Oracle read may finish.").clicked() {
                    self.workspace.reset_schema_data();
                    self.workspace.sb_data_error = Some("Load cancelled. Select Refresh to retry.".into());
                }
            });
        } else if let Some(error) = &self.workspace.sb_data_error {
            egui::ScrollArea::vertical().show(ui, |ui| theme::error_banner(ui, error));
        }
        if let Some((query, keys)) = self.workspace.sb_table_data.as_ref() {
            let columns: Vec<_> = query
                .columns
                .iter()
                .map(|column| column.name.clone())
                .collect();
            let needle = self.workspace.sb_rhs_grid_filter.trim().to_lowercase();
            let mapped_rows: Vec<(usize, &Vec<serde_json::Value>)> = query
                .rows
                .iter()
                .enumerate()
                .filter(|(_, row)| row_matches_filter(row, &needle))
                .collect();
            let display_rows: Vec<Vec<serde_json::Value>> =
                mapped_rows.iter().map(|(_, r)| (*r).clone()).collect();
            let selected_display_row = self.workspace.sb_row.and_then(|orig_idx| {
                mapped_rows
                    .iter()
                    .position(|(idx, _)| *idx == orig_idx)
            });

            let mut target = format!("{}.{}", object.owner, object.name);
            ui.horizontal(|ui| {
                if needle.is_empty() {
                    ui.label(format!("{} row(s)", query.rows.len()));
                } else {
                    ui.label(format!(
                        "{} / {} row(s) matching RHS filter",
                        display_rows.len(),
                        query.rows.len()
                    ));
                }
                render_export_buttons(
                    ui,
                    &columns,
                    &display_rows,
                    &mut target,
                    &mut self.workspace.sb_export_file,
                );
            });
            egui::ScrollArea::both().show(ui, |ui| {
                if let Some(display_idx) = render_toad_grid(
                    ui,
                    "schema_data_rows",
                    &columns,
                    &display_rows,
                    &mut self.workspace.grid_sorts,
                    selected_display_row,
                ) && let Some((orig_idx, _)) = mapped_rows.get(display_idx)
                {
                    self.workspace.sb_row = Some(*orig_idx);
                }
            });
            if let Some(action) = edit {
                let row = self
                    .workspace
                    .sb_row
                    .and_then(|index| query.rows.get(index));
                let fields = query
                    .columns
                    .iter()
                    .enumerate()
                    .map(|(index, column)| {
                        let original = if action == "insert" {
                            None
                        } else {
                            row.and_then(|values| values.get(index)).cloned()
                        };
                        let input = original
                            .as_ref()
                            .filter(|value| !value.is_null())
                            .map(json_cell_to_string)
                            .unwrap_or_default();
                        let null = original.as_ref().is_some_and(|value| value.is_null());
                        let numeric = original.as_ref().is_some_and(|value| value.is_number())
                            || ["NUMBER", "FLOAT", "INTEGER", "REAL", "DOUBLE"]
                                .iter()
                                .any(|kind| column.data_type.to_uppercase().contains(kind));
                        RowField {
                            column: column.name.clone(),
                            original,
                            input,
                            selected: action == "update",
                            null,
                            numeric,
                        }
                    })
                    .collect();
                let keys = row
                    .map(|values| {
                        keys.iter()
                            .filter_map(|key| {
                                Some((key.clone(), column_value(&columns, values, key)?.clone()))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                self.workspace.sb_row_edit = Some(RowEdit {
                    action,
                    keys,
                    fields,
                });
            }
        }
        if let Some(mut draft) = self.workspace.sb_row_edit.take() {
            let mut open = true;
            let mut apply = false;
            crate::native_ui::design::window(format!("{} row in {}", draft.action, object.name))
                .id(egui::Id::unique(("schema_edit", &self.active_session_id)))
                .open(&mut open)
                .show(ctx, |ui| {
                    if draft.action == "delete" {
                        ui.label("Delete the selected row?");
                    } else {
                        egui::ScrollArea::vertical()
                            .max_height(420.0)
                            .show(ui, |ui| {
                                for field in &mut draft.fields {
                                    ui.horizontal(|ui| {
                                        ui.checkbox(&mut field.selected, &field.column);
                                        ui.add_enabled_ui(field.selected, |ui| {
                                            ui.checkbox(&mut field.null, "NULL");
                                            ui.add_enabled(
                                                !field.null,
                                                theme::text_field(&mut field.input),
                                            );
                                        });
                                    });
                                }
                            });
                    }
                    apply = ui.button("Apply").clicked();
                });
            if apply {
                match draft.values() {
                    Ok(values) if !values.is_empty() || draft.action == "delete" => {
                        self.run_schema_change(
                            ctx,
                            object,
                            None,
                            Some((draft.action, draft.keys, values)),None,
                        );
                    }
                    Ok(_) => {
                        self.workspace.status_text = "Supply at least one changed value.".into();
                        self.workspace.sb_row_edit = Some(draft);
                    }
                    Err(error) => {
                        self.workspace.status_text = error.to_string();
                        self.workspace.sb_row_edit = Some(draft);
                    }
                }
            } else if open {
                self.workspace.sb_row_edit = Some(draft);
            }
        }
    }

    pub(super) fn run_schema_change(
        &mut self,
        ctx: &egui::Context,
        object: &ObjectDetailResponse,
        ddl: Option<String>,
        edit: Option<(&'static str, RowValues, RowValues)>,
        renamed:Option<String>,
    ) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        let owner = object.owner.clone();
        let name = object.name.clone();
        let request = self.workspace.sb_object_request;
        self.workspace.sb_action_error=None;
        let dropped = ddl.is_some() && (ddl == browser_drop(&owner,&object.object_type,&name)
            || (name.is_empty() && matches!(object.object_type.as_str(),"JOB"|"JAVA CLASS")));
        let account=matches!(object.object_type.as_str(),"USER"|"ROLE"|"DATABASE LINK");
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.workspace.busy = true;
        self.rt.spawn(async move {
            let result = async {
                let live = sessions.get(&sid).await?;
                if let Some(sql) = ddl {
                    let execution=live.backend.execute_statement(&sql,1);
                    if account && sql.contains(" IDENTIFIED BY ") {
                        // A trace-enabled statement cache may otherwise log the full SQL.
                        use tracing::instrument::WithSubscriber;
                        return execution.with_subscriber(tracing::subscriber::NoSubscriber::default()).await
                            .map(|reply|reply.message).map_err(|e|anyhow::anyhow!("{}",schema_manage::account_error(&e.to_string())));
                    }
                    return Ok(execution.await?.message);
                }
                let (action, keys, values) =
                    edit.ok_or_else(|| anyhow::anyhow!("No row action selected"))?;
                live.backend
                    .edit_table_row(&owner, &name, action, &keys, &values)
                    .await
            }
            .await
            .map_err(|error| error.to_string());
            let _ = tx.send(AsyncMsg::Workspace(
                sid,
                WorkspaceMsg::SchemaChangeDone(request, dropped, renamed,result),
            ));
            ctx.request_repaint();
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn render_sb_object_row(
    ui: &mut egui::Ui,
    object: &SchemaObjectSummary,
    workspace: &ConnectionWorkspace,
    writable: bool,
    show_icons: bool,
    show_hints: bool,
    clicked: &mut Option<(String, String, String)>,
    action: &mut Option<BrowserAction>,
) {
    let label = if object.status.eq_ignore_ascii_case("INVALID") {
        format!("{} [INVALID]", object.name)
    } else {
        object.name.clone()
    };
    let selected = workspace.sb_selected_name.as_deref() == Some(object.name.as_str())
        && (database_wide(&object.object_type) || workspace.sb_schema == object.owner)
        && workspace.sb_object_type == object.object_type;
    let response = ui
        .horizontal(|ui| {
            if show_icons {
                ui.add(voad_icons::img(ui, object_type_icon(&object.object_type), 13.));
            }
            let btn = ui.add_sized([ui.available_width(),theme::CONTROL_HEIGHT],egui::Button::selectable(selected, &label).truncate().right_text(""));
            if show_hints {
                let hint = if object.last_ddl.is_empty() {
                    format!(
                        "{}.{} ({}) · Status: {}",
                        object.owner, object.name, object.object_type, object.status
                    )
                } else {
                    format!(
                        "{}.{} ({}) · Status: {} · Last DDL: {}",
                        object.owner,
                        object.name,
                        object.object_type,
                        object.status,
                        object.last_ddl
                    )
                };
                btn.on_hover_text(hint)
            } else {
                btn
            }
        })
        .inner;
    let object_action =
        schema_object_menu(&response, (&object.owner, &object.object_type, &object.name), writable);
    if response.clicked() || object_action.is_some() {
        *clicked = Some((
            object.owner.clone(),
            object.object_type.clone(),
            object.name.clone(),
        ));
        *action = object_action;
    }
}

#[cfg(test)]
mod inspection_tests {
    use super::*;

    fn sample_summary(owner: &str, kind: &str, name: &str, status: &str) -> SchemaObjectSummary {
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

    #[tokio::test]
    #[ignore = "Requires the disposable XE user.sql fixture"]
    async fn oracle_schema_user_privileges_and_refresh() -> anyhow::Result<()> {
        let (mut app, ctx) = super::super::tests::make_app();
        let mut request = super::super::tests::oracle_request()?;
        request.read_only = true;
        let mut limited = request.clone();
        limited.user = std::env::var("VOAD_TEST_LIMITED_USER")?;
        limited.password = std::env::var("VOAD_TEST_LIMITED_PASSWORD")?;
        let session = app.sessions.connect(request).await?;
        app.select_connection(Some(session.session_id.clone()), "VOAD_QA");
        app.active_sessions.push(session);
        app.workspace.open_tool(ActiveView::SchemaBrowser);
        app.workspace.sb_schema = "VOAD_QA".into();
        app.workspace.sb_object_type = "USER".into();
        let wait = async |app: &mut VoadApp| {
            tokio::time::timeout(Duration::from_secs(60), async {
                while app.workspace.sb_detail_pending.is_some() {
                    app.poll_async(&ctx);
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            }).await
        };
        app.load_object_detail(&ctx, "VOAD_LIMITED".into());
        wait(&mut app).await?;
        assert_eq!(app.workspace.sb_active_tab, "system_privileges", "{:?}", app.workspace.sb_detail_error);
        let pages = &app.workspace.sb_detail.as_ref().unwrap().tabs;
        assert_eq!(pages.iter().map(|p| p.label.as_str()).collect::<Vec<_>>(),
            ["Info", "Role Grants", "Code Role Grants", "System Privileges", "Object Grants",
             "Column Grants", "Objects", "Quotas", "Resource Groups", "Proxies", "Container Data Restrictions", "Script"]);
        for page in &pages[..11] {
            assert_ne!(page.kind, "error", "{:?}", page.text);
        }
        assert!(pages[1].rows.iter().any(|r| r[0] == "VOAD_READER"));
        assert!(pages[3].rows.iter().any(|r| r[0] == "CREATE SESSION"));
        assert!(!pages[3].rows.iter().any(|r| r[0] == "CREATE VIEW"));
        assert!(pages[4].rows.iter().flatten().any(|v| v == "VOAD_RELEASE_TEST"));
        assert!(pages[5].rows.iter().any(|r| r[1]=="VOAD_RELEASE_TEST" && r[2]=="ID" && r[3]=="UPDATE"));
        assert_eq!(pages[11].kind, "code");
        let script = pages[11].text.as_deref().unwrap();
        assert!(script.contains("VOAD_LIMITED") && !script.contains("BY VALUES"));
        app.workspace.sb_active_tab = "role_grants".into();
        app.refresh_sb_rhs_only(&ctx);
        wait(&mut app).await?;
        assert_eq!(app.workspace.sb_active_tab, "role_grants");
        app.load_object_detail(&ctx, "VOAD_EMPTY".into());
        wait(&mut app).await?;
        let empty = &app.workspace.sb_detail.as_ref().unwrap().tabs[3];
        assert!(empty.kind == "grid" && empty.rows.is_empty() && !empty.columns.is_empty());
        let reader = app.sessions.connect(limited).await?;
        let live = app.sessions.get(&reader.session_id).await?;
        let own = live.backend.get_object_detail("VOAD_QA", "USER", "VOAD_LIMITED").await?;
        assert!(own.tabs[3].rows.iter().any(|r| r[0] == "CREATE SESSION"));
        let denied = live.backend.get_object_detail("VOAD_LIMITED", "USER", "VOAD_QA").await?;
        assert_eq!(denied.tabs[3].kind, "error");
        assert!(denied.tabs[3].text.as_deref().unwrap().contains("ORA-"));
        assert_eq!(denied.tabs[0].kind, "kv");
        assert!(live.backend.get_object_detail("VOAD_QA","USER","VOAD_MISSING").await.is_err());
        Ok(())
    }

    #[tokio::test]
    #[ignore = "Requires the disposable hierarchy.sql and analytic.sql fixtures on XE 21c"]
    async fn oracle_schema_analytic_tabs_and_data() -> anyhow::Result<()> {
        let (mut app, ctx) = super::super::tests::make_app();
        let mut request = super::super::tests::oracle_request()?;
        request.read_only = true;
        let owner = request.user.clone();
        let session = app.sessions.connect(request).await?;
        app.select_connection(Some(session.session_id.clone()), &owner);
        app.active_sessions.push(session);
        app.workspace.open_tool(ActiveView::SchemaBrowser);
        app.workspace.sb_schema = owner;
        let wait = async |app: &mut VoadApp| {
            tokio::time::timeout(Duration::from_secs(40), async {
                while app.workspace.sb_detail_pending.is_some() || app.workspace.sb_data_pending.is_some() {
                    app.poll_async(&ctx);
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            }).await
        };
        app.workspace.sb_object_type = "ATTRIBUTE DIMENSION".into();
        app.load_object_detail(&ctx, "VOAD_GEO_DIM".into());
        wait(&mut app).await?;
        let state = &app.workspace;
        assert_eq!(state.sb_active_tab, "info", "{:?}", state.sb_detail_error);
        let pages = &state.sb_detail.as_ref().unwrap().tabs;
        assert_eq!(pages.iter().map(|p| p.label.as_str()).collect::<Vec<_>>(),
            ["Info", "Uses", "Used By", "Grants", "Script"]);
        assert!(pages[0].kv.iter().any(|(k,v)| k == "COMPILE_STATE" && v == "VALID"), "{:?}", pages[0].kv);
        assert!(pages[1].rows.iter().any(|r| r[1] == "VOAD_GEO"));
        assert!(pages[2].rows.iter().any(|r| r[1] == "VOAD_SALES_AV"));
        assert_eq!(pages[3].kind, "grid");
        assert!(pages[4].text.as_deref().unwrap().contains("CREATE OR REPLACE FORCE ATTRIBUTE DIMENSION"));
        app.workspace.sb_object_type = "ANALYTIC VIEW".into();
        app.load_object_detail(&ctx, "VOAD_SALES_AV".into());
        wait(&mut app).await?;
        let state = &app.workspace;
        assert_eq!(state.sb_active_tab, "columns", "{:?}", state.sb_detail_error);
        let pages = &state.sb_detail.as_ref().unwrap().tabs;
        assert_eq!(pages.iter().map(|p| p.label.as_str()).collect::<Vec<_>>(),
            ["Columns","Data","Uses","Used By","Info","Grants","Script"]);
        assert!(pages[0].rows.iter().any(|r| r[0] == "SALES"), "{:?}", pages[0].text);
        assert!(pages[2].rows.iter().any(|r| r[1] == "VOAD_GEO_HIER"));
        assert_eq!(pages[3].kind, "grid");
        assert!(pages[4].kv.iter().any(|(k,v)| k == "TABLE_NAME" && v == "VOAD_SALES"));
        assert!(pages[5].rows.iter().any(|r| r[0] == "VOAD_LIMITED" && r[2] == "SELECT"));
        assert!(pages[6].text.as_deref().unwrap().contains("CREATE OR REPLACE FORCE ANALYTIC VIEW"));
        assert!(state.sb_table_data.is_none());
        app.workspace.sb_active_tab = "data".into();
        for (filter, count) in [("", 4), ("CITY_ID=10", 1), ("1=0", 0)] {
            app.workspace.sb_where = filter.into();
            app.refresh_sb_rhs_only(&ctx);
            wait(&mut app).await?;
            let Some((rows, keys)) = &app.workspace.sb_table_data else {
                anyhow::bail!("Data failed: {:?}", app.workspace.sb_data_error);
            };
            assert!(keys.is_empty());
            assert_eq!(rows.rows.len(), count);
            let sales = rows.columns.iter().position(|c| c.name == "SALES").unwrap();
            if count == 1 {
                assert_eq!(rows.rows[0][sales].as_f64(), Some(30.));
            }
        }
        Ok(())
    }

    #[tokio::test]
    #[ignore = "Requires the disposable hierarchy.sql fixture on Oracle XE 21c"]
    async fn oracle_schema_hierarchy_data_and_refresh() -> anyhow::Result<()> {
        let (mut app, ctx) = super::super::tests::make_app();
        let mut request = super::super::tests::oracle_request()?;
        request.read_only = true;
        let owner = request.user.clone();
        let mut limited = request.clone();
        limited.user = std::env::var("VOAD_TEST_LIMITED_USER")?;
        limited.password = std::env::var("VOAD_TEST_LIMITED_PASSWORD")?;
        let session = app.sessions.connect(request).await?;
        app.select_connection(Some(session.session_id.clone()), &owner);
        app.active_sessions.push(session);
        app.workspace.open_tool(ActiveView::SchemaBrowser);
        app.workspace.sb_schema = owner.clone();
        app.workspace.sb_object_type = "HIERARCHY".into();
        app.load_object_detail(&ctx, "VOAD_GEO_HIER".into());
        tokio::time::timeout(Duration::from_secs(40), async {
            while app.workspace.sb_detail_pending.is_some() {
                app.poll_async(&ctx);
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }).await?;
        let state = &app.workspace;
        assert_eq!(state.sb_active_tab, "data", "{:?}", state.sb_detail_error);
        let pages = &state.sb_detail.as_ref().unwrap().tabs;
        assert_eq!(pages.iter().map(|p| p.label.as_str()).collect::<Vec<_>>(),
            ["Columns","Data","Uses","Used By","Info","Grants","Script"]);
        for page in pages {
            assert_ne!(page.kind, "error", "{:?}", page.text);
        }
        assert!(pages[0].rows.iter().any(|r| r[0] == "CITY_ID"));
        assert!(pages[2].rows.iter().any(|r| r[1] == "VOAD_GEO_DIM"), "{:?}", pages[2].rows);
        assert!(pages[3].rows.iter().any(|r| r[1] == "VOAD_GEO_VIEW"));
        assert!(pages[4].kv.iter().any(|(_, value)| value == "VOAD_GEO_DIM"));
        assert!(pages[5].rows.iter().any(|r| r[0] == limited.user && r[2] == "SELECT"));
        assert!(pages[6].text.as_deref().unwrap().contains("VOAD_GEO_HIER"), "{:?}", pages[6].text);
        for (filter, count) in [("",4), ("CITY_ID=10",1), ("CITY_ID=99",0), ("BAD_COLUMN=1",-1), ("",4)] {
            app.workspace.sb_where = filter.into();
            if app.workspace.sb_table_data.is_none() && app.workspace.sb_data_error.is_none() {
                let mut frame = ctx.run_ui(egui::RawInput::default(), |ui| app.render_sb_rhs_panel(&ctx, ui));
                frame.textures_delta.clear();
            } else {
                app.refresh_sb_rhs_only(&ctx);
            }
            assert!(app.workspace.sb_table_data.is_none());
            tokio::time::timeout(Duration::from_secs(40), async {
                while app.workspace.sb_data_pending.is_some() {
                    app.poll_async(&ctx);
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            }).await?;
            if count < 0 {
                assert_eq!(app.workspace.sb_data_error.as_deref().unwrap().matches("ORA-00904").count(), 1);
                assert!(app.workspace.sb_table_data.is_none());
            } else {
                let Some((query, keys)) = &app.workspace.sb_table_data else {
                    anyhow::bail!("Data failed: {:?}", app.workspace.sb_data_error);
                };
                assert_eq!(query.rows.len(), count as usize);
                assert!(keys.is_empty());
            }
        }
        let live = app.sessions.get(app.active_session_id.as_deref().unwrap()).await?;
        for (kind, name, value, script) in [
            ("RULE", "VOAD_SB_RULE", "1 = 1", "VOAD_SB_RULE"),
            ("XML SCHEMA", "https://example.invalid/VOAD_QA.xsd", "https://example.invalid/VOAD_QA.xsd", "VOAD_TEXT"),
        ] {
            let detail = live.backend.get_object_detail(&owner, kind, name).await?;
            assert!(detail.tabs[0].kv.iter().any(|(_, v)| v == value), "{:?}", detail.tabs[0].kv);
            assert!(detail.tabs[1].text.as_deref().unwrap().contains(script), "{:?}", detail.tabs[1].text);
        }
        let reader = app.sessions.connect(limited).await?;
        let live = app.sessions.get(&reader.session_id).await?;
        let rows = live.backend.execute_statement("SELECT * FROM VOAD_QA.VOAD_GEO_HIER", 100).await?;
        assert_eq!(rows.rows.len(), 4);
        assert!(live.backend.execute_statement("SELECT * FROM VOAD_QA.VOAD_GEO", 100).await.is_err());
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires disposable VOAD_QA with a disabled VOAD_SINGLE and VOAD_CASE table"]
    async fn oracle_schema_actions_refresh() -> anyhow::Result<()> {
        let (mut app, ctx) = super::super::tests::make_app();
        let mut req = super::super::tests::oracle_request()?;
        req.read_only = false;
        assert_eq!(req.user, "VOAD_QA");
        let info = app.sessions.connect(req).await?;
        app.active_sessions.push(info.clone());
        app.select_connection(Some(info.session_id.clone()), "VOAD_QA");
        let live = app.sessions.get(&info.session_id).await?;
        let db = &live.backend;
        app.workspace.sb_schema = "VOAD_QA".into();
        app.workspace.sb_object_type = "PROGRAM".into();
        let actions =
            super::super::schema_actions::object_actions("VOAD_QA", "PROGRAM", "VOAD_SINGLE");
        for (label, expected) in [("Enable Program", "TRUE"), ("Disable Program", "FALSE")] {
            let sql = actions
                .iter()
                .find_map(|a| match a {
                    super::super::schema_actions::Action::Execute(l, s) if *l == label => Some(s),
                    _ => None,
                })
                .unwrap();
            db.execute_statement(sql, 1).await?;
            let detail = db
                .get_object_detail("VOAD_QA", "PROGRAM", "VOAD_SINGLE")
                .await?;
            assert!(
                detail.tabs[0]
                    .kv
                    .iter()
                    .any(|(k, v)| k == "ENABLED" && v == expected)
            );
        }
        app.workspace.sb_object_type = "TABLE".into();
        for (old, new) in [
            ("VOAD_CASE", "VOAD_CASE_TEMP"),
            ("VOAD_CASE_TEMP", "VOAD_CASE"),
        ] {
            let detail = db.get_object_detail("VOAD_QA", "TABLE", old).await?;
            let sql = rename_sql(&detail, new).unwrap();
            app.run_schema_change(&ctx, &detail, Some(sql), None, Some(new.into()));
            tokio::time::timeout(Duration::from_secs(30), async {
                loop {
                    app.poll_async(&ctx);
                    if !app.workspace.busy && app.workspace.sb_detail_pending.is_none() {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            })
            .await?;
            assert_eq!(
                app.workspace.sb_detail.as_ref().map(|d| d.name.as_str()),
                Some(new),
                "{:?}",
                app.workspace.sb_action_error
            );
            assert!(app.workspace.sb_objects.iter().any(|o| o.name == new));
        }
        Ok(())
    }

    #[tokio::test]
    #[ignore = "Disposable XE with VOAD_FAST_CHECK, VOAD_JOB_SWITCH and VOAD_TEST_QUEUE"]
    async fn oracle_schema_switch_actions() -> anyhow::Result<()> {
        let (app, _) = super::super::tests::make_app();
        let mut req = super::super::tests::oracle_request()?;
        assert_eq!(req.user, "VOAD_QA");
        req.read_only = false;
        let session = app.sessions.connect(req).await?;
        let live = app.sessions.get(&session.session_id).await?;
        let db = &live.backend;
        for (kind, name, label, check, value) in [
            ("INDEX","VOAD_IX","Monitor Usage","SELECT monitoring FROM user_object_usage WHERE index_name='VOAD_IX'","YES"),
            ("INDEX","VOAD_IX","Stop Monitoring","SELECT monitoring FROM user_object_usage WHERE index_name='VOAD_IX'","NO"),
            ("USER","VOAD_RECEIVER","Lock Account","SELECT account_status FROM dba_users WHERE username='VOAD_RECEIVER'","LOCKED"),
            ("USER","VOAD_RECEIVER","Unlock Account","SELECT account_status FROM dba_users WHERE username='VOAD_RECEIVER'","OPEN"),
            ("TYPE","VOAD_BASE2","Compile Body","SELECT status FROM user_objects WHERE object_name='VOAD_BASE2' AND object_type='TYPE BODY'","VALID"),
            ("MATERIALIZED VIEW","VOAD_MV","Refresh Materialized View","SELECT compile_state FROM user_mviews WHERE mview_name='VOAD_MV'","VALID"),
            (
                "SCHEDULER JOB",
                "VOAD_JOB_SWITCH",
                "Enable Job",
                "SELECT enabled FROM user_scheduler_jobs WHERE job_name='VOAD_JOB_SWITCH'",
                "TRUE",
            ),
            (
                "SCHEDULER JOB",
                "VOAD_JOB_SWITCH",
                "Disable Job",
                "SELECT enabled FROM user_scheduler_jobs WHERE job_name='VOAD_JOB_SWITCH'",
                "FALSE",
            ),
            (
                "QUEUE",
                "VOAD_TEST_QUEUE",
                "Start Enqueue",
                "SELECT enqueue_enabled FROM user_queues WHERE name='VOAD_TEST_QUEUE'",
                "YES",
            ),
            (
                "QUEUE",
                "VOAD_TEST_QUEUE",
                "Stop Enqueue",
                "SELECT enqueue_enabled FROM user_queues WHERE name='VOAD_TEST_QUEUE'",
                "NO",
            ),
            (
                "QUEUE",
                "VOAD_TEST_QUEUE",
                "Start Dequeue",
                "SELECT dequeue_enabled FROM user_queues WHERE name='VOAD_TEST_QUEUE'",
                "YES",
            ),
            (
                "QUEUE",
                "VOAD_TEST_QUEUE",
                "Stop Dequeue",
                "SELECT dequeue_enabled FROM user_queues WHERE name='VOAD_TEST_QUEUE'",
                "NO",
            ),
        ] {
            let sql = schema_actions::object_actions("VOAD_QA", kind, name)
                .into_iter()
                .find_map(|a| match a {
                    schema_actions::Action::Execute(l, sql) if l == label => Some(sql),
                    _ => None,
                })
                .unwrap();
            db.execute_statement(&sql, 1).await?;
            assert_eq!(
                db.execute_statement(check, 1).await?.rows[0][0].as_str().unwrap().trim(),
                value,
                "{label}"
            );
        }
        for (kind,name) in [("VIEW","VOAD_VIEW"),("SEQUENCE","VOAD_SEQ"),("SYNONYM","VOAD_FAST_SYN")] {
            let mut detail=db.get_browser_detail("VOAD_QA",kind,name).await?;
            detail.owner="OTHER_OWNER".into();
            let invalid=rename_sql(&detail,"VOAD_TEMP_NAME").unwrap();
            assert!(db.execute_statement(&invalid,1).await.unwrap_err().to_string().contains("ORA-20001"));
            detail.owner="VOAD_QA".into();
            db.execute_statement(&rename_sql(&detail,"VOAD_TEMP_NAME").unwrap(),1).await?;
            let renamed=db.get_browser_detail("VOAD_QA",kind,"VOAD_TEMP_NAME").await?;
            db.execute_statement(&rename_sql(&renamed,name).unwrap(),1).await?;
        }
        for (old, new) in [
            ("VOAD_FAST_CHECK", "VOAD_FAST_RENAMED"),
            ("VOAD_FAST_RENAMED", "VOAD_FAST_CHECK"),
        ] {
            let detail = db.get_browser_detail("VOAD_QA", "CONSTRAINT", old).await?;
            assert_eq!(
                constraint_table(&detail).as_deref(),
                Some(r#""VOAD_QA"."VOAD_RELEASE_TEST""#)
            );
            let sql = rename_sql(&detail, new).unwrap();
            db.execute_statement(&sql, 1).await?;
        }
        let detail = db
            .get_browser_detail("VOAD_QA", "CONSTRAINT", "VOAD_FAST_CHECK")
            .await?;
        for (enable, expected) in [(false, "DISABLED"), (true, "ENABLED")] {
            let sql = constraint_state(&detail, enable).unwrap();
            db.execute_statement(&sql, 1).await?;
            assert_eq!(
                db.execute_statement(
                    "SELECT status FROM user_constraints WHERE constraint_name='VOAD_FAST_CHECK'",
                    1
                )
                .await?
                .rows[0][0],
                expected
            );
        }
        Ok(())
    }

    #[test]
    fn schema_grants_keep_scope_and_reject_ambiguous_names() {
        let mut item = ObjectDetailResponse {
            owner: "Demo".into(),
            name: "T".into(),
            object_type: "TABLE".into(),
            active_tab: "columns".into(),
            tabs: vec![],
        };
        assert_eq!(
            rename_sql(&item, "New T").unwrap(),
            r#"ALTER TABLE "Demo"."T" RENAME TO "New T""#
        );
        for name in ["", "T", "A;", " X", "a\"b"] {
            assert!(rename_sql(&item, name).is_none());
        }
        item.object_type = "ROLE".into();
        assert!(rename_sql(&item, "New T").is_none());
        assert_eq!(browser_object_name("SYS", "ROLE", "Demo"), r#""Demo""#);
        assert_eq!(
            role_change("Demo", "QA", false).unwrap(),
            r#"GRANT "Demo" TO "QA""#
        );
        assert_eq!(
            role_change("Demo", "QA", true).unwrap(),
            r#"REVOKE "Demo" FROM "QA""#
        );
        for name in ["", "  ", "PUBLIC", "Demo", "QA;DROP", "A\n", "X\"", " user"] {
            assert!(role_change("Demo", name, false).is_none());
        }
    }

    #[test]
    fn data_errors_keep_distinct_oracle_codes_and_trace() {
        let detail = "ORA-00904: BAD_COLUMN: invalid identifier\nORA-06512: at line 4";
        assert_eq!(data_error(&format!("ORA-00904: {detail}")), detail);
        assert_eq!(data_error(detail), detail);
        for other in ["ORA-00001: ORA-00013: details", "CODE: CODE: value", "ORA-00904"] {
            assert_eq!(data_error(other), other);
        }
    }

    #[test]
    fn data_limit_moves_with_caption_on_wrap() {
        let ctx = egui::Context::default();
        for dark in [false, true] {
            theme::apply_theme(&ctx, dark);
            for width in [350., 760.] {
                let mut out = ctx.run_ui(egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 150.))),
                    ..Default::default()
                }, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.allocate_space(egui::vec2(288., 26.));
                        data_limit(ui, &mut 500);
                    });
                });
                out.textures_delta.clear();
                let bounds = |label: &str| out.shapes.iter().find_map(|shape| match &shape.shape {
                    egui::Shape::Text(t) if t.galley.text() == label => Some(t.visual_bounding_rect()),
                    _ => None,
                }).unwrap_or_else(|| panic!("Missing {label}"));
                let (caption, value) = (bounds("Limit"), bounds("500"));
                assert!(caption.right() < value.left() && value.right() < width);
                assert!((caption.center().y - value.center().y).abs() < 4.);
            }
        }
    }

    #[test]
    fn rhs_filter_caption_and_value_wrap_together() {
        let ctx = egui::Context::default();
        for dark in [false, true] {
            theme::apply_theme(&ctx, dark);
            for width in [360., 880.] {
                let mut out = ctx.run_ui(egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 140.))),
                    ..Default::default()
                }, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.allocate_space(egui::vec2(240., 24.));
                        rhs_filter(ui, &mut "needle".to_string());
                    });
                });
                out.textures_delta.clear();
                let bounds = |label: &str| out.shapes.iter().find_map(|shape| match &shape.shape {
                    egui::Shape::Text(t) if t.galley.text() == label => Some(t.visual_bounding_rect()),
                    _ => None,
                }).unwrap_or_else(|| panic!("Missing {label}"));
                let field = bounds("needle");
                let caption = bounds("RHS Filter");
                assert!(caption.right() < field.left() && field.right() < width);
                assert!((caption.center().y - field.center().y).abs() < 4.);
                assert!(bounds("×").right() < width);
            }
        }
    }

    #[tokio::test]
    async fn data_read_is_local_and_ignores_late_errors() {
        let (mut app, ctx) = super::super::tests::make_app();
        app.workspace.open_tool(ActiveView::SchemaBrowser);
        app.workspace.sb_detail = Some(Arc::new(ObjectDetailResponse {
            owner: "HR".into(), name: "GEO".into(), object_type: "HIERARCHY".into(),
            active_tab: "data".into(), tabs: vec![],
        }));
        app.load_schema_data(&ctx);
        assert!(app.workspace.sb_data_error.is_some());
        app.active_session_id = Some("qa".into());
        let gate = app.workspace.sb_detail_gate.clone();
        let _blocked = gate.lock().await;
        app.workspace.busy = true;
        app.load_schema_data(&ctx);
        let old = app.workspace.sb_data_request;
        app.load_schema_data(&ctx);
        let current = app.workspace.sb_data_request;
        let fail = |app: &mut VoadApp, id| app.receive_workspace_msg(&ctx, "qa",
            WorkspaceMsg::TableDataLoaded(id, Err("ORA-00942".into())));
        fail(&mut app, old);
        assert!(app.workspace.sb_data_pending.is_some() && app.workspace.sb_data_error.is_none());
        fail(&mut app, current);
        assert_eq!(app.workspace.sb_data_error.as_deref(), Some("ORA-00942"));
        assert!(app.workspace.busy);
        app.load_schema_data(&ctx);
        let last = app.workspace.sb_data_request;
        app.workspace.close(WindowId::Tool(ActiveView::SchemaBrowser));
        fail(&mut app, last);
        assert!(app.workspace.sb_data_pending.is_none() && app.workspace.sb_data_error.is_none());
    }

    #[tokio::test]
    async fn schema_grid_is_scoped_to_selection_page_and_connection() {
        let (mut app, ctx) = super::super::tests::make_app();
        app.active_session_id = Some("qa".into());
        app.workspace.open_tool(ActiveView::SchemaBrowser);
        let gate = app.workspace.sb_detail_gate.clone();
        let _blocked = gate.lock().await;
        let pick = |app: &mut VoadApp, name: &str| {
            app.workspace.clear_schema_selection();
            app.workspace.sb_detail = Some(Arc::new(ObjectDetailResponse {
                name: name.into(),
                owner: "HR".into(),
                object_type: "TABLE".into(),
                active_tab: "constraints".into(),
                tabs: ["constraints", "synonyms"]
                    .into_iter()
                    .map(|id| crate::models::ObjectDetailTab {
                        tab_id: id.into(),
                        label: id.into(),
                        kind: "lazy_grid".into(),
                        columns: vec![],
                        rows: vec![],
                        text: None,
                        kv: vec![],
                    })
                    .collect(),
            }));
            app.request_schema_grid(&ctx, "constraints");
            app.workspace.sb_object_request
        };
        let old = pick(&mut app, "A");
        let now = pick(&mut app, "B");
        app.request_schema_grid(&ctx, "synonyms");
        app.request_schema_grid(&ctx, "constraints");
        let fail = |app: &mut VoadApp, id, sid| {
            app.receive_workspace_msg(
                &ctx,
                sid,
                WorkspaceMsg::SchemaGridLoaded(id, "constraints".into(), Err("ORA-01031".into())),
            )
        };
        fail(&mut app, old, "qa");
        fail(&mut app, now, "another");
        assert_eq!(app.workspace.sb_grid_pending.len(), 2);
        app.workspace.cancel_schema_grid("synonyms");
        fail(&mut app, now, "qa");
        app.workspace
            .finish_schema_grid(now, "synonyms", Err("late".into()));
        let detail = app.workspace.sb_detail.as_ref().unwrap();
        assert!(detail.tabs[0].text.as_ref().unwrap().contains("ORA-01031"));
        assert!(detail.tabs[1].text.as_ref().unwrap().contains("cancelled"));
        assert!(app.workspace.sb_grid_pending.is_empty());
        let last = pick(&mut app, "C");
        app.workspace
            .close(WindowId::Tool(ActiveView::SchemaBrowser));
        fail(&mut app, last, "qa");
        assert!(app.workspace.sb_detail.is_none());
        app.active_session_id = None;
        pick(&mut app, "D");
        assert_eq!(
            app.workspace.sb_detail.as_ref().unwrap().tabs[0].kind,
            "error"
        );
    }

    #[tokio::test]
    #[ignore = "Requires disposable XE with VOAD_FAST_SYN, VOAD_FAST_FK and VOAD_FAST_CHECK"]
    async fn oracle_schema_deferred_grids() -> anyhow::Result<()> {
        let (mut app, ctx) = super::super::tests::make_app();
        let mut req = super::super::tests::oracle_request()?;
        req.read_only = true;
        let owner = req.user.clone();
        let session = app.sessions.connect(req).await?;
        let live = app.sessions.get(&session.session_id).await?;
        app.select_connection(Some(session.session_id.clone()), &owner);
        app.active_sessions.push(session);
        app.workspace.open_tool(ActiveView::SchemaBrowser);
        app.workspace.sb_schema = owner.clone();
        app.workspace.sb_object_type = "TABLE".into();
        let wait = async |app: &mut VoadApp| {
            tokio::time::timeout(Duration::from_secs(60), async {
                while app.workspace.sb_detail_pending.is_some()
                    || !app.workspace.sb_grid_pending.is_empty()
                {
                    app.poll_async(&ctx);
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap()
        };
        let frame = |app: &mut VoadApp| {
            ctx.run_ui(egui::RawInput::default(), |ui| {
                app.render_sb_rhs_panel(&ctx, ui)
            })
            .textures_delta
            .clear();
        };
        let table = "VOAD_RELEASE_TEST";
        app.load_object_detail(&ctx, table.into());
        wait(&mut app).await;
        frame(&mut app);
        assert!(app.workspace.sb_grid_pending.is_empty());
        let expected = [
            ("synonyms", "VOAD_FAST_SYN"),
            ("referential", "VOAD_FAST_FK"),
            ("constraints", "VOAD_FAST_CHECK"),
        ];
        for (id, value) in expected {
            let page = |app: &VoadApp| {
                app.workspace
                    .sb_detail
                    .as_ref()
                    .unwrap()
                    .tabs
                    .iter()
                    .find(|t| t.tab_id == id)
                    .unwrap()
                    .clone()
            };
            assert_eq!(page(&app).kind, "lazy_grid");
            if id == "referential" {
                app.workspace.sb_describe = true;
                app.workspace.sb_describe_tab = id.into();
            } else {
                app.workspace.sb_active_tab = id.into();
            }
            frame(&mut app);
            assert!(app.workspace.sb_grid_pending.contains_key(id));
            app.workspace.sb_active_tab = id.into();
            frame(&mut app);
            assert_eq!(app.workspace.sb_grid_pending.len(), 1);
            wait(&mut app).await;
            app.workspace.sb_describe = false;
            assert!(
                page(&app).rows.iter().flatten().any(|v| v == value),
                "{:?}",
                page(&app)
            );
            frame(&mut app);
            assert!(app.workspace.sb_grid_pending.is_empty());
        }
        app.refresh_sb_rhs_only(&ctx);
        wait(&mut app).await;
        frame(&mut app);
        assert!(app.workspace.sb_grid_pending.contains_key("constraints"));
        wait(&mut app).await;
        let full = live
            .backend
            .get_object_detail(&owner, "TABLE", table)
            .await?;
        for (id, value) in expected {
            let tab = full.tabs.iter().find(|t| t.tab_id == id).unwrap();
            assert!(tab.rows.iter().flatten().any(|v| v == value));
        }
        assert!(
            live.backend
                .get_browser_grid(&owner, "TABLE", table, "data")
                .await
                .is_err()
        );
        Ok(())
    }

    #[tokio::test]
    async fn schema_script_ignores_late_results_after_switch_cancel_and_close() {
        let (mut app, ctx) = super::super::tests::make_app();
        app.active_session_id = Some("qa".into());
        app.workspace.open_tool(ActiveView::SchemaBrowser);
        let gate = app.workspace.sb_detail_gate.clone();
        let _blocked = gate.lock().await;
        let pick = |app: &mut VoadApp, name: &str| {
            app.workspace.clear_schema_selection();
            app.workspace.sb_detail = Some(Arc::new(ObjectDetailResponse {
                name: name.into(),
                owner: "HR".into(),
                object_type: "TABLE".into(),
                active_tab: "script".into(),
                tabs: vec![crate::models::ObjectDetailTab {
                    tab_id: "script".into(),
                    label: "Script".into(),
                    kind: "lazy_script".into(),
                    columns: vec![],
                    rows: vec![],
                    text: None,
                    kv: vec![],
                }],
            }));
            app.workspace.sb_active_tab = "script".into();
            app.workspace.sb_show_ddl = true;
            app.request_schema_script(&ctx);
            let id = app.workspace.sb_script_request;
            app.request_schema_script(&ctx);
            assert_eq!(id, app.workspace.sb_script_request);
            id
        };
        let first = pick(&mut app, "OLD");
        let next = pick(&mut app, "B");
        let deliver = |app: &mut VoadApp, request| {
            app.receive_workspace_msg(
                &ctx,
                "qa",
                WorkspaceMsg::SchemaScriptLoaded(request, Ok("late".into())),
            )
        };
        deliver(&mut app, first);
        assert!(app.workspace.sb_script_pending.is_some());
        app.workspace
            .finish_schema_script(next, Err("ORA-31603".into()));
        deliver(&mut app, next);
        let tab = &app.workspace.sb_detail.as_ref().unwrap().tabs[0];
        assert_eq!(tab.kind, "error");
        assert!(tab.text.as_ref().unwrap().contains("ORA-31603"));
        let last = pick(&mut app, "C");
        app.workspace
            .close(WindowId::Tool(ActiveView::SchemaBrowser));
        deliver(&mut app, last);
        assert!(app.workspace.sb_detail.is_none());
        assert_eq!(app.workspace.editor_tabs.len(), 1);
        app.active_session_id = None;
        pick(&mut app, "D");
        assert_eq!(
            app.workspace.sb_detail.as_ref().unwrap().tabs[0].kind,
            "error"
        );
    }

    #[tokio::test]
    #[ignore = "Requires the VOAD_QA disposable XE v1.4.37 fixture"]
    async fn oracle_schema_lazy_script_roundtrip() -> anyhow::Result<()> {
        let (mut app, ctx) = super::super::tests::make_app();
        let mut req = super::super::tests::oracle_request()?;
        req.read_only = true;
        let owner = req.user.clone();
        let session = app.sessions.connect(req).await?;
        let live = app.sessions.get(&session.session_id).await?;
        app.select_connection(Some(session.session_id.clone()), &owner);
        app.active_sessions.push(session);
        app.workspace.open_tool(ActiveView::SchemaBrowser);
        app.workspace.sb_schema = owner.clone();
        let wait = async |app: &mut VoadApp| {
            tokio::time::timeout(Duration::from_secs(60), async {
                while app.workspace.sb_detail_pending.is_some()
                    || app.workspace.sb_script_pending.is_some()
                {
                    app.poll_async(&ctx);
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap()
        };
        let frame = |app: &mut VoadApp| {
            ctx.run_ui(egui::RawInput::default(), |ui| {
                app.render_sb_rhs_panel(&ctx, ui)
            })
            .textures_delta
            .clear();
        };
        for (kind, name) in [
            ("TABLE", "VOAD_RELEASE_TEST"),
            ("VIEW", "VOAD_VIEW"),
            ("MATERIALIZED VIEW", "VOAD_MV"),
            ("INDEX", "VOAD_IX"),
        ] {
            app.workspace.sb_object_type = kind.into();
            app.load_object_detail(&ctx, name.into());
            wait(&mut app).await;
            frame(&mut app);
            let detail = app.workspace.sb_detail.as_ref().unwrap();
            assert!(
                detail
                    .tabs
                    .iter()
                    .any(|t| t.kind == "lazy_script" && t.text.is_none())
            );
            assert!(app.workspace.sb_script_pending.is_none());
            if kind == "VIEW" {
                app.workspace.sb_describe = true;
                app.workspace.sb_describe_tab = "script".into();
            } else {
                app.workspace.sb_active_tab = "script".into();
            }
            frame(&mut app);
            assert!(app.workspace.sb_script_pending.is_some());
            wait(&mut app).await;
            let seq = app.workspace.sb_script_request;
            frame(&mut app);
            assert_eq!(seq, app.workspace.sb_script_request);
            let script = app
                .workspace
                .sb_detail
                .as_ref()
                .unwrap()
                .tabs
                .iter()
                .find(|t| t.tab_id == "script")
                .unwrap();
            assert_eq!(script.kind, "code", "{kind} {:?}", script.text);
            assert!(script.text.as_ref().unwrap().contains(name));
            assert_eq!(app.workspace.editor_tabs.len(), 1);
        }
        app.refresh_sb_rhs_only(&ctx);
        wait(&mut app).await;
        frame(&mut app);
        assert!(app.workspace.sb_script_pending.is_some());
        wait(&mut app).await;
        app.sb_prefs.show_rhs = false;
        app.handle_sb_object_click(
            &ctx,
            owner.clone(),
            "TABLE".into(),
            "VOAD_RELEASE_TEST".into(),
            Some(BrowserAction::Ddl),
        );
        wait(&mut app).await;
        ctx.run_ui(egui::RawInput::default(), |ui| {
            app.render_schema_browser(&ctx, ui)
        })
        .textures_delta
        .clear();
        wait(&mut app).await;
        assert_eq!(app.workspace.editor_tabs.len(), 2);
        assert!(app.workspace.editor_tabs[1].sql.contains("CREATE TABLE"));
        assert!(
            live.backend
                .get_browser_script(&owner, "TABLE", "VOAD_NONEXISTENT")
                .await
                .is_err()
        );
        Ok(())
    }

    #[tokio::test]
    async fn detail_switch_cancel_close_and_retry_keep_the_right_owner() {
        let (mut app, ctx) = super::super::tests::make_app();
        app.active_session_id = Some("qa".into());
        app.workspace.open_tool(ActiveView::SchemaBrowser);
        let gate = app.workspace.sb_detail_gate.clone();
        let _blocked = gate.lock().await;
        let visible = |app: &mut VoadApp, text: &str| {
            let mut frame = ctx.run_ui(egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(280., 170.))),
                ..Default::default()
            }, |ui| app.render_sb_rhs_panel(&ctx, ui));
            frame.textures_delta.clear();
            frame.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t)
                if t.galley.text().contains(text) && s.clip_rect.contains(t.visual_bounding_rect().center())))
        };
        app.load_object_detail(&ctx, "FIRST".into());
        let old = app.workspace.sb_object_request;
        app.load_object_detail(&ctx, "SECOND".into());
        let current = app.workspace.sb_object_request;
        assert!(visible(&mut app, "SECOND"));
        assert!(visible(&mut app, "Cancel"));
        app.workspace.busy = true;
        let failure = |id| WorkspaceMsg::ObjectDetailLoaded(id, Err("ORA-00942".into()));
        app.receive_workspace_msg(&ctx, "qa", failure(old));
        assert!(app.workspace.busy && app.workspace.sb_detail_pending.is_some());
        app.receive_workspace_msg(&ctx, "qa", failure(current));
        assert!(visible(&mut app, "ORA-00942"));
        app.refresh_sb_rhs_only(&ctx);
        assert!(app.workspace.sb_detail_error.is_none());
        let retry = app.workspace.sb_object_request;
        app.workspace.clear_schema_selection();
        app.receive_workspace_msg(&ctx, "qa", failure(retry));
        assert!(app.workspace.sb_detail_error.is_none());
        app.load_object_detail(&ctx, "THIRD".into());
        let last = app.workspace.sb_object_request;
        app.workspace.close(WindowId::Tool(ActiveView::SchemaBrowser));
        app.receive_workspace_msg(&ctx, "qa", failure(last));
        assert!(app.workspace.sb_detail_pending.is_none() && app.workspace.sb_detail_error.is_none());
    }

    #[tokio::test]
    #[ignore = "requires the disposable XE Scheduler fixture VOAD_SB_PROGRAM"]
    async fn oracle_schema_program_pages_and_refresh() -> anyhow::Result<()> {
        let (mut app, ctx) = super::super::tests::make_app();
        let mut request = super::super::tests::oracle_request()?;
        request.read_only = true;
        let owner = request.user.clone();
        let session = app.sessions.connect(request).await?;
        app.select_connection(Some(session.session_id.clone()), &owner);
        app.active_sessions.push(session);
        app.workspace.open_tool(ActiveView::SchemaBrowser);
        app.workspace.sb_schema = owner;
        app.workspace.sb_object_type = "PROGRAM".into();
        app.load_object_detail(&ctx, "VOAD_SB_PROGRAM".into());
        for active in ["info", "jobs"] {
            if active == "jobs" {
                app.workspace.sb_active_tab = active.into();
                app.refresh_sb_rhs_only(&ctx);
            }
            tokio::time::timeout(Duration::from_secs(60), async {
                while app.workspace.sb_detail_pending.is_some() {
                    app.poll_async(&ctx);
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            }).await?;
            let state = &app.workspace;
            let detail = state.sb_detail.as_ref().expect("program details");
            assert_eq!(state.sb_active_tab, active);
            let pages = &detail.tabs;
            assert_eq!(pages.iter().map(|p| p.label.as_str()).collect::<Vec<_>>(),
                ["Info", "Arguments", "Jobs", "Grants", "Script"]);
            for page in &pages[1..4] {
                assert_eq!(page.kind, "grid", "{:?}", page.text);
            }
            assert_eq!(pages[1].rows[0][1], "P_INPUT");
            assert_eq!(pages[2].rows[0][1], "VOAD_SB_JOB");
            assert!(pages[3].rows.iter().any(|r| r[0] == "VOAD_LIMITED"));
            assert!(pages[4].text.as_deref().unwrap().contains("VOAD_SB_PROGRAM"), "{:?}", pages[4].text);
        }
        Ok(())
    }

    #[test]
    fn inspection_keeps_error_locally_and_rejects_replaced_or_closed_requests() {
        let mut state = Inspection::default();
        let first = state.start("Columns", "SELECT 1 FROM DUAL".into());
        let second = state.start("Constraints", "SELECT 2 FROM DUAL".into());
        state.receive(first, Err("old response".into()));
        assert!(state.running);
        assert!(state.result.is_none());
        state.receive(second, Err("ORA-00942: table or view does not exist".into()));
        assert!(!state.running);
        assert_eq!(state.label, Some("Constraints"));
        assert!(state.result.as_ref().unwrap().as_ref().unwrap_err().contains("ORA-00942"));
        state.clear();
        state.receive(second, Err("late response".into()));
        assert!(state.label_is_absent());
        assert!(state.result.is_none());
    }

    #[test]
    fn changing_object_clears_inspection_without_modifying_worksheet() {
        let mut workspace = ConnectionWorkspace::new("HR");
        workspace.editor_tabs[0].sql = "SELECT 'keep draft' FROM DUAL".into();
        let first = workspace.sb_inspection.start("Columns", "SELECT 1 FROM DUAL".into());
        workspace.clear_schema_selection();
        workspace.sb_inspection.receive(first, Err("late response".into()));
        assert!(workspace.sb_inspection.result.is_none());
        assert_eq!(workspace.editor_tabs.len(), 1);
        assert_eq!(workspace.editor_tabs[0].sql, "SELECT 'keep draft' FROM DUAL");
        workspace.open_tool(ActiveView::SchemaBrowser);
        let request = workspace.sb_inspection.start("Columns", "SELECT 1 FROM DUAL".into());
        workspace.close(WindowId::Tool(ActiveView::SchemaBrowser));
        workspace.sb_inspection.receive(request, Err("closed response".into()));
        assert!(workspace.sb_inspection.result.is_none());
    }

    #[tokio::test]
    async fn schema_browser_renders_all_four_lhs_styles_and_modals_in_light_and_dark() {
        let (mut app, ctx) = super::super::tests::make_app();
        app.workspace.schemas = vec!["HR".into(), "SCOTT".into()];
        app.workspace.sb_schema = "HR".into();
        app.workspace.sb_object_type = "TABLE".into();
        app.workspace.sb_objects = vec![
            sample_summary("HR", "TABLE", "EMPLOYEES", "VALID"),
            sample_summary("HR", "TABLE", "BROKEN_EMP", "INVALID"),
        ];
        app.workspace.sb_selected_name = Some("EMPLOYEES".into());
        app.workspace.sb_detail = Some(Arc::new(ObjectDetailResponse {
            owner: "HR".into(),
            object_type: "TABLE".into(),
            name: "EMPLOYEES".into(),
            active_tab: "columns".into(),
            tabs: vec![
                crate::models::ObjectDetailTab {
                    tab_id: "columns".into(),
                    label: "Columns".into(),
                    kind: "grid".into(),
                    columns: vec![crate::models::ColumnMeta {
                        name: "COLUMN_NAME".into(),
                        data_type: "VARCHAR2".into(),
                        nullable: false,
                    }],
                    rows: vec![
                        vec![serde_json::json!("EMPLOYEE_ID")],
                        vec![serde_json::json!("LAST_NAME")],
                    ],
                    text: None,
                    kv: vec![],
                },
                crate::models::ObjectDetailTab {
                    tab_id: "script".into(),
                    label: "Script".into(),
                    kind: "code".into(),
                    columns: vec![],
                    rows: vec![],
                    text: Some("CREATE TABLE HR.EMPLOYEES (EMPLOYEE_ID NUMBER);".into()),
                    kv: vec![],
                },
            ],
        }));

        for style in schema_browser_prefs::LhsStyle::ALL {
            app.sb_prefs.lhs_style = style;
            for dark in [false, true] {
                app.options.theme = if dark { "dark".into() } else { "light".into() };
                theme::apply_theme(&ctx, dark);
                for (w, h) in [(1280.0_f32, 800.0_f32), (680.0_f32, 480.0_f32)] {
                    let raw = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::pos2(0.0, 0.0),
                            egui::vec2(w, h),
                        )),
                        ..Default::default()
                    };
                    let mut out = ctx.run_ui(raw, |ui| {
                        let c = ui.ctx().clone();
                        app.render_schema_browser(&c, ui);
                    });
                    assert!(!out.shapes.is_empty());
                    out.textures_delta.clear();
                }
            }
        }

        // Open all 4 Toad Schema Browser modals and verify clean rendering
        app.workspace.sb_filter_dialog = true;
        app.workspace.sb_config_lhs_open = true;
        app.workspace.sb_config_rhs_open = true;
        app.workspace.sb_legend_open = true;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let c = ui.ctx().clone();
            app.render_schema_browser(&c, ui);
        });
        assert!(!out.shapes.is_empty());
        out.textures_delta.clear();
    }

    #[tokio::test]
    async fn schema_browser_nav_saved_filters_f12_rhs_toggle_and_clear_filters() {
        let (mut app, ctx) = super::super::tests::make_app();
        app.workspace.editor_tabs[0].sql = "SELECT 'keep editor' FROM DUAL".into();
        app.workspace.sb_schema = "HR".into();
        app.workspace.sb_object_type = "TABLE".into();
        app.workspace.sb_objects = vec![
            sample_summary("HR", "TABLE", "EMPLOYEES", "VALID"),
            sample_summary("HR", "TABLE", "DEPARTMENTS", "VALID"),
            sample_summary("HR", "TABLE", "BROKEN_EMP", "INVALID"),
        ];

        // Visit TABLE/EMPLOYEES then VIEW/EMP_VIEW, test Back / Forward / Browse Up
        app.workspace.sb_selected_name = Some("EMPLOYEES".into());
        app.record_sb_location();
        app.workspace.sb_object_type = "VIEW".into();
        app.workspace.sb_selected_name = Some("EMP_VIEW".into());
        app.record_sb_location();
        assert!(app.workspace.sb_nav.can_back());
        assert!(!app.workspace.sb_nav.can_forward());

        let prev = app.workspace.sb_nav.go_back().unwrap();
        app.apply_sb_location(&ctx, prev);
        assert_eq!(app.workspace.sb_object_type, "TABLE");
        assert_eq!(app.workspace.sb_selected_name.as_deref(), Some("EMPLOYEES"));
        assert!(app.workspace.sb_nav.can_forward());

        let next = app.workspace.sb_nav.go_forward().unwrap();
        app.apply_sb_location(&ctx, next);
        assert_eq!(app.workspace.sb_object_type, "VIEW");
        assert_eq!(app.workspace.sb_selected_name.as_deref(), Some("EMP_VIEW"));

        // Browse Up from VIEW/EMP_VIEW -> VIEW/None -> TABLE/None
        let up1 = app
            .workspace
            .sb_nav
            .browse_up("HR", "VIEW", Some("EMP_VIEW"))
            .unwrap();
        assert_eq!(up1.object_type, "VIEW");
        assert!(up1.object_name.is_none());
        let up2 = app.workspace.sb_nav.browse_up("HR", "VIEW", None).unwrap();
        assert_eq!(up2.object_type, "TABLE");
        assert!(up2.object_name.is_none());
        assert!(app.workspace.sb_nav.browse_up("HR", "TABLE", None).is_none());

        // Saved filter: invalid-only + substring
        app.workspace.sb_object_type = "TABLE".into();
        app.workspace.sb_objects = vec![
            sample_summary("HR", "TABLE", "EMPLOYEES", "VALID"),
            sample_summary("HR", "TABLE", "DEPARTMENTS", "VALID"),
            sample_summary("HR", "TABLE", "BROKEN_EMP", "INVALID"),
        ];
        app.sb_prefs.saved_filters.push(schema_browser_prefs::SavedSchemaFilter {
            name: "Invalid Emp".into(),
            pattern: "emp".into(),
            case_sensitive: false,
            invert: false,
            invalid_only: true,
            object_type: Some("TABLE".into()),
        });
        app.workspace.sb_active_filter_name = Some("Invalid Emp".into());
        let hits = app.filtered_sb_objects();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "BROKEN_EMP");

        // Refresh RHS preserves LHS list and Editor draft
        app.workspace.sb_selected_name = Some("EMPLOYEES".into());
        app.workspace.sb_active_tab = "script".into();
        app.refresh_sb_rhs_only(&ctx);
        assert_eq!(app.workspace.sb_objects.len(), 3);
        assert_eq!(app.workspace.sb_active_tab, "script");

        // Clear all filters restores all objects and clears WHERE / RHS filter / sorts
        app.workspace.sb_where = "1=1".into();
        app.workspace.sb_rhs_grid_filter = "LAST_NAME".into();
        app.workspace.grid_sorts.insert("schema_data_rows".into(), (0, true));
        app.clear_all_sb_filters(&ctx);
        assert!(app.workspace.sb_filter.is_empty());
        assert!(app.workspace.sb_active_filter_name.is_none());
        assert!(app.workspace.sb_where.is_empty());
        assert!(app.workspace.sb_rhs_grid_filter.is_empty());
        assert!(!app.workspace.grid_sorts.contains_key("schema_data_rows"));
        assert_eq!(app.filtered_sb_objects().len(), 3);

        // Configure LHS Object Types never hides all 55 types (fallback keeps TABLE)
        for &t in ALL_55_OBJECT_TYPES {
            app.sb_prefs.set_object_type_visible(t, false);
        }
        assert_eq!(app.visible_object_types(), vec!["TABLE"]);
        app.sb_prefs.hidden_object_types.clear();
        assert_eq!(app.visible_object_types().len(), ALL_55_OBJECT_TYPES.len());

        // F12 toggles RHS visibility cleanly
        assert!(app.sb_prefs.show_rhs);
        ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::F12,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ui| {
                let c = ui.ctx().clone();
                app.render_schema_browser(&c, ui);
            },
        )
        .textures_delta
        .clear();
        assert!(!app.sb_prefs.show_rhs);

        // Editor draft remains completely untouched throughout all Schema Browser actions
        assert_eq!(app.workspace.editor_tabs[0].sql, "SELECT 'keep editor' FROM DUAL");
    }

    #[tokio::test]
    #[ignore = "requires the disposable VOAD_MENU Oracle XE fixture"]
    async fn oracle_schema_inspection_routes_result_and_error_without_editor_execution() -> Result<()> {
        let (mut app, ctx) = super::super::tests::make_app();
        let mut request = login::blank_login(false);
        request.method = ConnectMethod::Direct;
        request.host = "127.0.0.1".into();
        request.port = std::env::var("VOAD_TEST_ORACLE_PORT").map_or(Ok(11521), |v|v.parse())?;
        request.service_name = "XEPDB1".into();
        request.user = "SYSTEM".into();
        request.password = std::env::var("VOAD_MENU_ORACLE_PASSWORD")?;
        let info = app.sessions.connect(request).await?;
        app.active_sessions.push(info.clone());
        app.select_connection(Some(info.session_id.clone()), "SYSTEM");
        app.workspace.sb_selected_name = Some("AQ$_QUEUES".into());
        let original = app.workspace.editor_tabs[0].sql.clone();
        let sql = super::super::schema_actions::object_actions("SYSTEM", "TABLE", "AQ$_QUEUES")
            .into_iter().find_map(|action| match action {
                super::super::schema_actions::Action::Query("Columns", sql) => Some(sql), _ => None,
            }).unwrap();
        app.inspect_schema_object(&ctx, "Columns", sql);
        app.select_connection(Some("other-workspace".into()), "HR");
        tokio::time::timeout(Duration::from_secs(15), async {
            loop {
                app.poll_async(&ctx);
                if !app.inactive_workspaces[&info.session_id].sb_inspection.running { break; }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        }).await?;
        assert!(app.workspace.sb_inspection.result.is_none());
        app.select_connection(Some(info.session_id.clone()), "SYSTEM");
        let grid = app.workspace.sb_inspection.result.as_ref().unwrap().as_ref().map_err(|e| anyhow::anyhow!("{e}"))?;
        let column = grid.columns.iter().position(|column| column.name == "COLUMN_NAME").unwrap();
        assert!(grid.rows.iter().any(|row| row[column].as_str() == Some("NAME")));
        app.inspect_schema_object(&ctx, "Catalog properties", "SELECT * FROM VOAD_ABSENT_CATALOG_FIXTURE".into());
        tokio::time::timeout(Duration::from_secs(15), async {
            while app.workspace.sb_inspection.running {
                app.poll_async(&ctx);
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        }).await?;
        assert!(app.workspace.sb_inspection.result.as_ref().unwrap().as_ref().unwrap_err().contains("ORA-00942"));
        assert_eq!(app.workspace.editor_tabs.len(), 1);
        assert_eq!(app.workspace.editor_tabs[0].sql, original);
        assert!(app.workspace.editor_tabs[0].last_query.is_none());
        app.sessions.get(&info.session_id).await?.backend.execute_statement("SELECT 1 FROM DUAL", 1).await?;
        app.sessions.disconnect(&info.session_id).await?;
        Ok(())
    }
}
