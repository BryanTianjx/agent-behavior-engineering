//! 内容摘要。

use std::fmt;

use serde::{Deserialize, Serialize};
use sha2::{Digest as Sha2Digest, Sha256};

/// 摘要算法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DigestAlgorithm {
    /// SHA-256（十六进制小写）。
    Sha256,
}

impl DigestAlgorithm {
    /// 算法名称。
    pub fn as_str(&self) -> &'static str {
        match self {
            DigestAlgorithm::Sha256 => "sha256",
        }
    }
}

/// 内容摘要（十六进制小写）。
///
/// ABE-ENG-001 §12.5 要求生成物记录 IR Digest；本类型是跨 crate 的统一载体。
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Digest(String);

impl Digest {
    /// 对字节计算摘要。
    pub fn of_bytes(data: &[u8]) -> Self {
        let mut hasher = Sha256::new();
        Sha2Digest::update(&mut hasher, data);
        Self(hex::encode(hasher.finalize()))
    }

    /// 对字符串内容计算摘要。
    pub fn of_str(data: &str) -> Self {
        Self::of_bytes(data.as_bytes())
    }

    /// 十六进制字符串。
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// 摘要算法。
    pub fn algorithm(&self) -> DigestAlgorithm {
        DigestAlgorithm::Sha256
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
