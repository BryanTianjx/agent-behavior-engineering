//! Schema loading.

use std::path::{Path, PathBuf};

use serde_json::Value;

use abe_core::{Error, Result};

/// Schema source.
#[derive(Clone, Debug)]
pub enum SchemaSource {
    /// Embedded Schema (compiled into the binary).
    Embedded {
        /// Schema name.
        name: String,
        /// Schema content.
        content: String,
    },
    /// On-disk file.
    File {
        /// Schema name.
        name: String,
        /// File path.
        path: PathBuf,
    },
}

/// Schema loader.
///
/// On load, limit size, depth, recursion, and CPU / memory (ABE-ENG-001 §11):
/// External Schemas are treated as untrusted data.
#[derive(Clone, Debug)]
pub struct SchemaLoader {
    /// Maximum allowed Schema size in bytes.
    pub max_bytes: usize,
    /// Maximum allowed nesting depth.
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
    /// Construct a loader.
    pub fn new() -> Self {
        Self::default()
    }

    /// Load and parse a Schema.
    pub fn load(&self, source: &SchemaSource) -> Result<Value> {
        let raw = match source {
            SchemaSource::Embedded { content, .. } => content.clone(),
            SchemaSource::File { path, .. } => self.read_file(path)?,
        };
        self.parse(&raw)
    }

    /// Parse Schema text.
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

/// Compute the JSON nesting depth.
pub fn json_depth(value: &Value) -> usize {
    match value {
        Value::Array(items) => 1 + items.iter().map(json_depth).max().unwrap_or(0),
        Value::Object(map) => 1 + map.values().map(json_depth).max().unwrap_or(0),
        _ => 1,
    }
}
