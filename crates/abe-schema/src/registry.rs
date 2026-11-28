//! Schema 版本注册表。

use std::collections::BTreeMap;

use abe_core::{Error, Result, Version};

/// 一个 Schema 版本条目。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SchemaVersion {
    /// 版本号。
    pub version: Version,
    /// Schema 名称（例如 `canonical-ir`）。
    pub schema_name: String,
    /// Schema 文件相对路径。
    pub relative_path: String,
}

/// 按名称与版本组织 Schema。
///
/// ABE-ENG-001 §15：IR Schema 版本与产品版本彼此独立演进，
/// 历史项目不得自动使用最新 Schema 重新解释。
#[derive(Clone, Debug, Default)]
pub struct SchemaRegistry {
    entries: BTreeMap<String, Vec<SchemaVersion>>,
}

impl SchemaRegistry {
    /// 空注册表。
    pub fn new() -> Self {
        Self::default()
    }

    /// 注册一个 Schema 版本。
    pub fn register(&mut self, entry: SchemaVersion) -> Result<()> {
        let versions = self.entries.entry(entry.schema_name.clone()).or_default();
        if versions.iter().any(|v| v.version == entry.version) {
            return Err(Error::Other(format!(
                "schema {} version {} already registered",
                entry.schema_name, entry.version
            )));
        }
        versions.push(entry);
        versions.sort_by(|a, b| a.version.cmp(&b.version));
        Ok(())
    }

    /// 查找精确版本。
    pub fn get(&self, schema_name: &str, version: &Version) -> Option<&SchemaVersion> {
        self.entries
            .get(schema_name)?
            .iter()
            .find(|v| &v.version == version)
    }

    /// 查找最新版本。
    pub fn latest(&self, schema_name: &str) -> Option<&SchemaVersion> {
        self.entries.get(schema_name)?.last()
    }

    /// 某 Schema 的全部已注册版本。
    pub fn versions(&self, schema_name: &str) -> &[SchemaVersion] {
        self.entries
            .get(schema_name)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }

    /// 已注册的 Schema 名称。
    pub fn names(&self) -> Vec<&str> {
        self.entries.keys().map(String::as_str).collect()
    }
}
