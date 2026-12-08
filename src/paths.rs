use std::path::PathBuf;
use std::sync::OnceLock;

static PORTABLE_OVERRIDE: OnceLock<bool> = OnceLock::new();

/// Initializes portable mode explicitly from CLI `--portable` flag, environment variable,
/// sibling `voad.portable` marker file, or `-portable` executable filename convention.
pub fn init_portable_mode(cli_portable_flag: bool) {
    let detected = cli_portable_flag || detect_portable_from_env_or_fs();
    let _ = PORTABLE_OVERRIDE.set(detected);
}

fn detect_portable_from_env_or_fs() -> bool {
    if let Ok(v) = std::env::var("VOAD_PORTABLE") {
        let v = v.trim().to_ascii_lowercase();
        if v == "1" || v == "true" || v == "yes" {
            return true;
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(stem) = exe.file_stem().and_then(|s| s.to_str()) {
            if stem.to_ascii_lowercase().contains("portable") {
                return true;
            }
        }
        if let Some(dir) = exe.parent() {
            if dir.join("voad.portable").exists() {
                return true;
            }
        }
    }
    false
}

/// Returns true if Voad is running in Portable Mode (zero registry/AppData footprint).
pub fn is_portable() -> bool {
    *PORTABLE_OVERRIDE.get_or_init(detect_portable_from_env_or_fs)
}

pub fn runtime_mode_label() -> &'static str {
    if is_portable() {
        "Portable"
    } else {
        "Installed"
    }
}

/// Returns the root data directory for Voad databases, settings, and network configs.
/// - Portable Mode: `<exe_dir>/voad-data`
/// - Installed (Non-Portable) Mode: `%APPDATA%\Voad` on Windows, `~/.voad` on Linux/macOS.
pub fn voad_data_dir() -> PathBuf {
    let base = if is_portable() {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("voad-data")))
            .unwrap_or_else(|| PathBuf::from("./voad-data"))
    } else if cfg!(target_os = "windows") {
        dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Voad")
    } else {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(".voad")
    };
    let _ = std::fs::create_dir_all(&base);
    base
}

pub fn voad_network_admin_dir() -> PathBuf {
    let dir = voad_data_dir().join("network").join("admin");
    let _ = std::fs::create_dir_all(&dir);
    dir
}
