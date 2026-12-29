//! CLI command definitions.

use clap::{Args, Parser, Subcommand};

/// The ABE command-line entry point.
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
    /// Subcommands.
    #[command(subcommand)]
    pub command: Command,
}

/// The set of subcommands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Create a project skeleton.
    Init(InitArgs),
    /// Validate the IR / project.
    Validate(ValidateArgs),
    /// Model view generation and checking.
    #[command(subcommand)]
    Model(ModelCommand),
    /// Run the reference Runtime (enforce the contract and produce events and evidence).
    Run(RuntimeArgs),
    /// Run cross-model consistency checks.
    CrossCheck(CrossCheckArgs),
    /// Generate derived visualization views (Mermaid etc.).
    ///
    /// The visualization artifact is **not** the source of truth: the authoritative model is still carried by the
    /// native format produced by `model generate`.
    Visualize(VisualizeArgs),
    /// Run formal verification.
    Verify(VerifyArgs),
    /// Generate the Runtime Contract.
    Compile(CompileArgs),
    /// Check an execution trajectory.
    Conformance(ConformanceArgs),
    /// Rebuild the execution timeline and dynamic views from Runtime events (ABE-VIS-001 Phase 3).
    ///
    /// Events are ordered by **occurrence time** (`observed_at`); collection time is used only to diagnose
    /// lateness and collection lag. The conformance verdict reuses the `abe conformance` judgment.
    Trace(TraceArgs),
    /// The behavior conformance and trust-assurance analysis view (ABE-VIS-001 Phase 4).
    ///
    /// Provides in one shot the five result classes, coverage computed over model elements, the link between authorization decisions and execution events,
    /// trust-assurance evidence and behavior regression deviation. The conformance verdict reuses the `abe conformance` judgment,
    /// and `Uncovered` appears only in the coverage, never in the four conformance states.
    Assurance(AssuranceArgs),
    /// The read-only workbench bundle (ABE-VIS-02 / ABE-ADR-012 decision 9).
    #[command(subcommand)]
    Workspace(WorkspaceCommand),
    /// Summarize the Assurance report.
    Report(ReportArgs),
    /// Canonical IR Schema compatibility report and gate (ABE-GOV-02).
    #[command(subcommand)]
    Schema(SchemaCommand),
    /// Start the ABE REST API HTTP server.
    Serve(ServeArgs),
}

/// The `abe serve` arguments.
#[derive(Debug, Args)]
pub struct ServeArgs {
    /// TCP socket address to bind.
    #[arg(long, default_value = "127.0.0.1:8080")]
    pub bind: String,
    /// Optional root directory for persistent project packages (`FileStore`).
    #[arg(long)]
    pub storage_root: Option<String>,
    /// Optional SQLite artifact index database path.
    #[arg(long)]
    pub index_db: Option<String>,
    /// Optional bearer token protecting `/v1/*` routes (defaults to `ABE_API_TOKEN` if set).
    #[arg(long)]
    pub bearer_token: Option<String>,
    /// SQLite replay-guard database for the evidence verification service.
    ///
    /// Required as soon as a trust ring is configured (`ABE_TRUST_KEYS`): the
    /// verification service refuses to start without a persistent replay
    /// guard, because an in-memory guard drops every replay decision on
    /// restart and is not shared between instances (audit finding ABE-N02).
    /// Defaults to `ABE_REPLAY_DB` when that variable is set.
    #[arg(long)]
    pub replay_db: Option<String>,
}

/// The `abe workspace` subcommands.
#[derive(Debug, Subcommand)]
pub enum WorkspaceCommand {
    /// Build the read-only workbench bundle from the Canonical IR (IR → read-only bundle → frontend).
    Bundle(WorkspaceBundleArgs),
}

/// The `abe init` arguments.
#[derive(Debug, Args)]
pub struct InitArgs {
    /// Project identifier.
    #[arg(long)]
    pub project_id: String,
    /// Project name.
    #[arg(long)]
    pub name: String,
    /// Output directory.
    #[arg(long, default_value = ".")]
    pub output: String,
    /// Project template.
    #[arg(long, default_value = "tool-agent")]
    pub template: String,
}

/// The `abe validate` arguments.
#[derive(Debug, Args)]
pub struct ValidateArgs {
    /// Canonical IR file path.
    #[arg(long)]
    pub ir: String,
    /// Behavior profile identifier.
    #[arg(long)]
    pub profile: Option<String>,
    /// Strict mode: warnings are also treated as failures.
    #[arg(long)]
    pub strict: bool,
    /// Output diagnostics as JSON.
    #[arg(long)]
    pub json: bool,
}

/// The model subcommands.
#[derive(Debug, Subcommand)]
pub enum ModelCommand {
    /// Generate model views.
    Generate(ModelGenerateArgs),
    /// Parse / check a model.
    Check(ModelCheckArgs),
}

/// The `abe runtime` arguments.
#[derive(Debug, Args)]
pub struct RuntimeArgs {
    /// Runtime Contract file path.
    #[arg(long)]
    pub contract: String,
    /// Execution identifier.
    #[arg(long, default_value = "exec:local")]
    pub execution_id: String,
    /// Whether to grant the `tool.read` capability (used to demonstrate enforcement).
    #[arg(long)]
    pub grant_capability: Option<String>,
    /// Output directory (writes event and evidence JSON).
    #[arg(long, default_value = "generated/runtime")]
    pub output: String,
}

/// The `abe cross-check` arguments.
#[derive(Debug, Args)]
pub struct CrossCheckArgs {
    /// Canonical IR file path.
    #[arg(long)]
    pub ir: String,
    /// MSC model file path (optional).
    #[arg(long)]
    pub msc: Option<String>,
    /// SDL model file path (optional).
    #[arg(long)]
    pub sdl: Option<String>,
    /// BPMN model file path (optional).
    #[arg(long)]
    pub bpmn: Option<String>,
    /// Runtime Contract file path (optional).
    #[arg(long)]
    pub contract: Option<String>,
    /// Output diagnostics as JSON.
    #[arg(long)]
    pub json: bool,
}

/// The `abe visualize` arguments.
#[derive(Debug, Args)]
pub struct VisualizeArgs {
    /// Canonical IR file path (required for IR-derived views; may be omitted when rendering only architecture / dependency views).
    #[arg(long)]
    pub ir: Option<String>,
    /// Visualization backend: mermaid.
    #[arg(long, default_value = "mermaid")]
    pub backend: String,
    /// View kinds (repeatable or comma-separated): sequence / state / flowchart / activity /
    /// workflow / architecture / dependency / all。
    ///
    /// Defaults to rendering sequence, state, flowchart (consistent with R1.0 behavior).
    #[arg(long, value_delimiter = ',')]
    pub view: Vec<String>,
    /// Output formats (repeatable or comma-separated): mermaid / svg / png / pdf.
    ///
    /// Defaults to writing only Mermaid text.
    #[arg(long, value_delimiter = ',')]
    pub format: Vec<String>,
    /// The fact root directory for architecture / dependency views (the repo root containing `crates/`).
    #[arg(long)]
    pub architecture_root: Option<String>,
    /// Print the machine-readable node index as JSON (node_id ⇄ ir_element_ref).
    #[arg(long)]
    pub json: bool,
    /// Output directory.
    #[arg(long, default_value = "generated/diagrams")]
    pub output: String,
}

/// The `abe model generate` arguments.
#[derive(Debug, Args)]
pub struct ModelGenerateArgs {
    /// Canonical IR file path.
    #[arg(long)]
    pub ir: String,
    /// Backend：msc / sdl / bpmn。
    #[arg(long)]
    pub backend: String,
    /// Output directory.
    #[arg(long, default_value = "generated")]
    pub output: String,
}

/// The `abe model check` arguments.
#[derive(Debug, Args)]
pub struct ModelCheckArgs {
    /// Model file path.
    #[arg(long)]
    pub model: String,
    /// Backend：msc / sdl / bpmn。
    #[arg(long)]
    pub backend: String,
}

/// The `abe verify` arguments.
#[derive(Debug, Args)]
pub struct VerifyArgs {
    /// Canonical IR file path.
    #[arg(long)]
    pub ir: String,
    /// Property identifier. The petri analyzer treats it as a property class (`deadlock` / `reachability`).
    #[arg(long)]
    pub property: Option<String>,
    /// Verifier：tla / alloy / petri。
    #[arg(long)]
    pub verifier: String,
    /// Timeout in seconds.
    #[arg(long, default_value_t = 60)]
    pub timeout: u64,
    /// Counterexample archive directory. When given, the `COUNTEREXAMPLE_FOUND` trajectory is written to disk as readable JSON.
    #[arg(long)]
    pub archive_dir: Option<String>,
}

/// The `abe compile` arguments.
#[derive(Debug, Args)]
pub struct CompileArgs {
    /// Canonical IR file path.
    #[arg(long)]
    pub ir: String,
    /// Target Runtime.
    #[arg(long, default_value = "reference")]
    pub target_runtime: String,
    /// Behavior profile.
    #[arg(long)]
    pub profile: Option<String>,
    /// Output directory.
    #[arg(long, default_value = "generated")]
    pub output: String,
}

/// The `abe conformance` arguments.
#[derive(Debug, Args)]
pub struct ConformanceArgs {
    /// Runtime Contract file path.
    #[arg(long)]
    pub contract: String,
    /// Runtime Event file path (JSON array).
    #[arg(long)]
    pub events: String,
    /// Evidence file path (JSON array).
    #[arg(long)]
    pub evidence: String,
    /// Evidence payload root directory.
    ///
    /// When given, payloads are read relative to that directory by `payload_ref` and `integrity_digest` is recomputed
    /// (digest mismatch or unavailable payload → `ABE-CONF-016`). When not given, only envelope-level checks run,
    /// and the report's `assurance_note` explicitly states that the digest was not recomputed.
    #[arg(long)]
    pub payload_root: Option<String>,
    /// Output the report as JSON.
    #[arg(long)]
    pub json: bool,
}

/// The `abe trace` arguments.
#[derive(Debug, Args)]
pub struct TraceArgs {
    /// Runtime Event file path (JSON array).
    ///
    /// An event's occurrence time is its `observed_at`; the collection time is stamped during this run,
    /// and the two are recorded independently (ABE-VIS-001 §3.3).
    #[arg(long)]
    pub events: String,
    /// Runtime Contract file path (reuses the existing conformance verdict).
    #[arg(long)]
    pub contract: String,
    /// Evidence file path (JSON array).
    #[arg(long)]
    pub evidence: Option<String>,
    /// Evidence payload root directory; when given, `integrity_digest` is recomputed (`ABE-CONF-016`).
    #[arg(long)]
    pub payload_root: Option<String>,
    /// Views: timeline / sequence / agent_state / tool_trace / recovery / all.
    ///
    /// When not given, all views are rendered.
    #[arg(long)]
    pub view: Vec<String>,
    /// Trajectory store (SQLite) path; when given, collected events are written idempotently.
    #[arg(long)]
    pub store: Option<String>,
    /// View output directory; when not given, prints to standard output.
    #[arg(long)]
    pub out_dir: Option<String>,
    /// Output the summary and view content as JSON.
    #[arg(long)]
    pub json: bool,
}

/// The `abe assurance` arguments (ABE-VIS-001 Phase 4).
#[derive(Debug, Args)]
pub struct AssuranceArgs {
    /// Canonical IR file path (the criterion and denominator source for coverage).
    #[arg(long)]
    pub ir: String,
    /// Runtime Contract file path (the declaration basis for the security view; reuses the existing conformance verdict).
    #[arg(long)]
    pub contract: String,
    /// Runtime Event file path (JSON array).
    #[arg(long)]
    pub events: String,
    /// Evidence file path (JSON array).
    #[arg(long)]
    pub evidence: Option<String>,
    /// Evidence payload root directory; when given, `integrity_digest` is recomputed (`ABE-CONF-016`).
    #[arg(long)]
    pub payload_root: Option<String>,
    /// The baseline execution's event file; when given, behavior regression and deviation analysis is emitted.
    #[arg(long)]
    pub baseline_events: Option<String>,
    /// Formal verification report (`VerificationReport` JSON array).
    ///
    /// Not given means "no verification verdict": the conclusion does not become supported because of this.
    #[arg(long)]
    pub verification_report: Option<String>,
    /// Output all analysis results as JSON.
    #[arg(long)]
    pub json: bool,
    /// Output file; when not given, prints to standard output.
    #[arg(long)]
    pub out: Option<String>,
}

/// The `abe workspace bundle` arguments.
#[derive(Debug, Args)]
pub struct WorkspaceBundleArgs {
    /// Canonical IR file paths (repeatable; one per model, forming the data plane for multi-model navigation).
    #[arg(long = "model", value_name = "CANONICAL_IR")]
    pub model: Vec<String>,
    /// `abe trace --json` artifact path (embedded verbatim, not recomputed in the frontend).
    #[arg(long)]
    pub trace: Option<String>,
    /// `abe assurance --json` artifact path (embedded verbatim, not recomputed in the frontend).
    #[arg(long)]
    pub assurance: Option<String>,
    /// Output bundle path.
    #[arg(long, default_value = "generated/workspace/workspace-bundle.json")]
    pub out: String,
}

/// The `abe report` arguments.
#[derive(Debug, Args)]
pub struct ReportArgs {
    /// Input directory.
    #[arg(long, default_value = "generated")]
    pub input: String,
    /// Output format: json / md / html.
    #[arg(long, default_value = "json")]
    pub format: String,
    /// Output file.
    #[arg(long)]
    pub out: Option<String>,
}

/// The `abe schema` subcommands.
#[derive(Debug, Subcommand)]
pub enum SchemaCommand {
    /// Compare two Canonical IR Schemas and produce a compatibility report (JSON + Markdown).
    CompatibilityReport(CompatibilityReportArgs),
    /// Verify that the committed compatibility report covers this run's actual differences; breaking changes must fail.
    CheckCompatibilityReport(CheckCompatibilityReportArgs),
}

/// The `abe schema compatibility-report` arguments.
///
/// The baseline must come from a reproducible source: `--baseline-ref` takes the same-path content at a git reference,
/// `--baseline` takes a file in the repository; both must be given explicitly.
#[derive(Debug, Args)]
pub struct CompatibilityReportArgs {
    /// Baseline Schema file path.
    #[arg(long, conflicts_with = "baseline_ref")]
    pub baseline: Option<String>,
    /// The baseline Schema's git reference (e.g. `origin/main`, `<sha>`).
    #[arg(long, conflicts_with = "baseline")]
    pub baseline_ref: Option<String>,
    /// Current Schema file path.
    #[arg(long)]
    pub current: String,
    /// Machine-readable report output path (JSON).
    #[arg(long)]
    pub json_out: Option<String>,
    /// Human-readable report output path (Markdown).
    #[arg(long)]
    pub markdown_out: Option<String>,
}

/// The `abe schema check-compatibility-report` arguments.
#[derive(Debug, Args)]
pub struct CheckCompatibilityReportArgs {
    /// This run's actual differences (the JSON produced by `compatibility-report`).
    #[arg(long)]
    pub actual: String,
    /// The machine-readable report committed in the repository.
    #[arg(
        long,
        default_value = "docs/specifications/ir-schema-compatibility-report.json"
    )]
    pub report: String,
    /// The human-readable report committed in the repository.
    #[arg(
        long,
        default_value = "docs/specifications/ir-schema-compatibility-report.md"
    )]
    pub markdown: String,
}
