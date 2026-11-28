//! Schema 加载。

use std::path::{Path, PathBuf};

use serde_json::Value;

use abe_core::{Error, Result};

/// Schema 来源。
#[derive(Clone, Debug)]
pub enum SchemaSource {
    /// 内嵌 Schema（编译进二进制）。
    Embedded {
        /// Schema 名称。
        name: String,
        /// Schema 内容。
        content: String,
    },
    /// 磁盘文件。
    File {
        /// Schema 名称。
        name: String,
        /// 文件路径。
        path: PathBuf,
    },
}

/// Schema 加载器。
///
/// 加载时限制大小、深度、递归与 CPU / 内存（ABE-ENG-001 §11）：
/// 外部 Schema 视为不可信数据。
#[derive(Clone, Debug)]
pub struct SchemaLoader {
    /// 允许的最大 Schema 字节数。
    pub max_bytes: usize,
    /// 允许的最大嵌套深度。
    pub max_depth: usize,
}

impl Default for SchemaLoader {
    fn default() -> Self {
        Self {
            max_bytes: 4 * 1024 * 1024,
            max_depth: 64,
        }
    }
}

impl SchemaLoader {
    /// 构造加载器。
    pub fn new() -> Self {
        Self::default()
    }

    /// 加载并解析 Schema。
    pub fn load(&self, source: &SchemaSource) -> Result<Value> {
        let raw = match source {
            SchemaSource::Embedded { content, .. } => content.clone(),
            SchemaSource::File { path, .. } => self.read_file(path)?,
        };
        self.parse(&raw)
    }

    /// 解析 Schema 文本。
    pub fn parse(&self, raw: &str) -> Result<Value> {
        if raw.len() > self.max_bytes {
            return Err(Error::Other(format!(
                "schema exceeds maximum size of {} bytes",
                self.max_bytes
            )));
        }
        let value: Value = serde_json::from_str(raw)
            .map_err(|e| Error::Serialization(format!("invalid schema json: {e}")))?;
        let depth = json_depth(&value);
        if depth > self.max_depth {
            return Err(Error::Other(format!(
                "schema nesting depth {depth} exceeds maximum {}",
                self.max_depth
            )));
        }
        Ok(value)
    }

    fn read_file(&self, path: &Path) -> Result<String> {
        let meta = std::fs::metadata(path)
            .map_err(|e| Error::Io(format!("cannot stat {}: {e}", path.display())))?;
        if meta.len() > self.max_bytes as u64 {
            return Err(Error::Other(format!(
                "schema file {} exceeds maximum size of {} bytes",
                path.display(),
                self.max_bytes
            )));
        }
        std::fs::read_to_string(path)
            .map_err(|e| Error::Io(format!("cannot read {}: {e}", path.display())))
    }
}

/// 计算 JSON 嵌套深度。
pub fn json_depth(value: &Value) -> usize {
    match value {
        Value::Array(items) => 1 + items.iter().map(json_depth).max().unwrap_or(0),
        Value::Object(map) => 1 + map.values().map(json_depth).max().unwrap_or(0),
        _ => 1,
    }
}
