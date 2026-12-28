//! Parameters for operations where Oracle has no single generic ALTER syntax.
use super::*;

pub(super) fn fields(kind: &str) -> Option<&'static [&'static str]> {
    Some(match kind {
        "DATABASE LINK" => &["Remote user", "New password", "Confirm password"],
        "TABLESPACE" => &["File operation", "Datafile", "Size (MB)"],
        "DIMENSION" => &["Additional level", "Table", "Column"],
        "EDITION" => &["Confirm edition name"],
        "INDEXTYPE" => &["Operator", "Argument type"],
        "JAVA CLASS" => &["Resolution"],
        "JAVA RESOURCE" => &["Oracle directory", "Server filename"],
        "OPERATOR" => &["Argument type", "Return type", "Function"],
        "OUTLINE" => &["Category"],
        "RESOURCE PLAN" => &["Consumer group", "Allocation (%)"],
        "SQL PROFILE" => &["Profile status"],
        "TRANSFORM" => &["Target attribute", "Source expression"],
        "XML SCHEMA" => &["XDiff XML"],
        "ANALYTIC VIEW" | "HIERARCHY" | "ATTRIBUTE DIMENSION" => super::fields(kind, true)?,
        _ => return None,
    })
}
fn pending(body: &str) -> String {
    format!(
        "BEGIN
  DBMS_RESOURCE_MANAGER.CREATE_PENDING_AREA;
  BEGIN
    {body}
    DBMS_RESOURCE_MANAGER.VALIDATE_PENDING_AREA;
    DBMS_RESOURCE_MANAGER.SUBMIT_PENDING_AREA;
  EXCEPTION WHEN OTHERS THEN
    DBMS_RESOURCE_MANAGER.CLEAR_PENDING_AREA;
    RAISE;
  END;
END;"
    )
}

pub(crate) fn drop_sql(kind: &str, name: &str) -> Option<String> {
    if !valid(name) {
        return None;
    }
    let n = literal(name);
    match kind {
        "TABLESPACE"
            if !matches!(
                name.to_ascii_uppercase().as_str(),
                "SYSTEM" | "SYSAUX" | "TEMP" | "USERS"
            ) && !name.to_ascii_uppercase().starts_with("UNDO") =>
        {
            Some(format!("DROP TABLESPACE {}", ident(name)))
        }
        "RESOURCE PLAN" if !name.starts_with("DEFAULT") && !name.starts_with("INTERNAL") => Some(
            pending(&format!("DBMS_RESOURCE_MANAGER.DELETE_PLAN(plan=>{n});")),
        ),
        "SQL PROFILE" => Some(format!(
            "BEGIN DBMS_SQLTUNE.DROP_SQL_PROFILE(name=>{n},ignore=>FALSE); END;"
        )),
        _ => None,
    }
}

fn guard(owner: &str, cmd: &str) -> String {
    let o = literal(owner);
    format!(
        "BEGIN IF SYS_CONTEXT('USERENV','SESSION_USER') <> {o} OR SYS_CONTEXT('USERENV','CURRENT_SCHEMA') <> {o} THEN RAISE_APPLICATION_ERROR(-20002,'Choose the signed-in schema.'); END IF; {cmd}; END;"
    )
}

pub(super) fn ddl(f: &Dialog, reveal: bool) -> Option<String> {
    let k = f.kind.as_str();
    let v = &f.values;
    if v.len() != fields(k)?.len() || v.iter().any(|s| s.trim().is_empty() || s.contains('\0')) {
        return None;
    }
    let n = &f.name;
    let obj = super::super::schema_browser::browser_object_name(&f.owner, k, n);
    let owner = literal(&f.owner);
    let name = literal(n);
    let local = |s: &str| format!("{}.{}", ident(&f.owner), ident(s));
    let types = |s: &str| choices("Argument type").unwrap().contains(&s);
    Some(match k {
        "DATABASE LINK"
            if valid(&v[0])
                && v[1] == v[2]
                && v[1].len() <= 30
                && !v[1].chars().any(|c| c == '"' || c.is_control()) =>
        {
            link_statement(&f.owner, n, None)?;
            let password = if reveal { v[1].as_str() } else { "********" };
            let cmd = format!(
                "ALTER DATABASE LINK {n} CONNECT TO {} IDENTIFIED BY \"{password}\"",
                ident(&v[0])
            );
            guard(&f.owner, &format!("EXECUTE IMMEDIATE {}", literal(&cmd)))
        }
        "TABLESPACE" if !matches!(n.to_ascii_uppercase().as_str(), "SYSTEM" | "SYSAUX") => {
            let size = v[2].parse::<u32>().ok()?;
            if size == 0 || v[1].len() > 512 || v[1].chars().any(char::is_control) {
                return None;
            }
            let path = literal(&v[1]);
            match v[0].as_str() {
                "Add tempfile" => format!(
                    "ALTER TABLESPACE {obj} ADD TEMPFILE {path} SIZE {size}M AUTOEXTEND OFF"
                ),
                "Resize tempfile" => format!(
                    "DECLARE file_id_ NUMBER; BEGIN SELECT file_id INTO file_id_ FROM dba_temp_files WHERE tablespace_name={name} AND file_name={path}; EXECUTE IMMEDIATE 'ALTER DATABASE TEMPFILE ' || file_id_ || ' RESIZE {size}M'; END;"
                ),
                "Add datafile" => format!(
                    "ALTER TABLESPACE {obj} ADD DATAFILE {path} SIZE {size}M AUTOEXTEND OFF"
                ),
                "Resize datafile" => format!(
                    "DECLARE file_id_ NUMBER; BEGIN SELECT file_id INTO file_id_ FROM dba_data_files WHERE tablespace_name={name} AND file_name={path}; EXECUTE IMMEDIATE 'ALTER DATABASE DATAFILE ' || file_id_ || ' RESIZE {size}M'; END;"
                ),
                _ => return None,
            }
        }
        "DIMENSION" if v.iter().all(|s| valid(s)) => format!(
            "ALTER DIMENSION {obj} ADD LEVEL {} IS {}.{}",
            ident(&v[0]),
            local(&v[1]),
            ident(&v[2])
        ),
        "EDITION" if n != "ORA$BASE" && v[0] == *n => format!("ALTER EDITION {obj} UNUSABLE"),
        "INDEXTYPE" if valid(&v[0]) && types(&v[1]) => {
            format!("ALTER INDEXTYPE {obj} ADD {} ({})", local(&v[0]), v[1])
        }
        "JAVA CLASS" if matches!(v[0].as_str(), "RESOLVE" | "COMPILE") => {
            format!("ALTER JAVA CLASS {obj} {}", v[0])
        }
        "JAVA RESOURCE"
            if valid(&v[0])
                && valid(&v[1])
                && !v[1].contains(['/', '\\', ':'])
                && !matches!(v[1].as_str(), "." | "..") =>
        {
            format!(
                "CREATE OR REPLACE JAVA RESOURCE NAMED {obj} USING BFILE ({}, {})",
                ident(&v[0]),
                literal(&v[1])
            )
        }
        "OPERATOR" if types(&v[0]) && types(&v[1]) && valid(&v[2]) => format!(
            "ALTER OPERATOR {obj} ADD BINDING ({}) RETURN {} USING {}",
            v[0],
            v[1],
            local(&v[2])
        ),
        "OUTLINE" if valid(&v[0]) => guard(
            &f.owner,
            &format!(
                "EXECUTE IMMEDIATE {}",
                literal(&format!(
                    "ALTER OUTLINE {} CHANGE CATEGORY TO {}",
                    ident(n),
                    ident(&v[0])
                ))
            ),
        ),
        "RESOURCE PLAN" if valid(&v[0]) => {
            let amount = v[1].parse::<u8>().ok()?;
            if amount > 100 {
                return None;
            }
            pending(&format!(
                "DBMS_RESOURCE_MANAGER.UPDATE_PLAN_DIRECTIVE(plan=>{name},group_or_subplan=>{},new_mgmt_p1=>{amount});",
                literal(&v[0])
            ))
        }
        "SQL PROFILE" if f.licensed => {
            let e=&f.extra;
            let mut sql=String::new();
            let status=match v[0].as_str(){"ENABLED"|"DISABLED"=>&v[0],"Unchanged"=>"",_=>return None};
            for (attr,value) in [("DESCRIPTION",e.description.as_str()),("CATEGORY",&e.category),("STATUS",status),("NAME",&e.rename)]{
                if value.is_empty(){continue;}
                if (attr!="DESCRIPTION"&&!valid(value)) || value.len()>500 ||value.contains('\0'){return None;}
                sql.push_str(&format!("DBMS_SQLTUNE.ALTER_SQL_PROFILE(name=>{name},attribute_name=>'{attr}',value=>{});\n",literal(value)));
            }
            if sql.is_empty(){return None;}
            format!("BEGIN\n{sql}END;")
        },
        "TRANSFORM" => {
            let mut seen = std::collections::BTreeSet::new();
            let mut checks = String::new();
            let mut apply = String::new();
            for (index, (attr, expr)) in std::iter::once((&v[0], &v[1]))
                .chain(f.extra.attributes.iter().map(|(a, b)| (a, b)))
                .enumerate()
            {
                if !valid(attr)
                    || !seen.insert(attr.to_ascii_uppercase())
                    || expr.trim().is_empty()
                    || expr.contains(char::from(0))
                    || expr.len() > 3000
                {
                    return None;
                }
                let i = index + 1;
                checks.push_str(&format!("  SELECT a.attr_no INTO attr_({i}) FROM all_transformations t JOIN all_type_attrs a ON a.owner=t.owner AND a.type_name=t.to_type WHERE t.owner={owner} AND t.name={name} AND a.attr_name={};\n",literal(attr)));
                apply.push_str(&format!(
                    "  DBMS_TRANSFORM.MODIFY_TRANSFORMATION({owner},{name},attr_({i}),{});\n",
                    literal(expr)
                ));
            }
            format!(
                "DECLARE TYPE ids IS TABLE OF NUMBER INDEX BY PLS_INTEGER; attr_ ids; BEGIN\n{checks}{apply}END;"
            )
        }
        "XML SCHEMA" => guard(
            &f.owner,
            &format!(
                "DBMS_XMLSCHEMA.INPLACEEVOLVE({name},XMLTYPE({}))",
                xml_expr(&v[0], false)?
            ),
        ),
        _ => return None,
    })
}

// Construct a CLOB without splitting UTF-8 code points or exceeding a SQL literal.
pub(super) fn xml_expr(text: &str, xsd: bool) -> Option<String> {
    if text.len() > 1_000_000 || text.contains("<!DOCTYPE") {
        return None;
    }
    let doc = roxmltree::Document::parse(text).ok()?;
    let root = doc.root_element();
    if xsd && !root.has_tag_name(("http://www.w3.org/2001/XMLSchema", "schema")) {
        return None;
    }
    if !xsd && !root.tag_name().name().eq_ignore_ascii_case("xdiff") {
        return None;
    }
    if doc.descendants().any(|n| {
        n.is_element()
            && matches!(
                n.tag_name().name(),
                "include" | "import" | "redefine" | "override"
            )
            && n.attribute("schemaLocation").is_some()
    }) {
        return None;
    }
    let mut chunks = vec![];
    let mut remaining = text;
    while !remaining.is_empty() {
        let i = remaining.floor_char_boundary(remaining.len().min(1800));
        chunks.push(format!("TO_CLOB({})", literal(&remaining[..i])));
        remaining = &remaining[i..];
    }
    Some(chunks.join(" ||\n"))
}

pub(super) fn register(f: &Dialog) -> Option<String> {
    let xml = xml_expr(&f.extra.xml, true)?;
    Some(guard(
        &f.owner,
        &format!(
            "DBMS_XMLSCHEMA.REGISTERSCHEMA(schemaurl=>{},schemadoc=>{xml},local=>TRUE,gentypes=>FALSE,gentables=>FALSE)",
            literal(&f.name)
        ),
    ))
}
