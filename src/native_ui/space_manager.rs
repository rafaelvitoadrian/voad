// TFRMTABLESPACES, TSPACEMANAGERSETUPFORM, TSPACEMANFORECASTFORM.
use super::{grid_analysis::PrintPreview, menu_tools::Task, tool_files::Output, *};
use crate::db::OracleBackend;
use anyhow::{Context as _, Result, ensure};
use serde_json::Value;
use std::collections::BTreeSet;

const GRANTS: [&str; 6] = [
    "CREATE JOB",
    "CREATE TABLE",
    "SELECT ON SYS.DBA_TABLESPACES",
    "SELECT ON SYS.DBA_DATA_FILES",
    "SELECT ON SYS.DBA_FREE_SPACE",
    "SELECT ON SYS.V_$FILESTAT",
];
const INSPECT: &str = r#"SELECT USER,SYS_CONTEXT('USERENV','CURRENT_SCHEMA'),SYS_CONTEXT('USERENV','CON_NAME'),
 (SELECT COUNT(*) FROM user_tables WHERE table_name='VOAD_SM_HISTORY'),
 (SELECT COUNT(*) FROM user_tab_columns WHERE table_name='VOAD_SM_HISTORY' AND column_name='VOAD_SM_V1'),
 j.state,j.comments,TO_CHAR(j.next_run_date,'YYYY-MM-DD HH24:MI'),j.repeat_interval,
 TO_CHAR(CURRENT_TIMESTAMP+INTERVAL '5' MINUTE,'YYYY-MM-DD HH24:MI'),
 TO_CHAR(j.start_date,'YYYY-MM-DD HH24:MI'), j.enabled,
 (SELECT COUNT(*) FROM user_sys_privs WHERE privilege='CREATE JOB'),
 (SELECT COUNT(*) FROM user_sys_privs WHERE privilege='CREATE TABLE'),
 (SELECT COUNT(*) FROM user_tab_privs_recd WHERE owner='SYS' AND table_name='DBA_TABLESPACES' AND privilege='SELECT'),
 (SELECT COUNT(*) FROM user_tab_privs_recd WHERE owner='SYS' AND table_name='DBA_DATA_FILES' AND privilege='SELECT'),
 (SELECT COUNT(*) FROM user_tab_privs_recd WHERE owner='SYS' AND table_name='DBA_FREE_SPACE' AND privilege='SELECT'),
 (SELECT COUNT(*) FROM user_tab_privs_recd WHERE owner='SYS' AND table_name='V_$FILESTAT' AND privilege='SELECT'),TO_CHAR(j.start_date,'TZR')
 FROM dual LEFT JOIN user_scheduler_jobs j ON j.job_name='VOAD_SM_COLLECT'"#;
const CREATE: &str = "CREATE TABLE VOAD_SM_HISTORY (voad_sm_v1 DATE NOT NULL, ts_name VARCHAR2(128) NOT NULL, file_id NUMBER NOT NULL, file_path VARCHAR2(1024) NOT NULL, allocated_mb NUMBER NOT NULL, used_mb NUMBER NOT NULL, reads NUMBER, writes NUMBER, PRIMARY KEY(voad_sm_v1,file_id))";
const DROP_JOB: &str = "BEGIN DBMS_SCHEDULER.DROP_JOB('VOAD_SM_COLLECT', force=>FALSE); END;";
const DROP_TABLE: &str = "DROP TABLE VOAD_SM_HISTORY";
const PROBE: &str = "SELECT d.file_id,t.block_size,f.bytes,v.phyrds FROM sys.dba_data_files d JOIN sys.dba_tablespaces t ON t.tablespace_name=d.tablespace_name LEFT JOIN sys.dba_free_space f ON f.file_id=d.file_id LEFT JOIN sys.v_$filestat v ON v.file#=d.file_id WHERE 1=0";
const SAMPLE: &str = r#"INSERT INTO VOAD_SM_HISTORY(voad_sm_v1,ts_name,file_id,file_path,allocated_mb,used_mb,reads,writes)
 SELECT SYSDATE,d.tablespace_name,d.file_id,d.file_name,d.bytes/1048576,
 (d.bytes-NVL(f.free_bytes,0))/1048576,v.phyrds,v.phywrts
 FROM sys.dba_data_files d
 JOIN sys.dba_tablespaces t ON t.tablespace_name=d.tablespace_name
 LEFT JOIN (SELECT file_id,SUM(bytes) free_bytes FROM sys.dba_free_space GROUP BY file_id) f ON f.file_id=d.file_id
 LEFT JOIN sys.v_$filestat v ON v.file#=d.file_id
 WHERE d.online_status IN ('ONLINE','SYSTEM') AND t.status IN ('ONLINE','READ ONLY')"#;
// A hole below the last extent is not reclaimable by resizing a datafile.
const RECLAIM: &str = r#"SELECT d.file_id,d.file_name,d.tablespace_name,t.bigfile,d.bytes,
 GREATEST(2,CEIL((d.bytes-d.user_bytes)/1048576),
 CEIL(NVL(h.end_block,0)*t.block_size/1048576),
 CEIL(f.block_id*t.block_size/1048576)) min_mb,
 SYS_CONTEXT('USERENV','CON_NAME'),v.creation_change#
 FROM sys.dba_data_files d JOIN sys.dba_tablespaces t ON t.tablespace_name=d.tablespace_name
 JOIN sys.v_$datafile v ON v.file#=d.file_id AND v.name=d.file_name
 JOIN sys.dba_free_space f ON f.file_id=d.file_id AND f.block_id+f.blocks>=d.blocks
 LEFT JOIN (SELECT file_id,MAX(block_id+blocks) end_block FROM sys.dba_extents GROUP BY file_id) h ON h.file_id=d.file_id
 WHERE t.contents='PERMANENT' AND t.status='ONLINE' AND d.online_status='ONLINE'
 AND d.status='AVAILABLE' AND d.tablespace_name NOT IN ('SYSTEM','SYSAUX')"#;
fn literal(v: &str) -> String {
    crate::db::sql_literal(&Value::from(v))
}
fn field(row: &[Value], i: usize) -> Result<&str> {
    row.get(i)
        .and_then(Value::as_str)
        .context("Incomplete catalog result")
}
fn number(row: &[Value], i: usize) -> Result<u64> {
    row.get(i)
        .and_then(Value::as_u64)
        .context("Invalid catalog number")
}
#[derive(Clone, Debug, PartialEq)]
struct File {
    id: u64,
    path: String,
    space: String,
    big: bool,
    bytes: u64,
    min: u64,
    container: String,
    creation: u64,
}
impl File {
    fn row(r: &[Value]) -> Result<Self> {
        let f = Self {
            id: number(r, 0)?,
            path: field(r, 1)?.into(),
            space: field(r, 2)?.into(),
            big: field(r, 3)? == "YES",
            bytes: number(r, 4)?,
            min: number(r, 5)?,
            container: field(r, 6)?.into(),
            creation: number(r, 7)?,
        };
        ensure!(
            f.min > 0 && !f.path.is_empty() && !f.path.chars().any(char::is_control),
            "Invalid datafile identity"
        );
        Ok(f)
    }
    fn ddl(&self) -> String {
        let target = if self.big {
            format!("TABLESPACE {}", crate::db::sql_identifier(&self.space))
        } else {
            format!("DATABASE DATAFILE {}", literal(&self.path))
        };
        format!("ALTER {target} RESIZE {}M", self.min)
    }
    fn reclaim(&self) -> u64 {
        self.bytes.saturating_sub(self.min.saturating_mul(1048576))
    }
}
async fn files(db: &dyn OracleBackend, id: Option<u64>) -> Result<Vec<File>> {
    let condition = id
        .map(|n| format!(" AND d.file_id={n}"))
        .unwrap_or_default();
    let rows = db
        .execute_statement(&format!("{RECLAIM}{condition} ORDER BY d.file_id"), 10001)
        .await?
        .rows;
    ensure!(
        rows.len() <= 10000,
        "More than 10,000 datafiles. No resize performed."
    );
    rows.iter()
        .map(|r| File::row(r))
        .filter(|f| !matches!(f,Ok(x) if x.reclaim()==0))
        .collect()
}
#[derive(Clone, PartialEq, Debug, Default)]
struct Status {
    missing: Vec<String>,
    owner: String,
    container: String,
    table: bool,
    job: Option<String>,
    next: String,
    start: String,
    zone: String,
    enabled: bool,
    interval: String,
    retention: String,
}
async fn inspect(db: &dyn OracleBackend) -> Result<Status> {
    let result = db.execute_statement(INSPECT, 1).await?;
    let r = result.rows.first().context("Cannot identify schema")?;
    let owner = field(r, 0)?;
    ensure!(
        owner == field(r, 1)?,
        "Switch back to your login schema before managing collection."
    );
    let table = number(r, 3)? > 0;
    ensure!(
        !table || number(r, 4)? == 1,
        "VOAD_SM_HISTORY belongs to another application. No changes made."
    );
    let job = field(r, 5).ok().map(String::from);
    let retention = if job.is_some() {
        field(r, 6)?
            .strip_prefix("VOAD Space Manager v1 ")
            .context("Foreign job VOAD_SM_COLLECT. No changes made.")?
            .to_string()
    } else {
        String::new()
    };
    let mut missing = vec![];
    for (i, name) in GRANTS.into_iter().enumerate() {
        if number(r, 12 + i)? == 0 {
            missing.push(name.to_owned());
        }
    }
    Ok(Status {
        missing,
        owner: owner.into(),
        container: field(r, 2)?.into(),
        table,
        job,
        next: field(r, 7).unwrap_or("—").into(),
        start: field(r, 10).or_else(|_| field(r, 9))?.into(),
        zone: field(r, 18).unwrap_or_default().into(),
        enabled: field(r, 11).ok() == Some("TRUE"),
        interval: field(r, 8).unwrap_or_default().into(),
        retention,
    })
}
#[derive(Clone, PartialEq, Debug)]
struct Settings {
    custom: String,
    frequency: usize,
    initial: bool,
    start: String,
    zone: String,
    interval: u32,
    retention: u32,
    unit: usize,
    active: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            start: String::new(),
            zone: String::new(),
            interval: 1,
            custom: String::new(),
            frequency: 0,
            initial: false,
            retention: 30,
            unit: 0,
            active: false,
        }
    }
}
const PERIODS: [&str; 4] = ["DAILY", "WEEKLY", "MONTHLY", "HOURLY"];
const UNITS: [&str; 3] = ["Days", "Weeks", "Months"];
impl Settings {
    fn load(s: &Status) -> Self {
        let mut v = Self {
            start: s.start.clone(),
            zone: s.zone.clone(),
            active: s.enabled,
            ..Default::default()
        };
        if let Some((freq, n)) = s
            .interval
            .strip_prefix("FREQ=")
            .and_then(|v| v.split_once(";INTERVAL="))
        {
            v.frequency = PERIODS.iter().position(|x| *x == freq).unwrap_or_default();
            v.interval = n.parse().unwrap_or(1);
        }
        if !s.interval.is_empty() && v.calendar().ok().as_ref() != Some(&s.interval) {
            v.frequency = PERIODS.len();
            v.custom = s.interval.clone();
        }
        if let Some((n, u)) = s.retention.split_once(' ') {
            v.retention = n.parse().unwrap_or(30);
            v.unit = UNITS.iter().position(|&x| x == u).unwrap_or_default();
        }
        v
    }
    fn action(&self) -> Result<String> {
        ensure!(
            (1..=100).contains(&self.retention) && self.unit < 3,
            "Retention must be 1–100 days, weeks or months."
        );
        let cutoff = match self.unit {
            0 => format!("SYSDATE-{}", self.retention),
            1 => format!("SYSDATE-{}", self.retention * 7),
            _ => format!("ADD_MONTHS(SYSDATE,-{})", self.retention),
        };
        Ok(format!(
            "BEGIN\n {SAMPLE};\n DELETE FROM VOAD_SM_HISTORY WHERE voad_sm_v1 < {cutoff};\nEND;"
        ))
    }
    fn start_sql(&self) -> Result<String> {
        let dt = chrono::NaiveDateTime::parse_from_str(&self.start, "%Y-%m-%d %H:%M")
            .context("Enter a start date in YYYY-MM-DD HH:MM format.")?;
        let zone = self.zone.trim();
        ensure!(
            zone.len() <= 64
                && zone
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"/:+-_".contains(&b)),
            "Use a time zone region or UTC offset."
        );
        let zone = if zone.is_empty() {
            "SESSIONTIMEZONE".into()
        } else {
            literal(zone)
        };
        Ok(format!(
            "FROM_TZ(TO_TIMESTAMP('{}','YYYY-MM-DD HH24:MI'),{zone})",
            dt.format("%Y-%m-%d %H:%M")
        ))
    }
    fn calendar(&self) -> Result<String> {
        if self.frequency == PERIODS.len() {
            let rule = self.custom.trim().to_ascii_uppercase();
            ensure!(
                (rule.starts_with("FREQ=")
                    || rule.split(',').all(|item| {
                        let parts = item.trim().split('.').collect::<Vec<_>>();
                        parts.len() <= 2
                            && parts.iter().all(|x| {
                                x.starts_with(|c: char| c.is_ascii_alphabetic())
                                    && x.bytes()
                                        .all(|b| b.is_ascii_alphanumeric() || b"_#$".contains(&b))
                            })
                    }))
                    && rule.len() <= 255
                    && rule
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b" =;,+-_/.#$".contains(&b))
                    && (!rule.contains('=')
                        || rule
                            .split(';')
                            .all(
                                |s| s.split_once('=').is_some_and(|(k, v)| !k.trim().is_empty()
                                    && !v.trim().is_empty()
                                    && !v.contains('='))
                            )),
                "Enter FREQ=… or a list of named schedules (up to 255 characters)."
            );
            return Ok(rule);
        }
        Ok(format!(
            "FREQ={};INTERVAL={}",
            PERIODS.get(self.frequency).context("Invalid schedule")?,
            self.interval
        ))
    }
    async fn validate_calendar(&self, db: &dyn OracleBackend) -> Result<()> {
        let sql = format!(
            "DECLARE d TIMESTAMP WITH TIME ZONE := {}; n TIMESTAMP WITH TIME ZONE; BEGIN DBMS_SCHEDULER.EVALUATE_CALENDAR_STRING({},d,GREATEST(SYSTIMESTAMP,d-INTERVAL '1' SECOND),n); IF n IS NULL THEN RAISE_APPLICATION_ERROR(-20001,'No future run'); END IF; END;",
            self.start_sql()?,
            literal(&self.calendar()?)
        );
        db.execute_statement(&sql, 1)
            .await
            .context("Calendar rejected before changing the job")?;
        Ok(())
    }
    fn job(&self) -> Result<String> {
        ensure!(
            (1..=99).contains(&self.interval),
            "Use an interval of 1–99."
        );
        let action = literal(&self.action()?);
        Ok(format!(
            "BEGIN DBMS_SCHEDULER.CREATE_JOB(job_name=>'VOAD_SM_COLLECT',job_type=>'PLSQL_BLOCK',job_action=>{action},start_date=>{},repeat_interval=>{},enabled=>{},auto_drop=>FALSE,comments=>'VOAD Space Manager v1 {} {}'); END;",
            self.start_sql()?,
            literal(&self.calendar()?),
            if self.active { "TRUE" } else { "FALSE" },
            self.retention,
            UNITS[self.unit]
        ))
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Op {
    Create,
    Edit,
    Drop,
    Collect,
}
#[derive(Clone)]
enum Plan {
    Access(Box<Status>, usize, bool),
    Shrink(Vec<File>),
    Setup(Box<Status>, Op, Settings),
}
impl Plan {
    async fn change_access(
        &self,
        admin: &dyn OracleBackend,
        owner: &dyn OracleBackend,
    ) -> Result<String> {
        let Self::Access(saved, idx, grant) = self else {
            anyhow::bail!("Select a privilege.")
        };
        let sql = self.statements()?.remove(0);
        let current = inspect(owner).await?;
        ensure!(
            current.owner == saved.owner
                && current.container == saved.container
                && current.missing == saved.missing
                && current.job == saved.job
                && current.enabled == saved.enabled,
            "Owner, grants or job changed. Reload status."
        );
        ensure!(
            identity(admin).await?.3 != current.owner,
            "Select a different owner."
        );
        if let Err(error) = crate::db::monitor::traced(&sql, admin.execute_statement(&sql, 1)).await
        {
            if error.to_string().contains("ORA-01031") {
                let hint = if GRANTS[*idx].starts_with("SELECT") {
                    if *grant {
                        "Check GRANT OPTION for this SYS view."
                    } else {
                        "Use the original grantor or an authorized administrator."
                    }
                } else {
                    "Check ADMIN OPTION for this system privilege."
                };
                anyhow::bail!("{error} · {} · {hint}", GRANTS[*idx]);
            }
            return Err(error);
        }
        let after = inspect(owner)
            .await
            .context("DDL executed. Reload owner privileges to verify.")?;
        ensure!(
            after.owner == current.owner
                && after.container == current.container
                && after.missing.iter().any(|g| g == GRANTS[*idx]) != *grant,
            "Grant state could not be verified. Reload status."
        );
        Ok(format!("Verified {} for {}.", GRANTS[*idx], current.owner))
    }
    fn statements(&self) -> Result<Vec<String>> {
        if let Self::Access(s, idx, grant) = self {
            let privilege = *GRANTS.get(*idx).context("Unknown privilege")?;
            ensure!(
                !s.owner.is_empty()
                    && !matches!(s.owner.as_str(), "SYS" | "SYSTEM" | "PUBLIC")
                    && !s.owner.chars().any(char::is_control),
                "Choose a collection owner."
            );
            ensure!(
                s.missing.iter().any(|g| g == privilege) == *grant,
                "Reload the grants."
            );
            ensure!(
                *grant || (!s.enabled && s.job.as_deref() != Some("RUNNING")),
                "Disable the collection job and wait for it to stop before revoking access."
            );
            let owner = crate::db::sql_identifier(&s.owner);
            return Ok(vec![if *grant {
                format!("GRANT {privilege} TO {owner}")
            } else {
                format!("REVOKE {privilege} FROM {owner}")
            }]);
        }
        let Self::Setup(s, op, v) = self else {
            if let Self::Shrink(f) = self {
                ensure!(!f.is_empty(), "Select at least one file.");
                return Ok(f.iter().map(File::ddl).collect());
            }
            unreachable!()
        };
        let mut sql = vec![];
        if *op == Op::Collect {
            ensure!(s.table, "Create history first.");
            return Ok(vec![format!("BEGIN {SAMPLE}; END;")]);
        }
        if s.job.is_some() {
            sql.push(DROP_JOB.into());
        }
        if s.table && matches!(op, Op::Create | Op::Drop) {
            sql.push(DROP_TABLE.into());
        }
        if *op == Op::Create {
            sql.push(CREATE.into());
            if v.initial {
                sql.push(format!("BEGIN {SAMPLE}; COMMIT; END;"));
            }
        }
        if *op == Op::Edit {
            ensure!(s.table, "Create history first.");
        }
        if *op != Op::Drop {
            sql.push(v.job()?);
        }
        ensure!(!sql.is_empty(), "No Space Manager objects found.");
        Ok(sql)
    }
    async fn apply(&self, db: &dyn OracleBackend) -> Result<String> {
        let sql = self.statements()?;
        ensure!(
            !matches!(self, Self::Access(..)),
            "Privilege changes require a separate administrator connection."
        );
        if let Self::Setup(s, op, settings) = self {
            let now = inspect(db).await?;
            ensure!(
                s.owner == now.owner
                    && s.container == now.container
                    && s.table == now.table
                    && s.job == now.job
                    && s.retention == now.retention
                    && s.interval == now.interval
                    && s.enabled == now.enabled
                    && (s.job.is_none() || s.start == now.start),
                "Server settings changed. Reload status before applying."
            );
            if matches!(op, Op::Edit | Op::Create) {
                settings.validate_calendar(db).await?;
                ensure!(
                    !now.missing
                        .iter()
                        .any(|g| g == "CREATE JOB" || (*op == Op::Create && g == "CREATE TABLE")),
                    "Missing CREATE privileges. Review Required privileges before changing existing objects."
                );
            }
            if *op != Op::Drop {
                db.execute_statement(PROBE, 1).await.context(
                    "Check access to data files, tablespaces, free space and file statistics",
                )?;
            }
        }
        for (i, cmd) in sql.iter().enumerate() {
            if let Self::Shrink(targets) = self {
                let f = &targets[i];
                let current = files(db, Some(f.id)).await.with_context(|| {
                    format!("After {i} completed changes, cannot recheck {}", f.path)
                })?;
                ensure!(
                    current.as_slice() == std::slice::from_ref(f),
                    "{} changed. Stopped after {i} successful changes. Recalculate before retrying.",
                    f.path
                );
            }
            crate::db::monitor::traced(cmd,db.execute_statement(cmd,1)).await.with_context(||format!("Step {} of {} failed after {i} completed steps. Check committed changes before retrying",i+1,sql.len()))?;
            if let Self::Shrink(targets) = self {
                let f = &targets[i];
                let r=db.execute_statement(&format!("SELECT bytes FROM sys.dba_data_files WHERE file_id={} AND file_name={}",f.id,literal(&f.path)),1).await.with_context(||format!("Step {} executed. Check file size manually",i+1))?;
                ensure!(
                    r.rows.first().and_then(|r| r[0].as_u64()) == Some(f.min * 1048576),
                    "Resize executed but size not verified for {}. Batch stopped.",
                    f.path
                );
            }
        }
        Ok(match self {
            Self::Shrink(_) => format!("Resized and verified {} file(s).", sql.len()),
            Self::Setup(_, Op::Collect, _) => {
                "Collected a sample. Commit to keep it or roll back to discard it.".into()
            }
            _ => "Space Manager settings applied. Reload status to verify.".into(),
        })
    }
}

#[derive(Default, Clone, PartialEq)]
struct Scope {
    space: String,
    file: String,
}
#[derive(Clone, Debug)]
struct Point {
    day: f64,
    date: String,
    mb: f64,
    allocated: f64,
    reads: f64,
    writes: f64,
}
async fn load_history(db: &dyn OracleBackend, scope: &Scope) -> Result<Vec<Point>> {
    let mut sql="SELECT voad_sm_v1-DATE '1970-01-01',TO_CHAR(voad_sm_v1,'YYYY-MM-DD HH24:MI:SS'),SUM(used_mb),SUM(allocated_mb),NVL(SUM(reads),0),NVL(SUM(writes),0) FROM VOAD_SM_HISTORY WHERE 1=1".to_owned();
    if !scope.space.is_empty() {
        sql.push_str(&format!(" AND ts_name={}", literal(&scope.space)));
    }
    if !scope.file.is_empty() {
        sql.push_str(&format!(" AND file_path={}", literal(&scope.file)));
    }
    sql.push_str(" GROUP BY voad_sm_v1 ORDER BY voad_sm_v1 DESC");
    let out = db.execute_statement(&sql, 10001).await?;
    ensure!(
        out.rows.len() <= 10000,
        "Over 10,000 snapshots. Narrow the selection."
    );
    out.rows
        .iter()
        .rev()
        .map(|r| {
            let val = |i: usize| {
                r.get(i)
                    .and_then(Value::as_f64)
                    .context("Invalid space sample")
            };
            Ok(Point {
                day: val(0)?,
                date: field(r, 1)?.into(),
                mb: val(2)?,
                allocated: val(3)?,
                reads: val(4)?,
                writes: val(5)?,
            })
        })
        .collect()
}
fn forecast(samples: &[Point], days: u32) -> Option<(f64, f64)> {
    if samples.len() < 2 || days == 0 {
        return None;
    }
    let n = samples.len() as f64;
    let x = samples.iter().map(|p| p.day).sum::<f64>() / n;
    let y = samples.iter().map(|p| p.mb).sum::<f64>() / n;
    let xx = samples.iter().map(|p| (p.day - x).powi(2)).sum::<f64>();
    if xx <= f64::EPSILON {
        return None;
    }
    let rate = samples
        .iter()
        .map(|p| (p.day - x) * (p.mb - y))
        .sum::<f64>()
        / xx;
    let value = y + rate * (samples.last()?.day + days as f64 - x);
    (rate.is_finite() && value.is_finite()).then_some((rate, value.max(0.)))
}
// Role privileges can explain an interactive SELECT, but never satisfy
// the direct grant check for the collection job.
const ACCESS: &str = r#"SELECT 'Default tablespace: '||u.default_tablespace||' · '||
 CASE WHEN EXISTS (SELECT 1 FROM session_privs WHERE privilege='UNLIMITED TABLESPACE') OR q.max_bytes=-1 THEN 'unlimited'
 WHEN q.max_bytes IS NULL THEN 'no quota'
 ELSE TO_CHAR(ROUND(q.bytes/1048576,2))||' of '||TO_CHAR(ROUND(q.max_bytes/1048576,2))||' MB used' END AS detail
 FROM user_users u LEFT JOIN user_ts_quotas q ON q.tablespace_name=u.default_tablespace
 UNION ALL SELECT DISTINCT 'Role '||r.role||' · '||r.privilege FROM role_sys_privs r
 JOIN session_roles s ON r.role=s.role WHERE r.privilege IN ('CREATE TABLE','CREATE JOB','SELECT ANY DICTIONARY')
 UNION ALL SELECT DISTINCT 'Role '||r.role||' · SELECT ON SYS.'||r.table_name FROM role_tab_privs r
 JOIN session_roles s ON r.role=s.role WHERE r.owner='SYS' AND r.privilege='SELECT'
 AND r.table_name IN ('DBA_TABLESPACES','DBA_DATA_FILES','DBA_FREE_SPACE','V_$FILESTAT')
 UNION ALL SELECT 'Session · SELECT ANY DICTIONARY' FROM session_privs WHERE privilege='SELECT ANY DICTIONARY'
 ORDER BY 1"#;
async fn access(db: &dyn OracleBackend) -> Result<Vec<String>> {
    let data = db.execute_statement(ACCESS, 501).await?;
    ensure!(
        data.rows.len() <= 500,
        "More than 500 matching grants. Narrow the enabled roles."
    );
    data.rows
        .iter()
        .map(|r| field(r, 0).map(str::to_owned))
        .collect()
}
impl Settings {
    async fn next_runs(&self, db: &dyn OracleBackend) -> Result<Vec<String>> {
        let sql = format!(
            r#"WITH FUNCTION upcoming RETURN VARCHAR2 IS
          d TIMESTAMP WITH TIME ZONE := {};
          prev TIMESTAMP WITH TIME ZONE := GREATEST(SYSTIMESTAMP,d-INTERVAL '1' SECOND);
          n TIMESTAMP WITH TIME ZONE;
          times VARCHAR2(512);
        BEGIN
          FOR i IN 1..5 LOOP
            DBMS_SCHEDULER.EVALUATE_CALENDAR_STRING({},d,prev,n);
            EXIT WHEN n IS NULL;
            times:=times||TO_CHAR(n,'YYYY-MM-DD HH24:MI:SS TZH:TZM')||CHR(10);
            prev:=n;
          END LOOP;
          RETURN times;
        END;
        SELECT upcoming() FROM dual"#,
            self.start_sql()?,
            literal(&self.calendar()?)
        );
        let data = db
            .execute_statement(&sql, 1)
            .await
            .context("Oracle calendar preview failed (requires Oracle 12c or later)")?;
        let result =
            field(data.rows.first().context("No calendar result")?, 0).context("No future run")?;
        Ok(result.lines().map(str::to_owned).collect())
    }
}
enum Read {
    Access,
    Calendar(Settings),
    Files,
    Status,
    History(Scope),
}
enum Data {
    Access(Vec<String>),
    Calendar(Vec<String>),
    Files(Vec<File>),
    Status(Status),
    History(Scope, Vec<Point>),
}
#[derive(Default)]
pub(super) struct Manager {
    target: Option<(String, String)>,
    read: Task<Data>,
    write: Task<String>,
    status: Option<Status>,
    access: Vec<String>,
    next_runs: Vec<String>,
    request: Option<Read>,
    settings: Settings,
    candidates: Option<Vec<File>>,
    picked: BTreeSet<u64>,
    plan: Option<Plan>,
    confirm: String,
    note: String,
    scope: Scope,
    samples: Option<(Scope, Vec<Point>)>,
    days: u32,
    forecasting: bool,
    zoom: Option<(usize, usize)>,
    csv: Output,
    svg: Output,
    print: Option<PrintPreview>,
    executable: String,
    launcher: Task<String>,
    last_page: String,
}
macro_rules! sm_button {
    ($ui:expr,$icon:ident,$text:expr,$enabled:expr) => {{
        $ui.add_enabled(
            $enabled,
            egui::Button::image_and_text(voad_icons::img($ui, voad_icons::$icon, 16.), $text),
        )
        .clicked()
    }};
}
const IDENTITY: &str = "SELECT SYS_CONTEXT('USERENV','DB_UNIQUE_NAME'), SYS_CONTEXT('USERENV','CON_NAME'),SYS_CONTEXT('USERENV','CON_ID'), USER,SYS_CONTEXT('USERENV','CURRENT_SCHEMA') FROM dual";
async fn identity(db: &dyn OracleBackend) -> Result<(String, String, String, String)> {
    let data = db.execute_statement(IDENTITY, 1).await?;
    let r = data
        .rows
        .first()
        .context("Cannot verify the collection connection")?;
    let user = field(r, 3)?;
    ensure!(user == field(r, 4)?, "Restore the login schema first.");
    Ok((
        field(r, 0)?.into(),
        field(r, 1)?.into(),
        field(r, 2)?.into(),
        user.into(),
    ))
}
async fn collection_connection(
    sessions: &crate::db::SessionManager,
    origin: &str,
    target: Option<&(String, String)>,
    write: bool,
) -> Result<std::sync::Arc<crate::db::LiveSession>> {
    let source = sessions.get(origin).await?;
    ensure!(
        !write || !source.info.read().await.read_only,
        "Read-only source connection"
    );
    let Some((id, user)) = target else {
        return Ok(source);
    };
    let other = sessions
        .get(id)
        .await
        .context("Reconnect and reselect the collection schema.")?;
    ensure!(
        !write || !other.info.read().await.read_only,
        "Read-only target connection"
    );
    let (database, pdb, uid, _) = identity(source.backend.as_ref()).await?;
    let dest = identity(other.backend.as_ref()).await?;
    ensure!(
        (database, pdb, uid) == (dest.0, dest.1, dest.2),
        "Select a connection to this database and container."
    );
    ensure!(
        user == &dest.3,
        "The selected login changed. Select the schema again."
    );
    Ok(other)
}
impl Manager {
    pub(super) fn busy(&self) -> bool {
        self.write.running()
    }
    pub(super) fn invalidate(&mut self) {
        self.read = Task::default();
        self.access.clear();
        self.next_runs.clear();
        self.request = None;
        self.last_page.clear();
        self.candidates = None;
        self.picked.clear();
        self.plan = None;
        self.confirm.clear();
        self.samples = None;
        self.zoom = None;
        self.status = None;
    }
    fn preview(&mut self, p: Plan) {
        self.confirm.clear();
        self.note.clear();
        self.plan = Some(p);
    }
    fn settings(&mut self, ui: &mut egui::Ui, writable: bool) {
        let Some(s) = self.status.clone() else {
            ui.weak("Load status to manage the collection job in the selected schema.");
            return;
        };
        ui.label(format!(
            "{}.VOAD_SM_HISTORY · {} · Job {} · Next run {}",
            s.owner,
            if s.table {
                "Installed"
            } else {
                "Not installed"
            },
            s.job.as_deref().unwrap_or("Not present"),
            s.next
        ));
        let missing = s
            .missing
            .iter()
            .map(|grant| format!("GRANT {grant} TO \"{}\";", s.owner.replace('"', "\"\"")))
            .collect::<Vec<_>>()
            .join("\n");
        if !missing.is_empty() {
            ui.label("Review missing grants under Required privileges. A role may allow a query but not the scheduled job.");
        }
        let before = self.settings.clone();
        ui.horizontal_wrapped(|ui| {
            let v = &mut self.settings;
            ui.checkbox(&mut v.active, "Activate");
            ui.label("Start");
            ui.add(theme::text_field(&mut v.start).desired_width(145.))
                .on_hover_text("YYYY-MM-DD HH:MM");
            ui.label("Time zone");
            ui.add(
                theme::text_field(&mut v.zone)
                    .hint_text("Session default")
                    .desired_width(145.),
            )
            .on_hover_text("Region such as Asia/Jakarta, or offset such as +07:00");
            if v.frequency < PERIODS.len() {
                ui.label("Every");
                ui.add(egui::DragValue::new(&mut v.interval).range(1..=99));
            }
            egui::ComboBox::from_id_salt("sm-every")
                .selected_text(PERIODS.get(v.frequency).copied().unwrap_or("Custom"))
                .show_ui(ui, |ui| {
                    for (i, period) in PERIODS.iter().chain(["Custom"].iter()).enumerate() {
                        ui.selectable_value(&mut v.frequency, i, *period);
                    }
                });
            ui.checkbox(&mut v.initial, "Collect on creation")
                .on_hover_text("Store a real first sample on Create or Recreate.");
            ui.label("Keep");
            ui.add(egui::DragValue::new(&mut v.retention).range(1..=100));
            egui::ComboBox::from_id_salt("history-retention")
                .selected_text(UNITS[v.unit])
                .show_ui(ui, |ui| {
                    for (i, text) in UNITS.iter().enumerate() {
                        ui.selectable_value(&mut v.unit, i, *text);
                    }
                });
        });
        if self.settings.frequency == PERIODS.len() {
            ui.add(
                theme::text_field(&mut self.settings.custom)
                    .desired_width(ui.available_width())
                    .hint_text("FREQ=WEEKLY;BYDAY=MO,FR;BYHOUR=7;BYMINUTE=30"),
            );
            ui.weak("Oracle checks the calendar before replacing the job. Separate named schedules with commas.");
        }
        if before != self.settings {
            self.next_runs.clear();
            self.plan = None;
            self.confirm.clear();
        }
        if ui
            .button("Preview next 5 runs")
            .on_hover_text("Check dates with Oracle Scheduler without changing the job")
            .clicked()
        {
            self.next_runs.clear();
            self.request = Some(Read::Calendar(self.settings.clone()));
        }
        for date in &self.next_runs {
            ui.monospace(date);
        }
        ui.horizontal_wrapped(|ui| {
            let mut op = None;
            if sm_button!(
                ui,
                SCHEMA_CREATE,
                if s.table { "Recreate…" } else { "Create…" },
                writable
            ) {
                op = Some(Op::Create);
            }
            if sm_button!(ui, ED_SAVE, "Save settings…", writable && s.table) {
                op = Some(Op::Edit);
            }
            if ui
                .add_enabled(writable && s.table, egui::Button::new("Collect now…"))
                .clicked()
            {
                op = Some(Op::Collect);
            }
            if sm_button!(
                ui,
                LOGIN_DELETE,
                "Drop…",
                writable && (s.job.is_some() || s.table)
            ) {
                op = Some(Op::Drop);
            }
            if ui.button("Reset settings").clicked() {
                self.settings = Settings::load(&s);
                self.plan = None;
            }
            if let Some(op) = op {
                self.preview(Plan::Setup(Box::new(s.clone()), op, self.settings.clone()));
            }
        });
        ui.collapsing("Required privileges",|ui|{
            ui.label("The job uses direct grants. Access through a role is shown separately.");
            if ui.button("Check roles and quota").clicked(){self.access.clear();self.request=Some(Read::Access);}
            for entry in &self.access {ui.label(entry);}
            if self.target.is_none(){
                ui.weak("To grant or revoke, connect as administrator and select a separate collection login.");
            }else{
                ui.weak("Grant and Revoke commit pending work on the administrator connection. Revoking can affect other jobs.");
            }
            for (i,g) in GRANTS.iter().enumerate(){
                let grant=s.missing.iter().any(|v|v==g);
                ui.horizontal_wrapped(|ui|{
                    ui.monospace(*g);
                    ui.label(if grant{"Missing"}else{"Granted"});
                    if ui.add_enabled(writable&&self.target.is_some(),egui::Button::new(if grant{"Grant…"}else{"Revoke…"})).clicked(){
                        self.preview(Plan::Access(Box::new(s.clone()),i,grant));
                    }
                });
            }
            if !missing.is_empty() && ui.button("Copy missing grants").clicked(){ui.ctx().copy_text(missing);}
        });
    }
    fn file_list(&mut self, ui: &mut egui::Ui, writable: bool) {
        let Some(list) = &self.candidates else { return };
        if list.is_empty() {
            ui.label("No free tail found on eligible permanent datafiles.");
            return;
        }
        let mut changed = false;
        ui.horizontal_wrapped(|ui|{
 if ui.button("Select all").clicked(){self.picked=list.iter().map(|f|f.id).collect();changed=true;}
 if ui.button("Clear selection").clicked(){self.picked.clear();changed=true;}
 ui.weak("Only online permanent files with free space at the end. Oracle can reject a resize if metadata or extents prevent it.");
 });
        egui::ScrollArea::both()
            .id_salt("shrink-files")
            .max_height(180.)
            .show(ui, |ui| {
                egui::Grid::new("free-file-tail")
                    .striped(true)
                    .show(ui, |ui| {
                        for text in [
                            "File",
                            "Tablespace",
                            "Size MB",
                            "Minimum MB",
                            "Reclaimable MB",
                            "Server path",
                        ] {
                            ui.strong(text);
                        }
                        ui.end_row();
                        for f in list {
                            let mut yes = self.picked.contains(&f.id);
                            if ui.checkbox(&mut yes, f.id.to_string()).changed() {
                                changed = true;
                                if yes {
                                    self.picked.insert(f.id);
                                } else {
                                    self.picked.remove(&f.id);
                                }
                            }
                            ui.label(&f.space);
                            ui.label(format!("{:.2}", f.bytes as f64 / 1048576.));
                            ui.label(f.min.to_string());
                            ui.label(format!("{:.2}", f.reclaim() as f64 / 1048576.));
                            ui.label(&f.path);
                            ui.end_row();
                        }
                    });
            });
        if changed {
            self.plan = None;
        }
        let count = self.picked.len();
        if sm_button!(
            ui,
            SHRINK,
            format!("Shrink selected files to minimum MB ({count})…"),
            writable && count > 0
        ) {
            let targets = list
                .iter()
                .filter(|f| self.picked.contains(&f.id))
                .cloned()
                .collect();
            self.preview(Plan::Shrink(targets));
        }
    }
    fn confirm(&mut self, ui: &mut egui::Ui, writable: bool) -> Option<Plan> {
        let p = self.plan.as_ref()?;
        let mut cancel = false;
        let mut apply = false;
        match p.statements() {
            Err(e) => {
                theme::error_banner(ui, e.to_string());
                cancel = ui.button("Cancel").clicked();
            }
            Ok(v) => {
                let sql = v
                    .iter()
                    .map(|s| {
                        if s.ends_with(';') {
                            format!("{s}\n/")
                        } else {
                            format!("{s};")
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                let word = match p {
                    Plan::Setup(s, Op::Drop | Op::Create, _) if s.table => {
                        ui.strong("Existing collection history will be deleted.");
                        Some(s.owner.as_str())
                    }
                    Plan::Shrink(_) => Some("SHRINK"),
                    Plan::Access(s, _, _) => Some(s.owner.as_str()),
                    _ => None,
                };
                if matches!(p, Plan::Setup(_, Op::Collect, _)) {
                    ui.label("Collect in this transaction. Commit separately to keep the sample.");
                } else {
                    ui.label("DDL can commit pending work. Earlier steps can remain applied if a later step fails.");
                }
                egui::ScrollArea::both()
                    .id_salt("space-ddl")
                    .max_height(125.)
                    .show(ui, |ui| {
                        ui.code(&sql);
                    });
                ui.horizontal_wrapped(|ui| {
                    if let Some(w) = word {
                        ui.label(format!("Type {w} to confirm"));
                        ui.add(theme::text_field(&mut self.confirm).desired_width(115.));
                    }
                    if ui.button("Copy SQL").clicked() {
                        ui.ctx().copy_text(sql);
                    }
                    apply = ui
                        .add_enabled(
                            writable && word.is_none_or(|w| w == self.confirm),
                            egui::Button::new("Apply"),
                        )
                        .clicked();
                    cancel = ui.button("Cancel").clicked();
                });
            }
        }
        if cancel {
            self.plan = None;
            self.confirm.clear();
        }
        if apply {
            return self.plan.take();
        }
        None
    }
}

fn chart(
    ui: &mut egui::Ui,
    points: &[Point],
    io: bool,
    projection: Option<(u32, f64)>,
    zoom: &mut Option<(usize, usize)>,
    out: &mut Output,
) {
    let (a, b) = zoom.unwrap_or((0, points.len() - 1));
    let rows = &points[a..=b];
    let first = &rows[0];
    let last = &rows[rows.len() - 1];
    let ahead = projection.filter(|_| b == points.len() - 1);
    let span = (last.day - first.day + ahead.map_or(0., |(n, _)| n as f64)).max(1e-8);
    let pick = |p: &Point| {
        if io {
            (p.reads, p.writes)
        } else {
            (p.mb, p.allocated)
        }
    };
    let max = rows
        .iter()
        .map(|p| {
            let (x, y) = pick(p);
            x.max(y)
        })
        .fold(ahead.map_or(1., |(_, v)| v.max(1.)), f64::max);
    let size = egui::vec2(
        ui.available_width().max(1.),
        ui.spacing().interact_size.y * 7.,
    );
    let (r, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
    let paint = ui.painter_at(r);
    let scale = |day: f64, y: f64| {
        egui::pos2(
            r.left() + r.width() * ((day - first.day) / span) as f32,
            r.bottom() - r.height() * (y / max) as f32,
        )
    };
    let colors = [
        ui.visuals().hyperlink_color,
        ui.visuals().text_color(),
        ui.visuals().warn_fg_color,
    ];
    let mut paths: [Vec<egui::Pos2>; 3] = Default::default();
    for p in rows {
        let (x, y) = pick(p);
        paths[0].push(scale(p.day, x));
        paths[1].push(scale(p.day, y));
    }
    if let Some((n, v)) = ahead {
        paths[2] = vec![scale(last.day, last.mb), scale(last.day + n as f64, v)];
    }
    for (path, color) in paths.iter().zip(colors) {
        if path.len() == 1 {
            paint.circle_filled(path[0], 3., color);
        } else if path.len() > 1 {
            paint.add(egui::Shape::line(
                path.clone(),
                egui::Stroke::new(1.6, color),
            ));
        }
    }
    let nearest = |x: f32| {
        paths[0]
            .iter()
            .enumerate()
            .min_by(|(_, p), (_, q)| (p.x - x).abs().total_cmp(&(q.x - x).abs()))
            .map_or(0, |(i, _)| i)
    };
    if let Some(pos) = response.hover_pos() {
        let idx = nearest(pos.x);
        let p = &rows[idx];
        let (x, y) = pick(p);
        paint.circle_filled(paths[0][idx], 3., colors[0]);
        response
            .clone()
            .on_hover_text(format!("{}\n{x:.2} / {y:.2}", p.date));
    }
    // egui clears total_drag_delta on the release frame.
    let key = response.id.with("drag-origin");
    if response.dragged()
        && let (Some(pos), Some(delta)) =
            (response.interact_pointer_pos(), response.total_drag_delta())
    {
        let origin = pos.x - delta.x;
        ui.data_mut(|d| d.insert_temp(key, origin));
        let selection =
            egui::Rect::from_two_pos(egui::pos2(origin, r.top()), egui::pos2(pos.x, r.bottom()));
        paint.rect_filled(
            selection,
            0.,
            ui.visuals().selection.bg_fill.gamma_multiply(0.2),
        );
    }
    if response.drag_stopped()
        && let Some(origin) = ui.data_mut(|d| d.remove_temp::<f32>(key))
        && let Some(pos) = ui.input(|i| i.pointer.latest_pos())
    {
        let (start, end) = (nearest(origin), nearest(pos.x));
        if pos.x < origin {
            *zoom = None;
        } else if end > start {
            *zoom = Some((a + start, a + end));
        }
    }
    ui.horizontal_wrapped(|ui| {
        ui.colored_label(colors[0], if io { "Reads" } else { "Used MB" });
        ui.colored_label(colors[1], if io { "Writes" } else { "Allocated MB" });
        if ahead.is_some() {
            ui.colored_label(colors[2], "Forecast");
        }
        ui.label(format!("0 – {max:.2} · {} – {}", first.date, last.date));
        if ui.button("Reset zoom").clicked() {
            *zoom = None;
        }
    });
    ui.weak("Drag right to zoom in, left to reset. Hover for sample values.");
    ui.collapsing("Save chart", |ui| {
        let bg = ui.visuals().panel_fill;
        out.controls(ui, "svg", false, || {
            let mut xml = super::tool_files::svg_head(size);
            xml.push_str(&format!(
                r#"<rect width="100%" height="100%" fill="rgb({},{},{})"/>"#,
                bg.r(),
                bg.g(),
                bg.b()
            ));
            for (path, c) in paths.iter().zip(colors) {
                if path.is_empty() {
                    continue;
                }
                let pts = path
                    .iter()
                    .map(|p| *p - r.min.to_vec2())
                    .collect::<Vec<_>>();
                xml.push_str(&format!(
                    r#"<g color="rgb({},{},{})" stroke-width="2">"#,
                    c.r(),
                    c.g(),
                    c.b()
                ));
                if pts.len() == 1 {
                    xml.push_str(&format!(
                        r#"<circle cx="{}" cy="{}" r="3" fill="currentColor"/>"#,
                        pts[0].x, pts[0].y
                    ));
                } else {
                    super::tool_files::svg_edge(&mut xml, &pts);
                }
                xml.push_str("</g>");
            }
            xml.push_str("</svg>");
            Ok(xml)
        });
    });
}
impl Manager {
    fn history_view(
        &mut self,
        ui: &mut egui::Ui,
        io: bool,
        source: Option<&Value>,
    ) -> Option<Read> {
        let mut request = None;
        let old = self.scope.clone();
        let source = source.and_then(|s| s["files"]["rows"].as_array());
        ui.horizontal_wrapped(|ui| {
            let spaces = source
                .into_iter()
                .flatten()
                .filter_map(|row| row[0].as_str())
                .collect::<BTreeSet<_>>();
            egui::ComboBox::from_id_salt("history-ts")
                .selected_text(if self.scope.space.is_empty() {
                    "Database"
                } else {
                    &self.scope.space
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.scope.space, String::new(), "Database");
                    for ts in spaces {
                        ui.selectable_value(&mut self.scope.space, ts.to_string(), ts);
                    }
                });
            if self.scope.space != old.space {
                self.scope.file.clear();
            }
            egui::ComboBox::from_id_salt("history-file")
                .selected_text(if self.scope.file.is_empty() {
                    "All datafiles"
                } else {
                    &self.scope.file
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.scope.file, String::new(), "All datafiles");
                    for row in source.into_iter().flatten() {
                        if (self.scope.space.is_empty() || row[0] == self.scope.space)
                            && let Some(file) = row[2].as_str()
                        {
                            ui.selectable_value(&mut self.scope.file, file.to_owned(), file);
                        }
                    }
                });
            if ui.button("Load history").clicked() || old != self.scope {
                self.zoom = None;
                self.samples = None;
                request = Some(Read::History(self.scope.clone()));
            }
            if !io && sm_button!(ui, FORECAST, "Forecast", true) {
                self.forecasting = !self.forecasting;
                self.zoom = None;
                self.days = self.days.max(30);
                if self.samples.is_none() {
                    request = Some(Read::History(self.scope.clone()));
                }
            }
        });
        let Some((scope, points)) = &self.samples else {
            return request;
        };
        if scope != &self.scope || points.is_empty() {
            ui.label("No matching history. Collect a sample or change the selection.");
            return request;
        }
        let mut predicted = None;
        if self.forecasting && !io {
            ui.horizontal_wrapped(|ui| {
                ui.label("In");
                ui.add(egui::DragValue::new(&mut self.days).range(1..=3650));
                if let Some((rate, value)) = forecast(points, self.days) {
                    ui.strong(format!("{value:.2} MB estimated · {rate:+.3} MB/day"));
                    predicted = Some((self.days, value));
                } else {
                    ui.label("Collect at least two samples at different times for a forecast.");
                }
                if ui.button("Close forecast").clicked() {
                    self.forecasting = false;
                }
            });
        }
        chart(ui, points, io, predicted, &mut self.zoom, &mut self.svg);
        let columns: Vec<String> = if io {
            ["Time", "Reads", "Writes"]
        } else {
            ["Time", "Used MB", "Allocated MB"]
        }
        .map(String::from)
        .into();
        let mut rows: Vec<Vec<Value>> = points
            .iter()
            .map(|p| {
                if io {
                    vec![p.date.clone().into(), p.reads.into(), p.writes.into()]
                } else {
                    vec![p.date.clone().into(), p.mb.into(), p.allocated.into()]
                }
            })
            .collect();
        if let Some((days, v)) = predicted {
            rows.push(vec![
                format!("Forecast +{days}d").into(),
                v.into(),
                Value::Null,
            ]);
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("Copy chart data").clicked() {
                ui.ctx().copy_text(rows_to_csv(&columns, &rows));
            }
            if ui.button("Print report…").clicked() {
                self.print = Some(PrintPreview::new(
                    if io { "IO History" } else { "Space History" },
                    &columns,
                    rows.iter().map(Vec::as_slice),
                ));
            }
        });
        self.csv
            .controls(ui, "csv", false, || Ok(rows_to_csv(&columns, &rows)));
        request
    }
}
impl VoadApp {
    pub(super) fn space_manager(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        writable: bool,
    ) -> bool {
        let Some(id) = self.active_session_id.clone() else {
            return false;
        };
        let mut spool = self.tool_spool();
        let admin_spool = spool.clone();
        let sessions = self.sessions.clone();
        let tab = &self.workspace.tablespaces_tab;
        let manager = tab == "space_manager";
        let history = tab.ends_with("_history");
        let files_page = tab == "files";
        let live = self.active_session().is_some_and(|s| !s.is_sandbox);
        let s = &mut self.workspace.monitor.manager;
        if let Some(note) = s.write.poll(ui) {
            s.invalidate();
            s.note = note;
            self.load_tablespaces(ctx);
            return true;
        }
        if let Some(msg) = s.launcher.poll(ui) {
            s.note = msg;
        }
        if let Some(data) = s.read.poll(ui) {
            match data {
                Data::Access(v) => s.access = v,
                Data::Calendar(v) => s.next_runs = v,
                Data::Files(v) => s.candidates = Some(v),
                Data::Status(v) => {
                    s.access.clear();
                    s.next_runs.clear();
                    s.settings = Settings::load(&v);
                    if history {
                        s.last_page.clear();
                    }
                    s.status = Some(v);
                }
                Data::History(scope, v) => {
                    s.samples = Some((scope, v));
                    s.zoom = None;
                }
            }
        }
        let mut target = None;
        let mut writable = writable;
        if live && (manager || history) && !s.busy() {
            let before = s.target.clone();
            let choice = |a: &ActiveSessionInfo| format!("{} · {}", a.user, a.alias);
            ui.horizontal_wrapped(|ui| {
                ui.label("Collection schema");
                egui::ComboBox::from_id_salt("collection-schema")
                    .selected_text(s.target.as_ref().map_or_else(
                        || "Current login".to_string(),
                        |(key, user)| {
                            self.active_sessions
                                .iter()
                                .find(|a| &a.session_id == key)
                                .map_or_else(|| format!("{user} (disconnected)"), choice)
                        },
                    ))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut s.target, None, "Current login");
                        for a in self
                            .active_sessions
                            .iter()
                            .filter(|a| !a.is_sandbox && a.session_id != id)
                        {
                            ui.push_id(&a.session_id, |ui| {
                                ui.selectable_value(
                                    &mut s.target,
                                    Some((a.session_id.clone(), a.user.clone())),
                                    choice(a),
                                )
                            });
                        }
                    });
                ui.weak("For another owner, connect as that user in the same PDB.");
            });
            if s.target != before {
                s.invalidate();
                s.note.clear();
                s.scope = Scope::default();
                s.print = None;
                s.write.error = None;
            }
            target = s.target.clone();
            if let Some((key, user)) = &target {
                let Some(other) = self
                    .active_sessions
                    .iter()
                    .find(|a| &a.session_id == key && &a.user == user && !a.is_sandbox)
                else {
                    s.invalidate();
                    ui.label("Connection closed. Select the owner again.");
                    return true;
                };
                writable &= !other.read_only;
                spool = spool.for_connection(&other.alias);
                ui.strong(format!("{} · {} — DDL can commit pending work here. Commit or roll back manual samples on this connection.",user,other.alias));
            }
        }
        let entered = s.last_page != *tab;
        if entered {
            s.last_page = tab.clone();
            s.plan = None;
            s.confirm.clear();
        }
        if !s.note.is_empty() {
            ui.label(&s.note);
        }
        if !manager && !history && !files_page {
            return false;
        }
        if !live {
            ui.weak("Connect to Oracle to use server history and file management.");
            return manager;
        }
        if s.write.running() {
            ui.label("Applying changes on the server…");
            return true;
        }
        let mut read = None;
        let mut plan = None;
        let mut awr = false;
        let busy = s.read.running();
        let mut exclusive = manager;
        let scroll = manager || s.candidates.is_some() || history && s.samples.is_some();
        let show = |ui: &mut egui::Ui| {
            ui.add_enabled_ui(!busy,|ui|{
 if manager||history{
 ui.horizontal_wrapped(|ui|{
 if ui.button("Reload status").clicked()||(entered&&s.status.is_none()){read=Some(Read::Status);s.status=None;}
 if sm_button!(ui,AWR,"AWR Browser",true){awr=true;}
 });
 if manager{
 s.settings(ui,writable);
 if read.is_none(){read=s.request.take();}
 ui.collapsing("Launch Quest Space Manager",|ui|{
 ui.add(theme::text_field(&mut s.executable).hint_text("Full path to the installed Quest executable"));
 if sm_button!(ui,SPACE_LAUNCH,"Launch Quest Space Manager",!s.launcher.running()&&!s.executable.trim().is_empty()){
 let path=std::path::PathBuf::from(s.executable.trim());
 s.launcher.start(&self.rt,ctx,async move{
 if !path.is_absolute()||!path.is_file(){return Err("Choose an installed executable using its absolute path.".into());}
 #[cfg(windows)]
 if !path.extension().is_some_and(|e|e.eq_ignore_ascii_case("exe")){return Err("Choose an EXE file.".into());}
 let mut child=std::process::Command::new(path).spawn().map_err(|e|e.to_string())?;
 std::thread::spawn(move||{let _=child.wait();});
 Ok("Launched Quest Space Manager.".into())
 });
 }
 });
 }else{
 if let Some(status)=&s.status{
 if !status.table{ui.weak("Open Space Manager to create server history. Local refresh samples are below.");}
 else if let Some(r)=s.history_view(ui,tab=="io_history",self.workspace.tablespaces_data.as_ref()){read=Some(r);}
 else if entered&&s.samples.is_none(){read=Some(Read::History(s.scope.clone()));}
 }
 exclusive=s.samples.is_some();
 }
 }
 if files_page{
 ui.horizontal_wrapped(|ui|{
 if sm_button!(ui,CALCULATE,"Calculate Reclaimable MB",true){read=Some(Read::Files);s.candidates=None;s.picked.clear();}
 if s.candidates.is_some()&&ui.button("Close calculation").clicked(){s.candidates=None;s.plan=None;}
 });
 s.file_list(ui,writable);
 exclusive=s.candidates.is_some();
 }
 plan=s.confirm(ui,writable);
 });
        };
        if scroll {
            egui::ScrollArea::vertical()
                .id_salt("sm-workspace")
                .show(ui, show);
        } else {
            ui.scope(show);
        }
        PrintPreview::show(ctx, egui::Id::unique("space-report"), &mut s.print);
        if let Some(p) = plan {
            if matches!(p, Plan::Access(..)) {
                spool = admin_spool;
            }
            self.workspace.monitor.preview = None;
            s.note.clear();
            s.write.start(
                &self.rt,
                ctx,
                spool.observe(async move {
                    let live = collection_connection(&sessions, &id, target.as_ref(), true)
                        .await
                        .map_err(|e| format!("{e:#}"))?;
                    if matches!(p, Plan::Access(..)) {
                        let admin = sessions.get(&id).await.map_err(|e| e.to_string())?;
                        return p
                            .change_access(admin.backend.as_ref(), live.backend.as_ref())
                            .await
                            .map_err(|e| format!("{e:#}"));
                    }
                    p.apply(live.backend.as_ref())
                        .await
                        .map_err(|e| format!("{e:#}"))
                }),
            );
            return true;
        }
        if let Some(request) = read {
            s.plan = None;
            s.note.clear();
            s.write.error = None;
            s.read.start(
                &self.rt,
                ctx,
                spool.observe(async move {
                    let live = collection_connection(&sessions, &id, target.as_ref(), false)
                        .await
                        .map_err(|e| format!("{e:#}"))?;
                    let db = live.backend.as_ref();
                    match request {
                        Read::Access => access(db).await.map(Data::Access),
                        Read::Calendar(cfg) => cfg.next_runs(db).await.map(Data::Calendar),
                        Read::Files => files(db, None).await.map(Data::Files),
                        Read::Status => inspect(db).await.map(Data::Status),
                        Read::History(scope) => load_history(db, &scope)
                            .await
                            .map(|v| Data::History(scope, v)),
                    }
                    .map_err(|e| format!("{e:#}"))
                }),
            );
        }
        if awr {
            self.open_database_tool("bbAWRBrowser");
            return true;
        }
        exclusive
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{make_app, oracle_request};
    use super::*;
    fn point(day: f64, mb: f64) -> Point {
        Point {
            day,
            mb,
            reads: 0.,
            writes: 0.,
            allocated: 32.,
            date: day.to_string(),
        }
    }
    #[test]
    fn forecasting_uses_elapsed_days_and_handles_flat_or_sparse_data() {
        assert!(forecast(&[], 1).is_none());
        assert!(forecast(&[point(1., 3.), point(1., 5.)], 3).is_none());
        let v = [point(20000., 4.), point(20001., 6.), point(20004., 12.)];
        let (slope, proj) = forecast(&v, 3).unwrap();
        assert!((slope - 2.).abs() < 1e-8 && (proj - 18.).abs() < 1e-8);
        assert_eq!(
            forecast(&[point(0., 5.), point(2., 5.)], 20),
            Some((0., 5.))
        );
        assert_eq!(
            forecast(&[point(0., 5.), point(2., 3.)], 20),
            Some((-1., 0.))
        );
    }
    #[test]
    fn schedule_and_file_selection_fail_closed() {
        let mut settings = Settings {
            start: "2026-12-22 15:20".into(),
            ..Default::default()
        };
        assert!(settings.job().is_ok());
        settings.interval = 0;
        assert!(settings.job().is_err());
        settings.interval = 1;
        settings.start.push('\'');
        assert!(settings.job().is_err());
        settings.retention = 0;
        assert!(settings.action().is_err());
        assert!(Plan::Shrink(vec![]).statements().is_err());
        assert!(File::row(&[]).is_err());
        let mut f = File::row(&[
            3.into(),
            "it''s".into(),
            "A\"B".into(),
            "YES".into(),
            4194304.into(),
            2.into(),
            "PDB".into(),
            1.into(),
        ])
        .unwrap();
        assert_eq!(f.ddl(), "ALTER TABLESPACE \"A\"\"B\" RESIZE 2M");
        f.big = false;
        assert_eq!(f.ddl(), "ALTER DATABASE DATAFILE 'it''''s' RESIZE 2M");
        let mut m = Manager {
            candidates: Some(vec![f.clone()]),
            ..Default::default()
        };
        m.preview(Plan::Shrink(vec![f]));
        m.invalidate();
        assert!(m.plan.is_none() && m.candidates.is_none());
    }
    #[test]
    fn forecast_and_settings_render_in_both_themes() {
        for dark in [true, false] {
            let ctx = egui::Context::default();
            theme::apply_theme(&ctx, dark);
            let mut m = Manager {
                samples: Some((Scope::default(), vec![point(0., 1.), point(1., 2.)])),
                forecasting: true,
                days: 30,
                status: Some(Status::default()),
                ..Default::default()
            };
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(680., 480.),
                    )),
                    ..Default::default()
                },
                |ui| {
                    m.settings(ui, false);
                    m.history_view(ui, false, None);
                },
            );
            out.textures_delta.clear();
            assert!(
                !out.shapes.is_empty()
                    && out.shapes.iter().all(|shape| shape.clip_rect.is_finite())
            );
        }
    }
    #[tokio::test]
    #[ignore = "Disposable QA XE only"]
    async fn oracle_space50() -> Result<()> {
        let (app, _) = make_app();
        let mut req = oracle_request()?;
        ensure!(
            req.host == "127.0.0.1"
                && req.port == 11548
                && req.user == "VOAD_QA"
                && req.service_name.eq_ignore_ascii_case("XEPDB1"),
            "Fixture only"
        );
        req.read_only = false;
        let a = app.sessions.connect(req.clone()).await?.session_id;
        req.user = std::env::var("VOAD_TEST_LIMITED_USER")?;
        ensure!(req.user == "VOAD_LIMITED", "Wrong owner");
        req.password = std::env::var("VOAD_TEST_LIMITED_PASSWORD")?;
        let b = app.sessions.connect(req.clone()).await?.session_id;
        let target = (b.clone(), req.user.clone());
        assert!(
            collection_connection(&app.sessions, &a, Some(&(b, "wrong".into())), true)
                .await
                .is_err()
        );
        let origin = app.sessions.get(&a).await?;
        let dest = collection_connection(&app.sessions, &a, Some(&target), true).await?;
        let db = dest.backend.as_ref();
        let s = inspect(db).await?;
        ensure!(
            !s.table && s.job.is_none() && !inspect(origin.backend.as_ref()).await?.table,
            "Expected clean schemas"
        );
        ensure!(
            s.missing.is_empty(),
            "Missing grants in fixture {:?}",
            s.missing
        );
        let mut v = Settings::load(&s);
        v.frequency = 1;
        v.initial = true;
        Plan::Setup(Box::new(s), Op::Create, v).apply(db).await?;
        let now = inspect(db).await?;
        assert_eq!(Settings::load(&now).frequency, 1);
        assert_eq!(load_history(db, &Scope::default()).await?.len(), 1);
        assert!(!inspect(origin.backend.as_ref()).await?.table);
        Plan::Setup(Box::new(now), Op::Drop, Settings::default())
            .apply(db)
            .await?;
        assert!(!inspect(db).await?.table);
        req.read_only = true;
        let ro = app.sessions.connect(req).await?;
        assert!(
            collection_connection(&app.sessions, &a, Some(&(ro.session_id, ro.user)), true)
                .await
                .is_err()
        );
        Ok(())
    }
    #[tokio::test]
    #[ignore = "Disposable QA XE only"]
    async fn oracle_space49() -> Result<()> {
        let (app, _) = make_app();
        let mut req = oracle_request()?;
        ensure!(
            req.host == "127.0.0.1"
                && req.user == "VOAD_QA"
                && req.port == 11548
                && req.service_name.to_uppercase() == "XEPDB1",
            "QA fixture only"
        );
        req.read_only = false;
        let info = app.sessions.connect(req.clone()).await?;
        let live = app.sessions.get(&info.session_id).await?;
        let db = live.backend.as_ref();
        let snap = db
            .execute_statement(super::super::menu_tools::INSTANCE_SQL, 1)
            .await?;
        ensure!(
            snap.rows.len() == 1 && snap.rows[0].len() == 7,
            "Unexpected instance data"
        );
        ensure!(
            db.cached_plan("' OR 1=1", 0).await.is_err(),
            "Invalid SQL ID accepted"
        );
        db.execute_statement("SELECT /* VOADQA49CURSOR */ 42 FROM DUAL", 1)
            .await?;
        let q=db.execute_statement("SELECT sql_id,child_number FROM v$sql WHERE sql_text LIKE 'SELECT /* VOADQA49CURSOR */ 42%' ORDER BY last_active_time DESC",1).await?;
        let row = q.rows.first().context("Cursor missing")?;
        let plan = db
            .cached_plan(field(row, 0)?, number(row, 1)? as u32)
            .await?;
        ensure!(
            !plan.nodes.is_empty() && plan.sql.contains("VOADQA49CURSOR"),
            "Cached plan mismatch"
        );
        let initial = inspect(db).await?;
        ensure!(
            !initial.table && initial.job.is_none(),
            "Expected empty test schema"
        );
        let name = format!(
            "SM{}",
            uuid::Uuid::new_v4().simple().to_string()[..7].to_uppercase()
        );
        let mut names = vec![];
        let run = async {
            let mut settings = Settings::load(&initial);
            Plan::Setup(Box::new(initial), Op::Create, settings.clone())
                .apply(db)
                .await?;
            let s = inspect(db).await?;
            ensure!(
                s.table && s.job.is_some() && !s.enabled,
                "Expected disabled job"
            );
            settings.interval = 2;
            settings.active = true;
            settings.unit = 1;
            settings.retention = 3;
            Plan::Setup(Box::new(s), Op::Edit, settings.clone())
                .apply(db)
                .await?;
            let updated = inspect(db).await?;
            ensure!(
                updated.enabled
                    && updated.retention == "3 Weeks"
                    && updated.interval.ends_with("=2"),
                "Wrong schedule {updated:?}"
            );
            for (suffix, kind, file_type) in [
                ("S", "SMALLFILE", "DATAFILE"),
                ("B", "BIGFILE", "DATAFILE"),
                ("T", "BIGFILE TEMPORARY", "TEMPFILE"),
                ("U", "UNDO", "DATAFILE"),
            ] {
                let ts = format!("{name}{suffix}");
                let ddl = format!("CREATE {kind} TABLESPACE {ts} {file_type} SIZE 24M");
                db.execute_statement(&ddl, 1)
                    .await
                    .with_context(|| ddl.clone())?;
                names.push(ts);
            }
            let batch = files(db, None)
                .await?
                .into_iter()
                .filter(|f| names.contains(&f.space))
                .collect::<Vec<_>>();
            ensure!(
                batch.len() == 2 && batch.iter().all(|f| f.min < 24),
                "Expected exactly two reclaimable files, got {batch:?}"
            );
            let mut stale = batch.clone();
            stale[0].bytes += 1;
            ensure!(
                Plan::Shrink(stale).apply(db).await.is_err(),
                "Changed file must be refused"
            );
            let scope = Scope {
                space: batch[0].space.clone(),
                file: batch[0].path.clone(),
            };
            let collect = Plan::Setup(Box::new(updated.clone()), Op::Collect, settings.clone());
            collect.apply(db).await?;
            db.commit().await?;
            let previous = load_history(db, &scope).await?;
            ensure!(
                previous.len() == 1 && previous[0].allocated == 24.,
                "Missing 24 MB sample"
            );
            Plan::Shrink(batch.clone()).apply(db).await?;
            tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
            db.execute_statement(
                "BEGIN DBMS_SCHEDULER.RUN_JOB('VOAD_SM_COLLECT',use_current_session=>TRUE); END;",
                1,
            )
            .await?;
            let rows = load_history(db, &scope).await?;
            ensure!(
                rows.len() == 2
                    && rows[1].allocated == batch[0].min as f64
                    && forecast(&rows, 30).is_some(),
                "History mismatch {rows:?}"
            );
            Plan::Setup(Box::new(updated), Op::Create, settings)
                .apply(db)
                .await?;
            ensure!(
                load_history(db, &scope).await?.is_empty(),
                "Recreate should clear history"
            );
            req.user = std::env::var("VOAD_TEST_LIMITED_USER")?;
            req.password = std::env::var("VOAD_TEST_LIMITED_PASSWORD")?;
            let low = app.sessions.connect(req).await?;
            let other = app.sessions.get(&low.session_id).await?;
            ensure!(
                files(other.backend.as_ref(), None).await.is_err(),
                "Missing privileges should not be hidden"
            );
            Ok::<_, anyhow::Error>(())
        }
        .await;
        let after = inspect(db).await?;
        if after.job.is_some() || after.table {
            Plan::Setup(Box::new(after), Op::Drop, Settings::default())
                .apply(db)
                .await?;
        }
        for name in names {
            db.execute_statement(
                &format!("DROP TABLESPACE {name} INCLUDING CONTENTS AND DATAFILES"),
                1,
            )
            .await?;
        }
        run?;
        let last = inspect(db).await?;
        assert!(!last.table && last.job.is_none());
        Ok(())
    }
}

#[cfg(test)]
mod actions52 {
    use super::*;
    #[test]
    fn calendar_and_access52() {
        let s = Status {
            owner: "TEST".into(),
            interval: "FREQ=WEEKLY;BYDAY=MO,FR;BYHOUR=9".into(),
            start: "2026-12-15 07:30".into(),
            ..Default::default()
        };
        let mut cfg = Settings::load(&s);
        assert_eq!(cfg.calendar().unwrap(), s.interval);
        cfg.zone = "America/New_York".into();
        cfg.custom = "HR.BUSINESS_DAYS,WEEKENDS".into();
        assert!(cfg.job().unwrap().contains("'America/New_York'"));
        cfg.zone = "ABC');".into();
        assert!(cfg.job().is_err());
        cfg.zone.clear();
        cfg.custom = "S1,,S2".into();
        assert!(cfg.job().is_err());
        cfg.custom = s.interval.clone();
        cfg.custom.push_str("'; END;");
        assert!(cfg.job().is_err());
        let mut st = Box::new(s);
        assert!(Plan::Access(st.clone(), 10, true).statements().is_err());
        assert!(Plan::Access(st.clone(), 0, true).statements().is_err());
        st.enabled = true;
        assert!(Plan::Access(st, 0, false).statements().is_err());
    }
    #[tokio::test]
    #[ignore = "Temporary XE 52 only"]
    async fn oracle_space52() -> Result<()> {
        let (app, _) = crate::native_ui::tests::make_app();
        let mut req = crate::native_ui::tests::oracle_request()?;
        ensure!(
            req.host == "127.0.0.1"
                && req.port == 11548
                && req.user == "VOAD_QA"
                && req.service_name == "XEPDB1",
            "Local fixture only"
        );
        req.read_only = false;
        let id = app.sessions.connect(req.clone()).await?.session_id;
        let live = app.sessions.get(&id).await?;
        let db = live.backend.as_ref();
        let before = inspect(db).await?;
        ensure!(
            before.job.is_none() && !before.table && before.missing.is_empty(),
            "Fixture not ready"
        );
        let mut v = Settings::load(&before);
        v.frequency = PERIODS.len();
        v.custom = "FREQ=WEEKLY;BYDAY=MO,FR;BYHOUR=9".into();
        v.zone = "America/New_York".into();
        let runs = v.next_runs(db).await?;
        assert_eq!(runs.len(), 5);
        assert!(runs.windows(2).all(|w| w[0] < w[1]));
        assert!(
            access(db)
                .await?
                .iter()
                .any(|row| row.contains("Default tablespace"))
        );
        assert!(inspect(db).await?.job.is_none());
        Plan::Setup(Box::new(before), Op::Create, v.clone())
            .apply(db)
            .await?;
        let after = inspect(db).await?;
        assert_eq!(after.interval, v.custom);
        assert!(after.zone.eq_ignore_ascii_case(&v.zone));
        v.custom = "FREQ=WEEKLY;BYDAY=WRONG".into();
        assert!(
            Plan::Setup(Box::new(after.clone()), Op::Edit, v.clone())
                .apply(db)
                .await
                .is_err()
        );
        assert_eq!(inspect(db).await?.interval, after.interval);
        Plan::Setup(Box::new(after), Op::Drop, v).apply(db).await?;
        req.user = "SYSTEM".into();
        req.password = std::env::var("VOAD_MENU_ORACLE_PASSWORD")?;
        let admin = app.sessions.connect(req.clone()).await?.session_id;
        req.user = "VOAD_LIMITED".into();
        req.password = std::env::var("VOAD_TEST_LIMITED_PASSWORD")?;
        let user = app.sessions.connect(req).await?;
        let other = collection_connection(
            &app.sessions,
            &admin,
            Some(&(user.session_id, user.user)),
            true,
        )
        .await?;
        let dst = other.backend.as_ref();
        let admin = app.sessions.get(&admin).await?;
        if std::env::var_os("VOAD_TEST_ROLE54").is_some() {
            let inherited = access(dst).await?;
            ensure!(
                inherited
                    .iter()
                    .any(|v| v.contains("Role VOAD_ROLE54 · SELECT ON SYS.DBA_DATA_FILES")),
                "Missing inherited SELECT"
            );
            ensure!(
                inherited.iter().any(|v| v.contains("of 10 MB used")),
                "Missing quota"
            );
            let refused = Plan::Access(Box::new(inspect(dst).await?), 3, true)
                .change_access(db, dst)
                .await
                .unwrap_err()
                .to_string();
            ensure!(
                refused.contains("ORA-01031") && refused.contains("GRANT OPTION"),
                "{refused}"
            );
        }
        for (idx, privilege) in GRANTS.iter().enumerate() {
            let state = inspect(dst).await?;
            ensure!(
                state.missing.iter().any(|g| g == privilege),
                "Fixture already has {privilege}"
            );
            let plan = Plan::Access(Box::new(state), idx, true);
            plan.change_access(admin.backend.as_ref(), dst).await?;
            assert!(
                plan.change_access(admin.backend.as_ref(), dst)
                    .await
                    .is_err()
            );
            Plan::Access(Box::new(inspect(dst).await?), idx, false)
                .change_access(admin.backend.as_ref(), dst)
                .await?;
        }
        Ok(())
    }
}
