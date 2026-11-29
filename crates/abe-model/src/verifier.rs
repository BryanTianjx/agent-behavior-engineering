//! Verifier 插件接口契约（ABE-ENG-001 §8.3）。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use abe_core::{Digest, FeatureSet};
use abe_diagnostics::Diagnostic;
use abe_ir::CanonicalIrPackage;

/// 反例归档格式版本。
///
/// 归档是**可复现证据**：同一输入两次归档必须给出相同内容与摘要
/// （ABE-ENG-001 §8.3、§12.4 POC-013）。
pub const COUNTEREXAMPLE_SCHEMA: &str = "abe.counterexample/v1";

/// 投影语义完备性声明：性质与不变量体**未被检查**时必须随报告披露。
///
/// 投影把 Canonical IR 的状态机骨架交给外部工具，但不变量与性质在 IR 里是
/// 自然语言/受控文本，无法机械转写为可判定谓词。此时模型是
/// **可追溯骨架**（traceability skeleton），不是可检查的规格：
/// 工具报告「没有错误」不构成任何性质成立的证据
/// （ABE-ENG-001 §8.3「不得把模型生成成功当作模型验证通过」）。
///
/// 该句是单一事实来源：投影产物、`model_boundary`、`assumptions`、
/// `abe verify` 输出与测试都引用它，避免各处措辞漂移。
pub const UNENCODED_MODEL_DISCLOSURE: &str = "property and invariant bodies are not evaluated; the projected model is a traceability skeleton, not a checkable specification";

/// 形式化性质。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Property {
    /// 性质标识。
    pub property_id: String,
    /// 性质名称。
    pub name: String,
    /// 性质表达（受控文本）。
    pub expression: String,
    /// 性质类别。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub property_type: Option<String>,
}

/// 验证资源限制。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerificationLimits {
    /// 超时秒数。
    pub timeout_seconds: u64,
    /// 内存上限（MB）。
    pub memory_limit_mb: Option<u64>,
    /// 状态空间上限。
    pub max_states: Option<u64>,
}

impl Default for VerificationLimits {
    fn default() -> Self {
        Self {
            timeout_seconds: 60,
            memory_limit_mb: Some(2048),
            max_states: None,
        }
    }
}

/// 验证结论。
///
/// `Unknown` / `Timeout` **不得**映射为通过（ABE-ENG-001 §8.3）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum VerificationOutcome {
    /// 已证明通过。
    Verified,
    /// 发现反例。
    CounterexampleFound,
    /// 结论未知。
    Unknown,
    /// 超时。
    Timeout,
    /// 工具错误。
    ToolError,
    /// 不支持。
    Unsupported,
}

impl VerificationOutcome {
    /// 是否为“通过”。**只有** `Verified` 才是通过。
    pub fn is_verified(&self) -> bool {
        matches!(self, VerificationOutcome::Verified)
    }
}

/// 形式化产物（投影后的模型 + 工具输入摘要）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormalArtifact {
    /// 产物标识。
    pub artifact_id: String,
    /// 产生该投影的 Verifier。
    pub verifier_id: String,
    /// 工具输入内容。
    pub content: String,
    /// 投影的来源 IR 摘要。
    ///
    /// 「实际喂给工具的文本」的摘要记录在 `VerificationReport.input_digest`：
    /// 两者分开，才能区分「IR 变了」与「投影变了」（ABE-ENG-001 §8.3）。
    pub input_digest: Digest,
    /// 使用的性质。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<Property>,
    /// 投影显式声明的被省略语义维度。
    ///
    /// 被省略的维度**必须**随产物一起报告（ABE-ARCH-001 §8 `Projection`），
    /// 不得隐式丢弃，也不得在报告里暗示这些维度已被证明。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub omitted_semantics: Vec<String>,
    /// 性质与不变量体是否真的被编码为可判定公式（TLA+ 谓词 / Alloy `assert`）。
    ///
    /// `false` 表示投影只保留可追溯原文，工具不检查任何性质体：此时模型是
    /// 可追溯骨架（[`UNENCODED_MODEL_DISCLOSURE`]），工具报告的
    /// 「没有错误」**不得**映射为 `Verified`。
    ///
    /// 缺失时按 `false` 反序列化：旧报告不声称编码，fail-closed。
    #[serde(default)]
    pub properties_encoded: bool,
}

/// 反例轨迹中的单个状态。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CounterExampleStep {
    /// 步号（从 1 开始）。
    pub step: usize,
    /// 该步的变量赋值。使用 `BTreeMap` 保证序列化顺序稳定。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub assignments: BTreeMap<String, String>,
}

/// 归一化后的反例轨迹。
///
/// 反例是**证据**，不是「模型生成成功」的副产物：只有外部工具真的报告了
/// 反例才会构造本类型（ABE-ENG-001 §8.3）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CounterExample {
    /// 归档格式版本（[`COUNTEREXAMPLE_SCHEMA`]）。
    pub schema: String,
    /// 被违反的性质。
    pub property_id: String,
    /// 报告反例的 Verifier。
    pub verifier_id: String,
    /// 报告反例的工具版本。
    pub tool_version: String,
    /// 一句话说明（违反的不变量 / 找到的实例）。
    pub summary: String,
    /// 归一化轨迹。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trace: Vec<CounterExampleStep>,
    /// 无法归一化但必须保留的补充说明（例如工具原文要点）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

impl CounterExample {
    /// 构造反例归档。
    pub fn new(
        property_id: impl Into<String>,
        verifier_id: impl Into<String>,
        tool_version: impl Into<String>,
        summary: impl Into<String>,
    ) -> Self {
        Self {
            schema: COUNTEREXAMPLE_SCHEMA.to_string(),
            property_id: property_id.into(),
            verifier_id: verifier_id.into(),
            tool_version: tool_version.into(),
            summary: summary.into(),
            trace: Vec::new(),
            notes: Vec::new(),
        }
    }

    /// 追加一步状态。
    pub fn push_step(&mut self, assignments: impl IntoIterator<Item = (String, String)>) {
        let step = self.trace.len() + 1;
        self.trace.push(CounterExampleStep {
            step,
            assignments: assignments.into_iter().collect(),
        });
    }

    /// 规范化 JSON（字段顺序与变量顺序固定，两次归档必然相同）。
    ///
    /// 结构字段化后 `serde_json` 的字段顺序由结构体声明顺序决定；
    /// 赋值用 `BTreeMap`，因此不存在哈希顺序抖动。
    pub fn canonical_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// 反例内容摘要（对规范化 JSON 计算）。
    pub fn digest(&self) -> Digest {
        Digest::of_str(&self.canonical_json())
    }

    /// 人类可读的确定性文本（写入 `VerificationReport.counterexample`）。
    ///
    /// 只由归一化后的轨迹构成，**不含**工具输出里的耗时/进度行，
    /// 因此同一输入两次运行得到相同文本与相同摘要。
    pub fn render(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "counterexample for `{}` ({} {}, tool {}): {}\n",
            self.property_id, self.verifier_id, self.schema, self.tool_version, self.summary
        ));
        for step in &self.trace {
            out.push_str(&format!("  step {}:", step.step));
            if step.assignments.is_empty() {
                out.push_str(" (no assignments)");
            }
            for (variable, value) in &step.assignments {
                out.push_str(&format!(" {variable} = {value};"));
            }
            out.push('\n');
        }
        for note in &self.notes {
            out.push_str(&format!("  note: {note}\n"));
        }
        out
    }
}

/// 验证报告。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerificationReport {
    /// 性质标识。
    pub property_id: String,
    /// 结论。
    pub outcome: VerificationOutcome,
    /// 反例轨迹（如有）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counterexample: Option<String>,
    /// 假设声明：验证结论必须绑定假设和模型边界（ABE-ENG-001 §1.3）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assumptions: Vec<String>,
    /// 模型边界说明。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_boundary: Option<String>,
    /// 使用的工具版本。
    pub tool_version: String,
    /// 模型输入摘要：实际喂给外部工具的投影内容摘要。
    ///
    /// 「模型生成成功」不等于「模型验证通过」；本字段只证明
    /// **被检查的输入是什么**，不承载结论（ABE-ENG-001 §8.3）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_digest: Option<Digest>,
    /// 生成该模型的 Canonical IR 摘要。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ir_digest: Option<Digest>,
    /// 本次验证实际使用的资源限制（超时 / 内存 / 状态空间）。
    #[serde(default)]
    pub resource_limits: VerificationLimits,
    /// 投影显式声明的被省略语义维度（随报告一起披露）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub omitted_semantics: Vec<String>,
    /// 性质与不变量体是否真的被工具检查（见 [`FormalArtifact::properties_encoded`]）。
    ///
    /// `false` 时报告自述「仅为可追溯骨架」：`outcome` 永远不可能是
    /// `Verified`，因为没有任何性质体被求值（[`UNENCODED_MODEL_DISCLOSURE`]）。
    #[serde(default)]
    pub properties_encoded: bool,
    /// 诊断。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
}

impl VerificationReport {
    /// 是否判定为通过。
    pub fn is_verified(&self) -> bool {
        self.outcome.is_verified()
    }

    /// 报告内容摘要（用于「同一输入两次校验结果一致」的可复现性断言）。
    ///
    /// 只覆盖结构字段；`serde_json` 对结构体按声明顺序输出、对 `BTreeMap`
    /// 按 key 排序，因此摘要稳定。
    pub fn report_digest(&self) -> Digest {
        Digest::of_str(&serde_json::to_string(self).unwrap_or_default())
    }

    /// 报告是否具备完整可复现证据（工具版本、输入摘要、假设、模型边界、资源限制）。
    ///
    /// 缺证据时返回 `false`：不得判定完整符合（ABE-ENG-001 §8.3）。
    pub fn has_reproducible_evidence(&self) -> bool {
        !self.tool_version.trim().is_empty()
            && self.input_digest.is_some()
            && !self.assumptions.is_empty()
            && self
                .model_boundary
                .as_deref()
                .is_some_and(|boundary| !boundary.trim().is_empty())
            && self.resource_limits.timeout_seconds > 0
    }
}

/// Verifier 描述符。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifierDescriptor {
    /// Verifier 标识。
    pub verifier_id: String,
    /// Verifier 版本。
    pub verifier_version: String,
    /// 支持的性质类型。
    pub supported_property_types: FeatureSet,
    /// 外部工具名称。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_tool: Option<String>,
    /// 外部工具版本。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_tool_version: Option<String>,
    /// 资源限制。
    pub resource_limits: VerificationLimits,
    /// 隔离方式。
    pub isolation: String,
}

/// Verifier 插件接口。
pub trait FormalVerifier: Send + Sync {
    /// 返回描述符。
    fn descriptor(&self) -> VerifierDescriptor;

    /// 把 IR 与性质投影为形式化产物。
    fn project(
        &self,
        ir: &CanonicalIrPackage,
        properties: &[Property],
    ) -> Result<FormalArtifact, Vec<Diagnostic>>;

    /// 执行验证。
    fn verify(
        &self,
        artifact: &FormalArtifact,
        limits: &VerificationLimits,
    ) -> Result<Vec<VerificationReport>, Vec<Diagnostic>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counterexample() -> CounterExample {
        let mut example = CounterExample::new("I2", "tla", "1.7.4", "invariant violated");
        example.push_step([
            ("state".to_string(), "\"CREATED\"".to_string()),
            ("attempt".to_string(), "0".to_string()),
        ]);
        example.push_step([("state".to_string(), "\"READY\"".to_string())]);
        example
    }

    fn report(outcome: VerificationOutcome) -> VerificationReport {
        VerificationReport {
            property_id: "I2".to_string(),
            outcome,
            counterexample: None,
            assumptions: vec!["only projected IR semantics are modelled".to_string()],
            model_boundary: Some("guards are opaque".to_string()),
            tool_version: "1.7.4".to_string(),
            input_digest: Some(Digest::of_str("module")),
            source_ir_digest: Some(Digest::of_str("ir")),
            resource_limits: VerificationLimits::default(),
            omitted_semantics: vec!["message ordering".to_string()],
            properties_encoded: false,
            diagnostics: Vec::new(),
        }
    }

    #[test]
    fn counterexample_render_and_digest_are_deterministic() {
        let first = counterexample();
        let second = counterexample();
        assert_eq!(first.canonical_json(), second.canonical_json());
        assert_eq!(first.digest(), second.digest());
        assert_eq!(first.render(), second.render());

        // 变量按名称排序，与插入顺序无关
        assert!(
            first.render().contains("step 2: state = \"READY\";"),
            "render must be readable, got: {}",
            first.render()
        );
        assert_eq!(first.schema, COUNTEREXAMPLE_SCHEMA);
    }

    #[test]
    fn report_digest_is_stable_for_the_same_input() {
        let first = report(VerificationOutcome::Unknown);
        let second = report(VerificationOutcome::Unknown);
        assert_eq!(first.report_digest(), second.report_digest());
        assert_ne!(
            first.report_digest(),
            report(VerificationOutcome::Verified).report_digest(),
            "the outcome must be part of the report digest"
        );
    }

    #[test]
    fn reproducible_evidence_requires_input_digest_assumptions_and_boundary() {
        assert!(report(VerificationOutcome::Unknown).has_reproducible_evidence());

        let mut missing_input = report(VerificationOutcome::Unknown);
        missing_input.input_digest = None;
        assert!(!missing_input.has_reproducible_evidence());

        let mut missing_assumptions = report(VerificationOutcome::Unknown);
        missing_assumptions.assumptions.clear();
        assert!(!missing_assumptions.has_reproducible_evidence());

        let mut blank_boundary = report(VerificationOutcome::Unknown);
        blank_boundary.model_boundary = Some("   ".to_string());
        assert!(!blank_boundary.has_reproducible_evidence());

        let mut no_timeout = report(VerificationOutcome::Unknown);
        no_timeout.resource_limits.timeout_seconds = 0;
        assert!(!no_timeout.has_reproducible_evidence());
    }

    #[test]
    fn only_verified_is_a_pass() {
        for outcome in [
            VerificationOutcome::CounterexampleFound,
            VerificationOutcome::Unknown,
            VerificationOutcome::Timeout,
            VerificationOutcome::ToolError,
            VerificationOutcome::Unsupported,
        ] {
            assert!(
                !report(outcome).is_verified(),
                "{outcome:?} must never be treated as a pass"
            );
        }
        assert!(report(VerificationOutcome::Verified).is_verified());
    }
}
