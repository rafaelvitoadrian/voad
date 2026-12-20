use super::{ObjectDetailResponse, ObjectDetailTab, OracleThinBackend, make_grid};
use crate::db::sql_literal;
use anyhow::{Result, anyhow};

impl OracleThinBackend {
    pub(super) async fn user_detail(&self, name: &str) -> Result<ObjectDetailResponse> {
        let account = sql_literal(&serde_json::json!(name));
        // A user is database-wide. The selected schema is not the session identity.
        let (fields, rows) = self.query_raw(&format!(
            "SELECT username, user_id, created, SYS_CONTEXT('USERENV','SESSION_USER') AS session_user_name
             FROM all_users WHERE username={account}"
        ), 1).await?;
        let row = rows
            .first()
            .ok_or_else(|| anyhow!("User {name} does not exist or is not visible"))?;
        let own = row[3].as_str() == Some(name);
        let mut info = ObjectDetailTab {
            tab_id: "info".into(),
            label: "Info".into(),
            kind: "kv".into(),
            columns: vec![],
            rows: vec![],
            text: None,
            kv: fields
                .iter()
                .zip(row)
                .take(3)
                .map(|(column, value)| {
                    (
                        column.name.clone(),
                        value
                            .as_str()
                            .map(str::to_owned)
                            .unwrap_or_else(|| value.to_string()),
                    )
                })
                .collect(),
        };
        // Keep ALL_USERS available to sessions without catalog privileges.
        let view = "DBA_USERS";
        if let Ok((columns, rows))=self.query_raw(&format!(
            "SELECT profile, default_tablespace, temporary_tablespace, account_status FROM {view} WHERE username={account}"
        ),1).await && let Some(values)=rows.first(){
            info.kv.extend(columns.iter().zip(values).filter_map(|(key,value)|Some((key.name.clone(),value.as_str()?.to_owned()))));
        }
        let mut tabs = vec![info];
        let catalog = |view: &str, key: &str| {
            if own {
                format!("USER_{view}")
            } else {
                format!("DBA_{view} WHERE {key}={account}")
            }
        };
        let grants = if own {
            "USER_TAB_PRIVS"
        } else {
            "DBA_TAB_PRIVS"
        };
        let delegate = if self.pre_12c {
            ""
        } else {
            ", delegate_option"
        };
        let roles = if own {
            format!(
                "SELECT granted_role, admin_option, default_role{delegate} FROM user_role_privs ORDER BY granted_role"
            )
        } else {
            format!(
                "SELECT granted_role,admin_option,default_role,LEVEL AS grant_depth,
                grantee, granted_role AS grant_path{delegate}
                FROM dba_role_privs START WITH grantee={account}
                CONNECT BY NOCYCLE PRIOR granted_role=grantee ORDER SIBLINGS BY granted_role"
            )
        };
        let queries = [
            ("role_grants", "Role Grants", roles),
            ("code_role_grants", "Code Role Grants", format!(
                "SELECT object_name, object_type, role FROM {} ORDER BY object_name, role",
                catalog("CODE_ROLE_PRIVS", "owner"))),
            ("system_privileges", "System Privileges", format!(
                "SELECT privilege, admin_option FROM {} ORDER BY privilege",
                catalog("SYS_PRIVS", "grantee"))),
            ("object_grants", "Object Grants", format!(
                "SELECT CASE WHEN grantee={account} THEN 'Received' ELSE 'Made' END AS direction,
                        owner, table_name, privilege, grantee, grantor, grantable, {}
                 FROM {grants} WHERE grantee={account} OR grantor={account}
                 ORDER BY direction DESC, owner, table_name, privilege, grantee",if self.pre_12c {"NULL AS type"}else{"type"})),
            ("column_grants","Column Grants", if own{
                "SELECT owner,table_name,column_name,privilege,grantable FROM user_col_privs_recd ORDER BY owner,table_name,column_name,privilege".into()
            }else{format!("SELECT owner,table_name,column_name,privilege,grantable FROM dba_col_privs WHERE grantee={account} ORDER BY owner,table_name,column_name,privilege")}),
            ("objects", "Objects", format!(
                "SELECT object_name, object_type, status, created, last_ddl_time FROM {}
                 ORDER BY object_type, object_name, object_id", catalog("OBJECTS", "owner"))),
            ("quotas", "Quotas", format!(
                "SELECT tablespace_name, bytes, max_bytes, blocks, max_blocks FROM {} ORDER BY tablespace_name",
                catalog("TS_QUOTAS", "username"))),
            ("resource_groups", "Resource Groups", format!(
                "SELECT granted_group, grant_option, initial_group FROM {} ORDER BY granted_group",
                catalog("RSRC_CONSUMER_GROUP_PRIVS", "grantee"))),
            ("proxies", "Proxies", format!(
                "SELECT proxy, client, authentication, authorization_constraint, role
                 FROM dba_proxies WHERE client={account} OR proxy={account} ORDER BY proxy, client, role")),
            ("container_data", "Container Data Restrictions", format!(
                "SELECT default_attr, owner, object_name, all_containers, container_name
                 FROM dba_container_data WHERE username={account} ORDER BY owner, object_name, container_name")),
        ];
        for (id, label, sql) in queries {
            let mut result = self
                .browser_rows(&sql, crate::db::SCHEMA_DETAIL_LIMIT)
                .await;
            if id == "role_grants"
                && !own
                && let Ok((_, rows)) = &mut result
            {
                role_paths(rows)?;
            }
            tabs.push(make_grid(id, label, result));
        }

        // Remove password verifiers in Oracle before sending DDL to the client.
        let ddl = self
            .query_raw(
                &format!(
                    "SELECT REGEXP_REPLACE(DBMS_METADATA.GET_DDL('USER', {account}),
             'IDENTIFIED BY VALUES ''[^'']*''', 'IDENTIFIED BY <password>', 1, 0, 'i') FROM dual"
                ),
                1,
            )
            .await;
        let (kind, text) = match ddl {
            Ok((_, rows)) => {
                let sql = rows
                    .first()
                    .and_then(|r| r.first())
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if sql.is_empty() || sql.to_ascii_uppercase().contains("BY VALUES") {
                    ("error", "User DDL unavailable.".to_owned())
                } else {
                    ("code", sql.to_owned())
                }
            }
            Err(error) => ("error", format!("User DDL · {error:#}")),
        };
        tabs.push(ObjectDetailTab {
            tab_id: "script".into(),
            label: "Script".into(),
            kind: kind.into(),
            columns: vec![],
            rows: vec![],
            text: Some(text),
            kv: vec![],
        });
        Ok(ObjectDetailResponse {
            owner: name.into(),
            name: name.into(),
            object_type: "USER".into(),
            active_tab: "system_privileges".into(),
            tabs,
        })
    }
}

pub(super) fn role_paths(rows: &mut [Vec<serde_json::Value>]) -> Result<()> {
    // ORDER SIBLINGS BY retains depth-first order. Build paths here
    // without SQL separator restrictions or VARCHAR2 truncation.
    let mut path = Vec::new();
    for row in rows {
        let depth = row[3].to_string().trim_matches('"').parse::<usize>()?;
        path.truncate(depth.saturating_sub(1));
        path.push(row[0].as_str().unwrap_or_default().to_owned());
        row[5] = serde_json::Value::String(path.join(" → "));
    }
    Ok(())
}
