use super::*;
use crate::db::session_browser as browser;
use browser::{
    Condition, Operator, Preset, SessionAction, SessionKey, SnapshotRequest, SqlInspection,
};
use serde_json::{Value as Json, json};

fn key_where(alias: &str, key: SessionKey) -> String {
    format!(
        "{alias}.inst_id={} AND {alias}.sid={} AND {alias}.serial#={} AND {alias}.con_id={}",
        key.instance, key.sid, key.serial, key.container
    )
}

fn sql_id_literal(id: &str) -> Result<String> {
    if id.len() != 13
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
    {
        return Err(anyhow!("Invalid Oracle SQL ID"));
    }
    Ok(crate::db::sql_literal(&json!(id)))
}

impl OracleThinBackend {
    // 11g predates multitenant databases. Project the non-CDB container
    // number at the source so filters and identity checks still use all four keys.
    fn browser_view(&self, rac: bool, name: &str) -> String {
        let container = if self.pre_12c { ", 0 AS con_id" } else { "" };
        match (rac, self.pre_12c) {
            (true, false) => format!("gv${name}"),
            (true, true) => format!("(SELECT d.*{container} FROM gv${name} d)"),
            (false, _) => format!("(SELECT d.*, i.instance_number AS inst_id{container} FROM v${name} d CROSS JOIN v$instance i)"),
        }
    }

    fn local_container(&self) -> &'static str {
        if self.pre_12c { "0" } else { "TO_NUMBER(SYS_CONTEXT('USERENV','CON_ID'))" }
    }

    pub(in crate::db) async fn browser_rows(
        &self,
        sql: &str,
        max_rows: usize,
    ) -> Result<(Vec<ColumnMeta>, browser::Rows)> {
        self.browser_rows_bound(sql, &[], max_rows).await
    }

    pub(super) async fn browser_rows_bound(
        &self,
        sql: &str,
        bindings: &[Value],
        max_rows: usize,
    ) -> Result<(Vec<ColumnMeta>, browser::Rows)> {
        let mut conn = self.conn.lock().await;
        if conn.is_closed() {
            self.reconnect_locked(&mut conn).await?;
        }
        let mut columns = Vec::new();
        let mut rows = Vec::new();
        let result = editor::read_pages(
            &conn, sql, bindings, None,
            &mut |page| {
                columns.extend(page.columns);
                rows.extend(page.rows);
            },
            Instant::now(), max_rows,
        ).await;
        self.record_result(&conn, sql, result)?;
        Ok((columns, rows))
    }

    async fn browser_table(&self, sql: &str, max_rows: usize) -> Json {
        match self.browser_rows(sql, max_rows).await {
            Ok((columns, rows)) => json!({"columns":columns,"rows":rows}),
            Err(error) => json!({"columns":[],"rows":[],"error":format!("{error:#}")}),
        }
    }

    async fn browser_instance(&self) -> Result<(i64, i64)> {
        let (_, rows) = self
            .query_raw(
                "SELECT instance_number, TO_NUMBER(SYS_CONTEXT('USERENV','SID')) FROM v$instance",
                1,
            )
            .await?;
        let instance = rows
            .first()
            .and_then(|row| row.first())
            .and_then(Json::as_i64)
            .ok_or_else(|| anyhow!("Oracle instance identity unavailable"))?;
        let monitor = rows[0].get(1).and_then(Json::as_i64).unwrap_or(-1);
        Ok((instance, monitor))
    }

    pub(super) async fn load_browser_snapshot(&self, options: &SnapshotRequest) -> Result<Json> {
        let session = self.browser_view(options.rac, "session");
        let px = self.browser_view(options.rac, "px_session");
        let optional_px = format!("LEFT JOIN (SELECT DISTINCT inst_id,sid,serial#,qcinst_id,qcsid,qcserial# FROM {px} WHERE qcsid<>sid OR qcinst_id<>inst_id) px
            ON px.inst_id=s.inst_id AND px.sid=s.sid AND px.serial#=s.serial#");
        let io = self.browser_view(options.rac, "sess_io");
        let process = self.browser_view(options.rac, "process");
        let need_io = options.preset.needs_io()
            || matches!(
                options.quick_field.as_str(),
                "PHYSICAL_READS" | "BLOCK_CHANGES"
            )
            || options.custom.as_ref().is_some_and(|filter| {
                filter.conditions.iter().any(|condition| {
                    matches!(condition.field.as_str(), "PHYSICAL_READS" | "BLOCK_CHANGES")
                })
            });
        let need_process = matches!(options.quick_field.as_str(), "SPID" | "PGA_USED_MEM")
            || options.custom.as_ref().is_some_and(|filter| {
                filter
                    .conditions
                    .iter()
                    .any(|condition| matches!(condition.field.as_str(), "SPID" | "PGA_USED_MEM"))
            });
        let io_fields = if need_io {
            "io.physical_reads,io.block_changes"
        } else {
            "CAST(NULL AS NUMBER) physical_reads,CAST(NULL AS NUMBER) block_changes"
        };
        let process_fields = if need_process {
            "p.spid,p.pga_used_mem"
        } else {
            "CAST(NULL AS VARCHAR2(30)) spid, CAST(NULL AS NUMBER) pga_used_mem"
        };
        let io_join = if need_io {
            format!("LEFT JOIN {io} io ON io.inst_id=s.inst_id AND io.sid=s.sid")
        } else {
            String::new()
        };
        let process_join = if need_process {
            format!("LEFT JOIN {process} p ON p.inst_id=s.inst_id AND p.addr=s.paddr")
        } else {
            String::new()
        };
        let base = format!("SELECT s.sid,s.serial#,s.username,s.status,s.osuser,s.machine,s.terminal,
            s.program,s.module,s.action,s.event,s.sql_id,s.logon_time,s.last_call_et,
            s.blocking_session,s.state,s.wait_class,s.type,s.sql_trace,s.inst_id,s.con_id,
            s.schemaname,s.server,s.client_identifier,s.service_name,s.resource_consumer_group,
            s.sql_child_number,s.lockwait,s.blocking_instance,s.final_blocking_session,s.final_blocking_instance,
            s.audsid,s.client_info,s.command,s.process,
            s.last_call_calc, {io_fields},{process_fields}, px.qcsid qc_sid,px.qcinst_id qc_inst_id,
            px.qcserial# qc_serial
            FROM (
                SELECT s.*,
                    SYSDATE - (s.last_call_et / 86400) AS last_call_calc
                FROM {session} s
            ) s {io_join} {process_join} {optional_px}");
        let mut predicates = Vec::<String>::new();
        let preset=match options.preset {
            Preset::All => "",
            Preset::Toad => "(UPPER(q.program) LIKE '%TOAD%' OR UPPER(q.program) LIKE '%VOAD%' OR UPPER(q.module) LIKE '%TOAD%' OR UPPER(q.module) LIKE '%VOAD%')",
            Preset::SameUser => "q.username=USER",
            Preset::WaitForLock => "(q.lockwait IS NOT NULL OR q.blocking_session IS NOT NULL)",
            Preset::LastCall => "q.last_call_et>600",
            Preset::DuplicateUsers => "EXISTS (SELECT 1 FROM sessions x WHERE x.username=q.username AND (x.sid<>q.sid OR x.inst_id<>q.inst_id))",
            Preset::DuplicatePrograms => "EXISTS (SELECT 1 FROM sessions x WHERE x.username=q.username AND x.program=q.program AND (x.sid<>q.sid OR x.inst_id<>q.inst_id))",
            Preset::HighIo => "(q.physical_reads>=500 OR q.block_changes>=100)",
            Preset::AboveAverageIo => "(q.physical_reads>0 AND q.physical_reads>=(SELECT AVG(x.physical_reads) FROM sessions x WHERE x.physical_reads>0)
                OR q.block_changes>0 AND q.block_changes>=(SELECT AVG(x.block_changes) FROM sessions x WHERE x.block_changes>0))",
            Preset::Active => "q.status='ACTIVE'", Preset::Inactive => "q.status='INACTIVE'",
            Preset::Dedicated => "q.server='DEDICATED'", Preset::Shared => "q.server='SHARED'",
        };
        if !preset.is_empty() {
            predicates.push(preset.into());
        }
        if options.exclude_background {
            predicates.push("q.username IS NOT NULL AND NVL(UPPER(q.osuser),'?')<>'SYSTEM' AND q.type<>'BACKGROUND'".into());
        }
        if options.exclude_workers {
            predicates.push("q.qc_sid IS NULL".into());
        }
        if options.exclude_toad_background {
            predicates
                .push("(q.type<>'BACKGROUND' OR INSTR(UPPER(NVL(q.program,'?')),'TOAD')=0)".into());
        }
        if !options.quick.trim().is_empty() {
            let columns = if options.quick_field.is_empty() {
                vec![
                    "USERNAME",
                    "OSUSER",
                    "PROGRAM",
                    "STATUS",
                    "MACHINE",
                    "TERMINAL",
                    "SID",
                    "CON_ID",
                    "INST_ID",
                    "MODULE",
                    "SCHEMANAME",
                    "SERVER",
                    "SQL_ID",
                    "EVENT",
                ]
            } else {
                vec![options.quick_field.as_str()]
            };
            let value = crate::db::sql_literal(&json!(options.quick.trim()));
            let mut search = Vec::new();
            for name in columns {
                if name == "SQL_ID" || name == "EVENT" {
                    search.push(format!("INSTR(UPPER(q.{name}),UPPER({value}))>0"));
                } else {
                    search.push(browser::filter_expression(&Condition {
                        field: name.into(),
                        operator: Operator::Contains,
                        value: options.quick.clone(),
                    })?);
                }
            }
            predicates.push(format!("({})", search.join(" OR ")));
        }
        if let Some(filter) = &options.custom
            && !filter.conditions.is_empty()
        {
            let separator = if filter.any { " OR " } else { " AND " };
            let terms = filter
                .conditions
                .iter()
                .map(browser::filter_expression)
                .collect::<Result<Vec<_>>>()?;
            predicates.push(format!("({})", terms.join(separator)));
        }
        let target = options.navigation_target.map(|key| key_where("q", key));
        let predicate = match (predicates.is_empty(), &target) {
            (true, _) => String::new(),
            (false, Some(target)) => format!("WHERE ({}) OR ({target})", predicates.join(" AND ")),
            (false, None) => format!("WHERE {}", predicates.join(" AND ")),
        };
        let priority = target.as_ref().map_or_else(String::new, |target| {
            format!("CASE WHEN {target} THEN 0 ELSE 1 END, ")
        });
        let sql = format!(
            "WITH sessions AS ({base}) SELECT * FROM sessions q {predicate} ORDER BY {priority}q.program,q.inst_id,q.sid"
        );
        let (columns, mut rows) = match self.browser_rows(&sql, 2001).await {
            Ok(data) => data,
            Err(original) if !options.exclude_workers && matches!(
                original.downcast_ref::<oracle_rs::Error>(),
                Some(oracle_rs::Error::OracleError { code: 942 | 1031, .. })
            ) => {
                let without_px=base.replace(&optional_px,"")
                    .replace("px.qcsid qc_sid,px.qcinst_id qc_inst_id,\n            px.qcserial# qc_serial",
                        "CAST(NULL AS NUMBER) qc_sid,CAST(NULL AS NUMBER) qc_inst_id,CAST(NULL AS NUMBER) qc_serial");
                self.browser_rows(
                    &format!(
                        "WITH sessions AS ({without_px}) SELECT * FROM sessions q {predicate}
                    ORDER BY {priority}q.program,q.inst_id,q.sid"
                    ),
                    2001,
                )
                .await
                .map_err(|_| original)?
            }
            Err(error) => return Err(error),
        };
        let truncated = rows.len() > 2000;
        rows.truncate(2000);
        let (instance, monitor) = self.browser_instance().await?;
        let mut result = json!({"sessions":{"columns":columns,"rows":rows},"truncated":truncated,"local_instance":instance,"monitor_sid":monitor});
        match options.top.as_str() {
            "locks" => {
                result["locks"] = self.browser_lock_rows(options.rac, None, false).await;
                result["system_locks"] = self.browser_lock_rows(options.rac, None, true).await;
                result["links"] = self.browser_links(options.rac, None).await;
            }
            "rbs_usage" => result["rbs_usage"] = self.browser_rbs(options.rac, None).await,
            "waits" => {
                let events = self.browser_view(options.rac, "session_event");
                let current = self.browser_view(options.rac, "session_wait");
                let system = self.browser_view(options.rac, "system_event");
                result["waits"]=self.browser_table(&format!(
                    "SELECT s.inst_id,s.sid,s.serial#,s.con_id,s.username,s.program,s.machine,w.event,w.wait_class,
                     w.state,w.seconds_in_wait,w.wait_time_micro,w.p1text,w.p1,w.p2text,w.p2,w.p3text,w.p3
                     FROM {current} w JOIN {session} s ON s.inst_id=w.inst_id AND s.sid=w.sid
                     WHERE w.state='WAITING' ORDER BY s.inst_id,s.sid"),500).await;
                result["wait_events"]=self.browser_table(&format!(
                    "SELECT s.inst_id,s.sid,s.serial#,s.con_id,s.username,s.machine,s.program,w.event,w.wait_class,
                        w.total_waits,w.total_timeouts,w.time_waited_micro,w.average_wait,w.max_wait
                     FROM {events} w JOIN {session} s ON s.inst_id=w.inst_id AND s.sid=w.sid
                     WHERE w.total_waits>0 ORDER BY s.inst_id,s.sid,w.event_id"),2000).await;
                result["wait_system"] = self
                    .browser_table(
                        &format!(
                            "SELECT inst_id,con_id,event,wait_class,total_waits,time_waited_micro
                     FROM {system} WHERE total_waits>0 ORDER BY inst_id,con_id,event_id"
                        ),
                        3000,
                    )
                    .await;
            }
            _ => {}
        }
        Ok(result)
    }

    async fn browser_lock_rows(&self, rac: bool, key: Option<SessionKey>, system: bool) -> Json {
        let container = self.local_container();
        let lock = self.browser_view(rac, "lock");
        let session = self.browser_view(rac, "session");
        let scope = key.map_or_else(|| "1=1".to_owned(), |key| key_where("s", key));
        let kind = if system { "NOT IN" } else { "IN" };
        self.browser_table(&format!("SELECT l.inst_id,l.sid,s.serial#,s.con_id,s.username,s.osuser,s.machine,
            l.type,l.id1,l.id2,l.lmode AS mode_held,l.request AS mode_requested,l.block,l.ctime AS held_seconds,
            o.owner,o.object_type,o.object_name
            FROM {lock} l LEFT JOIN {session} s ON l.inst_id=s.inst_id AND l.sid=s.sid
            LEFT JOIN all_objects o ON l.type='TM' AND l.id1=o.object_id AND l.con_id={container}
            WHERE {scope} AND l.type {kind} ('TM','TX','UL') AND (l.lmode>0 OR l.request>0)
            ORDER BY l.block DESC,l.request DESC,l.inst_id,l.sid,l.type,l.id1,l.id2"),1000).await
    }

    async fn browser_links(&self, rac: bool, key: Option<SessionKey>) -> Json {
        let container = self.local_container();
        let session = self.browser_view(rac, "session");
        let locks = self.browser_view(rac, "lock");
        let scope = key.map_or_else(
            || "1=1".to_owned(),
            |key| format!("({} OR {})", key_where("w", key), key_where("b", key)),
        );
        self.browser_table(&format!("SELECT w.inst_id waiter_inst,w.sid waiter_sid,w.serial# waiter_serial,w.con_id waiter_con,
            b.inst_id blocker_inst,b.sid blocker_sid,b.serial# blocker_serial,b.con_id blocker_con,
            o.owner,o.object_name,l.type lock_type,w.username waiter_user,b.username blocker_user,
            w.event,w.seconds_in_wait,w.sql_id waiter_sql_id,b.sql_id blocker_sql_id,w.row_wait_obj#
            FROM {session} w JOIN {session} b ON w.blocking_instance=b.inst_id AND w.blocking_session=b.sid
            LEFT JOIN {locks} l ON l.inst_id=w.inst_id AND l.sid=w.sid AND l.request>0 AND l.type IN ('TM','TX','UL')
            LEFT JOIN all_objects o ON o.object_id=CASE WHEN l.type='TM' THEN l.id1 ELSE w.row_wait_obj# END
                AND w.con_id={container}
            WHERE w.blocking_session_status='VALID' AND {scope}
            ORDER BY w.inst_id,w.sid,b.inst_id,b.sid,l.type,l.id1,l.id2"),1000).await
    }

    async fn browser_rbs(&self, rac: bool, key: Option<SessionKey>) -> Json {
        let container = self.local_container();
        let session = self.browser_view(rac, "session");
        let tx = self.browser_view(rac, "transaction");
        let rbs = self.browser_view(rac, "rollname");
        let scope = key.map_or_else(|| "1=1".to_owned(), |key| key_where("s", key));
        self.browser_table(&format!("SELECT s.inst_id,s.sid,s.serial#,s.con_id,s.username,s.machine,s.program,
            r.name AS segment_name,d.tablespace_name,t.status,t.start_time,t.cr_get,t.phy_io,t.used_ublk,t.used_urec,t.noundo
            FROM {tx} t JOIN {session} s ON t.inst_id=s.inst_id AND t.ses_addr=s.saddr
            JOIN {rbs} r ON r.inst_id=t.inst_id AND t.xidusn=r.usn AND r.con_id=t.con_id
            LEFT JOIN dba_rollback_segs d ON d.segment_name=r.name AND t.con_id={container}
            WHERE {scope} ORDER BY s.inst_id,s.sid"),500).await
    }

    async fn verified_session(&self, key: SessionKey, rac: bool) -> Result<Json> {
        let session = self.browser_view(rac, "session");
        let sql = format!("SELECT s.* FROM {session} s WHERE {}", key_where("s", key));
        let (columns, rows) = self.query_raw(&sql, 1).await?;
        let row = rows
            .first()
            .ok_or_else(|| anyhow!("Session {key} ended or was replaced"))?;
        Ok(Json::Object(
            columns
                .into_iter()
                .zip(row)
                .map(|(col, value)| (col.name, value.clone()))
                .collect(),
        ))
    }

    pub(super) async fn load_browser_details(
        &self,
        key: SessionKey,
        rac: bool,
        section: &str,
    ) -> Result<Json> {
        let verified = self.verified_session(key, rac).await?;
        let session = self.browser_view(rac, "session");
        let scope = key_where("s", key);
        let mut result = json!({});
        let tab = match section {
            "session_kv" => table_from_object(&verified),
            "process_kv" => {
                let p = self.browser_view(rac, "process");
                self.browser_table(&format!("SELECT p.* FROM {p} p JOIN {session} s ON s.inst_id=p.inst_id AND s.paddr=p.addr WHERE {scope}"),1).await
            }
            "io" => {
                let io = self.browser_view(rac, "sess_io");
                self.browser_table(&format!("SELECT io.* FROM {io} io JOIN {session} s ON s.inst_id=io.inst_id AND s.sid=io.sid WHERE {scope}"),1).await
            }
            "waits" => {
                let current = self.browser_view(rac, "session_wait");
                let events = self.browser_view(rac, "session_event");
                result["current_waits"] = self
                    .browser_table(
                        &format!(
                            "SELECT w.* FROM {current} w
                    JOIN {session} s ON s.inst_id=w.inst_id AND s.sid=w.sid WHERE {scope}"
                        ),
                        1,
                    )
                    .await;
                self.browser_table(&format!("SELECT w.* FROM {events} w JOIN {session} s ON s.inst_id=w.inst_id AND s.sid=w.sid
                    WHERE {scope} ORDER BY w.time_waited_micro DESC,w.event_id"),500).await
            }
            "current_statement" => Json::Null,
            "open_cursors" | "open_cursors_full" => {
                let c = self.browser_view(rac, "open_cursor");
                // V$OPEN_CURSOR on XE 11.2 has the parent address but no
                // CHILD_ADDRESS. Match the parent and return at most one text.
                let (text, full_sql, address) = match (section, self.pre_12c) {
                    ("open_cursors_full", true) => {
                        let sql = self.browser_view(rac, "sql");
                        (format!("COALESCE((SELECT q.sql_fulltext FROM {sql} q
                            WHERE q.inst_id=c.inst_id AND q.sql_id=c.sql_id AND q.address=c.address
                            AND ROWNUM=1), TO_CLOB(c.sql_text)) AS sql_text"), String::new(), "address")
                    }
                    ("open_cursors_full", false) => {
                        let sql = self.browser_view(rac, "sql");
                        ("COALESCE(full_sql.sql_fulltext, TO_CLOB(c.sql_text)) AS sql_text".into(),
                            format!("OUTER APPLY (SELECT q.sql_fulltext FROM {sql} q
                                WHERE q.inst_id=c.inst_id AND q.sql_id=c.sql_id AND q.con_id IN (0,c.con_id)
                                AND q.child_address=c.child_address ORDER BY q.con_id DESC FETCH FIRST 1 ROW ONLY) full_sql"),
                            "child_address")
                    }
                    _ => ("c.sql_text".into(), String::new(), if self.pre_12c { "address" } else { "child_address" }),
                };
                let child=if self.pre_12c { "NULL" } else { "RAWTOHEX(c.child_address)" };
                self.browser_table(&format!("SELECT c.inst_id,c.sid,s.serial#,s.con_id,c.user_name,c.sql_id,{text},c.cursor_type,c.last_sql_active_time,{child} AS child_address
                    FROM {c} c JOIN {session} s ON s.inst_id=c.inst_id AND s.sid=c.sid {full_sql}
                    WHERE {scope} ORDER BY c.last_sql_active_time DESC NULLS LAST,c.sql_id,c.{address}"),500).await
            }
            "access" => {
                let access = self.browser_view(rac, "access");
                self.browser_table(&format!("SELECT a.inst_id,a.sid,s.serial#,a.con_id,a.owner,a.type,a.object
                    FROM {access} a JOIN {session} s ON s.inst_id=a.inst_id AND s.sid=a.sid WHERE {scope}
                    ORDER BY a.owner,a.object,a.type"),500).await
            }
            "locks" => {
                result["links"] = self.browser_links(rac, Some(key)).await;
                result["system_locks"] = self.browser_lock_rows(rac, Some(key), true).await;
                self.browser_lock_rows(rac, Some(key), false).await
            }
            "rbs_usage" => self.browser_rbs(rac, Some(key)).await,
            "long_ops" => {
                let ops = self.browser_view(rac, "session_longops");
                self.browser_table(&format!("SELECT l.inst_id,l.sid,l.serial#,l.con_id,l.context,l.opname,l.target,
                    CASE WHEN l.totalwork > 0 THEN TRUNC(100*l.sofar/l.totalwork,2) END AS pct_complete,l.sofar,l.totalwork,l.units,l.start_time,
                    l.time_remaining,l.elapsed_seconds,l.message,l.sql_id,l.sql_exec_id
                    FROM {ops} l JOIN {session} s ON s.inst_id=l.inst_id AND s.sid=l.sid AND s.serial#=l.serial#
                    WHERE {scope} ORDER BY l.start_time DESC,l.context,l.opname"),200).await
            }
            "statistics" => {
                let stats = self.browser_view(rac, "sesstat");
                let names = self.browser_view(rac, "statname");
                self.browser_table(&format!("SELECT st.inst_id,st.sid,s.serial#,s.con_id,n.class,n.name,st.value FROM {stats} st
                    JOIN {session} s ON s.inst_id=st.inst_id AND s.sid=st.sid
                    JOIN {names} n ON st.statistic#=n.statistic# AND st.inst_id=n.inst_id AND n.con_id IN (0,st.con_id)
                    WHERE {scope} ORDER BY n.class,n.name,n.con_id"),4000).await
            }
            _ => return Err(anyhow!("Unknown Session Browser detail")),
        };
        result[section] = tab;
        Ok(result)
    }

    pub(super) async fn load_browser_sql(
        &self,
        key: SessionKey,
        rac: bool,
        cursor: Option<&str>,
    ) -> Result<SqlInspection> {
        let current = self.verified_session(key, rac).await?;
        let current_id = current["SQL_ID"].as_str().filter(|s| !s.is_empty());
        let previous = cursor.is_none() && current_id.is_none();
        let active = current_id.or_else(|| current["PREV_SQL_ID"].as_str().filter(|s| !s.is_empty()));
        let Some(id) = cursor.or(active) else {
            return Ok(SqlInspection::default());
        };
        let (id,address)=match id.split_once('@'){
            Some((id,addr)) if cursor.is_some() && !self.pre_12c && matches!(addr.len(),8|16) && addr.bytes().all(|b|b.is_ascii_hexdigit()) =>
                (id,format!(" AND child_address=HEXTORAW('{addr}')")),
            Some(_)=>return Err(anyhow!("Invalid cursor address")),
            None=>(id,String::new())
        };
        let id_literal = sql_id_literal(id)?;
        if cursor.is_some() {
            let open = self.browser_view(rac, "open_cursor");
            let (_, found)=self.query_raw(&format!("SELECT 1 FROM {open} WHERE inst_id={} AND sid={} AND con_id IN (0,{}) AND sql_id={id_literal}{address} AND ROWNUM=1",key.instance,key.sid,key.container),1).await?;
            if found.is_empty() {
                return Err(anyhow!("Cursor {id} is no longer open"));
            }
        }
        let sql = self.browser_view(rac, "sql");
        let pinned_child = if cursor.is_none() {
            if current["SQL_ID"].as_str() == Some(id) {
                current["SQL_CHILD_NUMBER"].as_i64()
            } else {
                current["PREV_CHILD_NUMBER"].as_i64()
            }
        } else {
            None
        };
        let child_filter =
            pinned_child.map_or_else(String::new, |child| format!("AND q.child_number={child}"));
        let filter = format!(
            "q.inst_id={} AND q.con_id IN (0,{}) AND q.sql_id={id_literal} {child_filter}{address}",
            key.instance, key.container
        );
        let (cols,rows)=self.browser_rows(&format!("SELECT * FROM (SELECT q.child_number,q.sql_fulltext,q.parsing_schema_name,q.plan_hash_value,
            q.executions,q.rows_processed,q.buffer_gets,q.disk_reads,q.direct_writes,q.cpu_time,q.elapsed_time,q.parse_calls,
            q.fetches,q.loads,q.invalidations,q.application_wait_time,q.concurrency_wait_time,q.cluster_wait_time,q.user_io_wait_time,
            q.first_load_time,q.last_active_time FROM {sql} q WHERE {filter}
            ORDER BY q.con_id DESC,q.last_active_time DESC) WHERE ROWNUM=1"),1).await?;
        // A child can disappear before its parent. Recover only the text for
        // this SQL ID in the same instance/container, never another child's plan.
        let mut statement = rows.first().and_then(|r| r.get(1)).and_then(Json::as_str)
            .unwrap_or_default().to_owned();
        if statement.is_empty() {
            let area = self.browser_view(rac, "sqlarea");
            let (_, parents) = self.browser_rows(&format!(
                "SELECT sql_fulltext FROM (SELECT q.sql_fulltext FROM {area} q
                 WHERE q.inst_id={} AND q.con_id IN (0,{}) AND q.sql_id={id_literal}
                 ORDER BY q.con_id DESC) WHERE ROWNUM=1", key.instance, key.container), 1).await?;
            statement = parents.first().and_then(|r| r.first()).and_then(Json::as_str)
                .unwrap_or_default().to_owned();
        }
        let Some(row) = rows.first() else {
            return Ok(SqlInspection {
                previous,
                sql_id: id.into(),
                child: pinned_child,
                text: statement,
                ..Default::default()
            });
        };
        let child = row[0].as_i64();
        let executions = row[4].as_f64().unwrap_or_default();
        let processed = row[5].as_f64().unwrap_or_default();
        let numeric_metrics = [
            "EXECUTIONS",
            "ROWS_PROCESSED",
            "BUFFER_GETS",
            "DISK_READS",
            "DIRECT_WRITES",
            "CPU_TIME",
            "ELAPSED_TIME",
            "PARSE_CALLS",
            "FETCHES",
            "LOADS",
            "INVALIDATIONS",
            "APPLICATION_WAIT_TIME",
            "CONCURRENCY_WAIT_TIME",
            "CLUSTER_WAIT_TIME",
            "USER_IO_WAIT_TIME",
        ];
        let rows = cols
            .iter()
            .zip(row)
            .filter(|(c, _)| c.name != "SQL_FULLTEXT")
            .map(|(column, value)| {
                let number = value
                    .as_f64()
                    .filter(|_| numeric_metrics.contains(&column.name.as_str()));
                let per = |denominator: f64| {
                    number
                        .filter(|_| denominator > 0.0)
                        .map_or(Json::Null, |n| {
                            json!((n / denominator * 100.0).round() / 100.0)
                        })
                };
                vec![
                    json!(column.name),
                    value.clone(),
                    per(executions),
                    per(processed),
                ]
            })
            .collect();
        let plan = if key.instance == self.browser_instance().await?.0
            && let Some(child) = child
        {
            match self.query_raw(&format!("SELECT plan_table_output FROM TABLE(DBMS_XPLAN.DISPLAY_CURSOR({id_literal},{child},'TYPICAL'))"),500).await {
                Ok((_,rows))=>rows.iter().filter_map(|row|row.first()?.as_str()).collect::<Vec<_>>().join("\n"),
                Err(error)=>format!("Actual cursor plan unavailable: {error}"),
            }
        } else {
            "Actual cursor plan requires a connection to the cursor's instance.".into()
        };
        Ok(SqlInspection {
            previous,
            sql_id: id.into(),
            child,
            text: statement,
            plan,
            information: browser::table(
                &[
                    "Metric / Attribute",
                    "Total",
                    "Per Execution",
                    "Per Row Processed",
                ],
                rows,
            ),
        })
    }

    pub(super) async fn apply_browser_action(
        &self,
        key: SessionKey,
        rac: bool,
        action: SessionAction,
        expected_sql: Option<&str>,
    ) -> Result<String> {
        if self.read_only {
            return Err(anyhow!(
                "Session is Read-Only: session actions are disabled"
            ));
        }
        let current = self.verified_session(key, rac).await?;
        let (local, monitor) = self.browser_instance().await?;
        if key.instance == local
            && key.sid == monitor
            && matches!(
                action,
                SessionAction::Kill | SessionAction::Disconnect { .. } | SessionAction::CancelSql
            )
        {
            return Err(anyhow!("The monitoring connection cannot target itself"));
        }
        if current["TYPE"] == "BACKGROUND" {
            return Err(anyhow!(
                "Oracle background sessions are excluded from session actions"
            ));
        }
        let px = self.browser_view(rac, "px_session");
        let (_, workers) = self
            .query_raw(
                &format!(
                    "SELECT 1 FROM {px} p WHERE {}
            AND (p.qcsid<>p.sid OR p.qcinst_id<>p.inst_id) AND ROWNUM=1",
                    key_where("p", key)
                ),
                1,
            )
            .await?;
        if !workers.is_empty() {
            return Err(anyhow!(
                "Target the parallel query coordinator instead of a worker"
            ));
        }
        let sid = key.sid;
        let serial = key.serial;
        let inst = key.instance;
        let sql = match action {
            SessionAction::Kill => {
                let target = if rac {
                    format!("{sid},{serial},@{inst}")
                } else {
                    format!("{sid},{serial}")
                };
                format!("ALTER SYSTEM KILL SESSION '{target}' IMMEDIATE")
            }
            SessionAction::Disconnect { immediate } => {
                if inst != local {
                    return Err(anyhow!(
                        "Connect to instance {inst} before disconnecting this session"
                    ));
                }
                let mode = if immediate {
                    "IMMEDIATE"
                } else {
                    "POST_TRANSACTION"
                };
                format!("ALTER SYSTEM DISCONNECT SESSION '{sid},{serial}' {mode}")
            }
            SessionAction::CancelSql => {
                anyhow::ensure!(!self.pre_12c, browser::CANCEL_UNAVAILABLE);
                let id=expected_sql.filter(|id|current["SQL_ID"].as_str()==Some(*id))
                    .ok_or_else(||anyhow!("The session's SQL changed or is no longer active. Refresh before cancelling."))?;
                sql_id_literal(id)?;
                format!("ALTER SYSTEM CANCEL SQL '{sid},{serial},@{inst},{id}'")
            }
            SessionAction::TraceOn {
                waits,
                binds,
                plan_stats,
            } => {
                if inst != local {
                    return Err(anyhow!("Connect to instance {inst} to change SQL trace"));
                }
                format!(
                    "BEGIN DBMS_MONITOR.SESSION_TRACE_ENABLE(session_id=>{sid},serial_num=>{serial},waits=>{},binds=>{},plan_stat=>'{}'); END;",
                    if waits { "TRUE" } else { "FALSE" },
                    if binds { "TRUE" } else { "FALSE" },
                    plan_stats.oracle()
                )
            }
            SessionAction::TraceOff => {
                if inst != local {
                    return Err(anyhow!("Connect to instance {inst} to change SQL trace"));
                }
                format!(
                    "BEGIN DBMS_MONITOR.SESSION_TRACE_DISABLE(session_id=>{sid},serial_num=>{serial}); END;"
                )
            }
        };
        self.execute_statement(&sql, 1).await?;
        Ok(format!("{} completed for {key}", action.label()))
    }
}

fn table_from_object(value: &Json) -> Json {
    let rows = value
        .as_object()
        .into_iter()
        .flat_map(|object| object.iter())
        .map(|(name, value)| vec![json!(name), value.clone()])
        .collect();
    browser::table(&["Parameter", "Value"], rows)
}
