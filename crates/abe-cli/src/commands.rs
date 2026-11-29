//! CLI 命令定义。

use clap::{Args, Parser, Subcommand};

/// ABE 命令行入口。
#[derive(Debug, Parser)]
#[command(
    name = "abe",
    version,
    about = "ABE — Agent Behavior Engineering & Assurance System",
    long_about = "Independent behaviour engineering project: Canonical IR first, \
                  multi-paradigm model views, layered validation, Runtime Contract \
                  compilation and conformance checking."
)]
pub struct Cli {
    /// 子命令。
    #[command(subcommand)]
    pub command: Command,
}

/// 子命令集合。
#[derive(Debug, Subcommand)]
pub enum Command {
    /// 创建项目骨架。
    Init(InitArgs),
    /// 验证 IR / 项目。
    Validate(ValidateArgs),
    /// 模型视图生成与检查。
    #[command(subcommand)]
    Model(ModelCommand),
    /// 运行参考 Runtime（强制执行契约并产出事件与证据）。
    Run(RuntimeArgs),
    /// 执行跨模型一致性检查。
    CrossCheck(CrossCheckArgs),
    /// 生成派生可视化视图（Mermaid 等）。
    ///
    /// 可视化产物**不是**事实来源：权威模型仍由 `model generate` 产出的
    /// 原生格式承载。
    Visualize(VisualizeArgs),
    /// 执行形式化验证。
    Verify(VerifyArgs),
    /// 生成 Runtime Contract。
    Compile(CompileArgs),
    /// 检查执行轨迹。
    Conformance(ConformanceArgs),
    /// 从 Runtime 事件重建执行时间线与动态视图（ABE-VIS-001 Phase 3）。
    ///
    /// 事件按**发生时间**（`observed_at`）排序；采集时间只用于诊断
    /// 迟到与采集滞后。符合性结论复用 `abe conformance` 的判定。
    Trace(TraceArgs),
    /// 行为符合性与可信保证分析视图（ABE-VIS-001 Phase 4）。
    ///
    /// 一次性给出五类结果、按模型元素计算的覆盖率、授权决策与执行事件的关联、
    /// 可信保证证据与行为回归偏差。符合性结论复用 `abe conformance` 的判定，
    /// `Uncovered` 只出现在覆盖度里，不进符合性四态。
    Assurance(AssuranceArgs),
    /// 只读工作台 bundle（ABE-VIS-02 / ABE-ADR-012 决策 9）。
    #[command(subcommand)]
    Workspace(WorkspaceCommand),
    /// 汇总 Assurance 报告。
    Report(ReportArgs),
    /// Canonical IR Schema 兼容性报告与门禁（ABE-GOV-02）。
    #[command(subcommand)]
    Schema(SchemaCommand),
}

/// `abe workspace` 子命令。
#[derive(Debug, Subcommand)]
pub enum WorkspaceCommand {
    /// 由 Canonical IR 构建只读工作台 bundle（IR → 只读 bundle → 前端）。
    Bundle(WorkspaceBundleArgs),
}

/// `abe init` 参数。
#[derive(Debug, Args)]
pub struct InitArgs {
    /// 项目标识。
    #[arg(long)]
    pub project_id: String,
    /// 项目名称。
    #[arg(long)]
    pub name: String,
    /// 输出目录。
    #[arg(long, default_value = ".")]
    pub output: String,
    /// 项目模板。
    #[arg(long, default_value = "tool-agent")]
    pub template: String,
}

/// `abe validate` 参数。
#[derive(Debug, Args)]
pub struct ValidateArgs {
    /// Canonical IR 文件路径。
    #[arg(long)]
    pub ir: String,
    /// 行为画像标识。
    #[arg(long)]
    pub profile: Option<String>,
    /// 严格模式：警告也视为失败。
    #[arg(long)]
    pub strict: bool,
    /// 以 JSON 输出诊断。
    #[arg(long)]
    pub json: bool,
}

/// 模型子命令。
#[derive(Debug, Subcommand)]
pub enum ModelCommand {
    /// 生成模型视图。
    Generate(ModelGenerateArgs),
    /// 解析 / 检查模型。
    Check(ModelCheckArgs),
}

/// `abe runtime` 参数。
#[derive(Debug, Args)]
pub struct RuntimeArgs {
    /// Runtime Contract 文件路径。
    #[arg(long)]
    pub contract: String,
    /// 执行标识。
    #[arg(long, default_value = "exec:local")]
    pub execution_id: String,
    /// 是否授予 `tool.read` capability（用于演示强制执行）。
    #[arg(long)]
    pub grant_capability: Option<String>,
    /// 输出目录（写出事件与证据 JSON）。
    #[arg(long, default_value = "generated/runtime")]
    pub output: String,
}

/// `abe cross-check` 参数。
#[derive(Debug, Args)]
pub struct CrossCheckArgs {
    /// Canonical IR 文件路径。
    #[arg(long)]
    pub ir: String,
    /// MSC 模型文件路径（可选）。
    #[arg(long)]
    pub msc: Option<String>,
    /// SDL 模型文件路径（可选）。
    #[arg(long)]
    pub sdl: Option<String>,
    /// BPMN 模型文件路径（可选）。
    #[arg(long)]
    pub bpmn: Option<String>,
    /// Runtime Contract 文件路径（可选）。
    #[arg(long)]
    pub contract: Option<String>,
    /// 以 JSON 输出诊断。
    #[arg(long)]
    pub json: bool,
}

/// `abe visualize` 参数。
#[derive(Debug, Args)]
pub struct VisualizeArgs {
    /// Canonical IR 文件路径（IR 派生视图必需；只渲染架构 / 依赖视图时可省略）。
    #[arg(long)]
    pub ir: Option<String>,
    /// 可视化后端：mermaid。
    #[arg(long, default_value = "mermaid")]
    pub backend: String,
    /// 视图种类（可重复或逗号分隔）：sequence / state / flowchart / activity /
    /// workflow / architecture / dependency / all。
    ///
    /// 缺省渲染 sequence、state、flowchart（与 R1.0 行为一致）。
    #[arg(long, value_delimiter = ',')]
    pub view: Vec<String>,
    /// 输出格式（可重复或逗号分隔）：mermaid / svg / png / pdf。
    ///
    /// 缺省只写 Mermaid 文本。
    #[arg(long, value_delimiter = ',')]
    pub format: Vec<String>,
    /// 架构 / 依赖视图的事实根目录（含 `crates/` 的仓库根）。
    #[arg(long)]
    pub architecture_root: Option<String>,
    /// 以 JSON 打印机器可读的节点索引（node_id ⇄ ir_element_ref）。
    #[arg(long)]
    pub json: bool,
    /// 输出目录。
    #[arg(long, default_value = "generated/diagrams")]
    pub output: String,
}

/// `abe model generate` 参数。
#[derive(Debug, Args)]
pub struct ModelGenerateArgs {
    /// Canonical IR 文件路径。
    #[arg(long)]
    pub ir: String,
    /// Backend：msc / sdl / bpmn。
    #[arg(long)]
    pub backend: String,
    /// 输出目录。
    #[arg(long, default_value = "generated")]
    pub output: String,
}

/// `abe model check` 参数。
#[derive(Debug, Args)]
pub struct ModelCheckArgs {
    /// 模型文件路径。
    #[arg(long)]
    pub model: String,
    /// Backend：msc / sdl / bpmn。
    #[arg(long)]
    pub backend: String,
}

/// `abe verify` 参数。
#[derive(Debug, Args)]
pub struct VerifyArgs {
    /// Canonical IR 文件路径。
    #[arg(long)]
    pub ir: String,
    /// 性质标识。petri 分析器把它当作性质类别（`deadlock` / `reachability`）。
    #[arg(long)]
    pub property: Option<String>,
    /// Verifier：tla / alloy / petri。
    #[arg(long)]
    pub verifier: String,
    /// 超时秒数。
    #[arg(long, default_value_t = 60)]
    pub timeout: u64,
    /// 反例归档目录。给出时，`COUNTEREXAMPLE_FOUND` 的轨迹落盘为可读 JSON。
    #[arg(long)]
    pub archive_dir: Option<String>,
}

/// `abe compile` 参数。
#[derive(Debug, Args)]
pub struct CompileArgs {
    /// Canonical IR 文件路径。
    #[arg(long)]
    pub ir: String,
    /// 目标 Runtime。
    #[arg(long, default_value = "reference")]
    pub target_runtime: String,
    /// 行为画像。
    #[arg(long)]
    pub profile: Option<String>,
    /// 输出目录。
    #[arg(long, default_value = "generated")]
    pub output: String,
}

/// `abe conformance` 参数。
#[derive(Debug, Args)]
pub struct ConformanceArgs {
    /// Runtime Contract 文件路径。
    #[arg(long)]
    pub contract: String,
    /// Runtime Event 文件路径（JSON 数组）。
    #[arg(long)]
    pub events: String,
    /// Evidence 文件路径（JSON 数组）。
    #[arg(long)]
    pub evidence: String,
    /// 证据载荷根目录。
    ///
    /// 给出时按 `payload_ref` 相对该目录读取载荷并重算 `integrity_digest`
    /// （摘要不符或载荷不可得 → `ABE-CONF-016`）。不给出时只做信封层检查，
    /// 报告的 `assurance_note` 会明确标注摘要未重算。
    #[arg(long)]
    pub payload_root: Option<String>,
    /// 以 JSON 输出报告。
    #[arg(long)]
    pub json: bool,
}

/// `abe trace` 参数。
#[derive(Debug, Args)]
pub struct TraceArgs {
    /// Runtime Event 文件路径（JSON 数组）。
    ///
    /// 事件的发生时间取其 `observed_at`；采集时间在本次运行中打戳，
    /// 二者独立记录（ABE-VIS-001 §3.3）。
    #[arg(long)]
    pub events: String,
    /// Runtime Contract 文件路径（复用既有符合性判定）。
    #[arg(long)]
    pub contract: String,
    /// Evidence 文件路径（JSON 数组）。
    #[arg(long)]
    pub evidence: Option<String>,
    /// 证据载荷根目录；给出时重算 `integrity_digest`（`ABE-CONF-016`）。
    #[arg(long)]
    pub payload_root: Option<String>,
    /// 视图：timeline / sequence / agent_state / tool_trace / recovery / all。
    ///
    /// 不给出时渲染全部视图。
    #[arg(long)]
    pub view: Vec<String>,
    /// 轨迹存储（SQLite）路径；给出时把采集到的事件幂等写入。
    #[arg(long)]
    pub store: Option<String>,
    /// 视图输出目录；不给出时打印到标准输出。
    #[arg(long)]
    pub out_dir: Option<String>,
    /// 以 JSON 输出摘要与视图内容。
    #[arg(long)]
    pub json: bool,
}

/// `abe assurance` 参数（ABE-VIS-001 Phase 4）。
#[derive(Debug, Args)]
pub struct AssuranceArgs {
    /// Canonical IR 文件路径（覆盖率的判据与分母来源）。
    #[arg(long)]
    pub ir: String,
    /// Runtime Contract 文件路径（安全视图的声明依据；复用既有符合性判定）。
    #[arg(long)]
    pub contract: String,
    /// Runtime Event 文件路径（JSON 数组）。
    #[arg(long)]
    pub events: String,
    /// Evidence 文件路径（JSON 数组）。
    #[arg(long)]
    pub evidence: Option<String>,
    /// 证据载荷根目录；给出时重算 `integrity_digest`（`ABE-CONF-016`）。
    #[arg(long)]
    pub payload_root: Option<String>,
    /// 基线执行的事件文件；给出时输出行为回归与偏差分析。
    #[arg(long)]
    pub baseline_events: Option<String>,
    /// 形式化验证报告（`VerificationReport` JSON 数组）。
    ///
    /// 不给出表示「没有验证结论」：结论不会因此变成 supported。
    #[arg(long)]
    pub verification_report: Option<String>,
    /// 以 JSON 输出全部分析结果。
    #[arg(long)]
    pub json: bool,
    /// 输出文件；不给出时打印到标准输出。
    #[arg(long)]
    pub out: Option<String>,
}

/// `abe workspace bundle` 参数。
#[derive(Debug, Args)]
pub struct WorkspaceBundleArgs {
    /// Canonical IR 文件路径（可重复；每个模型一份，构成多模型导航的数据面）。
    #[arg(long = "model", value_name = "CANONICAL_IR")]
    pub model: Vec<String>,
    /// `abe trace --json` 产物路径（原样嵌入，不在前端重算）。
    #[arg(long)]
    pub trace: Option<String>,
    /// `abe assurance --json` 产物路径（原样嵌入，不在前端重算）。
    #[arg(long)]
    pub assurance: Option<String>,
    /// 输出 bundle 路径。
    #[arg(long, default_value = "generated/workspace/workspace-bundle.json")]
    pub out: String,
}

/// `abe report` 参数。
#[derive(Debug, Args)]
pub struct ReportArgs {
    /// 输入目录。
    #[arg(long, default_value = "generated")]
    pub input: String,
    /// 输出格式：json / md / html。
    #[arg(long, default_value = "json")]
    pub format: String,
    /// 输出文件。
    #[arg(long)]
    pub out: Option<String>,
}

/// `abe schema` 子命令。
#[derive(Debug, Subcommand)]
pub enum SchemaCommand {
    /// 比对两份 Canonical IR Schema 并产出兼容性报告（JSON + Markdown）。
    CompatibilityReport(CompatibilityReportArgs),
    /// 校验已提交的兼容性报告覆盖本次实际差异；破坏性变更必须失败。
    CheckCompatibilityReport(CheckCompatibilityReportArgs),
}

/// `abe schema compatibility-report` 参数。
///
/// 基线必须来自可复现来源：`--baseline-ref` 取 git 引用下同路径内容，
/// `--baseline` 取仓库内文件；两者都必须显式给出。
#[derive(Debug, Args)]
pub struct CompatibilityReportArgs {
    /// 基线 Schema 文件路径。
    #[arg(long, conflicts_with = "baseline_ref")]
    pub baseline: Option<String>,
    /// 基线 Schema 的 git 引用（例如 `origin/main`、`<sha>`）。
    #[arg(long, conflicts_with = "baseline")]
    pub baseline_ref: Option<String>,
    /// 当前 Schema 文件路径。
    #[arg(long)]
    pub current: String,
    /// 机器可读报告输出路径（JSON）。
    #[arg(long)]
    pub json_out: Option<String>,
    /// 人可读报告输出路径（Markdown）。
    #[arg(long)]
    pub markdown_out: Option<String>,
}

/// `abe schema check-compatibility-report` 参数。
#[derive(Debug, Args)]
pub struct CheckCompatibilityReportArgs {
    /// 本次实际差异（由 `compatibility-report` 产出的 JSON）。
    #[arg(long)]
    pub actual: String,
    /// 仓库中已提交的机器可读报告。
    #[arg(
        long,
        default_value = "docs/specifications/ir-schema-compatibility-report.json"
    )]
    pub report: String,
    /// 仓库中已提交的人可读报告。
    #[arg(
        long,
        default_value = "docs/specifications/ir-schema-compatibility-report.md"
    )]
    pub markdown: String,
}
