# ABE-ADR-GUI-001 — Native Desktop GUI Architecture Proposal

- Status: **Proposed** (architecture change proposal; not an implementation authorization)
- Date: 2027-01-01
- Scope: Optional Windows-native desktop engineering client
- Supersedes: None while Proposed
- Requires explicit maintainer acceptance before changing product scope
- Related: ABE-ADR-001, ABE-ADR-010, ABE-ADR-011, ABE-ADR-014, ABE-ADR-015, ABE-ADR-016; ABE-ADR-VIS-001

## 1. Context

ABE-ADR-014 was Accepted on 2026-12-26 and explicitly limits the current interactive visualization deliverable to TUI, excluding Web UI and all Desktop GUI clients. This proposal is a deliberate reconsideration of that scope, prompted by the need to evaluate a Windows-native professional engineering workbench.

This document does not silently amend or supersede ABE-ADR-014. Until this ADR is accepted by the maintainer, the existing TUI-only decision remains authoritative and no desktop GUI is part of the committed product roadmap.

The proposed client must preserve ABE's defining boundaries: Canonical Behavior IR remains the authoritative behavior model; visualization is derived and non-authoritative; domain, compiler, runtime, evidence, assurance and conformance logic remain independent of presentation technology.

## 2. Decision Drivers

1. Windows 11 x64 is the initial target platform.
2. UI implementation should be Rust-native; a browser/WebView is not the rendering foundation.
3. The client should support professional engineering workflows: project navigation, IR inspection, model visualization, trace inspection, diagnostics and evidence navigation.
4. UI responsiveness must not block or alter Runtime execution.
5. Existing CLI, static exports and TUI remain independently usable.
6. The proposal must not force a Workspace-wide crate reorganization or change frozen core crate boundaries.
7. No visualization output may become evidence or a source of behavior semantics.

## 3. Proposed Decision

### D1 — Optional Native Desktop Frontend

If accepted, ABE may add a Windows-native desktop frontend as an additional presentation client. It does not replace the CLI or TUI.

The initial implementation candidate is **egui + eframe**. This is a candidate for a time-boxed spike, not a final dependency commitment. **wgpu** is the first renderer candidate; fallback and device compatibility must be measured on supported Windows hardware.

No Tauri, Electron, embedded browser or WebView is proposed.

### D2 — Presentation / Application Boundary

The GUI is a presentation client. It communicates with existing Application Services through typed commands, queries, events and read-only snapshots.

The GUI MUST NOT:
- depend directly on internal Runtime implementation details;
- mutate Canonical IR or persisted artifacts through view state;
- implement validation, compilation, assurance, trust or conformance rules;
- bypass Capability Security or Application authorization;
- treat a rendered graph, screenshot, layout or UI state as authoritative evidence.

Long-running work must execute outside the UI event loop. UI disconnection or window closure must not implicitly cancel or corrupt a durable execution.

### D3 — Proposed Logical Architecture

~~~text
abe-desktop (binary / composition root)
        |
        v
abe-gui (egui/eframe presentation)
  |-- workspace shell / navigation
  |-- inspectors / diagnostics / trace views
  |-- visualization viewport adapters
        |
        v
ABE Application Services (existing interfaces; adapter if required)
  |-- commands / queries / subscriptions
  |-- DTOs and immutable snapshots
        |
        v
Domain / Canonical IR / Model / Compiler / Runtime / Evidence
~~~

The dependency direction is inward only: GUI -> Application interfaces -> domain services. Core crates MUST NOT depend on egui, eframe, wgpu or GUI-specific types.

### D4 — Threading and State

- The UI thread owns only presentation state and short synchronous rendering work.
- Blocking I/O, project loading, validation, compilation and execution commands run on worker tasks.
- Events are bounded; high-frequency telemetry may be coalesced for display, but durable/audit events must remain in the authoritative storage path.
- Snapshots carry source identity, version/digest and freshness metadata where applicable.
- UI state is disposable and reconstructible; it is not Runtime state.
- Command outcomes must be explicit (accepted, rejected, pending, completed, failed); UI optimism must not imply execution success.

### D5 — Initial Product Scope

The first desktop spike is read-only and limited to:
1. Project and artifact navigation.
2. Canonical IR tree and detail inspector.
3. Existing static diagram artifact preview.
4. Execution/trace list and timeline prototype using fixture data.
5. Diagnostics and validation-result display.

Interactive model editing, workflow authoring, runtime control, credential management and evidence authoring are excluded from the spike. Runtime control may be considered only after command authorization, lifecycle and durable-execution semantics are reviewed.

### D6 — Crate and Dependency Policy

No new production Workspace crate is authorized by this proposal. The spike should first use an isolated example or experimental binary outside the frozen production crate set. If later accepted, crate placement and dependency changes require a separate implementation plan and architecture checks.

Candidate dependencies:
- egui / eframe: desktop UI and widget system;
- wgpu: renderer, subject to compatibility tests;
- existing ABE Application / API interfaces: application boundary;
- existing serde and tracing facilities: DTO and diagnostics integration.

egui_graphs, petgraph, egui_plot and external layout engines are optional spike candidates, not mandatory production dependencies.

## 4. Alternatives Considered

| Alternative | Decision | Rationale |
|---|---|---|
| Continue TUI-only (ADR-014) | Existing baseline remains in force until acceptance | Lowest scope and maintenance cost |
| egui + eframe | Spike candidate | Rust-native, custom drawing and runtime monitoring fit |
| Iced | Alternative candidate | Strong message/update model; evaluate API maturity and graph rendering |
| Slint | Alternative candidate | Declarative UI and product polish; introduces DSL and licensing/deployment evaluation |
| Tauri / Electron | Rejected for this proposal | Conflicts with native-Rust UI requirement and prior explicit exclusion |
| Web UI + React Flow | Not selected | Existing frontend is historical/experimental under ADR-014 |
| Custom Win32 UI | Rejected | Excessive platform-specific implementation and maintenance |

## 5. Security and Trust

- Treat project files, model artifacts, trace payloads and labels as untrusted input.
- Do not execute embedded scripts, macros, links or commands from model artifacts.
- Apply existing project isolation and capability policies to every operation.
- Do not expose secrets in inspectors, logs, screenshots or crash reports.
- UI rendering and layout must not affect assurance verdicts or evidence digests.
- Accessibility and keyboard navigation must be included in product readiness assessment.

## 6. Consequences

Positive:
- A professional Windows engineering workbench becomes possible without making the domain model UI-dependent.
- Existing CLI and TUI can remain separate clients.
- Visualization engine can be independently tested and potentially reused by multiple presentation surfaces.

Costs and risks:
- A second interactive frontend increases maintenance and test burden.
- Native graph rendering, text shaping, accessibility, DPI scaling and Windows packaging require dedicated engineering.
- A desktop client may distract from assurance and integration milestones.
- egui's immediate-mode model requires explicit separation of persistent application state and transient widget state.

## 7. Acceptance Gates

This proposal may be accepted only after:
1. The independent spike report demonstrates measurable value over the existing CLI/TUI direction.
2. GUI-to-Application dependency boundaries are demonstrated by compile-time and architecture tests.
3. No core crate acquires a GUI dependency.
4. Windows 11 DPI, resize, keyboard, accessibility, GPU fallback and packaging behavior are tested.
5. A documented performance baseline is produced for representative IR and trace fixtures.
6. Security review confirms that rendering cannot execute untrusted artifact content or bypass capabilities.
7. Scope, maintenance ownership and roadmap impact are explicitly approved.

## 8. Relationship to Existing Decisions

- ABE-ADR-014 remains authoritative while this ADR is Proposed. If this ADR is Accepted, it must explicitly amend only the Desktop GUI exclusion; the TUI-only current delivery milestone and CLI/static-export guarantees remain unless separately changed.
- ABE-ADR-011 remains unchanged: native model formats are authoritative artifacts; visualizations are derived.
- ABE-ADR-015 remains the governing proposal for safe read-only native artifact preview, subject to its own status.
- ABE-ADR-016 remains the development/deployment baseline. Windows-native packaging is an additional target and does not change the primary WSL2 development environment without a separate decision.
- This ADR does not authorize changes to main, automatic PR creation, merge, release or production Workspace membership.

## 9. Status Record

| Item | Status |
|---|---|
| Architecture proposal | Proposed |
| Framework selection | egui/eframe spike candidate only |
| Production implementation | Not authorized |
| ADR-014 amendment | Not effective |
| Independent spike | Planned; evidence pending |
| Main branch | Unchanged by this proposal |
