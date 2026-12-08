use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use anyhow::{anyhow, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use rand::RngCore;
use sha2::{Digest, Sha256};

fn derive_key(secret: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"voad-oracle-ide-v1::");
    hasher.update(secret.as_bytes());
    let out = hasher.finalize();
    let mut key = [0u8; 32];
    key.copy_from_slice(&out);
    key
}

fn default_machine_secret() -> String {
    let user = std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_else(|_| "voad-user".into());
    let home = dirs::home_dir()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| "/home/voad".into());
    format!("{}@{}", user, home)
}

/// Encrypts a connection password using AES-256-GCM (matching Toad's encrypted password persistence).
pub fn encrypt_password(plain: &str, custom_passphrase: Option<&str>) -> Result<String> {
    if plain.is_empty() {
        return Ok(String::new());
    }
    let secret = custom_passphrase
        .map(|s| s.to_string())
        .unwrap_or_else(default_machine_secret);
    let key = derive_key(&secret);
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| anyhow!("cipher init: {e}"))?;

    let mut nonce_bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);

    let ciphertext = cipher
        .encrypt(nonce, plain.as_bytes())
        .map_err(|e| anyhow!("encrypt error: {e}"))?;

    let mut combined = Vec::with_capacity(12 + ciphertext.len());
    combined.extend_from_slice(&nonce_bytes);
    combined.extend_from_slice(&ciphertext);
    Ok(format!("enc:v1:{}", B64.encode(combined)))
}

/// Decrypts an AES-256-GCM encrypted connection password.
pub fn decrypt_password(stored: &str, custom_passphrase: Option<&str>) -> Result<String> {
    if stored.is_empty() {
        return Ok(String::new());
    }
    let Some(b64) = stored.strip_prefix("enc:v1:") else {
        return Ok(stored.to_string());
    };
    let combined = B64.decode(b64)?;
    if combined.len() < 13 {
        return Err(anyhow!("invalid encrypted payload"));
    }
    let secret = custom_passphrase
        .map(|s| s.to_string())
        .unwrap_or_else(default_machine_secret);
    let key = derive_key(&secret);
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| anyhow!("cipher init: {e}"))?;
    let nonce = Nonce::from_slice(&combined[..12]);
    let plain = cipher
        .decrypt(nonce, &combined[12..])
        .map_err(|_| anyhow!("unable to decrypt password (wrong key or corrupted record)"))?;
    Ok(String::from_utf8(plain)?)
}
