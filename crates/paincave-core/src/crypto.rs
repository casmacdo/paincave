use aes_gcm::{
    Aes256Gcm, KeyInit, Nonce,
    aead::{Aead, OsRng, Payload, rand_core::RngCore},
};
use base64::{
    Engine as _,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

const ENC_PREFIX: &str = "enc:v1:";
const ENC_PREFIX_V2: &str = "enc:v2:";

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
    #[error("HMAC secret must not be empty")]
    EmptySecret,
    #[error("Associated data must not be empty")]
    EmptyAad,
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

/// HMAC-SHA256 (base64) that refuses empty secrets, which would otherwise yield forgeable MACs.
pub fn try_hmac_sha256_base64(secret: &str, message: &str) -> Result<String, CryptoError> {
    if secret.is_empty() {
        return Err(CryptoError::EmptySecret);
    }
    let mut mac = <HmacSha256 as Mac>::new_from_slice(secret.as_bytes())
        .map_err(|_| CryptoError::EmptySecret)?;
    mac.update(message.as_bytes());
    Ok(STANDARD.encode(mac.finalize().into_bytes()))
}

/// Returns an empty string for empty secrets; `timing_safe_compare` rejects empty values, so
/// signature checks fail closed. Use `try_hmac_sha256_base64` to surface the error instead.
pub fn hmac_sha256_base64(secret: &str, message: &str) -> String {
    try_hmac_sha256_base64(secret, message).unwrap_or_default()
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

fn derive_aes_key_v2(master_secret: &str) -> Result<Aes256Gcm, CryptoError> {
    if master_secret.is_empty() || master_secret.chars().count() < 16 {
        return Err(CryptoError::WeakMasterSecret);
    }
    let material = sha256_bytes(format!("paincave-aes-gcm-v2:{master_secret}").as_bytes());
    Aes256Gcm::new_from_slice(&material).map_err(|_| CryptoError::EncryptionFailed)
}

/// Associated data binding an encrypted secret to its owner and provider.
pub fn secret_aad(user_id: &str, provider: &str) -> String {
    format!("{user_id}:{provider}")
}

/// Encrypts as `enc:v2:<iv>:<ciphertext>` with AES-256-GCM, authenticating `aad` so a ciphertext
/// cannot be replayed under another user or provider.
pub fn encrypt_secret_v2_with_iv(
    plaintext: &str,
    master_secret: &str,
    aad: &str,
    iv: &[u8; 12],
) -> Result<String, CryptoError> {
    if aad.is_empty() {
        return Err(CryptoError::EmptyAad);
    }
    let cipher = derive_aes_key_v2(master_secret)?;
    let ciphertext = cipher
        .encrypt(
            Nonce::from_slice(iv),
            Payload {
                msg: plaintext.as_bytes(),
                aad: aad.as_bytes(),
            },
        )
        .map_err(|_| CryptoError::EncryptionFailed)?;
    Ok(format!(
        "{ENC_PREFIX_V2}{}:{}",
        hex::encode(iv),
        hex::encode(ciphertext)
    ))
}

pub fn encrypt_secret_v2(
    plaintext: &str,
    master_secret: &str,
    aad: &str,
) -> Result<String, CryptoError> {
    let mut iv = [0u8; 12];
    OsRng.fill_bytes(&mut iv);
    encrypt_secret_v2_with_iv(plaintext, master_secret, aad, &iv)
}

pub fn decrypt_secret_v2(
    encoded: &str,
    master_secret: &str,
    aad: &str,
) -> Result<String, CryptoError> {
    let Some(body) = encoded.strip_prefix(ENC_PREFIX_V2) else {
        return Err(CryptoError::UnsupportedFormat);
    };
    if aad.is_empty() {
        return Err(CryptoError::EmptyAad);
    }
    let (iv_bytes, cipher_bytes) = parse_iv_and_ciphertext(body)?;
    let cipher = derive_aes_key_v2(master_secret)?;
    let plain = cipher
        .decrypt(
            Nonce::from_slice(&iv_bytes),
            Payload {
                msg: cipher_bytes.as_slice(),
                aad: aad.as_bytes(),
            },
        )
        .map_err(|_| CryptoError::DecryptionFailed)?;
    String::from_utf8(plain).map_err(|_| CryptoError::InvalidUtf8)
}

/// Decrypts either `enc:v2:` (authenticating `aad`) or legacy `enc:v1:` (which has no AAD)
/// payloads so stored secrets can be re-encrypted to v2 lazily.
pub fn decrypt_secret_any(
    encoded: &str,
    master_secret: &str,
    aad: &str,
) -> Result<String, CryptoError> {
    if encoded.starts_with(ENC_PREFIX_V2) {
        decrypt_secret_v2(encoded, master_secret, aad)
    } else {
        decrypt_secret(encoded, master_secret)
    }
}

fn parse_iv_and_ciphertext(body: &str) -> Result<(Vec<u8>, Vec<u8>), CryptoError> {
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
    Ok((iv_bytes, cipher_bytes))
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
    let (iv_bytes, cipher_bytes) = parse_iv_and_ciphertext(body)?;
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

    #[test]
    fn hmac_rejects_empty_secret() {
        assert!(matches!(
            try_hmac_sha256_base64("", "msg"),
            Err(CryptoError::EmptySecret)
        ));
        assert_eq!(hmac_sha256_base64("", "msg"), "");
        assert!(try_hmac_sha256_base64("k", "msg").is_ok());
    }

    #[test]
    fn v2_roundtrip_binds_aad_and_v1_still_decrypts() -> Result<(), Box<dyn std::error::Error>> {
        let master = "0123456789abcdef-master";
        let aad = secret_aad("user-1", "garmin");

        let v2 = encrypt_secret_v2("refresh-token", master, &aad)?;
        assert!(v2.starts_with("enc:v2:"));
        assert_eq!(decrypt_secret_v2(&v2, master, &aad)?, "refresh-token");
        assert_eq!(decrypt_secret_any(&v2, master, &aad)?, "refresh-token");

        let other_aad = secret_aad("user-2", "garmin");
        assert!(matches!(
            decrypt_secret_v2(&v2, master, &other_aad),
            Err(CryptoError::DecryptionFailed)
        ));
        assert!(decrypt_secret_any(&v2, master, &secret_aad("user-1", "strava")).is_err());
        assert!(decrypt_secret(&v2, master).is_err());
        assert!(matches!(
            encrypt_secret_v2("x", master, ""),
            Err(CryptoError::EmptyAad)
        ));

        let v1 = encrypt_secret("legacy-token", master)?;
        assert_eq!(decrypt_secret_any(&v1, master, &aad)?, "legacy-token");
        assert!(decrypt_secret_v2(&v1, master, &aad).is_err());
        Ok(())
    }
}
