use super::operations::{choice, field, optional, password, sql};
use super::*;

pub(super) fn definition(id: &str) -> Option<Definition> {
    let (id, title, extra, operations): (_, _, Vec<Field>, &'static [&'static str]) = match id {
        "mTable" => (
            "mTable",
            "Create Table",
            vec![sql(
                "definition",
                "Columns and constraints",
                "ID NUMBER PRIMARY KEY",
            )],
            &["Create"],
        ),
        "mView" => (
            "mView",
            "Create View",
            vec![sql("query", "Defining SELECT", "SELECT * FROM DUAL")],
            &["Create"],
        ),
        "mIndex" => (
            "mIndex",
            "Create Index",
            vec![
                field("target", "Table", ""),
                field("columns", "Columns", ""),
                choice("unique", "Unique", &["FALSE", "TRUE"]),
            ],
            &["Create"],
        ),
        "mSequence" => (
            "mSequence",
            "Create Sequence",
            vec![
                field("start", "Start with", "1"),
                field("increment", "Increment by", "1"),
                field("cache", "Cache size", "20"),
            ],
            &["Create"],
        ),
        "mSynonym" => (
            "mSynonym",
            "Create Synonym",
            vec![
                field("target_schema", "Target schema", ""),
                field("target", "Target object", ""),
            ],
            &["Create"],
        ),
        "mTrigger" => (
            "mTrigger",
            "Create Trigger",
            vec![
                field("target", "Table", ""),
                choice("timing", "Timing", &["BEFORE", "AFTER"]),
                choice("event", "Event", &["INSERT", "UPDATE", "DELETE"]),
                sql("body", "PL/SQL body", "BEGIN\n  NULL;\nEND;"),
            ],
            &["Create"],
        ),
        "mUser" => (
            "mUser",
            "Create User",
            vec![
                password("password"),
                field("tablespace", "Default tablespace", "USERS"),
            ],
            &["Create"],
        ),
        "mRole" => ("mRole", "Create Role", vec![], &["Create"]),
        "mTablespace" => (
            "mTablespace",
            "Create Tablespace",
            vec![
                field("path", "Server datafile path", ""),
                field("size", "Size in MB", "100"),
            ],
            &["Create"],
        ),
        "mDataCompare" => (
            "mDataCompare",
            "Compare Data",
            vec![
                field("target_schema", "Target schema", ""),
                field("target", "Target table", ""),
            ],
            &["Compare"],
        ),
        "bbCompareMultipleSchemas" => (
            "bbCompareMultipleSchemas",
            "Compare Schemas",
            vec![field("target_schema", "Target schema", "")],
            &["Compare"],
        ),
        "bbExportDDL" => (
            "bbExportDDL",
            "Export DDL",
            vec![
                field("types", "Object types", "TABLE,VIEW,SEQUENCE"),
                optional("names", "Object names", ""),
            ],
            &["Generate script"],
        ),
        "ImportTableData" => (
            "ImportTableData",
            "Import Table Data",
            vec![
                choice("delimiter", "Delimiter", &["Comma", "Semicolon", "Tab"]),
                sql("csv", "CSV with header", ""),
            ],
            &["Generate INSERTs"],
        ),
        "bbGenerateData" => (
            "bbGenerateData",
            "Generate Data",
            vec![field("rows", "Rows to generate", "100")],
            &["Generate INSERTs"],
        ),
        _ => return None,
    };
    let mut fields = vec![field("schema", "Schema", "")];
    if !matches!(id, "bbCompareMultipleSchemas" | "bbExportDDL") {
        fields.push(field(
            "name",
            if id == "mDataCompare" {
                "Source table"
            } else if matches!(id, "ImportTableData" | "bbGenerateData") {
                "Target table"
            } else {
                "Name"
            },
            "",
        ));
    }
    fields.extend(extra);
    Some(Definition {
        id,
        title,
        fields,
        operations,
    })
}

pub(super) fn build(id: &str, v: &Values) -> Result<Plan> {
    let q = || qualified(v);
    let name = || identifier(value(v, "name"));
    let schema = || identifier(value(v, "schema"));
    let clause = |key| -> Result<String> {
        let text = value(v, key);
        ensure!(
            !text.is_empty()
                && !crate::sql_engine::code_tokens(text)
                    .any(|token| matches!(token.as_str(), ";" | "/")),
            "Enter one SQL clause"
        );
        Ok(text.into())
    };
    let sql = match id {
        "mTable" => format!("CREATE TABLE {} ({})", q()?, clause("definition")?),
        "mView" => {
            let query = reports::select_only(value(v, "query"))?;
            format!("CREATE OR REPLACE VIEW {} AS {query}", q()?)
        }
        "mIndex" => {
            let columns = names(value(v, "columns"))?
                .iter()
                .map(|item| identifier(item))
                .collect::<Result<Vec<_>>>()?
                .join(",");
            ensure!(!columns.is_empty(), "Choose index columns");
            format!(
                "CREATE {}INDEX {} ON {}.{} ({columns})",
                if value(v, "unique") == "TRUE" {
                    "UNIQUE "
                } else {
                    ""
                },
                q()?,
                schema()?,
                identifier(value(v, "target"))?
            )
        }
        "mSequence" => {
            let cache = number(v, "cache", 0, 1_000_000)?;
            format!(
                "CREATE SEQUENCE {} START WITH {} INCREMENT BY {} {}",
                q()?,
                number(v, "start", 1, u64::MAX)?,
                number(v, "increment", 1, u64::MAX)?,
                if cache == 0 {
                    "NOCACHE".into()
                } else {
                    ensure!(cache >= 2, "Cache must be zero or at least two");
                    format!("CACHE {cache}")
                }
            )
        }
        "mSynonym" => format!(
            "CREATE OR REPLACE SYNONYM {} FOR {}.{}",
            q()?,
            identifier(value(v, "target_schema"))?,
            identifier(value(v, "target"))?
        ),
        "mTrigger" => {
            let body = value(v, "body");
            ensure!(
                crate::sql_engine::is_plsql_unit(body),
                "Enter a BEGIN or DECLARE block"
            );
            format!(
                "CREATE OR REPLACE TRIGGER {} {} {} ON {}.{} FOR EACH ROW\n{body}",
                q()?,
                value(v, "timing"),
                value(v, "event"),
                schema()?,
                identifier(value(v, "target"))?
            )
        }
        "mUser" => {
            let secret = value(v, "password");
            ensure!(
                !secret.contains(['"', '\0', '\n', '\r']),
                "Password contains an unsupported character"
            );
            format!(
                "CREATE USER {} IDENTIFIED BY \"{secret}\" DEFAULT TABLESPACE {}",
                name()?,
                identifier(value(v, "tablespace"))?
            )
        }
        "mRole" => format!("CREATE ROLE {}", name()?),
        "mTablespace" => format!(
            "CREATE TABLESPACE {} DATAFILE {} SIZE {}M AUTOEXTEND ON",
            name()?,
            literal(value(v, "path")),
            number(v, "size", 1, 100_000_000)?
        ),
        "bbCompareMultipleSchemas" => {
            return Ok(Plan::CompareSchemas {
                source: value(v, "schema").into(),
                target: value(v, "target_schema").into(),
            });
        }
        "mDataCompare" => {
            return Ok(Plan::CompareTable {
                source: value(v, "schema").into(),
                table: value(v, "name").into(),
                target: value(v, "target_schema").into(),
                target_table: value(v, "target").into(),
            });
        }
        "bbExportDDL" => {
            return Ok(Plan::ExportDdl {
                schema: value(v, "schema").into(),
                types: value(v, "types")
                    .split(',')
                    .map(str::trim)
                    .filter(|kind| !kind.is_empty())
                    .map(str::to_uppercase)
                    .collect(),
                names: names(value(v, "names"))?,
                database: false,
            });
        }
        "ImportTableData" => {
            let delimiter = match value(v, "delimiter") {
                "Comma" => b',',
                "Semicolon" => b';',
                _ => b'\t',
            };
            let (_, text) = crate::data_exchange::csv_insert_sql(
                value(v, "schema"),
                value(v, "name"),
                value(v, "csv"),
                delimiter,
            )?;
            return Ok(Plan::Document(text));
        }
        "bbGenerateData" => {
            let table = q()?;
            let mut text = String::new();
            use std::fmt::Write;
            for row in 1..=number(v, "rows", 1, 1_000_000)? {
                writeln!(
                    text,
                    "INSERT INTO {table} (ID, NAME) VALUES ({row}, 'Sample_{row}');"
                )?;
            }
            return Ok(Plan::Document(text));
        }
        _ => bail!("Unknown database form"),
    };
    Ok(Plan::write(sql))
}
