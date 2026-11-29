//! 外部工具版本登记的读取（ABE-ENG-001 §4、§11）。
//!
//! 版本号的唯一事实来源是仓库内 `tools/alloy/tool.lock.json`。本模块在**编译期**
//! 用 `include_str!` 内嵌该文件并解析，因此不存在「代码里写死版本字符串」的路径；
//! 清单缺失、不可解析或版本仍是占位值时，`pinned_tool()` 返回 `None`，
//! 上层据此把 `external_tool_version` 记为未知，而**不得**编造版本号。

use std::sync::OnceLock;

use abe_core::toolpin::{ToolPin, LOCK_SCHEMA};

/// 仓库内 Alloy 版本清单（编译期内嵌，保证二进制携带的版本声明与仓库一致）。
const LOCK_MANIFEST: &str = include_str!("../../../tools/alloy/tool.lock.json");

/// 未登记版本时的显式标记（**不是**版本号）。
pub const UNREGISTERED_VERSION: &str = "unregistered";

static PINNED: OnceLock<Option<ToolPin>> = OnceLock::new();

fn load_lock_manifest(raw: &str) -> Option<ToolPin> {
    let pin: ToolPin = serde_json::from_str(raw).ok()?;
    if pin.schema != LOCK_SCHEMA {
        return None;
    }
    pin.validate().ok()?;
    Some(pin)
}

/// 返回已登记的 Alloy 版本信息；登记无效时返回 `None`。
pub fn pinned_tool() -> Option<&'static ToolPin> {
    PINNED
        .get_or_init(|| load_lock_manifest(LOCK_MANIFEST))
        .as_ref()
}

/// 登记版本号（如 `6.2.0`）；未登记时为 `None`。
pub fn pinned_version() -> Option<&'static str> {
    pinned_tool().map(|pin| pin.version.as_str())
}

/// 登记启动器名称（如 `java`）；未登记时为 `None`。
pub fn pinned_launcher() -> Option<&'static str> {
    pinned_tool().map(|pin| pin.launcher.as_str())
}

/// 登记产物文件名（如 `org.alloytools.alloy.dist.jar`）；未登记时为 `None`。
pub fn pinned_artifact_name() -> Option<&'static str> {
    pinned_tool()
        .and_then(|pin| pin.artifact.as_ref())
        .map(|artifact| artifact.name.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_manifest_is_a_valid_pin() {
        let pin = pinned_tool().expect("tools/alloy/tool.lock.json must be a valid pin");
        assert_eq!(pin.tool_id, "alloy");
        assert_eq!(pin.version, "6.2.0");
        assert_ne!(pin.version, UNREGISTERED_VERSION);
        // 启动器的 `-jar` 实参必须来自登记产物，而不是交给它的模型路径。
        assert_eq!(pinned_launcher(), Some("java"));
        assert_eq!(
            pinned_artifact_name(),
            Some("org.alloytools.alloy.dist.jar")
        );
    }

    #[test]
    fn placeholder_versions_are_not_registered() {
        let raw = include_str!("../../../tools/alloy/tool.lock.json").replace("6.2.0", "pinned");
        assert!(load_lock_manifest(&raw).is_none());
    }

    #[test]
    fn malformed_manifest_is_not_registered() {
        assert!(load_lock_manifest("{}").is_none());
    }
}
