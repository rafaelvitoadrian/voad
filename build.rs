use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/windows/voad.rc");
    println!("cargo:rerun-if-changed=assets/windows/voad.manifest");
    println!("cargo:rerun-if-changed=assets/windows/voad.ico");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let win_assets_dir = manifest_dir.join("assets").join("windows");
    let rc_file = win_assets_dir.join("voad.rc");
    if !rc_file.exists() {
        println!("cargo:warning=Windows resource file not found at {}", rc_file.display());
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    if target_env == "gnu" {
        let res_obj = out_dir.join("voad_res.o");
        let windres = env::var("WINDRES").unwrap_or_else(|_| "x86_64-w64-mingw32-windres".to_string());
        let status = Command::new(&windres)
            .current_dir(&win_assets_dir)
            .arg("voad.rc")
            .arg("-O")
            .arg("coff")
            .arg("-o")
            .arg(&res_obj)
            .status();

        match status {
            Ok(s) if s.success() => {
                println!("cargo:rustc-link-arg-bins={}", res_obj.display());
            }
            Ok(s) => {
                panic!("{} failed with exit status {}", windres, s);
            }
            Err(e) => {
                panic!("Failed to execute {}: {}", windres, e);
            }
        }
    } else if target_env == "msvc" {
        let res_file = out_dir.join("voad.res");
        let status = Command::new("rc.exe")
            .current_dir(&win_assets_dir)
            .arg("/nologo")
            .arg("/fo")
            .arg(&res_file)
            .arg("voad.rc")
            .status();

        if let Ok(s) = status {
            if s.success() {
                println!("cargo:rustc-link-arg-bins={}", res_file.display());
            } else {
                println!("cargo:warning=rc.exe exited with {}", s);
            }
        } else {
            println!("cargo:warning=rc.exe not found in PATH; skipping MSVC resource embedding");
        }
    }
}
