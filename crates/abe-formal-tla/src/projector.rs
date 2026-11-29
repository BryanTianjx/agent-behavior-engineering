//! TLA+ 投影。
//!
//! 投影必须声明被省略的语义维度（ABE-ARCH-001 §8 `Projection`），并给出
//! 状态变量、动作与不变量的**可追溯映射**（CV-007）：投影是 IR 的派生视图，
//! IR 永远是判据。投影产物只说明「送进工具的是什么」，不承载任何验证结论
//! （ABE-ENG-001 §8.3）。

use serde::{Deserialize, Serialize};

use abe_core::Digest;
use abe_ir::CanonicalIrPackage;
use abe_model::{Property, UNENCODED_MODEL_DISCLOSURE};

/// 投影显式省略的语义维度（必须随产物一起报告，不得隐式丢弃）。
pub const OMITTED_SEMANTICS: &[&str] = &[
    "message ordering and payload semantics",
    "guard evaluation semantics (guards are projected as opaque text)",
    "resource and capability authorisation",
    "time and timeout semantics",
    "environment behaviour outside the Canonical IR",
];

/// IR 状态到 TLA+ 状态值的映射。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TlaStateMapping {
    /// 映射回 IR 的元素引用，例如 `state:WAITING_TOOL`。
    pub ir_element_ref: String,
    /// IR 状态标识。
    pub state_id: String,
    /// 对应的 TLA+ 状态值。
    pub tla_value: String,
}

/// IR 转换到 TLA+ 动作的映射。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TlaActionMapping {
    /// 映射回 IR 的元素引用，例如 `transition:TR-004`。
    pub ir_element_ref: String,
    /// IR 转换标识。
    pub transition_id: String,
    /// 源状态。
    pub source_state: String,
    /// 目标状态。
    pub target_state: String,
    /// 转换触发的 IR 动作引用。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub action_refs: Vec<String>,
}

/// IR 不变量到 TLA+ 模块行的映射。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TlaInvariantMapping {
    /// 映射回 IR 的元素引用，例如 `transition:TR-004`。
    pub ir_element_ref: String,
    /// 声明该不变量的 IR 转换标识。
    pub transition_id: String,
    /// 不变量原文。
    pub invariant: String,
    /// 投影出的模块行（`module` 中必须包含该行的不变量文本）。
    pub projected_as: String,
}

/// TLA+ 投影结果。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TlaProjection {
    /// 投影标识。
    pub projection_id: String,
    /// TLA+ 模块内容。
    pub module: String,
    /// 投影使用的性质。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<Property>,
    /// 被省略的语义维度。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub omitted_semantics: Vec<String>,
    /// 状态变量映射（IR 状态 → TLA+ 状态值）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub state_variables: Vec<TlaStateMapping>,
    /// 动作映射（IR 转换 → TLA+ 动作）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<TlaActionMapping>,
    /// 不变量映射（IR 不变量 → 模块行）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub invariant_mappings: Vec<TlaInvariantMapping>,
    /// 性质与不变量体是否被编码为可判定的 TLA+ 谓词。
    ///
    /// 当前恒为 `false`：IR 的不变量是自然语言，投影只给出可追溯注释
    /// （[`UNENCODED_MODEL_DISCLOSURE`]）。调用方**不得**把工具报告的
    /// 「没有错误」当成性质成立。
    #[serde(default)]
    pub properties_encoded: bool,
    /// 投影输入摘要（Canonical IR 摘要）。
    pub input_digest: Digest,
}

impl TlaProjection {
    /// 投影内容摘要：实际喂给 TLC 的模块文本。
    pub fn model_digest(&self) -> Digest {
        Digest::of_str(&self.module)
    }
}

/// 把字符串转义为 TLA+ 字符串字面量内容。
fn tla_escape(raw: &str) -> String {
    raw.replace('\\', "\\\\").replace('"', "\\\"")
}

/// 把 IR 原文压成一行并中和注释结束符，避免破坏 `(* … *)` 块。
fn tla_comment_safe(raw: &str) -> String {
    raw.replace(['\n', '\r'], " ").replace("*)", "* )")
}

/// 投影标识对应的根模块名。
///
/// TLC / SANY 要求 `.tla` 的文件名 stem 与模块头里的 `---- MODULE <name> ----`
/// **完全一致**，否则以 `File name '<stem>' does not match the name '<module>' of
/// the top level module it contains.` 拒绝解析——也就是说，只要两者不一致，
/// 「工具装好就能验证」这条能力事实上不存在（QA-001）。
///
/// 因此模块名与落盘文件名由**同一个函数**产生：标识符只保留字母/数字/下划线，
/// 其余字符一律折成 `_`（TLA+ 标识符不允许 `-`、`:`、`.`），不以数字开头。
/// `TlcRunner::materialize` 还会核对模块头是否与它一致，不一致即失败关闭。
pub fn module_name(artifact_id: &str) -> String {
    let mut name: String = artifact_id
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    if name.is_empty() {
        name.push_str("ABehavior");
    }
    if name.starts_with(|ch: char| ch.is_ascii_digit()) {
        name.insert_str(0, "M_");
    }
    name
}

/// 从模块文本里读出根模块名（`---- MODULE <name> ----` 行）。
pub fn declared_module_name(module: &str) -> Option<&str> {
    module.lines().find_map(|line| {
        let name = line
            .trim()
            .strip_prefix("---- MODULE ")?
            .strip_suffix(" ----")?;
        (!name.is_empty()).then_some(name)
    })
}

/// 把 Canonical IR 投影为 TLA+ 模块。
pub fn project_to_tla(ir: &CanonicalIrPackage, properties: &[Property]) -> TlaProjection {
    let omitted: Vec<String> = OMITTED_SEMANTICS.iter().map(|s| (*s).to_string()).collect();

    let state_variables: Vec<TlaStateMapping> = ir
        .states
        .iter()
        .map(|state| TlaStateMapping {
            ir_element_ref: format!("state:{}", state.state_id),
            state_id: state.state_id.as_str().to_string(),
            tla_value: state.state_id.as_str().to_string(),
        })
        .collect();

    let actions: Vec<TlaActionMapping> = ir
        .transitions
        .iter()
        .map(|transition| TlaActionMapping {
            ir_element_ref: format!("transition:{}", transition.transition_id),
            transition_id: transition.transition_id.as_str().to_string(),
            source_state: transition.source_state.as_str().to_string(),
            target_state: transition.target_state.as_str().to_string(),
            action_refs: transition
                .action_refs
                .iter()
                .map(|action| action.to_string())
                .collect(),
        })
        .collect();

    let mut module = String::new();
    let projection_id = format!("tla:{}", ir.package_id.as_str());
    // 模块名与落盘文件名必须一致（TLC/SANY 硬要求，QA-001）：文件名由
    // `TlcRunner::materialize` 用同一个 `module_name()` 生成。
    let root_module = module_name(&projection_id);
    module.push_str(&format!("---- MODULE {root_module} ----\n"));
    module.push_str("EXTENDS Naturals, FiniteSets\n\n");

    module.push_str("(* Generated by abe-formal-tla from the Canonical IR.\n");
    module.push_str(&format!("   Source IR digest: {}\n", ir.digest().as_str()));
    module.push_str(&format!("   Projection: tla:{}\n", ir.package_id.as_str()));
    module.push_str("   Omitted semantics (declared, NOT modelled):\n");
    for dimension in &omitted {
        module.push_str(&format!("     - {dimension}\n"));
    }
    module.push_str("*)\n\n");

    module.push_str("States == {\n");
    for (index, mapping) in state_variables.iter().enumerate() {
        let separator = if index + 1 == state_variables.len() {
            ""
        } else {
            ","
        };
        module.push_str(&format!(
            "  \"{}\"{separator}\n",
            tla_escape(&mapping.tla_value)
        ));
    }
    module.push_str("}\n\n");

    module.push_str("Actions == {\n");
    for (index, mapping) in actions.iter().enumerate() {
        let separator = if index + 1 == actions.len() { "" } else { "," };
        module.push_str(&format!(
            "  \"{}\"{separator}\n",
            tla_escape(&mapping.transition_id)
        ));
    }
    module.push_str("}\n\n");

    module.push_str("StateVariableMap == [\n");
    for (index, mapping) in state_variables.iter().enumerate() {
        let separator = if index + 1 == state_variables.len() {
            ""
        } else {
            ","
        };
        module.push_str(&format!(
            "  \"{}\" |-> \"{}\"{separator}\n",
            tla_escape(&mapping.state_id),
            tla_escape(&mapping.tla_value)
        ));
    }
    module.push_str("]\n\n");

    module.push_str("ActionMap == [\n");
    for (index, mapping) in actions.iter().enumerate() {
        let separator = if index + 1 == actions.len() { "" } else { "," };
        let ir_actions = mapping
            .action_refs
            .iter()
            .map(|action| format!("\"{}\"", tla_escape(action)))
            .collect::<Vec<_>>()
            .join(", ");
        module.push_str(&format!(
            "  \"{}\" |-> [from |-> \"{}\", to |-> \"{}\", ir_actions |-> {{{}}}]{separator}\n",
            tla_escape(&mapping.transition_id),
            tla_escape(&mapping.source_state),
            tla_escape(&mapping.target_state),
            ir_actions
        ));
    }
    module.push_str("]\n\n");

    // 不变量：IR 是判据；投影必须让每条不变量可逐字追溯（CV-007）。
    //
    // IR 里的不变量是自然语言/受控文本，无法机械转写为可判定谓词。
    // 伪造 `Invariant_X == TRUE`（或任何恒真定义）会制造「名字存在 =
    // 已被检查」的假象：一旦它被写进 `.cfg` 的 `INVARIANT` 列表，TLC 会
    // 检查一个恒真谓词并报告「没有错误」（ABE-ENG-001 §8.3）。
    // 因此这里只保留**注释**形式的可追溯原文，不生成任何 TLA+ 定义，
    // 与之绑定的是 `properties_encoded == false`。
    let mut invariant_mappings = Vec::new();
    let mut invariant_lines = Vec::new();
    for transition in &ir.transitions {
        for (index, invariant) in transition.invariants.iter().enumerate() {
            let name = format!(
                "Invariant_{}_{}",
                transition
                    .transition_id
                    .as_str()
                    .replace(['-', ':', '.'], "_"),
                index + 1
            );
            let projected_as = format!(
                "invariant {name}: transition:{} #{}: {}",
                transition.transition_id,
                index + 1,
                tla_comment_safe(invariant)
            );
            invariant_lines.push(projected_as.clone());
            invariant_mappings.push(TlaInvariantMapping {
                ir_element_ref: format!("transition:{}", transition.transition_id),
                transition_id: transition.transition_id.as_str().to_string(),
                invariant: invariant.clone(),
                projected_as,
            });
        }
    }

    let property_lines: Vec<String> = properties
        .iter()
        .map(|property| {
            format!(
                "property {} [{}]: {}",
                property.name,
                property.property_type.as_deref().unwrap_or("unspecified"),
                tla_comment_safe(&property.expression)
            )
        })
        .collect();

    if !invariant_lines.is_empty() || !property_lines.is_empty() {
        module.push_str("(* ===== Unencoded obligations (declared, NOT evaluated) =====\n");
        module.push_str(&format!("   {UNENCODED_MODEL_DISCLOSURE}\n"));
        module.push_str(
            "   The Canonical IR states invariants and properties as opaque text, so this module\n",
        );
        module.push_str(
            "   defines no TLA+ predicate for them: the generated `.cfg` carries no `INVARIANT`\n",
        );
        module.push_str(
            "   entry, and its `SPECIFICATION Spec` names only the structural `Spec` operator\n",
        );
        module.push_str(
            "   (`Init /\\ [][Next]_vars`) rather than any obligation. The lines below are inert\n",
        );
        module.push_str("   comments kept for traceability; they are NOT definitions.\n");
        for line in invariant_lines.iter().chain(property_lines.iter()) {
            module.push_str(&format!("   {line}\n"));
        }
        module.push_str("   ===== *)\n\n");
    }

    module.push_str("VARIABLE state\n");
    module.push_str("vars == <<state>>\n");
    module.push_str("Init == state \\in States\n");
    module.push_str("Next == \\E a \\in Actions: state' \\in States\n");
    // `SPECIFICATION Spec` 是 TLC 配置里的标准入口；模块必须真的定义 `Spec`，
    // 否则「配置与代码对齐」之后工具仍会因为未知算子而失败（QA-002）。
    module.push_str("Spec == Init /\\ [][Next]_vars\n\n");

    module.push_str("====\n");

    TlaProjection {
        projection_id,
        module,
        properties: properties.to_vec(),
        omitted_semantics: omitted,
        state_variables,
        actions,
        invariant_mappings,
        properties_encoded: false,
        input_digest: ir.digest(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_handles_backslash_and_quote() {
        assert_eq!(tla_escape("a\\b\"c"), "a\\\\b\\\"c");
    }
}
