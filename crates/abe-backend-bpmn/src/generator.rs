//! BPMN 2.0 XML 子集生成器。
//!
//! 生成物的形态（`abe` 命名空间是本 Backend 的扩展，不属于 BPMN 标准）：
//!
//! - 每个 IR 状态一个流程节点：`<startEvent>`（`INITIAL`）、`<endEvent>`
//!   （三种终态）、`<intermediateCatchEvent>`（`NORMAL` / `WAITING`），
//!   节点标识 `State_<id>`，`<abe:irElementRef kind="state" id stateKind>` 记录
//!   IR 状态标识与种类；
//! - 每个 IR 动作一个 `<task>`（活动目录），`<abe:irElementRef kind="action" id>`；
//! - 每个 IR 转换一条 `<sequenceFlow>`（**全部**转换，不只工作流声明过的），
//!   端点就是源 / 目标状态的流程节点，`name` 承载触发事件，
//!   `<abe:irTransition id sourceState targetState actionRefs>` 记录转换标识、
//!   IR 状态端点与动作引用，守卫用标准 `<conditionExpression>` 承载。
//!
//! 因此「顺序流图」等于 IR 的状态转换图，而不是由动作先后启发式推导出来的
//! 近似图（ABE-CV-02-FU 缺口 8 / 9 / 10）。

use abe_core::{FeatureSet, StableId};
use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode};
use abe_domain::StateKind;
use abe_ir::CanonicalIrPackage;
use abe_model::{
    BackendCapability, BackendDescriptor, BackendOptions, CapabilityReport, GeneratedArtifact,
    ModelBackend, ModelDocument, ParseOptions, ValidationReport,
};

use crate::parser::parse_bpmn;

/// 本 Backend 冻结支持的 BPMN 子集版本。
pub const BPMN_SUBSET_VERSION: &str = "0.1.0";

/// 状态流程节点的标识前缀（解析器据此回退到「端点即状态」）。
pub const STATE_NODE_PREFIX: &str = "State_";

/// BPMN Backend。
#[derive(Clone, Debug, Default)]
pub struct BpmnBackend;

impl BpmnBackend {
    /// 构造 Backend。
    pub fn new() -> Self {
        Self
    }

    fn descriptor_inner(&self) -> BackendDescriptor {
        BackendDescriptor {
            backend_id: "bpmn".to_string(),
            backend_version: env!("CARGO_PKG_VERSION").to_string(),
            supported_language_version: BPMN_SUBSET_VERSION.to_string(),
            // 状态以流程节点承载、转换以顺序流承载，因此 `states` 也在支持特性内。
            //
            // `workflows` 的口径（QA-R2-004）：本 Backend 把 IR **全部**转换投影为
            // 顺序流（不按工作流过滤），所以「工作流引用的转换」不会丢失；但
            // `workflows[]` 自身的分组成员关系（工作流标识 / 名称 / `action_refs` /
            // `transition_refs` 分组）在生成物与 `ModelAst` 中都没有承载，故必须
            // 在 `known_semantic_losses` 中逐字声明，不能只声明 action ordering。
            supported_ir_features: FeatureSet::from_iter_str([
                "states",
                "workflows",
                "actions",
                "transitions",
            ]),
            unsupported_features: FeatureSet::from_iter_str(["timing", "htn", "dmn"]),
            mapping_types: vec!["projection".to_string()],
            capabilities: vec![
                BackendCapability::Generate,
                BackendCapability::Parse,
                BackendCapability::RoundTrip,
            ],
            external_tool: None,
            external_tool_version: None,
            execution_mode: "in_process".to_string(),
            resource_limits: "input limited to 8 MiB and nesting depth 32".to_string(),
            supports_diagnostic_locations: true,
            determinism: "deterministic".to_string(),
            known_semantic_losses: vec![
                // 转换的守卫与动作引用由扩展元素承载，但「动作先后」不是 BPMN
                // 顺序流表达的内容：task 是活动目录，不按工作流排序（缺口 9 / 10 的
                // 剩余部分，显式声明）。
                "BPMN tasks are not wired by sequence flows: IR workflow action ordering is not represented"
                    .to_string(),
                // QA-R2-004：`workflows` 仍声明为支持特性（全部转换都投影），但工作流
                // 分组成员关系在生成物与 `ModelAst`（只有 states / transitions /
                // messages / participants）中都没有承载，必须逐字声明。
                "IR workflow membership (`workflows[].transition_refs`) is not represented in the BPMN subset"
                    .to_string(),
                "compensation and timer events are out of subset scope".to_string(),
            ],
        }
    }
}

impl ModelBackend for BpmnBackend {
    fn descriptor(&self) -> BackendDescriptor {
        self.descriptor_inner()
    }

    fn check_capabilities(&self, ir: &CanonicalIrPackage) -> CapabilityReport {
        let descriptor = self.descriptor_inner();
        let mut used = FeatureSet::new();
        if !ir.workflows.is_empty() {
            used.insert("workflows");
        }
        if !ir.actions.is_empty() {
            used.insert("actions");
        }
        if !ir.states.is_empty() {
            used.insert("states");
        }
        if !ir.transitions.is_empty() {
            used.insert("transitions");
        }
        let missing = descriptor.supported_ir_features.missing_from(&used);
        let mut diagnostics = Vec::new();
        for feature in &missing {
            diagnostics.push(
                Diagnostic::warning(
                    DiagnosticCode::new(DiagnosticCategory::Mapping, 1),
                    format!("BPMN backend does not support IR feature `{feature}`"),
                )
                .build(),
            );
        }
        CapabilityReport {
            supported: missing.is_empty(),
            missing_features: missing.into_iter().map(String::from).collect(),
            diagnostics,
        }
    }

    fn generate(
        &self,
        ir: &CanonicalIrPackage,
        options: &BackendOptions,
    ) -> Result<GeneratedArtifact, Vec<Diagnostic>> {
        let diagnostics: Vec<abe_diagnostics::Diagnostic> = Vec::new();
        let mut xml = String::new();
        xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        xml.push_str(&format!(
            "<!-- BPMN generated by abe-backend-bpmn/{} subset {} -->\n",
            env!("CARGO_PKG_VERSION"),
            BPMN_SUBSET_VERSION
        ));
        // 必须声明 abe 命名空间，否则 <abe:irElementRef> 不是合法 XML
        xml.push_str("<definitions xmlns=\"http://www.omg.org/spec/BPMN/20100524/MODEL\" ");
        xml.push_str("xmlns:abe=\"https://abe.dev/bpmn/extension\" ");
        xml.push_str(&format!(
            "id=\"Definitions_{}\" targetNamespace=\"https://abe.dev/bpmn\">\n",
            ir.project_id.local_part()
        ));
        xml.push_str("  <process id=\"Process_ABE\" isExecutable=\"false\">\n");

        // 状态节点：每个 IR 状态一个流程节点，顺序流端点无须推导。
        for state in &ir.states {
            let element = match state.kind {
                StateKind::Initial => "startEvent",
                StateKind::TerminalSuccess
                | StateKind::TerminalFailure
                | StateKind::TerminalCancelled => "endEvent",
                StateKind::Normal | StateKind::Waiting => "intermediateCatchEvent",
            };
            xml.push_str(&format!(
                "    <{element} id=\"{}{}\" name=\"{}\">\n",
                STATE_NODE_PREFIX,
                state.state_id,
                escape_xml(&state.name)
            ));
            xml.push_str(&format!(
                "      <extensionElements><abe:irElementRef kind=\"state\" id=\"{}\" stateKind=\"{}\"/></extensionElements>\n",
                state.state_id,
                state_kind_token(state.kind)
            ));
            xml.push_str(&format!("    </{element}>\n"));
        }

        // 活动节点：每个动作一个 task（活动目录，不按工作流排序）。
        for action in &ir.actions {
            xml.push_str(&format!(
                "    <task id=\"Task_{}\" name=\"{}\">\n",
                action.action_id,
                escape_xml(&action.name)
            ));
            xml.push_str(&format!(
                "      <extensionElements><abe:irElementRef kind=\"action\" id=\"{}\"/></extensionElements>\n",
                action.action_id
            ));
            xml.push_str("    </task>\n");
        }

        // 顺序流：**全部** IR 转换（不按 `workflows[].transition_refs` 过滤），
        // 端点 = 源 / 目标状态的流程节点；语义内容放在 abe 扩展里。
        for (index, transition) in ir.transitions.iter().enumerate() {
            let action_refs: Vec<&str> = transition
                .action_refs
                .iter()
                .map(|action_ref| action_ref.id())
                .collect();
            let action_attr = if action_refs.is_empty() {
                String::new()
            } else {
                format!(" actionRefs=\"{}\"", escape_xml(&action_refs.join(",")))
            };

            xml.push_str(&format!(
                "    <sequenceFlow id=\"Flow_{}\" sourceRef=\"{prefix}{}\" targetRef=\"{prefix}{}\" name=\"{}\">\n",
                index + 1,
                transition.source_state,
                transition.target_state,
                escape_xml(transition.trigger.name()),
                prefix = STATE_NODE_PREFIX
            ));
            xml.push_str(&format!(
                "      <extensionElements><abe:irTransition id=\"{}\" sourceState=\"{}\" targetState=\"{}\"{action_attr}/></extensionElements>\n",
                transition.transition_id, transition.source_state, transition.target_state
            ));
            if let Some(guard) = &transition.guard {
                xml.push_str(&format!(
                    "      <conditionExpression>{}</conditionExpression>\n",
                    escape_xml(guard.as_str())
                ));
            }
            xml.push_str("    </sequenceFlow>\n");
        }

        xml.push_str("  </process>\n");
        xml.push_str("</definitions>\n");

        let target = options
            .target_name
            .clone()
            .unwrap_or_else(|| format!("{}.bpmn", ir.project_id.local_part()));

        let artifact = abe_model::ModelArtifact::new(
            StableId::new(format!("artifact:bpmn:{target}")).unwrap(),
            abe_model::ModelArtifactKind::Bpmn,
            "bpmn",
            env!("CARGO_PKG_VERSION"),
            xml,
            ir.digest(),
            "0.1.0",
        );

        Ok(GeneratedArtifact {
            artifact,
            diagnostics,
        })
    }

    fn parse(
        &self,
        input: &abe_model::ModelArtifact,
        _options: &ParseOptions,
    ) -> Result<ModelDocument, Vec<Diagnostic>> {
        parse_bpmn(&input.content)
    }

    fn validate(&self, model: &ModelDocument) -> Result<ValidationReport, Vec<Diagnostic>> {
        let mut diagnostics = Vec::new();
        if model.ast.messages.is_empty() {
            diagnostics.push(
                Diagnostic::warning(
                    DiagnosticCode::new(DiagnosticCategory::Mapping, 5),
                    "the BPMN document contains no parsed activity references".to_string(),
                )
                .build(),
            );
        }
        let passed = !diagnostics.iter().any(|d| d.is_blocking());
        Ok(ValidationReport {
            passed,
            diagnostics,
        })
    }
}

/// IR 状态种类 → 扩展属性的词表（与解析器对称）。
fn state_kind_token(kind: StateKind) -> &'static str {
    match kind {
        StateKind::Initial => "initial",
        StateKind::Normal => "normal",
        StateKind::Waiting => "waiting",
        StateKind::TerminalSuccess => "terminal_success",
        StateKind::TerminalFailure => "terminal_failure",
        StateKind::TerminalCancelled => "terminal_cancelled",
    }
}

/// XML 转义（属性值与文本节点共用）。
fn escape_xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}
