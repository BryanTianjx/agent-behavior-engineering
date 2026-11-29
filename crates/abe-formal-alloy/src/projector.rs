//! Alloy 关系模型投影。
//!
//! 与 TLA+ 投影同一立场：投影是 IR 的派生视图，被省略的语义维度必须显式
//! 声明（ABE-ARCH-001 §8），状态 / 转换 / 不变量必须可追溯（CV-007 的
//! 同构要求）。投影产物不承载任何「已验证」结论（ABE-ENG-001 §8.3）。

use serde::{Deserialize, Serialize};

use abe_core::Digest;
use abe_ir::CanonicalIrPackage;
use abe_model::{Property, UNENCODED_MODEL_DISCLOSURE};

/// 投影显式省略的语义维度（必须随产物一起报告，不得隐式丢弃）。
pub const OMITTED_SEMANTICS: &[&str] = &[
    "temporal behaviour and liveness",
    "guard evaluation semantics",
    "runtime authorisation and capability issuance",
    "property expressions beyond opaque text",
    "environment behaviour outside the Canonical IR",
];

/// IR 状态到 Alloy 原子的映射。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlloyStateMapping {
    /// 映射回 IR 的元素引用，例如 `state:WAITING_TOOL`。
    pub ir_element_ref: String,
    /// IR 状态标识。
    pub state_id: String,
    /// 对应的 Alloy 签名（`one sig` 原子）。
    pub alloy_sig: String,
}

/// IR 转换到 Alloy 关系事实的映射。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlloyActionMapping {
    /// 映射回 IR 的元素引用，例如 `transition:TR-004`。
    pub ir_element_ref: String,
    /// IR 转换标识。
    pub transition_id: String,
    /// 源状态原子。
    pub source_sig: String,
    /// 目标状态原子。
    pub target_sig: String,
    /// 对应的 Alloy 转换签名。
    pub alloy_sig: String,
    /// 转换触发的 IR 动作引用。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub action_refs: Vec<String>,
}

/// IR 不变量到 Alloy 模型行的映射。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlloyInvariantMapping {
    /// 映射回 IR 的元素引用，例如 `transition:TR-004`。
    pub ir_element_ref: String,
    /// 声明该不变量的 IR 转换标识。
    pub transition_id: String,
    /// 不变量原文。
    pub invariant: String,
    /// 投影出的模型行（`model` 中必须包含该行的不变量文本）。
    pub projected_as: String,
}

/// Alloy 投影结果。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlloyProjection {
    /// 投影标识。
    pub projection_id: String,
    /// Alloy 模型内容。
    pub model: String,
    /// 投影使用的性质。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<Property>,
    /// 被省略的语义维度。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub omitted_semantics: Vec<String>,
    /// 状态映射（IR 状态 → Alloy 原子）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub state_variables: Vec<AlloyStateMapping>,
    /// 转换映射（IR 转换 → Alloy 关系）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transitions: Vec<AlloyActionMapping>,
    /// 不变量映射（IR 不变量 → 模型行）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub invariant_mappings: Vec<AlloyInvariantMapping>,
    /// 性质与不变量体是否被编码为可判定的 Alloy `assert` + `check`。
    ///
    /// 当前恒为 `false`：IR 的不变量是自然语言，模型只保留可追溯注释
    /// （[`UNENCODED_MODEL_DISCLOSURE`]）。调用方**不得**把「未找到反例」
    /// 当成性质成立。
    #[serde(default)]
    pub properties_encoded: bool,
    /// 投影输入摘要（Canonical IR 摘要）。
    pub input_digest: Digest,
}

impl AlloyProjection {
    /// 投影内容摘要：实际喂给 Analyzer 的模型文本。
    pub fn model_digest(&self) -> Digest {
        Digest::of_str(&self.model)
    }
}

/// 把 IR 原文压成一行，避免一行注释被换行截断。
fn alloy_comment_safe(raw: &str) -> String {
    raw.replace(['\n', '\r'], " ")
}

/// Alloy 标识符只允许字母、数字与下划线。
fn alloy_ident(raw: &str) -> String {
    let mut ident: String = raw
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    if ident.is_empty() || ident.starts_with(|ch: char| ch.is_ascii_digit()) {
        ident.insert(0, 'S');
    }
    ident
}

/// 把 Canonical IR 投影为 Alloy 关系模型。
pub fn project_to_alloy(ir: &CanonicalIrPackage, properties: &[Property]) -> AlloyProjection {
    let omitted: Vec<String> = OMITTED_SEMANTICS.iter().map(|s| (*s).to_string()).collect();

    let state_variables: Vec<AlloyStateMapping> = ir
        .states
        .iter()
        .enumerate()
        .map(|(index, state)| AlloyStateMapping {
            ir_element_ref: format!("state:{}", state.state_id),
            state_id: state.state_id.as_str().to_string(),
            alloy_sig: format!("S{}_{}", index + 1, alloy_ident(state.state_id.as_str())),
        })
        .collect();

    let transitions: Vec<AlloyActionMapping> = ir
        .transitions
        .iter()
        .enumerate()
        .map(|(index, transition)| {
            // IR 校验保证源/目标状态存在；缺失时保留原文，投影不臆造状态。
            let source = state_variables
                .iter()
                .find(|mapping| mapping.state_id == transition.source_state.as_str())
                .map(|mapping| mapping.alloy_sig.clone())
                .unwrap_or_else(|| alloy_ident(transition.source_state.as_str()));
            let target = state_variables
                .iter()
                .find(|mapping| mapping.state_id == transition.target_state.as_str())
                .map(|mapping| mapping.alloy_sig.clone())
                .unwrap_or_else(|| alloy_ident(transition.target_state.as_str()));
            AlloyActionMapping {
                ir_element_ref: format!("transition:{}", transition.transition_id),
                transition_id: transition.transition_id.as_str().to_string(),
                source_sig: source,
                target_sig: target,
                alloy_sig: format!(
                    "T{}_{}",
                    index + 1,
                    alloy_ident(transition.transition_id.as_str())
                ),
                action_refs: transition
                    .action_refs
                    .iter()
                    .map(|action| action.to_string())
                    .collect(),
            }
        })
        .collect();

    let mut model = String::new();
    model.push_str("module abe_behavior\n");
    model.push_str("// Generated by abe-formal-alloy from the Canonical IR.\n");
    model.push_str(&format!("// Source IR digest: {}\n", ir.digest().as_str()));
    model.push_str(&format!(
        "// Projection: alloy:{}\n",
        ir.package_id.as_str()
    ));
    model.push_str("// Omitted semantics (declared, NOT modelled):\n");
    for dimension in &omitted {
        model.push_str(&format!("//   - {dimension}\n"));
    }
    model.push('\n');

    model.push_str("sig Actor {}\n");
    model.push_str("sig State {}\n");
    model.push_str("sig Action {}\n\n");

    model.push_str("sig Behavior {\n");
    model.push_str("  actors: set Actor,\n");
    model.push_str("  states: set State,\n");
    model.push_str("  actions: set Action\n");
    model.push_str("}\n\n");

    model.push_str("// State atoms (IR state -> Alloy atom)\n");
    for mapping in &state_variables {
        model.push_str(&format!(
            "one sig {} extends State {{}} // {}\n",
            mapping.alloy_sig, mapping.ir_element_ref
        ));
    }
    model.push('\n');

    model.push_str("sig Transition {\n");
    model.push_str("  from: one State,\n");
    model.push_str("  to: one State,\n");
    model.push_str("  triggers: set Action\n");
    model.push_str("}\n\n");

    for mapping in &transitions {
        model.push_str(&format!(
            "one sig {} extends Transition {{}} // {}\n",
            mapping.alloy_sig, mapping.ir_element_ref
        ));
    }
    model.push('\n');

    for mapping in &transitions {
        let wiring = format!(
            "{}.from = {} and {}.to = {}",
            mapping.alloy_sig, mapping.source_sig, mapping.alloy_sig, mapping.target_sig
        );
        model.push_str(&format!(
            "fact {}_wiring {{ {wiring} }}\n",
            mapping.alloy_sig
        ));
    }
    if !transitions.is_empty() {
        model.push('\n');
    }

    model.push_str("pred init[b: Behavior] {\n");
    model.push_str("  some b.states\n");
    model.push_str("}\n\n");

    // 不变量：IR 是判据；投影必须让每条不变量可逐字追溯。
    //
    // IR 里的不变量是自然语言/受控文本，无法机械转写为 Alloy 公式。
    // 只用注释承载原文：不生成 `assert` / `check`，因此「未找到反例」
    // 不构成任何不变量成立的证据（ABE-ENG-001 §8.3）。
    let mut invariant_mappings = Vec::new();
    let mut invariant_lines = Vec::new();
    for transition in &ir.transitions {
        for (index, invariant) in transition.invariants.iter().enumerate() {
            let projected_as = format!(
                "// invariant of transition:{} (#{}): {}",
                transition.transition_id,
                index + 1,
                alloy_comment_safe(invariant)
            );
            invariant_lines.push(projected_as.clone());
            invariant_mappings.push(AlloyInvariantMapping {
                ir_element_ref: format!("transition:{}", transition.transition_id),
                transition_id: transition.transition_id.as_str().to_string(),
                invariant: invariant.clone(),
                projected_as,
            });
        }
    }

    // 性质表达式不翻译为 Alloy 公式（见 omitted semantics）；
    // 这里只记录「要求检查什么」，不预设结论。
    let property_lines: Vec<String> = properties
        .iter()
        .map(|property| {
            format!(
                "// property {} [{}]: {}",
                property.name,
                property.property_type.as_deref().unwrap_or("unspecified"),
                alloy_comment_safe(&property.expression)
            )
        })
        .collect();

    if !invariant_lines.is_empty() || !property_lines.is_empty() {
        model.push_str("// ===== Unencoded obligations (declared, NOT evaluated) =====\n");
        model.push_str(&format!("// {UNENCODED_MODEL_DISCLOSURE}\n"));
        model.push_str(
            "// The Canonical IR states invariants and properties as opaque text, so this model\n",
        );
        model.push_str(
            "// defines no `assert` and runs no `check` for them. The lines below are inert\n",
        );
        model.push_str("// comments kept for traceability; they are NOT checks.\n");
        for line in invariant_lines.iter().chain(property_lines.iter()) {
            model.push_str(&format!("{line}\n"));
        }
        model.push('\n');
    }

    AlloyProjection {
        projection_id: format!("alloy:{}", ir.package_id.as_str()),
        model,
        properties: properties.to_vec(),
        omitted_semantics: omitted,
        state_variables,
        transitions,
        invariant_mappings,
        properties_encoded: false,
        input_digest: ir.digest(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_are_sanitized_and_never_empty() {
        assert_eq!(alloy_ident("TR-001"), "TR_001");
        assert_eq!(alloy_ident("9lives"), "S9lives");
        assert_eq!(alloy_ident(""), "S");
    }
}
