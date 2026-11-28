//! 诊断类别与诊断代码。

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// 诊断类别（ABE-ENG-001 §10）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticCategory {
    /// 解析类：输入无法按声明语法解析。
    Parse,
    /// 结构类：字段、类型、枚举或版本不合法。
    Schema,
    /// 语义类：引用、状态、动作或约束语义不合法。
    Semantic,
    /// 映射类：Backend 不支持特性或转换存在损失。
    Mapping,
    /// 跨模型类：多个模型视图互相矛盾。
    CrossModel,
    /// 形式化类：反例、未知、超时或工具失败。
    Formal,
    /// 编译类：无法生成兼容 Runtime Contract。
    Compile,
    /// 证据类：证据缺失、来源不明、完整性校验失败。
    Evidence,
    /// 符合性类：执行轨迹偏离契约或无法判定。
    Conformance,
    /// 集成类：Adapter、外部工具或 API 交互失败。
    Integration,
}

impl DiagnosticCategory {
    /// 由代码前缀反查类别。
    pub fn from_code_prefix(prefix: &str) -> Option<Self> {
        match prefix {
            "ABE-PARSE" => Some(DiagnosticCategory::Parse),
            "ABE-SCHEMA" => Some(DiagnosticCategory::Schema),
            "ABE-SEM" => Some(DiagnosticCategory::Semantic),
            "ABE-MAP" => Some(DiagnosticCategory::Mapping),
            "ABE-CROSS" => Some(DiagnosticCategory::CrossModel),
            "ABE-FORMAL" => Some(DiagnosticCategory::Formal),
            "ABE-COMP" => Some(DiagnosticCategory::Compile),
            "ABE-EVID" => Some(DiagnosticCategory::Evidence),
            "ABE-CONF" => Some(DiagnosticCategory::Conformance),
            "ABE-INT" => Some(DiagnosticCategory::Integration),
            _ => None,
        }
    }

    /// 诊断代码前缀。
    pub fn code_prefix(&self) -> &'static str {
        match self {
            DiagnosticCategory::Parse => "ABE-PARSE",
            DiagnosticCategory::Schema => "ABE-SCHEMA",
            DiagnosticCategory::Semantic => "ABE-SEM",
            DiagnosticCategory::Mapping => "ABE-MAP",
            DiagnosticCategory::CrossModel => "ABE-CROSS",
            DiagnosticCategory::Formal => "ABE-FORMAL",
            DiagnosticCategory::Compile => "ABE-COMP",
            DiagnosticCategory::Evidence => "ABE-EVID",
            DiagnosticCategory::Conformance => "ABE-CONF",
            DiagnosticCategory::Integration => "ABE-INT",
        }
    }

    /// 机器可读名称（Appendix B 示例使用 `cross_model`）。
    pub fn as_str(&self) -> &'static str {
        match self {
            DiagnosticCategory::Parse => "parse",
            DiagnosticCategory::Schema => "schema",
            DiagnosticCategory::Semantic => "semantic",
            DiagnosticCategory::Mapping => "mapping",
            DiagnosticCategory::CrossModel => "cross_model",
            DiagnosticCategory::Formal => "formal",
            DiagnosticCategory::Compile => "compile",
            DiagnosticCategory::Evidence => "evidence",
            DiagnosticCategory::Conformance => "conformance",
            DiagnosticCategory::Integration => "integration",
        }
    }
}

impl fmt::Display for DiagnosticCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 诊断代码，例如 `ABE-CROSS-004`。
///
/// 序列化形式为**字符串** `ABE-CROSS-004`（ABE-ENG-001 附录 B），
/// 而不是 `{category, number}` 结构。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DiagnosticCode {
    category: DiagnosticCategory,
    number: u16,
}

impl Serialize for DiagnosticCode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for DiagnosticCode {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        let (prefix, number) = raw
            .rsplit_once('-')
            .ok_or_else(|| serde::de::Error::custom(format!("invalid diagnostic code `{raw}`")))?;
        let category = DiagnosticCategory::from_code_prefix(prefix).ok_or_else(|| {
            serde::de::Error::custom(format!("unknown diagnostic code prefix `{prefix}`"))
        })?;
        let number: u16 = number.parse().map_err(|_| {
            serde::de::Error::custom(format!("invalid diagnostic code number in `{raw}`"))
        })?;
        Ok(DiagnosticCode { category, number })
    }
}

impl DiagnosticCode {
    /// 由类别与序号构造。
    pub fn new(category: DiagnosticCategory, number: u16) -> Self {
        Self { category, number }
    }

    /// 类别。
    pub fn category(&self) -> DiagnosticCategory {
        self.category
    }

    /// 序号。
    pub fn number(&self) -> u16 {
        self.number
    }
}

impl fmt::Display for DiagnosticCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}-{:03}", self.category.code_prefix(), self.number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_prefix_and_number() {
        let code = DiagnosticCode::new(DiagnosticCategory::CrossModel, 4);
        assert_eq!(code.to_string(), "ABE-CROSS-004");
    }

    #[test]
    fn category_prefixes_match_spec() {
        assert_eq!(DiagnosticCategory::Semantic.code_prefix(), "ABE-SEM");
        assert_eq!(DiagnosticCategory::Mapping.code_prefix(), "ABE-MAP");
        assert_eq!(DiagnosticCategory::Integration.code_prefix(), "ABE-INT");
    }

    #[test]
    fn serializes_as_plain_string() {
        let code = DiagnosticCode::new(DiagnosticCategory::CrossModel, 4);
        let json = serde_json::to_string(&code).expect("serialize");
        assert_eq!(json, "\"ABE-CROSS-004\"");
    }

    #[test]
    fn deserializes_from_plain_string() {
        let code: DiagnosticCode = serde_json::from_str("\"ABE-SCHEMA-001\"").expect("deserialize");
        assert_eq!(code, DiagnosticCode::new(DiagnosticCategory::Schema, 1));
    }

    #[test]
    fn rejects_unknown_prefix_and_malformed_number() {
        assert!(serde_json::from_str::<DiagnosticCode>("\"ABE-NOPE-001\"").is_err());
        assert!(serde_json::from_str::<DiagnosticCode>("\"ABE-SCHEMA-abc\"").is_err());
        assert!(serde_json::from_str::<DiagnosticCode>("\"no-dash\"").is_err());
    }
}
