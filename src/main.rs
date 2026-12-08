mod api;
mod crypto;
mod db;
mod enterprise;
mod models;
mod paths;
mod sql_engine;
mod store;
mod tns;

use anyhow::Result;
use clap::{Parser, Subcommand};
use std::net::SocketAddr;
use std::sync::Arc;
use tower_http::cors::CorsLayer;

#[derive(Parser, Debug)]
#[command(
    name = "voad",
    version,
    about = "Voad — Complete Rust Oracle Database IDE & Administration Client (Toad for Oracle 14.0 clean-room Rust implementation)"
)]
struct Cli {
    /// Host address to bind the Voad IDE server
    #[arg(long, default_value = "127.0.0.1")]
    host: String,

    /// Port to bind the Voad IDE server
    #[arg(short, long, default_value_t = 7878)]
    port: u16,

    /// Run in Portable Mode (stores all data & network/admin files in ./voad-data next to executable)
    #[arg(long, global = true)]
    portable: bool,

    /// Do not auto-open the desktop UI window on startup
    #[arg(long, global = true)]
    no_open: bool,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Run the Voad Desktop IDE web server (headless/server mode by default)
    Serve {
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        #[arg(short, long, default_value_t = 7878)]
        port: u16,
    },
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

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "voad=info".into()),
        )
        .init();

    let cli = Cli::parse();
    paths::init_portable_mode(cli.portable);
    tns::ensure_default_network_files();

    match cli.command {
        Some(Commands::Tnsping { target, port }) => {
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
        }
        Some(Commands::Exec { sql, connect }) => {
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
        }
        Some(Commands::Doctor) => {
            let status = tns::get_network_files_status();
            let store = store::UserStore::open()?;
            let conns = store.list_connections()?;
            println!("Voad Doctor v{} — Rust Oracle IDE Diagnostics", env!("CARGO_PKG_VERSION"));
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
        Some(Commands::Serve { host, port }) => run_server(&host, port, false).await,
        None => run_server(&cli.host, cli.port, cfg!(target_os = "windows") && !cli.no_open).await,
    }
}

fn try_open_desktop_window(url: &str) {
    #[cfg(target_os = "windows")]
    {
        let app_arg = format!("--app={}", url);
        if std::process::Command::new("msedge").arg(&app_arg).spawn().is_err() {
            let _ = std::process::Command::new("cmd")
                .args(["/C", "start", "", url])
                .spawn();
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = url;
    }
}

async fn run_server(host: &str, port: u16, auto_open: bool) -> Result<()> {
    let store = Arc::new(store::UserStore::open()?);
    let sessions = Arc::new(db::SessionManager::new(store.clone()));
    let state = api::AppState { store, sessions };

    let app = api::router(state).layer(CorsLayer::permissive());
    let addr: SocketAddr = format!("{}:{}", host, port).parse()?;
    let listener = tokio::net::TcpListener::bind(addr).await?;
    let url = format!("http://{}", addr);
    println!("============================================================");
    println!("  Voad v{} — Rust Oracle Database IDE ({})", env!("CARGO_PKG_VERSION"), paths::runtime_mode_label());
    println!("  Listening on {}", url);
    println!("  Data Dir: {}", paths::voad_data_dir().display());
    println!("  Pure-Rust Oracle Thin Driver (oracle-rs) + Local Sandbox");
    println!("============================================================");
    if auto_open {
        try_open_desktop_window(&url);
    }
    axum::serve(listener, app).await?;
    Ok(())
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
}


#[cfg(test)]
mod release_tests {
    #[test]
    fn runtime_mode_label_is_known() {
        let l = crate::paths::runtime_mode_label();
        assert!(l.contains("Portable") || l.contains("Installed"));
    }
}
