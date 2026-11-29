//! Mapping manifests.

use serde::{Deserialize, Serialize};

use abe_core::{Digest, StableId};

/// Transformation mapping type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MappingType {
    /// Preserves semantic equivalence within the declared semantic subset.
    Lossless,
    /// Refines abstract behavior into more concrete behavior.
    Refinement,
    /// Projects a specific analysis view from the IR (omitting some semantic dimensions).
    Projection,
    /// Approximate mapping, which may incur semantic loss.
    Approximation,
}

impl MappingType {
    /// Whether semantic loss is possible.
    pub fn may_lose_semantics(&self) -> bool {
        matches!(self, MappingType::Projection | MappingType::Approximation)
    }
}

/// Semantic loss record.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemanticLoss {
    /// Loss description.
    pub description: String,
    /// Affected element references.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub affected_elements: Vec<String>,
    /// Risk explanation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk: Option<String>,
}

/// A single transformation record.
///
/// The structure corresponds to ABE-ARCH-001 §8 `TransformationRecord`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MappingRecord {
    /// Transition identifier.
    pub transformation_id: StableId,
    /// Source model identifier.
    pub source_model_id: String,
    /// Source model version.
    pub source_version: String,
    /// Target model identifier.
    pub target_model_id: String,
    /// Target model version.
    pub target_version: String,
    /// Rule set version.
    pub rule_set_version: String,
    /// Mapping type.
    pub mapping_type: MappingType,
    /// Assumptions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assumptions: Vec<String>,
    /// Semantic loss.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub semantic_loss: Vec<SemanticLoss>,
    /// Verification status.
    pub verification_status: String,
    /// Toolchain versions.
    pub toolchain_version: String,
}

/// Mapping manifest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MappingManifest {
    /// Manifest identifier.
    pub manifest_id: StableId,
    /// Source IR digest.
    pub source_ir_digest: Digest,
    /// Transformation records.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub records: Vec<MappingRecord>,
}

impl MappingManifest {
    /// Construct a manifest.
    pub fn new(manifest_id: StableId, source_ir_digest: Digest) -> Self {
        Self {
            manifest_id,
            source_ir_digest,
            records: Vec::new(),
        }
    }

    /// Append a transformation record.
    pub fn push(&mut self, record: MappingRecord) {
        self.records.push(record);
    }

    /// Whether the manifest declares any semantic loss.
    pub fn has_semantic_loss(&self) -> bool {
        self.records
            .iter()
            .any(|r| r.mapping_type.may_lose_semantics() || !r.semantic_loss.is_empty())
    }

    /// All assumptions (deduplicated, in order).
    pub fn all_assumptions(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for record in &self.records {
            for assumption in &record.assumptions {
                if !out.contains(&assumption.as_str()) {
                    out.push(assumption.as_str());
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(
        id: &str,
        mapping_type: MappingType,
        assumptions: &[&str],
        semantic_loss: Vec<SemanticLoss>,
    ) -> MappingRecord {
        MappingRecord {
            transformation_id: StableId::new(id).expect("valid transform id"),
            source_model_id: "pkg-demo".to_string(),
            source_version: "1.0.0".to_string(),
            target_model_id: "model-demo".to_string(),
            target_version: "1.0.0".to_string(),
            rule_set_version: "0.1.0".to_string(),
            mapping_type,
            assumptions: assumptions.iter().map(|a| a.to_string()).collect(),
            semantic_loss,
            verification_status: "compiled".to_string(),
            toolchain_version: "abe-transform/test".to_string(),
        }
    }

    fn loss(description: &str) -> SemanticLoss {
        SemanticLoss {
            description: description.to_string(),
            affected_elements: vec!["transition:T1".to_string()],
            risk: Some("runtime must re-check the guard".to_string()),
        }
    }

    #[test]
    fn only_projection_and_approximation_may_lose_semantics() {
        assert!(!MappingType::Lossless.may_lose_semantics());
        assert!(!MappingType::Refinement.may_lose_semantics());
        assert!(
            MappingType::Projection.may_lose_semantics(),
            "Projection omits semantic dimensions and must be marked as potentially lossy"
        );
        assert!(MappingType::Approximation.may_lose_semantics());
    }

    #[test]
    fn manifest_declares_loss_from_mapping_type_or_explicit_entries() {
        let digest = Digest::of_str("ir");
        let mut manifest = MappingManifest::new(StableId::new("manifest:m").expect("id"), digest);
        assert!(
            !manifest.has_semantic_loss(),
            "An empty manifest must not claim semantic loss"
        );

        // Branch one: the mapping type itself is lossy.
        manifest.push(record(
            "transform:a",
            MappingType::Projection,
            &[],
            Vec::new(),
        ));
        assert!(
            manifest.has_semantic_loss(),
            "A Projection mapping must count as semantic loss even without explicit entries"
        );

        // Branch two: the type is lossless but loss is explicitly recorded.
        let mut explicit = MappingManifest::new(
            StableId::new("manifest:b").expect("id"),
            Digest::of_str("ir"),
        );
        explicit.push(record(
            "transform:b",
            MappingType::Lossless,
            &[],
            vec![loss("guard expressions are not evaluated")],
        ));
        assert!(
            explicit.has_semantic_loss(),
            "Explicit semantic loss entries must not be ignored just because the type is lossless"
        );

        // Reverse direction: lossless type + no entries = no loss.
        let mut clean = MappingManifest::new(
            StableId::new("manifest:c").expect("id"),
            Digest::of_str("ir"),
        );
        clean.push(record(
            "transform:c",
            MappingType::Refinement,
            &[],
            Vec::new(),
        ));
        assert!(!clean.has_semantic_loss());
    }

    #[test]
    fn all_assumptions_dedupes_and_keeps_first_seen_order() {
        let mut manifest = MappingManifest::new(
            StableId::new("manifest:a").expect("id"),
            Digest::of_str("ir"),
        );
        manifest.push(record(
            "transform:a",
            MappingType::Projection,
            &[
                "runtime enforces the contract",
                "tokens are issued by the runtime",
            ],
            Vec::new(),
        ));
        manifest.push(record(
            "transform:b",
            MappingType::Projection,
            &["tokens are issued by the runtime", "guards are opaque"],
            Vec::new(),
        ));

        assert_eq!(
            manifest.all_assumptions(),
            vec![
                "runtime enforces the contract",
                "tokens are issued by the runtime",
                "guards are opaque",
            ],
            "Assumptions must be deduplicated while preserving first-occurrence order (manifest output must be reproducible)"
        );
    }

    #[test]
    fn manifest_serializes_digest_and_snake_case_mapping_types() {
        let mut manifest = MappingManifest::new(
            StableId::new("manifest:a").expect("id"),
            Digest::of_str("canonical-ir"),
        );
        manifest.push(record(
            "transform:a",
            MappingType::Lossless,
            &[],
            Vec::new(),
        ));
        let json = serde_json::to_value(&manifest).expect("serialize manifest");

        assert_eq!(json["manifest_id"], "manifest:a");
        assert_eq!(
            json["source_ir_digest"],
            Digest::of_str("canonical-ir").as_str(),
            "Digests must be serialized as bare hexadecimal strings"
        );
        assert_eq!(json["records"][0]["mapping_type"], "lossless");
        let parsed: MappingManifest = serde_json::from_value(json).expect("deserialize manifest");
        assert_eq!(parsed, manifest);
    }
}
