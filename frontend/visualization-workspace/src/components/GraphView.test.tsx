import { describe, expect, it } from 'vitest';
import {
  VIEW_KIND_REGISTRY,
  viewKindInfo,
  type ViewKind,
  type WorkspaceView,
} from '../types';

/** Minimal bundle fixture view for a given view kind and native-artifact flag. */
function makeBundleView(
  view: ViewKind,
  isNativeArtifact: boolean,
): WorkspaceView {
  return {
    view,
    artifact: {
      diagram_id: `diagram-${view}`,
      view,
      backend_id: 'mermaid',
      backend_version: '0.1.0',
      nodes: [{ node_id: 'n1', node_type: 'state', label: 'Start' }],
      edges: [],
      content: 'stateDiagram-v2\n  [*] --> Start',
      content_digest: '0123456789abcdef',
      source_ir_digest: 'deadbeef',
      is_derived_view: true,
      is_native_artifact: isNativeArtifact,
      schema_version: '1.0.0',
      format: 'mermaid',
      read_only: true,
      known_semantic_losses: [
        'Action output type not preserved in Mermaid.',
        'Guard condition dropped.',
      ],
    },
    trace_index: { node_to_element: {}, element_to_nodes: {} },
    projection_coverage: {
      covered_ir_elements: 1,
      model_element_total: 1,
      percent_basis_points: 10000,
      denominator_basis: 'ir_elements',
      counting_scope: 'all_states',
    },
  };
}

describe('GraphView view-kind mapping', () => {
  it('maps IR-derived views to user-facing labels', () => {
    expect(viewKindInfo('sequence').label).toBe('Sequence / Interaction');
    expect(viewKindInfo('state').label).toBe('State Machine');
    expect(viewKindInfo('flowchart').label).toBe('Flowchart');
    expect(viewKindInfo('activity').label).toBe('Activity');
    expect(viewKindInfo('workflow').label).toBe('Workflow');
  });

  it('maps engineering-facts views to user-facing labels', () => {
    expect(viewKindInfo('architecture').label).toBe('Architecture');
    expect(viewKindInfo('dependency').label).toBe('Dependency');
  });

  it('classifies IR-derived vs engineering-facts correctly', () => {
    for (const k of ['sequence', 'state', 'flowchart', 'activity', 'workflow']) {
      expect(viewKindInfo(k).category).toBe('ir_derived');
    }
    for (const k of ['architecture', 'dependency']) {
      expect(viewKindInfo(k).category).toBe('engineering_facts');
    }
  });

  it('all views are Interactive Graph Projections, none are native model editors', () => {
    for (const info of Object.values(VIEW_KIND_REGISTRY)) {
      expect(info.is_interactive_graph_projection).toBe(true);
      expect(info.is_native_artifact).toBe(false);
    }
  });

  it('covers every Rust-side ViewKind with a complete mapping row (Issue #60)', () => {
    // The mapping table has four columns: ViewKind, user-facing label, view
    // category, and artifact form (derived graph projection vs native model
    // artifact). Every Rust-side ViewKind must have all four.
    const rustViewKinds = [
      'sequence',
      'state',
      'flowchart',
      'activity',
      'workflow',
      'architecture',
      'dependency',
    ];
    expect(Object.keys(VIEW_KIND_REGISTRY).sort()).toEqual([...rustViewKinds].sort());
    for (const kind of rustViewKinds) {
      const info = VIEW_KIND_REGISTRY[kind as ViewKind];
      expect(info.kind).toBe(kind);
      expect(info.label.length).toBeGreaterThan(0);
      expect(['ir_derived', 'engineering_facts']).toContain(info.category);
      expect(typeof info.is_interactive_graph_projection).toBe('boolean');
      expect(typeof info.is_native_artifact).toBe('boolean');
    }
  });

  it('rejects unknown view kinds fail-closed', () => {
    expect(() => viewKindInfo('msc' as unknown as ViewKind)).toThrow();
    expect(() => viewKindInfo('sdl' as unknown as ViewKind)).toThrow();
    expect(() => viewKindInfo('bpmn' as unknown as ViewKind)).toThrow();
    expect(() => viewKindInfo('' as unknown as ViewKind)).toThrow();
  });
});

describe('makeBundleView fixture', () => {
  it('marks graph projection views as non-native', () => {
    const v = makeBundleView('state', false);
    expect(v.artifact.is_native_artifact).toBe(false);
    expect(v.artifact.is_derived_view).toBe(true);
  });

  it('marks native artifact views as native', () => {
    const v = makeBundleView('flowchart', true);
    expect(v.artifact.is_native_artifact).toBe(true);
  });
});
