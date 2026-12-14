import { describe, expect, it } from 'vitest';
import { renderToStaticMarkup } from 'react-dom/server';

import { GraphView } from './GraphView';
import type { ViewKind, WorkspaceView } from '../types';

/** Build a view with the given losses and projection coverage numbers. */
function makeView(
  overrides: {
    losses?: string[];
    covered?: number;
    total?: number;
    isNativeArtifact?: boolean;
    view?: ViewKind;
  } = {},
): WorkspaceView {
  const view = overrides.view ?? 'state';
  return {
    view,
    artifact: {
      diagram_id: `diagram:${view}`,
      view,
      backend_id: 'mermaid',
      backend_version: '0.1.0',
      nodes: [{ node_id: 'n1', node_type: 'state', label: 'Start' }],
      edges: [],
      content: 'stateDiagram-v2',
      content_digest: '0'.repeat(64),
      source_ir_digest: 'c'.repeat(64),
      is_derived_view: true,
      is_native_artifact: overrides.isNativeArtifact ?? false,
      schema_version: '1.0.0',
      format: 'mermaid',
      read_only: true,
      known_semantic_losses: overrides.losses ?? [],
    },
    trace_index: { node_to_element: {}, element_to_nodes: {} },
    projection_coverage: {
      covered_ir_elements: overrides.covered ?? 1,
      model_element_total: overrides.total ?? 1,
      percent_basis_points: null,
      denominator_basis: 'ir_elements',
      counting_scope: 'all_states',
    },
  };
}

function render(views: WorkspaceView[], selectedView = 'state'): string {
  return renderToStaticMarkup(
    <GraphView
      views={views}
      selectedView={selectedView}
      onSelectView={() => {}}
      onSelectNode={() => {}}
    />,
  );
}

describe('GraphView view switcher (VIS-R11-001 / Issue #60)', () => {
  it('renders the user-facing label of every view, not the machine name', () => {
    const html = render([
      makeView({ view: 'state' }),
      makeView({ view: 'flowchart' }),
    ]);
    expect(html).toContain('State Machine');
    expect(html).toContain('Flowchart');
  });

  it('labels a derived view as an Interactive Graph Projection', () => {
    const html = render([makeView({ view: 'state' })]);
    expect(html).toContain('Interactive Graph Projection');
    expect(html).not.toContain('Native model artifact');
  });

  it('labels a native artifact view as a Native model artifact', () => {
    const html = render([makeView({ view: 'state', isNativeArtifact: true })]);
    expect(html).toContain('Native model artifact');
  });

  it('offers no edit or write-back affordance for any view (Issue #60)', () => {
    const html = render([makeView({ view: 'state' })]);
    expect(html).not.toMatch(/contenteditable/i);
    expect(html).not.toMatch(/\bedit\b/i);
  });
});

describe('GraphView semantic losses (VIS-R11-002 / Issue #61)', () => {
  it('states explicitly that no losses are declared (no fabricated empty list)', () => {
    const html = render([makeView({ view: 'state', losses: [] })]);
    expect(html).toContain('No semantic losses declared for this view.');
  });

  it('renders every declared loss verbatim', () => {
    const losses = ['Guard condition dropped.', 'Action output type not preserved.'];
    const html = render([makeView({ view: 'state', losses })]);
    for (const loss of losses) {
      expect(html).toContain(loss);
    }
  });

  it('does not invent a mapping kind for a loss (Issue #61)', () => {
    // The loss text is the authoritative upstream string; the workbench must not
    // fabricate a mapping rule or reference that the data does not carry.
    const html = render([makeView({ view: 'state', losses: ['Guard condition dropped.'] })]);
    expect(html).not.toContain('IR element mapping');
  });

  it('offers an expand control for a long loss and keeps the full text in the DOM', () => {
    const long = 'x'.repeat(200);
    const html = render([makeView({ view: 'state', losses: [long] })]);
    expect(html).toContain('Show more');
    expect(html).toContain('loss__text');
    expect(html).toContain(long);
  });
});

describe('GraphView projection coverage (VIS-R11-003 / Issue #62)', () => {
  it('shows an explicit N/A marker for a zero denominator (no fabricated 0%)', () => {
    const html = render([makeView({ view: 'state', covered: 0, total: 0 })]);
    expect(html).toContain('N/A (denominator is 0, coverage not computable)');
    // The percentage is rendered as ` · <p>%`; a zero denominator must not produce one.
    expect(html).not.toContain('· 0%');
  });

  it('shows numerator and denominator for a computable coverage', () => {
    const html = render([makeView({ view: 'state', covered: 1, total: 2 })]);
    expect(html).toContain('Projection coverage 1/2 IR elements');
    expect(html).toContain('50%');
  });

  it('keeps the coverage label as Projection coverage, not Test or Runtime coverage', () => {
    const html = render([makeView({ view: 'state', covered: 1, total: 2 })]);
    expect(html).toContain('Projection coverage');
    expect(html).not.toContain('Test coverage');
    expect(html).not.toContain('Runtime coverage');
  });
});
