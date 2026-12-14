import { describe, expect, it } from 'vitest';
import { renderToStaticMarkup } from 'react-dom/server';
import { TracePanel } from './TracePanel';
import type { WorkspaceView } from '../types';

/** Build a minimal view with a given TraceIndex. */
function makeView(
  nodeToElement: Record<string, string>,
  elementToNodes: Record<string, string[]>,
  nodes: { node_id: string; node_type: string; label: string; ir_element_ref?: string | null }[] = [],
): WorkspaceView {
  return {
    view: 'state',
    artifact: {
      diagram_id: 'diagram:test',
      view: 'state',
      backend_id: 'mermaid',
      backend_version: '0.1.0',
      nodes: nodes.length
        ? nodes
        : Object.keys(nodeToElement).map((nid) => ({ node_id: nid, node_type: 'state', label: nid })),
      edges: [],
      content: 'stateDiagram-v2\n  [*] --> n1',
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

describe('TracePanel cross-view navigation (VIS-R11-005 / Issue #64)', () => {
  it('renders forward mapping node -> IR element when a node is selected', () => {
    const view = makeView(
      { n1: 'ir:state:S1', n2: 'ir:state:S2' },
      { 'ir:state:S1': ['n1'], 'ir:state:S2': ['n2'] },
      [
        { node_id: 'n1', node_type: 'state', label: 'Start', ir_element_ref: 'ir:state:S1' },
        { node_id: 'n2', node_type: 'state', label: 'End', ir_element_ref: 'ir:state:S2' },
      ],
    );
    const html = renderToStaticMarkup(
      <TracePanel view={view} selectedNodeId="n1" onClear={() => {}} />,
    );
    expect(html).toContain('ir:state:S1');
    expect(html).toContain('Start');
  });

  it('renders reverse mapping IR element -> other nodes sharing it', () => {
    const view = makeView(
      { n1: 'ir:state:S1', n2: 'ir:state:S1', n3: 'ir:state:S2' },
      { 'ir:state:S1': ['n1', 'n2'], 'ir:state:S2': ['n3'] },
      [
        { node_id: 'n1', node_type: 'state', label: 'A', ir_element_ref: 'ir:state:S1' },
        { node_id: 'n2', node_type: 'state', label: 'B', ir_element_ref: 'ir:state:S1' },
        { node_id: 'n3', node_type: 'state', label: 'C', ir_element_ref: 'ir:state:S2' },
      ],
    );
    const html = renderToStaticMarkup(
      <TracePanel view={view} selectedNodeId="n1" onClear={() => {}} />,
    );
    expect(html).toContain('n2');
    expect(html).not.toContain('n3');
  });

  it('shows "only this node" when no other node shares the IR element', () => {
    const view = makeView(
      { n1: 'ir:state:S1' },
      { 'ir:state:S1': ['n1'] },
      [{ node_id: 'n1', node_type: 'state', label: 'Solo', ir_element_ref: 'ir:state:S1' }],
    );
    const html = renderToStaticMarkup(
      <TracePanel view={view} selectedNodeId="n1" onClear={() => {}} />,
    );
    expect(html).toContain('referenced only by the current node');
  });

  it('does not infer a target node when there is no target view or ir_element_ref', () => {
    const view = makeView(
      {},
      {},
      [{ node_id: 'n1', node_type: 'crate', label: 'Crate A', ir_element_ref: null }],
    );
    const html = renderToStaticMarkup(
      <TracePanel view={view} selectedNodeId="n1" onClear={() => {}} />,
    );
    expect(html).toContain('— (non-IR source)');
    expect(html).not.toContain('ir:');
  });

  it('does not fabricate a mapping when selected node is absent from trace_index', () => {
    const view = makeView(
      { n2: 'ir:state:S2' },
      { 'ir:state:S2': ['n2'] },
      [{ node_id: 'n1', node_type: 'state', label: 'Ghost', ir_element_ref: 'ir:state:S99' }],
    );
    const html = renderToStaticMarkup(
      <TracePanel view={view} selectedNodeId="n1" onClear={() => {}} />,
    );
    expect(html).toContain('Ghost');
    // Node's own ir_element_ref is real data (from the artifact), shown as-is.
    expect(html).toContain('ir:state:S99');
    // But no reverse mapping is fabricated: no other node sharing S99, no S2.
    expect(html).not.toContain('ir:state:S2');
    expect(html).not.toContain('n2');
  });

  it('same label but different IR identity does not create a cross-link', () => {
    const view = makeView(
      { n1: 'ir:state:S1', n2: 'ir:state:S2' },
      { 'ir:state:S1': ['n1'], 'ir:state:S2': ['n2'] },
      [
        { node_id: 'n1', node_type: 'state', label: 'Duplicate Label', ir_element_ref: 'ir:state:S1' },
        { node_id: 'n2', node_type: 'state', label: 'Duplicate Label', ir_element_ref: 'ir:state:S2' },
      ],
    );
    const html = renderToStaticMarkup(
      <TracePanel view={view} selectedNodeId="n1" onClear={() => {}} />,
    );
    expect(html).toContain('ir:state:S1');
    expect(html).not.toContain('ir:state:S2');
    expect(html).not.toContain('n2');
  });

  it('ambiguous / duplicate mappings are listed explicitly, not silently picked', () => {
    const view = makeView(
      { n1: 'ir:state:S1', n2: 'ir:state:S1', n3: 'ir:state:S1' },
      { 'ir:state:S1': ['n1', 'n2', 'n3'] },
      [
        { node_id: 'n1', node_type: 'state', label: 'First', ir_element_ref: 'ir:state:S1' },
        { node_id: 'n2', node_type: 'state', label: 'Second', ir_element_ref: 'ir:state:S1' },
        { node_id: 'n3', node_type: 'state', label: 'Third', ir_element_ref: 'ir:state:S1' },
      ],
    );
    const html = renderToStaticMarkup(
      <TracePanel view={view} selectedNodeId="n1" onClear={() => {}} />,
    );
    expect(html).toContain('n2');
    expect(html).toContain('n3');
  });

  it('shows empty state when no node is selected', () => {
    const view = makeView({ n1: 'ir:state:S1' }, { 'ir:state:S1': ['n1'] });
    const html = renderToStaticMarkup(
      <TracePanel view={view} selectedNodeId={null} onClear={() => {}} />,
    );
    expect(html).toContain('Click a node on the graph');
  });
});
