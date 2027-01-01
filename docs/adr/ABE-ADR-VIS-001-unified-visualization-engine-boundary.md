# ABE-ADR-VIS-001 — Unified Visualization Engine Boundary Proposal

- Status: **Proposed** (design boundary proposal; implementation pending spike)
- Date: 2027-01-01
- Scope: Renderer-neutral visualization model and domain-specific rendering boundary
- Related: ABE-ADR-001, ABE-ADR-011, ABE-ADR-014, ABE-VIS-001, ABE-VIS-002, ABE-VIS-003, ABE-VIS-004

## 1. Context

ABE already has a visualization contract in abe_model::VisualizationBackend, a DiagramArtifact model, stable node identifiers, IR references, source digests and declared semantic losses. The current implemented backend is Mermaid and the CLI provides static exports. ABE-ADR-014 currently limits interactive visualization delivery to TUI and excludes Desktop GUI.

This proposal separates the **visualization engine** (semantic projection, view model, layout and renderer contracts) from any **GUI frontend**. It does not replace the existing VisualizationBackend contract without compatibility analysis, and it does not make the GUI framework the owner of model semantics.

## 2. Proposed Decision

### D1 — Canonical IR and Native Artifacts Remain Authoritative

Canonical Behavior IR remains the authoritative behavior semantics source. Native MSC, SDL and BPMN artifacts retain their authority as specified by ABE-ADR-011 and the relevant model-backend contracts. A visualization is always a derived presentation.

Every IR-derived visualization must preserve:
- stable source element identity;
- source IR digest and applicable model/artifact version;
- explicit is_derived_view = true;
- non-empty known_semantic_losses;
- provenance sufficient to navigate from a displayed element to its source.

No visualization output may enter Runtime Contract, Evidence, Provenance or Conformance as authoritative evidence.

### D2 — Four Distinct Layers

~~~text
Canonical IR / Native Model Artifact / Runtime Trace DTO
                    |
                    v
          Projection / Adapter Layer
                    |
                    v
         Visualization View Model
       (renderer-neutral, immutable)
                    |
          +---------+---------+
          |         |         |
          v         v         v
       Layout    Domain     Export
       Provider  Renderer   Provider
          |         |
          +----+----+
               |
               v
       Frontend Viewport Adapter
       (TUI / optional Native GUI)
~~~

Responsibilities:

1. **Projection / Adapter**: converts existing authoritative data into renderer-neutral view models; it does not invent domain semantics.
2. **Visualization View Model**: stable IDs, typed nodes/edges, labels, source references, grouping, constraints, diagnostics and semantic-loss metadata.
3. **Layout / Domain Renderer / Export**: computes geometry and draws or serializes the view. Domain renderers understand MSC, SDL, BPMN and generic IR graph semantics.
4. **Frontend Viewport Adapter**: handles viewport, zoom, pan, selection, focus, keyboard and presentation-specific interaction. It cannot mutate source semantics.

### D3 — Domain-Specific Renderers, Shared Infrastructure

Do not force every diagram into a generic node-edge graph. Use specialized renderers:
- MSC: participants, lifelines, ordered messages, combined fragments and time-oriented constraints.
- SDL: process/state structure, signals, transitions, procedures and hierarchy.
- BPMN: events, tasks, gateways, sequence flows, message flows, pools and lanes.
- IR graph: typed nodes, relations, containment and dependency navigation.
- Execution trace: event timeline, spans, causal links and source-to-runtime references.

Share only genuinely common infrastructure: stable identity, viewport transforms, selection/focus model, hit-testing primitives, theme tokens, text measurement, export metadata and layout contracts.

### D4 — Layout Provider Boundary

Define a layout-provider abstraction only after the spike proves it is useful. Candidate algorithms/providers include:
- deterministic hierarchical layout for state and workflow structures;
- sequence-specific layout for MSC;
- force-directed layout for exploratory relationship graphs;
- Graphviz as an optional offline provider for static graph layouts;
- existing ELK.js only as a historical comparison/reference, not a runtime dependency of the proposed Rust-native engine.

Layout output is geometry, not semantics. Layout providers must be deterministic for identical input and options where practical, report unsupported constraints, and never silently drop nodes or edges.

### D5 — Existing Implementation Compatibility

- Keep abe_model::VisualizationBackend, DiagramArtifact, DiagramNode and DiagramEdge as the compatibility baseline during the spike.
- Mermaid remains supported for CLI/static text and export until a replacement demonstrates feature parity and migration safety.
- Do not delete or rewrite Mermaid, React Flow or ELK assets as part of the spike.
- Existing React Flow/ELK frontend assets remain historical/experimental under ABE-ADR-014.
- New renderer contracts must not change stable IDs, digest semantics or semantic-loss declarations.
- No new production crate is authorized until the spike and architecture review pass.

### D6 — Rust-Native Rendering Candidate

For the optional native desktop spike:
- egui Painter/custom widgets are the baseline rendering surface;
- egui_graphs may be tested for generic IR relationship graphs only;
- petgraph may be used as an internal algorithm/data structure, not as the canonical model;
- egui_plot may be evaluated for execution timeline prototypes;
- domain-specific MSC/SDL/BPMN rendering remains custom and must be validated against fixtures.

The visualization engine must not depend on eframe or egui. The GUI adapter may depend on the engine. This allows CLI export, TUI and any future frontend to consume the same view model.

## 3. Explicit Non-Goals

- No interactive model editing or write-back to Canonical IR.
- No claim that a diagram is a formal verification result.
- No replacement of model backends or native model formats.
- No automatic conversion of arbitrary SDL/BPMN/MSC semantics into a generic graph without declared loss.
- No dependency on browser, WebView, React Flow or JavaScript runtime in the proposed Rust-native engine.
- No Runtime control or mutation through renderer callbacks.
- No Workspace-wide crate reorganization during the spike.

## 4. Candidate Interfaces (Illustrative Only)

The following sketches are not approved API contracts:

~~~rust
pub trait LayoutProvider {
    fn layout(
        &self,
        model: &VisualizationModel,
        options: &LayoutOptions,
    ) -> Result<LayoutResult, LayoutError>;
}

pub trait DomainRenderer {
    fn render(
        &self,
        model: &VisualizationModel,
        geometry: &LayoutResult,
        context: &mut dyn RenderContext,
    ) -> Result<(), RenderError>;
}
~~~

The final design must avoid leaking egui types into the renderer-neutral model and avoid treating coordinates as stable identity.

## 5. Quality and Correctness Requirements

1. Every displayed node/edge has stable identity and source provenance where applicable.
2. Renderer output is deterministic for fixed model, renderer version, layout version and options, or declares sources of nondeterminism.
3. Unsupported semantic constructs produce explicit diagnostics or fail-closed output; they are never silently omitted.
4. Layout must preserve all source elements unless an explicit filter is active and visible.
5. Selection and navigation resolve back to source objects, not generated coordinates or labels.
6. Renderer errors cannot be represented as successful validation or conformance.
7. Export metadata carries source digest, renderer/layout versions and semantic-loss information.
8. Large models support filtering, grouping, incremental work or virtualization where required by measured performance.

## 6. Consequences

Positive:
- Domain semantics, geometry and frontend interaction become independently testable.
- MSC/SDL/BPMN can receive domain-appropriate layouts rather than being flattened into a generic graph.
- Future TUI and optional native GUI can share projections and traceability.

Costs:
- A renderer-neutral model and domain-specific rendering layer add abstractions.
- Text layout, hit testing, accessibility, export and deterministic layout require engineering effort.
- Replacing Mermaid/ELK/React Flow without parity tests would risk regressions; migration must be gradual.

## 7. Acceptance Gates

The proposal can move to Accepted only when:
- existing VIS-001/VIS-002 contracts are mapped to the proposed model without loss of stable identity or provenance;
- fixture tests cover MSC, SDL, BPMN, IR graph and execution trace;
- all unsupported constructs are detected and reported;
- layout determinism and no-node-loss tests pass;
- the same renderer-neutral fixtures can be consumed without a GUI dependency;
- performance is measured on 100 / 1,000 / 10,000 element fixtures;
- export and semantic-loss metadata are preserved;
- no core crate depends on the UI framework.

## 8. Relationship to Existing Decisions

- ABE-ADR-011 remains the semantic authority boundary.
- ABE-ADR-014 remains the current frontend-scope authority while this proposal is Proposed.
- ABE-VIS-001 and ABE-VIS-002 remain the existing implementation contracts; this proposal is an evolution path, not an automatic replacement.
- ABE-VIS-003 and ABE-VIS-004 remain the sources for runtime trace and design/runtime mapping semantics.
- No current main-branch implementation, crate membership or release scope is changed.

## 9. Status Record

| Item | Status |
|---|---|
| Renderer-neutral boundary | Proposed |
| Domain-specific renderer split | Proposed |
| Layout Provider abstraction | Candidate; validate before freezing |
| egui_graphs | Experimental candidate for IR graph only |
| Mermaid compatibility | Retain |
| Production migration | Not authorized |
| Independent spike | Planned; evidence pending |
