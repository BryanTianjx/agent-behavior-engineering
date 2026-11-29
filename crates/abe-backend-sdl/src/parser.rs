//! SDL 子集解析器。
//!
//! 只支持本 crate 冻结的子集；不引入 ANTLR 运行时（首期以纯 Rust 解析实现，
//! 后续按 ABE-ENG-001 §4 切换为 ANTLR4 Grammar / Parser Adapter）。
//!
//! 本子集识别的行形态：
//!
//! - `state <STATE-ID> <KIND>;` —— `KIND` ∈ {`INITIAL`, `NORMAL`, `WAITING`,
//!   `TERMINAL_SUCCESS`, `TERMINAL_FAILURE`, `TERMINAL_CANCELLED`}，映射为
//!   IR [`StateKind`] 的六个取值（不再压成两位）；
//! - `transition [<TRANSITION-ID>] <SOURCE> -> <TARGET> : <TRIGGER> [<effects>];`
//!   —— `<effects>` 是逗号分隔的 `guard("…")` / `action(<id>)`，与触发事件**分离**；
//!   没有标识时节点标识退化为 `transition:unnamed`（旧形态的多条转换会共用同一
//!   节点标识 —— 这是该形态的已知退化；生成物恒带标识，子集 0.2.0，无标识形态
//!   即 0.1.0 产物）。
//!
//! 标识可省略使读取器同时兼容 0.1.0 与 0.2.0 产物；**写出**只用 0.2.0 形态。
//! 反过来，0.1.0 时代的读取器（`2a15b37` 的 `SdlBackend::parse`）解析 0.2.0 产物会
//! 返回 `Err` + 8 条 Parse error（`invalid SDL transition identifier`）—— 明确拒绝，
//! 因此新版输出需要新版读取器（QA-R2-003，探针实测见本卡证据包）。

use abe_core::StableId;
use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode};
use abe_domain::StateKind;
use abe_model::{ModelAst, ModelDocument, ModelNode, ModelNodeKind, StateNode, TransitionNode};

/// 状态行前缀。
const STATE_PREFIX: &str = "state ";
/// 转换行前缀。
const TRANSITION_PREFIX: &str = "transition ";
/// 效果后缀里守卫的标记。
const GUARD_MARKER: &str = "guard(";
/// 效果后缀里动作的标记。
const ACTION_MARKER: &str = "action(";

/// 解析 SDL 文本为内部 AST。
///
/// 存在阻断级诊断（`Severity::Error`）时返回 `Err(Vec<Diagnostic>)`，不交出
/// 半成品文档；只有告警时返回 `Ok`，并把告警挂在
/// [`ModelDocument::diagnostics`] 上（ABE-ENG-001 §10：错误状态不得通过空报告
/// 或默认成功掩盖）。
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

    // 阻断级诊断必须交给调用方，不得在 `Ok` 里被丢弃（ABE-ENG-001 §10）。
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

/// 解析一行状态声明。
fn parse_state(
    rest: &str,
    line_number: usize,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<StateNode> {
    // 生成器的状态行以 `;` 结尾（`state CREATED INITIAL;`），解析器必须先剥离
    // 行尾终止符，否则种类会被读成 `INITIAL;`（ABE-BUG-01 D2）。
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
            // 未知种类：保留旧的两位语义（不阻断），但把它报告出来 ——
            // 静默把未知种类当成 NORMAL 会让状态机语义悄悄变化。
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

/// 解析一行转换声明。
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

    // `->` 之前允许一个可选的转换标识：`transition TR-001 CREATED -> READY : …`。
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

    // 触发事件与效果后缀分离：`[guard("…"), action(…)…]` 是效果，不是 trigger。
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

/// SDL 状态种类关键字 → IR `StateKind`。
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

/// 按顶层逗号切分效果后缀（忽略引号与括号内的逗号）。
///
/// 只有**未转义**的 `"` 才是引号边界：`generator::escape_quoted` 会把守卫文本里的
/// `"` 写成 `\"`、`\` 写成 `\\`，把这些转义引号也计入会让引号状态收敛到错误值，
/// 于是含奇数个 `"` 的守卫会吞掉整段后缀（`guard` / `action_refs` 静默丢语义）。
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

/// `guard("…")` 的内层文本；形态不匹配时返回 `None`。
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

/// `action(…)` 的内层文本；形态不匹配时返回 `None`。
fn strip_action(item: &str) -> Option<String> {
    let inner = item.strip_prefix(ACTION_MARKER)?.strip_suffix(')')?;
    Some(inner.trim().to_string())
}

/// 还原 `guard("…")` 里被转义的引号与反斜杠。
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
