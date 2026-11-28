//! MSC 子集解析器。
//!
//! 只支持本 crate 冻结的子集；不引入 ANTLR 运行时（首期以纯 Rust 解析实现，
//! 后续按 ABE-ENG-001 §4 切换为 ANTLR4 Grammar / Parser Adapter）。

use abe_core::StableId;
use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode};
use abe_model::{InteractionNode, ModelAst, ModelDocument, ModelNode, ModelNodeKind};

/// MSC 子集中的声明 / 指令关键字。
///
/// 这些行以关键字开头，语义上不是参与者声明。缺了这层行类型判别，
/// 生成物里的 `hscale auto` 会被登记成名为 `hscale` 的参与者（ABE-BUG-01 D3）。
const MSC_DIRECTIVES: [&str; 8] = [
    "msc", "endmsc", "hscale", "vscale", "height", "width", "scale", "time",
];

/// 该行是否为 MSC 声明 / 指令行（首词命中 [`MSC_DIRECTIVES`]）。
fn is_msc_directive(line: &str) -> bool {
    let first = line.split_whitespace().next().unwrap_or_default();
    MSC_DIRECTIVES.contains(&first)
}

/// 解析 MSC 文本为内部 AST。
///
/// 存在阻断级诊断（`Severity::Error`）时返回 `Err(Vec<Diagnostic>)`，不交出
/// 半成品文档；只有告警时返回 `Ok`，并把告警挂在
/// [`ModelDocument::diagnostics`] 上（ABE-ENG-001 §10：错误状态不得通过空报告
/// 或默认成功掩盖）。
pub fn parse_msc(content: &str) -> Result<ModelDocument, Vec<Diagnostic>> {
    let mut diagnostics = Vec::new();
    let mut messages = Vec::new();
    let mut participants: Vec<String> = Vec::new();

    for (line_no, raw_line) in content.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "msc" || line == "---" {
            continue;
        }
        if let Some((lhs, rhs)) = line.split_once("=>") {
            // 形如 `sender => receiver : NAME`
            // 发送方在 `=>` 左侧，接收方在右侧冒号之前。
            let sender = lhs
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .to_string();
            let (parties, name) = match rhs.split_once(':') {
                Some((p, n)) => (p, n),
                None => (rhs, ""),
            };
            let receiver = parties
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .to_string();
            let name = name.trim().to_string();
            if sender.is_empty() || receiver.is_empty() {
                diagnostics.push(
                    Diagnostic::error(
                        DiagnosticCode::new(DiagnosticCategory::Parse, 1),
                        format!("malformed MSC message at line {}: `{line}`", line_no + 1),
                    )
                    .remediation("use the `sender => receiver : name` form")
                    .build(),
                );
                continue;
            }
            for party in [&sender, &receiver] {
                if !participants.iter().any(|p| p == party) {
                    participants.push(party.clone());
                }
            }
            let message_id = StableId::new(format!("message:{name}"))
                .unwrap_or_else(|_| StableId::new("message:unnamed").expect("static id is valid"));
            messages.push(InteractionNode {
                node: ModelNode {
                    node_id: message_id,
                    kind: ModelNodeKind::Message,
                    name,
                    ir_element_ref: None,
                },
                sender: StableId::new(sender).unwrap_or_else(|_| {
                    StableId::new("actor:unknown").expect("static id is valid")
                }),
                receiver: StableId::new(receiver).unwrap_or_else(|_| {
                    StableId::new("actor:unknown").expect("static id is valid")
                }),
            });
        } else if line.starts_with("//") {
            continue;
        } else if is_msc_directive(line) {
            // `hscale auto` 等声明 / 指令行：不是参与者，也不产生 AST 节点。
            continue;
        } else {
            // participant 声明行
            let first = line.split_whitespace().next().unwrap_or_default();
            if !first.is_empty() {
                participants.push(first.to_string());
            }
        }
    }

    if messages.is_empty() && participants.is_empty() {
        diagnostics.push(
            Diagnostic::warning(
                DiagnosticCode::new(DiagnosticCategory::Parse, 2),
                "the MSC input contains neither participants nor messages".to_string(),
            )
            .build(),
        );
    }

    // 阻断级诊断必须交给调用方，不得在 `Ok` 里被丢弃（ABE-ENG-001 §10）。
    if diagnostics.iter().any(Diagnostic::is_blocking) {
        return Err(diagnostics);
    }

    Ok(ModelDocument {
        backend_id: "msc".to_string(),
        backend_version: env!("CARGO_PKG_VERSION").to_string(),
        ast: ModelAst {
            states: Vec::new(),
            transitions: Vec::new(),
            messages,
        },
        diagnostics,
    })
}
