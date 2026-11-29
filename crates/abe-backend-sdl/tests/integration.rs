//! `abe-backend-sdl` 集成测试：IR ↔ SDL 子集的生成、解析与校验。
//!
//! 覆盖 ABE-ENG-001 §4 要求的三类用例：
//! - 正向：状态 / 转换 / 守卫 / 动作被生成，解析回内部 AST，校验通过；
//!   generate → parse 后 `initial` / `terminal` 标记完整保留（ABE-BUG-01 D2）；
//! - 负向：格式错误的转换行与非法状态标识必须返回 ABE-PARSE 的 error 级诊断
//!   （ABE-BUG-01 D1），悬空状态引用必须校验失败；
//! - 边界：空 IR 仍产出完整 STATES...END_STATESPACE 骨架、注释与空行被忽略。

use std::collections::BTreeMap;

use abe_core::{Digest, Severity, StableId, Version};
use abe_domain::{
    Actor, ActorKind, AgentDefinition, AgentKind, BehaviorAction, BehaviorState, RiskClass,
    StateKind, TransitionGuard,
};
use abe_ir::{
    BehaviorTransition, CanonicalIrPackage, ElementRef, ElementRefKind, TransitionTrigger,
};
use abe_model::{
    BackendOptions, ModelArtifact, ModelArtifactKind, ModelAst, ModelBackend, ModelDocument,
    ModelNode, ModelNodeKind, ParseOptions, TransitionNode,
};

use abe_backend_sdl::{SdlBackend, SDL_SUBSET_VERSION};

fn id(raw: &str) -> StableId {
    StableId::new(raw).expect("valid stable id")
}

fn state(state_id: &str, kind: StateKind) -> BehaviorState {
    BehaviorState {
        state_id: id(state_id),
        name: state_id.to_string(),
        kind,
        requirement_refs: Vec::new(),
    }
}

/// 一份带守卫与动作的状态机 IR。
fn ir_with_states() -> CanonicalIrPackage {
    let mut guarded = BehaviorTransition::new(
        id("TR-001"),
        id("CREATED"),
        id("RUNNING"),
        TransitionTrigger::Event("validate_request".to_string()),
    );
    guarded.guard = Some(TransitionGuard::new("request is bounded"));
    guarded.action_refs = vec![ElementRef::new(ElementRefKind::Action, &id("do_work"))];

    let finish = BehaviorTransition::new(
        id("TR-002"),
        id("RUNNING"),
        id("DONE"),
        TransitionTrigger::Unconditional,
    );

    CanonicalIrPackage {
        package_id: id("pkg:tool-agent"),
        schema_version: Version::new(0, 1, 0),
        behavior_version: Version::new(0, 1, 0),
        project_id: id("project:tool-agent"),
        agent_definition: AgentDefinition::new(
            id("agent:tool-agent"),
            "Bounded Tool Agent",
            AgentKind::SimpleTool,
            "0.1.0",
        ),
        requirements: Vec::new(),
        actors: vec![Actor::new(id("agent"), "Tool Agent", ActorKind::Agent)],
        goals: Vec::new(),
        tasks: Vec::new(),
        actions: vec![BehaviorAction::new(
            id("do_work"),
            id("agent"),
            "do_work",
            RiskClass::Low,
        )],
        states: vec![
            state("CREATED", StateKind::Initial),
            state("RUNNING", StateKind::Normal),
            state("DONE", StateKind::TerminalSuccess),
        ],
        transitions: vec![guarded, finish],
        interactions: Vec::new(),
        workflows: Vec::new(),
        constraints: Vec::new(),
        evidence_requirements: Vec::new(),
        resources: Vec::new(),
        messages: Vec::new(),
        trace_links: Vec::new(),
        extensions: BTreeMap::new(),
    }
}

/// 只有骨架、没有任何状态 / 转换的 IR（边界）。
fn empty_ir() -> CanonicalIrPackage {
    let mut ir = ir_with_states();
    ir.states.clear();
    ir.transitions.clear();
    ir.actions.clear();
    ir
}

fn artifact(content: &str) -> ModelArtifact {
    ModelArtifact::new(
        id("artifact:sdl:input.sdl"),
        ModelArtifactKind::Sdl,
        "sdl",
        "0.1.0",
        content,
        Digest::of_str("ir"),
        "0.1.0",
    )
}

#[test]
fn positive_generate_emits_states_transitions_and_guards() {
    let backend = SdlBackend::new();
    let ir = ir_with_states();
    let options = BackendOptions {
        target_name: Some("tool-flow.sdl".to_string()),
        extra: Vec::new(),
    };

    let generated = backend.generate(&ir, &options).expect("generate sdl");
    let content = &generated.artifact.content;

    assert_eq!(generated.artifact.kind, ModelArtifactKind::Sdl);
    assert_eq!(generated.artifact.backend_id, "sdl");
    assert_eq!(generated.artifact.source_ir_digest, ir.digest());
    assert_eq!(generated.artifact.rule_set_version, "0.1.0");
    assert!(generated.diagnostics.is_empty());

    assert!(
        content.contains("STATESPACE"),
        "缺少状态空间骨架：{content}"
    );
    assert!(content.contains("state CREATED INITIAL;"));
    assert!(content.contains("state RUNNING NORMAL;"));
    assert!(content.contains("state DONE TERMINAL_SUCCESS;"));
    assert!(content.contains("END_STATESPACE;"));
    assert!(
        content.contains("transition TR-001 CREATED -> RUNNING : validate_request [guard(\"request is bounded\"), action(do_work)];"),
        "守卫、动作与转换标识必须被保留：{content}"
    );
    assert!(content.contains("transition TR-002 RUNNING -> DONE : unconditional;"));
    assert!(content.contains(&format!("subset {SDL_SUBSET_VERSION}")));

    let descriptor = backend.descriptor();
    assert_eq!(descriptor.backend_id, "sdl");
    assert_eq!(descriptor.external_tool.as_deref(), Some("opengeode"));
    assert!(descriptor.supports(abe_model::BackendCapability::Generate));
}

#[test]
fn positive_parse_recovers_states_and_initial_terminal_flags() {
    let backend = SdlBackend::new();
    // 子集语法（无行尾终止符）是解析器声明支持的形式。
    let document = backend
        .parse(
            &artifact(
                "STATESPACE\n  state CREATED INITIAL\n  state RUNNING NORMAL\n  state DONE TERMINAL_SUCCESS\nEND_STATESPACE;",
            ),
            &ParseOptions::default(),
        )
        .expect("parse hand-written sdl");

    assert_eq!(document.backend_id, "sdl");
    assert_eq!(document.ast.states.len(), 3);
    assert!(
        document.diagnostics.is_empty(),
        "合法输入不应产生解析诊断：{:?}",
        document.diagnostics
    );

    let created = document.ast.state("CREATED").expect("CREATED parsed");
    assert!(created.initial);
    assert!(!created.terminal);
    let done = document.ast.state("DONE").expect("DONE parsed");
    assert!(done.terminal);
    assert!(!done.initial);
    let running = document.ast.state("RUNNING").expect("RUNNING parsed");
    assert!(!running.initial && !running.terminal);
}

#[test]
fn positive_parse_recovers_transitions_from_generated_content() {
    let backend = SdlBackend::new();
    let generated = backend
        .generate(&ir_with_states(), &BackendOptions::default())
        .expect("generate");
    let document = backend
        .parse(&generated.artifact, &ParseOptions::default())
        .expect("parse generated sdl");

    assert_eq!(document.ast.states.len(), 3);
    assert_eq!(document.ast.transitions.len(), 2);

    let first = &document.ast.transitions[0];
    assert_eq!(first.source_state, id("CREATED"));
    assert_eq!(first.target_state, id("RUNNING"));
    assert!(
        first.trigger.starts_with("validate_request"),
        "触发器必须保留：{}",
        first.trigger
    );
}

#[test]
fn positive_round_trip_preserves_initial_and_terminal_flags() {
    // ABE-BUG-01 D2：生成器输出 `state CREATED INITIAL;`，解析器必须先剥离行尾
    // 终止符再判种类，否则 `initial` 在 generate → parse 后丢失。
    let backend = SdlBackend::new();
    let generated = backend
        .generate(&ir_with_states(), &BackendOptions::default())
        .expect("generate");
    let document = backend
        .parse(&generated.artifact, &ParseOptions::default())
        .expect("parse generated sdl");

    assert_eq!(document.ast.states.len(), 3);
    let created = document.ast.state("CREATED").expect("CREATED parsed");
    assert!(
        created.initial,
        "generate → parse 必须保留 INITIAL 标记：{:?}",
        document.ast.states
    );
    assert!(!created.terminal);
    let done = document.ast.state("DONE").expect("DONE parsed");
    assert!(done.terminal, "终态标记必须保留");
    assert!(!done.initial);
    let running = document.ast.state("RUNNING").expect("RUNNING parsed");
    assert!(!running.initial && !running.terminal);
    assert!(
        document.diagnostics.is_empty(),
        "合法生成物不应产生解析诊断：{:?}",
        document.diagnostics
    );
}

#[test]
fn positive_validate_accepts_model_parsed_from_generate() {
    let backend = SdlBackend::new();
    let generated = backend
        .generate(&ir_with_states(), &BackendOptions::default())
        .expect("generate");
    let document = backend
        .parse(&generated.artifact, &ParseOptions::default())
        .expect("parse");
    let report = backend.validate(&document).expect("validate");

    assert!(
        report.passed,
        "生成 → 解析后的模型必须自洽：{:?}",
        report.diagnostics
    );
    assert!(report.diagnostics.is_empty());
}

#[test]
fn negative_validate_rejects_transition_to_unknown_state() {
    let backend = SdlBackend::new();
    let document = ModelDocument {
        backend_id: "sdl".to_string(),
        backend_version: "0.1.0".to_string(),
        ast: ModelAst {
            states: Vec::new(),
            transitions: vec![TransitionNode {
                node: ModelNode {
                    node_id: id("TR-BAD"),
                    kind: ModelNodeKind::Transition,
                    name: "go".to_string(),
                    ir_element_ref: None,
                },
                source_state: id("CREATED"),
                target_state: id("MISSING"),
                trigger: "go".to_string(),
                guard: None,
                action_refs: Vec::new(),
            }],
            messages: Vec::new(),
            participants: Vec::new(),
        },
        diagnostics: Vec::new(),
    };

    let report = backend.validate(&document).expect("validate");

    assert!(!report.passed, "悬空状态引用必须校验失败");
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(report.diagnostics[0].severity, Severity::Error);
    assert_eq!(report.diagnostics[0].code.to_string(), "ABE-MAP-004");
    assert!(report.diagnostics[0]
        .element_refs
        .contains(&"TR-BAD".to_string()));
}

#[test]
fn negative_parse_malformed_transition_returns_parse_error() {
    // 负向输入：`transition A ->`（缺少目标状态）。
    //
    // ABE-BUG-01 D1：`parse` 过去向内部 `diagnostics` 推入 ABE-PARSE-002 后仍返回
    // `Ok`，诊断被丢弃。现在阻断级诊断必须走 `Err`：既不会凭空产生转换，也不
    // 允许调用方把畸形输入当成解析成功。
    let backend = SdlBackend::new();
    let diagnostics = backend
        .parse(
            &artifact("STATESPACE\n  transition A ->\nEND_STATESPACE;"),
            &ParseOptions::default(),
        )
        .expect_err("畸形转换行必须返回 Err 诊断");

    assert_eq!(diagnostics.len(), 1, "只应有一条诊断：{:?}", diagnostics);
    assert_eq!(diagnostics[0].code.to_string(), "ABE-PARSE-002");
    assert_eq!(diagnostics[0].severity, Severity::Error);
    assert!(diagnostics[0].is_blocking());
}

#[test]
fn boundary_parse_ignores_unknown_lines_without_panicking() {
    let backend = SdlBackend::new();
    let document = backend
        .parse(
            &artifact("STATESPACE\n  nonsense line here\nEND_STATESPACE;"),
            &ParseOptions::default(),
        )
        .expect("unknown lines do not panic");

    assert!(document.ast.is_empty());
}

#[test]
fn negative_parse_rejects_illegal_state_identifier() {
    let backend = SdlBackend::new();
    let result = backend.parse(
        &artifact("STATESPACE\n  state bad$id NORMAL;\nEND_STATESPACE;"),
        &ParseOptions::default(),
    );

    let diagnostics = result.expect_err("非法状态标识必须返回 Err 诊断");
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].severity, Severity::Error);
    assert_eq!(diagnostics[0].code.to_string(), "ABE-PARSE-001");
}

#[test]
fn boundary_generate_without_states_emits_complete_skeleton() {
    let backend = SdlBackend::new();
    let generated = backend
        .generate(&empty_ir(), &BackendOptions::default())
        .expect("generate empty sdl");
    let content = &generated.artifact.content;

    assert!(content.starts_with("-- SDL generated by abe-backend-sdl/"));
    assert!(content.contains("STATESPACE"));
    assert!(content.contains("END_STATESPACE;"));
    assert!(
        !content.contains("state "),
        "无状态时不得伪造状态行：{content}"
    );
    assert!(!content.contains("transition "));
    assert!(generated.diagnostics.is_empty());
}

#[test]
fn boundary_parse_ignores_comments_and_blank_lines() {
    let backend = SdlBackend::new();
    let document = backend
        .parse(
            &artifact("-- comment\n\nSTATESPACE\n  -- another comment\nEND_STATESPACE;"),
            &ParseOptions::default(),
        )
        .expect("parse");

    assert!(document.ast.is_empty());
}

/// QA-R2-002：`split_suffix_items` 只认**未转义**的 `"` 作为引号边界。
///
/// `escape_quoted` 把守卫文本里的 `"` 转义成 `\"`；若切分器把这些被转义的引号也
/// 计入，守卫文本里含奇数个 `"` 时 `in_quote` 收敛到 `true`，整段效果后缀不再被
/// 顶层逗号切分，`strip_guard` / `strip_action` 双双失配 → `guard=None`、
/// `action_refs=[]`，只留一条 `unknown SDL effect` 警告（AST 静默丢语义）。
#[test]
fn boundary_guard_escaped_quotes_keep_guard_and_action_refs() {
    let backend = SdlBackend::new();
    // (用例名, 效果后缀片段, 期望还原的守卫文本)。
    // 转义引号个数：0 / 0 / 1 / 3（奇数，正是缺陷触发条件）/ 反斜杠各一组。
    let cases = [
        (
            "quoted-guard",
            r#"guard("status == \"ready\"")"#,
            r#"status == "ready""#,
        ),
        (
            "plain-guard",
            r#"guard("status == ready")"#,
            "status == ready",
        ),
        ("one-quote", r#"guard("say \"hi")"#, r#"say "hi"#),
        ("three-quotes", r#"guard("a \"b\" c \"d")"#, r#"a "b" c "d"#),
        ("backslash", r#"guard("a \\ b")"#, r#"a \ b"#),
    ];

    let mut failures: Vec<String> = Vec::new();
    for (name, effect, expected_guard) in cases {
        let text = format!(
            "STATESPACE\n  state CREATED INITIAL\n  state RUNNING NORMAL\n  \
             transition TR-001 CREATED -> RUNNING : go [{effect}, action(do_work)]\n\
             END_STATESPACE;"
        );
        let document = backend
            .parse(&artifact(&text), &ParseOptions::default())
            .expect("parse");

        if document.ast.transitions.len() != 1 {
            failures.push(format!("{name}: 转换必须被解析（SDL: {text}）"));
            continue;
        }
        let transition = &document.ast.transitions[0];
        let actions = transition
            .action_refs
            .iter()
            .map(|a| a.as_str())
            .collect::<Vec<_>>();
        if transition.guard.as_deref() != Some(expected_guard) {
            failures.push(format!(
                "{name}: 守卫文本必须逐字还原，得到 {:?}，期望 {:?}（SDL: {text}）",
                transition.guard, expected_guard
            ));
        }
        if actions != vec!["do_work"] {
            failures.push(format!(
                "{name}: action_refs 不得丢失，得到 {actions:?}（SDL: {text}）"
            ));
        }
        if transition.trigger != "go" {
            failures.push(format!(
                "{name}: 效果后缀不得混入 trigger，得到 {:?}（SDL: {text}）",
                transition.trigger
            ));
        }
        if !document.diagnostics.is_empty() {
            failures.push(format!(
                "{name}: 合法效果后缀不应产生诊断：{:?}",
                document.diagnostics
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "{} 组边界输入中有 {} 组未通过：\n{}",
        cases.len(),
        failures.len(),
        failures.join("\n")
    );
}

/// `escape_quoted`（generator.rs）与 `unescape_quoted`（parser.rs）对 `\` 与 `"`
/// 的组合必须对称：generate → parse 后守卫文本逐字恢复，动作引用不丢。
#[test]
fn positive_round_trip_preserves_guard_quotes_and_backslashes() {
    let backend = SdlBackend::new();
    let guard_texts = [
        r#"status == "ready""#,
        r#"say "hi"#,
        r#"a "b" c "d""#,
        r#"a "b" c "d"#,
        r"a \ b",
        r"trailing \",
        r#"mix \\ \" both"#,
    ];

    for guard_text in guard_texts {
        let mut ir = ir_with_states();
        ir.transitions[0].guard = Some(TransitionGuard::new(guard_text));

        let generated = backend
            .generate(&ir, &BackendOptions::default())
            .expect("generate");
        let document = backend
            .parse(&generated.artifact, &ParseOptions::default())
            .expect("parse generated sdl");

        let transition = &document.ast.transitions[0];
        assert_eq!(
            transition.guard.as_deref(),
            Some(guard_text),
            "守卫文本往返必须逐字等价（生成物：{}）",
            generated.artifact.content
        );
        assert_eq!(
            transition
                .action_refs
                .iter()
                .map(|a| a.as_str())
                .collect::<Vec<_>>(),
            vec!["do_work"],
            "动作引用往返不得丢失（生成物：{}）",
            generated.artifact.content
        );
        assert!(
            document.diagnostics.is_empty(),
            "生成物必须可无诊断地解析：{:?}",
            document.diagnostics
        );
    }
}

/// QA 探针 `quoted-guard-odd(1 quote)` 的输入逐字节是 `guard("say \"hi\")`：
/// 连收尾的**结构引号**也被转义，字符串永不闭合（`escape_quoted` 对守卫 `say "hi`
/// 的产物是 `guard("say \"hi")`，由上一条用例覆盖）。
///
/// 这种不平衡输入不能"修好"——切分器必须退化为**一条 warning 且不 panic**，
/// 既不得把半截后缀当成合法效果，也不得把转换整行丢掉。
#[test]
fn boundary_unterminated_guard_quote_degrades_to_warning() {
    let backend = SdlBackend::new();
    let document = backend
        .parse(
            &artifact(
                "STATESPACE\n  state CREATED INITIAL\n  state RUNNING NORMAL\n  \
                 transition TR-001 CREATED -> RUNNING : go [guard(\"say \\\"hi\\\"), action(do_work)]\n\
                 END_STATESPACE;",
            ),
            &ParseOptions::default(),
        )
        .expect("未闭合引号不是阻断级诊断");

    assert_eq!(document.ast.transitions.len(), 1, "整行转换不得被丢弃");
    let transition = &document.ast.transitions[0];
    assert_eq!(transition.trigger, "go", "触发器在效果后缀之前解析");
    assert_eq!(transition.guard, None);
    assert!(transition.action_refs.is_empty());
    assert_eq!(document.diagnostics.len(), 1, "{:?}", document.diagnostics);
    assert_eq!(document.diagnostics[0].severity, Severity::Warning);
    assert!(
        document.diagnostics[0]
            .message
            .contains("unknown SDL effect"),
        "{:?}",
        document.diagnostics[0]
    );
}
