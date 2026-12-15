import { describe, expect, it } from 'vitest';
import { renderToStaticMarkup } from 'react-dom/server';

import { TraceMatrix } from './TraceMatrix';
import type { WorkspaceModel } from '../types';

function modelWith(views: Array<{ view: string; element_to_nodes: Record<string, string[]> }>, total = 5): WorkspaceModel {
  return {
    views: views.map((view) => ({
      view: view.view,
      trace_index: {
        node_to_element: {},
        element_to_nodes: view.element_to_nodes,
      },
    })),
    ir_element_census: { total },
  } as unknown as WorkspaceModel;
}

describe('TraceMatrix (Issue #71)', () => {
  it('renders explicit element × view cells and marks unlinked cells, without inference', () => {
    const model = modelWith([
      { view: 'sequence', element_to_nodes: { 'state:S1': ['n1'], 'state:S2': ['n2'] } },
      { view: 'state', element_to_nodes: { 'state:S2': ['m1'] } },
    ]);

    const html = renderToStaticMarkup(<TraceMatrix model={model} />);

    expect(html).toContain('Traceability matrix');
    expect(html).toContain('state:S1');
    expect(html).toContain('state:S2');
    // S1 is linked in sequence but not in state -> explicit not-linked cell.
    expect(html).toContain('— (not linked)');
    // Counts come from the explicit index, not from guessed relations.
    expect(html).toContain('2 elements referenced by views / 5 in the census');
    expect(html).toContain('3 census elements not referenced by any view');
  });

  it('does not invent links for elements absent from a view', () => {
    const model = modelWith([{ view: 'sequence', element_to_nodes: { 'state:S1': ['n1'] } }]);

    const html = renderToStaticMarkup(<TraceMatrix model={model} />);

    expect(html).toContain('state:S1');
    expect(html).toContain('1 elements referenced by views / 5 in the census');
    expect(html).toContain('4 census elements not referenced by any view');
  });
});