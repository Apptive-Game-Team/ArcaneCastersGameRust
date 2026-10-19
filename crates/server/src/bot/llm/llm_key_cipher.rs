//! Port of `J/bot/llm/LlmKeyCipher.java`.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use base64::alphabet;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use sha2::{Digest, Sha256};
use thiserror::Error;

pub const PREFIX: &str = "v1:";
const IV_LENGTH: usize = 12;

/// `Base64.getEncoder()`: the standard alphabet with padding.
const ENCODER: GeneralPurpose = base64::engine::general_purpose::STANDARD;

/// `Base64.getDecoder()`: the standard alphabet, padding accepted but not required, and the
/// unused bits of the last character not checked.
const DECODER: GeneralPurpose = GeneralPurpose::new(
    &alphabet::STANDARD,
    GeneralPurposeConfig::new()
        .with_decode_padding_mode(DecodePaddingMode::Indifferent)
        .with_decode_allow_trailing_bits(true),
);

/// A key that cannot be read or written. The message carries neither the key nor the secret.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{0}")]
pub struct LlmKeyCipherError(pub String);

/// The provider API key format shared with the admin server.
///
/// Key = SHA-256 of the UTF-8 `LLM_KEY_SECRET`; cipher = AES/GCM/NoPadding with a 12-byte IV and
/// a 128-bit tag; AAD = the UTF-8 provider name, so a ciphertext cannot be moved to another
/// provider's row; stored string = `"v1:"` + standard padded Base64 of IV || ciphertext+tag.
#[derive(Clone)]
pub struct LlmKeyCipher {
    secret: String,
}

impl LlmKeyCipher {
    pub fn new(secret: impl Into<String>) -> Self {
        Self {
            secret: secret.into(),
        }
    }

    pub fn is_configured(&self) -> bool {
        !self.secret.trim().is_empty()
    }

    pub fn decrypt(&self, provider: &str, stored: &str) -> Result<String, LlmKeyCipherError> {
        self.require_configured()?;
        let Some(encoded) = stored.strip_prefix(PREFIX) else {
            return Err(LlmKeyCipherError(format!(
                "Stored key for {provider} is not in the v1 format."
            )));
        };
        let payload = DECODER.decode(encoded).map_err(|_| {
            LlmKeyCipherError(format!("Stored key for {provider} is not valid Base64."))
        })?;
        if payload.len() <= IV_LENGTH {
            return Err(LlmKeyCipherError(format!(
                "Stored key for {provider} is too short."
            )));
        }
        let (iv, sealed) = payload.split_at(IV_LENGTH);
        // The cause is dropped on purpose: it says nothing useful and must not travel with key
        // material.
        let undecryptable = || {
            LlmKeyCipherError(format!(
                "Stored key for {provider} could not be decrypted; LLM_KEY_SECRET may differ from the admin server's."
            ))
        };
        let plain = self
            .cipher()
            .decrypt(
                Nonce::from_slice(iv),
                Payload {
                    msg: sealed,
                    aad: provider.as_bytes(),
                },
            )
            .map_err(|_| undecryptable())?;
        String::from_utf8(plain).map_err(|_| undecryptable())
    }

    pub fn encrypt(&self, provider: &str, plaintext: &str) -> Result<String, LlmKeyCipherError> {
        let mut iv = [0u8; IV_LENGTH];
        getrandom_iv(&mut iv);
        self.encrypt_with_iv(provider, plaintext, &iv)
    }

    pub fn encrypt_with_iv(
        &self,
        provider: &str,
        plaintext: &str,
        iv: &[u8],
    ) -> Result<String, LlmKeyCipherError> {
        self.require_configured()?;
        if iv.len() != IV_LENGTH {
            return Err(LlmKeyCipherError(format!("IV must be {IV_LENGTH} bytes.")));
        }
        let sealed = self
            .cipher()
            .encrypt(
                Nonce::from_slice(iv),
                Payload {
                    msg: plaintext.as_bytes(),
                    aad: provider.as_bytes(),
                },
            )
            .map_err(|_| {
                LlmKeyCipherError(format!("Key for {provider} could not be encrypted."))
            })?;
        let mut payload = Vec::with_capacity(IV_LENGTH + sealed.len());
        payload.extend_from_slice(iv);
        payload.extend_from_slice(&sealed);
        Ok(format!("{PREFIX}{}", ENCODER.encode(payload)))
    }

    fn cipher(&self) -> Aes256Gcm {
        let key = Sha256::digest(self.secret.as_bytes());
        Aes256Gcm::new(&key)
    }

    fn require_configured(&self) -> Result<(), LlmKeyCipherError> {
        if self.is_configured() {
            Ok(())
        } else {
            Err(LlmKeyCipherError("LLM_KEY_SECRET is blank.".to_string()))
        }
    }
}

impl std::fmt::Debug for LlmKeyCipher {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("LlmKeyCipher")
            .field("configured", &self.is_configured())
            .finish()
    }
}

/// `SecureRandom.nextBytes` for the IV, from the operating system's generator through the AEAD
/// crate's own source.
fn getrandom_iv(iv: &mut [u8; IV_LENGTH]) {
    use aes_gcm::aead::AeadCore;
    use aes_gcm::aead::OsRng;
    let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
    iv.copy_from_slice(nonce.as_slice());
}

#[cfg(test)]
mod tests {
    use super::*;

    // The shared vector from the cross-module contract; the admin server must pass the same one.
    const VECTOR: &str = "v1:AAECAwQFBgcICQoLNPLn4fKoUrn0jGzk9jqoG8X9GnxnKrgGMmqw9Q==";

    fn cipher() -> LlmKeyCipher {
        LlmKeyCipher::new("test-secret")
    }

    fn counting_iv() -> [u8; 12] {
        std::array::from_fn(|index| index as u8)
    }

    #[test]
    fn decrypts_the_contract_test_vector() {
        assert_eq!(
            cipher().decrypt("JEV", VECTOR).as_deref(),
            Ok("sk-test-1234")
        );
    }

    #[test]
    fn encrypts_the_contract_test_vector_with_its_iv() {
        assert_eq!(
            cipher()
                .encrypt_with_iv("JEV", "sk-test-1234", &counting_iv())
                .as_deref(),
            Ok(VECTOR)
        );
    }

    // Printed by scratchpad/llm-cipher-vector/CipherVector.java, which runs the cipher code of
    // J/bot/llm/LlmKeyCipher.java on JDK 21 with this secret, provider, plaintext and IV. The
    // non-ASCII characters check that the secret and the plaintext are both read as UTF-8.
    const JAVA_SECRET: &str = "rust-port-secret-ü";
    const JAVA_PLAINTEXT: &str = "sk-or-v1-0123456789abcdef-키";
    const JAVA_STORED: &str =
        "v1:oKeutbzDytHY3+btJBcZZ18w6HTfDl1LTSpQyiIFc1p2qx6RVt2cOji1YRws1nUB404bIH2LSMtY";

    #[test]
    fn matches_the_java_cipher_byte_for_byte() {
        let iv: [u8; 12] = std::array::from_fn(|index| 0xA0u8.wrapping_add(index as u8 * 7));
        let cipher = LlmKeyCipher::new(JAVA_SECRET);

        assert_eq!(
            cipher
                .encrypt_with_iv("OPENROUTER", JAVA_PLAINTEXT, &iv)
                .as_deref(),
            Ok(JAVA_STORED)
        );
        assert_eq!(
            cipher.decrypt("OPENROUTER", JAVA_STORED).as_deref(),
            Ok(JAVA_PLAINTEXT)
        );
    }

    #[test]
    fn round_trips_with_a_random_iv() {
        let stored = cipher()
            .encrypt("OPENROUTER", "sk-or-v1-abcdef")
            .expect("configured cipher encrypts");

        assert!(stored.starts_with("v1:"));
        assert_eq!(
            cipher().decrypt("OPENROUTER", &stored).as_deref(),
            Ok("sk-or-v1-abcdef")
        );
        assert_ne!(
            cipher().encrypt("OPENROUTER", "sk-or-v1-abcdef").ok(),
            Some(stored)
        );
    }

    #[test]
    fn refuses_a_ciphertext_moved_to_another_provider() {
        let error = cipher()
            .decrypt("OPENROUTER", VECTOR)
            .expect_err("wrong provider");
        assert!(!error.0.contains("sk-test"));
    }

    #[test]
    fn refuses_a_different_secret() {
        let error = LlmKeyCipher::new("other-secret")
            .decrypt("JEV", VECTOR)
            .expect_err("wrong secret");
        assert!(error.0.contains("LLM_KEY_SECRET"));
    }

    #[test]
    fn refuses_malformed_values() {
        assert!(cipher().decrypt("JEV", "sk-test-1234").is_err());
        assert!(cipher().decrypt("JEV", "v1:@@@").is_err());
        assert!(cipher().decrypt("JEV", "v1:AAEC").is_err());
    }

    #[test]
    fn a_blank_secret_is_not_configured_and_decrypts_nothing() {
        let blank = LlmKeyCipher::new("  ");

        assert!(!blank.is_configured());
        assert!(blank.decrypt("JEV", VECTOR).is_err());
    }

    #[test]
    fn debug_never_prints_the_secret() {
        assert!(!format!("{:?}", cipher()).contains("test-secret"));
    }
}
