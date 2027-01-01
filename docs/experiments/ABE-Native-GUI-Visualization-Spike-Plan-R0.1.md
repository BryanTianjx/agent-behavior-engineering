# ABE Native GUI + Visualization Engine Spike Plan R0.1

- Status: **Planned — no execution evidence yet**
- Date: 2027-01-01
- Parent proposals: ABE-ADR-GUI-001, ABE-ADR-VIS-001
- Baseline: main at f5e385b709b883cd10e3e68625d02aa14df3634f
- Execution target: isolated branch/worktree; Windows 11 x64; Rust MSVC toolchain
- Rule: no changes to main, no production Workspace membership changes, no PR/merge/release

## 1. Purpose

Determine whether a Rust-native desktop shell and a renderer-neutral visualization engine provide sufficient engineering value for ABE without weakening existing domain, assurance, traceability or product-scope boundaries.

This plan is not evidence that the spike has run. Results must be recorded only after commands and tests have actually executed on the target environment.

## 2. Candidate Stack

| Concern | Candidate | Evaluation status |
|---|---|---|
| Desktop shell | egui + eframe | Primary candidate |
| GPU rendering | wgpu | Candidate; test hardware/backend fallback |
| Generic graph | egui_graphs | Optional candidate; IR relationship view only |
| Graph algorithms | petgraph | Optional internal data structure |
| Timeline | egui_plot or custom painter | Compare |
| MSC / SDL / BPMN | Custom domain renderers | Required prototype |
| Layout | deterministic domain layout; Graphviz comparison | Compare; do not assume ELK parity |
| Application integration | existing ABE Application/API boundary | Inspect and adapt; no direct Runtime access |

## 3. Spike Isolation

Create a disposable experimental package outside the production Workspace membership, for example:

~~~text
experiments/native-gui-visualization-spike/
  Cargo.toml
  src/main.rs
  src/app.rs
  src/fixtures.rs
  src/view_model.rs
  src/layout.rs
  src/renderers/
    mod.rs
    ir_graph.rs
    msc.rs
    sdl.rs
    bpmn.rs
    timeline.rs
  benches/
  README.md
~~~

Do not add this package to the root [workspace].members. If Cargo workspace discovery requires exclusion, document the exact mechanism and ensure normal workspace commands remain unchanged. Do not modify production crates to make the spike compile.

## 4. Test Workloads

Generate deterministic fixtures with 100, 1,000 and 10,000 elements where applicable:
- IR graph: nodes, edges, containment and cross-references;
- MSC: participants, ordered messages, alt/loop/par fragments;
- SDL: states, transitions, signals, procedures and nested structures;
- BPMN: tasks, events, gateways, pools, lanes and sequence/message flows;
- execution trace: events, spans, timestamps, causal links and source references.

Fixture generation must be deterministic and versioned. Store fixture digests with results.

## 5. Experiments and Measurements

### E1 — Native shell and Windows behavior

Measure cold startup, idle memory, resize behavior, DPI scaling (100/125/150/200%), multi-monitor movement, keyboard navigation, high-contrast/theme behavior, accessibility tree exposure, GPU backend startup and software/fallback behavior.

### E2 — IR graph

Compare custom egui Painter and egui_graphs for:
- initial render time;
- steady-state frame time;
- memory;
- hit testing and selection latency;
- pan/zoom latency;
- search and focus latency;
- no-node-loss and stable-ID preservation.

### E3 — Domain-specific diagrams

Prototype MSC, SDL and BPMN separately. Record supported constructs, unsupported constructs, layout quality, overlap/collision counts, edge crossings where measurable, text clipping, determinism and source-element traceability.

Do not score a renderer as passing if it silently drops a construct.

### E4 — Runtime timeline

Use fixture data only. Verify that UI updates are asynchronous, bounded and coalesced without changing authoritative event persistence. Measure event-to-display latency and UI responsiveness under burst load.

### E5 — Boundary and safety

Prove:
- experimental GUI code has no dependency path into core/domain/runtime;
- no UI callback mutates Canonical IR or evidence;
- untrusted labels/artifacts are displayed as text and never executed;
- renderer failure cannot become PASS/VERIFIED;
- UI close/disconnect does not cancel durable work implicitly.

## 6. Acceptance Thresholds

These are provisional spike gates, not product SLA promises:

| Metric | Provisional gate |
|---|---|
| Startup to usable shell | P95 <= 2.5 s on declared reference PC |
| Idle memory | Record baseline; target <= 150 MiB, investigate above |
| 100-element graph | P95 interaction frame <= 16.7 ms |
| 1,000-element graph | P95 interaction frame <= 33.3 ms with basic culling/filtering |
| 10,000-element graph | No crash/hang; filtered/virtualized exploration usable; publish measured latency |
| Selection latency | P95 <= 100 ms for visible elements |
| Trace display latency | P95 <= 1 s under declared fixture load |
| Determinism | Identical input/options produce identical layout output or documented deterministic tolerance |
| Semantic preservation | 100% of fixture source elements represented or explicitly filtered/diagnosed |
| Boundary | Zero GUI dependency in core/domain/runtime crates |

If a threshold is missed, record the measurement and reason; do not tune or suppress the test without documenting the trade-off.

## 7. Commands and Evidence Capture

Run on the declared Windows 11 reference machine using the pinned toolchain:

~~~powershell
rustc -Vv
cargo -V
cargo check --manifest-path experiments/native-gui-visualization-spike/Cargo.toml
cargo test --manifest-path experiments/native-gui-visualization-spike/Cargo.toml
cargo bench --manifest-path experiments/native-gui-visualization-spike/Cargo.toml
~~~

Capture:
- OS build, CPU, RAM, GPU and driver;
- Rust toolchain and dependency lockfile;
- exact command lines and exit codes;
- raw benchmark output;
- fixture generator version and SHA-256 digests;
- screenshots or recordings for DPI, layout and interaction checks;
- known failures, skipped tests and unsupported diagram constructs.

Do not claim Windows-native compatibility based solely on Linux/WSL compilation.

## 8. Deliverables

1. Spike source under the isolated experiment directory.
2. ABE-GUI-VIS-SPIKE-REPORT-R0.1.md with raw measurements and evidence references.
3. Framework decision: adopt / reject / extend evaluation.
4. Renderer coverage matrix for MSC, SDL, BPMN, IR graph and trace.
5. Architecture boundary test report.
6. Updated ADR recommendation (accept, revise or reject), without automatically changing their status.

## 9. Exit Criteria

The spike is complete only when all experiments have recorded outcomes, the evidence bundle is reproducible, unsupported cases are disclosed, and an independent reviewer can reproduce the measurements.

Until then, both parent ADRs remain Proposed, ABE-ADR-014 remains authoritative, and no production implementation is authorized.
