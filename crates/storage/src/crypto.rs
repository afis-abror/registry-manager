//! AES-256-GCM encryption for provider secrets at rest.
//!
//! Ciphertexts are `v1:<base64(nonce || ciphertext)>`. Each one is bound to
//! its row and column through the AAD, so a ciphertext copied into another
//! row or column fails to decrypt.

use aes_gcm::aead::{Aead, AeadCore, KeyInit, OsRng, Payload};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use domain::{Error, Result};

const PREFIX: &str = "v1:";
const NONCE_LEN: usize = 12;

/// Encrypts and decrypts secrets with one 32-byte key.
#[derive(Clone)]
pub struct SecretBox {
    cipher: Aes256Gcm,
}

impl std::fmt::Debug for SecretBox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SecretBox(<key>)")
    }
}

impl SecretBox {
    /// Build from the base64 of exactly 32 bytes (`openssl rand -base64 32`).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Config`] when the key is not valid base64 or not 32 bytes.
    pub fn from_base64(key_b64: &str) -> Result<Self> {
        let bytes = STANDARD
            .decode(key_b64.trim())
            .map_err(|_| Error::Config("secret_key is not valid base64".into()))?;
        if bytes.len() != 32 {
            return Err(Error::Config(format!(
                "secret_key must decode to 32 bytes, got {}",
                bytes.len()
            )));
        }
        let key = Key::<Aes256Gcm>::from_slice(&bytes);
        Ok(Self {
            cipher: Aes256Gcm::new(key),
        })
    }

    /// Encrypt `plaintext`, bound to `aad` (for example `providers.api_key:<id>`).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Crypto`] if encryption fails.
    pub fn encrypt(&self, plaintext: &str, aad: &str) -> Result<String> {
        let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
        let ct = self
            .cipher
            .encrypt(
                &nonce,
                Payload {
                    msg: plaintext.as_bytes(),
                    aad: aad.as_bytes(),
                },
            )
            .map_err(|_| Error::Crypto("encryption failed".into()))?;
        let mut out = Vec::with_capacity(NONCE_LEN + ct.len());
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&ct);
        Ok(format!("{PREFIX}{}", STANDARD.encode(out)))
    }

    /// Decrypt a value produced by [`SecretBox::encrypt`] with the same `aad`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Crypto`] for a malformed value, a different key, or a
    /// different `aad`.
    pub fn decrypt(&self, stored: &str, aad: &str) -> Result<String> {
        let raw = stored
            .strip_prefix(PREFIX)
            .and_then(|b| STANDARD.decode(b).ok())
            .filter(|r| r.len() > NONCE_LEN)
            .ok_or_else(|| Error::Crypto("malformed ciphertext".into()))?;
        let (nonce, ct) = raw.split_at(NONCE_LEN);
        let pt = self
            .cipher
            .decrypt(
                Nonce::from_slice(nonce),
                Payload {
                    msg: ct,
                    aad: aad.as_bytes(),
                },
            )
            .map_err(|_| Error::Crypto("cannot decrypt secret; was secret_key changed?".into()))?;
        String::from_utf8(pt).map_err(|_| Error::Crypto("secret is not UTF-8".into()))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests may unwrap")]
mod tests {
    use super::*;

    const KEY: &str = "MDEyMzQ1Njc4OWFiY2RlZjAxMjM0NTY3ODlhYmNkZWY=";

    #[test]
    fn round_trips_and_uses_a_fresh_nonce() {
        let b = SecretBox::from_base64(KEY).unwrap();
        let a1 = b.encrypt("vultr-key", "providers.api_key:p1").unwrap();
        let a2 = b.encrypt("vultr-key", "providers.api_key:p1").unwrap();
        assert_ne!(a1, a2);
        assert_eq!(b.decrypt(&a1, "providers.api_key:p1").unwrap(), "vultr-key");
    }

    #[test]
    fn rejects_a_ciphertext_moved_to_another_row() {
        let b = SecretBox::from_base64(KEY).unwrap();
        let ct = b.encrypt("vultr-key", "providers.api_key:p1").unwrap();
        assert!(b.decrypt(&ct, "providers.api_key:p2").is_err());
        assert!(b.decrypt("v1:AAAA", "x").is_err());
    }

    #[test]
    fn rejects_short_keys() {
        assert!(SecretBox::from_base64("c2hvcnQ=").is_err());
    }
}
