//! Project packages and artifact relationship graphs.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use abe_core::{Digest, StableId};

use crate::manifest::ProjectManifest;

/// A node in the artifact graph.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactNode {
    /// Artifact identifier.
    pub artifact_id: StableId,
    /// Artifact type.
    pub artifact_kind: String,
    /// Relative path.
    pub relative_path: String,
    /// Content digest.
    pub digest: Digest,
    /// Source artifact identifier.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub derived_from: Vec<StableId>,
}

/// Artifact relationship graph.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactGraph {
    /// Nodes.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub nodes: BTreeMap<String, ArtifactNode>,
}

impl ArtifactGraph {
    /// Insert a node.
    pub fn insert(&mut self, node: ArtifactNode) {
        self.nodes
            .insert(node.artifact_id.as_str().to_string(), node);
    }

    /// Look up a node.
    pub fn get(&self, artifact_id: &str) -> Option<&ArtifactNode> {
        self.nodes.get(artifact_id)
    }

    /// Starting from an artifact, recursively collect all downstream artifacts.
    pub fn downstream_of(&self, artifact_id: &str) -> Vec<&ArtifactNode> {
        let mut out: Vec<&ArtifactNode> = Vec::new();
        let mut stack = vec![artifact_id.to_string()];
        while let Some(current) = stack.pop() {
            for node in self.nodes.values() {
                if node.derived_from.iter().any(|d| d.as_str() == current)
                    && !out.iter().any(|n| n.artifact_id == node.artifact_id)
                {
                    out.push(node);
                    stack.push(node.artifact_id.as_str().to_string());
                }
            }
        }
        out
    }

    /// Number of nodes.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Whether it is empty.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
}

/// Project package: manifest + artifact graph.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectPackage {
    /// manifest.
    pub manifest: ProjectManifest,
    /// Artifact graph.
    #[serde(default)]
    pub artifact_graph: ArtifactGraph,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(artifact_id: &str, derived_from: &[&str]) -> ArtifactNode {
        ArtifactNode {
            artifact_id: StableId::new(artifact_id).expect("valid artifact id"),
            artifact_kind: "generated-model".to_string(),
            relative_path: format!("generated/{artifact_id}.json"),
            digest: Digest::of_str(artifact_id),
            derived_from: derived_from
                .iter()
                .map(|id| StableId::new(*id).expect("valid artifact id"))
                .collect(),
        }
    }

    #[test]
    fn insert_indexes_by_artifact_id_and_replaces_duplicates() {
        let mut graph = ArtifactGraph::default();
        assert!(graph.is_empty());
        assert_eq!(graph.len(), 0);

        graph.insert(node("ir", &[]));
        assert_eq!(graph.len(), 1);
        assert!(!graph.is_empty());

        let mut replaced = node("ir", &["parent"]);
        replaced.artifact_kind = "replaced".to_string();
        graph.insert(replaced);
        assert_eq!(
            graph.len(),
            1,
            "The same artifact identifier must not produce two nodes"
        );
        assert_eq!(
            graph.get("ir").expect("node must exist").artifact_kind,
            "replaced"
        );
        assert!(graph.get("missing").is_none());
    }

    #[test]
    fn downstream_of_collects_transitive_dependents_only() {
        let mut graph = ArtifactGraph::default();
        graph.insert(node("ir", &[]));
        graph.insert(node("contract", &["ir"]));
        graph.insert(node("manifest", &["ir"]));
        graph.insert(node("report", &["contract"]));
        graph.insert(node("unrelated", &[]));

        let mut downstream: Vec<&str> = graph
            .downstream_of("ir")
            .iter()
            .map(|n| n.artifact_id.as_str())
            .collect();
        downstream.sort_unstable();
        assert_eq!(
            downstream,
            vec!["contract", "manifest", "report"],
            "Must recursively collect all downstream artifacts without mixing in unrelated nodes"
        );

        assert!(
            graph.downstream_of("report").is_empty(),
            "A leaf artifact has no downstream artifacts"
        );
        assert!(
            graph.downstream_of("missing").is_empty(),
            "An unknown artifact must not return the whole graph"
        );
    }

    #[test]
    fn downstream_of_terminates_on_cycles() {
        // `derived_from` comes from external declarations and may contain cycles; collection must terminate (no stack overflow / infinite loop).
        let mut graph = ArtifactGraph::default();
        graph.insert(node("a", &["b"]));
        graph.insert(node("b", &["a"]));

        let downstream: Vec<&str> = graph
            .downstream_of("a")
            .iter()
            .map(|n| n.artifact_id.as_str())
            .collect();
        assert!(
            downstream.contains(&"b"),
            "The other node in the cycle must be collected: {downstream:?}"
        );
        assert_eq!(
            downstream.iter().filter(|id| **id == "b").count(),
            1,
            "The same node must not appear twice: {downstream:?}"
        );
    }
}
