use super::*;
use anyhow::ensure;
use serde_json::{Value, json};
use std::fmt::Write as _;

pub(super) fn select_only(input: &str) -> Result<String> {
    let statements = crate::sql_engine::split_statements(input);
    ensure!(statements.len() == 1, "Enter one SELECT statement");
    let text = crate::sql_engine::strip_leading_comments(&statements[0]);
    let word = text.split_whitespace().next().unwrap_or("").to_uppercase();
    ensure!(
        matches!(word.as_str(), "SELECT" | "WITH"),
        "Only SELECT or WITH queries can be exported"
    );
    ensure!(
        !crate::sql_engine::code_tokens(text)
            .any(|token| token.as_str().eq_ignore_ascii_case("UPDATE")),
        "Locking SELECT is not supported for export"
    );
    Ok(statements[0].clone())
}

pub(super) fn dataset(result: &QueryResult, format: &str) -> Result<String> {
    let cell = |value: &Value| {
        if let Some(text) = value.as_str() {
            text.to_owned()
        } else if value.is_null() {
            String::new()
        } else {
            value.to_string()
        }
    };
    let mut out = String::new();
    match format {
        "CSV" => {
            let escape = |text: &str| format!("\"{}\"", text.replace('"', "\"\""));
            writeln!(
                out,
                "{}",
                result
                    .columns
                    .iter()
                    .map(|column| escape(&column.name))
                    .collect::<Vec<_>>()
                    .join(",")
            )?;
            for row in &result.rows {
                writeln!(
                    out,
                    "{}",
                    row.iter()
                        .map(|value| escape(&cell(value)))
                        .collect::<Vec<_>>()
                        .join(",")
                )?;
            }
        }
        "JSON" => {
            out =
                serde_json::to_string_pretty(&json!({"columns":result.columns,"rows":result.rows}))?
        }
        _ if format.starts_with("INSERT ") => {
            let target = format
                .trim_start_matches("INSERT ")
                .split('.')
                .map(identifier)
                .collect::<Result<Vec<_>>>()?
                .join(".");
            let columns = result
                .columns
                .iter()
                .map(|column| super::super::sql_identifier(&column.name))
                .collect::<Vec<_>>()
                .join(",");
            for row in &result.rows {
                let values = row
                    .iter()
                    .map(super::super::sql_literal)
                    .collect::<Vec<_>>()
                    .join(",");
                writeln!(out, "INSERT INTO {target} ({columns}) VALUES ({values});")?;
            }
        }
        _ => bail!("Unknown export format"),
    }
    Ok(out)
}

fn escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
pub(super) async fn html(backend: &dyn OracleBackend, schema: Option<&str>) -> Result<String> {
    let owners = match schema {
        Some(schema) => vec![schema.into()],
        None => backend.list_schemas(true).await?,
    };
    let mut out = String::from(
        "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><title>Database documentation</title><style>body{font:14px system-ui;margin:32px;color:#202020}table{border-collapse:collapse}th,td{padding:7px 12px;border:1px solid #ddd;text-align:left}pre{white-space:pre-wrap}</style><h1>Database documentation</h1>",
    );
    for owner in owners {
        writeln!(out, "<h2>{}</h2>", escape(&owner))?;
        for kind in [
            "TABLE",
            "VIEW",
            "PACKAGE",
            "PROCEDURE",
            "FUNCTION",
            "SEQUENCE",
        ] {
            writeln!(out, "<h3>{}</h3>", escape(kind))?;
            for object in backend.list_objects(&owner, kind, None).await? {
                let detail = backend
                    .get_object_detail(&owner, kind, &object.name)
                    .await?;
                writeln!(out, "<h4>{}</h4>", escape(&object.name))?;
                for tab in detail.tabs {
                    if tab.tab_id.eq_ignore_ascii_case("data") {
                        continue;
                    }
                    writeln!(out, "<h5>{}</h5>", escape(&tab.label))?;
                    if let Some(text) = tab.text {
                        writeln!(out, "<pre>{}</pre>", escape(&text))?;
                    }
                    if !tab.columns.is_empty() {
                        out.push_str("<table><tr>");
                        for column in tab.columns {
                            write!(out, "<th>{}</th>", escape(&column.name))?;
                        }
                        out.push_str("</tr>");
                        for row in tab.rows {
                            out.push_str("<tr>");
                            for value in row {
                                write!(
                                    out,
                                    "<td>{}</td>",
                                    escape(&super::super::session_browser::text(&value))
                                )?;
                            }
                            out.push_str("</tr>");
                        }
                        out.push_str("</table>");
                    }
                }
            }
        }
    }
    out.push_str("</html>");
    Ok(out)
}

pub(super) async fn compare(
    backend: &dyn OracleBackend,
    source: &str,
    target: &str,
    tables: &[String],
    data: bool,
    object: Option<(String, String)>,
    output: &mut Output,
) -> Result<()> {
    identifier(source)?;
    identifier(target)?;
    if data {
        let tables = if tables.is_empty() {
            backend
                .list_objects(source, "TABLE", None)
                .await?
                .into_iter()
                .map(|object| object.name)
                .collect()
        } else {
            tables.to_vec()
        };
        for table in tables {
            let result = backend.compare_data(source, &table, target, &table).await?;
            writeln!(
                output.text,
                "{} · source {} · target {} · matching {} · {} differences",
                table,
                result.source_count,
                result.target_count,
                result.matches_count,
                result.source_only.len() + result.target_only.len() + result.differences.len()
            )?;
            for (caption, data) in [
                ("Source only", result.source_only),
                ("Target only", result.target_only),
            ] {
                if let Some(first) = data.first().and_then(Value::as_object) {
                    let columns = first.keys().cloned().collect::<Vec<_>>();
                    let rows = data
                        .iter()
                        .map(|row| columns.iter().map(|column| row[column].clone()).collect())
                        .collect();
                    output
                        .grids
                        .push((format!("{table} · {caption}"), grid(&columns, rows)));
                }
            }
            let mut changed = Vec::new();
            for difference in result.differences {
                if let Some(source) = difference["source"].as_object() {
                    for (column, value) in source {
                        if value != &difference["target"][column] {
                            changed.push(vec![
                                json!(column),
                                value.clone(),
                                difference["target"][column].clone(),
                            ]);
                        }
                    }
                }
            }
            if !changed.is_empty() {
                output.grids.push((
                    format!("{table} · Changed"),
                    grid(
                        &["Column".into(), "Source".into(), "Target".into()],
                        changed,
                    ),
                ));
            }
        }
    } else if let Some((kind, name)) = object {
        let source_ddl = backend
            .export_ddl(
                source,
                std::slice::from_ref(&kind),
                std::slice::from_ref(&name),
            )
            .await?;
        let target_ddl = backend.export_ddl(target, &[kind], &[name]).await?;
        output.text = if super::super::oracle_thin::compare::normalized_ddl(&source_ddl, source)
            == super::super::oracle_thin::compare::normalized_ddl(&target_ddl, target)
        {
            "Definitions match".into()
        } else {
            format!("SOURCE\n{source_ddl}\nTARGET\n{target_ddl}")
        };
    }
    Ok(())
}

pub(super) fn data_pump_plan(v: &Values, import: bool) -> Result<Plan> {
    identifier(value(v, "directory"))?;
    identifier(value(v, "schema"))?;
    identifier(value(v, "job"))?;
    let file = value(v, "dumpfile");
    ensure!(
        !file.contains(['/', '\\', '\n', '\r']),
        "Dump file must be a file name within the Oracle DIRECTORY"
    );
    let schema_filter = format!("IN ({})", literal(&catalog_name(value(v, "schema"))));
    let parameter = if import {
        format!(
            "DBMS_DATAPUMP.SET_PARAMETER(h,'TABLE_EXISTS_ACTION',{});",
            literal(value(v, "table_exists"))
        )
    } else {
        String::new()
    };
    let sql=format!("DECLARE h NUMBER; BEGIN h:=DBMS_DATAPUMP.OPEN(operation=>{},job_mode=>'SCHEMA',job_name=>{});
        DBMS_DATAPUMP.ADD_FILE(handle=>h,filename=>{},directory=>{},filetype=>DBMS_DATAPUMP.KU$_FILE_TYPE_DUMP_FILE);
        DBMS_DATAPUMP.ADD_FILE(handle=>h,filename=>{},directory=>{},filetype=>DBMS_DATAPUMP.KU$_FILE_TYPE_LOG_FILE);
        DBMS_DATAPUMP.METADATA_FILTER(h,'SCHEMA_EXPR',{}); {parameter}
        DBMS_DATAPUMP.START_JOB(h); DBMS_DATAPUMP.DETACH(h);
        EXCEPTION WHEN OTHERS THEN IF h IS NOT NULL THEN BEGIN DBMS_DATAPUMP.DETACH(h); EXCEPTION WHEN OTHERS THEN NULL; END; END IF; RAISE; END;",
        literal(if import {"IMPORT"}else{"EXPORT"}),literal(&catalog_name(value(v,"job"))),literal(file),literal(&catalog_name(value(v,"directory"))),
        literal(&format!("{}.log",value(v,"job"))),literal(&catalog_name(value(v,"directory"))),literal(&schema_filter));
    Ok(Plan::write(sql))
}

pub(super) fn dump_info_plan(v: &Values) -> Result<Plan> {
    identifier(value(v, "directory"))?;
    Ok(Plan::read(format!("DECLARE info SYS.KU$_DUMPFILE_INFO; kind NUMBER; BEGIN
        DBMS_DATAPUMP.GET_DUMPFILE_INFO(filename=>{},directory=>{},info_table=>info,filetype=>kind);
        DBMS_OUTPUT.PUT_LINE('File type '||kind);
        FOR i IN 1..info.COUNT LOOP DBMS_OUTPUT.PUT_LINE(info(i).item_code||' = '||info(i).value); END LOOP; END;",
        literal(value(v,"dumpfile")),literal(&catalog_name(value(v,"directory"))))))
}

pub(super) fn awr_plan(v: &Values, op: &str) -> Result<Plan> {
    let begin = number(v, "begin_snap", 1, u64::MAX)?;
    let next = begin
        .checked_add(1)
        .ok_or_else(|| anyhow::anyhow!("Begin snapshot is too large"))?;
    let end = number(v, "end_snap", next, u64::MAX)?;
    let sql = if op == "AWR report" {
        format!(
            "SELECT output FROM TABLE(DBMS_WORKLOAD_REPOSITORY.AWR_REPORT_TEXT((SELECT dbid FROM v$database),(SELECT instance_number FROM v$instance),{begin},{end}))"
        )
    } else {
        let task = format!("VOAD_ADDM_{}", uuid::Uuid::new_v4().simple());
        return Ok(Plan::Advisor {
            setup: format!(
                "BEGIN DBMS_ADDM.ANALYZE_DB(task_name=>{},begin_snapshot=>{begin},end_snapshot=>{end}); END;",
                literal(&task)
            ),
            report: format!(
                "SELECT DBMS_ADDM.GET_REPORT({}) AS report FROM dual",
                literal(&task)
            ),
            cleanup: format!("BEGIN DBMS_ADVISOR.DELETE_TASK({}); END;", literal(&task)),
            pack: Some("DIAGNOSTIC"),
        });
    };
    Ok(Plan::Sql {
        statements: vec![sql],
        write: false,
        pack: Some("DIAGNOSTIC"),
    })
}

pub(super) fn segment_advisor_plan(v: &Values) -> Result<Plan> {
    let task = format!("VOAD_SEG_{}", uuid::Uuid::new_v4().simple());
    let name = literal(&task);
    Ok(Plan::Advisor{
        setup:format!("DECLARE task_id NUMBER; object_id NUMBER; BEGIN
            DBMS_ADVISOR.CREATE_TASK(advisor_name=>'Segment Advisor',task_id=>task_id,task_name=>{name});
            DBMS_ADVISOR.CREATE_OBJECT(task_name=>{name},object_type=>{},attr1=>{},attr2=>{},attr3=>NULL,attr4=>NULL,attr5=>NULL,object_id=>object_id);
            DBMS_ADVISOR.SET_TASK_PARAMETER({name},'RECOMMEND_ALL','TRUE'); DBMS_ADVISOR.EXECUTE_TASK({name}); END;",
            literal(&catalog_name(value(v,"type"))),literal(&catalog_name(value(v,"schema"))),literal(&catalog_name(value(v,"name")))),
        report:format!("SELECT DBMS_ADVISOR.GET_TASK_REPORT({name},'TEXT','ALL') AS report FROM dual"),
        cleanup:format!("BEGIN DBMS_ADVISOR.DELETE_TASK({name}); END;"),pack:None,
    })
}

pub(super) fn redefinition_plan(v: &Values, op: &str) -> Result<Plan> {
    identifier(value(v, "schema"))?;
    identifier(value(v, "name"))?;
    identifier(value(v, "interim"))?;
    let owner = literal(&catalog_name(value(v, "schema")));
    let table = literal(&catalog_name(value(v, "name")));
    let interim = literal(&catalog_name(value(v, "interim")));
    let call = match op {
        "Check eligibility" => {
            format!("DBMS_REDEFINITION.CAN_REDEF_TABLE(uname=>{owner},tname=>{table});")
        }
        "Start" => format!(
            "DBMS_REDEFINITION.START_REDEF_TABLE(uname=>{owner},orig_table=>{table},int_table=>{interim},col_mapping=>{});",
            literal(value(v, "mapping"))
        ),
        "Copy dependents" => {
            return Ok(Plan::write(format!(
                "DECLARE errors PLS_INTEGER; BEGIN DBMS_REDEFINITION.COPY_TABLE_DEPENDENTS(uname=>{owner},orig_table=>{table},int_table=>{interim},num_errors=>errors); IF errors>0 THEN RAISE_APPLICATION_ERROR(-20001,'Dependent object errors: '||errors); END IF; END;"
            )));
        }
        "Synchronize" => format!(
            "DBMS_REDEFINITION.SYNC_INTERIM_TABLE(uname=>{owner},orig_table=>{table},int_table=>{interim});"
        ),
        "Finish" => format!(
            "DBMS_REDEFINITION.FINISH_REDEF_TABLE(uname=>{owner},orig_table=>{table},int_table=>{interim});"
        ),
        "Abort" => format!(
            "DBMS_REDEFINITION.ABORT_REDEF_TABLE(uname=>{owner},orig_table=>{table},int_table=>{interim});"
        ),
        _ => bail!("Unknown redefinition phase"),
    };
    Ok(Plan::write(format!("BEGIN {call} END;")))
}

pub(super) fn grid(columns: &[String], rows: Vec<Vec<Value>>) -> QueryResult {
    QueryResult {
        columns: columns
            .iter()
            .map(|name| crate::models::ColumnMeta {
                name: name.clone(),
                data_type: "VARCHAR2".into(),
                nullable: true,
            })
            .collect(),
        rows_affected: rows.len() as u64,
        rows,
        elapsed_ms: 0,
        statement_type: "REPORT".into(),
        message: String::new(),
        dbms_output: vec![],
        auto_trace: vec![],
        warnings: vec![],
        editable_table: None,
    }
}
