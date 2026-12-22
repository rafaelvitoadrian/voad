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
        "SELECT con_id,name,open_mode,restricted,open_time FROM v$pdbs ORDER BY con_id",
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
