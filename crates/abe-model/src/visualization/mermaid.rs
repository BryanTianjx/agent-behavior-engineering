//! Mermaid 可视化后端。
//!
//! Mermaid 是**轻量级派生视图**，不是事实来源：ABE 的权威行为语义始终是
//! Canonical IR，原生格式（MSC / SDL / BPMN）由各自的 `ModelBackend` 产出。
//!
//! Mermaid 的表达能力有限（不支持完整 MSC 构造、SDL 过程语义、BPMN 补偿等），
//! 因此本后端**必须**在 `known_semantic_losses` 中声明这些损失，
//! 渲染结果**不得**被当作通过验证的模型证据。

use abe_core::{FeatureSet, StableId};
use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode};
use abe_ir::CanonicalIrPackage;

use crate::artifact::{ModelArtifact, ModelArtifactKind};
use crate::visualization::{ViewKind, VisualizationBackend, VisualizationDescriptor};

/// Mermaid 可视化后端。
#[derive(Clone, Debug, Default)]
pub struct MermaidBackend;

impl MermaidBackend {
    /// 构造后端。
    pub fn new() -> Self {
        Self
    }

    fn descriptor_inner(&self) -> VisualizationDescriptor {
        VisualizationDescriptor {
            visualization_id: "mermaid".to_string(),
            visualization_version: env!("CARGO_PKG_VERSION").to_string(),
            supported_views: vec![ViewKind::Sequence, ViewKind::State, ViewKind::Flowchart],
            supported_ir_features: FeatureSet::from_iter_str([
                "states",
                "transitions",
                "messages",
                "interactions",
                "workflows",
                "actions",
            ]),
            known_semantic_losses: vec![
                "MSC loop / alt / par / opt constructs are not representable".to_string(),
                "SDL process and signal semantics are not representable".to_string(),
                "BPMN compensation, timer events and message flows are not representable"
                    .to_string(),
                "guards are rendered as labels only and are not evaluated".to_string(),
            ],
            file_extension: "mmd".to_string(),
            is_derived_view: true,
        }
    }

    fn render_sequence(&self, ir: &CanonicalIrPackage) -> String {
        let mut out = String::from("sequenceDiagram\n");
        for actor in &ir.actors {
            out.push_str(&format!(
                "    participant {} as {}\n",
                actor.actor_id, actor.display_name
            ));
        }
        if ir.actors.is_empty() {
            out.push_str("    participant agent as agent\n");
        }
        for message in &ir.messages {
            out.push_str(&format!(
                "    {}->>{}: {}\n",
                message.sender_ref, message.receiver_ref, message.name
            ));
        }
        out
    }

    fn render_state(&self, ir: &CanonicalIrPackage) -> String {
        let mut out = String::from("stateDiagram-v2\n");
        for state in &ir.states {
            if matches!(state.kind, abe_domain::StateKind::Initial) {
                out.push_str(&format!("    [*] --> {}\n", state.state_id));
            }
            if state.kind.is_terminal() {
                out.push_str(&format!("    {} --> [*]\n", state.state_id));
            }
        }
        for transition in &ir.transitions {
            let label = match &transition.guard {
                Some(guard) => format!("{} [{}]", transition.trigger.name(), guard.as_str()),
                None => transition.trigger.name().to_string(),
            };
            out.push_str(&format!(
                "    {} --> {}: {}\n",
                transition.source_state, transition.target_state, label
            ));
        }
        out
    }

    fn render_flowchart(&self, ir: &CanonicalIrPackage) -> String {
        let mut out = String::from("flowchart TD\n");
        for action in &ir.actions {
            out.push_str(&format!("    {}[{}]\n", action.action_id, action.name));
        }
        for workflow in &ir.workflows {
            for action_ref in &workflow.action_refs {
                out.push_str(&format!("    {} --> {}\n", action_ref, action_ref));
            }
        }
        // 状态转换作为流程边
        for transition in &ir.transitions {
            out.push_str(&format!(
                "    {}({}) --> {}({})\n",
                transition.source_state,
                transition.trigger.name(),
                transition.target_state,
                transition.trigger.name()
            ));
        }
        out
    }
}

impl VisualizationBackend for MermaidBackend {
    fn descriptor(&self) -> VisualizationDescriptor {
        self.descriptor_inner()
    }

    fn render(
        &self,
        ir: &CanonicalIrPackage,
        view: ViewKind,
    ) -> Result<ModelArtifact, Vec<Diagnostic>> {
        let descriptor = self.descriptor_inner();
        if !descriptor.supported_views.contains(&view) {
            return Err(vec![Diagnostic::error(
                DiagnosticCode::new(DiagnosticCategory::Mapping, 20),
                format!(
                    "the mermaid backend does not support the `{}` view",
                    view.as_str()
                ),
            )
            .remediation("use a backend that declares support for this view")
            .build()]);
        }

        let content = match view {
            ViewKind::Sequence => self.render_sequence(ir),
            ViewKind::State => self.render_state(ir),
            ViewKind::Flowchart => self.render_flowchart(ir),
        };

        let artifact_id =
            StableId::new(format!("artifact:mermaid:{}", view.as_str())).map_err(|e| {
                vec![Diagnostic::error(
                    DiagnosticCode::new(DiagnosticCategory::Mapping, 21),
                    format!("invalid artifact id: {e}"),
                )
                .build()]
            })?;

        Ok(ModelArtifact::new(
            artifact_id,
            ModelArtifactKind::Mermaid,
            "mermaid",
            env!("CARGO_PKG_VERSION"),
            content,
            ir.digest(),
            "0.1.0",
        ))
    }
}
