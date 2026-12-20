use super::*;

pub(super) fn fields(kind: &str) -> Option<&'static [&'static str]> {
    Some(match kind {
        "TABLESPACE" => &["Datafile (blank for OMF)", "Size (MB)"],
        "JAVA CLASS" | "JAVA RESOURCE" => &["Oracle directory", "Server filename"],
        "OPERATOR" => &["Argument type", "Return type", "Function"],
        "INDEXTYPE" => &["Operator", "Argument type", "Implementation type"],
        "JOB" => &[
            "Job action",
            "First run",
            "Repeat expression (optional)",
            "Instance",
            "Status at commit",
        ],
        "OUTLINE" => &["Table", "Column", "Category"],
        "RESOURCE PLAN" => &["Comments"],
        "SQL PROFILE" => &["Tuning task"],
        "TRANSFORM" => &["From type", "To type"],
        "XML SCHEMA" => &["Root element", "XML type"],
        _ => return None,
    })
}

fn simple(s: &str) -> bool {
    valid(s)
        && s.as_bytes()[0].is_ascii_uppercase()
        && s.bytes().all(|b| {
            b.is_ascii_uppercase() || b.is_ascii_digit() || matches!(b, b'_' | b'$' | b'#')
        })
}
pub(super) fn implicit(kind: &str) -> bool {
    matches!(kind, "JOB" | "JAVA CLASS")
}
fn typed(t: &str) -> bool {
    matches!(t, "NUMBER" | "VARCHAR2" | "DATE" | "RAW")
}
pub(super) fn ddl(f: &Dialog) -> Option<String> {
    let k = f.kind.as_str();
    let n = &f.name;
    let v = &f.values;
    if !f.create
        || v.len() != fields(k)?.len()
        || !valid(&f.owner)
        || (!implicit(k) && !valid(n))
        || v.iter().any(|s| s.contains('\0'))
    {
        return None;
    }
    let owner = ident(&f.owner);
    let schema = literal(&f.owner);
    let target = ident(n);
    let obj = format!("{owner}.{target}");
    let name = literal(n);
    let local = |s: &str| format!("{owner}.{}", ident(s));
    let first = literal(&v[0]);
    let guard = format!(
        "IF SYS_CONTEXT('USERENV','SESSION_USER') <> {schema} OR SYS_CONTEXT('USERENV','CURRENT_SCHEMA') <> {schema} THEN RAISE_APPLICATION_ERROR(-20002,'Select the signed-in schema.'); END IF;"
    );
    Some(match k {
        "TABLESPACE" => {
            let mb = v[1].parse::<u32>().ok()?;
            if mb == 0 || v[0].len() > 512 || v[0].chars().any(char::is_control) {
                return None;
            }
            let path = if v[0].is_empty() {
                String::new()
            } else {
                format!(" {first}")
            };
            format!("CREATE TABLESPACE {target} DATAFILE{path} SIZE {mb}M AUTOEXTEND OFF")
        }
        "JAVA CLASS" | "JAVA RESOURCE"
            if valid(&v[0])
                && valid(&v[1])
                && !v[1].contains(['/', '\\', ':'])
                && !matches!(v[1].as_str(), "." | "..") =>
        {
            let source = format!("USING BFILE ({}, {})", ident(&v[0]), literal(&v[1]));
            if k == "JAVA RESOURCE" {
                format!("CREATE JAVA RESOURCE NAMED {obj} {source}")
            } else if v[1].to_ascii_lowercase().ends_with(".class") {
                format!("CREATE AND RESOLVE JAVA CLASS SCHEMA {owner} {source}")
            } else {
                return None;
            }
        }
        "OPERATOR" if typed(&v[0]) && typed(&v[1]) && valid(&v[2]) => format!(
            "CREATE OPERATOR {obj} BINDING ({}) RETURN {} USING {}",
            v[0],
            v[1],
            local(&v[2])
        ),
        "INDEXTYPE" if valid(&v[0]) && typed(&v[1]) && valid(&v[2]) => format!(
            "CREATE INDEXTYPE {obj} FOR {} ({}) USING {}",
            local(&v[0]),
            v[1],
            local(&v[2])
        ),
        "JOB" if v[0].len() <= 3000 && v[0].trim_end().ends_with(';') => {
            let when = if let Ok(minutes) = v[1].parse::<u32>() {
                if minutes == 0 {
                    return None;
                }
                format!("SYSDATE+{minutes}/1440")
            } else {
                let t = chrono::NaiveDateTime::parse_from_str(&v[1], "%Y-%m-%d %H:%M:%S").ok()?;
                format!(
                    "TO_DATE('{}','YYYY-MM-DD HH24:MI:SS')",
                    t.format("%Y-%m-%d %H:%M:%S")
                )
            };
            let interval = if v[2].is_empty() {
                "NULL".to_string()
            } else if v[2].len() <= 200 && !v[2].contains(';') {
                literal(&v[2])
            } else {
                return None;
            };
            let instance = v[3].parse::<u32>().ok()?;
            let status = match v[4].as_str() {
                "Enabled" => "",
                "Disabled" => " DBMS_JOB.BROKEN(j,TRUE);",
                _ => return None,
            };
            format!(
                "DECLARE j NUMBER; BEGIN {guard} DBMS_JOB.SUBMIT(j,what=>{first},next_date=>{when},interval=>{interval},instance=>{instance});{status} END;"
            )
        }
        "OUTLINE" if v.iter().all(|s| valid(s)) => {
            let sql = literal(&format!(
                "CREATE OUTLINE {target} FOR CATEGORY {} ON SELECT {} FROM {}",
                ident(&v[2]),
                ident(&v[1]),
                local(&v[0])
            ));
            format!("BEGIN {guard} EXECUTE IMMEDIATE {sql}; END;")
        }
        "RESOURCE PLAN" if simple(n) && !v[0].trim().is_empty() && v[0].len() <= 200 => {
            let mut share = 100u8;
            let mut seen = std::collections::HashSet::new();
            let mut directives = String::new();
            for (group, value) in &f.extra.groups {
                let amount = value.parse::<u8>().ok()?;
                if !simple(group) || group == "OTHER_GROUPS" || !seen.insert(group) || amount == 0 {
                    return None;
                }
                share = share.checked_sub(amount)?;
                directives.push_str(&format!("DBMS_RESOURCE_MANAGER.CREATE_PLAN_DIRECTIVE(plan=>{name},group_or_subplan=>{},comment=>'Allocation',mgmt_p1=>{amount});\n    ",literal(group)));
            }
            format!("BEGIN
  DBMS_RESOURCE_MANAGER.CREATE_PENDING_AREA;
  BEGIN
    DBMS_RESOURCE_MANAGER.CREATE_PLAN(plan=>{name},comment=>{first});
    {directives}DBMS_RESOURCE_MANAGER.CREATE_PLAN_DIRECTIVE(plan=>{name},group_or_subplan=>'OTHER_GROUPS',comment=>'Default allocation',mgmt_p1=>{share});
    DBMS_RESOURCE_MANAGER.VALIDATE_PENDING_AREA;
    DBMS_RESOURCE_MANAGER.SUBMIT_PENDING_AREA;
  EXCEPTION WHEN OTHERS THEN
    DBMS_RESOURCE_MANAGER.CLEAR_PENDING_AREA;
    RAISE;
  END;
END;")
        }
        "SQL PROFILE" if f.licensed && valid(&v[0]) => format!(
            "DECLARE p VARCHAR2(128); BEGIN {guard} p:=DBMS_SQLTUNE.ACCEPT_SQL_PROFILE(task_name=>{first},name=>{name},replace=>FALSE); END;"
        ),
        "TRANSFORM" if simple(n) && simple(&f.owner) && v.iter().all(|s| simple(s)) => format!(
            "BEGIN DBMS_TRANSFORM.CREATE_TRANSFORMATION({schema},{name},{schema},{first},{schema},{}); END;",
            literal(&v[1])
        ),
        "XML SCHEMA"
            if valid(&v[0])
                && v[0].as_bytes()[0].is_ascii_alphabetic()
                && v[0]
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
                && matches!(v[1].as_str(), "string" | "integer" | "date" | "boolean") =>
        {
            let xml = literal(&format!(
                r#"<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema"><xs:element name="{}" type="xs:{}"/></xs:schema>"#,
                v[0], v[1]
            ));
            format!(
                "BEGIN {guard} DBMS_XMLSCHEMA.REGISTERSCHEMA(schemaurl=>{name},schemadoc=>{xml},local=>TRUE,gentypes=>FALSE,gentables=>FALSE); END;"
            )
        }
        _ => return None,
    })
}

pub(super) fn help(ui: &mut egui::Ui, f: &mut Dialog) {
    let hint = match f.kind.as_str() {
        "TABLESPACE" => {
            "Permanent tablespace. Use a new server path or leave blank if Oracle Managed Files is configured. Autoextend is off."
        }
        "JAVA CLASS" | "JAVA RESOURCE" => {
            "Import from a server directory object with READ access. Requires Oracle JVM."
        }
        "OPERATOR" => "Bind a single argument to an existing function in this schema.",
        "INDEXTYPE" => {
            "Select the signature of an existing operator and an ODCI implementation type."
        }
        "OUTLINE" => "Captures a plan for the displayed SELECT. Requires CREATE ANY OUTLINE.",
        "JOB" => {
            "First run accepts a delay in minutes or YYYY-MM-DD HH:MM:SS (server time). Leave repeat blank for one run. Instance 0 allows any instance. Commit to save or roll back to discard."
        }
        "RESOURCE PLAN" => "Requires Database Resource Manager. The new plan stays inactive.",
        "SQL PROFILE" => {
            ui.checkbox(
                &mut f.licensed,
                "I have Oracle Tuning Pack rights for this database",
            );
            "Accept a recommendation from an existing single-statement tuning task. Existing profiles are not replaced."
        }
        "TRANSFORM" => {
            "Use two existing SQL object types. Configure attribute mappings separately."
        }
        "XML SCHEMA" => {
            "Register a local XSD with a single root element without generating tables or types."
        }
        _ => return,
    };
    ui.label(hint);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn form(kind: &str, name: &str, args: &[&str]) -> Dialog {
        let mut d = Dialog::new("VOAD_QA", kind, name, true);
        d.values = args.iter().map(|s| s.to_string()).collect();
        d
    }
    #[test]
    fn reject_invalid_creates() {
        for (k, v) in [
            ("OPERATOR", vec!["SQL", "DATE", "FUNC"]),
            ("INDEXTYPE", vec!["OP", "x);", "T"]),
            ("TABLESPACE", vec!["", "0"]),
            ("JOB", vec!["NULL;", "0", "", "0", "Enabled"]),
            ("RESOURCE PLAN", vec![""]),
            ("TRANSFORM", vec!["A", "B;"]),
            ("XML SCHEMA", vec!["a<", "string"]),
            ("JAVA CLASS", vec!["DIR", "../example.class"]),
            ("JAVA RESOURCE", vec!["DIR", "../f"]),
            ("SQL PROFILE", vec!["TASK"]),
            ("OUTLINE", vec!["T", "C", ""]),
        ] {
            assert!(form(k, "TEST", &v).sql().is_none(), "{k}");
        }
        let once = form(
            "JOB",
            "",
            &["NULL;", "2030-11-19 10:45:01", "", "0", "Enabled"],
        );
        assert!(once.sql().unwrap().contains("interval=>NULL"));
        let mut p = form("SQL PROFILE", "P", &["TASK"]);
        p.licensed = true;
        assert!(p.sql().unwrap().contains("replace=>FALSE"));
    }

    #[tokio::test]
    #[ignore = "Dedicated VOAD_QA fixture, V45_FUN, V45_IMPL, T45_A/B, DBA object privileges"]
    async fn oracle_schema_special45() -> anyhow::Result<()> {
        use anyhow::Context;
        let (app, _) = super::super::super::tests::make_app();
        let mut req = super::super::super::tests::oracle_request()?;
        assert_eq!(req.user, "VOAD_QA");
        req.read_only = false;
        let sess = app.sessions.connect(req).await?;
        let live = app.sessions.get(&sess.session_id).await?;
        let db = live.backend.as_ref();
        let mut drops = vec![];
        let mut failures = vec![];
        for (kind, name, args, drop) in [
            (
                "JOB",
                "",
                vec![
                    "BEGIN NULL; /*V45_TEST*/ END;",
                    "60",
                    "SYSDATE+1",
                    "0",
                    "Disabled",
                ],
                "",
            ),
            (
                "OPERATOR",
                "V45_OP",
                vec!["NUMBER", "NUMBER", "V45_FUN"],
                "DROP OPERATOR V45_OP",
            ),
            (
                "INDEXTYPE",
                "V45_IT",
                vec!["V45_OP", "NUMBER", "V45_IMPL"],
                "DROP INDEXTYPE V45_IT",
            ),
            (
                "TABLESPACE",
                "V45_SPACE",
                vec!["/opt/oracle/oradata/XE/XEPDB1/v45_space.dbf", "4"],
                "DROP TABLESPACE V45_SPACE INCLUDING CONTENTS AND DATAFILES",
            ),
            (
                "TRANSFORM",
                "V45_X",
                vec!["T45_A", "T45_B"],
                "BEGIN DBMS_TRANSFORM.DROP_TRANSFORMATION('VOAD_QA','V45_X'); END;",
            ),
            (
                "RESOURCE PLAN",
                "V45_PLAN",
                vec!["Test plan"],
                "BEGIN DBMS_RESOURCE_MANAGER.CREATE_PENDING_AREA; DBMS_RESOURCE_MANAGER.DELETE_PLAN('V45_PLAN'); DBMS_RESOURCE_MANAGER.SUBMIT_PENDING_AREA; END;",
            ),
            (
                "OUTLINE",
                "V45_OUT",
                vec!["VOAD_RELEASE_TEST", "ID", "DEFAULT"],
                "DROP OUTLINE V45_OUT",
            ),
            (
                "XML SCHEMA",
                "https://example.invalid/v45.xsd",
                vec!["Sample", "string"],
                "BEGIN DBMS_XMLSCHEMA.DELETESCHEMA('https://example.invalid/v45.xsd'); END;",
            ),
        ] {
            let result = async {
                let stmt = form(kind, name, &args).sql().context("invalid form")?;
                let result=db.execute_statement(&stmt,1).await;
                if kind=="RESOURCE PLAN" && result.as_ref().is_err_and(|e|e.to_string().contains("ORA-00439")){
                    eprintln!("RESOURCE PLAN not supported on this edition (ORA-00439), successful creation unverified");
                    return Ok(());
                }
                result.with_context(||stmt.clone())?;
                if kind == "JOB" {
                    let rows = db
                        .execute_statement(
                            "SELECT job FROM user_jobs WHERE what='BEGIN NULL; /*V45_TEST*/ END;' AND broken='Y'",
                            1,
                        )
                        .await;
                    let row=rows?.rows.pop().context("Missing submitted job")?;
                    let id=json_cell_to_string(&row[0]);
                    let remove=super::super::super::schema_browser::browser_drop("VOAD_QA",kind,&id).context("Missing remove action")?;
                    let result=db.execute_statement(&remove,1).await;
                    db.rollback().await?;
                    result?;

                } else {
                    drops.push(if kind=="TABLESPACE"{drop.to_string()}else{super::super::super::schema_browser::browser_drop("VOAD_QA",kind,name).unwrap_or_else(||drop.to_string())});
                    let objects = db.list_objects("VOAD_QA", kind, Some(name)).await?;
                    anyhow::ensure!(
                        objects.iter().any(|o| o.name == name),
                        "Not visible in list"
                    );
                }
                Ok::<(), anyhow::Error>(())
            }
            .await;
            if let Err(e) = result {
                failures.push(format!("{kind}: {e:#}"));
            }
        }
        for stmt in drops.iter().rev() {
            if let Err(e) = db.execute_statement(stmt, 1).await {
                failures.push(format!("{stmt} {e:#}"));
            }
        }
        anyhow::ensure!(failures.is_empty(), "{}", failures.join("\n"));
        Ok(())
    }
}

#[cfg(test)]
mod jvm_tests {
    use super::*;
    #[tokio::test]
    #[ignore = "Dedicated XE Full with JVM and V45_JAVA_DIR containing V45Class.class and V45.txt"]
    async fn oracle_schema_java45() -> anyhow::Result<()> {
        let (app, _) = super::super::super::tests::make_app();
        let mut req = super::super::super::tests::oracle_request()?;
        assert_eq!(req.user, "VOAD_QA");
        req.read_only = false;
        let sess = app.sessions.connect(req).await?;
        let live = app.sessions.get(&sess.session_id).await?;
        let db = live.backend.as_ref();
        for (kind, name, file) in [
            ("JAVA CLASS", "V45Class", "V45Class.class"),
            ("JAVA RESOURCE", "V45.txt", "V45.txt"),
        ] {
            let mut form = Dialog::new(
                "VOAD_QA",
                kind,
                if implicit(kind) { "" } else { name },
                true,
            );
            form.values = vec!["V45_JAVA_DIR".into(), file.into()];
            let sql = form.sql().unwrap();
            db.execute_statement(&sql, 1).await?;
            let result = db.list_objects("VOAD_QA", kind, Some(name)).await;
            db.execute_statement(
                &super::super::super::schema_browser::browser_drop("VOAD_QA", kind, name).unwrap(),
                1,
            )
            .await?;
            anyhow::ensure!(
                result?
                    .iter()
                    .any(|o| o.name == name && o.status == "VALID"),
                "Missing valid {kind}"
            );
        }
        Ok(())
    }
}
