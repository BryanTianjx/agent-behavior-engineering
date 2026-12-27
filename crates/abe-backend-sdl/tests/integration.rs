//! `abe-backend-sdl` integration tests: generation, parsing, and validation of the IR ↔ SDL subset.
//!
//! Covers the three categories of cases required by ABE-ENG-001 §4:
//! - Positive: states / transitions / guards / actions are generated, parsed back into an internal AST, and validated;
//!   after generate → parse the `initial` / `terminal` markers are fully preserved (ABE-BUG-01 D2);
//! - Negative: malformed transition lines and illegal state identifiers must return ABE-PARSE error-level diagnostics
//!   (ABE-BUG-01 D1), and dangling state references must fail validation;
//! - Boundary: an empty IR still produces a complete STATES...END_STATESPACE skeleton, and comments and blank lines are ignored.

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

#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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

/// A state-machine IR with guards and actions.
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

/// An IR with only a skeleton and no states / transitions (boundary).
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
#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
        "missing state-space skeleton: {content}"
    );
    assert!(content.contains("state CREATED INITIAL;"));
    assert!(content.contains("state RUNNING NORMAL;"));
    assert!(content.contains("state DONE TERMINAL_SUCCESS;"));
    assert!(content.contains("END_STATESPACE;"));
    assert!(
        content.contains("transition TR-001 CREATED -> RUNNING : validate_request [guard(\"request is bounded\"), action(do_work)];"),
        "guards, actions, and transition identifiers must be preserved: {content}"
    );
    assert!(content.contains("transition TR-002 RUNNING -> DONE : unconditional;"));
    assert!(content.contains(&format!("subset {SDL_SUBSET_VERSION}")));

    let descriptor = backend.descriptor();
    assert_eq!(descriptor.backend_id, "sdl");
    assert_eq!(descriptor.external_tool.as_deref(), Some("opengeode"));
    assert!(descriptor.supports(abe_model::BackendCapability::Generate));
}

#[test]
#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
fn positive_parse_recovers_states_and_initial_terminal_flags() {
    let backend = SdlBackend::new();
    // Subset syntax (without a line-ending terminator) is a form the parser declares support for.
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
        "valid input should not produce parsing diagnostics: {:?}",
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
#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
        "the trigger must be preserved: {}",
        first.trigger
    );
}

#[test]
#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
fn positive_round_trip_preserves_initial_and_terminal_flags() {
    // ABE-BUG-01 D2: the generator outputs `state CREATED INITIAL;`, so the parser must first strip the line-ending
    // terminator before judging the kind, otherwise `initial` is lost after generate → parse.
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
        "generate → parse must preserve the INITIAL marker: {:?}",
        document.ast.states
    );
    assert!(!created.terminal);
    let done = document.ast.state("DONE").expect("DONE parsed");
    assert!(done.terminal, "the terminal marker must be preserved");
    assert!(!done.initial);
    let running = document.ast.state("RUNNING").expect("RUNNING parsed");
    assert!(!running.initial && !running.terminal);
    assert!(
        document.diagnostics.is_empty(),
        "valid generated output should not produce parsing diagnostics: {:?}",
        document.diagnostics
    );
}

#[test]
#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
        "the model after generate → parse must be self-consistent: {:?}",
        report.diagnostics
    );
    assert!(report.diagnostics.is_empty());
}

#[test]
#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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

    assert!(
        !report.passed,
        "dangling state references must fail validation"
    );
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(report.diagnostics[0].severity, Severity::Error);
    assert_eq!(report.diagnostics[0].code.to_string(), "ABE-MAP-004");
    assert!(report.diagnostics[0]
        .element_refs
        .contains(&"TR-BAD".to_string()));
}

#[test]
#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
fn negative_parse_malformed_transition_returns_parse_error() {
    // Negative input: `transition A ->` (missing target state).
    //
    // ABE-BUG-01 D1: `parse` used to push ABE-PARSE-002 into internal `diagnostics` and still return
    // `Ok`, discarding the diagnostic. Now blocking diagnostics must go through `Err`: no transition is fabricated, and
    // the caller is not allowed to treat malformed input as a successful parse.
    let backend = SdlBackend::new();
    let diagnostics = backend
        .parse(
            &artifact("STATESPACE\n  transition A ->\nEND_STATESPACE;"),
            &ParseOptions::default(),
        )
        .expect_err("malformed transition line must return an Err diagnostic");

    assert_eq!(
        diagnostics.len(),
        1,
        "only one diagnostic expected: {:?}",
        diagnostics
    );
    assert_eq!(diagnostics[0].code.to_string(), "ABE-PARSE-002");
    assert_eq!(diagnostics[0].severity, Severity::Error);
    assert!(diagnostics[0].is_blocking());
}

#[test]
#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
fn negative_parse_rejects_illegal_state_identifier() {
    let backend = SdlBackend::new();
    let result = backend.parse(
        &artifact("STATESPACE\n  state bad$id NORMAL;\nEND_STATESPACE;"),
        &ParseOptions::default(),
    );

    let diagnostics = result.expect_err("illegal state identifier must return an Err diagnostic");
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].severity, Severity::Error);
    assert_eq!(diagnostics[0].code.to_string(), "ABE-PARSE-001");
}

#[test]
#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
        "must not fabricate state lines when there are no states: {content}"
    );
    assert!(!content.contains("transition "));
    assert!(generated.diagnostics.is_empty());
}

#[test]
#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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

/// QA-R2-002: `split_suffix_items` recognizes only an **unescaped** `"` as a quote boundary.
///
/// `escape_quoted` escapes `"` in guard text as `\"`; if the splitter counts these escaped quotes too,
/// then when guard text has an odd number of `"`, `in_quote` converges to `true` and the whole effects suffix is no longer
/// split on top-level commas, `strip_guard` / `strip_action` both fail to match → `guard=None`,
/// `action_refs=[]`, leaving only one `unknown SDL effect` warning (the AST silently loses semantics).
#[test]
#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
fn boundary_guard_escaped_quotes_keep_guard_and_action_refs() {
    let backend = SdlBackend::new();
    // (case name, effects-suffix fragment, expected restored guard text).
    // Counts of escaped quotes: 0 / 0 / 1 / 3 (odd — the defect trigger condition) / one group each of backslashes.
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
            failures.push(format!("{name}: transition must be parsed (SDL: {text})"));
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
                "{name}: guard text must be restored verbatim, got {:?}, expected {:?} (SDL: {text})",
                transition.guard, expected_guard
            ));
        }
        if actions != vec!["do_work"] {
            failures.push(format!(
                "{name}: action_refs must not be lost, got {actions:?} (SDL: {text})"
            ));
        }
        if transition.trigger != "go" {
            failures.push(format!(
                "{name}: effects suffix must not be mixed into the trigger, got {:?} (SDL: {text})",
                transition.trigger
            ));
        }
        if !document.diagnostics.is_empty() {
            failures.push(format!(
                "{name}: a valid effects suffix should not produce diagnostics: {:?}",
                document.diagnostics
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "{} boundary cases produced {} assertion failures:\n{}",
        cases.len(),
        failures.len(),
        failures.join("\n")
    );
}

/// `escape_quoted` (generator.rs) and `unescape_quoted` (parser.rs) must be symmetric for `\` and `"`
/// combinations: after generate → parse the guard text is restored verbatim and action references are not lost.
#[test]
#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
            "guard text must be equivalent across the round trip verbatim (generated: {})",
            generated.artifact.content
        );
        assert_eq!(
            transition
                .action_refs
                .iter()
                .map(|a| a.as_str())
                .collect::<Vec<_>>(),
            vec!["do_work"],
            "action references must not be lost across the round trip (generated: {})",
            generated.artifact.content
        );
        assert!(
            document.diagnostics.is_empty(),
            "the generated artifact must parse without diagnostics: {:?}",
            document.diagnostics
        );
    }
}

/// The input of the QA probe `quoted-guard-odd(1 quote)` is byte-for-byte `guard("say \"hi\")`:
/// even the closing **structural quote** is escaped, so the string never closes (`escape_quoted` on guard `say "hi`
/// produces `guard("say \"hi")`, covered by the previous case).
///
/// Such an unbalanced input cannot be "fixed" — the splitter must degrade to **one warning with no panic**,
/// it must neither treat a partial suffix as a valid effect nor discard the entire transition line.
#[test]
#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
        .expect("an unclosed quote is not a blocking-level diagnostic");

    assert_eq!(
        document.ast.transitions.len(),
        1,
        "the entire transition line must not be discarded"
    );
    let transition = &document.ast.transitions[0];
    assert_eq!(
        transition.trigger, "go",
        "the trigger is parsed before the effects suffix"
    );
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
