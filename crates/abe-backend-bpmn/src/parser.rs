//! BPMN 2.0 XML subset parser.
//!
//! This subset recognizes:
//! - state flow nodes `<startEvent>` / `<endEvent>` / `<intermediateCatchEvent>`,
//!   from which the IR state identifier and kind are recovered via `<abe:irElementRef kind="state" id stateKind>`;
//! - `<task>` / `<serviceTask>` / `<userTask>` activity nodes, whose
//!   IR action identifiers are recovered via `<abe:irElementRef kind="action" id>`;
//! - `<sequenceFlow>` sequence flows: endpoints are recovered as IR transitions via `<abe:irTransition id sourceState targetState
//!   actionRefs>`; `name` is the triggering event, `<conditionExpression>`
//!   is the guard expression.
//!
//! `abe:irElementRef` / `abe:irTransition` are **custom extension fields** of this backend:
//! activity nodes without `irElementRef` are reported as "not mapped to an IR Action" in cross-model checks
//! (corresponding to POC-005 of ABE-ENG-001 §12.4). For hand-written sequence flows without `irTransition`,
//! endpoints are treated as IR state identifiers after stripping the `State_` prefix, and guards / action references remain empty.
//!
//! Guard text is carried by the text of `<conditionExpression>`; on reading, it is unescaped per XML rules and
//! trimmed of leading and trailing whitespace (XML text nodes do not preserve indentation).

use abe_core::StableId;
use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode};
use abe_domain::StateKind;
use abe_model::{
    InteractionNode, ModelAst, ModelDocument, ModelNode, ModelNodeKind, StateNode, TransitionNode,
};
use quick_xml::events::Event;
use quick_xml::Reader;

/// Local name of the extension element (maps back to an IR element).
const IR_ELEMENT_REF: &str = "irElementRef";
/// Local name of the extension element (maps back to an IR transition).
const IR_TRANSITION: &str = "irTransition";
/// Guard expression element.
const CONDITION_EXPRESSION: &str = "conditionExpression";
/// Identifier prefix for state flow nodes.
const STATE_NODE_PREFIX: &str = "State_";

/// The state flow node currently being parsed.
struct PendingState {
    id: String,
    name: String,
    ir_id: Option<String>,
    state_kind: Option<String>,
    is_end_event: bool,
    is_start_event: bool,
}

/// The sequence flow currently being parsed.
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

/// Parses BPMN XML into an internal AST.
///
/// Returns `Err(Vec<Diagnostic>)` when blocking diagnostics (`Severity::Error`) exist, without handing out
/// a half-built document; returns `Ok` when there are only warnings, attaching the warnings to
/// [`ModelDocument::diagnostics`] (ABE-ENG-001 §10).
pub fn parse_bpmn(content: &str) -> Result<ModelDocument, Vec<Diagnostic>> {
    let mut diagnostics = Vec::new();
    let mut states: Vec<StateNode> = Vec::new();
    let mut transitions: Vec<TransitionNode> = Vec::new();
    let mut activities: Vec<InteractionNode> = Vec::new();

    let mut reader = Reader::from_str(content);
    // `trim_text` is not enabled: text nodes are delivered verbatim per XML, and whitespace is trimmed by the consumer (guard text,
    // state names); otherwise whitespace on both sides of entity references would be trimmed piece by piece
    // (`attempts &gt;= 3` would become `attempts>= 3`).
    reader.config_mut().trim_text(false);

    let mut buf = Vec::new();
    // Identifier and name of the current activity (set when `<task>` starts, consumed when it ends)
    let mut activity_id: Option<String> = None;
    let mut activity_name: Option<String> = None;
    let mut activity_ir_ref: Option<String> = None;
    let mut inside_activity = false;
    // Current state flow node / sequence flow
    let mut current_state: Option<PendingState> = None;
    let mut current_flow: Option<PendingFlow> = None;
    // Whether currently inside an extension element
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
                // Self-closing elements: closed immediately after opening (`<sequenceFlow …/>`, `<abe:irElementRef …/>`).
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
                        // Text events no longer contain entity references (quick-xml 0.42 delivers `&…;`
                        // separately as `Event::GeneralRef`).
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

    // An unclosed activity node indicates a malformed document structure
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

    // Blocking diagnostics must be handed to the caller and must not be discarded in `Ok` (ABE-ENG-001 §10).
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

/// Handles start tags: sets the activity / state / sequence flow context and reads extension fields.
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

/// Handles end tags: converts the collected context into AST nodes.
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
                // The AST identifier of a state node is the **IR state identifier** (`abe:irElementRef`),
                // the BPMN element identifier `State_*` is only the local name of the flow node; without an extension, fall back to
                // stripping the `State_` prefix.
                let node_key = pending
                    .ir_id
                    .clone()
                    .unwrap_or_else(|| strip_state_prefix(&pending.id));
                match StableId::new(node_key.clone()) {
                    Ok(node_id) => {
                        // Without `stateKind`, degrade by flow node type: `<startEvent>` → initial state,
                        // `<endEvent>` → terminal state (cannot distinguish success / failure / cancellation), others → normal state.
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
                // Text may be spread across multiple `Event::Text` events; `</conditionExpression>`
                // only ends collection; the guard must be read uniformly when the sequence flow is closed.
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

/// Constructs a transition node from a sequence flow context.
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

/// `actionRefs="a,b"` → list of action identifiers (invalid identifiers are skipped, keeping parsing non-failing).
fn parse_action_refs(raw: &str) -> Vec<StableId> {
    raw.split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .filter_map(|item| StableId::new(item).ok())
        .collect()
}

/// Flow node identifier → IR state identifier (strips the `State_` prefix; returns as-is when no prefix).
fn strip_state_prefix(raw: &str) -> String {
    raw.strip_prefix(STATE_NODE_PREFIX)
        .unwrap_or(raw)
        .trim()
        .to_string()
}

/// Extension attribute vocabulary → IR `StateKind`.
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
