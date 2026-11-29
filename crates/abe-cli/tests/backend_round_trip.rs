//! Backend 往返与语义损失基线（ABE-CV-02 / ABE-CV-02-FU）。
//!
//! 本文件是 Golden 基线、往返等价性检查与逐 Backend 语义损失报告的唯一实现处。
//! 三件事在同一处定义，避免「报告、基线、测试」三处说法不同：
//!
//! 1. **Golden 基线**：固定 IR（`examples/tool-agent/canonical-ir.json`）经
//!    MSC / SDL / BPMN 生成后的规范化快照（`fixtures/golden/*.golden`）与清单
//!    （`fixtures/golden/manifest.json`）。快照用仓内固定文件实现，不引入新的
//!    测试框架依赖（卡面 out of scope 明确禁止 `insta`）。
//! 2. **往返等价性**：`IR → 模型 → AST → 语义投影`，在**声明支持的语义子集**上
//!    要求等价。子集由 [`contract_for`] 逐维度声明（比较哪些字段 / 不比较），
//!    并有负向用例证明等价性检查对被篡改的模型是**敏感**的 —— 否则「全绿」
//!    只是空转。
//! 3. **语义损失报告**：`docs/reports/backend-semantic-losses.md`。其「声明损失」
//!    小节逐条等于各 Backend 的 `BackendDescriptor.known_semantic_losses`
//!    （ABE-ENG-001 §8.2），由 `semantic_loss_report_declared_losses_match_descriptor`
//!    逐条断言；「观测缺口」小节每条都必须**逐字命中**某个声明损失
//!    （`semantic_loss_report_observed_gaps_are_tracked`），不允许「未声明」残留。
//!
//! 硬约束（卡面「基线事实」）：
//!
//! - 外部形式化工具不可用时结论必须是 `UNKNOWN`，不得映射为通过 —— 本文件不调用
//!   任何外部工具，因此**不作出**任何形式化验证结论。
//! - 「模型生成成功」不等于「模型验证通过」：往返等价只说明声明的子集在
//!   `generate → parse` 往返后保持不变，不说明模型正确、更不说明系统符合需求。
//! - 缺证据时不得判定完整符合 / 成功：未声明支持、未参与比较的维度一律显式列出
//!   （报告的「往返保真契约」与「观测缺口」两节），不做隐式丢弃
//!   （ABE-ARCH-001 §8 对 `Projection` 映射的要求）。
//!
//! 重新生成基线 / 报告：
//!
//! ```text
//! ABE_UPDATE_GOLDEN=1 cargo test -p abe-cli --test backend_round_trip
//! ABE_UPDATE_REPORT=1 cargo test -p abe-cli --test backend_round_trip
//! ```

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use abe_backend_bpmn::BpmnBackend;
use abe_backend_msc::MscBackend;
use abe_backend_sdl::SdlBackend;
use abe_core::{Digest, StableId};
use abe_domain::StateKind;
use abe_ir::CanonicalIrPackage;
use abe_model::{
    BackendCapability, BackendDescriptor, BackendOptions, ModelArtifact, ModelArtifactKind,
    ModelAst, ModelBackend, ModelDocument, ModelNodeKind, ParseOptions,
};

/// 写报告 / 清单用的宏：`writeln!` 到 `String` 不会失败。
macro_rules! push {
    ($out:expr, $($arg:tt)*) => {
        writeln!($out, $($arg)*).expect("写入 String 不会失败")
    };
}

// ---------------------------------------------------------------------------
// 路径与固定输入
// ---------------------------------------------------------------------------

/// 全部 Golden 基线、往返测试与报告共用的唯一输入 IR。
const FIXTURE_IR: &str = "examples/tool-agent/canonical-ir.json";

/// Golden 基线目录（与 `fixtures/golden/README.md` 的规则一致）。
const GOLDEN_DIR: &str = "fixtures/golden";

/// 逐 Backend 语义损失报告（本文件生成，禁止手工编辑）。
const REPORT_PATH: &str = "docs/reports/backend-semantic-losses.md";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

fn repo_path(relative: &str) -> PathBuf {
    repo_root().join(relative)
}

fn load_fixture_ir() -> CanonicalIrPackage {
    let path = repo_path(FIXTURE_IR);
    let raw = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("读取固定 IR `{path:?}` 失败：{e}"));
    CanonicalIrPackage::from_json(&raw).unwrap_or_else(|e| panic!("固定 IR 必须可解析：{e}"))
}

/// 覆盖「守卫 + 动作引用 + 六种状态种类」的补充 IR。
///
/// 固定 IR 没有守卫，只靠它无法证明 `guard` 真的被恢复；本 IR 在测试内联声明，
/// 不写进 `fixtures/golden/`（Golden 基线只对固定 IR 负责）。
const GUARDED_IR_JSON: &str = r#"{
  "package_id": "pkg:guarded",
  "schema_version": "0.1.0",
  "behavior_version": "0.1.0",
  "project_id": "project:guarded",
  "agent_definition": {
    "agent_id": "agent:guarded",
    "display_name": "Guarded Agent",
    "kind": "simple_tool",
    "behavior_version": "0.1.0"
  },
  "actors": [
    {"actor_id": "agent", "display_name": "Guarded Agent", "kind": "agent"},
    {"actor_id": "tool", "display_name": "Read-only Tool", "kind": "tool"}
  ],
  "actions": [
    {"action_id": "do_work", "actor_ref": "agent", "name": "do_work", "risk_class": "low", "retry_class": "safe"},
    {"action_id": "collect", "actor_ref": "agent", "name": "collect", "risk_class": "low", "retry_class": "safe"}
  ],
  "states": [
    {"state_id": "CREATED", "name": "CREATED", "kind": "initial"},
    {"state_id": "RUNNING", "name": "RUNNING", "kind": "normal"},
    {"state_id": "WAITING_TOOL", "name": "WAITING_TOOL", "kind": "waiting"},
    {"state_id": "DONE", "name": "DONE", "kind": "terminal_success"},
    {"state_id": "FAILED", "name": "FAILED", "kind": "terminal_failure"},
    {"state_id": "CANCELLED", "name": "CANCELLED", "kind": "terminal_cancelled"}
  ],
  "transitions": [
    {"transition_id": "TR-001", "source_state": "CREATED", "target_state": "RUNNING", "trigger": {"event": "do_work"}, "guard": "request is bounded", "action_refs": ["action:do_work"]},
    {"transition_id": "TR-002", "source_state": "RUNNING", "target_state": "WAITING_TOOL", "trigger": {"message": "message:MSG-001"}, "action_refs": ["action:do_work", "action:collect"]},
    {"transition_id": "TR-003", "source_state": "WAITING_TOOL", "target_state": "DONE", "trigger": "unconditional"},
    {"transition_id": "TR-004", "source_state": "RUNNING", "target_state": "FAILED", "trigger": {"event": "error"}, "guard": "attempts >= 3"},
    {"transition_id": "TR-005", "source_state": "RUNNING", "target_state": "CANCELLED", "trigger": {"event": "cancel"}}
  ]
}"#;

fn load_guarded_ir() -> CanonicalIrPackage {
    CanonicalIrPackage::from_json(GUARDED_IR_JSON)
        .unwrap_or_else(|e| panic!("内联守卫 IR 必须可解析：{e}"))
}

fn update_mode(variable: &str) -> bool {
    std::env::var(variable)
        .map(|value| value == "1")
        .unwrap_or(false)
}

/// 规范化输出快照：`CRLF → LF`，去掉行尾空白，文件以单个换行结尾。
///
/// 规则与 `fixtures/golden/README.md` 一致；生成器本身是确定性的
/// （`determinism = "deterministic"`），规范化只消除平台换行与行尾空白差异。
fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 1);
    for line in text.replace("\r\n", "\n").lines() {
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

fn read_text_file(path: &Path, hint: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("读取 `{path:?}` 失败：{e}；{hint}"))
}

// ---------------------------------------------------------------------------
// Backend 统一入口
// ---------------------------------------------------------------------------

/// 本基线覆盖的三个原生格式 Backend。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BackendId {
    Msc,
    Sdl,
    Bpmn,
}

impl BackendId {
    /// 全部被覆盖的 Backend（顺序即报告与清单中的顺序）。
    const ALL: [BackendId; 3] = [BackendId::Msc, BackendId::Sdl, BackendId::Bpmn];

    fn id(self) -> &'static str {
        match self {
            BackendId::Msc => "msc",
            BackendId::Sdl => "sdl",
            BackendId::Bpmn => "bpmn",
        }
    }

    fn kind(self) -> ModelArtifactKind {
        match self {
            BackendId::Msc => ModelArtifactKind::Msc,
            BackendId::Sdl => ModelArtifactKind::Sdl,
            BackendId::Bpmn => ModelArtifactKind::Bpmn,
        }
    }

    fn descriptor(self) -> BackendDescriptor {
        match self {
            BackendId::Msc => MscBackend::new().descriptor(),
            BackendId::Sdl => SdlBackend::new().descriptor(),
            BackendId::Bpmn => BpmnBackend::new().descriptor(),
        }
    }

    /// `IR → 模型`：调用 Backend 自己的生成器。
    fn generate(self, ir: &CanonicalIrPackage) -> ModelArtifact {
        let options = BackendOptions::default();
        let generated = match self {
            BackendId::Msc => MscBackend::new().generate(ir, &options),
            BackendId::Sdl => SdlBackend::new().generate(ir, &options),
            BackendId::Bpmn => BpmnBackend::new().generate(ir, &options),
        };
        generated
            .unwrap_or_else(|diagnostics| panic!("{} 生成失败：{diagnostics:?}", self.id()))
            .artifact
    }

    /// `模型 → AST`：调用 Backend 自己的解析器。
    fn parse(self, artifact: &ModelArtifact) -> ModelDocument {
        let options = ParseOptions::default();
        let parsed = match self {
            BackendId::Msc => MscBackend::new().parse(artifact, &options),
            BackendId::Sdl => SdlBackend::new().parse(artifact, &options),
            BackendId::Bpmn => BpmnBackend::new().parse(artifact, &options),
        };
        parsed.unwrap_or_else(|diagnostics| panic!("{} 解析失败：{diagnostics:?}", self.id()))
    }

    fn golden_file(self) -> String {
        format!("{}.golden", self.id())
    }

    fn round_trip_test(self) -> &'static str {
        match self {
            BackendId::Msc => "round_trip_msc_preserves_declared_semantic_subset",
            BackendId::Sdl => "round_trip_sdl_preserves_declared_semantic_subset",
            BackendId::Bpmn => "round_trip_bpmn_preserves_declared_semantic_subset",
        }
    }
}

/// 为一个任意文本构造解析输入产物（负向用例用）。
fn artifact_of(backend: BackendId, content: &str) -> ModelArtifact {
    ModelArtifact::new(
        StableId::new(format!("artifact:{}:basetest", backend.id())).expect("静态产物标识必须合法"),
        backend.kind(),
        backend.id(),
        "0.1.0",
        content,
        Digest::of_str("fixtures/golden baseline"),
        "0.1.0",
    )
}

fn capability_name(capability: BackendCapability) -> &'static str {
    match capability {
        BackendCapability::Generate => "generate",
        BackendCapability::Parse => "parse",
        BackendCapability::RoundTrip => "round_trip",
    }
}

// ---------------------------------------------------------------------------
// 语义投影：IR 侧与 AST 侧投影到同一可比较结构
// ---------------------------------------------------------------------------

/// 参与往返比较的语义维度。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dimension {
    States,
    Transitions,
    Messages,
    Activities,
    Participants,
}

impl Dimension {
    const ALL: [Dimension; 5] = [
        Dimension::States,
        Dimension::Transitions,
        Dimension::Messages,
        Dimension::Activities,
        Dimension::Participants,
    ];

    fn label(self) -> &'static str {
        match self {
            Dimension::States => "states",
            Dimension::Transitions => "transitions",
            Dimension::Messages => "messages",
            Dimension::Activities => "activities",
            Dimension::Participants => "participants",
        }
    }
}

/// 状态维度的比较字段（`id` / `initial` / `terminal` 恒比较，`kind` 可选）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct StateFields {
    /// 是否比较 IR `StateKind` 的六个取值。
    kind: bool,
}

/// 转换维度的比较字段（`source` / `target` 恒比较）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TransitionFields {
    /// 是否比较 IR 转换标识。
    id: bool,
    /// 是否比较触发事件。
    trigger: bool,
    /// 是否比较守卫表达式。
    guard: bool,
    /// 是否比较动作引用。
    action_refs: bool,
}

/// 消息维度的比较字段（`sender` / `receiver` / `name` 恒比较）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MessageFields {
    /// 是否比较 IR 消息标识（`MSG-*`）。
    id: bool,
}

/// 单个 Backend 的往返保真契约：声明哪些维度、哪些字段要求等价。
///
/// 只声明**实测保持**的子集（见各条 `round_trip_*` 用例与报告的「观测缺口」）。
/// 未列入比较的维度不是「顺便通过」，而是明确不参与等价并逐条声明为语义损失。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RoundTripContract {
    states: Option<StateFields>,
    transitions: Option<TransitionFields>,
    messages: Option<MessageFields>,
    activities: bool,
    participants: bool,
    rationale: &'static str,
}

impl RoundTripContract {
    fn compares(&self, dimension: Dimension) -> bool {
        match dimension {
            Dimension::States => self.states.is_some(),
            Dimension::Transitions => self.transitions.is_some(),
            Dimension::Messages => self.messages.is_some(),
            Dimension::Activities => self.activities,
            Dimension::Participants => self.participants,
        }
    }

    /// 至少比较一个维度：否则等价性检查是空转，绿了也没有证据价值。
    fn compared_dimensions(&self) -> Vec<Dimension> {
        Dimension::ALL
            .into_iter()
            .filter(|dimension| self.compares(*dimension))
            .collect()
    }

    /// 报告表格里「比较字段 / 说明」一列的内容（逐 Backend 精确描述）。
    fn fields_text(&self, dimension: Dimension) -> Option<String> {
        match dimension {
            Dimension::States => self.states.map(|fields| {
                if fields.kind {
                    "`id` + `kind`（IR `StateKind` 六值）+ `initial` / `terminal`（按 IR 顺序）"
                        .to_string()
                } else {
                    "`id` + `initial` + `terminal`（按 IR 顺序）".to_string()
                }
            }),
            Dimension::Transitions => self.transitions.map(|fields| {
                let mut compared = vec!["`source`", "`target`"];
                if fields.id {
                    compared.push("`id`");
                }
                if fields.trigger {
                    compared.push("`trigger`");
                }
                if fields.guard {
                    compared.push("`guard`（文本按去首尾空白比较）");
                }
                if fields.action_refs {
                    compared.push("`action_refs`");
                }
                format!("{}（按 IR 顺序）", compared.join(" + "))
            }),
            Dimension::Messages => self.messages.map(|fields| {
                if fields.id {
                    "`id`（IR `MSG-*`）+ `sender` + `receiver` + `name`（按 IR 顺序）".to_string()
                } else {
                    "`sender` + `receiver` + `name`（按 IR 顺序）".to_string()
                }
            }),
            Dimension::Activities => self
                .activities
                .then(|| "`ir_element_ref`（IR 动作标识）+ `name`（按 IR 顺序）".to_string()),
            Dimension::Participants => self
                .participants
                .then(|| "`id` + `name`（IR `display_name`）+ 声明顺序".to_string()),
        }
    }
}

fn contract_for(backend: BackendId) -> RoundTripContract {
    match backend {
        // MSC 子集承载参与者声明与消息序列：两者都要求等价，消息还比较 IR 标识。
        BackendId::Msc => RoundTripContract {
            states: None,
            transitions: None,
            messages: Some(MessageFields { id: true }),
            activities: false,
            participants: true,
            rationale: "MSC 子集输出参与者声明与消息序列（含 IR 消息标识）；\
                        states / transitions / actions 不进入模型，已逐条声明为语义损失",
        },
        // SDL 子集承载完整状态机骨架。
        BackendId::Sdl => RoundTripContract {
            states: Some(StateFields { kind: true }),
            transitions: Some(TransitionFields {
                id: true,
                trigger: true,
                guard: true,
                action_refs: true,
            }),
            messages: None,
            activities: false,
            participants: false,
            rationale: "SDL 子集输出状态机骨架：状态标识 + 精确种类，转换标识 + 端点 + \
                        触发事件 + 守卫 + 动作引用（效果后缀与触发事件已分离）",
        },
        // BPMN 子集用流程节点承载状态、顺序流承载转换、task 承载动作。
        BackendId::Bpmn => RoundTripContract {
            states: Some(StateFields { kind: true }),
            transitions: Some(TransitionFields {
                id: true,
                trigger: true,
                guard: true,
                action_refs: true,
            }),
            messages: None,
            activities: true,
            participants: false,
            rationale: "BPMN 子集用流程节点承载状态（`abe:irElementRef kind=\"state\"`）、\
                        顺序流承载转换（`abe:irTransition` 记录标识 / 端点 / 动作引用，\
                        `conditionExpression` 记录守卫）、task 承载动作",
        },
    }
}

/// 投影后的状态。
#[derive(Clone, Debug, PartialEq, Eq)]
struct ProjectedState {
    id: String,
    kind: Option<StateKind>,
    initial: bool,
    terminal: bool,
}

/// 投影后的转换。
#[derive(Clone, Debug, PartialEq, Eq)]
struct ProjectedTransition {
    id: Option<String>,
    source: String,
    target: String,
    trigger: Option<String>,
    /// `Some(None)` 表示「比较守卫且该转换没有守卫」。
    guard: Option<Option<String>>,
    action_refs: Option<Vec<String>>,
}

/// 投影后的消息。
#[derive(Clone, Debug, PartialEq, Eq)]
struct ProjectedMessage {
    id: Option<String>,
    sender: String,
    receiver: String,
    name: String,
}

/// 投影后的活动。
#[derive(Clone, Debug, PartialEq, Eq)]
struct ProjectedActivity {
    action_ref: String,
    name: String,
}

/// 投影后的参与者。
#[derive(Clone, Debug, PartialEq, Eq)]
struct ProjectedParticipant {
    id: String,
    name: String,
}

/// 语义投影：`None` 表示该维度不参与等价比较（显式省略，不隐式丢弃）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct SemanticProjection {
    states: Option<Vec<ProjectedState>>,
    transitions: Option<Vec<ProjectedTransition>>,
    messages: Option<Vec<ProjectedMessage>>,
    activities: Option<Vec<ProjectedActivity>>,
    participants: Option<Vec<ProjectedParticipant>>,
}

impl SemanticProjection {
    /// 参与比较的维度在 IR 侧必须非空：空集合之间的「相等」不构成证据。
    fn assert_not_vacuous(&self, backend: BackendId) {
        let compare: [(&str, Option<usize>); 5] = [
            ("states", self.states.as_ref().map(Vec::len)),
            ("transitions", self.transitions.as_ref().map(Vec::len)),
            ("messages", self.messages.as_ref().map(Vec::len)),
            ("activities", self.activities.as_ref().map(Vec::len)),
            ("participants", self.participants.as_ref().map(Vec::len)),
        ];
        let mut compared = 0usize;
        for (dimension, length) in compare {
            if let Some(length) = length {
                assert!(
                    length > 0,
                    "{}: 参与比较的维度 `{dimension}` 在 IR 侧为空，等价性检查是空转",
                    backend.id()
                );
                compared += 1;
            }
        }
        assert!(
            compared > 0,
            "{}: 没有任何维度参与比较，等价性检查是空转",
            backend.id()
        );
    }
}

/// 守卫文本的比较口径：生成物承载的是受控文本，行尾空白不构成语义。
fn guarded_text(text: &str) -> String {
    text.trim().to_string()
}

/// `IR → 语义投影`：只投影契约声明要比较的维度与字段，保持 IR 声明顺序。
fn project_ir(ir: &CanonicalIrPackage, contract: &RoundTripContract) -> SemanticProjection {
    SemanticProjection {
        states: contract.states.map(|fields| {
            ir.states
                .iter()
                .map(|state| ProjectedState {
                    id: state.state_id.as_str().to_string(),
                    kind: fields.kind.then_some(state.kind),
                    initial: matches!(state.kind, StateKind::Initial),
                    terminal: state.kind.is_terminal(),
                })
                .collect()
        }),
        transitions: contract.transitions.map(|fields| {
            ir.transitions
                .iter()
                .map(|transition| ProjectedTransition {
                    id: fields
                        .id
                        .then(|| transition.transition_id.as_str().to_string()),
                    source: transition.source_state.as_str().to_string(),
                    target: transition.target_state.as_str().to_string(),
                    trigger: fields
                        .trigger
                        .then(|| transition.trigger.name().to_string()),
                    guard: fields.guard.then(|| {
                        transition
                            .guard
                            .as_ref()
                            .map(|guard| guarded_text(guard.as_str()))
                    }),
                    action_refs: fields.action_refs.then(|| {
                        transition
                            .action_refs
                            .iter()
                            .map(|action_ref| action_ref.id().to_string())
                            .collect()
                    }),
                })
                .collect()
        }),
        messages: contract.messages.map(|fields| {
            ir.messages
                .iter()
                .map(|message| ProjectedMessage {
                    id: fields.id.then(|| message.message_id.as_str().to_string()),
                    sender: message.sender_ref.as_str().to_string(),
                    receiver: message.receiver_ref.as_str().to_string(),
                    name: message.name.clone(),
                })
                .collect()
        }),
        activities: contract.activities.then(|| {
            ir.actions
                .iter()
                .map(|action| ProjectedActivity {
                    action_ref: action.action_id.as_str().to_string(),
                    name: action.name.clone(),
                })
                .collect()
        }),
        participants: contract.participants.then(|| {
            ir.actors
                .iter()
                .map(|actor| ProjectedParticipant {
                    id: actor.actor_id.as_str().to_string(),
                    name: actor.display_name.clone(),
                })
                .collect()
        }),
    }
}

/// `AST → 语义投影`：与 [`project_ir`] 使用同一契约与同一字段，才可比。
fn project_ast(ast: &ModelAst, contract: &RoundTripContract) -> SemanticProjection {
    SemanticProjection {
        states: contract.states.map(|fields| {
            ast.states
                .iter()
                .map(|state| ProjectedState {
                    id: state.node.node_id.as_str().to_string(),
                    kind: fields.kind.then_some(state.kind).flatten(),
                    initial: state.initial,
                    terminal: state.terminal,
                })
                .collect()
        }),
        transitions: contract.transitions.map(|fields| {
            ast.transitions
                .iter()
                .map(|transition| ProjectedTransition {
                    id: fields
                        .id
                        .then(|| transition.node.node_id.as_str().to_string()),
                    source: transition.source_state.as_str().to_string(),
                    target: transition.target_state.as_str().to_string(),
                    trigger: fields.trigger.then(|| transition.trigger.clone()),
                    guard: fields
                        .guard
                        .then(|| transition.guard.as_deref().map(guarded_text)),
                    action_refs: fields.action_refs.then(|| {
                        transition
                            .action_refs
                            .iter()
                            .map(|action| action.as_str().to_string())
                            .collect()
                    }),
                })
                .collect()
        }),
        messages: contract.messages.map(|fields| {
            ast.messages
                .iter()
                .filter(|message| message.node.kind == ModelNodeKind::Message)
                .map(|message| ProjectedMessage {
                    id: fields.id.then(|| message.node.node_id.as_str().to_string()),
                    sender: message.sender.as_str().to_string(),
                    receiver: message.receiver.as_str().to_string(),
                    name: message.node.name.clone(),
                })
                .collect()
        }),
        activities: contract.activities.then(|| {
            ast.messages
                .iter()
                .filter(|activity| activity.node.kind == ModelNodeKind::Activity)
                .map(|activity| ProjectedActivity {
                    action_ref: activity
                        .node
                        .ir_element_ref
                        .as_ref()
                        .map(|reference| reference.as_str().to_string())
                        .unwrap_or_default(),
                    name: activity.node.name.clone(),
                })
                .collect()
        }),
        participants: contract.participants.then(|| {
            ast.participants
                .iter()
                .map(|participant| ProjectedParticipant {
                    id: participant.node_id.as_str().to_string(),
                    name: participant.name.clone(),
                })
                .collect()
        }),
    }
}

/// 执行一次完整往返并断言声明子集等价。
fn assert_round_trip_with(backend: BackendId, ir: &CanonicalIrPackage) {
    let contract = contract_for(backend);

    // 前置：契约必须至少声明一个可比维度，否则「等价性」是空转。
    let compared = contract.compared_dimensions();
    assert!(
        !compared.is_empty(),
        "{}: 往返保真契约必须至少比较一个维度",
        backend.id()
    );

    let artifact = backend.generate(ir);
    let document = backend.parse(&artifact);
    let from_ir = project_ir(ir, &contract);
    let from_ast = project_ast(&document.ast, &contract);

    // 前置：参与比较的维度在 IR 侧必须有内容，否则「相等」是空集合之间的空转。
    from_ir.assert_not_vacuous(backend);

    assert_eq!(
        from_ir,
        from_ast,
        "{}: IR → 模型 → AST → 投影 在声明子集 {:?} 上不等价（契约理由：{}）",
        backend.id(),
        compared.iter().map(|d| d.label()).collect::<Vec<_>>(),
        contract.rationale
    );
}

fn assert_round_trip(backend: BackendId) {
    assert_round_trip_with(backend, &load_fixture_ir());
}

/// 证明等价性检查对篡改**敏感**：篡改后的模型必须被判为不等价。
///
/// 没有这条用例，`assert_round_trip` 的绿色可能来自「实际上什么都没比较」。
fn assert_round_trip_detects(backend: BackendId, mutated: &str) {
    let ir = load_fixture_ir();
    let contract = contract_for(backend);
    let document = backend.parse(&artifact_of(backend, mutated));
    let from_ir = project_ir(&ir, &contract);
    let from_ast = project_ast(&document.ast, &contract);
    assert_ne!(
        from_ir,
        from_ast,
        "{}: 等价性检查对被篡改的模型不敏感（测试空转），篡改后的模型：\n{mutated}",
        backend.id()
    );
}

// ---------------------------------------------------------------------------
// Golden 基线
// ---------------------------------------------------------------------------

/// Golden 清单：把「输入 IR 摘要 / 基线文件摘要 / Backend 版本」固定在仓内，
/// 使基线过期时能被定位（而不是只报一行文本 diff）。
fn render_manifest(ir: &CanonicalIrPackage) -> String {
    let entries: Vec<serde_json::Value> = BackendId::ALL
        .iter()
        .map(|backend| {
            let artifact = backend.generate(ir);
            let golden = normalize(&artifact.content);
            serde_json::json!({
                "backend_id": backend.id(),
                "golden_file": backend.golden_file(),
                "backend_version": artifact.backend_version,
                "rule_set_version": artifact.rule_set_version,
                "artifact_digest": artifact.digest.as_str(),
                "golden_digest": Digest::of_str(&golden).as_str(),
            })
        })
        .collect();

    let manifest = serde_json::json!({
        "fixture_ir": FIXTURE_IR,
        "source_ir_digest": ir.digest().as_str(),
        "normalization": "CRLF→LF，去除行尾空白，文件以单个换行结尾",
        "digest_scope": {
            "artifact_digest": "生成器原始输出的字节摘要（与 `abe model generate` 打印的 digest 一致）",
            "golden_digest": "规范化后入库字节的摘要，可用 `sha256sum fixtures/golden/<backend>.golden` 复核",
        },
        "backends": entries,
    });
    serde_json::to_string_pretty(&manifest).expect("清单必须可序列化") + "\n"
}

fn assert_golden(backend: BackendId) {
    let ir = load_fixture_ir();
    let artifact = backend.generate(&ir);
    let generated = normalize(&artifact.content);
    let path = repo_path(GOLDEN_DIR).join(backend.golden_file());

    if update_mode("ABE_UPDATE_GOLDEN") {
        std::fs::create_dir_all(repo_path(GOLDEN_DIR)).expect("Golden 目录必须可创建");
        std::fs::write(&path, &generated).expect("Golden 基线必须可写");
    }

    let committed = read_text_file(
        &path,
        "首次生成基线请运行 `ABE_UPDATE_GOLDEN=1 cargo test -p abe-cli --test backend_round_trip`",
    );
    assert_eq!(
        committed,
        generated,
        "Golden 基线过期：`{}` 与当前生成器输出不一致。\
         Backend 输出变化必须更新基线，并在 PR 中说明语义损失是否变化（ABE-ENG-001 §14）",
        backend.golden_file()
    );
}

fn assert_golden_manifest() {
    let ir = load_fixture_ir();
    let path = repo_path(GOLDEN_DIR).join("manifest.json");

    if update_mode("ABE_UPDATE_GOLDEN") {
        std::fs::create_dir_all(repo_path(GOLDEN_DIR)).expect("Golden 目录必须可创建");
        std::fs::write(&path, render_manifest(&ir)).expect("Golden 清单必须可写");
    }

    let committed = read_text_file(
        &path,
        "首次生成清单请运行 `ABE_UPDATE_GOLDEN=1 cargo test -p abe-cli --test backend_round_trip`",
    );
    assert_eq!(
        committed,
        render_manifest(&ir),
        "Golden 清单过期：`fixtures/golden/manifest.json` 与当前生成结果不一致"
    );
}

// ---------------------------------------------------------------------------
// 观测缺口（往返测试暴露的语义损失）
// ---------------------------------------------------------------------------

/// 一条观测缺口。
///
/// `declared` 必须命中该 Backend `known_semantic_losses` 中**逐字相同**的条目：
/// 缺口要么被修复（不再出现在本清单里），要么显式声明为语义损失，不允许
/// 「观测到了但没声明」的中间状态（ABE-CV-02-FU 卡面 in scope）。
struct ObservedGap {
    dimension: &'static str,
    detail: &'static str,
    declared: &'static str,
}

fn observed_gaps(backend: BackendId) -> Vec<ObservedGap> {
    match backend {
        BackendId::Msc => vec![
            ObservedGap {
                dimension: "states / transitions / actions",
                detail: "MSC 生成物只承载参与者与消息：`states` / `transitions` / `actions` \
                         不进入模型，解析后的 AST 中 states 与 transitions 恒为空；\
                         描述符已不再声明支持这些 IR 特性，并把它们列入 `unsupported_features`。",
                declared: "IR states, transitions and actions are not represented in the MSC subset",
            },
            ObservedGap {
                dimension: "guards",
                detail: "MSC 子集没有守卫概念：IR 转换的 `guard` 不进入生成物。",
                declared: "guards are not represented in the MSC subset",
            },
            ObservedGap {
                dimension: "timing / concurrency",
                detail: "时间与并发语义不在 MSC 子集范围内。",
                declared: "timing and concurrency semantics are out of subset scope",
            },
        ],
        BackendId::Sdl => vec![
            ObservedGap {
                dimension: "state names",
                detail: "SDL 子集用状态标识代替显示名：IR `state.name` 不进入生成物，\
                         解析后按标识恢复。",
                declared: "SDL carries state identifiers only: state display names are not preserved",
            },
            ObservedGap {
                dimension: "guard expressions",
                detail: "守卫以 `guard(\"…\")` 的受控文本承载，不做表达式级保真（求值仍由 \
                         Validator / Backend 承担）。",
                declared: "SDL guard expressions are carried as opaque text",
            },
            ObservedGap {
                dimension: "concurrent regions",
                detail: "并发区域（多状态机并行）不在 SDL 子集范围内。",
                declared: "concurrent regions are out of subset scope",
            },
        ],
        BackendId::Bpmn => vec![
            ObservedGap {
                dimension: "workflow action ordering",
                detail: "`<task>` 是活动目录，不由顺序流按 IR 工作流排序：\
                         `workflows[].action_refs` 的顺序不进入 BPMN 图（状态转换图本身完整）。",
                declared: "BPMN tasks are not wired by sequence flows: IR workflow action ordering is not represented",
            },
            ObservedGap {
                dimension: "compensation / timer events",
                detail: "补偿事件与定时事件不在 BPMN 子集范围内。",
                declared: "compensation and timer events are out of subset scope",
            },
        ],
    }
}

// ---------------------------------------------------------------------------
// 语义损失报告
// ---------------------------------------------------------------------------

fn joined_descriptor_list(values: impl Iterator<Item = String>) -> String {
    let items: Vec<String> = values.map(|value| format!("`{value}`")).collect();
    if items.is_empty() {
        "（无）".to_string()
    } else {
        items.join("、")
    }
}

fn render_report(ir: &CanonicalIrPackage) -> String {
    let mut out = String::new();

    push!(out, "# Backend 语义损失报告（ABE-CV-02 / ABE-CV-02-FU）");
    push!(out, "");
    push!(
        out,
        "> **本文件由测试生成，禁止手工编辑。** 语义损失的唯一权威来源是各 Backend 的"
    );
    push!(
        out,
        "> `BackendDescriptor.known_semantic_losses`（ABE-ENG-001 §8.2）；本文件是它的可读呈现，"
    );
    push!(
        out,
        "> 外加往返保真契约与观测缺口。重新生成：`ABE_UPDATE_REPORT=1 cargo test -p abe-cli --test backend_round_trip`。"
    );
    push!(out, "");
    push!(out, "## 1. 判据");
    push!(out, "");
    push!(
        out,
        "- 语义损失的权威来源：`BackendDescriptor.known_semantic_losses`。"
    );
    push!(
        out,
        "- 一致性由两条测试钉住（`cargo test -p abe-cli --test backend_round_trip`）："
    );
    push!(
        out,
        "  1. `semantic_loss_report_declared_losses_match_descriptor`：每个 Backend 的「声明损失」\
         逐条**等于**该 Backend 描述符的 `known_semantic_losses`（顺序、文本都相同）；"
    );
    push!(
        out,
        "  2. `semantic_loss_report_is_current`：本文件与生成器输出**逐字节相同**（禁止手工修改造成两处说法不同）。"
    );
    push!(
        out,
        "- 报告的「观测缺口」每条都必须以「已声明」标注，且该条损失**逐字**出现在 \
         `known_semantic_losses` 中（`semantic_loss_report_observed_gaps_are_tracked`）：\
         缺口要么被修复，要么被显式声明，不允许「未声明」。"
    );
    push!(
        out,
        "- 本报告**不**作出「模型验证通过」的判定。往返等价只覆盖各 Backend 声明的语义子集；\
         未比较的维度在 §3.x.2 显式列出并在 §3.x.3 说明声明状态。"
    );
    push!(out, "");
    push!(out, "## 2. 基线事实");
    push!(out, "");
    push!(out, "| 项目 | 值 |");
    push!(out, "| --- | --- |");
    push!(out, "| 固定 IR | `{}` |", FIXTURE_IR);
    push!(out, "| IR 摘要（sha256） | `{}` |", ir.digest());
    push!(
        out,
        "| Golden 基线 | `fixtures/golden/{{msc,sdl,bpmn}}.golden` + `manifest.json` |"
    );
    push!(
        out,
        "| 复现生成 | `abe model generate --backend <msc\\|sdl\\|bpmn> --ir {} --output <dir>` |",
        FIXTURE_IR
    );
    push!(
        out,
        "| 网关 | `tools/scripts/abe-gate.sh`（fmt / clippy -D warnings / test / 产物归属审计） |"
    );
    push!(out, "");

    for (index, backend) in BackendId::ALL.iter().enumerate() {
        let section = index + 3;
        let descriptor = backend.descriptor();
        let contract = contract_for(*backend);

        push!(out, "## {section}. `{}`", backend.id());
        push!(out, "");
        push!(out, "| 字段 | 值 |");
        push!(out, "| --- | --- |");
        push!(out, "| backend_id | `{}` |", descriptor.backend_id);
        push!(
            out,
            "| backend_version | `{}` |",
            descriptor.backend_version
        );
        push!(
            out,
            "| supported_language_version | `{}` |",
            descriptor.supported_language_version
        );
        push!(
            out,
            "| mapping_types | {} |",
            joined_descriptor_list(descriptor.mapping_types.iter().cloned())
        );
        push!(
            out,
            "| capabilities | {} |",
            joined_descriptor_list(
                descriptor
                    .capabilities
                    .iter()
                    .map(|capability| capability_name(*capability).to_string())
            )
        );
        push!(
            out,
            "| supported_ir_features | {} |",
            joined_descriptor_list(descriptor.supported_ir_features.iter().cloned())
        );
        push!(
            out,
            "| unsupported_features | {} |",
            joined_descriptor_list(descriptor.unsupported_features.iter().cloned())
        );
        push!(
            out,
            "| external_tool | {} |",
            descriptor
                .external_tool
                .as_deref()
                .map(|tool| format!("`{tool}`"))
                .unwrap_or_else(|| "（无）".to_string())
        );
        push!(out, "| execution_mode | `{}` |", descriptor.execution_mode);
        push!(out, "| determinism | `{}` |", descriptor.determinism);
        push!(
            out,
            "| supports_diagnostic_locations | `{}` |",
            descriptor.supports_diagnostic_locations
        );
        push!(
            out,
            "| resource_limits | `{}` |",
            descriptor.resource_limits
        );
        push!(
            out,
            "| Golden 基线 | `{}/{}` |",
            GOLDEN_DIR,
            backend.golden_file()
        );
        push!(out, "| 往返测试 | `{}` |", backend.round_trip_test());
        push!(out, "");

        push!(out, "### {section}.1 声明损失（= `known_semantic_losses`）");
        push!(out, "");
        push!(out, "<!-- declared-losses:{}:start -->", backend.id());
        for (number, loss) in descriptor.known_semantic_losses.iter().enumerate() {
            push!(out, "{}. {loss}", number + 1);
        }
        push!(out, "<!-- declared-losses:{}:end -->", backend.id());
        push!(out, "");

        push!(out, "### {section}.2 往返保真契约");
        push!(out, "");
        push!(
            out,
            "测试：`{}`。理由：{}。",
            backend.round_trip_test(),
            contract.rationale
        );
        push!(out, "");
        push!(out, "| 维度 | 是否比较 | 比较字段 / 说明 |");
        push!(out, "| --- | --- | --- |");
        for dimension in Dimension::ALL {
            let (compared, fields) = match contract.fields_text(dimension) {
                Some(fields) => ("比较".to_string(), fields),
                None => (
                    "不比较".to_string(),
                    format!("见 §{section}.3 观测缺口（已声明损失）"),
                ),
            };
            push!(out, "| `{}` | {compared} | {fields} |", dimension.label());
        }
        push!(out, "");

        push!(out, "### {section}.3 观测缺口（逐条标注声明状态）");
        push!(out, "");
        for gap in observed_gaps(*backend) {
            push!(
                out,
                "- **已声明（{}）**（`{}`）：{}",
                gap.declared,
                gap.dimension,
                gap.detail
            );
        }
        push!(out, "");
    }

    push!(out, "## 6. 一致性约束");
    push!(out, "");
    push!(
        out,
        "- 每个 Backend 的「声明损失」小节与该 Backend 的 `BackendDescriptor.known_semantic_losses` \
         **逐条相等**（条数、顺序、文本都相同），由 \
         `semantic_loss_report_declared_losses_match_descriptor` 断言。\
         断言失败即视为「报告与描述符两处说法不同」，不得合并。"
    );
    push!(
        out,
        "- 本文件与 `render_report` 的输出**逐字节相同**，由 \
         `semantic_loss_report_is_current` 断言；\
         手工编辑必然失败（`ABE_UPDATE_REPORT=1` 才能重新生成）。"
    );
    push!(
        out,
        "- §3.x.3 / §4.x.3 / §5.x.3 的每条观测缺口都必须标注为「已声明（<loss>）」且该 loss \
         逐字出现在 `known_semantic_losses` 中（`semantic_loss_report_observed_gaps_are_tracked`）；\
         未修复的缺口**不得**以「未声明」状态留在报告里。"
    );
    push!(out, "");

    out
}

// ---------------------------------------------------------------------------
// 用例：Golden 基线
// ---------------------------------------------------------------------------

#[test]
fn golden_msc_matches_committed_baseline() {
    assert_golden(BackendId::Msc);
}

#[test]
fn golden_sdl_matches_committed_baseline() {
    assert_golden(BackendId::Sdl);
}

#[test]
fn golden_bpmn_matches_committed_baseline() {
    assert_golden(BackendId::Bpmn);
}

#[test]
fn golden_manifest_matches_committed_baseline() {
    assert_golden_manifest();
}

// ---------------------------------------------------------------------------
// 用例：往返等价性（IR → 模型 → AST → 语义投影）
// ---------------------------------------------------------------------------

#[test]
fn round_trip_msc_preserves_declared_semantic_subset() {
    assert_round_trip(BackendId::Msc);
}

#[test]
fn round_trip_sdl_preserves_declared_semantic_subset() {
    assert_round_trip(BackendId::Sdl);
}

#[test]
fn round_trip_bpmn_preserves_declared_semantic_subset() {
    assert_round_trip(BackendId::Bpmn);
}

#[test]
fn round_trip_sdl_preserves_guards_and_action_refs() {
    // 固定 IR 没有守卫；本用例用内联 IR 证明 `guard` / `action_refs` 真的被恢复。
    assert_round_trip_with(BackendId::Sdl, &load_guarded_ir());
}

#[test]
fn round_trip_bpmn_preserves_guards_and_action_refs() {
    assert_round_trip_with(BackendId::Bpmn, &load_guarded_ir());
}

#[test]
fn round_trip_msc_detects_mutated_model() {
    let ir = load_fixture_ir();
    let content = BackendId::Msc.generate(&ir).content;
    let mutated = content.replace(
        "agent => tool : READ_REQUEST",
        "agent => tool : READ_REQUEST_TAMPERED",
    );
    assert_ne!(content, mutated, "篡改点必须在生成物中存在");
    assert_round_trip_detects(BackendId::Msc, &mutated);
}

#[test]
fn round_trip_msc_detects_mutated_message_identity() {
    // 缺口 2 的敏感性：消息标识被篡改必须被检出（只比较名称时这条会「通过」）。
    let ir = load_fixture_ir();
    let content = BackendId::Msc.generate(&ir).content;
    let mutated = content.replace("message MSG-001 ", "message MSG-999 ");
    assert_ne!(content, mutated, "篡改点必须在生成物中存在");
    assert_round_trip_detects(BackendId::Msc, &mutated);
}

#[test]
fn round_trip_sdl_detects_mutated_model() {
    let ir = load_fixture_ir();
    let content = BackendId::Sdl.generate(&ir).content;
    // 把 READY 从 NORMAL 改成 INITIAL：initial 标记变化必须被检出。
    let mutated = content.replace("state READY NORMAL;", "state READY INITIAL;");
    assert_ne!(content, mutated, "篡改点必须在生成物中存在");
    assert_round_trip_detects(BackendId::Sdl, &mutated);
}

#[test]
fn round_trip_sdl_detects_mutated_trigger_and_effects() {
    // 缺口 4 / 5 的敏感性：触发事件与动作后缀被篡改必须被检出。
    let ir = load_fixture_ir();
    let content = BackendId::Sdl.generate(&ir).content;

    let mutated_trigger = content.replace(
        "transition TR-001 CREATED -> READY : validate_request [action(validate_request)];",
        "transition TR-001 CREATED -> READY : tampered_request [action(validate_request)];",
    );
    assert_ne!(content, mutated_trigger, "篡改点必须在生成物中存在");
    assert_round_trip_detects(BackendId::Sdl, &mutated_trigger);

    let mutated_actions = content.replace(
        "transition TR-004 WAITING_TOOL -> RUNNING : message:MSG-002 [action(dispatch_read_tool), action(collect_result)];",
        "transition TR-004 WAITING_TOOL -> RUNNING : message:MSG-002 [action(dispatch_read_tool)];",
    );
    assert_ne!(content, mutated_actions, "篡改点必须在生成物中存在");
    assert_round_trip_detects(BackendId::Sdl, &mutated_actions);
}

#[test]
fn round_trip_bpmn_detects_mutated_model() {
    let ir = load_fixture_ir();
    let content = BackendId::Bpmn.generate(&ir).content;
    // 把 validate_request 的 IR 元素引用改成不存在的动作：映射断裂必须被检出。
    let mutated = content.replace("id=\"validate_request\"/>", "id=\"tampered_action\"/>");
    assert_ne!(content, mutated, "篡改点必须在生成物中存在");
    assert_round_trip_detects(BackendId::Bpmn, &mutated);
}

#[test]
fn round_trip_bpmn_detects_mutated_transition_identity() {
    // 缺口 8 的敏感性：转换标识被篡改必须被检出（不恢复转换时这条会「通过」）。
    let ir = load_fixture_ir();
    let content = BackendId::Bpmn.generate(&ir).content;
    let mutated = content.replace(
        "<abe:irTransition id=\"TR-007\"",
        "<abe:irTransition id=\"TR-999\"",
    );
    assert_ne!(content, mutated, "篡改点必须在生成物中存在");
    assert_round_trip_detects(BackendId::Bpmn, &mutated);
}

#[test]
fn round_trip_is_deterministic() {
    let ir = load_fixture_ir();
    for backend in BackendId::ALL {
        let first = backend.generate(&ir);
        let second = backend.generate(&ir);
        assert_eq!(
            first.content,
            second.content,
            "{}: 同一 IR + 同一 Backend 版本必须产出同一内容（确定性）",
            backend.id()
        );

        let parsed_once = backend.parse(&first);
        let parsed_twice = backend.parse(&first);
        assert_eq!(
            parsed_once.ast,
            parsed_twice.ast,
            "{}: 同一产物重复解析必须得到相同 AST",
            backend.id()
        );
    }
}

// ---------------------------------------------------------------------------
// 用例：缺口修复的针对性证据（ABE-CV-02-FU）
// ---------------------------------------------------------------------------

/// 缺口 1：MSC 描述符不得声明它并不承载的 IR 特性。
#[test]
fn msc_descriptor_does_not_claim_states_or_transitions() {
    let descriptor = MscBackend::new().descriptor();
    for feature in ["states", "transitions", "actions"] {
        assert!(
            !descriptor.supported_ir_features.contains(feature),
            "MSC 生成物不承载 `{feature}`，描述符不得声明支持它"
        );
        assert!(
            descriptor.unsupported_features.contains(feature),
            "MSC 必须把 `{feature}` 显式列为不支持特性"
        );
    }
    assert!(descriptor.supported_ir_features.contains("messages"));
    assert!(descriptor.supported_ir_features.contains("actors"));
}

/// 缺口 7：三个 Backend 对「往返」的口径一致。
#[test]
fn every_backend_declares_round_trip_capability() {
    for backend in BackendId::ALL {
        let descriptor = backend.descriptor();
        assert!(
            descriptor.supports(BackendCapability::RoundTrip),
            "{}: 描述符必须声明 RoundTrip 能力（三 Backend 口径一致）",
            backend.id()
        );
        assert!(descriptor.supports(BackendCapability::Generate));
        assert!(descriptor.supports(BackendCapability::Parse));
    }
}

/// 缺口 10：BPMN 必须为**每一条** IR 转换生成顺序流，并按顺序可恢复。
#[test]
fn bpmn_sequence_flows_cover_every_ir_transition() {
    let ir = load_fixture_ir();
    let artifact = BackendId::Bpmn.generate(&ir);
    let document = BackendId::Bpmn.parse(&artifact);

    let expected: Vec<String> = ir
        .transitions
        .iter()
        .map(|transition| transition.transition_id.as_str().to_string())
        .collect();
    let actual: Vec<String> = document
        .ast
        .transitions
        .iter()
        .map(|transition| transition.node.node_id.as_str().to_string())
        .collect();

    assert_eq!(
        actual, expected,
        "BPMN 顺序流必须覆盖全部 IR 转换（含不在 workflows[].transition_refs 中的 TR-007 / TR-008）"
    );
    assert_eq!(
        document.ast.messages.len(),
        ir.actions.len(),
        "BPMN 活动目录必须与 IR 动作一一对应"
    );
}

/// 缺口 9：顺序流必须直接连接 IR 源 / 目标状态节点（而不是由动作先后启发式推导）。
#[test]
fn bpmn_sequence_flow_wiring_matches_ir_state_graph() {
    let ir = load_fixture_ir();
    let content = BackendId::Bpmn.generate(&ir).content;

    // 端点必须真实存在，否则顺序流是悬空引用。
    for state in &ir.states {
        assert!(
            content.contains(&format!("id=\"State_{}\"", state.state_id)),
            "状态 `{}` 必须有对应的流程节点",
            state.state_id
        );
    }

    for transition in &ir.transitions {
        let expected = format!(
            "sourceRef=\"State_{}\" targetRef=\"State_{}\" name=\"{}\"",
            transition.source_state,
            transition.target_state,
            transition.trigger.name()
        );
        assert!(
            content.contains(&expected),
            "顺序流 `{}` 必须直接连接 IR 源 / 目标状态节点：缺少 `{expected}`",
            transition.transition_id
        );
    }
}

/// 缺口 4 / 5：SDL 的 `trigger` 不得包含效果后缀，且后缀被解析为独立字段。
#[test]
fn sdl_trigger_is_separated_from_effect_suffix() {
    let ir = load_fixture_ir();
    let document = BackendId::Sdl.parse(&BackendId::Sdl.generate(&ir));

    let first = document
        .ast
        .transitions
        .first()
        .expect("第一条转换必须被解析");
    assert_eq!(
        first.trigger, "validate_request",
        "trigger 不得包含效果后缀"
    );
    assert_eq!(
        first.action_refs,
        vec![StableId::new("validate_request").expect("valid id")],
        "动作引用必须进入独立字段"
    );
    assert!(first.guard.is_none());

    let message_triggered = document
        .ast
        .transitions
        .iter()
        .find(|transition| transition.node.node_id.as_str() == "TR-004")
        .expect("TR-004 必须被解析");
    assert_eq!(message_triggered.trigger, "message:MSG-002");
    assert_eq!(
        message_triggered
            .action_refs
            .iter()
            .map(|action| action.as_str())
            .collect::<Vec<_>>(),
        vec!["dispatch_read_tool", "collect_result"]
    );
}

/// 缺口 6：SDL 与 BPMN 都必须保留 `StateKind` 的六个取值。
#[test]
fn state_kinds_survive_sdl_and_bpmn_round_trip() {
    let ir = load_guarded_ir();
    let expected: Vec<StateKind> = ir.states.iter().map(|state| state.kind).collect();

    for backend in [BackendId::Sdl, BackendId::Bpmn] {
        let document = backend.parse(&backend.generate(&ir));
        let actual: Vec<StateKind> = document
            .ast
            .states
            .iter()
            .map(|state| state.kind.expect("必须恢复精确状态种类"))
            .collect();
        assert_eq!(
            actual,
            expected,
            "{}: 状态种类必须六值保真（WAITING / NORMAL 与三种终态可区分）",
            backend.id()
        );
    }
}

/// 缺口 3：MSC 必须恢复参与者声明（标识 + 显示名 + 声明顺序）。
#[test]
fn msc_recovers_participant_declarations() {
    let ir = load_fixture_ir();
    let document = BackendId::Msc.parse(&BackendId::Msc.generate(&ir));

    let actual: Vec<(String, String)> = document
        .ast
        .participants
        .iter()
        .map(|participant| {
            (
                participant.node_id.as_str().to_string(),
                participant.name.clone(),
            )
        })
        .collect();
    let expected: Vec<(String, String)> = ir
        .actors
        .iter()
        .map(|actor| {
            (
                actor.actor_id.as_str().to_string(),
                actor.display_name.clone(),
            )
        })
        .collect();

    assert_eq!(actual, expected, "参与者声明必须按 IR 顺序完整恢复");
}

/// 缺口 2：MSC 消息标识必须可回溯到 IR `MSG-*`（同名消息不再合并）。
#[test]
fn msc_recovers_ir_message_identifiers() {
    let ir = load_fixture_ir();
    let document = BackendId::Msc.parse(&BackendId::Msc.generate(&ir));

    let actual: Vec<String> = document
        .ast
        .messages
        .iter()
        .map(|message| message.node.node_id.as_str().to_string())
        .collect();
    let expected: Vec<String> = ir
        .messages
        .iter()
        .map(|message| message.message_id.as_str().to_string())
        .collect();
    assert_eq!(actual, expected, "消息标识必须逐条等于 IR `MSG-*`");

    // 同名消息在带标识形态下不得合并。
    let duplicate = "msc\n  a [A]\n  b [B]\n---\n  message MSG-001 a => b : PING\n  message MSG-002 a => b : PING\n";
    let parsed = BackendId::Msc.parse(&artifact_of(BackendId::Msc, duplicate));
    assert_eq!(
        parsed.ast.messages.len(),
        2,
        "同名不同标识的消息必须保持为两个节点"
    );
}

/// 契约只增不减：ABE-CV-02 的比较维度仍然是契约的一部分。
#[test]
fn compared_contract_never_shrinks_below_the_abe_cv_02_baseline() {
    let msc = contract_for(BackendId::Msc);
    assert!(msc.compares(Dimension::Messages), "MSC 必须仍比较 messages");
    assert!(
        msc.messages.is_some_and(|fields| fields.id),
        "MSC messages 必须比较 IR 消息标识（缺口 2）"
    );
    assert!(
        msc.compares(Dimension::Participants),
        "MSC 必须比较参与者声明（缺口 3）"
    );

    let sdl = contract_for(BackendId::Sdl);
    assert!(sdl.compares(Dimension::States), "SDL 必须仍比较 states");
    assert!(
        sdl.states.is_some_and(|fields| fields.kind),
        "SDL states 必须比较精确种类（缺口 6）"
    );
    let sdl_transitions = sdl.transitions.expect("SDL 必须仍比较 transitions");
    assert!(sdl_transitions.id, "SDL 转换必须比较标识");
    assert!(
        sdl_transitions.trigger,
        "SDL 转换必须比较触发事件（缺口 4）"
    );
    assert!(sdl_transitions.guard, "SDL 转换必须比较守卫（缺口 5）");
    assert!(
        sdl_transitions.action_refs,
        "SDL 转换必须比较动作引用（缺口 5）"
    );

    let bpmn = contract_for(BackendId::Bpmn);
    assert!(
        bpmn.compares(Dimension::Activities),
        "BPMN 必须仍比较 activities（ABE-CV-02 基线维度）"
    );
    assert!(bpmn.compares(Dimension::States), "BPMN 必须比较 states");
    let bpmn_transitions = bpmn
        .transitions
        .expect("BPMN 必须比较 transitions（缺口 8）");
    assert!(
        bpmn_transitions.id && bpmn_transitions.trigger,
        "BPMN 转换必须比较标识与触发事件"
    );
}

// ---------------------------------------------------------------------------
// 用例：语义损失报告
// ---------------------------------------------------------------------------

fn read_report() -> String {
    // 报告是单一文件：`ABE_UPDATE_REPORT=1` 时先写再读，并用进程内互斥串行化，
    // 避免多个用例并发读写同一文件。
    static REPORT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = REPORT_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());

    let path = repo_path(REPORT_PATH);
    if update_mode("ABE_UPDATE_REPORT") {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("报告目录必须可创建");
        }
        std::fs::write(&path, render_report(&load_fixture_ir())).expect("报告必须可写");
    }

    read_text_file(
        &path,
        "首次生成报告请运行 `ABE_UPDATE_REPORT=1 cargo test -p abe-cli --test backend_round_trip`",
    )
}

/// 从报告里取出某个 Backend 的「声明损失」条目（逐条、保序）。
fn declared_losses_from_report(report: &str, backend: BackendId) -> Vec<String> {
    let start = format!("<!-- declared-losses:{}:start -->", backend.id());
    let end = format!("<!-- declared-losses:{}:end -->", backend.id());
    let after_start = report
        .split_once(start.as_str())
        .unwrap_or_else(|| panic!("报告缺少 `{start}` 标记"))
        .1;
    let block = after_start
        .split_once(end.as_str())
        .unwrap_or_else(|| panic!("报告缺少 `{end}` 标记"))
        .0;

    block
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| match line.split_once(". ") {
            Some((number, text)) => {
                number
                    .parse::<usize>()
                    .unwrap_or_else(|_| panic!("声明损失行序号必须是数字，实际：`{line}`"));
                text.to_string()
            }
            None => panic!("声明损失行必须形如 `N. <text>`，实际：`{line}`"),
        })
        .collect()
}

#[test]
fn semantic_loss_report_is_current() {
    let ir = load_fixture_ir();
    assert_eq!(
        read_report(),
        render_report(&ir),
        "语义损失报告过期：`{REPORT_PATH}` 与生成器输出不一致。\
         报告禁止手工编辑，请运行 `ABE_UPDATE_REPORT=1 cargo test -p abe-cli --test backend_round_trip` 重新生成"
    );
}

/// 报告内容逐条等于对应 Backend 的 `known_semantic_losses`。
#[test]
fn semantic_loss_report_declared_losses_match_descriptor() {
    let report = read_report();
    let mut compared_backends = 0usize;

    for backend in BackendId::ALL {
        let descriptor = backend.descriptor();
        assert!(
            !descriptor.known_semantic_losses.is_empty(),
            "{}: 描述符必须声明至少一条已知语义损失（ABE-ENG-001 §8.2）",
            backend.id()
        );

        let from_report = declared_losses_from_report(&report, backend);
        assert_eq!(
            from_report,
            descriptor.known_semantic_losses,
            "{}: 报告「声明损失」与 BackendDescriptor.known_semantic_losses 不一致（逐条相等是硬要求）",
            backend.id()
        );
        compared_backends += 1;
    }

    assert_eq!(
        compared_backends,
        BackendId::ALL.len(),
        "必须逐个 Backend 比对报告与描述符"
    );
}

#[test]
fn semantic_loss_report_covers_every_backend_with_golden() {
    let report = read_report();
    for backend in BackendId::ALL {
        let heading = format!(
            "## {}. `{}`",
            BackendId::ALL
                .iter()
                .position(|b| *b == backend)
                .expect("backend 在清单中")
                + 3,
            backend.id()
        );
        assert!(
            report.contains(&heading),
            "报告缺少 `{}` 的章节标题：`{heading}`",
            backend.id()
        );
        assert!(
            report.contains(&backend.golden_file()),
            "报告必须指向 `{}` 的 Golden 基线文件 `{}`",
            backend.id(),
            backend.golden_file()
        );
    }
}

/// 验收标准 1：报告的观测缺口每条都「已声明」，且损失逐字出现在描述符里。
#[test]
fn semantic_loss_report_observed_gaps_are_tracked() {
    let report = read_report();
    assert!(
        !report.contains("**未声明"),
        "报告不得残留「未声明」的观测缺口：缺口要么被修复，要么被显式声明"
    );

    for backend in BackendId::ALL {
        let gaps = observed_gaps(backend);
        assert!(
            !gaps.is_empty(),
            "{}: 观测缺口必须显式列出（不得隐式丢弃）",
            backend.id()
        );
        let descriptor = backend.descriptor();
        for gap in &gaps {
            assert!(
                report.contains(gap.dimension),
                "{}: 报告缺少观测缺口 `{}`",
                backend.id(),
                gap.dimension
            );
            assert!(
                report.contains(gap.detail),
                "{}: 报告中的观测缺口 `{}` 描述与代码里的追踪记录不一致",
                backend.id(),
                gap.dimension
            );
            let marker = format!("已声明（{}）", gap.declared);
            assert!(
                report.contains(&marker),
                "{}: 观测缺口 `{}` 必须标注为 `{marker}`",
                backend.id(),
                gap.dimension
            );
            assert!(
                descriptor
                    .known_semantic_losses
                    .iter()
                    .any(|loss| loss == gap.declared),
                "{}: 观测缺口 `{}` 声明的损失 `{}` 不在 known_semantic_losses 中（必须逐字相同）",
                backend.id(),
                gap.dimension,
                gap.declared
            );
        }
    }
}
