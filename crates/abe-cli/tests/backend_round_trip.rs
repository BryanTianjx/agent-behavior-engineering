//! Backend 往返与语义损失基线（ABE-CV-02 / wi_87ec5f139b8c4f2a）。
//!
//! 本文件是 Golden 基线、往返等价性检查与逐 Backend 语义损失报告的唯一实现处。
//! 三件事在同一处定义，避免「报告、基线、测试」三处说法不同：
//!
//! 1. **Golden 基线**：固定 IR（`examples/tool-agent/canonical-ir.json`）经
//!    MSC / SDL / BPMN 生成后的规范化快照（`fixtures/golden/*.golden`）与清单
//!    （`fixtures/golden/manifest.json`）。快照用仓内固定文件实现，不引入新的
//!    测试框架依赖（卡面 out of scope 明确禁止 `insta`）。
//! 2. **往返等价性**：`IR → 模型 → AST → 语义投影`，在**声明支持的语义子集**上
//!    要求等价（卡面「仅对声明支持的语义子集要求等价」）。子集由
//!    [`contract_for`] 逐维度声明（`Compared` / `Omitted`），并有负向用例证明
//!    等价性检查对被篡改的模型是**敏感**的 —— 否则「全绿」只是空转。
//! 3. **语义损失报告**：`docs/reports/backend-semantic-losses.md`。其「声明损失」
//!    小节逐条等于各 Backend 的 `BackendDescriptor.known_semantic_losses`
//!    （ABE-ENG-001 §8.2），由 `semantic_loss_report_declared_losses_match_descriptor`
//!    逐条断言；整个文件由本文件的生成器渲染，禁止手工编辑。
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

/// 观测缺口（往返测试暴露、但尚未写进 `known_semantic_losses`）的后续卡。
///
/// 卡面 out of scope 写明「不改各 Backend 的生成语义（等价性问题另开卡）」，
/// 因此这些缺口只做**记录 + 追踪**，不在本卡内修复。
const FOLLOW_UP_CARD: &str = "ABE-CV-02-FU — Backend 往返等价性缺口修复（SDL trigger/action、BPMN sequenceFlow、MSC 状态与转换）";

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

    /// `IR → 模型`：调用 Backend 自己的生成器（本文件不改变生成语义）。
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

/// 往返保真度：一个维度要么参与等价比较，要么**显式**不参与。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fidelity {
    /// 参与等价比较（比较字段见 [`Dimension::compared_fields`]）。
    Compared,
    /// 不参与等价比较；原因必须写在报告的「往返保真契约」与「观测缺口」两节。
    Omitted,
}

/// 参与往返比较的语义维度。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dimension {
    States,
    Transitions,
    Messages,
    Activities,
}

impl Dimension {
    const ALL: [Dimension; 4] = [
        Dimension::States,
        Dimension::Transitions,
        Dimension::Messages,
        Dimension::Activities,
    ];

    fn label(self) -> &'static str {
        match self {
            Dimension::States => "states",
            Dimension::Transitions => "transitions",
            Dimension::Messages => "messages",
            Dimension::Activities => "activities",
        }
    }

    /// `Compared` 时的比较字段（同时说明被降级/丢弃的字段）。
    fn compared_fields(self) -> &'static str {
        match self {
            Dimension::States => {
                "`id` + `initial` + `terminal`（IR `StateKind` 的六值降级为两位：\
                 `INITIAL` 与 `TERMINAL_*` 保留，`WAITING`/`NORMAL` 与三种终态之间的区分不比较）"
            }
            Dimension::Transitions => {
                "`source` + `target`（按 IR 顺序；`trigger` / `guard` / `action_refs` 不比较）"
            }
            Dimension::Messages => {
                "`sender` + `receiver` + `name`（按 IR 顺序；消息标识 `MSG-*` 不比较）"
            }
            Dimension::Activities => "`ir_element_ref`（IR 动作标识）+ `name`（按 IR 顺序）",
        }
    }
}

/// 单个 Backend 的往返保真契约：声明哪些维度要求等价。
///
/// 只声明**实测保持**的子集（见各条 `round_trip_*` 用例与报告的「观测缺口」）。
/// 未列入比较的维度不是「顺便通过」，而是明确不参与等价 —— 缺口另开卡修复。
struct RoundTripContract {
    states: Fidelity,
    transitions: Fidelity,
    messages: Fidelity,
    activities: Fidelity,
    rationale: &'static str,
}

impl RoundTripContract {
    fn fidelity(&self, dimension: Dimension) -> Fidelity {
        match dimension {
            Dimension::States => self.states,
            Dimension::Transitions => self.transitions,
            Dimension::Messages => self.messages,
            Dimension::Activities => self.activities,
        }
    }

    /// 至少比较一个维度：否则等价性检查是空转，绿了也没有证据价值。
    fn compared_dimensions(&self) -> Vec<Dimension> {
        Dimension::ALL
            .into_iter()
            .filter(|dimension| self.fidelity(*dimension) == Fidelity::Compared)
            .collect()
    }
}

fn contract_for(backend: BackendId) -> RoundTripContract {
    match backend {
        // MSC 子集只承载参与者与消息：消息（发送方/接收方/名称）是可验证的等价维度。
        BackendId::Msc => RoundTripContract {
            states: Fidelity::Omitted,
            transitions: Fidelity::Omitted,
            messages: Fidelity::Compared,
            activities: Fidelity::Omitted,
            rationale: "MSC 子集输出只包含参与者声明与消息序列；states / transitions / actions 不进入模型",
        },
        // SDL 子集承载状态机骨架：状态（降级为 initial/terminal）与转换（source/target）可比。
        BackendId::Sdl => RoundTripContract {
            states: Fidelity::Compared,
            transitions: Fidelity::Compared,
            messages: Fidelity::Omitted,
            activities: Fidelity::Omitted,
            rationale: "SDL 子集输出状态机骨架：状态与转换（source/target）保持；trigger 文本被效果后缀污染，不参与比较",
        },
        // BPMN 子集只把动作映射为 task：活动（IR 动作引用 + 名称）可比。
        BackendId::Bpmn => RoundTripContract {
            states: Fidelity::Omitted,
            transitions: Fidelity::Omitted,
            messages: Fidelity::Omitted,
            activities: Fidelity::Compared,
            rationale: "BPMN 子集把动作映射为 task；sequenceFlow 解析后不恢复为转换，状态与转换不参与比较",
        },
    }
}

/// 投影后的状态：`id` + `initial` + `terminal`。
#[derive(Clone, Debug, PartialEq, Eq)]
struct ProjectedState {
    id: String,
    initial: bool,
    terminal: bool,
}

/// 投影后的转换：`source` → `target`。
#[derive(Clone, Debug, PartialEq, Eq)]
struct ProjectedTransition {
    source: String,
    target: String,
}

/// 投影后的消息：`sender` → `receiver` : `name`。
#[derive(Clone, Debug, PartialEq, Eq)]
struct ProjectedMessage {
    sender: String,
    receiver: String,
    name: String,
}

/// 投影后的活动：IR 动作引用 + 名称。
#[derive(Clone, Debug, PartialEq, Eq)]
struct ProjectedActivity {
    action_ref: String,
    name: String,
}

/// 语义投影：`None` 表示该维度不参与等价比较（显式省略，不隐式丢弃）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct SemanticProjection {
    states: Option<Vec<ProjectedState>>,
    transitions: Option<Vec<ProjectedTransition>>,
    messages: Option<Vec<ProjectedMessage>>,
    activities: Option<Vec<ProjectedActivity>>,
}

impl SemanticProjection {
    /// 参与比较的维度在 IR 侧必须非空：空集合之间的「相等」不构成证据。
    fn assert_not_vacuous(&self, backend: BackendId) {
        let compare: [(&str, Option<usize>); 4] = [
            ("states", self.states.as_ref().map(Vec::len)),
            ("transitions", self.transitions.as_ref().map(Vec::len)),
            ("messages", self.messages.as_ref().map(Vec::len)),
            ("activities", self.activities.as_ref().map(Vec::len)),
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

/// `IR → 语义投影`：只投影契约声明要比较的维度，保持 IR 声明顺序。
fn project_ir(ir: &CanonicalIrPackage, contract: &RoundTripContract) -> SemanticProjection {
    SemanticProjection {
        states: (contract.states == Fidelity::Compared).then(|| {
            ir.states
                .iter()
                .map(|state| ProjectedState {
                    id: state.state_id.as_str().to_string(),
                    initial: matches!(state.kind, StateKind::Initial),
                    terminal: state.kind.is_terminal(),
                })
                .collect()
        }),
        transitions: (contract.transitions == Fidelity::Compared).then(|| {
            ir.transitions
                .iter()
                .map(|transition| ProjectedTransition {
                    source: transition.source_state.as_str().to_string(),
                    target: transition.target_state.as_str().to_string(),
                })
                .collect()
        }),
        messages: (contract.messages == Fidelity::Compared).then(|| {
            ir.messages
                .iter()
                .map(|message| ProjectedMessage {
                    sender: message.sender_ref.as_str().to_string(),
                    receiver: message.receiver_ref.as_str().to_string(),
                    name: message.name.clone(),
                })
                .collect()
        }),
        activities: (contract.activities == Fidelity::Compared).then(|| {
            ir.actions
                .iter()
                .map(|action| ProjectedActivity {
                    action_ref: action.action_id.as_str().to_string(),
                    name: action.name.clone(),
                })
                .collect()
        }),
    }
}

/// `AST → 语义投影`：与 [`project_ir`] 使用同一契约与同一字段，才可比。
fn project_ast(ast: &ModelAst, contract: &RoundTripContract) -> SemanticProjection {
    SemanticProjection {
        states: (contract.states == Fidelity::Compared).then(|| {
            ast.states
                .iter()
                .map(|state| ProjectedState {
                    id: state.node.node_id.as_str().to_string(),
                    initial: state.initial,
                    terminal: state.terminal,
                })
                .collect()
        }),
        transitions: (contract.transitions == Fidelity::Compared).then(|| {
            ast.transitions
                .iter()
                .map(|transition| ProjectedTransition {
                    source: transition.source_state.as_str().to_string(),
                    target: transition.target_state.as_str().to_string(),
                })
                .collect()
        }),
        messages: (contract.messages == Fidelity::Compared).then(|| {
            ast.messages
                .iter()
                .filter(|message| message.node.kind == ModelNodeKind::Message)
                .map(|message| ProjectedMessage {
                    sender: message.sender.as_str().to_string(),
                    receiver: message.receiver.as_str().to_string(),
                    name: message.node.name.clone(),
                })
                .collect()
        }),
        activities: (contract.activities == Fidelity::Compared).then(|| {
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
    }
}

/// 执行一次完整往返并断言声明子集等价。
fn assert_round_trip(backend: BackendId) {
    let ir = load_fixture_ir();
    let contract = contract_for(backend);

    // 前置：契约必须至少声明一个可比维度，否则「等价性」是空转。
    let compared = contract.compared_dimensions();
    assert!(
        !compared.is_empty(),
        "{}: 往返保真契约必须至少比较一个维度",
        backend.id()
    );

    let artifact = backend.generate(&ir);
    let document = backend.parse(&artifact);
    let from_ir = project_ir(&ir, &contract);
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

    // 同一次生成必须自洽：基线字节就是入库内容，摘要见 `manifest.json` 的
    // `golden_digest`（可用 `sha256sum fixtures/golden/<backend>.golden` 复核）。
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
// 观测缺口（往返测试暴露、尚未进入 known_semantic_losses）
// ---------------------------------------------------------------------------

/// 一条观测缺口。`declared` 为 `Some(loss)` 时必须能在该 Backend 的
/// `known_semantic_losses` 中找到**逐字相同**的条目，否则只允许是 `None`
/// （`None` 表示未声明，报告里标为「未声明」并挂后续卡）。
struct ObservedGap {
    dimension: &'static str,
    detail: &'static str,
    declared: Option<&'static str>,
}

fn observed_gaps(backend: BackendId) -> Vec<ObservedGap> {
    match backend {
        BackendId::Msc => vec![
            ObservedGap {
                dimension: "states / transitions",
                detail: "MSC 生成物只承载参与者与消息，`states` / `transitions` / `actions` 不进入模型；\
                         解析后的 AST 中 states 与 transitions 恒为空，而描述符 `supported_ir_features` \
                         却声明支持 `states` 与 `transitions`。",
                declared: None,
            },
            ObservedGap {
                dimension: "message identity",
                detail: "IR 消息标识（`MSG-001` / `MSG-002`）不进入生成物；解析按名称重建为 \
                         `message:<NAME>`，同名消息会合并为同一节点，标识不可恢复。",
                declared: None,
            },
            ObservedGap {
                dimension: "participants",
                detail: "参与者声明不进入 AST：解析器只把端点写进消息的 sender/receiver，\
                         参与者显示名与声明顺序不可恢复。",
                declared: None,
            },
        ],
        BackendId::Sdl => vec![
            ObservedGap {
                dimension: "trigger",
                detail: "生成器把 `[action(...)]` 效果后缀追加在触发事件之后，解析器把整段（含后缀）\
                         当作 `trigger`；带 `action_refs` 的转换其 trigger 文本被污染。",
                declared: None,
            },
            ObservedGap {
                dimension: "guard / action_refs",
                detail: "解析器不恢复 `guard`（恒为 `None`），`action_refs` 在 AST 中无对应字段：\
                         生成物里的守卫与动作后缀只能作为不可解析文本保留。",
                declared: None,
            },
            ObservedGap {
                dimension: "state kind",
                detail: "解析只恢复 `initial` / `terminal` 两位：`WAITING` 与 `NORMAL` 不可区分，\
                         `TERMINAL_SUCCESS` / `TERMINAL_FAILURE` / `TERMINAL_CANCELLED` 三者不可区分。",
                declared: None,
            },
            ObservedGap {
                dimension: "round_trip capability",
                detail: "描述符 `capabilities` 不含 `RoundTrip`，而 MSC / BPMN 在同样存在损失的情况下都声明了 \
                         `RoundTrip`：三者对「往返」的判定口径不一致（本基线只在各自声明的子集上验证等价）。",
                declared: None,
            },
        ],
        BackendId::Bpmn => vec![
            ObservedGap {
                dimension: "transitions (sequenceFlow)",
                detail: "解析器只统计 `<sequenceFlow>` 数量，不生成 `TransitionNode`：\
                         解析后的 transitions 恒为空，顺序流端点与名称不可恢复。",
                declared: None,
            },
            ObservedGap {
                dimension: "sequence flow endpoints",
                detail: "生成器用「触发动作 / 进入目标状态的首个动作」启发式推导顺序流端点，\
                         无动作时退回 `State_*` 占位；推导出的端点不等于 IR 转换图。",
                declared: None,
            },
            ObservedGap {
                dimension: "workflow scope",
                detail: "只为 `workflows[].transition_refs` 声明过的转换生成顺序流；\
                         未出现在工作流中的转换（示例 IR 的 TR-007 / TR-008）不进入 BPMN。",
                declared: None,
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

    push!(out, "# Backend 语义损失报告（ABE-CV-02）");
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
        "- 本报告**不**改变任何 Backend 的生成语义，也**不**作出「模型验证通过」的判定。\
         往返等价只覆盖各 Backend 声明的语义子集；未比较的维度在 §3.x.3 显式列出。"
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
        "| 网关 | `tools/scripts/abe-gate.sh`（fmt / clippy -D warnings / test） |"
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
            let (compared, fields) = match contract.fidelity(dimension) {
                Fidelity::Compared => ("比较".to_string(), dimension.compared_fields().to_string()),
                Fidelity::Omitted => ("不比较".to_string(), format!("见 §{section}.3 观测缺口")),
            };
            push!(out, "| `{}` | {compared} | {fields} |", dimension.label());
        }
        push!(out, "");

        push!(
            out,
            "### {section}.3 观测缺口（**未**在 `known_semantic_losses` 中声明）"
        );
        push!(out, "");
        let gaps = observed_gaps(*backend);
        for gap in &gaps {
            let marker = match gap.declared {
                Some(loss) => format!("已声明（`{loss}`）"),
                None => "未声明".to_string(),
            };
            push!(out, "- **{marker}**（`{}`）：{}", gap.dimension, gap.detail);
        }
        push!(
            out,
            "- 上述未声明缺口不在本卡内修复（卡面 out of scope：等价性问题另开卡），\
             由后续卡追踪：{}。",
            FOLLOW_UP_CARD
        );
        push!(out, "");
    }

    push!(out, "## 6. 一致性约束");
    push!(out, "");
    push!(
        out,
        "- 每个 Backend 的「声明损失」小节与该 Backend 的 `BackendDescriptor.known_semantic_losses` \
         **逐条相等**（条数、顺序、文本都相同），由 \
         `semantic_loss_report_declared_losses_match_descriptor` 断言。 \
         断言失败即视为「报告与描述符两处说法不同」，不得合并。"
    );
    push!(
        out,
        "- 本文件与 `render_report` 的输出**逐字节相同**，由 \
         `semantic_loss_report_is_current` 断言； \
         手工编辑必然失败（`ABE_UPDATE_REPORT=1` 才能重新生成）。"
    );
    push!(
        out,
        "- §3.x.3 / §4.x.3 / §5.x.3 的观测缺口**不改变**上述一致性要求：它们显式标注为「未声明」， \
         并指向后续卡，而不是被静默当成已声明损失或「通过」。"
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
fn round_trip_sdl_detects_mutated_model() {
    let ir = load_fixture_ir();
    let content = BackendId::Sdl.generate(&ir).content;
    // 把 READY 从 NORMAL 改成 INITIAL：initial 标记变化必须被检出。
    let mutated = content.replace("state READY NORMAL;", "state READY INITIAL;");
    assert_ne!(content, mutated, "篡改点必须在生成物中存在");
    assert_round_trip_detects(BackendId::Sdl, &mutated);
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

/// 验收标准 3：报告内容逐条等于对应 Backend 的 `known_semantic_losses`。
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

#[test]
fn semantic_loss_report_observed_gaps_are_tracked() {
    let report = read_report();
    for backend in BackendId::ALL {
        let gaps = observed_gaps(backend);
        assert!(
            !gaps.is_empty(),
            "{}: 观测缺口必须显式列出（不得隐式丢弃）",
            backend.id()
        );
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
        }

        // 缺口的声明状态必须与描述符一致：`declared` 只能在 known_semantic_losses 里逐字存在。
        let descriptor = backend.descriptor();
        for gap in &gaps {
            if let Some(loss) = gap.declared {
                assert!(
                    descriptor
                        .known_semantic_losses
                        .iter()
                        .any(|item| item == loss),
                    "{}: 观测缺口 `{}` 声明为已声明损失，但 `{loss}` 不在 known_semantic_losses 中",
                    backend.id(),
                    gap.dimension
                );
            }
        }
    }

    assert!(
        report.contains(FOLLOW_UP_CARD),
        "报告必须记录未声明缺口的后续卡：`{FOLLOW_UP_CARD}`"
    );
}
