use aes_gcm::{
    Aes256Gcm, KeyInit, Nonce,
    aead::{Aead, OsRng, rand_core::RngCore},
};
use base64::{
    Engine as _,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

const ENC_PREFIX: &str = "enc:v1:";

#[derive(Debug, thiserror::Error)]
pub enum CryptoError {
    #[error("Master encryption secret must be at least 16 characters")]
    WeakMasterSecret,
    #[error("Unsupported encrypted secret format")]
    UnsupportedFormat,
    #[error("Malformed encrypted secret payload")]
    MalformedPayload,
    #[error("Invalid hex encoding")]
    InvalidHex,
    #[error("AES-GCM encryption failed")]
    EncryptionFailed,
    #[error("AES-GCM decryption failed")]
    DecryptionFailed,
    #[error("Invalid UTF-8 plaintext")]
    InvalidUtf8,
}

type HmacSha256 = Hmac<Sha256>;

pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finalize().into()
}

pub fn sha256_hex(data: &[u8]) -> String {
    hex::encode(sha256_bytes(data))
}

pub fn sha256_base64url(data: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(sha256_bytes(data))
}

pub fn hmac_sha256_base64(secret: &str, message: &str) -> String {
    let Ok(mut mac) = <HmacSha256 as Mac>::new_from_slice(secret.as_bytes()) else {
        return String::new();
    };
    mac.update(message.as_bytes());
    STANDARD.encode(mac.finalize().into_bytes())
}

/// Constant-time string comparison over SHA-256 digests so lengths never leak.
pub fn timing_safe_compare(provided: &str, expected: &str) -> bool {
    if provided.is_empty() || expected.is_empty() {
        return false;
    }
    let a = sha256_bytes(provided.as_bytes());
    let b = sha256_bytes(expected.as_bytes());
    bool::from(a.ct_eq(&b))
}

pub fn generate_secure_token_hex(byte_len: usize) -> String {
    let mut buf = vec![0u8; byte_len];
    OsRng.fill_bytes(&mut buf);
    hex::encode(buf)
}

pub fn generate_uuid_v4() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn derive_aes_key(master_secret: &str) -> Result<Aes256Gcm, CryptoError> {
    if master_secret.is_empty() || master_secret.chars().count() < 16 {
        return Err(CryptoError::WeakMasterSecret);
    }
    let material = sha256_bytes(format!("paincave-aes-gcm-v1:{master_secret}").as_bytes());
    Aes256Gcm::new_from_slice(&material).map_err(|_| CryptoError::EncryptionFailed)
}

pub fn encrypt_secret_with_iv(
    plaintext: &str,
    master_secret: &str,
    iv: &[u8; 12],
) -> Result<String, CryptoError> {
    let cipher = derive_aes_key(master_secret)?;
    let nonce = Nonce::from_slice(iv);
    let ciphertext = cipher
        .encrypt(nonce, plaintext.as_bytes())
        .map_err(|_| CryptoError::EncryptionFailed)?;
    Ok(format!(
        "{ENC_PREFIX}{}:{}",
        hex::encode(iv),
        hex::encode(ciphertext)
    ))
}

pub fn encrypt_secret(plaintext: &str, master_secret: &str) -> Result<String, CryptoError> {
    let mut iv = [0u8; 12];
    OsRng.fill_bytes(&mut iv);
    encrypt_secret_with_iv(plaintext, master_secret, &iv)
}

pub fn decrypt_secret(encoded: &str, master_secret: &str) -> Result<String, CryptoError> {
    let Some(body) = encoded.strip_prefix(ENC_PREFIX) else {
        return Err(CryptoError::UnsupportedFormat);
    };
    let Some((iv_hex, cipher_hex)) = body.split_once(':') else {
        return Err(CryptoError::MalformedPayload);
    };
    if iv_hex.is_empty() || cipher_hex.is_empty() {
        return Err(CryptoError::MalformedPayload);
    }
    let iv_bytes = hex::decode(iv_hex).map_err(|_| CryptoError::InvalidHex)?;
    if iv_bytes.len() != 12 {
        return Err(CryptoError::DecryptionFailed);
    }
    let cipher_bytes = hex::decode(cipher_hex).map_err(|_| CryptoError::InvalidHex)?;
    let cipher = derive_aes_key(master_secret)?;
    let nonce = Nonce::from_slice(&iv_bytes);
    let plain = cipher
        .decrypt(nonce, cipher_bytes.as_slice())
        .map_err(|_| CryptoError::DecryptionFailed)?;
    String::from_utf8(plain).map_err(|_| CryptoError::InvalidUtf8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_node_webcrypto_golden_vectors() -> Result<(), Box<dyn std::error::Error>> {
        let raw = include_str!("../fixtures/golden-crypto.json");
        let v: serde_json::Value = serde_json::from_str(raw)?;
        let master = v["aes_master"].as_str().ok_or("missing aes_master")?;
        let plaintext = v["aes_plaintext"].as_str().ok_or("missing aes_plaintext")?;
        let encrypted = v["aes_encrypted"].as_str().ok_or("missing aes_encrypted")?;

        let iv = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
        assert_eq!(encrypt_secret_with_iv(plaintext, master, &iv)?, encrypted);
        assert_eq!(decrypt_secret(encrypted, master)?, plaintext);

        let rt = encrypt_secret("secret_roundtrip_value", master)?;
        assert_eq!(decrypt_secret(&rt, master)?, "secret_roundtrip_value");

        let sec = v["session_secret"]
            .as_str()
            .ok_or("missing session_secret")?;
        let tok = v["session_token"].as_str().ok_or("missing session_token")?;
        let sig = v["session_sig_base64"]
            .as_str()
            .ok_or("missing session_sig_base64")?;
        assert_eq!(hmac_sha256_base64(sec, tok), sig);

        let verifier = v["pkce_verifier"].as_str().ok_or("missing pkce_verifier")?;
        let challenge = v["pkce_challenge_s256"]
            .as_str()
            .ok_or("missing pkce_challenge_s256")?;
        assert_eq!(sha256_base64url(verifier.as_bytes()), challenge);
        assert!(timing_safe_compare("abc", "abc"));
        assert!(!timing_safe_compare("abc", "abd"));
        assert!(!timing_safe_compare("", ""));
        Ok(())
    }
}
