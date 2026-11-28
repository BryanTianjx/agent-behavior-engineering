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
