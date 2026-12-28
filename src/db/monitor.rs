// Independent sections keep a missing catalog grant local to the affected page.
pub(crate) const SECTIONS: &[(&str, &str)] = &[
    (
        "instance",
        "SELECT instance_name,host_name,version,status,startup_time,instance_role,logins FROM v$instance",
    ),
    (
        "database",
        "SELECT name,open_mode,log_mode,database_role,created,dbid,platform_name,force_logging FROM v$database",
    ),
    (
        "parameters",
        "SELECT name,value,isdefault,issys_modifiable,description FROM v$parameter ORDER BY name",
    ),
    (
        "sga",
        "SELECT name,ROUND(bytes/1048576,2) AS mb FROM v$sgainfo ORDER BY bytes DESC",
    ),
    (
        "nls",
        "SELECT parameter,value FROM nls_database_parameters ORDER BY parameter",
    ),
    (
        "pluggable_databases",
        "SELECT con_id,name,open_mode,restricted,open_time,dbid,SYS_CONTEXT('USERENV','CON_NAME') AS current_container FROM v$pdbs ORDER BY con_id",
    ),
    (
        "sessions",
        "SELECT username,status,machine,COUNT(*) AS sessions FROM v$session WHERE type='USER' GROUP BY username,status,machine ORDER BY 4 DESC",
    ),
    (
        "resources",
        "SELECT resource_name,current_utilization,max_utilization,limit_value FROM v$resource_limit ORDER BY resource_name",
    ),
    (
        "datafiles",
        "SELECT tablespace_name,file_name,ROUND(bytes/1048576,2) AS mb,autoextensible,status FROM dba_data_files ORDER BY tablespace_name,file_id",
    ),
    (
        "redo_logs",
        "SELECT group#,thread#,sequence#,ROUND(bytes/1048576,2) AS mb,archived,status FROM v$log ORDER BY thread#,group#",
    ),
    (
        "invalid_objects",
        "SELECT owner,object_name,object_type,status FROM all_objects WHERE status='INVALID' ORDER BY owner,object_type,object_name",
    ),
    (
        "services",
        "SELECT name,network_name,creation_date FROM v$services ORDER BY name",
    ),
    (
        "pool_area",
        "SELECT pool,name,ROUND(bytes/1048576,3) AS mb FROM v$sgastat WHERE pool IS NOT NULL ORDER BY bytes DESC",
    ),
    (
        "instances",
        "SELECT inst_id,instance_name,host_name,version,status,database_status,instance_role FROM gv$instance ORDER BY inst_id",
    ),
    (
        "space_usage",
        "SELECT tablespace_name,used_space,tablespace_size,ROUND(used_percent,2) AS pct_used FROM dba_tablespace_usage_metrics ORDER BY used_percent DESC",
    ),
    (
        "datafile_io",
        "SELECT d.name AS file_name,s.phyrds,s.phywrts,s.phyrds+s.phywrts AS total_io,s.phyblkrd,s.phyblkwrt FROM v$filestat s JOIN v$datafile d ON d.file#=s.file# ORDER BY total_io DESC",
    ),
    (
        "rollback_segments",
        "SELECT n.name,s.status,s.rssize,s.extents,s.xacts,s.gets,s.waits,s.writes FROM v$rollstat s JOIN v$rollname n ON n.usn=s.usn ORDER BY s.rssize DESC",
    ),
    (
        "top_sessions",
        "SELECT s.sid,s.serial#,s.username,s.osuser,s.schemaname,s.status,s.sql_id,s.prev_sql_id,t.value AS cpu_time FROM v$session s JOIN v$sesstat t ON t.sid=s.sid JOIN v$statname n ON n.statistic#=t.statistic# WHERE n.name='CPU used by this session' AND s.type='USER' ORDER BY t.value DESC",
    ),
    (
        "redo_members",
        "SELECT group#,type,member,status,is_recovery_dest_file FROM v$logfile ORDER BY group#,member",
    ),
    (
        "log_switches",
        "SELECT thread#,TRUNC(first_time) AS log_day,COUNT(*) AS switches FROM v$log_history GROUP BY thread#,TRUNC(first_time) ORDER BY log_day DESC",
    ),
    (
        "options",
        "SELECT parameter,value FROM v$option ORDER BY parameter",
    ),
    (
        "system_waits",
        "SELECT event,total_waits,time_waited,average_wait,wait_class FROM v$system_event WHERE wait_class <> 'Idle' ORDER BY time_waited DESC",
    ),
];
type Check = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);
pub(crate) const CHECKS: &[Check] = &[
    (
        "hc_invalid_objs",
        "Schema integrity",
        "Invalid objects",
        "SELECT count(*) FROM all_objects WHERE status='INVALID'",
        "WARNING",
        "Check compilation errors before recompiling invalid objects.",
    ),
    (
        "hc_ts_space",
        "Storage",
        "Tablespaces at least 90% full",
        "SELECT count(*) FROM dba_tablespace_usage_metrics WHERE used_percent>=90",
        "WARNING",
        "Review available disk space and datafile limits.",
    ),
    (
        "hc_blocking_locks",
        "Sessions",
        "Sessions waiting for a blocker",
        "SELECT count(*) FROM v$session WHERE blocking_session_status='VALID'",
        "CRITICAL",
        "Inspect blockers and waiters in Session Browser.",
    ),
    (
        "hc_archivelog",
        "Recovery",
        "Databases without ARCHIVELOG",
        "SELECT count(*) FROM v$database WHERE log_mode <> 'ARCHIVELOG'",
        "WARNING",
        "Review recovery requirements and backup policy.",
    ),
    (
        "hc_unusable",
        "Schema integrity",
        "Unusable indexes",
        "SELECT count(*) FROM all_indexes WHERE status='UNUSABLE'",
        "WARNING",
        "Inspect index definitions and affected partitions.",
    ),
    (
        "hc_disabled",
        "Schema integrity",
        "Disabled foreign keys",
        "SELECT count(*) FROM all_constraints WHERE constraint_type='R' AND status='DISABLED'",
        "WARNING",
        "Verify the reason before re-enabling constraints.",
    ),
    (
        "hc_jobs",
        "Scheduler",
        "Failed or broken jobs",
        "SELECT count(*) FROM all_scheduler_jobs WHERE state IN ('FAILED','BROKEN')",
        "WARNING",
        "Inspect the job run log and next scheduled start.",
    ),
    (
        "hc_files",
        "Storage",
        "Files requiring recovery",
        "SELECT count(*) FROM v$recover_file",
        "CRITICAL",
        "Inspect recovery status with the database administrator.",
    ),
    (
        "hc_temp",
        "Storage",
        "Tempfiles offline",
        "SELECT count(*) FROM v$tempfile WHERE status='OFFLINE'",
        "WARNING",
        "Check tempfile status and available space.",
    ),
    (
        "hc_expired",
        "Security",
        "Expired accounts",
        "SELECT count(*) FROM dba_users WHERE account_status LIKE 'EXPIRED%' AND oracle_maintained='N'",
        "WARNING",
        "Review account ownership and expiry policy.",
    ),
    (
        "hc_stats",
        "Statistics",
        "Stale table statistics",
        "SELECT count(*) FROM user_tab_statistics WHERE object_type='TABLE' AND stale_stats='YES'",
        "WARNING",
        "Review changes since last collection.",
    ),
    (
        "hc_indexes",
        "Schema integrity",
        "Unusable index partitions",
        "SELECT count(*) FROM user_ind_partitions WHERE status='UNUSABLE'",
        "WARNING",
        "Review the affected partitions before rebuilding.",
    ),
    (
        "hc_resources",
        "Capacity",
        "Resources at 90% of limit",
        "SELECT count(*) FROM v$resource_limit WHERE current_utilization>=0.9*CASE WHEN REGEXP_LIKE(TRIM(limit_value),'^[0-9]+$') THEN NULLIF(TO_NUMBER(limit_value),0) END",
        "WARNING",
        "Review current load and resource limits.",
    ),
    (
        "hc_segments",
        "Storage",
        "Extents near segment maximum",
        "SELECT count(*) FROM user_segments WHERE max_extents>0 AND extents>=0.9*max_extents",
        "WARNING",
        "Review segment extent limits.",
    ),
    (
        "hc_errors",
        "Schema integrity",
        "Stored objects with compilation errors",
        "SELECT count(*) FROM (SELECT DISTINCT name,type FROM user_errors WHERE attribute='ERROR')",
        "WARNING",
        "Review compiler diagnostics.",
    ),
    (
        "hc_redo",
        "Recovery",
        "Redo groups without multiplexing",
        "SELECT count(*) FROM v$log WHERE members<2",
        "WARNING",
        "Review redo member placement and redundancy.",
    ),
];

// Capture only work explicitly scoped by a database tool. No bind values or connection data.
pub(crate) struct Trace {
    pub sql: String,
    pub elapsed: u64,
    pub ok: bool,
}
tokio::task_local! {
    pub(crate) static TRACE: std::cell::RefCell<Vec<Trace>>;
}
pub(crate) async fn traced<T, E>(
    sql: &str,
    f: impl std::future::Future<Output = Result<T, E>>,
) -> Result<T, E> {
    let start = std::time::Instant::now();
    let result = f.await;
    let _ = TRACE.try_with(|t| {
        t.borrow_mut().push(Trace {
            sql: sql.into(),
            elapsed: start.elapsed().as_millis() as u64,
            ok: result.is_ok(),
        })
    });
    result
}

pub(crate) fn sensitive(sql: &str) -> bool {
    let mut prior = false;
    for t in crate::sql_engine::code_tokens(sql) {
        let word = t.as_str();
        if word.starts_with("/*") || word.starts_with("--") {
            continue;
        }
        if prior && word.eq_ignore_ascii_case("by") {
            return true;
        }
        if matches!(
            word.to_ascii_uppercase().as_str(),
            "PASSWORD" | "DBMS_CREDENTIAL" | "CREATE_CREDENTIAL" | "WALLET_PASSWORD"
        ) {
            return true;
        }
        prior = word.eq_ignore_ascii_case("identified");
    }
    sql.lines().any(|l| {
        matches!(
            l.split_whitespace()
                .next()
                .unwrap_or("")
                .to_ascii_uppercase()
                .as_str(),
            "CONNECT" | "CONN"
        )
    })
}

pub(crate) fn substitute(sql: &str, values: &[oracle_rs::Value]) -> String {
    use oracle_rs::Value;
    if values.is_empty() || sensitive(sql) {
        return sql.into();
    }
    let tokens = crate::sql_engine::code_tokens(sql)
        .filter(|m| m.as_str().starts_with(':') && m.as_str().len() > 1)
        .collect::<Vec<_>>();
    if tokens.len() != values.len() {
        return sql.into();
    }
    let mut result = String::new();
    let mut from = 0;
    for (token, value) in tokens.into_iter().zip(values) {
        result.push_str(&sql[from..token.start()]);
        let key = token.as_str().to_ascii_lowercase();
        if ["pass", "secret", "token", "pwd", "key", "credential"]
            .iter()
            .any(|k| key.contains(k))
        {
            result.push_str(token.as_str());
        } else {
            let v = match value {
                Value::Null => "NULL".into(),
                Value::Date(d) => format!(
                    "TO_DATE('{:04}-{:02}-{:02} {:02}:{:02}:{:02}', 'YYYY-MM-DD HH24:MI:SS')",
                    d.year, d.month, d.day, d.hour, d.minute, d.second
                ),
                Value::Timestamp(d) if d.tz_hour_offset == 0 && d.tz_minute_offset == 0 => format!(
                    "TIMESTAMP '{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:06}'",
                    d.year, d.month, d.day, d.hour, d.minute, d.second, d.microsecond
                ),
                Value::Bytes(v) if v.len() <= 512 => format!(
                    "HEXTORAW('{}')",
                    v.iter().map(|b| format!("{b:02X}")).collect::<String>()
                ),
                Value::Integer(n) => n.to_string(),
                Value::Float(n) if n.is_finite() => n.to_string(),
                Value::String(s) if s.len() <= 1024 => format!("'{}'", s.replace('\'', "''")),
                _ => token.as_str().to_owned(),
            };
            result.push_str(&v);
        }
        from = token.end();
    }
    result.push_str(&sql[from..]);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn binds_and_credentials() {
        use oracle_rs::types::{OracleDate, OracleTimestamp};
        assert_eq!(
            substitute(
                "select :d,:ts from dual",
                &[
                    Value::Date(OracleDate::new(2024, 2, 29, 1, 2, 3)),
                    Value::Timestamp(OracleTimestamp::new(2025, 1, 3, 4, 5, 6, 1234)),
                ]
            ),
            "select TO_DATE('2024-02-29 01:02:03', 'YYYY-MM-DD HH24:MI:SS'),TIMESTAMP '2025-01-03 04:05:06.001234' from dual"
        );
        assert_eq!(
            substitute(
                "select :d,:pwd from dual",
                &[
                    oracle_rs::Value::Bytes(vec![0, 255]),
                    oracle_rs::Value::Bytes(vec![1])
                ]
            ),
            "select HEXTORAW('00FF'),:pwd from dual"
        );
        use oracle_rs::Value;
        assert_eq!(
            substitute(
                "select ':b',:x,:p from dual",
                &[Value::String("O'Brien".into()), Value::Integer(3)]
            ),
            "select ':b','O''Brien',3 from dual"
        );
        assert_eq!(
            substitute(
                "select :password from dual",
                &[Value::String("not logged".into())]
            ),
            "select :password from dual"
        );
        assert!(sensitive("alter user u identified /* test */ by secret"));
        assert!(!sensitive("select 'identified by' from dual"));
        assert_eq!(
            substitute("select :a,:b from dual", &[Value::Null]),
            "select :a,:b from dual"
        );
    }
}
