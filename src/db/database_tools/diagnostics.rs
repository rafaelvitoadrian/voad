use super::operations::{field, optional};
use super::*;

pub(super) const IDS: &[&str] = &[
    "ASMManager1",
    "NLSParameters1",
    "mAlertLogViewer",
    "mLogSwitchFrequencyMap",
    "TraceOptimization1",
    "ProfilerAnalysis1",
];

pub(super) fn definition(id: &str) -> Option<Definition> {
    let (title, fields, operations): (_, _, &'static [&'static str]) = match id {
        "ASMManager1" => (
            "ASM Manager",
            vec![optional("group", "Disk group number", "")],
            &[
                "Disk Groups",
                "Disks",
                "Attributes",
                "Templates",
                "Operations",
                "Files, Directories, and Aliases",
                "User Groups",
                "Usage",
                "Clients",
                "Space History",
                "IO History",
            ],
        ),
        "NLSParameters1" => (
            "NLS Parameters",
            vec![],
            &["Session", "Instance", "Database"],
        ),
        "mAlertLogViewer" => (
            "Alert Log Viewer",
            vec![
                field("hours", "Recent hours", "24"),
                field("limit", "Maximum messages", "500"),
                optional("search", "Message contains", ""),
            ],
            &["Messages"],
        ),
        "mLogSwitchFrequencyMap" => (
            "Log Switch Frequency Map",
            vec![field("days", "Recent days", "7")],
            &["Frequency Map", "Log History"],
        ),
        "TraceOptimization1" => (
            "SGA Trace/Optimization",
            vec![
                field("limit", "Maximum SQL statements", "100"),
                optional("sql_id", "Selected SQL ID", ""),
            ],
            &["SQL", "Explain Plan", "Sessions"],
        ),
        "ProfilerAnalysis1" => (
            "Profiler Analysis",
            vec![optional("run_id", "Profiler run ID", "")],
            &["Runs", "Units", "Lines"],
        ),
        _ => return None,
    };
    let id = *IDS.iter().find(|known| **known == id)?;
    Some(Definition {
        id,
        title,
        fields,
        operations,
    })
}

pub(super) fn build(id: &str, v: &Values, operation: &str) -> Result<Plan> {
    let group = if value(v, "group").is_empty() {
        String::new()
    } else {
        format!(" WHERE group_number={}", number(v, "group", 1, 1_000_000)?)
    };
    let sql = match id {
        "ASMManager1" => match operation {
            "Disk Groups" => "SELECT group_number,name,state,type,total_mb,free_mb,usable_file_mb,required_mirror_free_mb FROM v$asm_diskgroup ORDER BY group_number".into(),
            "Disks" => format!("SELECT group_number,disk_number,name,path,mount_status,header_status,mode_status,state,total_mb,free_mb FROM v$asm_disk{group} ORDER BY group_number,disk_number"),
            "Attributes" => format!("SELECT group_number,name,value,read_only,system_created FROM v$asm_attribute{group} ORDER BY group_number,name"),
            "Templates" => format!("SELECT group_number,entry_number,name,redundancy,stripe,system FROM v$asm_template{group} ORDER BY group_number,entry_number"),
            "Operations" => format!("SELECT group_number,operation,state,power,actual,sofar,est_work,est_rate,est_minutes FROM v$asm_operation{group}"),
            "Files, Directories, and Aliases" => format!("SELECT group_number,file_number,name,alias_directory,system_created,parent_index FROM v$asm_alias{group} ORDER BY group_number,parent_index,name"),
            "User Groups" => format!("SELECT * FROM v$asm_usergroup{group}"),
            "Usage" => format!("SELECT group_number,name,total_mb,free_mb,total_mb-free_mb AS used_mb,ROUND((total_mb-free_mb)*100/NULLIF(total_mb,0),2) AS pct_used FROM v$asm_diskgroup{group}"),
            "Clients" => format!("SELECT group_number,instance_name,db_name,status,software_version,compatible_version FROM v$asm_client{group} ORDER BY group_number,instance_name"),
            "Space History" => format!("SELECT SYSTIMESTAMP AS sampled_at,group_number,name,total_mb,free_mb,usable_file_mb FROM v$asm_diskgroup{group}"),
            "IO History" => format!("SELECT SYSTIMESTAMP AS sampled_at,group_number,instname,dbname,reads,writes,read_errs,write_errs,bytes_read,bytes_written FROM v$asm_disk_iostat{group}"),
            _ => bail!("Unknown ASM page"),
        },
        "NLSParameters1" => format!("SELECT parameter,value FROM {} ORDER BY parameter", match operation {"Session"=>"nls_session_parameters", "Instance"=>"nls_instance_parameters", "Database"=>"nls_database_parameters", _=>bail!("Unknown NLS page")}),
        "mAlertLogViewer" => {
            let search = value(v,"search");
            let filter = if search.is_empty() {String::new()} else {format!(" AND INSTR(UPPER(message_text),UPPER({}))>0",literal(search))};
            format!("SELECT * FROM (SELECT originating_timestamp,message_type,message_level,component_id,message_text FROM v$diag_alert_ext WHERE originating_timestamp>=SYSTIMESTAMP-NUMTODSINTERVAL({},'HOUR'){filter} ORDER BY originating_timestamp DESC) WHERE ROWNUM<={}", number(v,"hours",1,8760)?,number(v,"limit",1,100_000)?)
        },
        "mLogSwitchFrequencyMap" => {
            let days = number(v,"days",1,3660)?;
            if operation == "Frequency Map" {
                let hours = (0..24).map(|hour| format!("SUM(CASE WHEN TO_CHAR(first_time,'HH24')='{hour:02}' THEN 1 ELSE 0 END) AS \"{hour:02}\"")).collect::<Vec<_>>().join(",");
                format!("SELECT TO_CHAR(first_time,'YYYY-MM-DD') AS day,thread#,{hours},COUNT(*) AS total FROM v$log_history WHERE first_time>=TRUNC(SYSDATE)-{days} GROUP BY TO_CHAR(first_time,'YYYY-MM-DD'),thread# ORDER BY day DESC,thread#")
            } else {
                format!("SELECT thread#,sequence#,first_change#,first_time,next_change# FROM v$log_history WHERE first_time>=TRUNC(SYSDATE)-{days} ORDER BY first_time DESC")
            }
        }
        "TraceOptimization1" => {
            let sql_id = value(v,"sql_id");
            ensure!(sql_id.is_empty() || sql_id.len()==13 && sql_id.bytes().all(|ch|ch.is_ascii_lowercase() || ch.is_ascii_digit()),"Select a valid SQL ID on the SQL page");
            match operation {
                "SQL" => format!("SELECT * FROM (SELECT sql_id,child_number,executions,elapsed_time,cpu_time,buffer_gets,disk_reads,rows_processed,last_active_time,sql_fulltext FROM v$sql ORDER BY elapsed_time DESC) WHERE ROWNUM<={}", number(v,"limit",1,100_000)?),
                "Explain Plan" => {ensure!(!sql_id.is_empty(),"Select a SQL statement first");format!("SELECT plan_table_output FROM TABLE(DBMS_XPLAN.DISPLAY_CURSOR({},NULL,'TYPICAL'))", literal(sql_id))},
                "Sessions" => {ensure!(!sql_id.is_empty(),"Select a SQL statement first");format!("SELECT inst_id,sid,serial#,username,status,event,sql_id,sql_child_number FROM gv$session WHERE sql_id={} ORDER BY inst_id,sid", literal(sql_id))},
                _ => bail!("Unknown SGA page"),
            }
        }
        "ProfilerAnalysis1" => {
            let run = if value(v,"run_id").is_empty() {"(SELECT MAX(runid) FROM plsql_profiler_runs)".into()} else {number(v,"run_id",1,u64::MAX)?.to_string()};
            match operation {
                "Runs" => "SELECT runid,run_date,run_owner,run_comment,run_total_time FROM plsql_profiler_runs ORDER BY runid DESC".into(),
                "Units" => format!("SELECT runid,unit_number,unit_type,unit_owner,unit_name,total_time FROM plsql_profiler_units WHERE runid={run} ORDER BY unit_number"),
                "Lines" => format!("SELECT d.unit_number,u.unit_owner,u.unit_name,d.line#,d.total_occur,d.total_time,d.min_time,d.max_time FROM plsql_profiler_data d JOIN plsql_profiler_units u ON u.runid=d.runid AND u.unit_number=d.unit_number WHERE d.runid={run} ORDER BY d.unit_number,d.line#"),
                _ => bail!("Unknown Profiler page"),
            }
        }
        _ => bail!("Unknown diagnostic tool"),
    };
    if id == "ASMManager1" && !matches!(operation, "Clients" | "Space History" | "IO History") {
        let groups = "SELECT group_number,name,state,type,total_mb,free_mb,usable_file_mb,required_mirror_free_mb FROM v$asm_diskgroup ORDER BY group_number".to_owned();
        let detail = if operation == "Disk Groups" {
            format!(
                "SELECT group_number,disk_number,name,path,mount_status,header_status,mode_status,state,total_mb,free_mb FROM v$asm_disk{group} ORDER BY group_number,disk_number"
            )
        } else {
            sql
        };
        return Ok(Plan::Sql {
            statements: vec![groups, detail],
            write: false,
            pack: None,
        });
    }
    Ok(Plan::read(sql))
}
