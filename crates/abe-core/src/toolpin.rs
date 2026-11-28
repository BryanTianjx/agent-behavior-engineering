//! 外部工具版本登记（Tool Lock Manifest）。
//!
//! ABE-ENG-001 §4 / §11 要求每个外部工具**锁定版本**、安装方式可复现、可校验，
//! 且 Adapter 必须能给出 reproducibility metadata。为了让「登记的版本」成为唯一
//! 事实来源，各 Adapter 读取仓库内 `tools/<tool>/tool.lock.json`，而不是在代码里
//! 写字面量（例如 `"pinned"`）冒充版本号。
//!
//! 本模块只提供**不含 IO 的稳定 DTO 与校验规则**：文件读取由具体 Adapter 负责，
//! 基础层不承担任何外部工具调用逻辑（ABE-ENG-001 §5：`abe-core` 禁止承担外部
//! 工具逻辑）。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// 工具登记清单的 Schema 标识。
pub const LOCK_SCHEMA: &str = "abe.toolpin/v1";

/// 视为「未真正锁定」的占位版本值。
///
/// 这些值出现在 `version` 字段中即表示登记未完成；`ToolPin::validate` 会拒绝，
/// 上层据此返回 `None`（版本未知），**不得**把它当作已锁定版本对外声明。
pub const PLACEHOLDER_VERSIONS: &[&str] = &[
    "",
    "pinned",
    "latest",
    "todo",
    "tbd",
    "unknown",
    "unregistered",
    "n/a",
];

/// 一个外部工具的锁定登记。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolPin {
    /// 清单 Schema 标识（必须等于 [`LOCK_SCHEMA`]）。
    pub schema: String,
    /// 工具稳定标识，例如 `tlc` / `alloy`。
    pub tool_id: String,
    /// 工具人类可读名称。
    pub tool_name: String,
    /// 期望在 `PATH` 上解析到的启动器名称。
    pub launcher: String,
    /// 锁定版本（**不得**为占位值）。
    pub version: String,
    /// 以 jar 形式启动时交给启动器的主类（如 `tlc2.TLC`）。
    ///
    /// 只有「启动器是通用运行时（`java`）+ 产物是 jar」的工具需要它；登记在这里
    /// 而不是写死在代码里，避免 `invocation` 与实现的启动前缀各自漂移。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub main_class: Option<String>,
    /// 发行产物（jar / 二进制包等）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact: Option<ToolArtifact>,
    /// 运行前置条件，例如 `java: ">=11"`。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub requirements: BTreeMap<String, String>,
    /// 规范化调用形式说明（供文档与人工复核，不参与执行）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invocation: Option<String>,
}

/// 外部工具发行产物。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolArtifact {
    /// 产物文件名。
    pub name: String,
    /// 可复现下载地址。
    pub url: String,
    /// 产物字节数（如上游公布）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<u64>,
    /// 校验值；上游未公布时可缺省，但此时安装脚本必须失败关闭。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checksum: Option<ToolChecksum>,
}

/// 发行产物校验值。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolChecksum {
    /// 摘要算法：`sha1` / `sha256` / `sha512`。
    pub algorithm: String,
    /// 摘要值；`None` 表示**尚未锁定**（上游未公布或未记录）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// 校验值来源（发布页 URL 或说明）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

impl ToolChecksum {
    /// 是否已记录可用校验值。
    pub fn is_pinned(&self) -> bool {
        self.value
            .as_deref()
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false)
    }
}

impl ToolPin {
    /// 校验登记内容是否构成一次**真正的**版本锁定。
    ///
    /// 失败原因以字符串返回，便于调用方记录到诊断或测试断言中。
    pub fn validate(&self) -> Result<(), String> {
        if self.schema != LOCK_SCHEMA {
            return Err(format!(
                "unsupported tool pin schema `{}` (expected `{LOCK_SCHEMA}`)",
                self.schema
            ));
        }
        if self.tool_id.trim().is_empty() {
            return Err("tool_id must not be empty".to_string());
        }
        if self.launcher.trim().is_empty() {
            return Err(format!("{}: launcher must not be empty", self.tool_id));
        }
        if self
            .main_class
            .as_deref()
            .is_some_and(|main_class| main_class.trim().is_empty())
        {
            return Err(format!("{}: main_class must not be empty", self.tool_id));
        }
        let version = self.version.trim();
        if version.is_empty() {
            return Err(format!("{}: version must not be empty", self.tool_id));
        }
        if PLACEHOLDER_VERSIONS
            .iter()
            .any(|p| p.eq_ignore_ascii_case(version))
        {
            return Err(format!(
                "{}: version `{version}` is a placeholder, not a pinned version",
                self.tool_id
            ));
        }
        if let Some(artifact) = &self.artifact {
            if artifact.url.trim().is_empty() {
                return Err(format!(
                    "{}: artifact `{}` has no download url",
                    self.tool_id, artifact.name
                ));
            }
            if let Some(checksum) = &artifact.checksum {
                let algorithm = checksum.algorithm.to_ascii_lowercase();
                if !matches!(algorithm.as_str(), "sha1" | "sha256" | "sha512") {
                    return Err(format!(
                        "{}: unsupported checksum algorithm `{}`",
                        self.tool_id, checksum.algorithm
                    ));
                }
            }
        }
        Ok(())
    }

    /// 产物校验值是否已锁定（未登记产物时视为未锁定）。
    pub fn checksum_pinned(&self) -> bool {
        self.artifact
            .as_ref()
            .and_then(|a| a.checksum.as_ref())
            .map(ToolChecksum::is_pinned)
            .unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pin(version: &str) -> ToolPin {
        ToolPin {
            schema: LOCK_SCHEMA.to_string(),
            tool_id: "tlc".to_string(),
            tool_name: "TLA+ TLC".to_string(),
            launcher: "tlc2".to_string(),
            version: version.to_string(),
            main_class: None,
            artifact: None,
            requirements: BTreeMap::new(),
            invocation: None,
        }
    }

    #[test]
    fn a_pinned_version_is_accepted() {
        let pin = pin("1.7.4");
        assert_eq!(pin.validate(), Ok(()));
        assert!(!pin.checksum_pinned());
    }

    #[test]
    fn placeholder_versions_are_rejected() {
        for placeholder in ["", "  ", "pinned", "PINNED", "latest", "unknown", "todo"] {
            let err = pin(placeholder)
                .validate()
                .expect_err("placeholder rejected");
            assert!(
                err.contains("placeholder") || err.contains("must not be empty"),
                "unexpected error for `{placeholder}`: {err}"
            );
        }
    }

    #[test]
    fn schema_must_match() {
        let mut pin = pin("1.7.4");
        pin.schema = "abe.toolpin/v2".to_string();
        assert!(pin.validate().is_err());
    }

    #[test]
    fn blank_main_class_is_rejected() {
        let mut pin = pin("1.7.4");
        pin.main_class = Some("  ".to_string());
        let err = pin.validate().expect_err("blank main class rejected");
        assert!(err.contains("main_class"), "unexpected error: {err}");

        pin.main_class = Some("tlc2.TLC".to_string());
        assert_eq!(pin.validate(), Ok(()));
    }

    #[test]
    fn checksum_must_use_a_known_algorithm() {
        let mut pin = pin("1.7.4");
        pin.artifact = Some(ToolArtifact {
            name: "tla2tools.jar".to_string(),
            url: "https://example.invalid/tla2tools.jar".to_string(),
            size_bytes: None,
            checksum: Some(ToolChecksum {
                algorithm: "md5".to_string(),
                value: Some("00".to_string()),
                source: None,
            }),
        });
        assert!(pin.validate().is_err());
    }

    #[test]
    fn checksum_with_value_is_reported_as_pinned() {
        let mut pin = pin("1.7.4");
        pin.artifact = Some(ToolArtifact {
            name: "tla2tools.jar".to_string(),
            url: "https://example.invalid/tla2tools.jar".to_string(),
            size_bytes: Some(1),
            checksum: Some(ToolChecksum {
                algorithm: "sha1".to_string(),
                value: Some("bee4a54f3ee3d4afc347c3240ec2d9e93b075104".to_string()),
                source: None,
            }),
        });
        assert!(pin.validate().is_ok());
        assert!(pin.checksum_pinned());
    }
}
