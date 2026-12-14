import { describe, expect, it } from 'vitest';
import { renderToStaticMarkup } from 'react-dom/server';

import { TraceExplorer } from './TraceExplorer';
import type { ViewKind, WorkspaceModel, WorkspaceView } from '../types';

/** Build a view whose TraceIndex maps IR elements to the nodes that reference them. */
function makeView(
  view: ViewKind,
  elementToNodes: Record<string, string[]>,
  nodeToElement: Record<string, string>,
): WorkspaceView {
  return {
    view,
    artifact: {
      diagram_id: `diagram:${view}`,
      view,
      backend_id: 'mermaid',
      backend_version: '0.1.0',
      nodes: Object.keys(nodeToElement).map((nid) => ({
        node_id: nid,
        node_type: 'state',
        label: nid,
        ir_element_ref: nodeToElement[nid],
      })),
      edges: [],
      content: 'stateDiagram-v2',
      content_digest: '0'.repeat(64),
      source_ir_digest: 'c'.repeat(64),
      is_derived_view: true,
      is_native_artifact: false,
      schema_version: '1.0.0',
      format: 'mermaid',
      read_only: true,
      known_semantic_losses: [],
    },
    trace_index: { node_to_element: nodeToElement, element_to_nodes: elementToNodes },
    projection_coverage: {
      covered_ir_elements: 1,
      model_element_total: 1,
      percent_basis_points: 10000,
      denominator_basis: 'ir_elements',
      counting_scope: 'all_states',
    },
  };
}

/** Build a model carrying the given views. */
function makeModel(views: WorkspaceView[]): WorkspaceModel {
  return {
    model_id: 'pkg:test',
    label: 'test',
    source_path: 'packages/test',
    ir_schema_version: 'abe-ir/v0.1',
    behavior_version: '0.1.0',
    source_ir_digest: 'a'.repeat(64),
    ir_element_census: {
      requirements: 0,
      actors: 0,
      goals: 0,
      tasks: 0,
      actions: 0,
      states: 2,
      transitions: 1,
      interactions: 0,
      workflows: 0,
      constraints: 0,
      evidence_requirements: 0,
      resources: 0,
      messages: 0,
      trace_links: 0,
      total: 3,
      basis: 'ir_elements',
    },
    views,
    validation: {
      status: 'valid',
      blocking_count: 0,
      warning_count: 0,
      schema_validation: 'passed',
      diagnostics: [],
    },
  };
}

describe('TraceExplorer cross-view traceability (VIS-R11-005 / Issue #64)', () => {
  it('lists one IR element referenced by nodes in more than one view', () => {
    // The same IR element is referenced by a node in the state view and by a node
    // in the sequence view: the cross-view relation must be visible, not inferred.
    const model = makeModel([
      makeView(
        'state',
        { 'ir:state:S1': ['state:S1'] },
        { 'state:S1': 'ir:state:S1' },
      ),
      makeView(
        'sequence',
        { 'ir:state:S1': ['seq:step1'] },
        { 'seq:step1': 'ir:state:S1' },
      ),
    ]);
    const html = renderToStaticMarkup(<TraceExplorer model={model} />);
    expect(html).toContain('ir:state:S1');
    expect(html).toContain('state:S1');
    expect(html).toContain('seq:step1');
    expect(html).toContain('2 &quot;element \u00d7 view&quot; records');
  });

  it('states the IR-element coverage denominator explicitly (Issue #64)', () => {
    const model = makeModel([
      makeView('state', { 'ir:state:S1': ['state:S1'] }, { 'state:S1': 'ir:state:S1' }),
    ]);
    const html = renderToStaticMarkup(<TraceExplorer model={model} />);
    expect(html).toContain('1 IR elements covered by views');
    expect(html).toContain('3 in the model');
    expect(html).toContain('the coverage denominator is IR model elements, not graph nodes');
  });

  it('shows an explicit empty state instead of fabricating relations', () => {
    const model = makeModel([
      makeView('state', {}, {}),
    ]);
    const html = renderToStaticMarkup(<TraceExplorer model={model} />);
    expect(html).toContain('No matching traceability records.');
    expect(html).not.toContain('<code>ir:');
  });
});
