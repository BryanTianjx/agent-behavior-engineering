//! MSC 子集解析器。
//!
//! 只支持本 crate 冻结的子集；不引入 ANTLR 运行时（首期以纯 Rust 解析实现，
//! 后续按 ABE-ENG-001 §4 切换为 ANTLR4 Grammar / Parser Adapter）。
//!
//! 本子集识别的行形态：
//!
//! - `msc` / `---` / `hscale auto` 等声明与分割行：不产生 AST 节点；
//! - `<participant-id> [<display name>]`：参与者声明，进入
//!   [`ModelAst::participants`]（标识 + 显示名 + 声明顺序都可恢复）；
//! - `message <MSG-ID> <sender> => <receiver> : <NAME>`：带 IR 消息标识的消息
//!   （生成物恒用此形态，标识可回溯到 IR `MSG-*`；子集 0.2.0）；
//! - `<sender> => <receiver> : <NAME>`：不带标识的传统形态（子集 0.1.0），
//!   节点标识退化为 `message:<NAME>`（同名消息合并为同一节点 —— 这是该形态的
//!   已知退化，生成器不会产出它）。
//!
//! 两种形态都接受：读取器同时兼容 0.1.0 与 0.2.0 产物；**写出**只用 0.2.0
//! 形态，因此 0.1.0 读取器无法正确解析本 crate 0.2.0 的输出（QA-R2-003）。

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

/// 消息标识前缀关键字（`message MSG-001 agent => tool : READ_REQUEST`）。
const MESSAGE_KEYWORD: &str = "message";

/// 该行是否为 MSC 声明 / 指令行（首词命中 [`MSC_DIRECTIVES`]）。
fn is_msc_directive(line: &str) -> bool {
    let first = line.split_whitespace().next().unwrap_or_default();
    MSC_DIRECTIVES.contains(&first)
}

/// 参与者声明行的形态判别：`<id> [<display name>]`。
fn parse_participant(line: &str) -> (String, String) {
    if let (Some(open), true) = (line.find(" ["), line.ends_with(']')) {
        let id = line[..open].trim();
        let display = line[open + 2..line.len() - 1].trim();
        if !id.is_empty() {
            return (id.to_string(), display.to_string());
        }
    }
    let first = line.split_whitespace().next().unwrap_or_default();
    (first.to_string(), String::new())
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
    let mut participants: Vec<ModelNode> = Vec::new();

    for (line_no, raw_line) in content.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            continue;
        }
        if line == "msc" || line == "---" {
            continue;
        }

        // 消息标识（可选）：`message <MSG-ID> <sender> => <receiver> : <NAME>`。
        let (declared_id, rest) = match line.strip_prefix(MESSAGE_KEYWORD) {
            Some(after_keyword) if after_keyword.starts_with(char::is_whitespace) => {
                let mut parts = after_keyword.trim_start().splitn(2, char::is_whitespace);
                let declared = parts.next().unwrap_or_default().trim();
                let rest = parts.next().unwrap_or_default().trim();
                (Some(declared.to_string()), rest)
            }
            _ => (None, line),
        };

        if let Some((lhs, rhs)) = rest.split_once("=>") {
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
                // 未声明的端点按首次出现顺序补登记，保证参与者视图至少不丢参与者身份。
                if !participants.iter().any(|p| p.node_id.as_str() == party) {
                    if let Ok(party_id) = StableId::new(party.clone()) {
                        participants.push(ModelNode {
                            node_id: party_id,
                            kind: ModelNodeKind::Participant,
                            name: party.clone(),
                            ir_element_ref: None,
                        });
                    }
                }
            }
            let (message_id, ir_element_ref) = match declared_id.as_deref() {
                Some(raw) => match StableId::new(raw) {
                    Ok(identifier) => (identifier.clone(), Some(identifier)),
                    Err(_) => {
                        diagnostics.push(
                            Diagnostic::error(
                                DiagnosticCode::new(DiagnosticCategory::Parse, 3),
                                format!("invalid MSC message id `{raw}` at line {}", line_no + 1),
                            )
                            .remediation("use a stable identifier for the declared message id")
                            .build(),
                        );
                        continue;
                    }
                },
                None => (
                    StableId::new(format!("message:{name}")).unwrap_or_else(|_| {
                        StableId::new("message:unnamed").expect("static id is valid")
                    }),
                    None,
                ),
            };
            messages.push(InteractionNode {
                node: ModelNode {
                    node_id: message_id,
                    kind: ModelNodeKind::Message,
                    name,
                    ir_element_ref,
                },
                sender: StableId::new(sender).unwrap_or_else(|_| {
                    StableId::new("actor:unknown").expect("static id is valid")
                }),
                receiver: StableId::new(receiver).unwrap_or_else(|_| {
                    StableId::new("actor:unknown").expect("static id is valid")
                }),
            });
        } else if is_msc_directive(line) {
            // `hscale auto` 等声明 / 指令行：不是参与者，也不产生 AST 节点。
            continue;
        } else {
            // participant 声明行：`<id> [<display name>]`
            let (id, display) = parse_participant(line);
            if id.is_empty() {
                continue;
            }
            match StableId::new(id.clone()) {
                Ok(participant_id) => {
                    if !participants
                        .iter()
                        .any(|p| p.node_id.as_str() == participant_id.as_str())
                    {
                        participants.push(ModelNode {
                            node_id: participant_id.clone(),
                            kind: ModelNodeKind::Participant,
                            name: if display.is_empty() { id } else { display },
                            ir_element_ref: Some(participant_id),
                        });
                    }
                }
                Err(_) => diagnostics.push(
                    Diagnostic::error(
                        DiagnosticCode::new(DiagnosticCategory::Parse, 4),
                        format!("invalid MSC participant id `{id}` at line {}", line_no + 1),
                    )
                    .remediation("use a stable identifier for the participant")
                    .build(),
                ),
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
            participants,
        },
        diagnostics,
    })
}
