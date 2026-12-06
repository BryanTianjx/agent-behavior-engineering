//! Content digests.

use std::fmt;

use serde::{Deserialize, Serialize};
use sha2::{Digest as Sha2Digest, Sha256};

/// Digest algorithm.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DigestAlgorithm {
    /// SHA-256 (lowercase hexadecimal).
    Sha256,
}

impl DigestAlgorithm {
    /// Algorithm name.
    pub fn as_str(&self) -> &'static str {
        match self {
            DigestAlgorithm::Sha256 => "sha256",
        }
    }
}

/// Content digest (lowercase hexadecimal).
///
/// ABE-ENG-001 §12.5 requires generated artifacts to record an IR Digest; this type is the cross-crate carrier for it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Digest(String);

impl Digest {
    /// Compute a digest over bytes.
    pub fn of_bytes(data: &[u8]) -> Self {
        let mut hasher = Sha256::new();
        Sha2Digest::update(&mut hasher, data);
        Self(hex::encode(hasher.finalize()))
    }

    /// Compute a digest over string content.
    pub fn of_str(data: &str) -> Self {
        Self::of_bytes(data.as_bytes())
    }

    /// Hexadecimal string.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Digest algorithm.
    pub fn algorithm(&self) -> DigestAlgorithm {
        DigestAlgorithm::Sha256
    }

    /// Create a digest from a raw hexadecimal string without recomputing it.
    ///
    /// This is primarily useful for tests and for deserializing digests from
    /// untrusted sources; callers should validate the result with
    /// [`IntegrityError`] checks before trusting it.
    pub fn from_raw(hex: impl Into<String>) -> Self {
        Self(hex.into())
    }
}

impl fmt::Display for Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_known_sha256_vector() {
        let digest = Digest::of_str("abc");
        assert_eq!(
            digest.as_str(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn digest_is_stable() {
        assert_eq!(Digest::of_str("abe"), Digest::of_str("abe"));
        assert_ne!(Digest::of_str("abe"), Digest::of_str("abf"));
    }
}
