//! SDL subset parser.
//!
//! Supports only the subset frozen by this crate; no ANTLR runtime is introduced (the first phase uses a pure Rust parser,
//! later switching to an ANTLR4 Grammar / Parser Adapter per ABE-ENG-001 §4).
//!
//! Line forms recognized by this subset:
//!
//! - `state <STATE-ID> <KIND>;` —— `KIND` ∈ {`INITIAL`, `NORMAL`, `WAITING`,
//!   `TERMINAL_SUCCESS`, `TERMINAL_FAILURE`, `TERMINAL_CANCELLED`}, mapped to
//!   the six values of IR [`StateKind`] (no longer compressed into two digits);
//! - `transition [<TRANSITION-ID>] <SOURCE> -> <TARGET> : <TRIGGER> [<effects>];`
//!   — `<effects>` is a comma-separated list of `guard("…")` / `action(<id>)`, **separate** from the trigger event;
//!   without an identifier, the node identifier degrades to `transition:unnamed` (multiple transitions share the same
//!   node identifier — a known degradation of that form; the generated artifact always carries an identifier (subset 0.2.0), while the identifier-free form
//!   is a 0.1.0 artifact).
//!
//! The optional identifier lets the reader accept both 0.1.0 and 0.2.0 artifacts; **writing** uses only the 0.2.0 form.
//! Conversely, the 0.1.0-era reader (`2a15b37`'s `SdlBackend::parse`) parsing 0.2.0 output will
//! return `Err` + 8 Parse errors (`invalid SDL transition identifier`) — an explicit rejection,
//! so new output needs a new reader (QA-R2-003; see this card's evidence bundle for probe measurements).

use abe_core::StableId;
use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode};
use abe_domain::StateKind;
use abe_model::{ModelAst, ModelDocument, ModelNode, ModelNodeKind, StateNode, TransitionNode};

/// State line prefix.
const STATE_PREFIX: &str = "state ";
/// Transition line prefix.
const TRANSITION_PREFIX: &str = "transition ";
/// Marker for a guard in the effects suffix.
const GUARD_MARKER: &str = "guard(";
/// Marker for an action in the effects suffix.
const ACTION_MARKER: &str = "action(";

/// Parses SDL text into an internal AST.
///
/// Returns `Err(Vec<Diagnostic>)` when blocking diagnostics (`Severity::Error`) exist, without handing out
/// a half-built document; returns `Ok` when there are only warnings, attaching the warnings to
/// [`ModelDocument::diagnostics`] (ABE-ENG-001 §10: error states must not be masked
/// by an empty report or a default success).
pub fn parse_sdl(content: &str) -> Result<ModelDocument, Vec<Diagnostic>> {
    let mut diagnostics = Vec::new();
    let mut states = Vec::new();
    let mut transitions = Vec::new();

    for (line_no, raw_line) in content.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("--") {
            continue;
        }
        let line_number = line_no + 1;
        if let Some(rest) = line.strip_prefix(STATE_PREFIX) {
            if let Some(state) = parse_state(rest, line_number, &mut diagnostics) {
                states.push(state);
            }
        } else if let Some(rest) = line.strip_prefix(TRANSITION_PREFIX) {
            if let Some(transition) = parse_transition(rest, line_number, &mut diagnostics) {
                transitions.push(transition);
            }
        }
    }

    // Blocking diagnostics must be handed to the caller and must not be discarded in `Ok` (ABE-ENG-001 §10).
    if diagnostics.iter().any(Diagnostic::is_blocking) {
        return Err(diagnostics);
    }

    Ok(ModelDocument {
        backend_id: "sdl".to_string(),
        backend_version: env!("CARGO_PKG_VERSION").to_string(),
        ast: ModelAst {
            states,
            transitions,
            messages: Vec::new(),
            participants: Vec::new(),
        },
        diagnostics,
    })
}

/// Parses a single state declaration line.
fn parse_state(
    rest: &str,
    line_number: usize,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<StateNode> {
    // The generator's state lines end with `;` (`state CREATED INITIAL;`); the parser must first strip
    // the line-ending terminator, otherwise the kind would be read as `INITIAL;` (ABE-BUG-01 D2).
    let rest = rest.trim().trim_end_matches(';').trim();
    let mut parts = rest.split_whitespace();
    let Some(id) = parts.next() else {
        diagnostics.push(parse_error(
            1,
            format!("malformed SDL state at line {line_number}: `state {rest}`"),
            "use the `state <ID> <KIND>` form",
        ));
        return None;
    };
    let token = parts.next().unwrap_or("NORMAL");
    let node_id = match StableId::new(id) {
        Ok(node_id) => node_id,
        Err(error) => {
            diagnostics.push(parse_error(
                1,
                format!("invalid SDL state id at line {line_number}: {error}"),
                "use a stable identifier for the state",
            ));
            return None;
        }
    };

    let (kind, initial, terminal) = match state_kind_from_token(token) {
        Some(kind) => (Some(kind), kind == StateKind::Initial, kind.is_terminal()),
        None => {
            // Unknown kind: retain the old two-digit semantics (non-blocking), but report it —
            // silently treating an unknown kind as NORMAL would quietly change the state-machine semantics.
            diagnostics.push(
                Diagnostic::warning(
                    DiagnosticCode::new(DiagnosticCategory::Parse, 5),
                    format!("unknown SDL state kind `{token}` at line {line_number}"),
                )
                .remediation(
                    "use INITIAL, NORMAL, WAITING, TERMINAL_SUCCESS, TERMINAL_FAILURE or \
                     TERMINAL_CANCELLED",
                )
                .build(),
            );
            (None, token == "INITIAL", token.starts_with("TERMINAL"))
        }
    };

    Some(StateNode {
        node: ModelNode {
            node_id: node_id.clone(),
            kind: ModelNodeKind::State,
            name: id.to_string(),
            ir_element_ref: Some(node_id),
        },
        initial,
        terminal,
        kind,
    })
}

/// Parses a single transition declaration line.
fn parse_transition(
    rest: &str,
    line_number: usize,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<TransitionNode> {
    let rest = rest.trim().trim_end_matches(';').trim();
    let Some((before_arrow, after_arrow)) = rest.split_once("->") else {
        diagnostics.push(parse_error(
            2,
            format!("malformed SDL transition at line {line_number}: `transition {rest}`"),
            "use the `transition <SOURCE> -> <TARGET> : <TRIGGER>` form",
        ));
        return None;
    };

    // An optional transition identifier is allowed before `->`: `transition TR-001 CREATED -> READY : …`.
    let mut head = before_arrow.split_whitespace();
    let first = head.next();
    let second = head.next();
    let third = head.next();
    let (declared_id, source) = match (first, second, third) {
        (Some(source), None, None) => (None, source),
        (Some(identifier), Some(source), None) => (Some(identifier), source),
        _ => {
            diagnostics.push(parse_error(
                2,
                format!("malformed SDL transition at line {line_number}: `transition {rest}`"),
                "use the `transition [<ID>] <SOURCE> -> <TARGET> : <TRIGGER>` form",
            ));
            return None;
        }
    };

    let Some((target_raw, effect_raw)) = after_arrow.split_once(':') else {
        diagnostics.push(parse_error(
            2,
            format!("malformed SDL transition at line {line_number}: missing `:` trigger"),
            "use the `transition <SOURCE> -> <TARGET> : <TRIGGER>` form",
        ));
        return None;
    };
    let target = target_raw.trim();
    if source.is_empty() || target.is_empty() {
        diagnostics.push(parse_error(
            2,
            format!("malformed SDL transition at line {line_number}"),
            "declare both the source and the target state",
        ));
        return None;
    }

    let (source_id, target_id) = match (StableId::new(source), StableId::new(target)) {
        (Ok(source), Ok(target)) => (source, target),
        _ => {
            diagnostics.push(parse_error(
                3,
                format!("invalid SDL transition identifier at line {line_number}"),
                "use stable identifiers for both states",
            ));
            return None;
        }
    };

    // The trigger event is separated from the effects suffix: `[guard("…"), action(…)…]` are effects, not the trigger.
    let effect = effect_raw.trim();
    let (trigger, suffix) = match (effect.rfind(" ["), effect.ends_with(']')) {
        (Some(index), true) => (
            effect[..index].trim().to_string(),
            Some(effect[index + 2..effect.len() - 1].to_string()),
        ),
        _ => (effect.to_string(), None),
    };

    let mut guard = None;
    let mut action_refs: Vec<StableId> = Vec::new();
    if let Some(suffix) = suffix {
        for item in split_suffix_items(&suffix) {
            if let Some(inner) = strip_guard(&item) {
                guard = Some(unescape_quoted(&inner));
            } else if let Some(inner) = strip_action(&item) {
                match StableId::new(inner.trim()) {
                    Ok(action) => action_refs.push(action),
                    Err(_) => diagnostics.push(
                        Diagnostic::warning(
                            DiagnosticCode::new(DiagnosticCategory::Parse, 6),
                            format!(
                                "invalid SDL action reference at line {line_number}: `{inner}`"
                            ),
                        )
                        .remediation("use the IR action identifier")
                        .build(),
                    ),
                }
            } else if !item.is_empty() {
                diagnostics.push(
                    Diagnostic::warning(
                        DiagnosticCode::new(DiagnosticCategory::Parse, 7),
                        format!("unknown SDL effect `{item}` at line {line_number}"),
                    )
                    .remediation("use `guard(\"…\")` or `action(<id>)` inside the effect suffix")
                    .build(),
                );
            }
        }
    }

    let node_id = match declared_id {
        Some(identifier) => match StableId::new(identifier) {
            Ok(node_id) => node_id,
            Err(error) => {
                diagnostics.push(parse_error(
                    3,
                    format!("invalid SDL transition id at line {line_number}: {error}"),
                    "use a stable identifier for the transition",
                ));
                return None;
            }
        },
        None => StableId::new(format!("{source}->{target}"))
            .unwrap_or_else(|_| StableId::new("transition:unnamed").expect("static id is valid")),
    };

    Some(TransitionNode {
        node: ModelNode {
            node_id: node_id.clone(),
            kind: ModelNodeKind::Transition,
            name: trigger.clone(),
            ir_element_ref: declared_id.map(|_| node_id),
        },
        source_state: source_id,
        target_state: target_id,
        trigger,
        guard,
        action_refs,
    })
}

/// SDL state-kind keywords → IR `StateKind`.
fn state_kind_from_token(token: &str) -> Option<StateKind> {
    match token {
        "INITIAL" => Some(StateKind::Initial),
        "NORMAL" => Some(StateKind::Normal),
        "WAITING" => Some(StateKind::Waiting),
        "TERMINAL_SUCCESS" => Some(StateKind::TerminalSuccess),
        "TERMINAL_FAILURE" => Some(StateKind::TerminalFailure),
        "TERMINAL_CANCELLED" => Some(StateKind::TerminalCancelled),
        _ => None,
    }
}

/// Splits the effects suffix on top-level commas (ignoring commas inside quotes and parentheses).
///
/// Only an **unescaped** `"` is a quote boundary: `generator::escape_quoted` writes
/// `"` in guard text as `\"` and `\` as `\\`; counting these escaped quotes too would make the quote state converge to a wrong value,
/// so a guard with an odd number of `"` would swallow the whole suffix (`guard` / `action_refs` silently lose semantics).
fn split_suffix_items(suffix: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut current = String::new();
    let mut depth = 0usize;
    let mut in_quote = false;
    let mut escaped = false;

    for ch in suffix.chars() {
        if escaped {
            escaped = false;
            current.push(ch);
            continue;
        }
        match ch {
            '\\' => {
                escaped = true;
                current.push(ch);
            }
            '"' => {
                in_quote = !in_quote;
                current.push(ch);
            }
            '(' if !in_quote => {
                depth += 1;
                current.push(ch);
            }
            ')' if !in_quote => {
                depth = depth.saturating_sub(1);
                current.push(ch);
            }
            ',' if !in_quote && depth == 0 => {
                items.push(current.trim().to_string());
                current.clear();
            }
            _ => current.push(ch),
        }
    }
    if !current.trim().is_empty() {
        items.push(current.trim().to_string());
    }
    items
}

/// The inner text of `guard("…")`; returns `None` when the form does not match.
fn strip_guard(item: &str) -> Option<String> {
    let inner = item.strip_prefix(GUARD_MARKER)?.strip_suffix(')')?;
    Some(
        inner
            .trim()
            .strip_prefix('"')?
            .strip_suffix('"')?
            .to_string(),
    )
}

/// The inner text of `action(…)`; returns `None` when the form does not match.
fn strip_action(item: &str) -> Option<String> {
    let inner = item.strip_prefix(ACTION_MARKER)?.strip_suffix(')')?;
    Some(inner.trim().to_string())
}

/// Restores escaped quotes and backslashes in `guard("…")`.
fn unescape_quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some(next) => out.push(next),
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn parse_error(code: u16, message: String, remediation: &str) -> Diagnostic {
    Diagnostic::error(
        DiagnosticCode::new(DiagnosticCategory::Parse, code),
        message,
    )
    .remediation(remediation)
    .build()
}
