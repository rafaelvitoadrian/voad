//! SQLite holds only an opaque reference. Never pass a password in argv or stderr.
use anyhow::{Result, ensure};

pub(super) trait Vault: Send + Sync {
    fn read(&self, key: &str) -> Result<String>;
    fn put(&self, key: &str, value: &str) -> Result<()>;
    fn remove(&self, key: &str) -> Result<()>;
}

pub(super) struct System;
pub(super) const UNAVAILABLE: &str = "Cannot access the OS password store. Unlock Windows Credential Manager or Linux Secret Service (secret-tool), or turn off Save Pwd and re-enter your password.";

#[cfg(target_os = "linux")]
impl System {
    fn run(&self, key: &str, args: &[&str], input: &[u8]) -> Result<Vec<u8>> {
        use std::{
            io::Write,
            process::{Command, Stdio},
        };
        // Bound a cancelled or unattended keyring prompt. Use trusted system paths.
        let tool = "/usr/bin/secret-tool";
        #[cfg(test)]
        let tool = &std::env::var("VOAD_TEST_SECRET_TOOL").unwrap_or_else(|_| tool.to_owned());
        let mut child = Command::new("/usr/bin/timeout")
            .args(["-k", "1", "10", tool])
            .args(args)
            .args(["application", "voad", "profile", key])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let written = child.stdin.take().unwrap().write_all(input);
        let result = child.wait_with_output()?;
        written?;
        // libsecret-tools exits 1 without a diagnostic when clear finds no
        // match (for example a portable profile on a second machine).
        let missing =
            args == ["clear"] && result.status.code() == Some(1) && result.stderr.is_empty();
        ensure!(result.status.success() || missing, UNAVAILABLE);
        Ok(result.stdout)
    }
}

#[cfg(target_os = "linux")]
impl Vault for System {
    fn read(&self, key: &str) -> Result<String> {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let bytes = self.run(key, &["lookup"], &[])?;
        let value = STANDARD.decode(bytes.strip_suffix(b"\n").unwrap_or(&bytes))?;
        ensure!(!value.is_empty(), UNAVAILABLE);
        Ok(String::from_utf8(value)?)
    }
    fn put(&self, key: &str, value: &str) -> Result<()> {
        use base64::{Engine, engine::general_purpose::STANDARD};
        ensure!(value.len() <= 2560, "Password exceeds OS store limit");
        self.run(
            key,
            &["store", "--label=VOAD database login"],
            STANDARD.encode(value).as_bytes(),
        )?;
        Ok(())
    }
    fn remove(&self, key: &str) -> Result<()> {
        self.run(key, &["clear"], &[])?;
        Ok(())
    }
}

#[cfg(windows)]
mod windows {
    use super::*;
    use windows_sys::Win32::Security::Credentials::*;
    fn target(key: &str) -> Vec<u16> {
        format!("VOAD/{key}\0").encode_utf16().collect()
    }
    impl Vault for System {
        fn read(&self, key: &str) -> Result<String> {
            let mut ptr = std::ptr::null_mut();
            // CredRead owns the returned allocation until CredFree. Copy before freeing.
            unsafe {
                ensure!(
                    CredReadW(target(key).as_ptr(), CRED_TYPE_GENERIC, 0, &mut ptr) != 0,
                    UNAVAILABLE
                );
                let c = &*ptr;
                let bytes = if c.CredentialBlob.is_null() || c.CredentialBlobSize == 0 {
                    Vec::new()
                } else {
                    std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize)
                        .to_vec()
                };
                CredFree(ptr.cast());
                ensure!(!bytes.is_empty(), UNAVAILABLE);
                Ok(String::from_utf8(bytes)?)
            }
        }
        fn put(&self, key: &str, value: &str) -> Result<()> {
            ensure!(value.len() <= 2560, "Password exceeds OS store limit");
            let mut name = target(key);
            let mut blob = value.as_bytes().to_vec();
            let cred = CREDENTIALW {
                Type: CRED_TYPE_GENERIC,
                TargetName: name.as_mut_ptr(),
                Persist: CRED_PERSIST_LOCAL_MACHINE,
                CredentialBlobSize: blob.len() as u32,
                CredentialBlob: blob.as_mut_ptr(),
                ..Default::default()
            };
            // Both buffers remain live for the duration of the synchronous call.
            ensure!(unsafe { CredWriteW(&cred, 0) } != 0, UNAVAILABLE);
            Ok(())
        }
        fn remove(&self, key: &str) -> Result<()> {
            if unsafe { CredDeleteW(target(key).as_ptr(), CRED_TYPE_GENERIC, 0) } == 0 {
                ensure!(
                    std::io::Error::last_os_error().raw_os_error() == Some(1168),
                    UNAVAILABLE
                );
            }
            Ok(())
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
impl Vault for System {
    fn read(&self, _: &str) -> Result<String> {
        anyhow::bail!(UNAVAILABLE)
    }
    fn put(&self, _: &str, _: &str) -> Result<()> {
        anyhow::bail!(UNAVAILABLE)
    }
    fn remove(&self, _: &str) -> Result<()> {
        anyhow::bail!(UNAVAILABLE)
    }
}
