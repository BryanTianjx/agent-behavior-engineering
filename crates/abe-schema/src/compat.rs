//! Canonical IR Schema 兼容性比对与报告（ABE-GOV-02；ABE-ENG-001 §14、§15）。
//!
//! 本模块把两份 JSON Schema 展开成「字段路径 → 结构约束」表，再做集合差，
//! 产出**新增 / 删除 / 变更**三类清单，并按 ENG-001 §15 第三条与
//! 《版本兼容与迁移策略》§3.2 判定破坏性：
//!
//! - 删除 / 重命名字段 ⇒ 破坏；
//! - 字段类型变化 ⇒ 破坏；
//! - 收紧约束（新增必填、枚举收窄、`additionalProperties` false、
//!   pattern / format / 长度上下界收紧）⇒ 破坏；
//! - 新增**可选**字段、放宽约束、枚举放宽 ⇒ 兼容。
//!
//! 报告是**确定性**产物：不含时间戳、不含随机量，字段与属性均按路径排序；
//! 同一对 Schema 两次运行输出逐字节一致。基线必须由调用方给出可复现来源
//! （git 引用或仓库内文件），不接受随手放置的本地临时副本。

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use abe_core::{Digest, Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 机器可读报告的格式标识。解析时格式不符一律拒绝。
pub const REPORT_FORMAT: &str = "abe.ir-schema-compatibility/v1";

/// 参与比对的 JSON Schema 结构关键字。
///
/// `description` / `title` / `examples` 等纯文档字段**不**参与比对：
/// 它们不改变既有包能否通过结构校验，纳入清单只会淹没真正的结构差异。
const STRUCTURAL_KEYWORDS: &[&str] = &[
    "type",
    "enum",
    "const",
    "pattern",
    "format",
    "minLength",
    "maxLength",
    "minItems",
    "maxItems",
    "minimum",
    "maximum",
    "exclusiveMinimum",
    "exclusiveMaximum",
    "multipleOf",
    "uniqueItems",
    "additionalProperties",
];

/// 单个 Schema 的标识：报告里必须能看出「比的是哪两份 Schema」。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchemaRef {
    /// 来源标签（例如 `git:origin/main` 或仓库内路径）。
    pub label: String,
    /// `$id`（若声明）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema_id: Option<String>,
    /// `title`（若声明）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// 内容 SHA-256（十六进制小写）。
    pub digest: String,
    /// 字节数。
    pub bytes: usize,
}

/// 单个字段上的一条属性级差异。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttributeDelta {
    /// 结构关键字名（`required` 表示必填性变化）。
    pub attribute: String,
    /// 变更前取值；缺失为 `None`。
    pub before: Option<String>,
    /// 变更后取值；缺失为 `None`。
    pub after: Option<String>,
    /// 该条差异是否破坏兼容。
    pub breaking: bool,
    /// 人可读说明。
    pub summary: String,
}

/// 一个字段的新增 / 删除 / 变更项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldChange {
    /// 规范化字段路径，根为 `""`，属性形如
    /// `/properties/agent_definition/properties/kind`。
    pub path: String,
    /// 该项是否破坏兼容。
    pub breaking: bool,
    /// 人可读摘要。
    pub summary: String,
    /// 属性级差异；新增 / 删除项为空。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deltas: Vec<AttributeDelta>,
}

/// 兼容性差异报告（机器可读主体）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchemaDiff {
    /// 报告格式标识，恒为 [`REPORT_FORMAT`]。
    pub format: String,
    /// 基线 Schema 标识。
    pub baseline: SchemaRef,
    /// 当前 Schema 标识。
    pub current: SchemaRef,
    /// 新增字段清单（按路径排序）。
    pub added: Vec<FieldChange>,
    /// 删除字段清单（按路径排序）。
    pub removed: Vec<FieldChange>,
    /// 变更字段清单（按路径排序）。
    pub changed: Vec<FieldChange>,
    /// 是否存在破坏性变更。
    pub breaking: bool,
    /// 破坏性变更原因（排序去重）。
    pub breaking_reasons: Vec<String>,
}

/// 报告校验结论。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportVerification {
    /// 未通过项；空表示通过。
    pub problems: Vec<String>,
    /// 实际差异是否破坏兼容。
    pub breaking: bool,
    /// 实际新增字段数。
    pub added: usize,
    /// 实际删除字段数。
    pub removed: usize,
    /// 实际变更字段数。
    pub changed: usize,
}

impl ReportVerification {
    /// 是否通过。
    pub fn passed(&self) -> bool {
        self.problems.is_empty()
    }
}

/// 字段的比对元数据：必填性 + 结构关键字取值。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct FieldMeta {
    /// 是否出现在父对象的 `required` 列表里。
    required: bool,
    /// 结构关键字 → 规范化取值。
    attributes: BTreeMap<String, String>,
}

impl SchemaDiff {
    /// 比对两份 Schema 原文并产出报告。
    ///
    /// `baseline_label` / `current_label` 由调用方给出可复现来源标签
    /// （例如 `git:<sha>`、仓库相对路径），报告据此自证基线来源。
    pub fn compute(
        baseline_label: &str,
        baseline_raw: &str,
        current_label: &str,
        current_raw: &str,
    ) -> Result<Self> {
        let baseline_value = parse_schema(baseline_raw, baseline_label)?;
        let current_value = parse_schema(current_raw, current_label)?;

        let baseline = schema_ref(&baseline_value, baseline_raw, baseline_label);
        let current = schema_ref(&current_value, current_raw, current_label);

        let (added, removed, changed) = diff_maps(
            &flatten_schema(&baseline_value),
            &flatten_schema(&current_value),
        );

        let mut breaking_reasons: Vec<String> = added
            .iter()
            .chain(&removed)
            .chain(&changed)
            .filter(|change| change.breaking)
            .map(|change| format!("{}：{}", display_path(&change.path), change.summary))
            .collect();
        breaking_reasons.sort();
        breaking_reasons.dedup();

        Ok(Self {
            format: REPORT_FORMAT.to_string(),
            baseline,
            current,
            breaking: !breaking_reasons.is_empty(),
            breaking_reasons,
            added,
            removed,
            changed,
        })
    }

    /// 解析已提交的机器可读报告。
    pub fn from_json(raw: &str) -> Result<Self> {
        let diff: Self = serde_json::from_str(raw).map_err(|e| {
            Error::Serialization(format!("compatibility report is not valid JSON: {e}"))
        })?;
        if diff.format != REPORT_FORMAT {
            return Err(Error::Other(format!(
                "unsupported compatibility report format `{}` (expected `{REPORT_FORMAT}`)",
                diff.format
            )));
        }
        Ok(diff)
    }

    /// 序列化为机器可读报告（带尾随换行，便于逐字节对拍）。
    pub fn to_json(&self) -> Result<String> {
        let mut text = serde_json::to_string_pretty(self).map_err(|e| {
            Error::Serialization(format!("cannot serialize compatibility report: {e}"))
        })?;
        text.push('\n');
        Ok(text)
    }

    /// 是否没有任何结构差异。
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.changed.is_empty()
    }

    /// 三类清单的条目总数。
    pub fn total(&self) -> usize {
        self.added.len() + self.removed.len() + self.changed.len()
    }

    /// 渲染人可读报告（Markdown）。
    pub fn markdown(&self) -> String {
        let mut out = String::new();
        out.push_str("# Canonical IR Schema 兼容性报告\n\n");
        out.push_str(
            "> 本文件由 `abe schema compatibility-report` 生成，请勿手工编辑。\n\
             > 重新生成：`abe schema compatibility-report --baseline-ref <ref> \
             --current schemas/canonical-ir/v0.1/canonical-ir.schema.json \
             --json-out docs/specifications/ir-schema-compatibility-report.json \
             --markdown-out docs/specifications/ir-schema-compatibility-report.md`\n\n",
        );
        out.push_str("| 项 | 基线 | 当前 |\n| --- | --- | --- |\n");
        let _ = writeln!(
            out,
            "| 来源 | `{}` | `{}` |",
            self.baseline.label, self.current.label
        );
        let _ = writeln!(
            out,
            "| `$id` | `{}` | `{}` |",
            self.baseline.schema_id.as_deref().unwrap_or("—"),
            self.current.schema_id.as_deref().unwrap_or("—")
        );
        let _ = writeln!(
            out,
            "| SHA-256 | `{}` | `{}` |",
            self.baseline.digest, self.current.digest
        );
        let _ = writeln!(
            out,
            "| 字节数 | {} | {} |",
            self.baseline.bytes, self.current.bytes
        );
        out.push('\n');

        if self.is_empty() {
            out.push_str("## 结论：无结构差异\n\n两份 Schema 的结构约束逐项一致，无需迁移。\n\n");
        } else if self.breaking {
            let _ = writeln!(
                out,
                "## 结论：破坏性变更（{} 项中 {} 项破坏兼容）\n",
                self.total(),
                self.breaking_reasons.len()
            );
            out.push_str(
                "按《版本兼容与迁移策略》（ABE-POL-VER-001）§3.2，破坏性变更必须升 \
                 `schema_version` 主版本并提供迁移报告；发布门禁会因本报告失败。\n\n",
            );
            out.push_str("破坏性项：\n\n");
            for reason in &self.breaking_reasons {
                let _ = writeln!(out, "- {reason}");
            }
            out.push('\n');
        } else {
            let _ = writeln!(
                out,
                "## 结论：兼容变更（共 {} 项，无破坏性项）\n",
                self.total()
            );
        }

        push_table(&mut out, "新增字段", &self.added);
        push_table(&mut out, "删除字段", &self.removed);
        push_table(&mut out, "变更字段", &self.changed);
        out
    }

    /// 校验「已提交的报告」是否覆盖「本次实际差异」，并在破坏性变更时判定失败。
    ///
    /// `self` 是仓库里的报告，`actual` 是按当前基线重新算出的差异，
    /// `markdown` 是仓库里的人可读报告（可选，缺失时若确有差异即为问题）。
    pub fn verify(&self, actual: &SchemaDiff, markdown: Option<&str>) -> ReportVerification {
        let mut problems: Vec<String> = Vec::new();

        if actual.breaking {
            problems.push(format!(
                "破坏性变更必须失败：{}",
                actual.breaking_reasons.join("; ")
            ));
        }

        if actual.breaking != self.breaking {
            problems.push(format!(
                "报告结论（breaking={}）与实际差异（breaking={}）不一致",
                self.breaking, actual.breaking
            ));
        }

        for (section, reported, real) in [
            ("新增", &self.added, &actual.added),
            ("删除", &self.removed, &actual.removed),
            ("变更", &self.changed, &actual.changed),
        ] {
            let reported_paths: BTreeSet<&str> = reported.iter().map(|c| c.path.as_str()).collect();
            let actual_paths: BTreeSet<&str> = real.iter().map(|c| c.path.as_str()).collect();
            for missing in actual_paths.difference(&reported_paths) {
                problems.push(format!(
                    "报告未覆盖实际{section}字段 `{}`",
                    display_path(missing)
                ));
            }
            for extra in reported_paths.difference(&actual_paths) {
                problems.push(format!(
                    "报告列出了本次不存在的{section}字段 `{}`（报告已过期）",
                    display_path(extra)
                ));
            }
        }

        if self.current.digest != actual.current.digest {
            problems.push(format!(
                "报告的当前 Schema 摘要 `{}` 与本次 Schema `{}` 不一致（报告已过期）",
                self.current.digest, actual.current.digest
            ));
        }

        if !actual.is_empty() && self.baseline.digest != actual.baseline.digest {
            problems.push(format!(
                "报告的基线 Schema 摘要 `{}` 与本次基线 `{}` 不一致（请按当前基线重新生成）",
                self.baseline.digest, actual.baseline.digest
            ));
        }

        if !actual.is_empty() {
            match markdown {
                None => problems.push("存在实际差异但缺少人可读报告（Markdown）".to_string()),
                Some(text) => {
                    for change in actual
                        .added
                        .iter()
                        .chain(&actual.removed)
                        .chain(&actual.changed)
                    {
                        let needle = display_path(&change.path);
                        if !text.contains(needle) {
                            problems.push(format!("人可读报告未包含字段路径 `{needle}`"));
                        }
                    }
                }
            }
        }

        ReportVerification {
            breaking: actual.breaking,
            added: actual.added.len(),
            removed: actual.removed.len(),
            changed: actual.changed.len(),
            problems,
        }
    }
}

fn push_table(out: &mut String, title: &str, items: &[FieldChange]) {
    let _ = writeln!(out, "## {title}（{}）\n", items.len());
    if items.is_empty() {
        out.push_str("无。\n\n");
        return;
    }
    out.push_str("| 字段路径 | 破坏性 | 说明 |\n| --- | --- | --- |\n");
    for item in items {
        let _ = writeln!(
            out,
            "| `{}` | {} | {} |",
            display_path(&item.path),
            if item.breaking { "是" } else { "否" },
            escape_cell(&item.summary)
        );
    }
    out.push('\n');
}

fn escape_cell(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

/// 报告中的路径展示：根节点用 `$`，其余保持 JSON Pointer 形态。
fn display_path(path: &str) -> &str {
    if path.is_empty() {
        "$"
    } else {
        path
    }
}

fn parse_schema(raw: &str, label: &str) -> Result<Value> {
    let value: Value = serde_json::from_str(raw)
        .map_err(|e| Error::Serialization(format!("schema `{label}` is not valid JSON: {e}")))?;
    if !value.is_object() {
        return Err(Error::Other(format!(
            "schema `{label}` must be a JSON object at the document root"
        )));
    }
    Ok(value)
}

fn schema_ref(value: &Value, raw: &str, label: &str) -> SchemaRef {
    SchemaRef {
        label: label.to_string(),
        schema_id: value.get("$id").and_then(Value::as_str).map(str::to_string),
        title: value
            .get("title")
            .and_then(Value::as_str)
            .map(str::to_string),
        digest: Digest::of_str(raw).as_str().to_string(),
        bytes: raw.len(),
    }
}

fn flatten_schema(schema: &Value) -> BTreeMap<String, FieldMeta> {
    let mut out: BTreeMap<String, FieldMeta> = BTreeMap::new();
    collect_fields(schema, "", false, &mut out);
    out
}

/// 递归展开 Schema：每个对象 / 属性 / `items` / 组合分支都成为一个带路径的条目。
fn collect_fields(
    node: &Value,
    pointer: &str,
    required: bool,
    out: &mut BTreeMap<String, FieldMeta>,
) {
    let Some(object) = node.as_object() else {
        return;
    };

    let attributes: BTreeMap<String, String> = STRUCTURAL_KEYWORDS
        .iter()
        .filter_map(|key| {
            object
                .get(*key)
                .map(|value| ((*key).to_string(), canonical_value(key, value)))
        })
        .collect();
    out.insert(
        pointer.to_string(),
        FieldMeta {
            required,
            attributes,
        },
    );

    let required_names: BTreeSet<&str> = object
        .get("required")
        .and_then(Value::as_array)
        .map(|entries| entries.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();

    if let Some(properties) = object.get("properties").and_then(Value::as_object) {
        for (name, child) in properties {
            let child_pointer = format!("{pointer}/properties/{}", escape_pointer(name));
            collect_fields(
                child,
                &child_pointer,
                required_names.contains(name.as_str()),
                out,
            );
        }
    }

    if let Some(items) = object.get("items") {
        match items {
            Value::Array(entries) => {
                for (index, entry) in entries.iter().enumerate() {
                    collect_fields(entry, &format!("{pointer}/items/{index}"), false, out);
                }
            }
            _ => collect_fields(items, &format!("{pointer}/items"), false, out),
        }
    }

    if let Some(additional) = object.get("additionalProperties") {
        if additional.is_object() {
            collect_fields(
                additional,
                &format!("{pointer}/additionalProperties"),
                false,
                out,
            );
        }
    }

    for key in ["$defs", "definitions"] {
        if let Some(defs) = object.get(key).and_then(Value::as_object) {
            for (name, entry) in defs {
                collect_fields(
                    entry,
                    &format!("{pointer}/{key}/{}", escape_pointer(name)),
                    false,
                    out,
                );
            }
        }
    }

    for key in ["allOf", "anyOf", "oneOf", "prefixItems"] {
        if let Some(entries) = object.get(key).and_then(Value::as_array) {
            for (index, entry) in entries.iter().enumerate() {
                collect_fields(entry, &format!("{pointer}/{key}/{index}"), false, out);
            }
        }
    }
}

fn escape_pointer(token: &str) -> String {
    token.replace('~', "~0").replace('/', "~1")
}

fn canonical_value(key: &str, value: &Value) -> String {
    match key {
        "type" => match value {
            Value::Array(entries) => {
                let mut names: Vec<String> = entries.iter().map(compact).collect();
                names.sort();
                names.join("|")
            }
            _ => compact(value),
        },
        "enum" => {
            let mut values: Vec<String> = value
                .as_array()
                .map(|entries| entries.iter().map(compact).collect())
                .unwrap_or_default();
            values.sort();
            values.join("|")
        }
        _ => compact(value),
    }
}

fn compact(value: &Value) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| String::from("<unserializable>"))
}

fn diff_maps(
    baseline: &BTreeMap<String, FieldMeta>,
    current: &BTreeMap<String, FieldMeta>,
) -> (Vec<FieldChange>, Vec<FieldChange>, Vec<FieldChange>) {
    let mut added: Vec<FieldChange> = Vec::new();
    let mut removed: Vec<FieldChange> = Vec::new();
    let mut changed: Vec<FieldChange> = Vec::new();

    for (path, meta) in current {
        match baseline.get(path) {
            None => added.push(FieldChange {
                path: path.clone(),
                // 新增必填字段会让既有合法包立刻失效（ENG-001 §15、策略 §3.2）。
                breaking: meta.required,
                summary: if meta.required {
                    "新增必填字段（收紧必填约束）".to_string()
                } else {
                    "新增可选字段".to_string()
                },
                deltas: Vec::new(),
            }),
            Some(before) if before != meta => {
                let deltas = attribute_deltas(before, meta);
                let summary = deltas
                    .iter()
                    .map(|delta| delta.summary.clone())
                    .collect::<Vec<_>>()
                    .join("；");
                changed.push(FieldChange {
                    path: path.clone(),
                    breaking: deltas.iter().any(|delta| delta.breaking),
                    summary,
                    deltas,
                });
            }
            Some(_) => {}
        }
    }

    for (path, meta) in baseline {
        if !current.contains_key(path) {
            removed.push(FieldChange {
                path: path.clone(),
                // 删除字段必然破坏既有包（策略 §3.2「删除 / 重命名字段」）。
                breaking: true,
                summary: if meta.required {
                    "删除必填字段".to_string()
                } else {
                    "删除字段".to_string()
                },
                deltas: Vec::new(),
            });
        }
    }

    (added, removed, changed)
}

fn attribute_deltas(before: &FieldMeta, after: &FieldMeta) -> Vec<AttributeDelta> {
    let mut deltas: Vec<AttributeDelta> = Vec::new();

    if before.required != after.required {
        deltas.push(AttributeDelta {
            attribute: "required".to_string(),
            before: Some(before.required.to_string()),
            after: Some(after.required.to_string()),
            breaking: after.required,
            summary: if after.required {
                "收紧必填约束：可选 → 必填".to_string()
            } else {
                "放宽必填约束：必填 → 可选".to_string()
            },
        });
    }

    let keys: BTreeSet<&String> = before
        .attributes
        .keys()
        .chain(after.attributes.keys())
        .collect();
    for key in keys {
        let old = before.attributes.get(key);
        let new = after.attributes.get(key);
        if old == new {
            continue;
        }
        let (breaking, summary) = classify(key, old.map(String::as_str), new.map(String::as_str));
        deltas.push(AttributeDelta {
            attribute: key.clone(),
            before: old.cloned(),
            after: new.cloned(),
            breaking,
            summary,
        });
    }

    deltas
}

fn classify(attribute: &str, before: Option<&str>, after: Option<&str>) -> (bool, String) {
    let (Some(old), Some(new)) = (before, after) else {
        if after.is_some() {
            return (true, format!("新增约束 `{attribute}`（收紧）"));
        }
        // 约束从有到无是放宽；但 `type` 消失会让消费方失去类型依据，按破坏处理。
        let breaking = attribute == "type";
        return (breaking, format!("移除约束 `{attribute}`（放宽）"));
    };

    let tightened = match attribute {
        "type" | "pattern" | "format" | "const" => true,
        "enum" => enum_removes_values(old, new),
        "additionalProperties" => additional_properties_tightened(old, new),
        "uniqueItems" => old != "true" && new == "true",
        "minLength" | "minItems" | "minimum" | "exclusiveMinimum" | "multipleOf" => {
            match (numeric(old), numeric(new)) {
                (Some(old_value), Some(new_value)) => old_value < new_value,
                _ => true,
            }
        }
        "maxLength" | "maxItems" | "maximum" | "exclusiveMaximum" => {
            match (numeric(old), numeric(new)) {
                (Some(old_value), Some(new_value)) => old_value > new_value,
                _ => true,
            }
        }
        _ => true,
    };

    (tightened, format!("`{attribute}`：{old} → {new}"))
}

fn enum_removes_values(old: &str, new: &str) -> bool {
    let old_values: BTreeSet<&str> = old.split('|').collect();
    let new_values: BTreeSet<&str> = new.split('|').collect();
    old_values.difference(&new_values).next().is_some()
}

fn additional_properties_tightened(old: &str, new: &str) -> bool {
    old != "false" && new == "false"
}

fn numeric(raw: &str) -> Option<f64> {
    raw.parse::<f64>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn document() -> Value {
        json!({
            "$id": "https://abe.dev/schemas/canonical-ir/v0.1/canonical-ir.schema.json",
            "title": "Fixture",
            "type": "object",
            "required": ["package_id", "states"],
            "additionalProperties": false,
            "properties": {
                "package_id": { "type": "string", "pattern": "^[a-z]{1,10}$" },
                "states": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "required": ["state_id"],
                        "properties": {
                            "state_id": { "type": "string" },
                            "kind": { "type": "string", "enum": ["initial", "terminal"] }
                        }
                    }
                }
            }
        })
    }

    fn raw(value: &Value) -> String {
        serde_json::to_string(value).expect("serialize")
    }

    fn diff(baseline: &Value, current: &Value) -> SchemaDiff {
        SchemaDiff::compute("baseline", &raw(baseline), "current", &raw(current)).expect("diff")
    }

    fn paths(changes: &[FieldChange]) -> Vec<&str> {
        changes.iter().map(|c| c.path.as_str()).collect()
    }

    #[test]
    fn identical_schemas_produce_empty_report() {
        let report = diff(&document(), &document());
        assert!(report.is_empty(), "expected empty diff, got {report:?}");
        assert!(!report.breaking);
        assert_eq!(report.total(), 0);
    }

    #[test]
    fn optional_addition_is_compatible() {
        let mut current = document();
        current["properties"]["metadata"] = json!({ "type": "object" });
        let report = diff(&document(), &current);
        assert_eq!(paths(&report.added), vec!["/properties/metadata"]);
        assert!(report.removed.is_empty());
        assert!(report.changed.is_empty());
        assert!(!report.breaking, "optional addition must stay compatible");
    }

    #[test]
    fn required_addition_is_breaking() {
        let mut current = document();
        current["properties"]["metadata"] = json!({ "type": "string" });
        current["required"] = json!(["package_id", "states", "metadata"]);
        let report = diff(&document(), &current);
        let change = report
            .added
            .iter()
            .find(|c| c.path == "/properties/metadata")
            .expect("metadata listed as added");
        assert!(change.breaking);
        assert!(report.breaking);
    }

    #[test]
    fn removal_is_breaking() {
        let mut current = document();
        current["properties"]
            .as_object_mut()
            .expect("object")
            .remove("package_id");
        current["required"] = json!(["states"]);
        let report = diff(&document(), &current);
        assert_eq!(paths(&report.removed), vec!["/properties/package_id"]);
        assert!(report.breaking);
    }

    #[test]
    fn type_change_is_breaking() {
        let mut current = document();
        current["properties"]["package_id"] = json!({ "type": "integer" });
        let report = diff(&document(), &current);
        let change = report
            .changed
            .iter()
            .find(|c| c.path == "/properties/package_id")
            .expect("package_id changed");
        assert!(change.breaking);
        assert!(change.deltas.iter().any(|d| d.attribute == "type"));
    }

    #[test]
    fn enum_widening_is_compatible_and_narrowing_is_breaking() {
        let kind_path = "/properties/states/items/properties/kind";

        let mut widened = document();
        widened["properties"]["states"]["items"]["properties"]["kind"]["enum"] =
            json!(["initial", "terminal", "intermediate"]);
        let report = diff(&document(), &widened);
        let change = report
            .changed
            .iter()
            .find(|c| c.path == kind_path)
            .expect("kind changed");
        assert!(!change.breaking, "adding an enum value is compatible");
        assert!(!report.breaking);

        let mut narrowed = document();
        narrowed["properties"]["states"]["items"]["properties"]["kind"]["enum"] =
            json!(["initial"]);
        let report = diff(&document(), &narrowed);
        let change = report
            .changed
            .iter()
            .find(|c| c.path == kind_path)
            .expect("kind changed");
        assert!(change.breaking, "removing an enum value is breaking");
    }

    #[test]
    fn required_tightening_is_breaking() {
        let mut current = document();
        current["properties"]["states"]["items"]["required"] = json!(["state_id", "kind"]);
        let report = diff(&document(), &current);
        let change = report
            .changed
            .iter()
            .find(|c| c.path == "/properties/states/items/properties/kind")
            .expect("kind became required");
        assert!(change.breaking);
        assert!(change.deltas.iter().any(|d| d.attribute == "required"));
    }

    #[test]
    fn additional_properties_true_to_false_is_breaking() {
        let mut baseline = document();
        baseline["additionalProperties"] = json!(true);
        let report = diff(&baseline, &document());
        let change = report
            .changed
            .iter()
            .find(|c| c.path.is_empty())
            .expect("root changed");
        assert!(change.breaking);
    }

    #[test]
    fn report_is_deterministic() {
        let mut current = document();
        current["properties"]["metadata"] = json!({ "type": "object" });
        current["properties"]["states"]["items"]["properties"]["kind"]["enum"] =
            json!(["initial", "terminal", "intermediate"]);
        current["properties"]
            .as_object_mut()
            .expect("object")
            .remove("package_id");
        current["required"] = json!(["states"]);

        let first = diff(&document(), &current).to_json().expect("json");
        let second = diff(&document(), &current).to_json().expect("json");
        assert_eq!(first, second, "same schema pair must render identically");
        assert_eq!(
            diff(&document(), &current).markdown(),
            diff(&document(), &current).markdown()
        );
    }

    #[test]
    fn markdown_lists_all_three_sections() {
        let mut current = document();
        current["properties"]["metadata"] = json!({ "type": "object" });
        current["properties"]["states"]["items"]["properties"]["kind"]["enum"] = json!(["initial"]);
        current["properties"]
            .as_object_mut()
            .expect("object")
            .remove("package_id");
        current["required"] = json!(["states"]);

        let report = diff(&document(), &current);
        let markdown = report.markdown();
        assert!(markdown.contains("## 新增字段（1）"), "{markdown}");
        assert!(markdown.contains("## 删除字段（1）"), "{markdown}");
        assert!(markdown.contains("## 变更字段（1）"), "{markdown}");
        assert!(markdown.contains("/properties/package_id"), "{markdown}");
        assert!(markdown.contains("破坏性变更"), "{markdown}");
    }

    #[test]
    fn verify_accepts_matching_report_and_rejects_drift() {
        let mut current = document();
        current["properties"]["metadata"] = json!({ "type": "object" });
        let actual = diff(&document(), &current);
        let markdown = actual.markdown();

        let matching = SchemaDiff::from_json(&actual.to_json().expect("json")).expect("parse");
        let verification = matching.verify(&actual, Some(&markdown));
        assert!(verification.passed(), "{verification:?}");

        let mut stale = matching.clone();
        stale.added.clear();
        let verification = stale.verify(&actual, Some(&markdown));
        assert!(!verification.passed());
        assert!(verification
            .problems
            .iter()
            .any(|p| p.contains("报告未覆盖实际新增字段")));

        let mut extra = matching.clone();
        extra.removed.push(FieldChange {
            path: "/properties/ghost".to_string(),
            breaking: true,
            summary: "删除字段".to_string(),
            deltas: Vec::new(),
        });
        let verification = extra.verify(&actual, Some(&markdown));
        assert!(verification
            .problems
            .iter()
            .any(|p| p.contains("报告已过期")));

        let verification = matching.verify(&actual, None);
        assert!(verification
            .problems
            .iter()
            .any(|p| p.contains("缺少人可读报告")));
    }

    #[test]
    fn verify_fails_on_breaking_change() {
        let mut current = document();
        current["properties"]
            .as_object_mut()
            .expect("object")
            .remove("package_id");
        current["required"] = json!(["states"]);
        let actual = diff(&document(), &current);
        let report = SchemaDiff::from_json(&actual.to_json().expect("json")).expect("parse");

        let verification = report.verify(&actual, Some(&actual.markdown()));
        assert!(!verification.passed());
        assert!(verification.breaking);
        assert!(verification
            .problems
            .iter()
            .any(|p| p.contains("破坏性变更必须失败")));
    }

    #[test]
    fn json_round_trip_keeps_sections() {
        let mut current = document();
        current["properties"]["metadata"] = json!({ "type": "object" });
        current["properties"]["states"]["items"]["properties"]["kind"]["enum"] = json!(["initial"]);
        let report = diff(&document(), &current);
        let encoded = report.to_json().expect("json");
        let decoded = SchemaDiff::from_json(&encoded).expect("parse");
        assert_eq!(report, decoded);
    }

    #[test]
    fn rejects_unknown_report_format() {
        let encoded = diff(&document(), &document())
            .to_json()
            .expect("json")
            .replace(REPORT_FORMAT, "abe.ir-schema-compatibility/v0");
        let error = SchemaDiff::from_json(&encoded).expect_err("format must be validated");
        assert!(error
            .to_string()
            .contains("unsupported compatibility report format"));
    }
}
