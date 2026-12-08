#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod api;
mod crypto;
mod db;
mod desktop;
mod enterprise;
mod models;
mod paths;
mod sql_engine;
mod store;
mod tns;

use anyhow::Result;
use clap::{Parser, Subcommand};
use std::sync::Arc;

#[derive(Parser, Debug)]
#[command(
    name = "voad",
    version,
    about = "Voad — Complete Rust Native Oracle Database IDE & Administration Client (Zero-Port Desktop App)"
)]
struct Cli {
    /// Run in Portable Mode (stores all data & network/admin files in ./voad-data next to executable)
    #[arg(long, global = true)]
    portable: bool,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Execute a real Oracle TNS Ping against a TNS alias or host:port
    Tnsping {
        /// TNS alias (from tnsnames.ora) or hostname
        target: String,
        /// Optional explicit port (default 1521)
        #[arg(short, long)]
        port: Option<u16>,
    },
    /// Execute a SQL query directly from the CLI against ORCL_SANDBOX or a live Direct Oracle database
    Exec {
        /// SQL statement to execute
        sql: String,
        /// Direct connect string: user/pass@host:port/service (omit to use built-in ORCL_SANDBOX)
        #[arg(short, long)]
        connect: Option<String>,
    },
    /// Show runtime mode (Portable/Installed), Oracle network files, and saved connections
    Doctor,
}

#[cfg(target_os = "windows")]
fn attach_parent_console_if_cli() {
    if std::env::args_os().len() > 1 {
        const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
        unsafe extern "system" {
            fn AttachConsole(dw_process_id: u32) -> i32;
        }
        unsafe {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

fn main() -> Result<()> {
    #[cfg(target_os = "windows")]
    attach_parent_console_if_cli();

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "voad=info".into()),
        )
        .init();

    let cli = Cli::parse();
    paths::init_portable_mode(cli.portable);
    tns::ensure_default_network_files();

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;

    match cli.command {
        Some(Commands::Tnsping { target, port }) => rt.block_on(async move {
            let (host_opt, port_opt) = if target.contains(':') {
                let mut parts = target.splitn(2, ':');
                let h = parts.next().map(|s| s.to_string());
                let p = parts.next().and_then(|s| s.parse::<u16>().ok()).or(port);
                (h, p)
            } else {
                (None, port)
            };
            let res = tns::tnsping(&target, host_opt.as_deref(), port_opt).await;
            println!("Voad TNS Ping Utility v{} (Pure Rust)", env!("CARGO_PKG_VERSION"));
            println!("Target     : {}", res.target);
            if !res.raw_descriptor.is_empty() {
                println!("Descriptor : {}", res.raw_descriptor);
            }
            println!("Result     : {}", res.message);
            if !res.ok {
                std::process::exit(1);
            }
            Ok(())
        }),
        Some(Commands::Exec { sql, connect }) => rt.block_on(async move {
            let store = Arc::new(store::UserStore::open()?);
            let mgr = db::SessionManager::new(store);
            let req = if let Some(cs) = connect {
                let (creds, dest) = cs
                    .split_once('@')
                    .ok_or_else(|| anyhow::anyhow!("Expected user/pass@host:port/service"))?;
                let (user, pass) = creds.split_once('/').unwrap_or((creds, ""));
                let (hp, svc) = dest.split_once('/').unwrap_or((dest, "FREEPDB1"));
                let (host, port) = hp
                    .split_once(':')
                    .map(|(h, p)| (h.to_string(), p.parse().unwrap_or(1521)))
                    .unwrap_or((hp.to_string(), 1521));
                models::ConnectRequest {
                    connection_id: None,
                    user: user.into(),
                    password: pass.into(),
                    database: dest.into(),
                    method: models::ConnectMethod::Direct,
                    connect_as: models::ConnectAs::Normal,
                    host,
                    port,
                    target_type: models::DirectTargetType::ServiceName,
                    service_name: svc.into(),
                    sid: String::new(),
                    instance_name: String::new(),
                    protocol: models::DirectProtocol::TCP,
                    ldap_descriptor: String::new(),
                    oracle_home: String::new(),
                    wallet_path: String::new(),
                    save_password: false,
                    read_only: false,
                    favorite: false,
                    auto_connect: false,
                    color: "#2b6cb0".into(),
                    alias: String::new(),
                }
            } else {
                models::ConnectRequest {
                    connection_id: None,
                    user: "HR".into(),
                    password: "hr".into(),
                    database: "ORCL_SANDBOX".into(),
                    method: models::ConnectMethod::Sandbox,
                    connect_as: models::ConnectAs::Normal,
                    host: "sandbox.local".into(),
                    port: 1521,
                    target_type: models::DirectTargetType::ServiceName,
                    service_name: "ORCL_SANDBOX".into(),
                    sid: "ORCL".into(),
                    instance_name: String::new(),
                    protocol: models::DirectProtocol::TCP,
                    ldap_descriptor: String::new(),
                    oracle_home: String::new(),
                    wallet_path: String::new(),
                    save_password: false,
                    read_only: false,
                    favorite: false,
                    auto_connect: false,
                    color: "#2b6cb0".into(),
                    alias: String::new(),
                }
            };
            let sess = mgr.connect(req).await?;
            let live = mgr.get(&sess.session_id).await?;
            let qr = live.backend.execute_statement(&sql, 500).await?;
            println!("{}", serde_json::to_string_pretty(&qr)?);
            Ok(())
        }),
        Some(Commands::Doctor) => {
            let status = tns::get_network_files_status();
            let store = store::UserStore::open()?;
            let conns = store.list_connections()?;
            println!("Voad Doctor v{} — Rust Native Oracle IDE Diagnostics", env!("CARGO_PKG_VERSION"));
            println!("Architecture   : Rust Native Desktop (Zero-Port In-Process IPC)");
            println!("Runtime Mode   : {}", paths::runtime_mode_label());
            println!("Data Directory : {}", paths::voad_data_dir().display());
            println!("TNS_ADMIN      : {}", status.tns_admin_dir);
            println!("tnsnames.ora   : {} (exists={})", status.tnsnames_path, status.tnsnames_exists);
            println!("sqlnet.ora     : {} (exists={})", status.sqlnet_path, status.sqlnet_exists);
            println!("ldap.ora       : {} (exists={})", status.ldap_path, status.ldap_exists);
            println!("TNS Entries    : {}", tns::load_tns_entries().len());
            println!("Saved Logins   : {}", conns.len());
            Ok(())
        }
        None => {
            let store = Arc::new(store::UserStore::open()?);
            let sessions = Arc::new(db::SessionManager::new(store.clone()));
            let state = api::AppState { store, sessions };
            let router = api::router(state);
            desktop::run_native_window(rt, router)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::OracleBackend;

    #[test]
    fn test_aes_gcm_password_roundtrip() {
        let enc = crypto::encrypt_password("Oracle$ecret123", Some("passphrase")).unwrap();
        assert!(enc.starts_with("enc:v1:"));
        let dec = crypto::decrypt_password(&enc, Some("passphrase")).unwrap();
        assert_eq!(dec, "Oracle$ecret123");
        assert!(crypto::decrypt_password(&enc, Some("wrong")).is_err());
    }

    #[test]
    fn test_tnsnames_parser() {
        let sample = r#"
# Comment
FINPROD =
  (DESCRIPTION =
    (ADDRESS = (PROTOCOL = TCPS)(HOST = db.corp.local)(PORT = 2484))
    (CONNECT_DATA = (SERVICE_NAME = FINPROD_SVC))
  )
"#;
        let entries = tns::parse_tnsnames(sample);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].alias, "FINPROD");
        assert_eq!(entries[0].protocol, "TCPS");
        assert_eq!(entries[0].host, "db.corp.local");
        assert_eq!(entries[0].port, 2484);
        assert_eq!(entries[0].service_name, "FINPROD_SVC");
    }

    #[test]
    fn test_strip_leading_comments_and_code_analysis() {
        let sql = "-- Header comment\n/* block comment */\nSELECT * FROM hr.employees;";
        let eff = sql_engine::strip_leading_comments(sql);
        assert!(eff.starts_with("SELECT"));
        let rep = sql_engine::analyze_code(sql);
        assert!(rep.violations.iter().any(|v| v.rule_id == 2104));
    }

    #[tokio::test]
    async fn test_sandbox_query_with_leading_comments_and_schema_tabs() {
        let sb = db::sandbox::OracleSandbox::open("HR", false).unwrap();
        let sql = "-- Leading comment line 1\n-- Leading comment line 2\nSELECT employee_id, first_name FROM hr.employees FETCH FIRST 5 ROWS ONLY;";
        let res = sb.execute_statement(sql, 100).await.unwrap();
        assert_eq!(res.statement_type, "SELECT");
        assert_eq!(res.rows.len(), 5);

        let det = sb.get_object_detail("HR", "TABLE", "EMPLOYEES").await.unwrap();
        assert_eq!(det.active_tab, "columns");
        assert_eq!(det.tabs.len(), 14);

        let ep = sb.explain_plan(sql).await.unwrap();
        assert!(!ep.nodes.is_empty());
    }

    #[tokio::test]
    async fn test_in_process_zero_port_dispatch() {
        let store = Arc::new(store::UserStore::open().unwrap());
        let sessions = Arc::new(db::SessionManager::new(store.clone()));
        let router = api::router(api::AppState { store, sessions });

        let req_root = wry::http::Request::builder()
            .method("GET")
            .uri("voad://localhost/")
            .body(Vec::new())
            .unwrap();
        let resp_root = desktop::dispatch_in_process(router.clone(), req_root).await;
        assert_eq!(resp_root.status().as_u16(), 200);
        let html = String::from_utf8_lossy(resp_root.body());
        assert!(html.contains("Voad"));

        let req_info = wry::http::Request::builder()
            .method("GET")
            .uri("voad://localhost/api/enterprise/runtime-info")
            .body(Vec::new())
            .unwrap();
        let resp_info = desktop::dispatch_in_process(router, req_info).await;
        assert_eq!(resp_info.status().as_u16(), 200);
        let json_val: serde_json::Value = serde_json::from_slice(resp_info.body()).unwrap();
        assert_eq!(
            json_val["architecture"],
            "Rust Native Desktop (Zero-Port IPC)"
        );
    }

    #[test]
    fn runtime_mode_label_is_known() {
        let l = crate::paths::runtime_mode_label();
        assert!(l.contains("Portable") || l.contains("Installed"));
    }
}
