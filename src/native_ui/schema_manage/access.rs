use super::*;

#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum Mode {
    #[default]
    Profile,
    Password,
    NoPassword,
    External,
    Global,
    Tablespaces,
    Quota,
    Defaults,
    Clone,
    Proxy,
}

#[derive(Default)]
pub(super) struct Access {
    mode: Mode,
    old_password: String,
    password: String,
    repeat: String,
    external_name: String,
    locked: bool,
    expire: bool,
    no_roles: bool,
    require_auth: bool,
    quotas: Vec<(String, i64)>,
    unit: usize,
    space: String,
    temporary: String,
    quota_space: String,
    quota: String,
    unlimited: bool,
    roles: Option<Vec<(String, bool)>>,
    clone_name: String,
    copies: super::copy::Copies,
    proxy: String,
    revoke: bool,
    confirm: bool,
}

impl Dialog {
    pub(super) fn access_init(&mut self, detail: &ObjectDetailResponse) {
        if !matches!(self.kind.as_str(), "USER" | "ROLE")
            || detail.name != self.name
            || detail.object_type != self.kind
        {
            return;
        }
        let a = &mut self.access;
        a.copies = super::copy::Copies::read(detail);
        if self.kind == "ROLE" {
            return;
        }
        for (key, value) in detail.tabs.iter().flat_map(|t| &t.kv) {
            match key.as_str() {
                "PROFILE" => self.values[0] = value.clone(),
                "DEFAULT_TABLESPACE" => a.space = value.clone(),
                "TEMPORARY_TABLESPACE" => a.temporary = value.clone(),
                _ => {}
            }
        }
        if let Some(tab) = detail.tabs.iter().find(|t| t.tab_id == "quotas") {
            a.quotas = tab
                .rows
                .iter()
                .filter_map(|r| {
                    Some((
                        r.first()?.as_str()?.to_owned(),
                        json_cell_to_string(r.get(2)?).parse().ok()?,
                    ))
                })
                .collect();
        }
        if let Some(tab) = detail.tabs.iter().find(|t| {
            t.tab_id == "role_grants"
                && t.kind != "error"
                && t.rows.len() < crate::db::SCHEMA_DETAIL_LIMIT
        }) {
            let depth = tab.columns.iter().position(|c| c.name == "GRANT_DEPTH");
            a.roles = tab
                .rows
                .iter()
                .filter(|r| {
                    depth.is_none_or(|i| r.get(i).is_some_and(|v| json_cell_to_string(v) == "1"))
                })
                .map(|r| {
                    Some((
                        r.first()?.as_str()?.to_string(),
                        r.get(2)?.as_str()? == "YES",
                    ))
                })
                .collect();
        }
    }

    pub(super) fn cloning(&self) -> bool {
        self.access.mode == Mode::Clone
    }
    pub(super) fn clone_plan(&self) -> Option<Vec<String>> {
        if !self.cloning() {
            return None;
        }
        self.access
            .copies
            .plan(&self.access.clone_name, self.sql()?)
    }
    pub(super) fn created_name(&self) -> Option<String> {
        if self.access.mode == Mode::Clone {
            Some(self.access.clone_name.clone())
        } else {
            (self.create && !super::special::implicit(&self.kind)).then(|| self.name.clone())
        }
    }

    pub(super) fn access_sql(&self, reveal: bool) -> Option<String> {
        use Mode::*;
        let user = self.kind == "USER";
        let a = &self.access;
        let create = self.create || a.mode == Clone;
        let name = if a.mode == Clone {
            &a.clone_name
        } else {
            &self.name
        };
        if !valid(name) || drop_object_ddl(&self.kind, &ident(name)).is_none() {
            return None;
        }
        let verb = if create { "CREATE" } else { "ALTER" };
        let prefix = format!("{verb} {} {}", self.kind, ident(name));
        let profile = || {
            self.values
                .first()
                .filter(|v| valid(v))
                .map(|v| format!("PROFILE {}", ident(v)))
        };
        let spaces = || {
            (valid(&a.space) && valid(&a.temporary)).then(|| {
                format!(
                    "DEFAULT TABLESPACE {} TEMPORARY TABLESPACE {}",
                    ident(&a.space),
                    ident(&a.temporary)
                )
            })
        };
        let mut clause = match a.mode {
            Profile if user && create => format!("NO AUTHENTICATION {}", profile()?),
            Profile if user => profile()?,
            Profile if create => return Some(prefix),
            Global if a.confirm => {
                let mut clause = "IDENTIFIED GLOBALLY".to_string();
                if user {
                    if a.external_name.trim().is_empty()
                        || a.external_name.len() > 1000
                        || a.external_name.chars().any(char::is_control)
                    {
                        return None;
                    }
                    clause.push_str(&format!(" AS {}", literal(&a.external_name)));
                    if create {
                        clause.push_str(&format!(" {}", profile()?));
                    }
                }
                clause
            }
            External if a.confirm => {
                let mut clause = String::from("IDENTIFIED EXTERNALLY");
                if user && !a.external_name.is_empty() {
                    if a.external_name.len() > 1000 || a.external_name.chars().any(char::is_control)
                    {
                        return None;
                    }
                    clause.push_str(&format!(" AS {}", literal(&a.external_name)));
                }
                if create && user {
                    clause.push_str(&format!(" {}", profile()?));
                }
                clause
            }
            Password => {
                let pass = &a.password;
                if pass.is_empty()
                    || pass.len() > 30
                    || pass != &a.repeat
                    || pass.chars().any(|c| c.is_control() || c == '"')
                {
                    return None;
                }
                let mut clause = format!(
                    "IDENTIFIED BY \"{}\"",
                    if reveal { pass } else { "********" }
                );
                if !create && user && !a.old_password.is_empty() {
                    if a.old_password.len() > 30
                        || a.old_password.chars().any(|c| c.is_control() || c == '"')
                    {
                        return None;
                    }
                    clause.push_str(&format!(
                        " REPLACE {}",
                        ident(if reveal { &a.old_password } else { "********" })
                    ));
                }
                if create && user {
                    clause.push(' ');
                    clause.push_str(&profile()?);
                }
                clause
            }
            NoPassword if !create && a.confirm => if user {
                "NO AUTHENTICATION"
            } else {
                "NOT IDENTIFIED"
            }
            .into(),
            Tablespaces if user && !create => spaces()?,
            Clone if !user && !self.create && name != &self.name => return Some(prefix),
            Clone if user && !self.create && name != &self.name => {
                format!("NO AUTHENTICATION {} {}", spaces()?, profile()?)
            }
            Quota if user && !create && valid(&a.quota_space) => {
                let limit = if a.unlimited {
                    "UNLIMITED".into()
                } else {
                    format!(
                        "{}{}",
                        a.quota.parse::<u64>().ok()?,
                        ["M", "G", "K", ""].get(a.unit)?
                    )
                };
                format!("QUOTA {limit} ON {}", ident(&a.quota_space))
            }
            Defaults if user && !create => {
                let roles = a.roles.as_ref()?;
                if roles.is_empty() || roles.iter().any(|(r, _)| !valid(r)) {
                    return None;
                }
                let selected = roles
                    .iter()
                    .filter(|(_, on)| *on)
                    .map(|(r, _)| ident(r))
                    .collect::<Vec<_>>();
                format!(
                    "DEFAULT ROLE {}",
                    if selected.is_empty() {
                        "NONE".into()
                    } else {
                        selected.join(", ")
                    }
                )
            }
            Proxy
                if user
                    && !create
                    && valid(&a.proxy)
                    && a.proxy != self.name
                    && drop_object_ddl("USER", &ident(&a.proxy)).is_some() =>
            {
                format!(
                    "{} CONNECT THROUGH {}",
                    if a.revoke { "REVOKE" } else { "GRANT" },
                    ident(&a.proxy)
                )
            }
            _ => return None,
        };
        if user && self.create {
            if !a.space.is_empty() {
                if !valid(&a.space) {
                    return None;
                }
                clause.push_str(&format!(" DEFAULT TABLESPACE {}", ident(&a.space)));
            }
            if !a.temporary.is_empty() {
                if !valid(&a.temporary) {
                    return None;
                }
                clause.push_str(&format!(" TEMPORARY TABLESPACE {}", ident(&a.temporary)));
            }
        }
        if user && a.mode == Password && a.expire {
            clause.push_str(" PASSWORD EXPIRE");
        }
        if user && self.create && a.locked {
            clause.push_str(" ACCOUNT LOCK");
        }
        if user && a.mode == Proxy && !a.revoke {
            if a.no_roles {
                clause.push_str(" WITH NO ROLES");
            }
            if a.require_auth {
                clause.push_str(" AUTHENTICATION REQUIRED");
            }
        }
        Some(format!("{prefix} {clause}"))
    }

    pub(super) fn access_ui(&mut self, ui: &mut egui::Ui) {
        use Mode::*;
        let a = &mut self.access;
        let user = self.kind == "USER";
        if !user && !self.create && a.mode == Profile {
            a.mode = Password;
        }
        let old = a.mode;
        ui.horizontal_wrapped(|ui| {
            if user || self.create {
                ui.selectable_value(
                    &mut a.mode,
                    Profile,
                    if self.create {
                        if user { "Schema only" } else { "No password" }
                    } else {
                        "Profile"
                    },
                );
            }
            ui.selectable_value(&mut a.mode, Password, "Password");
            ui.selectable_value(&mut a.mode, External, "External");
            ui.selectable_value(&mut a.mode, Global, "Global");
            if !self.create {
                ui.selectable_value(&mut a.mode, NoPassword, "Remove authentication");
                if !user {
                    ui.selectable_value(&mut a.mode, Clone, "Clone role");
                }
                if user {
                    for (mode, label) in [
                        (Tablespaces, "Tablespaces"),
                        (Quota, "Quota"),
                        (Defaults, "Default roles"),
                        (Proxy, "Proxy"),
                        (Clone, "Clone settings"),
                    ] {
                        ui.selectable_value(&mut a.mode, mode, label);
                    }
                }
            }
        });
        if a.mode != old {
            a.old_password.clear();
            a.password.clear();
            a.repeat.clear();
            a.confirm = false;
            a.expire = false;
        }
        let field = |ui: &mut egui::Ui, label: &str, value: &mut String| {
            ui.horizontal_wrapped(|ui| {
                ui.label(label);
                ui.add(theme::text_field(value));
            });
        };
        if user && (self.create || matches!(a.mode, Profile | Clone)) {
            field(ui, "Profile", &mut self.values[0]);
        }
        match a.mode {
            Password => {
                if user && !self.create {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Current password (if required)");
                        ui.add(egui::TextEdit::singleline(&mut a.old_password).password(true));
                    });
                }
                for (label, value) in [
                    ("New password", &mut a.password),
                    ("Repeat password", &mut a.repeat),
                ] {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(label);
                        ui.add(egui::TextEdit::singleline(value).password(true));
                    });
                }
                ui.label("Use matching passwords up to 30 bytes without double quotes or control characters.");
                if user {
                    ui.checkbox(&mut a.expire, "Require a new password at next sign-in");
                }
                if user && self.create {
                    ui.label("Grant CREATE SESSION separately to allow sign-in.");
                }
            }
            Global => {
                if user {
                    field(ui, "Directory DN", &mut a.external_name);
                }
                ui.checkbox(
                    &mut a.confirm,
                    "Use global authentication (requires Enterprise User Security)",
                );
            }
            External => {
                if user {
                    field(ui, "External name (optional)", &mut a.external_name);
                }
                ui.checkbox(
                    &mut a.confirm,
                    "Use external authentication configured on the server",
                );
            }
            NoPassword => {
                ui.checkbox(
                    &mut a.confirm,
                    if user {
                        "Disable direct sign-in for this account"
                    } else {
                        "Allow grantees to enable this role without a password"
                    },
                );
            }
            Clone if !user => {
                field(ui, "New role", &mut a.clone_name);
                a.copies.show(ui);
            }
            Tablespaces | Clone => {
                if a.mode == Clone {
                    field(ui, "New schema", &mut a.clone_name);
                    a.copies.show(ui);
                }
                field(ui, "Default tablespace", &mut a.space);
                field(ui, "Temporary tablespace", &mut a.temporary);
            }
            Quota => {
                if !a.quotas.is_empty() {
                    egui::ComboBox::from_id_salt("quota_space")
                        .selected_text("Existing quotas")
                        .show_ui(ui, |ui| {
                            for (space, bytes) in &a.quotas {
                                if ui
                                    .selectable_label(a.quota_space == *space, space)
                                    .clicked()
                                {
                                    a.quota_space.clone_from(space);
                                    a.unlimited = *bytes < 0;
                                    a.unit = if bytes % 1048576 == 0 { 0 } else { 3 };
                                    a.quota = if a.unlimited {
                                        String::new()
                                    } else if a.unit == 0 {
                                        (bytes / 1048576).to_string()
                                    } else {
                                        bytes.to_string()
                                    };
                                }
                            }
                        });
                }
                field(ui, "Tablespace", &mut a.quota_space);
                ui.checkbox(&mut a.unlimited, "Unlimited");
                if !a.unlimited {
                    field(ui, "Limit", &mut a.quota);
                    ui.horizontal(|ui| {
                        for (i, label) in ["MB", "GB", "KB", "Bytes"].iter().enumerate() {
                            ui.selectable_value(&mut a.unit, i, *label);
                        }
                    });
                    ui.label("Enter 0 to remove the quota. Existing data stays in place.");
                }
            }
            Defaults => {
                if let Some(roles) = &mut a.roles
                    && !roles.is_empty()
                {
                    ui.label("Apply replaces the default set. Clear all to make no roles default.");
                    egui::ScrollArea::vertical()
                        .max_height(150.)
                        .show(ui, |ui| {
                            for (role, on) in roles {
                                ui.checkbox(on, role.as_str());
                            }
                        });
                } else {
                    ui.label(
                        "No complete list of direct role grants. Check Role Grants and refresh.",
                    );
                }
            }
            Proxy => {
                field(ui, "Proxy user", &mut a.proxy);
                ui.checkbox(&mut a.revoke, "Revoke proxy access");
                if !a.revoke {
                    ui.checkbox(&mut a.no_roles, "With no roles");
                    ui.checkbox(&mut a.require_auth, "Require client authentication");
                    if !a.require_auth {
                        ui.label("The proxy can connect as this user without their password.");
                    }
                }
            }
            Profile if user && self.create => {
                ui.label("Schema only. This account cannot sign in.");
            }
            _ => {}
        }
        if user && self.create {
            ui.checkbox(&mut a.locked, "Account is locked");
            ui.collapsing("Tablespaces", |ui| {
                field(ui, "Default (optional)", &mut a.space);
                field(ui, "Temporary (optional)", &mut a.temporary);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_validation_and_masking() {
        for kind in ["USER", "ROLE"] {
            let mut form = Dialog::new("TEST", kind, "LOCAL_TEST", true);
            form.access.mode = Mode::Password;
            form.access.password = "Secret_A1".into();
            assert!(form.sql().is_none());
            form.access.repeat = form.access.password.clone();
            assert!(!form.sql().unwrap().contains("Secret_A1"));
            assert!(form.build(true).unwrap().contains("Secret_A1"));
            for invalid in ["", "bad\"", "a\nb", "1234567890123456789012345678901"] {
                form.access.password = invalid.into();
                form.access.repeat = invalid.into();
                assert!(form.build(true).is_none());
            }
            form.create = false;
            form.access.mode = Mode::NoPassword;
            assert!(form.sql().is_none());
            form.access.confirm = true;
            for name in ["DBA", "SYS", "SYSTEM", "C##DEFAULT", "PUBLIC"] {
                form.name = name.into();
                assert!(form.build(true).is_none());
            }
        }
    }

    #[test]
    fn incomplete_grants_and_invalid_quota_cannot_be_applied() {
        let mut f = Dialog::new("TEST", "USER", "CLIENT", false);
        f.access.mode = Mode::Defaults;
        assert!(f.sql().is_none());
        f.access.mode = Mode::Quota;
        f.access.quota_space = "USERS".into();
        f.access.quota = "-1".into();
        assert!(f.sql().is_none());
        f.access.unlimited = true;
        assert_eq!(
            f.sql().unwrap(),
            "ALTER USER \"CLIENT\" QUOTA UNLIMITED ON \"USERS\""
        );
        f.access.mode = Mode::Proxy;
        f.access.proxy = "CLIENT".into();
        assert!(f.sql().is_none());
    }

    #[tokio::test]
    #[ignore = "Disposable VOAD_QA with account management and catalog access"]
    async fn oracle_schema_accounts44() -> anyhow::Result<()> {
        use Mode::*;
        let (app, _) = super::super::super::tests::make_app();
        let mut req = super::super::super::tests::oracle_request()?;
        assert_eq!(req.user, "VOAD_QA");
        req.read_only = false;
        let session = app.sessions.connect(req).await?;
        let live = app.sessions.get(&session.session_id).await?;
        let db = live.backend.as_ref();
        let mut drops = vec![];
        let result=async{
            let mut f=Dialog::new("VOAD_QA","USER","V44_ACCOUNT",true);
            let mut r=Dialog::new("VOAD_QA","ROLE","V44_ROLE",true);
            for form in [&mut f,&mut r]{
                if form.kind=="USER"{form.access.expire=true;form.access.locked=true;form.access.space="USERS".into();form.access.temporary="TEMP".into();}
                form.access.mode=Password;
                form.access.password=format!("Test_9{}a",std::process::id());
                form.access.repeat=form.access.password.clone();
                db.execute_statement(&form.build(true).unwrap(),1).await?;
                drops.push(drop_object_ddl(&form.kind,&ident(&form.name)).unwrap());
                if form.kind=="USER"{
                    let rows=db.execute_statement("SELECT account_status FROM dba_users WHERE username='V44_ACCOUNT'",1).await?.rows;
                    anyhow::ensure!(rows[0][0]=="EXPIRED & LOCKED");
                }
                form.create=false;
                form.access.expire=false;
                form.access.password.push('x');
                form.access.repeat=form.access.password.clone();
                db.execute_statement(&form.build(true).unwrap(),1).await?;
                form.access.mode=External;
                form.access.confirm=true;
                form.access.external_name="CN=V44".into();
                db.execute_statement(&form.sql().unwrap(),1).await?;
                form.access.mode=NoPassword;
                form.access.confirm=true;
                db.execute_statement(&form.sql().unwrap(),1).await?;
            }
            for statement in ["GRANT VOAD_CHILD TO V44_ROLE","GRANT V44_ROLE TO V44_ACCOUNT"]{
                db.execute_statement(statement,1).await?;
            }
            let detail=db.get_browser_detail("VOAD_QA","USER","V44_ACCOUNT").await?;
            f.access_init(&detail);
            anyhow::ensure!(f.access.roles.as_deref()==Some(&[("V44_ROLE".to_string(),true)][..]),"Unexpected direct grants: {:?}",f.access.roles);
            f.access.mode=Defaults;
            f.access.roles.as_mut().unwrap()[0].1=false;
            db.execute_statement(&f.sql().unwrap(),1).await?;
            let rows=db.execute_statement("SELECT default_role FROM dba_role_privs WHERE grantee='V44_ACCOUNT'",1).await?.rows;
            anyhow::ensure!(rows[0][0]=="NO");
            f.access.roles.as_mut().unwrap()[0].1=true;
            db.execute_statement(&f.sql().unwrap(),1).await?;
            f.access.mode=Tablespaces;
            anyhow::ensure!(f.sql().is_some(),"Missing tablespaces");
            db.execute_statement(&f.sql().unwrap(),1).await?;
            f.access.mode=Clone;
            f.access.clone_name="V44_COPY".into();
            db.execute_statement(&f.sql().unwrap(),1).await?;
            drops.push("DROP USER V44_COPY".into());
            let rows=db.execute_statement("SELECT authentication_type FROM dba_users WHERE username='V44_COPY' AND NOT EXISTS (SELECT 1 FROM dba_role_privs WHERE grantee='V44_COPY')",1).await?.rows;
            anyhow::ensure!(rows[0][0]=="NONE");
            f.access.mode=Proxy;
            f.access.proxy="V44_COPY".into();
            f.access.no_roles=true;
            f.access.require_auth=true;
            for revoke in [false,true]{
                f.access.revoke=revoke;
                db.execute_statement(&f.sql().unwrap(),1).await?;
                let rows=db.execute_statement("SELECT client FROM dba_proxies WHERE proxy='V44_COPY' AND client='V44_ACCOUNT'",1).await?.rows;
                anyhow::ensure!(rows.is_empty()==revoke);
            }
            f.access.mode=Quota;
            f.access.quota_space="USERS".into();
            for amount in ["8","0"]{
                f.access.quota=amount.into();
                db.execute_statement(&f.sql().unwrap(),1).await?;
                let rows=db.execute_statement("SELECT max_bytes FROM dba_ts_quotas WHERE username='V44_ACCOUNT' AND tablespace_name='USERS' AND max_bytes=8388608",1).await?.rows;
                anyhow::ensure!(rows.is_empty()==(amount=="0"));
            }
            Ok(())
        }.await;
        for drop in drops.iter().rev() {
            db.execute_statement(drop, 1).await?;
        }
        result
    }
}

#[cfg(test)]
mod clone_tests {
    use super::*;
    #[test]
    fn change_password_masks_both_secrets() {
        let mut d = Dialog::new("QA", "USER", "V46_TEST", false);
        d.access.mode = Mode::Password;
        d.access.password = "TempNew".into();
        d.access.repeat = d.access.password.clone();
        d.access.old_password = "TempOld".into();
        assert!(d.build(true).unwrap().contains("REPLACE \"TempOld\""));
        assert!(!d.sql().unwrap().contains("Temp"));
        d.access.old_password.push('"');
        assert!(d.build(true).is_none());
    }
    #[test]
    fn global_requires_consent_and_a_user_dn() {
        let mut d = Dialog::new("QA", "USER", "GLOBAL_TEST", true);
        d.access.mode = Mode::Global;
        assert!(d.sql().is_none());
        d.access.confirm = true;
        assert!(d.sql().is_none());
        d.access.external_name = "CN=O'Neil,OU=Data".into();
        assert!(
            d.sql()
                .unwrap()
                .contains("GLOBALLY AS 'CN=O''Neil,OU=Data'")
        );
        let mut r = Dialog::new("QA", "ROLE", "GLOBAL_TEST", false);
        r.access.mode = Mode::Global;
        r.access.confirm = true;
        assert_eq!(
            r.sql().unwrap(),
            "ALTER ROLE \"GLOBAL_TEST\" IDENTIFIED GLOBALLY"
        );
    }

    #[tokio::test]
    #[ignore = "Disposable XE only, requires account, grant and DBA catalog privileges"]
    async fn oracle_schema_clone45() -> anyhow::Result<()> {
        let (app, _) = super::super::super::tests::make_app();
        let mut req = super::super::super::tests::oracle_request()?;
        assert_eq!(req.user, "VOAD_QA");
        req.read_only = false;
        let session = app.sessions.connect(req).await?;
        let live = app.sessions.get(&session.session_id).await?;
        let db = live.backend.as_ref();
        for kind in ["USER", "ROLE"] {
            let mut cleanup = vec![];
            let result=async{
                let user=kind=="USER";
                let d=Dialog::new("VOAD_QA",kind,"V45_SRC",true);
                db.execute_statement(&d.sql().unwrap(),1).await?;
                cleanup.push(format!("DROP {kind} V45_SRC"));
                for sql in ["GRANT VOAD_CHILD TO V45_SRC","GRANT CREATE SESSION TO V45_SRC WITH ADMIN OPTION","GRANT SELECT ON VOAD_RELEASE_TEST TO V45_SRC","GRANT UPDATE (ID) ON VOAD_RELEASE_TEST TO V45_SRC"]{
                    db.execute_statement(sql,1).await?;
                }
                if user{
                    for sql in ["GRANT SELECT ON VOAD_RELEASE_TEST TO V45_SRC WITH GRANT OPTION","GRANT VOAD_CHILD TO V45_SRC WITH DELEGATE OPTION","ALTER USER V45_SRC GRANT CONNECT THROUGH VOAD_ONE WITH ROLE VOAD_CHILD","ALTER USER V45_SRC DEFAULT ROLE NONE","ALTER USER V45_SRC QUOTA 8M ON USERS","ALTER USER V45_SRC GRANT CONNECT THROUGH VOAD_AUX WITH NO ROLES AUTHENTICATION REQUIRED"]{
                        db.execute_statement(sql,1).await?;
                    }
                }
                let detail=db.get_browser_detail("VOAD_QA",kind,"V45_SRC").await?;
                let mut f=Dialog::new("VOAD_QA",kind,"V45_SRC",false);
                f.access_init(&detail);
                f.access.clone_name="V45_DST".into();
                f.access.mode=Mode::Clone;
                anyhow::ensure!(f.clone_plan().is_some_and(|p|p.len()==1),"Default selection for {kind}");
                f.access.copies.select_all();
                let plan=f.clone_plan().unwrap();
                anyhow::ensure!(plan.len()==if user{9}else{5},"Unexpected {kind} plan {plan:?}");
                if user{
                    f.access.copies.include_available_options();
                    let privileged=f.clone_plan().unwrap();
                    for flag in ["ADMIN","GRANT","DELEGATE"]{
                        let suffix=format!("WITH {flag} OPTION");
                        anyhow::ensure!(privileged.iter().any(|stmt|stmt.ends_with(&suffix)),"{flag} not available");
                        anyhow::ensure!(!plan.iter().any(|stmt|stmt.ends_with(&suffix)));
                    }
                }
                for (i,sql) in plan.iter().enumerate(){
                    anyhow::ensure!(!sql.contains("GRANDCHILD")&&!sql.contains("ADMIN OPTION"));
                    db.execute_statement(sql,1).await?;
                    if i==0{cleanup.push(format!("DROP {kind} V45_DST"));}
                }
                let mut checks=vec![
                    "SELECT privilege FROM dba_col_privs WHERE grantee='V45_DST' AND table_name='VOAD_RELEASE_TEST' AND column_name='ID' AND privilege='UPDATE'",
                    "SELECT privilege FROM dba_sys_privs WHERE grantee='V45_DST' AND privilege='CREATE SESSION' AND admin_option='NO'",
                    "SELECT privilege FROM dba_tab_privs WHERE grantee='V45_DST' AND table_name='VOAD_RELEASE_TEST' AND privilege='SELECT'",
                    "SELECT granted_role FROM dba_role_privs WHERE grantee='V45_DST' AND granted_role='VOAD_CHILD'"];
                if user{checks.extend([
                    "SELECT proxy FROM dba_proxies WHERE client='V45_DST' AND proxy='VOAD_ONE' AND role='VOAD_CHILD' AND authorization_constraint='PROXY MAY ACTIVATE ROLE'",
                    "SELECT username FROM dba_users WHERE username='V45_DST' AND authentication_type='NONE'",
                    "SELECT proxy FROM dba_proxies WHERE client='V45_DST' AND proxy='VOAD_AUX' AND authentication='YES' AND authorization_constraint='NO CLIENT ROLES MAY BE ACTIVATED'",
                    "SELECT username FROM dba_ts_quotas WHERE username='V45_DST' AND max_bytes=8388608",
                    "SELECT grantee FROM dba_role_privs WHERE grantee='V45_DST' AND default_role='NO'"]); }
                for stmt in checks{anyhow::ensure!(db.execute_statement(stmt,2).await?.rows.len()==1,"{kind}: {stmt}");}
                Ok::<(),anyhow::Error>(())
            }.await;
            for sql in cleanup.iter().rev() {
                db.execute_statement(sql, 1).await?;
            }
            result?;
        }
        Ok(())
    }
    #[tokio::test]
    #[ignore = "Disposable VOAD_QA fixture with CREATE USER"]
    async fn oracle_schema_password46() -> anyhow::Result<()> {
        let (app, _) = super::super::super::tests::make_app();
        let request = super::super::super::tests::oracle_request;
        let mut admin = request()?;
        assert_eq!(admin.user, "VOAD_QA");
        admin.read_only = false;
        let session = app.sessions.connect(admin).await?;
        let live = app.sessions.get(&session.session_id).await?;
        let db = live.backend.as_ref();
        let user = "V46_PASS";
        let password = || format!("Qa1_{}", &uuid::Uuid::new_v4().simple().to_string()[..18]);
        let mut f = Dialog::new("VOAD_QA", "USER", user, true);
        f.access.mode = Mode::Password;
        f.access.password = password();
        f.access.repeat = f.access.password.clone();
        db.execute_statement(&f.build(true).unwrap(), 1).await?;
        let result = async {
            db.execute_statement("GRANT CREATE SESSION TO V46_PASS", 1)
                .await?;
            let mut r = request()?;
            r.read_only = false;
            r.user = user.into();
            r.password = f.access.password.clone();
            let login = app.sessions.connect(r).await?;
            let me = app.sessions.get(&login.session_id).await?;
            f.create = false;
            f.access.old_password = f.access.password.clone();
            f.access.password = password();
            f.access.repeat = f.access.password.clone();
            let changed = me
                .backend
                .execute_statement(&f.build(true).unwrap(), 1)
                .await;
            drop(me);
            app.sessions.disconnect(&login.session_id).await?;
            changed?;
            let mut r = request()?;
            r.user = user.into();
            r.password = f.access.password.clone();
            let login = app.sessions.connect(r).await?;
            app.sessions.disconnect(&login.session_id).await?;
            Ok::<(), anyhow::Error>(())
        }
        .await;
        db.execute_statement("DROP USER V46_PASS", 1).await?;
        result
    }
}
