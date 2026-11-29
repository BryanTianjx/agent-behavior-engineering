//! 项目包与产物关系图。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use abe_core::{Digest, StableId};

use crate::manifest::ProjectManifest;

/// 产物图中的一个节点。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactNode {
    /// 产物标识。
    pub artifact_id: StableId,
    /// 产物类型。
    pub artifact_kind: String,
    /// 相对路径。
    pub relative_path: String,
    /// 内容摘要。
    pub digest: Digest,
    /// 来源产物标识。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub derived_from: Vec<StableId>,
}

/// 产物关系图。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactGraph {
    /// 节点。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub nodes: BTreeMap<String, ArtifactNode>,
}

impl ArtifactGraph {
    /// 插入节点。
    pub fn insert(&mut self, node: ArtifactNode) {
        self.nodes
            .insert(node.artifact_id.as_str().to_string(), node);
    }

    /// 查找节点。
    pub fn get(&self, artifact_id: &str) -> Option<&ArtifactNode> {
        self.nodes.get(artifact_id)
    }

    /// 从某产物出发，递归收集全部下游产物。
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

    /// 节点数量。
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
}

/// 项目包：manifest + 产物图。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectPackage {
    /// manifest。
    pub manifest: ProjectManifest,
    /// 产物图。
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
        assert_eq!(graph.len(), 1, "同一产物标识不得产生两个节点");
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
            "必须递归收集全部下游产物，且不得混入无关节点"
        );

        assert!(graph.downstream_of("report").is_empty(), "叶子产物没有下游");
        assert!(
            graph.downstream_of("missing").is_empty(),
            "未知产物不得返回全图"
        );
    }

    #[test]
    fn downstream_of_terminates_on_cycles() {
        // `derived_from` 来源于外部声明，可能成环；收集必须终止（不得栈溢出/死循环）。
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
            "环中的对方节点必须被收集：{downstream:?}"
        );
        assert_eq!(
            downstream.iter().filter(|id| **id == "b").count(),
            1,
            "同一节点不得重复出现：{downstream:?}"
        );
    }
}
