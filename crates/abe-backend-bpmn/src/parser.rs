//! BPMN 2.0 XML 子集解析器。
//!
//! 本子集识别：
//! - `<task>` / `<serviceTask>` / `<userTask>` 活动节点；
//! - `<sequenceFlow>` 顺序流；
//! - `<abe:irElementRef>` 扩展元素（映射回 Canonical IR 的动作标识）。
//!
//! `abe:irElementRef` 是本 Backend **自定义的扩展字段**：
//! 没有它的活动节点在跨模型检查中会被报告为「未映射到 IR Action」
//! （对应 ABE-ENG-001 §12.4 的 POC-005）。

use abe_core::StableId;
use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode};
use abe_model::{InteractionNode, ModelAst, ModelDocument, ModelNode, ModelNodeKind};
use quick_xml::events::Event;
use quick_xml::Reader;

/// 扩展元素的本地名。
const IR_ELEMENT_REF: &str = "irElementRef";

/// 解析 BPMN XML 为内部 AST。
///
/// 存在阻断级诊断（`Severity::Error`）时返回 `Err(Vec<Diagnostic>)`，不交出
/// 半成品文档；只有告警时返回 `Ok`，并把告警挂在
/// [`ModelDocument::diagnostics`] 上（ABE-ENG-001 §10）。
pub fn parse_bpmn(content: &str) -> Result<ModelDocument, Vec<Diagnostic>> {
    let mut diagnostics = Vec::new();
    let mut activities: Vec<InteractionNode> = Vec::new();
    let mut flows = 0usize;

    let mut reader = Reader::from_str(content);
    reader.config_mut().trim_text(true);

    let mut buf = Vec::new();
    // 当前活动的标识与名称（`<task>` 开始时设置，结束时消费）
    let mut current_id: Option<String> = None;
    let mut current_name: Option<String> = None;
    // 当前活动内发现的 IR 元素引用
    let mut current_ir_ref: Option<String> = None;
    // 当前是否位于活动节点内部
    let mut inside_activity = false;
    // 当前是否位于扩展元素内部
    let mut inside_extension = false;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = e.local_name().as_ref().to_string();
                match name.as_str() {
                    "task" | "serviceTask" | "userTask" => {
                        current_id = attribute(&e, "id");
                        current_name = attribute(&e, "name");
                        current_ir_ref = None;
                        inside_activity = true;
                    }
                    "extensionElements" => {
                        inside_extension = true;
                    }
                    IR_ELEMENT_REF if inside_extension => {
                        // <abe:irElementRef kind="action" id="dispatch_read_tool"/>
                        current_ir_ref = attribute(&e, "id");
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                // 自闭合形式的扩展元素
                let name = e.local_name().as_ref().to_string();
                if name == IR_ELEMENT_REF && inside_extension {
                    current_ir_ref = attribute(&e, "id");
                }
            }
            Ok(Event::End(e)) => {
                let name = e.local_name().as_ref().to_string();
                match name.as_str() {
                    "task" | "serviceTask" | "userTask" => {
                        if let Some(id) = current_id.clone() {
                            match StableId::new(id.clone()) {
                                Ok(node_id) => {
                                    activities.push(InteractionNode {
                                        node: ModelNode {
                                            node_id,
                                            kind: ModelNodeKind::Activity,
                                            name: current_name.clone().unwrap_or_default(),
                                            ir_element_ref: current_ir_ref
                                                .clone()
                                                .and_then(|r| StableId::new(r).ok()),
                                        },
                                        sender: StableId::new("process:abe").unwrap_or_else(|_| {
                                            StableId::new("actor:process").expect("valid")
                                        }),
                                        receiver: StableId::new("process:abe").unwrap_or_else(
                                            |_| StableId::new("actor:process").expect("valid"),
                                        ),
                                    });
                                }
                                Err(_) => {
                                    diagnostics.push(
                                        Diagnostic::error(
                                            DiagnosticCode::new(DiagnosticCategory::Parse, 1),
                                            format!("invalid BPMN activity id `{id}`"),
                                        )
                                        .build(),
                                    );
                                }
                            }
                        }
                        current_id = None;
                        current_name = None;
                        current_ir_ref = None;
                        inside_activity = false;
                    }
                    "extensionElements" => {
                        inside_extension = false;
                    }
                    "sequenceFlow" => {
                        flows += 1;
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(e) => {
                diagnostics.push(
                    Diagnostic::error(
                        DiagnosticCode::new(DiagnosticCategory::Parse, 2),
                        format!("malformed BPMN XML: {e}"),
                    )
                    .build(),
                );
                break;
            }
        }
        buf.clear();
    }

    // 活动节点未闭合说明文档结构异常
    if inside_activity {
        diagnostics.push(
            Diagnostic::warning(
                DiagnosticCode::new(DiagnosticCategory::Parse, 4),
                "the BPMN document ends inside an activity element".to_string(),
            )
            .build(),
        );
    }

    if activities.is_empty() && flows == 0 {
        diagnostics.push(
            Diagnostic::warning(
                DiagnosticCode::new(DiagnosticCategory::Parse, 3),
                "the BPMN document contains no activity nodes and no sequence flows".to_string(),
            )
            .build(),
        );
    }

    // 阻断级诊断必须交给调用方，不得在 `Ok` 里被丢弃（ABE-ENG-001 §10）。
    if diagnostics.iter().any(Diagnostic::is_blocking) {
        return Err(diagnostics);
    }

    Ok(ModelDocument {
        backend_id: "bpmn".to_string(),
        backend_version: env!("CARGO_PKG_VERSION").to_string(),
        ast: ModelAst {
            states: Vec::new(),
            transitions: Vec::new(),
            messages: activities,
        },
        diagnostics,
    })
}

fn attribute(e: &quick_xml::events::BytesStart<'_>, key: &str) -> Option<String> {
    for attr in e.attributes().flatten() {
        if attr.key.as_ref() == key {
            return Some(attr.value.to_string());
        }
    }
    None
}
