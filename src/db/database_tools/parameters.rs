use super::*;

#[derive(Clone, Debug)]
pub(crate) struct Parameter {
    pub name: String,
    pub value: String,
    pub data_type: u8,
    pub session: bool,
    pub system: String,
    pub instance_modifiable: bool,
    pub instance: String,
    pub comment: String,
}

impl Parameter {
    pub fn from_row(grid: &QueryResult, row: &[serde_json::Value]) -> Option<Self> {
        let cell = |name: &str| {
            grid.columns
                .iter()
                .position(|column| column.name.eq_ignore_ascii_case(name))
                .and_then(|index| row.get(index))
                .map(|value| match value {
                    serde_json::Value::String(text) => text.clone(),
                    serde_json::Value::Null => String::new(),
                    _ => value.to_string(),
                })
                .unwrap_or_default()
        };
        let name = cell("NAME");
        if name.is_empty() {
            return None;
        }
        Some(Self {
            name,
            value: cell("VALUE"),
            data_type: cell("TYPE").parse().unwrap_or(2),
            session: cell("SES_MODIFIABLE").eq_ignore_ascii_case("TRUE"),
            system: cell("SYS_MODIFIABLE").to_uppercase(),
            instance_modifiable: cell("INSTANCE_MODIFIABLE").eq_ignore_ascii_case("TRUE"),
            instance: cell("INSTANCE_NAME"),
            comment: cell("UPDATE_COMMENT"),
        })
    }

    pub fn can_edit(&self) -> bool {
        self.session || matches!(self.system.as_str(), "IMMEDIATE" | "DEFERRED")
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Change {
    pub parameter: Parameter,
    pub value: String,
    pub comment: String,
    pub session: bool,
    pub system: bool,
    pub apply: String,
    pub all_instances: bool,
    pub reset: bool,
}

impl Change {
    pub fn new(parameter: Parameter) -> Self {
        let system = matches!(parameter.system.as_str(), "IMMEDIATE" | "DEFERRED");
        let comment = parameter.comment.clone();
        Self {
            value: parameter.value.clone(),
            session: parameter.session && !system,
            system,
            parameter,
            comment,
            apply: "BOTH".into(),
            all_instances: true,
            reset: false,
        }
    }

    pub fn plan(&self, read_only: bool) -> Result<Plan> {
        ensure!(!read_only, "This operation requires a writable connection.");
        let p = &self.parameter;
        ensure!(p.can_edit(), "This parameter cannot be edited.");
        ensure!(
            self.session || self.system,
            "Choose SESSION and/or SYSTEM scope."
        );
        ensure!(
            !self.session || p.session,
            "This parameter is not session modifiable."
        );
        ensure!(
            !self.system || matches!(p.system.as_str(), "IMMEDIATE" | "DEFERRED"),
            "This parameter is not system modifiable."
        );
        ensure!(
            ["MEMORY", "SPFILE", "BOTH"].contains(&self.apply.as_str()),
            "Invalid apply scope."
        );
        ensure!(
            !self.reset || self.system && !self.session && self.apply == "SPFILE",
            "Reset requires SYSTEM scope and SP File only."
        );
        ensure!(
            !self.system || self.all_instances || p.instance_modifiable,
            "This parameter must be changed on all instances."
        );
        ensure!(
            !p.name.is_empty()
                && p.name
                    .bytes()
                    .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, b'_' | b'$' | b'#')),
            "Invalid parameter name."
        );
        ensure!(
            !self.value.contains('\0') && !self.comment.contains('\0'),
            "A setting cannot contain a null character."
        );
        let name = p.name.to_ascii_lowercase();
        let new_value = if self.reset {
            String::new()
        } else {
            match p.data_type {
                1 => {
                    let v = self.value.trim().to_uppercase();
                    ensure!(
                        ["TRUE", "FALSE"].contains(&v.as_str()),
                        "Enter TRUE or FALSE."
                    );
                    v
                }
                3 => {
                    let v = self.value.trim();
                    v.parse::<i64>()
                        .map_err(|_| anyhow::anyhow!("Enter an integer value."))?;
                    v.into()
                }
                6 => {
                    let v = self.value.trim().to_uppercase();
                    let n = v.trim_end_matches(['K', 'M', 'G', 'T', 'P']);
                    ensure!(
                        !n.is_empty()
                            && v.len() - n.len() <= 1
                            && n.bytes().all(|ch| ch.is_ascii_digit()),
                        "Enter a non-negative size with an optional K, M, G, T or P suffix."
                    );
                    v
                }
                _ => literal(&self.value),
            }
        };
        let mut statements = Vec::new();
        if self.session {
            statements.push(format!("ALTER SESSION SET {name}={new_value}"));
        }
        if self.system {
            let sid = if self.all_instances {
                "*"
            } else {
                ensure!(!p.instance.is_empty(), "Select an instance.");
                &p.instance
            };
            statements.push(if self.reset {
                format!(
                    "ALTER SYSTEM RESET {name} SCOPE=SPFILE SID={}",
                    literal(sid)
                )
            } else {
                format!(
                    "ALTER SYSTEM SET {name}={new_value}{}{} SCOPE={} SID={}",
                    if self.comment.is_empty() && p.comment.is_empty() {
                        String::new()
                    } else {
                        format!(" COMMENT={}", literal(&self.comment))
                    },
                    if p.system == "DEFERRED" {
                        " DEFERRED"
                    } else {
                        ""
                    },
                    self.apply,
                    literal(sid)
                )
            });
        }
        Ok(Plan::Sql {
            statements,
            write: true,
            pack: None,
        })
    }
}

pub(crate) fn read_plan(nls: bool, page: &str, hidden: bool) -> Result<Plan> {
    let statement = if nls {
        match page {
            "Session" => "SELECT n.parameter AS name,n.value,2 AS type,'TRUE' AS ses_modifiable,'FALSE' AS sys_modifiable,'FALSE' AS instance_modifiable,SYS_CONTEXT('USERENV','INSTANCE_NAME') AS instance_name FROM nls_session_parameters n ORDER BY n.parameter".into(),
            "Instance" => "SELECT n.inst_id,n.parameter AS name,n.value,NVL(p.type,2) AS type,'FALSE' AS ses_modifiable,NVL(p.issys_modifiable,'FALSE') AS sys_modifiable,NVL(p.isinstance_modifiable,'FALSE') AS instance_modifiable,i.instance_name FROM gv$nls_parameters n JOIN gv$instance i ON i.inst_id=n.inst_id LEFT JOIN gv$parameter p ON p.inst_id=n.inst_id AND UPPER(p.name)=n.parameter ORDER BY n.inst_id,n.parameter".into(),
            "Database" => "SELECT parameter AS name,value,2 AS type,'FALSE' AS ses_modifiable,'FALSE' AS sys_modifiable,'FALSE' AS instance_modifiable,SYS_CONTEXT('USERENV','INSTANCE_NAME') AS instance_name FROM nls_database_parameters ORDER BY parameter".into(),
            _ => bail!("Unknown NLS page"),
        }
    } else {
        let documented = "SELECT p.inst_id AS instance,p.name,p.value,p.isdefault AS default_value,p.description,p.isses_modifiable AS ses_modifiable,p.issys_modifiable AS sys_modifiable,p.ispdb_modifiable AS plug_modifiable,p.issys_modifiable,p.update_comment,p.type,p.isinstance_modifiable AS instance_modifiable,i.instance_name FROM gv$parameter p JOIN gv$instance i ON i.inst_id=p.inst_id";
        if hidden {
            format!(
                "{documented} UNION ALL SELECT i.instance_number,k.ksppinm,v.ksppstvl,v.ksppstdf,k.ksppdesc,DECODE(BITAND(k.ksppiflg,256),256,'TRUE','FALSE'),DECODE(BITAND(k.ksppiflg,196608),65536,'IMMEDIATE',131072,'DEFERRED','FALSE'),'FALSE',DECODE(BITAND(k.ksppiflg,196608),65536,'IMMEDIATE',131072,'DEFERRED','FALSE'),v.ksppstcmnt,k.ksppity,'FALSE',i.instance_name FROM sys.x$ksppi k JOIN sys.x$ksppcv v ON v.indx=k.indx CROSS JOIN v$instance i WHERE SUBSTR(k.ksppinm,1,1)='_' ORDER BY 1,2"
            )
        } else {
            format!("{documented} ORDER BY p.inst_id,p.name")
        }
    };
    Ok(Plan::read(statement))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn parameter() -> Parameter {
        Parameter {
            name: "nls_date_format".into(),
            value: "DD-MON-RR".into(),
            data_type: 2,
            session: true,
            system: "FALSE".into(),
            instance_modifiable: false,
            instance: String::new(),
            comment: String::new(),
        }
    }

    #[test]
    fn parameter_change_preserves_literals_and_never_uses_editor_text() {
        let mut c = Change::new(parameter());
        c.value = "YYYY-MM-DD 'quarter'".into();
        let Plan::Sql {
            statements, write, ..
        } = c.plan(false).unwrap()
        else {
            panic!()
        };
        assert!(write);
        assert_eq!(
            statements,
            vec!["ALTER SESSION SET nls_date_format='YYYY-MM-DD ''quarter'''"]
        );
        assert!(c.plan(true).is_err());
        c.system = true;
        assert!(c.plan(false).is_err());
    }

    #[test]
    fn system_reset_and_typed_settings_reject_invalid_state() {
        let mut p = parameter();
        p.name = "open_cursors".into();
        p.data_type = 3;
        p.system = "IMMEDIATE".into();
        let mut c = Change::new(p);
        c.value = "450".into();
        assert_eq!(
            c.plan(false).unwrap().preview(),
            "ALTER SYSTEM SET open_cursors=450 SCOPE=BOTH SID='*'"
        );
        c.value = "450; DROP USER HR".into();
        assert!(c.plan(false).is_err());
        c.reset = true;
        assert!(c.plan(false).is_err());
        c.apply = "SPFILE".into();
        assert_eq!(
            c.plan(false).unwrap().preview(),
            "ALTER SYSTEM RESET open_cursors SCOPE=SPFILE SID='*'"
        );
        c.all_instances = false;
        assert!(c.plan(false).is_err());
        c.parameter.instance_modifiable = true;
        c.parameter.instance = "XE".into();
        assert!(c.plan(false).is_ok());
        c.session = true;
        assert!(c.plan(false).is_err());
    }

    #[test]
    fn read_only_parameter_is_not_an_edit_target() {
        let mut p = parameter();
        p.session = false;
        assert!(!p.can_edit());
        assert!(Change::new(p).plan(false).is_err());
        assert!(read_plan(true, "invalid", false).is_err());
    }

    #[test]
    fn system_setting_preserves_edits_and_clears_existing_comments() {
        let mut p = parameter();
        p.name = "open_cursors".into();
        p.value = "300".into();
        p.data_type = 3;
        p.session = false;
        p.system = "IMMEDIATE".into();
        p.comment = "Previous comment".into();
        let mut c = Change::new(p);
        assert_eq!(c.comment, "Previous comment");
        c.comment = "Operator's note".into();
        assert!(
            c.plan(false)
                .unwrap()
                .preview()
                .contains("COMMENT='Operator''s note'")
        );
        c.comment.clear();
        assert!(c.plan(false).unwrap().preview().contains("COMMENT=''"));
        c.comment = "invalid\0comment".into();
        assert!(c.plan(false).is_err());
    }

    #[tokio::test]
    #[ignore = "Requires disposable Oracle XE on localhost:11521 and VOAD_MENU_ORACLE_PASSWORD"]
    async fn oracle_parameter_edit_save_failure_and_refresh() -> Result<()> {
        use anyhow::Context;
        let password = std::env::var("VOAD_MENU_ORACLE_PASSWORD")?;
        let backend = crate::db::oracle_thin::OracleThinBackend::connect(
            "127.0.0.1",
            11521,
            "XEPDB1",
            "",
            false,
            false,
            "",
            "SYSTEM",
            &password,
            crate::models::ConnectAs::Normal,
            false,
            "",
        )
        .await?;
        query(
            &backend,
            "SELECT parameter,value FROM nls_session_parameters ORDER BY parameter",
        )
        .await
        .context("Baseline NLS query from v1.4.12")?;
        for page in ["Session", "Instance", "Database"] {
            let output = run(&backend, read_plan(true, page, false)?, false)
                .await
                .with_context(|| format!("NLS {page} metadata query"))?;
            ensure!(!output.grids[0].1.rows.is_empty(), "Empty NLS {page}");
            let grid = &output.grids[0].1;
            let parameters = grid
                .rows
                .iter()
                .filter_map(|row| Parameter::from_row(grid, row))
                .collect::<Vec<_>>();
            ensure!(
                parameters.iter().any(|p| p.name == "NLS_DATE_FORMAT"),
                "NLS date format not found"
            );
            if page == "Database" {
                ensure!(
                    parameters.iter().all(|p| !p.can_edit()),
                    "Database NLS must be read-only"
                );
            }
        }
        let output = run(&backend, read_plan(true, "Session", false)?, false).await?;
        let grid = &output.grids[0].1;
        let parameter = grid
            .rows
            .iter()
            .filter_map(|row| Parameter::from_row(grid, row))
            .find(|p| p.name == "NLS_DATE_FORMAT")
            .unwrap();
        let original = parameter.value.clone();
        let mut change = Change::new(parameter);
        change.value = "YYYY-MM-DD".into();
        ensure!(
            run(&backend, change.plan(false)?, true).await.is_err(),
            "Read-only guard failed"
        );
        run(&backend, change.plan(false)?, false)
            .await
            .context("Apply NLS session setting")?;
        let get = |grid: &QueryResult| {
            grid.rows
                .iter()
                .filter_map(|row| Parameter::from_row(grid, row))
                .find(|p| p.name.eq_ignore_ascii_case("NLS_DATE_FORMAT"))
                .unwrap()
                .value
        };
        let output = run(&backend, read_plan(true, "Session", false)?, false).await?;
        ensure!(
            get(&output.grids[0].1) == "YYYY-MM-DD",
            "Saved value not visible after refresh"
        );
        change.value = "YYYY-WHAT".into();
        ensure!(
            run(&backend, change.plan(false)?, false).await.is_err(),
            "Invalid date format unexpectedly succeeded"
        );
        let output = run(&backend, read_plan(true, "Session", false)?, false).await?;
        ensure!(
            get(&output.grids[0].1) == "YYYY-MM-DD",
            "Failed save changed current value"
        );
        change.value = original.clone();
        run(&backend, change.plan(false)?, false)
            .await
            .context("Restore NLS session setting")?;
        let output = run(&backend, read_plan(true, "Session", false)?, false).await?;
        ensure!(
            get(&output.grids[0].1) == original,
            "Original value not restored"
        );
        let output = run(&backend, read_plan(false, "", false)?, false).await?;
        let grid = &output.grids[0].1;
        let parameter = grid
            .rows
            .iter()
            .filter_map(|row| Parameter::from_row(grid, row))
            .find(|p| p.name == "open_cursors")
            .unwrap();
        let original = parameter.value.clone();
        let original_comment = parameter.comment.clone();
        let mut change = Change::new(parameter);
        change.apply = "MEMORY".into();
        change.value = (original.parse::<u64>()? + 1).to_string();
        change.comment = "VOAD operator's audit".into();
        run(&backend, change.plan(false)?, false)
            .await
            .context("Apply system memory setting")?;
        let output = run(&backend, read_plan(false, "", false)?, false).await?;
        let grid = &output.grids[0].1;
        let current = grid
            .rows
            .iter()
            .filter_map(|row| Parameter::from_row(grid, row))
            .find(|p| p.name == "open_cursors")
            .unwrap();
        ensure!(current.value == change.value, "System setting not applied");
        ensure!(
            current.comment == change.comment,
            "System comment not applied"
        );
        let mut change = Change::new(current);
        change.apply = "MEMORY".into();
        change.value = original.clone();
        change.comment = original_comment.clone();
        run(&backend, change.plan(false)?, false)
            .await
            .context("Restore system memory setting")?;
        let output = run(&backend, read_plan(false, "", false)?, false).await?;
        let grid = &output.grids[0].1;
        ensure!(
            grid.rows
                .iter()
                .filter_map(|row| Parameter::from_row(grid, row))
                .any(|p| p.name == "open_cursors"
                    && p.value == original
                    && p.comment == original_comment),
            "System setting not restored"
        );
        let audit = definition("AuditSQL1").unwrap();
        let output = run(
            &backend,
            audit.build(&audit.defaults("SYSTEM"), "Inspect")?,
            false,
        )
        .await?;
        ensure!(
            output.grids.len() == 2,
            "Audit kinds were mixed into one grid"
        );
        ensure!(
            output.grids[0]
                .1
                .columns
                .iter()
                .any(|c| c.name == "AUDIT_OPTION"),
            "Statement audit column missing"
        );
        ensure!(
            output.grids[1]
                .1
                .columns
                .iter()
                .any(|c| c.name == "PRIVILEGE"),
            "Privilege audit column missing"
        );
        println!(
            "Verified NLS pages, session save/failure/restore, system memory save/restore, read-only guard and separate audit grids."
        );
        Ok(())
    }

    #[tokio::test]
    #[ignore = "Requires disposable Oracle XE, SYSDBA and VOAD_MENU_ORACLE_PASSWORD; changes and restores a root SPFILE setting"]
    async fn oracle_parameter_hidden_and_spfile_reset() -> Result<()> {
        let password = std::env::var("VOAD_MENU_ORACLE_PASSWORD")?;
        let backend = crate::db::oracle_thin::OracleThinBackend::connect(
            "127.0.0.1",
            11521,
            "XE",
            "",
            false,
            false,
            "",
            "SYS",
            &password,
            crate::models::ConnectAs::SysDBA,
            false,
            "",
        )
        .await?;
        let documented = run(&backend, read_plan(false, "", false)?, false).await?;
        let hidden = run(&backend, read_plan(false, "", true)?, false).await?;
        ensure!(
            hidden.grids[0].1.rows.len() > documented.grids[0].1.rows.len(),
            "Undocumented parameters were not loaded"
        );
        let grid = &hidden.grids[0].1;
        ensure!(
            grid.rows
                .iter()
                .filter_map(|row| Parameter::from_row(grid, row))
                .any(|p| p.name.starts_with('_')),
            "Hidden names are absent"
        );
        let snapshot=query(&backend,"SELECT value,isspecified FROM v$spparameter WHERE name='open_cursors' AND sid='*' AND con_id=TO_NUMBER(SYS_CONTEXT('USERENV','CON_ID'))").await?;
        ensure!(snapshot.rows.len() == 1, "Expected one root SPFILE setting");
        let specified = snapshot.rows[0][1].as_str() == Some("TRUE");
        let previous = snapshot.rows[0][0].as_str().map(str::to_string);
        let grid = &documented.grids[0].1;
        let parameter = grid
            .rows
            .iter()
            .filter_map(|row| Parameter::from_row(grid, row))
            .find(|p| p.name == "open_cursors")
            .unwrap();
        let mut change = Change::new(parameter);
        change.apply = "SPFILE".into();
        change.value = "401".into();
        run(&backend, change.plan(false)?, false).await?;
        let saved = query(
            &backend,
            "SELECT value FROM v$spparameter WHERE name='open_cursors' AND sid='*' AND con_id=TO_NUMBER(SYS_CONTEXT('USERENV','CON_ID'))",
        )
        .await?;
        ensure!(
            saved.rows[0][0].as_str() == Some("401"),
            "SPFILE value was not saved"
        );
        change.reset = true;
        run(&backend, change.plan(false)?, false).await?;
        let reset=query(&backend,"SELECT isspecified FROM v$spparameter WHERE name='open_cursors' AND sid='*' AND con_id=TO_NUMBER(SYS_CONTEXT('USERENV','CON_ID'))").await?;
        ensure!(
            reset.rows[0][0].as_str() == Some("FALSE"),
            "SPFILE reset did not remove the setting"
        );
        if specified {
            change.reset = false;
            change.value =
                previous.ok_or_else(|| anyhow::anyhow!("Original SPFILE value was null"))?;
            run(&backend, change.plan(false)?, false).await?;
        }
        println!(
            "Verified SYSDBA hidden-parameter read, SPFILE save, RESET, and restoration of the original SPFILE state."
        );
        Ok(())
    }
}
