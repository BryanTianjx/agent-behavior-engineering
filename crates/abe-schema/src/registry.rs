//! Schema version registry.

use std::collections::BTreeMap;

use abe_core::{Error, Result, Version};

/// A Schema version entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SchemaVersion {
    /// Version number.
    pub version: Version,
    /// Schema name (for example `canonical-ir`).
    pub schema_name: String,
    /// Relative path of the Schema file.
    pub relative_path: String,
}

/// Organize Schemas by name and version.
///
/// ABE-ENG-001 §15: IR Schema versions and product versions evolve independently,
/// and historical projects must not be automatically reinterpreted with the latest Schema.
#[derive(Clone, Debug, Default)]
pub struct SchemaRegistry {
    entries: BTreeMap<String, Vec<SchemaVersion>>,
}

impl SchemaRegistry {
    /// Empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a Schema version.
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

    /// Look up an exact version.
    pub fn get(&self, schema_name: &str, version: &Version) -> Option<&SchemaVersion> {
        self.entries
            .get(schema_name)?
            .iter()
            .find(|v| &v.version == version)
    }

    /// Look up the latest version.
    pub fn latest(&self, schema_name: &str) -> Option<&SchemaVersion> {
        self.entries.get(schema_name)?.last()
    }

    /// All registered versions of a Schema.
    pub fn versions(&self, schema_name: &str) -> &[SchemaVersion] {
        self.entries
            .get(schema_name)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }

    /// Registered Schema names.
    pub fn names(&self) -> Vec<&str> {
        self.entries.keys().map(String::as_str).collect()
    }
}
