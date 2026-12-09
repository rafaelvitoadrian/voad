use crate::models::{TnsEntry, TnsPingResult};
use anyhow::Result;
use regex::Regex;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct NetworkFilesStatus {
    pub tns_admin_dir: String,
    pub oracle_homes: Vec<OracleHomeInfo>,
    pub tnsnames_path: String,
    pub tnsnames_exists: bool,
    pub tnsnames_readonly: bool,
    pub sqlnet_path: String,
    pub sqlnet_exists: bool,
    pub sqlnet_readonly: bool,
    pub ldap_path: String,
    pub ldap_exists: bool,
    pub ldap_readonly: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct OracleHomeInfo {
    pub name: String,
    pub path: String,
    pub driver_kind: String,
    pub is_default: bool,
    pub valid: bool,
}

pub fn voad_network_dir() -> PathBuf {
    crate::paths::voad_network_admin_dir()
}

pub fn resolve_tns_admin_dir() -> PathBuf {
    if let Ok(p) = std::env::var("TNS_ADMIN") {
        let pb = PathBuf::from(&p);
        if pb.exists() {
            return pb;
        }
    }
    if let Ok(oh) = std::env::var("ORACLE_HOME") {
        let pb = PathBuf::from(&oh).join("network").join("admin");
        if pb.exists() {
            return pb;
        }
    }
    voad_network_dir()
}

pub fn ensure_default_network_files() {
    let dir = voad_network_dir();
    let tns_path = dir.join("tnsnames.ora");
    if !tns_path.exists() {
        let sample = r#"# tnsnames.ora — Voad Oracle Network Configuration
# Local built-in Oracle-compatible Sandbox (works immediately offline!)
ORCL_SANDBOX =
  (DESCRIPTION =
    (ADDRESS = (PROTOCOL = TCP)(HOST = sandbox.local)(PORT = 1521))
    (CONNECT_DATA =
      (SERVER = DEDICATED)
      (SERVICE_NAME = ORCL_SANDBOX)
    )
  )

# Example Oracle 23ai Free / XE Local Database
FREEPDB1 =
  (DESCRIPTION =
    (ADDRESS = (PROTOCOL = TCP)(HOST = 127.0.0.1)(PORT = 1521))
    (CONNECT_DATA =
      (SERVER = DEDICATED)
      (SERVICE_NAME = FREEPDB1)
    )
  )

# Example Oracle 19c Production (TCPS / TLS)
PROD_FINANCE =
  (DESCRIPTION =
    (ADDRESS = (PROTOCOL = TCPS)(HOST = db-prod.example.com)(PORT = 2484))
    (CONNECT_DATA =
      (SERVER = DEDICATED)
      (SERVICE_NAME = FINPROD)
    )
  )
"#;
        let _ = std::fs::write(&tns_path, sample);
    }

    let sqlnet_path = dir.join("sqlnet.ora");
    if !sqlnet_path.exists() {
        let sample = r#"# sqlnet.ora — Voad Oracle Network Configuration
NAMES.DIRECTORY_PATH = (TNSNAMES, EZCONNECT, LDAP)
SQLNET.EXPIRE_TIME = 10
SQLNET.INBOUND_CONNECT_TIMEOUT = 60
"#;
        let _ = std::fs::write(&sqlnet_path, sample);
    }

    let ldap_path = dir.join("ldap.ora");
    if !ldap_path.exists() {
        let sample = r#"# ldap.ora — Voad Oracle LDAP Configuration
DIRECTORY_SERVERS = (oid.example.com:389:636)
DEFAULT_ADMIN_CONTEXT = "dc=example,dc=com"
DIRECTORY_SERVER_TYPE = OID
"#;
        let _ = std::fs::write(&ldap_path, sample);
    }
}

fn check_file(p: &Path) -> (bool, bool) {
    if !p.exists() {
        return (false, false);
    }
    let ro = std::fs::metadata(p)
        .map(|m| m.permissions().readonly())
        .unwrap_or(false);
    (true, ro)
}

pub fn get_network_files_status() -> NetworkFilesStatus {
    ensure_default_network_files();
    let dir = resolve_tns_admin_dir();
    let tns_p = dir.join("tnsnames.ora");
    let sql_p = dir.join("sqlnet.ora");
    let ldap_p = dir.join("ldap.ora");
    let (te, tr) = check_file(&tns_p);
    let (se, sr) = check_file(&sql_p);
    let (le, lr) = check_file(&ldap_p);

    let mut homes = vec![OracleHomeInfo {
        name: "Voad Pure-Rust Thin Client (No OCI Required)".into(),
        path: dir.to_string_lossy().to_string(),
        driver_kind: "oracle-rs 0.1.7 (Pure Rust TNS/TTC)".into(),
        is_default: true,
        valid: true,
    }];
    if let Ok(oh) = std::env::var("ORACLE_HOME") {
        homes.push(OracleHomeInfo {
            name: format!("ORACLE_HOME ({})", oh),
            path: oh,
            driver_kind: "System Oracle Home".into(),
            is_default: false,
            valid: true,
        });
    }
    homes.push(OracleHomeInfo {
        name: "Voad Built-in Oracle Sandbox Engine".into(),
        path: "~/.voad/sandbox.db".into(),
        driver_kind: "Local Oracle-Compatible SQLite Sandbox".into(),
        is_default: false,
        valid: true,
    });

    NetworkFilesStatus {
        tns_admin_dir: dir.to_string_lossy().to_string(),
        oracle_homes: homes,
        tnsnames_path: tns_p.to_string_lossy().to_string(),
        tnsnames_exists: te,
        tnsnames_readonly: tr,
        sqlnet_path: sql_p.to_string_lossy().to_string(),
        sqlnet_exists: se,
        sqlnet_readonly: sr,
        ldap_path: ldap_p.to_string_lossy().to_string(),
        ldap_exists: le,
        ldap_readonly: lr,
    }
}

pub fn read_network_file(kind: &str) -> Result<(String, String)> {
    ensure_default_network_files();
    let dir = resolve_tns_admin_dir();
    let fname = match kind.to_lowercase().as_str() {
        "tnsnames" | "tnsnames.ora" => "tnsnames.ora",
        "sqlnet" | "sqlnet.ora" => "sqlnet.ora",
        "ldap" | "ldap.ora" => "ldap.ora",
        _ => anyhow::bail!("Unknown network file kind: {}", kind),
    };
    let path = dir.join(fname);
    let content = if path.exists() {
        std::fs::read_to_string(&path)?
    } else {
        String::new()
    };
    Ok((path.to_string_lossy().to_string(), content))
}

pub fn write_network_file(kind: &str, content: &str) -> Result<String> {
    let dir = resolve_tns_admin_dir();
    std::fs::create_dir_all(&dir)?;
    let fname = match kind.to_lowercase().as_str() {
        "tnsnames" | "tnsnames.ora" => "tnsnames.ora",
        "sqlnet" | "sqlnet.ora" => "sqlnet.ora",
        "ldap" | "ldap.ora" => "ldap.ora",
        _ => anyhow::bail!("Unknown network file kind: {}", kind),
    };
    let path = dir.join(fname);
    std::fs::write(&path, content)?;
    Ok(path.to_string_lossy().to_string())
}

/// Parses `tnsnames.ora` entries with balanced parenthesis matching.
pub fn parse_tnsnames(content: &str) -> Vec<TnsEntry> {
    // Strip comment lines
    let cleaned: String = content
        .lines()
        .map(|l| {
            if l.trim_start().starts_with('#') {
                ""
            } else {
                l
            }
        })
        .collect::<Vec<_>>()
        .join("\n");

    let bytes = cleaned.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut entries = Vec::new();

    let re_host = Regex::new(r"(?i)HOST\s*=\s*([^\)\s]+)").unwrap();
    let re_port = Regex::new(r"(?i)PORT\s*=\s*(\d+)").unwrap();
    let re_proto = Regex::new(r"(?i)PROTOCOL\s*=\s*([^\)\s]+)").unwrap();
    let re_svc = Regex::new(r"(?i)SERVICE_NAME\s*=\s*([^\)\s]+)").unwrap();
    let re_sid = Regex::new(r"(?i)\bSID\s*=\s*([^\)\s]+)").unwrap();
    let re_inst = Regex::new(r"(?i)INSTANCE_NAME\s*=\s*([^\)\s]+)").unwrap();

    while i < len {
        // Skip whitespace
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= len {
            break;
        }
        // Read alias up to '='
        let start_alias = i;
        while i < len && bytes[i] != b'=' && bytes[i] != b'(' {
            i += 1;
        }
        if i >= len || bytes[i] != b'=' {
            break;
        }
        let alias = cleaned[start_alias..i].trim().to_string();
        i += 1; // skip '='
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= len || bytes[i] != b'(' {
            continue;
        }
        let start_block = i;
        let mut depth = 0i32;
        while i < len {
            if bytes[i] == b'(' {
                depth += 1;
            } else if bytes[i] == b')' {
                depth -= 1;
                if depth == 0 {
                    i += 1;
                    break;
                }
            }
            i += 1;
        }
        let raw_block = cleaned[start_block..i].trim().to_string();
        if alias.is_empty() {
            continue;
        }
        let host = re_host
            .captures(&raw_block)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().to_string())
            .unwrap_or_default();
        let port = re_port
            .captures(&raw_block)
            .and_then(|c| c.get(1))
            .and_then(|m| m.as_str().parse::<u16>().ok())
            .unwrap_or(1521);
        let protocol = re_proto
            .captures(&raw_block)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().to_uppercase())
            .unwrap_or_else(|| "TCP".into());
        let service_name = re_svc
            .captures(&raw_block)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().to_string())
            .unwrap_or_default();
        let sid = re_sid
            .captures(&raw_block)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().to_string())
            .unwrap_or_default();
        let instance_name = re_inst
            .captures(&raw_block)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().to_string())
            .unwrap_or_default();

        // Handle comma-separated aliases in tnsnames.ora (e.g. ALIAS1, ALIAS2 = (...))
        for single_alias in alias.split(',') {
            let a = single_alias.trim();
            if !a.is_empty() {
                entries.push(TnsEntry {
                    alias: a.to_string(),
                    protocol: protocol.clone(),
                    host: host.clone(),
                    port,
                    service_name: service_name.clone(),
                    sid: sid.clone(),
                    instance_name: instance_name.clone(),
                    raw_block: raw_block.clone(),
                });
            }
        }
    }
    entries
}

pub fn load_tns_entries() -> Vec<TnsEntry> {
    match read_network_file("tnsnames") {
        Ok((_, content)) => parse_tnsnames(&content),
        Err(_) => Vec::new(),
    }
}

fn ldap_directory(contents: &str) -> Result<(String, String)> {
    let lines: String = contents.lines().map(|line| line.split('#').next().unwrap_or_default()).collect::<Vec<_>>().join("\n");
    let property = |name: &str| {
        Regex::new(&format!(r#"(?im)^\s*{name}\s*=\s*(?:"([^"]+)"|([^\r\n]+))"#)).ok()
            .and_then(|re| re.captures(&lines))
            .and_then(|groups| groups.get(1).or_else(|| groups.get(2)))
            .map(|m| m.as_str().trim().to_owned())
    };
    let context = property("DEFAULT_ADMIN_CONTEXT").filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow::anyhow!("Set DEFAULT_ADMIN_CONTEXT in ldap.ora"))?;
    if let Some(url) = property("DIRECTORY_SERVER_URL") {
        anyhow::ensure!(url.starts_with("ldap://") || url.starts_with("ldaps://"), "Use an ldap:// or ldaps:// directory URL");
        return Ok((url, context));
    }
    let server = property("DIRECTORY_SERVERS").ok_or_else(|| anyhow::anyhow!("Set DIRECTORY_SERVERS in ldap.ora"))?;
    let server = server.trim_matches(['(', ')']).split(',').next().unwrap_or_default().trim();
    let mut parts = server.split(':');
    let host = parts.next().filter(|s| !s.is_empty()).ok_or_else(|| anyhow::anyhow!("LDAP server is missing"))?;
    let port = parts.next().unwrap_or("389").parse::<u16>()?;
    Ok((format!("ldap://{host}:{port}"), context))
}

pub async fn resolve_ldap_alias(alias: &str) -> Result<TnsEntry> {
    let (_, contents) = read_network_file("ldap")?;
    let (url, context) = ldap_directory(&contents)?;
    let (conn, mut ldap) = ldap3::LdapConnAsync::with_settings(
        ldap3::LdapConnSettings::new().set_conn_timeout(Duration::from_secs(5)), &url,
    ).await?;
    ldap3::drive!(conn);
    let filter = format!("(cn={})", ldap3::ldap_escape(alias.trim()));
    let (rows, _) = ldap.with_timeout(Duration::from_secs(5))
        .search(&context, ldap3::Scope::Subtree, &filter, vec!["orclNetDescString"])
        .await?.success()?;
    let _ = ldap.unbind().await;
    let descriptor = rows.into_iter().map(ldap3::SearchEntry::construct).find_map(|entry| {
        entry.attrs.into_iter().find(|(name, _)| name.eq_ignore_ascii_case("orclNetDescString"))
            .and_then(|(_, values)| values.into_iter().next())
    }).ok_or_else(|| anyhow::anyhow!("LDAP alias '{}' has no Oracle connect descriptor", alias))?;
    parse_tnsnames(&format!("LDAP_ALIAS = {descriptor}")).into_iter().next()
        .ok_or_else(|| anyhow::anyhow!("LDAP returned an invalid Oracle connect descriptor"))
}

/// Real Oracle TNS Ping over TCP (sends an actual TNS CONNECT packet `(CONNECT_DATA=(COMMAND=ping))`).
pub async fn tnsping(target: &str, host_opt: Option<&str>, port_opt: Option<u16>) -> TnsPingResult {
    let entries = load_tns_entries();
    let matched = entries
        .iter()
        .find(|e| e.alias.eq_ignore_ascii_case(target));

    let (host, port, protocol, raw_descriptor) = if let Some(h) = host_opt.filter(|s| !s.is_empty()) {
        let p = port_opt.unwrap_or(1521);
        (
            h.to_string(),
            p,
            "TCP".to_string(),
            format!("(DESCRIPTION=(ADDRESS=(PROTOCOL=TCP)(HOST={h})(PORT={p}))(CONNECT_DATA=(COMMAND=ping)))"),
        )
    } else if let Some(entry) = matched {
        (
            entry.host.clone(),
            entry.port,
            entry.protocol.clone(),
            entry.raw_block.clone(),
        )
    } else {
        return TnsPingResult {
            target: target.into(),
            host: String::new(),
            port: 1521,
            protocol: "TCP".into(),
            ok: false,
            latency_ms: 0,
            message: format!("TNS-03505: Failed to resolve name '{}'", target),
            raw_descriptor: String::new(),
        };
    };

    if host.eq_ignore_ascii_case("sandbox.local") || target.eq_ignore_ascii_case("ORCL_SANDBOX") {
        return TnsPingResult {
            target: target.into(),
            host,
            port,
            protocol,
            ok: true,
            latency_ms: 1,
            message: "OK (1 msec) — Voad Built-in Oracle Sandbox Listener ready".into(),
            raw_descriptor,
        };
    }

    let start = Instant::now();
    let addr = format!("{}:{}", host, port);
    match tokio::time::timeout(Duration::from_secs(4), TcpStream::connect(&addr)).await {
        Ok(Ok(mut stream)) => {
            // Send an authentic Oracle TNS v315 Connect packet with (CONNECT_DATA=(COMMAND=ping))
            let connect_data = b"(DESCRIPTION=(CONNECT_DATA=(COMMAND=ping)))";
            let data_len = connect_data.len() as u16;
            let pkt_len = 58u16 + data_len;
            let mut pkt = Vec::with_capacity(pkt_len as usize);
            pkt.extend_from_slice(&pkt_len.to_be_bytes()); // packet length
            pkt.extend_from_slice(&0u16.to_be_bytes()); // packet checksum
            pkt.push(1); // type = CONNECT (1)
            pkt.push(0); // reserved
            pkt.extend_from_slice(&0u16.to_be_bytes()); // header checksum
            pkt.extend_from_slice(&315u16.to_be_bytes()); // version 315
            pkt.extend_from_slice(&300u16.to_be_bytes()); // compatible 300
            pkt.extend_from_slice(&0u16.to_be_bytes()); // service options
            pkt.extend_from_slice(&8192u16.to_be_bytes()); // SDU
            pkt.extend_from_slice(&32767u16.to_be_bytes()); // TDU
            pkt.extend_from_slice(&0x4f98u16.to_be_bytes()); // NT protocol characteristics
            pkt.extend_from_slice(&0u16.to_be_bytes()); // line turnaround
            pkt.extend_from_slice(&1u16.to_be_bytes()); // value of 1 in hardware
            pkt.extend_from_slice(&data_len.to_be_bytes()); // length of connect data
            pkt.extend_from_slice(&58u16.to_be_bytes()); // offset to connect data
            pkt.extend_from_slice(&0u32.to_be_bytes()); // max receivable connect data
            pkt.push(0x41); // connect flags 0
            pkt.push(0x41); // connect flags 1
            pkt.extend_from_slice(&[0u8; 24]); // cross-facility & trace bytes (pad to 58)
            pkt.extend_from_slice(connect_data);

            let _ = stream.write_all(&pkt).await;
            let mut resp = [0u8; 256];
            let read_res =
                tokio::time::timeout(Duration::from_secs(2), stream.read(&mut resp)).await;
            let elapsed = start.elapsed().as_millis() as u64;
            let msg = match read_res {
                Ok(Ok(n)) if n >= 8 => {
                    let ptype = resp[4];
                    match ptype {
                        2 => format!("OK ({} msec) — TNS ACCEPT received from {}", elapsed, addr),
                        4 => format!(
                            "OK ({} msec) — Oracle Listener responded (TNS REFUSE/PING ACK) at {}",
                            elapsed, addr
                        ),
                        _ => format!(
                            "OK ({} msec) — TNS packet type {} received from {}",
                            elapsed, ptype, addr
                        ),
                    }
                }
                _ => format!(
                    "OK ({} msec) — TCP port {} reachable on {} (no TNS response banner)",
                    elapsed, port, host
                ),
            };
            TnsPingResult {
                target: target.into(),
                host,
                port,
                protocol,
                ok: true,
                latency_ms: elapsed,
                message: msg,
                raw_descriptor,
            }
        }
        Ok(Err(e)) => TnsPingResult {
            target: target.into(),
            host,
            port,
            protocol,
            ok: false,
            latency_ms: start.elapsed().as_millis() as u64,
            message: format!("TNS-12541: TNS:no listener ({})", e),
            raw_descriptor,
        },
        Err(_) => {
            let msg = format!("TNS-12170: TNS:Connect timeout occurred ({}:{})", host, port);
            TnsPingResult {
                target: target.into(),
                host,
                port,
                protocol,
                ok: false,
                latency_ms: start.elapsed().as_millis() as u64,
                message: msg,
                raw_descriptor,
            }
        }
    }
}
