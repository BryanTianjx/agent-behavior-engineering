//! MSC subset parser.
//!
//! Supports only the subset frozen by this crate; no ANTLR runtime is introduced (the first phase uses a pure Rust parser,
//! later switching to an ANTLR4 Grammar / Parser Adapter per ABE-ENG-001 §4).
//!
//! Line forms recognized by this subset:
//!
//! - declaration and separator lines such as `msc` / `---` / `hscale auto`: produce no AST nodes;
//! - `<participant-id> [<display name>]`: participant declarations, entering
//!   [`ModelAst::participants`] (identifier + display name + declaration order are all recoverable);
//! - `message <MSG-ID> <sender> => <receiver> : <NAME>`: messages with an IR message identifier
//!   (the generated artifact always uses this form; the identifier is traceable to IR `MSG-*`; subset 0.2.0);
//! - `<sender> => <receiver> : <NAME>`: the legacy form without an identifier (subset 0.1.0),
//!   whose node identifier degrades to `message:<NAME>` (same-named messages merge into one node — this is a known
//!   degradation of that form, which the generator never produces).
//!
//! Both forms are accepted: the reader is compatible with both 0.1.0 and 0.2.0 artifacts; **writing** uses only the 0.2.0
//! form, so a 0.1.0 reader cannot correctly parse this crate's 0.2.0 output (QA-R2-003).

use abe_core::StableId;
use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode};
use abe_model::{InteractionNode, ModelAst, ModelDocument, ModelNode, ModelNodeKind};

/// Declaration / directive keywords in the MSC subset.
///
/// These lines start with a keyword and are semantically not participant declarations. Without this line-type discrimination,
/// the `hscale auto` in the generated artifact would be registered as a participant named `hscale` (ABE-BUG-01 D3).
const MSC_DIRECTIVES: [&str; 8] = [
    "msc", "endmsc", "hscale", "vscale", "height", "width", "scale", "time",
];

/// Message identifier prefix keyword (`message MSG-001 agent => tool : READ_REQUEST`).
const MESSAGE_KEYWORD: &str = "message";

/// Whether a line is an MSC declaration / directive line (first word matches [`MSC_DIRECTIVES`]).
fn is_msc_directive(line: &str) -> bool {
    let first = line.split_whitespace().next().unwrap_or_default();
    MSC_DIRECTIVES.contains(&first)
}

/// Shape discrimination for participant declaration lines: `<id> [<display name>]`.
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

/// Parses MSC text into an internal AST.
///
/// Returns `Err(Vec<Diagnostic>)` when blocking diagnostics (`Severity::Error`) exist, without handing out
/// a half-built document; returns `Ok` when there are only warnings, attaching the warnings to
/// [`ModelDocument::diagnostics`] (ABE-ENG-001 §10: error states must not be masked
/// by an empty report or a default success).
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

        // Message identifier (optional): `message <MSG-ID> <sender> => <receiver> : <NAME>`.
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
            // Of the form `sender => receiver : NAME`
            // The sender is to the left of `=>`, and the receiver is before the colon on the right.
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
                // Undeclared endpoints are registered in order of first appearance, ensuring the participant view at least does not lose participant identities.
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
            // Declaration / directive lines such as `hscale auto`: not participants and produce no AST nodes.
            continue;
        } else {
            // participant declaration line: `<id> [<display name>]`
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

    // Blocking diagnostics must be handed to the caller and must not be discarded in `Ok` (ABE-ENG-001 §10).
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
