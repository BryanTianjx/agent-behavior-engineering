//! BPMN 2.0 XML 子集解析器。
//!
//! 本子集识别：
//! - 状态流程节点 `<startEvent>` / `<endEvent>` / `<intermediateCatchEvent>`，
//!   由 `<abe:irElementRef kind="state" id stateKind>` 回溯 IR 状态标识与种类；
//! - `<task>` / `<serviceTask>` / `<userTask>` 活动节点，由
//!   `<abe:irElementRef kind="action" id>` 回溯 IR 动作标识；
//! - `<sequenceFlow>` 顺序流：端点由 `<abe:irTransition id sourceState targetState
//!   actionRefs>` 回溯为 IR 转换，`name` 是触发事件，`<conditionExpression>`
//!   是守卫表达式。
//!
//! `abe:irElementRef` / `abe:irTransition` 是本 Backend **自定义的扩展字段**：
//! 没有 `irElementRef` 的活动节点在跨模型检查中会被报告为「未映射到 IR Action」
//! （对应 ABE-ENG-001 §12.4 的 POC-005）。手写顺序流若没有 `irTransition`，
//! 端点按 `State_` 前缀剥离后当作 IR 状态标识，守卫 / 动作引用保持为空。
//!
//! 守卫文本由 `<conditionExpression>` 的文本承载，读取时按 XML 规则反转义并
//! 去除首尾空白（XML 文本节点不保留缩进）。

use abe_core::StableId;
use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode};
use abe_domain::StateKind;
use abe_model::{
    InteractionNode, ModelAst, ModelDocument, ModelNode, ModelNodeKind, StateNode, TransitionNode,
};
use quick_xml::events::Event;
use quick_xml::Reader;

/// 扩展元素的本地名（映射回 IR 元素）。
const IR_ELEMENT_REF: &str = "irElementRef";
/// 扩展元素的本地名（映射回 IR 转换）。
const IR_TRANSITION: &str = "irTransition";
/// 守卫表达式元素。
const CONDITION_EXPRESSION: &str = "conditionExpression";
/// 状态流程节点的标识前缀。
const STATE_NODE_PREFIX: &str = "State_";

/// 正在解析中的状态流程节点。
struct PendingState {
    id: String,
    name: String,
    ir_id: Option<String>,
    state_kind: Option<String>,
    is_end_event: bool,
    is_start_event: bool,
}

/// 正在解析中的顺序流。
#[derive(Default)]
struct PendingFlow {
    id: Option<String>,
    name: String,
    source_ref: String,
    target_ref: String,
    ir_id: Option<String>,
    ir_source: Option<String>,
    ir_target: Option<String>,
    action_refs: Vec<StableId>,
    guard: Option<String>,
    inside_condition: bool,
    condition_text: String,
}

/// 解析 BPMN XML 为内部 AST。
///
/// 存在阻断级诊断（`Severity::Error`）时返回 `Err(Vec<Diagnostic>)`，不交出
/// 半成品文档；只有告警时返回 `Ok`，并把告警挂在
/// [`ModelDocument::diagnostics`] 上（ABE-ENG-001 §10）。
pub fn parse_bpmn(content: &str) -> Result<ModelDocument, Vec<Diagnostic>> {
    let mut diagnostics = Vec::new();
    let mut states: Vec<StateNode> = Vec::new();
    let mut transitions: Vec<TransitionNode> = Vec::new();
    let mut activities: Vec<InteractionNode> = Vec::new();

    let mut reader = Reader::from_str(content);
    // 不启用 `trim_text`：文本节点按 XML 原样投递，空白由使用处（守卫文本、
    // 状态名）自行 trim；否则实体引用两侧的空白会被逐段裁掉
    // （`attempts &gt;= 3` 会变成 `attempts>= 3`）。
    reader.config_mut().trim_text(false);

    let mut buf = Vec::new();
    // 当前活动的标识与名称（`<task>` 开始时设置，结束时消费）
    let mut activity_id: Option<String> = None;
    let mut activity_name: Option<String> = None;
    let mut activity_ir_ref: Option<String> = None;
    let mut inside_activity = false;
    // 当前状态流程节点 / 顺序流
    let mut current_state: Option<PendingState> = None;
    let mut current_flow: Option<PendingFlow> = None;
    // 当前是否位于扩展元素内部
    let mut inside_extension = false;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = e.local_name().as_ref().to_string();
                open_element(
                    &name,
                    &e,
                    &mut activity_id,
                    &mut activity_name,
                    &mut activity_ir_ref,
                    &mut inside_activity,
                    &mut current_state,
                    &mut current_flow,
                    &mut inside_extension,
                );
            }
            Ok(Event::Empty(e)) => {
                // 自闭合元素：打开后立即关闭（`<sequenceFlow …/>`、`<abe:irElementRef …/>`）。
                let name = e.local_name().as_ref().to_string();
                open_element(
                    &name,
                    &e,
                    &mut activity_id,
                    &mut activity_name,
                    &mut activity_ir_ref,
                    &mut inside_activity,
                    &mut current_state,
                    &mut current_flow,
                    &mut inside_extension,
                );
                close_element(
                    &name,
                    &mut activity_id,
                    &mut activity_name,
                    &mut activity_ir_ref,
                    &mut inside_activity,
                    &mut current_state,
                    &mut current_flow,
                    &mut inside_extension,
                    &mut states,
                    &mut transitions,
                    &mut activities,
                    &mut diagnostics,
                );
            }
            Ok(Event::Text(e)) => {
                if let Some(flow) = current_flow.as_mut() {
                    if flow.inside_condition {
                        // 文本事件里不再包含实体引用（quick-xml 0.42 把 `&…;`
                        // 单独作为 `Event::GeneralRef` 投递）。
                        let text: &str = &e;
                        flow.condition_text.push_str(text);
                    }
                }
            }
            Ok(Event::GeneralRef(e)) => {
                if let Some(flow) = current_flow.as_mut() {
                    if flow.inside_condition {
                        let name: &str = &e;
                        if let Some(resolved) = quick_xml::escape::resolve_predefined_entity(name) {
                            flow.condition_text.push_str(resolved);
                        } else if let Ok(Some(ch)) = e.resolve_char_ref() {
                            flow.condition_text.push(ch);
                        }
                    }
                }
            }
            Ok(Event::End(e)) => {
                let name = e.local_name().as_ref().to_string();
                close_element(
                    &name,
                    &mut activity_id,
                    &mut activity_name,
                    &mut activity_ir_ref,
                    &mut inside_activity,
                    &mut current_state,
                    &mut current_flow,
                    &mut inside_extension,
                    &mut states,
                    &mut transitions,
                    &mut activities,
                    &mut diagnostics,
                );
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

    if activities.is_empty() && transitions.is_empty() && states.is_empty() {
        diagnostics.push(
            Diagnostic::warning(
                DiagnosticCode::new(DiagnosticCategory::Parse, 3),
                "the BPMN document contains no activity nodes, state nodes and no sequence flows"
                    .to_string(),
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
            states,
            transitions,
            messages: activities,
            participants: Vec::new(),
        },
        diagnostics,
    })
}

/// 处理开始标签：设置活动 / 状态 / 顺序流上下文并读取扩展字段。
#[allow(clippy::too_many_arguments)]
fn open_element(
    name: &str,
    element: &quick_xml::events::BytesStart<'_>,
    activity_id: &mut Option<String>,
    activity_name: &mut Option<String>,
    activity_ir_ref: &mut Option<String>,
    inside_activity: &mut bool,
    current_state: &mut Option<PendingState>,
    current_flow: &mut Option<PendingFlow>,
    inside_extension: &mut bool,
) {
    match name {
        "task" | "serviceTask" | "userTask" => {
            *activity_id = attribute(element, "id");
            *activity_name = attribute(element, "name");
            *activity_ir_ref = None;
            *inside_activity = true;
        }
        "startEvent" | "endEvent" | "intermediateCatchEvent" => {
            let id = attribute(element, "id").unwrap_or_default();
            let display = attribute(element, "name").unwrap_or_else(|| id.clone());
            *current_state = Some(PendingState {
                id,
                name: display,
                ir_id: None,
                state_kind: None,
                is_end_event: name == "endEvent",
                is_start_event: name == "startEvent",
            });
        }
        "sequenceFlow" => {
            *current_flow = Some(PendingFlow {
                id: attribute(element, "id"),
                name: attribute(element, "name").unwrap_or_default(),
                source_ref: attribute(element, "sourceRef").unwrap_or_default(),
                target_ref: attribute(element, "targetRef").unwrap_or_default(),
                ..PendingFlow::default()
            });
        }
        "extensionElements" => {
            *inside_extension = true;
        }
        IR_ELEMENT_REF if *inside_extension => {
            let kind = attribute(element, "kind");
            let id = attribute(element, "id");
            if kind.as_deref() == Some("state") {
                if let Some(state) = current_state.as_mut() {
                    state.ir_id = id;
                    state.state_kind = attribute(element, "stateKind");
                }
            } else {
                *activity_ir_ref = id;
            }
        }
        IR_TRANSITION if *inside_extension => {
            if let Some(flow) = current_flow.as_mut() {
                flow.ir_id = attribute(element, "id");
                flow.ir_source = attribute(element, "sourceState");
                flow.ir_target = attribute(element, "targetState");
                flow.action_refs = attribute(element, "actionRefs")
                    .map(|raw| parse_action_refs(&raw))
                    .unwrap_or_default();
            }
        }
        CONDITION_EXPRESSION => {
            if let Some(flow) = current_flow.as_mut() {
                flow.inside_condition = true;
            }
        }
        _ => {}
    }
}

/// 处理结束标签：把已收齐的上下文转成 AST 节点。
#[allow(clippy::too_many_arguments)]
fn close_element(
    name: &str,
    activity_id: &mut Option<String>,
    activity_name: &mut Option<String>,
    activity_ir_ref: &mut Option<String>,
    inside_activity: &mut bool,
    current_state: &mut Option<PendingState>,
    current_flow: &mut Option<PendingFlow>,
    inside_extension: &mut bool,
    states: &mut Vec<StateNode>,
    transitions: &mut Vec<TransitionNode>,
    activities: &mut Vec<InteractionNode>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match name {
        "task" | "serviceTask" | "userTask" => {
            if let Some(id) = activity_id.clone() {
                match StableId::new(id.clone()) {
                    Ok(node_id) => activities.push(InteractionNode {
                        node: ModelNode {
                            node_id,
                            kind: ModelNodeKind::Activity,
                            name: activity_name.clone().unwrap_or_default(),
                            ir_element_ref: activity_ir_ref
                                .clone()
                                .and_then(|reference| StableId::new(reference).ok()),
                        },
                        sender: StableId::new("process:abe")
                            .unwrap_or_else(|_| StableId::new("actor:process").expect("valid")),
                        receiver: StableId::new("process:abe")
                            .unwrap_or_else(|_| StableId::new("actor:process").expect("valid")),
                    }),
                    Err(_) => diagnostics.push(
                        Diagnostic::error(
                            DiagnosticCode::new(DiagnosticCategory::Parse, 1),
                            format!("invalid BPMN activity id `{id}`"),
                        )
                        .build(),
                    ),
                }
            }
            *activity_id = None;
            *activity_name = None;
            *activity_ir_ref = None;
            *inside_activity = false;
        }
        "startEvent" | "endEvent" | "intermediateCatchEvent" => {
            if let Some(pending) = current_state.take() {
                // 状态节点的 AST 标识是 **IR 状态标识**（`abe:irElementRef`），
                // BPMN 元素标识 `State_*` 只是流程节点的本地名；没有扩展时退回
                // 剥离 `State_` 前缀。
                let node_key = pending
                    .ir_id
                    .clone()
                    .unwrap_or_else(|| strip_state_prefix(&pending.id));
                match StableId::new(node_key.clone()) {
                    Ok(node_id) => {
                        // 没有 `stateKind` 时按流程节点类型降级：`<startEvent>` → 初始态、
                        // `<endEvent>` → 终态（无法区分成功 / 失败 / 取消）、其余 → 普通态。
                        let fallback_kind = if pending.is_start_event {
                            Some(StateKind::Initial)
                        } else if pending.is_end_event {
                            Some(StateKind::TerminalSuccess)
                        } else {
                            Some(StateKind::Normal)
                        };
                        let kind = pending
                            .state_kind
                            .as_deref()
                            .and_then(state_kind_from_token)
                            .or(fallback_kind);
                        let ir_id = pending
                            .ir_id
                            .clone()
                            .and_then(|reference| StableId::new(reference).ok());
                        states.push(StateNode {
                            node: ModelNode {
                                node_id,
                                kind: ModelNodeKind::State,
                                name: pending.name,
                                ir_element_ref: ir_id,
                            },
                            initial: kind == Some(StateKind::Initial),
                            terminal: kind.map(|kind| kind.is_terminal()).unwrap_or(false),
                            kind,
                        });
                    }
                    Err(_) => diagnostics.push(
                        Diagnostic::error(
                            DiagnosticCode::new(DiagnosticCategory::Parse, 5),
                            format!("invalid BPMN state node id `{node_key}`"),
                        )
                        .build(),
                    ),
                }
            }
        }
        "sequenceFlow" => {
            if let Some(mut flow) = current_flow.take() {
                // 文本可能分布在多个 `Event::Text` 中；`</conditionExpression>`
                // 只负责结束收集，守卫必须在关闭顺序流时统一读取。
                let text = flow.condition_text.trim();
                if !text.is_empty() {
                    flow.guard = Some(text.to_string());
                }
                flow.inside_condition = false;
                transitions.push(build_transition(&flow, diagnostics));
            }
        }
        "extensionElements" => {
            *inside_extension = false;
        }
        CONDITION_EXPRESSION => {
            if let Some(flow) = current_flow.as_mut() {
                flow.inside_condition = false;
            }
        }
        _ => {}
    }
}

/// 由顺序流上下文构造转换节点。
fn build_transition(flow: &PendingFlow, diagnostics: &mut Vec<Diagnostic>) -> TransitionNode {
    if let Some(raw) = flow.ir_id.as_deref() {
        if StableId::new(raw).is_err() {
            diagnostics.push(
                Diagnostic::error(
                    DiagnosticCode::new(DiagnosticCategory::Parse, 6),
                    format!("invalid BPMN transition id `{raw}`"),
                )
                .build(),
            );
        }
    }
    if let Some(raw) = flow.id.as_deref() {
        if StableId::new(raw).is_err() {
            diagnostics.push(
                Diagnostic::error(
                    DiagnosticCode::new(DiagnosticCategory::Parse, 7),
                    format!("invalid BPMN sequence flow id `{raw}`"),
                )
                .build(),
            );
        }
    }

    let source_state = flow
        .ir_source
        .clone()
        .unwrap_or_else(|| strip_state_prefix(&flow.source_ref));
    let target_state = flow
        .ir_target
        .clone()
        .unwrap_or_else(|| strip_state_prefix(&flow.target_ref));

    let node_id = flow
        .ir_id
        .clone()
        .and_then(|raw| StableId::new(raw).ok())
        .unwrap_or_else(|| {
            StableId::new(format!("transition:{source_state}->{target_state}")).unwrap_or_else(
                |_| StableId::new("transition:unnamed").expect("static id is valid"),
            )
        });

    TransitionNode {
        node: ModelNode {
            node_id: node_id.clone(),
            kind: ModelNodeKind::Transition,
            name: flow.name.clone(),
            ir_element_ref: flow.ir_id.as_ref().map(|_| node_id),
        },
        source_state: StableId::new(source_state)
            .unwrap_or_else(|_| StableId::new("state:unknown").expect("static id is valid")),
        target_state: StableId::new(target_state)
            .unwrap_or_else(|_| StableId::new("state:unknown").expect("static id is valid")),
        trigger: flow.name.clone(),
        guard: flow.guard.clone(),
        action_refs: flow.action_refs.clone(),
    }
}

/// `actionRefs="a,b"` → 动作标识列表（非法标识被跳过，保持解析不失败）。
fn parse_action_refs(raw: &str) -> Vec<StableId> {
    raw.split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .filter_map(|item| StableId::new(item).ok())
        .collect()
}

/// 流程节点标识 → IR 状态标识（剥离 `State_` 前缀；无前缀时原样返回）。
fn strip_state_prefix(raw: &str) -> String {
    raw.strip_prefix(STATE_NODE_PREFIX)
        .unwrap_or(raw)
        .trim()
        .to_string()
}

/// 扩展属性词表 → IR `StateKind`。
fn state_kind_from_token(token: &str) -> Option<StateKind> {
    match token {
        "initial" => Some(StateKind::Initial),
        "normal" => Some(StateKind::Normal),
        "waiting" => Some(StateKind::Waiting),
        "terminal_success" => Some(StateKind::TerminalSuccess),
        "terminal_failure" => Some(StateKind::TerminalFailure),
        "terminal_cancelled" => Some(StateKind::TerminalCancelled),
        _ => None,
    }
}

fn attribute(e: &quick_xml::events::BytesStart<'_>, key: &str) -> Option<String> {
    for attr in e.attributes().flatten() {
        if attr.key.as_ref() == key {
            return Some(match quick_xml::escape::unescape(attr.value.as_ref()) {
                Ok(value) => value.into_owned(),
                Err(_) => attr.value.to_string(),
            });
        }
    }
    None
}
