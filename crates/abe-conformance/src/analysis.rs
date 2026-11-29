//! Behaviour conformance and trustworthy assurance analysis (ABE-VIS-001 §9 Phase 4).
//!
//! Three inputs, one conclusion:
//! - **Design model**: the Canonical IR (the criterion, `ABE-ADR-001`);
//! - **Actual behaviour**: the Runtime event trajectory ([`ExecutionTimeline`], ordered by occurrence time);
//! - **Existing conclusion**: the four-state verdict of [`crate::report::ConformanceEngine`] — this module
//!   **reuses** it, without re-deciding conformance.
//!
//! Hard constraints (ABE-VIS-001 §7.1, §3.5):
//!
//! 1. `Uncovered` (a design path not yet exercised) is a **coverage** metric,
//!    with **no corresponding value** in ABE's four conformance states (`CONFORMANT` / `NON_CONFORMANT` / `PARTIAL` /
//!    `INCONCLUSIVE`), so it never enters `ConformanceReport.status`,
//!    and is carried independently by [`CoverageReport::uncovered`].
//! 2. The coverage denominator is the **total number of IR model elements** (states / transitions / actions),
//!    **not** a diagram node count, Mermaid line count, or test-case count.
//! 3. `UNKNOWN` / missing evidence must not map to "pass": this module only carries the verdict, it does not amplify the conclusion;
//!    when evidence is insufficient it yields the [`AnalysisOutcome::Inconclusive`] fact corresponding to
//!    `INCONCLUSIVE` / `PARTIAL`, never a "conformant".
//!
//! The view also declares semantic losses ([`DesignRuntimeComparison::known_semantic_losses`]):
//! dimensions that cannot be compared are stated explicitly, never silently dropped.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use abe_ir::{BehaviorTransition, CanonicalIrPackage};

use crate::events::RuntimeEventKind;
use crate::report::ConformanceStatus;
use crate::trace::{ExecutionTimeline, TimelineEntry};

/// Behaviour analysis rule set version.
pub const ANALYSIS_RULE_SET_VERSION: &str = "0.1.0";

/// Coverage denominator convention (mandatory, ABE-VIS-001 §3.5).
const DENOMINATOR_BASIS: &str = "denominator = the number of canonical IR model elements of that kind \
(states / transitions / actions), never a diagram node count, Mermaid line count or test-case count";

/// Coverage numerator convention (counting scope).
const COUNTING_SCOPE: &str = "numerator = model elements observed in the runtime event stream: \
transitions by an explicit `transition:<id>` reference whose states agree with the event, or — when \
no reference is present — by a unique (source, target) match; states by appearing as the source or \
target of an executed transition; actions by an executed tool call / dispatched action. Rejected \
attempts are attempts, not executions, and never count as covered";

/// Coverage evidence source.
const COVERAGE_EVIDENCE_SOURCE: &str =
    "runtime events of this execution (timeline order) cross-checked against the canonical IR";

/// The five analysis outcomes (ABE-VIS-001 §7.1).
///
/// The first four and the fifth are **not the same kind of metric**: `Uncovered` belongs to coverage,
/// while the other four belong to conformance. See [`AnalysisOutcome::conformance_status`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnalysisOutcome {
    /// Actual behaviour conforms to the model (`CONFORMANT`).
    Conformant,
    /// A design path not yet exercised — a **coverage** metric with no corresponding value in the four conformance states.
    Uncovered,
    /// Behaviour undefined by the model occurred (a kind of `NON_CONFORMANT`).
    Unexpected,
    /// A behaviour constraint was violated (a kind of `NON_CONFORMANT`).
    Violated,
    /// Insufficient evidence to decide (`INCONCLUSIVE`).
    Inconclusive,
}

impl AnalysisOutcome {
    /// All five outcomes (in a fixed order).
    pub fn all() -> [AnalysisOutcome; 5] {
        [
            AnalysisOutcome::Conformant,
            AnalysisOutcome::Uncovered,
            AnalysisOutcome::Unexpected,
            AnalysisOutcome::Violated,
            AnalysisOutcome::Inconclusive,
        ]
    }

    /// Machine-readable name.
    pub fn as_str(&self) -> &'static str {
        match self {
            AnalysisOutcome::Conformant => "conformant",
            AnalysisOutcome::Uncovered => "uncovered",
            AnalysisOutcome::Unexpected => "unexpected",
            AnalysisOutcome::Violated => "violated",
            AnalysisOutcome::Inconclusive => "inconclusive",
        }
    }

    /// Parse from a machine-readable name.
    pub fn parse(raw: &str) -> Option<Self> {
        Self::all().into_iter().find(|kind| kind.as_str() == raw)
    }

    /// Map to the four conformance states.
    ///
    /// `Uncovered` returns `None` — coverage is not conformance,
    /// and must not be forced into `ConformanceReport.status` (ABE-VIS-001 §7.1 hard constraint).
    pub fn conformance_status(self) -> Option<ConformanceStatus> {
        match self {
            AnalysisOutcome::Conformant => Some(ConformanceStatus::Conforming),
            AnalysisOutcome::Unexpected | AnalysisOutcome::Violated => {
                Some(ConformanceStatus::NonConforming)
            }
            AnalysisOutcome::Inconclusive => Some(ConformanceStatus::Inconclusive),
            AnalysisOutcome::Uncovered => None,
        }
    }

    /// Whether it belongs to the conformance verdict (four states) rather than a coverage metric.
    pub fn is_conformance_outcome(self) -> bool {
        self.conformance_status().is_some()
    }
}

/// A single analysis fact.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnalysisFinding {
    /// Outcome kind.
    pub outcome: AnalysisOutcome,
    /// Fact subject (an element reference, event identifier, or `conformance:report`).
    pub subject_ref: String,
    /// Human-readable detail.
    pub detail: String,
    /// Linked execution event (may be empty: a verdict-level fact does not correspond to a single event).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_id: Option<String>,
}

/// Counts of the five outcomes.
///
/// The `uncovered` count comes from [`CoverageReport::uncovered_total`]:
/// coverage gaps are carried only by the coverage view, not duplicated in [`BehaviorAnalysis::findings`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutcomeCounts {
    /// Number of `Conformant` facts.
    pub conformant: usize,
    /// Number of coverage gaps.
    pub uncovered: usize,
    /// Number of `Unexpected` facts.
    pub unexpected: usize,
    /// Number of `Violated` facts.
    pub violated: usize,
    /// Number of `Inconclusive` facts.
    pub inconclusive: usize,
}

impl OutcomeCounts {
    /// Count for a given outcome.
    pub fn of(&self, outcome: AnalysisOutcome) -> usize {
        match outcome {
            AnalysisOutcome::Conformant => self.conformant,
            AnalysisOutcome::Uncovered => self.uncovered,
            AnalysisOutcome::Unexpected => self.unexpected,
            AnalysisOutcome::Violated => self.violated,
            AnalysisOutcome::Inconclusive => self.inconclusive,
        }
    }

    /// Sum of the five counts.
    pub fn total(&self) -> usize {
        self.conformant + self.uncovered + self.unexpected + self.violated + self.inconclusive
    }
}

/// Coverage metric kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoverageMetric {
    /// State coverage.
    States,
    /// State transition coverage (`C_transition` in ABE-VIS-001 §3.5).
    Transitions,
    /// Action coverage.
    Actions,
}

impl CoverageMetric {
    /// All metrics (in a fixed order).
    pub fn all() -> [CoverageMetric; 3] {
        [
            CoverageMetric::States,
            CoverageMetric::Transitions,
            CoverageMetric::Actions,
        ]
    }

    /// Machine-readable name.
    pub fn as_str(&self) -> &'static str {
        match self {
            CoverageMetric::States => "states",
            CoverageMetric::Transitions => "transitions",
            CoverageMetric::Actions => "actions",
        }
    }

    /// Parse from a machine-readable name.
    pub fn parse(raw: &str) -> Option<Self> {
        Self::all()
            .into_iter()
            .find(|metric| metric.as_str() == raw)
    }
}

/// A model element that was not covered.
///
/// This is the **independent carrier** of `Uncovered`: it appears only in the coverage view,
/// and never becomes a value of `ConformanceReport.status`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageGap {
    /// Owning metric.
    pub metric: CoverageMetric,
    /// IR element reference (`state:` / `transition:` / `action:`).
    pub element_ref: String,
    /// Human-readable detail.
    pub detail: String,
}

/// Coverage of a single metric.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageMetricReport {
    /// Metric.
    pub metric: CoverageMetric,
    /// Denominator: total number of model elements of that kind in the IR (`ABE-VIS-001 §3.5`).
    pub model_element_total: usize,
    /// Numerator: number of model elements covered by this execution.
    pub covered: usize,
    /// Coverage in basis points (`7500` = 75.00%). Undefined when the denominator is 0 → `None`.
    pub percent_basis_points: Option<u32>,
    /// Coverage gaps (sorted by element reference).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub uncovered: Vec<CoverageGap>,
}

/// Coverage report.
///
/// Each of the three metrics carries its denominator / numerator / gaps, and declares the counting convention and evidence source;
/// coverage is **not** test coverage, nor a substitute for "the design is verified".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageReport {
    /// Source IR package identifier.
    pub source_ir_id: String,
    /// Source IR digest (the denominator comes from this IR, auditable by re-checking).
    pub source_ir_digest: String,
    /// Per-metric coverage (in a fixed order).
    pub metrics: Vec<CoverageMetricReport>,
    /// Denominator convention (mandatory declaration).
    pub denominator_basis: String,
    /// Numerator convention (counting scope).
    pub counting_scope: String,
    /// Evidence source.
    pub evidence_source: String,
}

impl CoverageReport {
    /// Coverage for a given metric.
    pub fn metric(&self, metric: CoverageMetric) -> Option<&CoverageMetricReport> {
        self.metrics.iter().find(|report| report.metric == metric)
    }

    /// Total number of coverage gaps.
    pub fn uncovered_total(&self) -> usize {
        self.metrics
            .iter()
            .map(|report| report.uncovered.len())
            .sum()
    }

    /// All coverage gaps (in metric order, sorted by element reference).
    pub fn uncovered_gaps(&self) -> impl Iterator<Item = &CoverageGap> {
        self.metrics
            .iter()
            .flat_map(|report| report.uncovered.iter())
    }
}

/// Comparison between the design model and the runtime trajectory (ABE-VIS-001 §7.2 comparison class 1).
///
/// The direction is "design → actual": whether design elements were executed; whether every actual event maps to a design element.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignRuntimeComparison {
    /// Design model (IR package) identifier.
    pub design_model_id: String,
    /// Design model digest.
    pub design_ir_digest: String,
    /// Actual execution identifier.
    pub execution_id: String,
    /// Total number of actual events.
    pub runtime_events: usize,
    /// Number of events with at least one reference locatable in the IR.
    pub mapped_events: usize,
    /// Events with no reference locatable in the IR (sorted by event identifier).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unmapped_event_ids: Vec<String>,
    /// Elements referenced by events but undefined by the model (sorted by reference).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unexpected_element_refs: Vec<String>,
    /// Elements present in the design but not covered by this execution (same source as coverage gaps, sorted by reference).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unexecuted_element_refs: Vec<String>,
    /// Dimensions this comparison cannot cover (required and non-empty).
    pub known_semantic_losses: Vec<String>,
}

/// The complete behaviour analysis of one execution.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BehaviorAnalysis {
    /// Execution identifier.
    pub execution_id: String,
    /// Analysis rule set version.
    pub rule_set_version: String,
    /// Existing conformance conclusion (carried over verbatim, not recomputed here).
    pub conformance_status: ConformanceStatus,
    /// Conformance facts (only the four conformance outcomes; `Uncovered` is not here).
    pub findings: Vec<AnalysisFinding>,
    /// Coverage (the independent carrier of `Uncovered`).
    pub coverage: CoverageReport,
    /// Design vs runtime comparison.
    pub design_to_runtime: DesignRuntimeComparison,
}

impl BehaviorAnalysis {
    /// Counts of the five outcomes.
    pub fn outcome_counts(&self) -> OutcomeCounts {
        let mut counts = OutcomeCounts::default();
        for finding in &self.findings {
            match finding.outcome {
                AnalysisOutcome::Conformant => counts.conformant += 1,
                AnalysisOutcome::Unexpected => counts.unexpected += 1,
                AnalysisOutcome::Violated => counts.violated += 1,
                AnalysisOutcome::Inconclusive => counts.inconclusive += 1,
                AnalysisOutcome::Uncovered => {}
            }
        }
        counts.uncovered = self.coverage.uncovered_total();
        counts
    }

    /// Count of a given outcome.
    pub fn count(&self, outcome: AnalysisOutcome) -> usize {
        self.outcome_counts().of(outcome)
    }

    /// Conformance facts of a given outcome (`Uncovered` has none, returns empty).
    pub fn findings_of(&self, outcome: AnalysisOutcome) -> Vec<&AnalysisFinding> {
        self.findings
            .iter()
            .filter(|finding| finding.outcome == outcome)
            .collect()
    }
}

// ---------------------------------------------------------------------------
// Analysis main flow
// ---------------------------------------------------------------------------

/// The set of covered model elements (as element reference text).
#[derive(Clone, Debug, Default)]
struct CoveredElements {
    states: BTreeSet<String>,
    transitions: BTreeSet<String>,
    actions: BTreeSet<String>,
}

impl CoveredElements {
    /// All element references (sorted).
    fn all_refs(&self) -> Vec<String> {
        let mut refs: Vec<String> = self
            .states
            .iter()
            .chain(self.transitions.iter())
            .chain(self.actions.iter())
            .cloned()
            .collect();
        refs.sort();
        refs
    }
}

/// Event-level analysis results.
struct ExecutionFacts {
    covered: CoveredElements,
    findings: Vec<AnalysisFinding>,
    mapped_event_ids: Vec<String>,
    unmapped_event_ids: Vec<String>,
    unexpected_element_refs: BTreeSet<String>,
}

/// Analyze one execution (ABE-VIS-001 §9 Phase 4).
///
/// The inputs are the IR (design model) and the existing timeline (actual behaviour + existing verdict);
/// the coverage numerator comes only from actual events, the denominator only from IR model elements.
pub fn analyze(ir: &CanonicalIrPackage, timeline: &ExecutionTimeline) -> BehaviorAnalysis {
    let facts = collect_facts(ir, timeline);
    let coverage = build_coverage(ir, &facts.covered);
    let design_to_runtime = build_comparison(ir, timeline, &facts, &coverage);

    let mut findings = facts.findings;
    // Violation facts: carry the structured classification of the existing verdict directly (no re-decision).
    let violated_event_ids: BTreeSet<String> = timeline
        .violations()
        .iter()
        .filter_map(|violation| violation.event_id.clone())
        .collect();
    for violation in timeline.violations() {
        findings.push(AnalysisFinding {
            outcome: AnalysisOutcome::Violated,
            subject_ref: violation
                .element_refs
                .first()
                .cloned()
                .or_else(|| violation.event_id.clone())
                .unwrap_or_else(|| format!("violation:{}", violation.kind.as_str())),
            detail: format!("{}: {}", violation.kind.as_str(), violation.description),
            event_id: violation.event_id.clone(),
        });
    }

    // Conformant facts: events that are mappable and do not fall under any violation.
    for event_id in &facts.mapped_event_ids {
        if violated_event_ids.contains(event_id) {
            continue;
        }
        findings.push(AnalysisFinding {
            outcome: AnalysisOutcome::Conformant,
            subject_ref: event_id.clone(),
            detail: "event is within the allowed behaviour and resolves to a design element"
                .to_string(),
            event_id: Some(event_id.clone()),
        });
    }

    // Insufficient evidence / observation: when the verdict is not "conformant", the reason must be stated.
    if timeline.status() != ConformanceStatus::Conforming {
        let codes: Vec<String> = timeline
            .diagnostics()
            .filter(|diagnostic| diagnostic.is_blocking())
            .map(|diagnostic| diagnostic.code.to_string())
            .collect();
        findings.push(AnalysisFinding {
            outcome: AnalysisOutcome::Inconclusive,
            subject_ref: "conformance:report".to_string(),
            detail: format!(
                "the conformance verdict is {} ({}) — behaviour cannot be judged conformant",
                timeline.status().as_str(),
                if codes.is_empty() {
                    "no blocking diagnostic recorded".to_string()
                } else {
                    codes.join(", ")
                }
            ),
            event_id: None,
        });
    }

    sort_findings(&mut findings);

    BehaviorAnalysis {
        execution_id: timeline.execution_id.clone(),
        rule_set_version: ANALYSIS_RULE_SET_VERSION.to_string(),
        conformance_status: timeline.status(),
        findings,
        coverage,
        design_to_runtime,
    }
}

fn sort_findings(findings: &mut [AnalysisFinding]) {
    findings.sort_by(|left, right| {
        left.outcome
            .cmp(&right.outcome)
            .then_with(|| left.subject_ref.cmp(&right.subject_ref))
            .then_with(|| left.event_id.cmp(&right.event_id))
            .then_with(|| left.detail.cmp(&right.detail))
    });
}

/// Iterate events: collect covered elements, event mapping states, and per-event facts.
fn collect_facts(ir: &CanonicalIrPackage, timeline: &ExecutionTimeline) -> ExecutionFacts {
    let mut facts = ExecutionFacts {
        covered: CoveredElements::default(),
        findings: Vec::new(),
        mapped_event_ids: Vec::new(),
        unmapped_event_ids: Vec::new(),
        unexpected_element_refs: BTreeSet::new(),
    };

    for entry in &timeline.entries {
        let event_id = entry.event_id().to_string();

        // 1. Reference resolution: whether the event can be located to a design element.
        let mut resolvable_refs = 0usize;
        for reference in &entry.event.behavior_element_refs {
            if let Some(resolved) = reference_resolution(ir, reference) {
                if resolved {
                    resolvable_refs += 1;
                } else {
                    facts.unexpected_element_refs.insert(reference.clone());
                    facts.findings.push(AnalysisFinding {
                        outcome: AnalysisOutcome::Unexpected,
                        subject_ref: reference.clone(),
                        detail: "the event references an element the design model does not define"
                            .to_string(),
                        event_id: Some(event_id.clone()),
                    });
                }
            }
        }
        if resolvable_refs > 0 {
            facts.mapped_event_ids.push(event_id.clone());
        } else {
            facts.unmapped_event_ids.push(event_id.clone());
            facts.findings.push(AnalysisFinding {
                outcome: AnalysisOutcome::Inconclusive,
                subject_ref: event_id.clone(),
                detail: if entry.event.behavior_element_refs.is_empty() {
                    "event carries no element reference; it cannot be mapped to the design model"
                        .to_string()
                } else {
                    "none of the event's references resolves in the design model".to_string()
                },
                event_id: Some(event_id.clone()),
            });
        }

        // 2. Collect coverage elements and structural facts by event kind.
        match entry.kind() {
            RuntimeEventKind::StateTransition => {
                collect_transition(ir, entry, &mut facts, &event_id);
            }
            RuntimeEventKind::ToolCall | RuntimeEventKind::ActionDispatched => {
                collect_executed_action(ir, entry, &mut facts, &event_id);
            }
            RuntimeEventKind::ActionRejected => {
                collect_rejected_action(ir, entry, &mut facts, &event_id);
            }
            _ => {}
        }
    }

    facts
}

/// Whether element references such as `state:<id>` / `transition:<id>` / `action:<id>` resolve in the IR.
///
/// Returns `None` when the reference is not an element reference (e.g. `rejection:`, `rejection_detail:`),
/// which does not participate in the "can the event be located to a design element" decision.
fn reference_resolution(ir: &CanonicalIrPackage, reference: &str) -> Option<bool> {
    let element = abe_ir::ElementRef::parse(reference);
    element.kind().map(|_| ir.contains_element(&element))
}

fn collect_transition(
    ir: &CanonicalIrPackage,
    entry: &TimelineEntry,
    facts: &mut ExecutionFacts,
    event_id: &str,
) {
    let source = entry
        .event
        .source_state
        .as_ref()
        .map(|state| state.as_str());
    let target = entry
        .event
        .target_state
        .as_ref()
        .map(|state| state.as_str());

    for state in [source, target].into_iter().flatten() {
        let reference = format!("state:{state}");
        if ir.state(state).is_some() {
            facts.covered.states.insert(reference);
        } else {
            facts.unexpected_element_refs.insert(reference.clone());
            facts.findings.push(AnalysisFinding {
                outcome: AnalysisOutcome::Unexpected,
                subject_ref: reference,
                detail: format!(
                    "the runtime entered or left state `{state}` which the design model does not define"
                ),
                event_id: Some(event_id.to_string()),
            });
        }
    }

    let references: Vec<&str> = entry
        .event
        .behavior_element_refs
        .iter()
        .filter_map(|reference| reference.strip_prefix("transition:"))
        .collect();

    if !references.is_empty() {
        for id in references {
            let reference = format!("transition:{id}");
            match ir
                .transitions
                .iter()
                .find(|transition| transition.transition_id.as_str() == id)
            {
                Some(transition) => {
                    if transition_states_match(transition, source, target) {
                        facts.covered.transitions.insert(reference);
                    } else {
                        facts.findings.push(AnalysisFinding {
                            outcome: AnalysisOutcome::Inconclusive,
                            subject_ref: reference,
                            detail: format!(
                                "the event references transition `{id}` but its states ({} -> {}) \
                                 differ from the model ({} -> {}) — coverage cannot be established",
                                source.unwrap_or("?"),
                                target.unwrap_or("?"),
                                transition.source_state.as_str(),
                                transition.target_state.as_str()
                            ),
                            event_id: Some(event_id.to_string()),
                        });
                    }
                }
                None => {
                    facts.unexpected_element_refs.insert(reference.clone());
                    facts.findings.push(AnalysisFinding {
                        outcome: AnalysisOutcome::Unexpected,
                        subject_ref: reference,
                        detail: format!(
                            "the event references transition `{id}` which the design model does not define"
                        ),
                        event_id: Some(event_id.to_string()),
                    });
                }
            }
        }
        return;
    }

    // When there is no explicit reference, look up by (source, target): only a unique match counts as covered; ambiguity is not guessed.
    let (Some(source), Some(target)) = (source, target) else {
        return;
    };
    let matches: Vec<&BehaviorTransition> = ir
        .transitions
        .iter()
        .filter(|transition| {
            transition.source_state.as_str() == source && transition.target_state.as_str() == target
        })
        .collect();
    match matches.len() {
        1 => {
            facts
                .covered
                .transitions
                .insert(format!("transition:{}", matches[0].transition_id.as_str()));
        }
        0 => {
            let reference = format!("transition:{source}->{target}");
            facts.unexpected_element_refs.insert(reference.clone());
            facts.findings.push(AnalysisFinding {
                outcome: AnalysisOutcome::Unexpected,
                subject_ref: reference,
                detail: format!(
                    "the runtime executed `{source}` -> `{target}` which the design model does not define"
                ),
                event_id: Some(event_id.to_string()),
            });
        }
        count => {
            facts.findings.push(AnalysisFinding {
                outcome: AnalysisOutcome::Inconclusive,
                subject_ref: format!("transition:{source}->{target}"),
                detail: format!(
                    "{count} model transitions share the pair `{source}` -> `{target}`; attach a \
                     `transition:<id>` reference to decide which one was executed"
                ),
                event_id: Some(event_id.to_string()),
            });
        }
    }
}

fn transition_states_match(
    transition: &BehaviorTransition,
    source: Option<&str>,
    target: Option<&str>,
) -> bool {
    match (source, target) {
        (Some(source), Some(target)) => {
            transition.source_state.as_str() == source && transition.target_state.as_str() == target
        }
        // When the event carries no states, the reference itself is the only coverage evidence.
        _ => true,
    }
}

fn collect_executed_action(
    ir: &CanonicalIrPackage,
    entry: &TimelineEntry,
    facts: &mut ExecutionFacts,
    event_id: &str,
) {
    let Some(action) = entry.event.action_id.as_ref() else {
        return;
    };
    let reference = format!("action:{}", action.as_str());
    if ir.action(action.as_str()).is_some() {
        facts.covered.actions.insert(reference);
    } else {
        facts.unexpected_element_refs.insert(reference.clone());
        facts.findings.push(AnalysisFinding {
            outcome: AnalysisOutcome::Unexpected,
            subject_ref: reference,
            detail: format!(
                "the runtime executed action `{}` which the design model does not define",
                action.as_str()
            ),
            event_id: Some(event_id.to_string()),
        });
    }
}

/// A rejected dispatch is an **attempt**, not an execution: it does not add to coverage, and is only recorded as `Unexpected` when the model does not define that action.
fn collect_rejected_action(
    ir: &CanonicalIrPackage,
    entry: &TimelineEntry,
    facts: &mut ExecutionFacts,
    event_id: &str,
) {
    let Some(action) = entry.event.action_id.as_ref() else {
        return;
    };
    if ir.action(action.as_str()).is_some() {
        return;
    }
    let reference = format!("action:{}", action.as_str());
    facts.unexpected_element_refs.insert(reference.clone());
    facts.findings.push(AnalysisFinding {
        outcome: AnalysisOutcome::Unexpected,
        subject_ref: reference,
        detail: format!(
            "the runtime attempted action `{}` which the design model does not define (rejected, \
             so it is not counted as executed)",
            action.as_str()
        ),
        event_id: Some(event_id.to_string()),
    });
}

fn build_coverage(ir: &CanonicalIrPackage, covered: &CoveredElements) -> CoverageReport {
    let states = metric_report(
        CoverageMetric::States,
        ir.states.iter().map(|state| {
            (
                format!("state:{}", state.state_id.as_str()),
                format!("state `{}` was never reached", state.state_id.as_str()),
            )
        }),
        &covered.states,
    );
    let transitions = metric_report(
        CoverageMetric::Transitions,
        ir.transitions.iter().map(|transition| {
            (
                format!("transition:{}", transition.transition_id.as_str()),
                format!(
                    "transition `{}` ({} -> {}) was never executed",
                    transition.transition_id.as_str(),
                    transition.source_state.as_str(),
                    transition.target_state.as_str()
                ),
            )
        }),
        &covered.transitions,
    );
    let actions = metric_report(
        CoverageMetric::Actions,
        ir.actions.iter().map(|action| {
            (
                format!("action:{}", action.action_id.as_str()),
                format!("action `{}` was never executed", action.action_id.as_str()),
            )
        }),
        &covered.actions,
    );

    CoverageReport {
        source_ir_id: ir.package_id.as_str().to_string(),
        source_ir_digest: ir.digest().as_str().to_string(),
        metrics: vec![states, transitions, actions],
        denominator_basis: DENOMINATOR_BASIS.to_string(),
        counting_scope: COUNTING_SCOPE.to_string(),
        evidence_source: COVERAGE_EVIDENCE_SOURCE.to_string(),
    }
}

fn metric_report(
    metric: CoverageMetric,
    elements: impl Iterator<Item = (String, String)>,
    covered: &BTreeSet<String>,
) -> CoverageMetricReport {
    let mut total = 0usize;
    let mut covered_count = 0usize;
    let mut gaps = Vec::new();
    for (element_ref, detail) in elements {
        total += 1;
        if covered.contains(&element_ref) {
            covered_count += 1;
        } else {
            gaps.push(CoverageGap {
                metric,
                element_ref,
                detail,
            });
        }
    }
    gaps.sort_by(|left, right| left.element_ref.cmp(&right.element_ref));
    CoverageMetricReport {
        metric,
        model_element_total: total,
        covered: covered_count,
        percent_basis_points: percent_basis_points(covered_count, total),
        uncovered: gaps,
    }
}

/// Coverage in basis points (floored). The ratio is undefined when the denominator is 0.
fn percent_basis_points(covered: usize, total: usize) -> Option<u32> {
    if total == 0 {
        return None;
    }
    u32::try_from(covered.saturating_mul(10_000) / total).ok()
}

fn build_comparison(
    ir: &CanonicalIrPackage,
    timeline: &ExecutionTimeline,
    facts: &ExecutionFacts,
    coverage: &CoverageReport,
) -> DesignRuntimeComparison {
    let mut unmapped = facts.unmapped_event_ids.clone();
    unmapped.sort();
    let mut unexpected: Vec<String> = facts.unexpected_element_refs.iter().cloned().collect();
    unexpected.sort();
    let mut unexecuted: Vec<String> = coverage
        .uncovered_gaps()
        .map(|gap| gap.element_ref.clone())
        .collect();
    unexecuted.sort();
    unexecuted.dedup();

    DesignRuntimeComparison {
        design_model_id: ir.package_id.as_str().to_string(),
        design_ir_digest: ir.digest().as_str().to_string(),
        execution_id: timeline.execution_id.clone(),
        runtime_events: timeline.entries.len(),
        mapped_events: facts.mapped_event_ids.len(),
        unmapped_event_ids: unmapped,
        unexpected_element_refs: unexpected,
        unexecuted_element_refs: unexecuted,
        known_semantic_losses: vec![
            "only states, transitions and actions have a runtime event projection; requirements, \
             goals, tasks, interactions, workflows, messages and constraints cannot be covered by \
             RuntimeEvent"
                .to_string(),
            "the event stream carries no tool inputs or outputs, so behaviour inside a tool is \
             invisible to this comparison"
                .to_string(),
            "coverage of model elements is not test coverage: a percentage here describes one \
             execution, not the assertions of a test suite"
                .to_string(),
        ],
    }
}

// ---------------------------------------------------------------------------
// Behaviour regression and deviation analysis (ABE-VIS-001 §7.2 comparison class 3)
// ---------------------------------------------------------------------------

/// Regression verdict.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegressionVerdict {
    /// No regression observed (no coverage lost, no new violation). **Not** equivalent to "conformant".
    NoRegression,
    /// A regression occurred: coverage lost or a new violation.
    Regression,
    /// The two executions are not comparable (missing events).
    NotComparable,
}

impl RegressionVerdict {
    /// Machine-readable name.
    pub fn as_str(&self) -> &'static str {
        match self {
            RegressionVerdict::NoRegression => "no_regression",
            RegressionVerdict::Regression => "regression",
            RegressionVerdict::NotComparable => "not_comparable",
        }
    }
}

/// Behaviour regression and deviation analysis of two executions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegressionReport {
    /// Baseline execution.
    pub baseline_execution_id: String,
    /// Current execution.
    pub current_execution_id: String,
    /// Whether the two executions are comparable.
    pub comparable: bool,
    /// The reason they are not comparable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_comparable_reason: Option<String>,
    /// Model elements newly covered by the current execution (not covered by the baseline).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub newly_covered: Vec<String>,
    /// Model elements covered by the baseline but not the current execution (coverage regression).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lost_coverage: Vec<String>,
    /// New violations in the current execution (sorted by signature).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub new_violations: Vec<String>,
    /// Violations in the baseline but not the current execution (sorted by signature).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub resolved_violations: Vec<String>,
    /// Verdict.
    pub verdict: RegressionVerdict,
    /// The verdict's applicability boundary (required and non-empty).
    pub known_semantic_losses: Vec<String>,
}

impl RegressionReport {
    /// Whether a regression was observed.
    pub fn is_regression(&self) -> bool {
        self.verdict == RegressionVerdict::Regression
    }
}

/// Compare two executions (against the same design model).
///
/// Judgement convention: lost coverage or a new violation is a regression. When either execution lacks events, the verdict is
/// `NotComparable` — "no comparable data" must not be read as "no regression".
pub fn compare_executions(
    ir: &CanonicalIrPackage,
    baseline: &ExecutionTimeline,
    current: &ExecutionTimeline,
) -> RegressionReport {
    let baseline_facts = collect_facts(ir, baseline);
    let current_facts = collect_facts(ir, current);

    let baseline_covered: BTreeSet<String> =
        baseline_facts.covered.all_refs().into_iter().collect();
    let current_covered: BTreeSet<String> = current_facts.covered.all_refs().into_iter().collect();

    let newly_covered: Vec<String> = current_covered
        .difference(&baseline_covered)
        .cloned()
        .collect();
    let lost_coverage: Vec<String> = baseline_covered
        .difference(&current_covered)
        .cloned()
        .collect();

    let baseline_violations: BTreeSet<String> = violation_signatures(baseline);
    let current_violations: BTreeSet<String> = violation_signatures(current);
    let new_violations: Vec<String> = current_violations
        .difference(&baseline_violations)
        .cloned()
        .collect();
    let resolved_violations: Vec<String> = baseline_violations
        .difference(&current_violations)
        .cloned()
        .collect();

    let comparable = !baseline.entries.is_empty() && !current.entries.is_empty();
    let not_comparable_reason = if comparable {
        None
    } else if baseline.entries.is_empty() && current.entries.is_empty() {
        Some("neither execution carries runtime events".to_string())
    } else if baseline.entries.is_empty() {
        Some("the baseline execution carries no runtime events".to_string())
    } else {
        Some("the current execution carries no runtime events".to_string())
    };

    let verdict = if !comparable {
        RegressionVerdict::NotComparable
    } else if !lost_coverage.is_empty() || !new_violations.is_empty() {
        RegressionVerdict::Regression
    } else {
        RegressionVerdict::NoRegression
    };

    RegressionReport {
        baseline_execution_id: baseline.execution_id.clone(),
        current_execution_id: current.execution_id.clone(),
        comparable,
        not_comparable_reason,
        newly_covered,
        lost_coverage,
        new_violations,
        resolved_violations,
        verdict,
        known_semantic_losses: vec![
            "the comparison covers states, transitions and actions only; other model element kinds \
             have no runtime projection"
                .to_string(),
            "violations are compared by their exact recorded signature: a reworded violation of the \
             same class appears as one resolved plus one new violation"
                .to_string(),
            "no_regression means neither coverage was lost nor a violation was added — it does not \
             mean the current execution is conformant (read the conformance status separately)"
                .to_string(),
        ],
    }
}

fn violation_signatures(timeline: &ExecutionTimeline) -> BTreeSet<String> {
    timeline
        .violations()
        .iter()
        .map(|violation| {
            format!(
                "{}|{}|{}",
                violation.kind.as_str(),
                violation.event_id.clone().unwrap_or_default(),
                violation.description
            )
        })
        .collect()
}
