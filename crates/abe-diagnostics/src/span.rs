//! Source spans and related locations.

use serde::{Deserialize, Serialize};

/// A location within a file (1-based).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SourceLocation {
    /// Artifact or file reference (a path relative to the project root).
    pub artifact: String,
    /// Line number (1-based).
    pub line: u32,
    /// Column number (1-based).
    pub column: u32,
}

impl SourceLocation {
    /// Construct a span.
    pub fn new(artifact: impl Into<String>, line: u32, column: u32) -> Self {
        Self {
            artifact: artifact.into(),
            line,
            column,
        }
    }
}

/// Source range.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SourceSpan {
    /// Start.
    pub start: SourceLocation,
    /// End (optional).
    pub end: Option<SourceLocation>,
}

/// Related location: a supplementary location associated with the primary diagnostic.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RelatedLocation {
    /// Related location.
    pub location: SourceLocation,
    /// Related note.
    pub message: String,
}

impl RelatedLocation {
    /// Construct a related location.
    pub fn new(location: SourceLocation, message: impl Into<String>) -> Self {
        Self {
            location,
            message: message.into(),
        }
    }
}
