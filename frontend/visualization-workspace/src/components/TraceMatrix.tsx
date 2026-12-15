import { useMemo } from 'react';

import type { WorkspaceModel } from '../types';

/**
 * Cross-view traceability matrix: one row per IR element referenced by any view,
 * one column per derived view. Cells come only from each view's explicit
 * `trace_index.element_to_nodes`; an absent cell is rendered as "not linked"
 * and is never inferred from labels, ordering, or temporal proximity.
 */
export function TraceMatrix({
  model,
  onSelectElement,
}: {
  model: WorkspaceModel;
  onSelectElement?: (elementRef: string) => void;
}) {
  const { columns, rows, unreferenced } = useMemo(() => {
    const columns = model.views.map((view) => view.view);
    const byElement = new Map<string, Map<string, string[]>>();
    for (const view of model.views) {
      for (const [elementRef, nodes] of Object.entries(view.trace_index.element_to_nodes)) {
        let perView = byElement.get(elementRef);
        if (!perView) {
          perView = new Map();
          byElement.set(elementRef, perView);
        }
        perView.set(view.view, nodes);
      }
    }
    const rows = [...byElement.entries()].sort(([left], [right]) =>
      left.localeCompare(right),
    );
    const censusTotal = model.ir_element_census.total;
    const unreferenced = censusTotal > byElement.size ? censusTotal - byElement.size : 0;
    return { columns, rows, unreferenced };
  }, [model]);

  return (
    <section className="trace-matrix" aria-label="Traceability matrix">
      <header className="trace-matrix__head">
        <div>
          <h2>Traceability matrix (IR element × view)</h2>
          <p className="muted">
            {rows.length} elements referenced by views / {model.ir_element_census.total} in the
            census (the denominator is IR model elements, not graph nodes)
            {unreferenced > 0
              ? ` · ${unreferenced} census elements not referenced by any view (shown as a gap, not inferred)`
              : ''}
          </p>
        </div>
      </header>

      <div className="table-wrap">
        <table className="table trace-matrix__table">
          <thead>
            <tr>
              <th>IR element</th>
              {columns.map((column) => (
                <th key={column}>{column}</th>
              ))}
            </tr>
          </thead>
          <tbody>
            {rows.map(([elementRef, perView]) => (
              <tr key={elementRef}>
                <td>
                  <code>{elementRef}</code>{' '}
                  <button
                    type="button"
                    className="link"
                    onClick={() => onSelectElement?.(elementRef)}
                  >
                    Select
                  </button>
                </td>
                {columns.map((column) => {
                  const nodes = perView.get(column);
                  return (
                    <td key={column}>
                      {nodes && nodes.length > 0 ? (
                        <span className="pill">{nodes.length} node(s)</span>
                      ) : (
                        <span className="muted">— (not linked)</span>
                      )}
                    </td>
                  );
                })}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </section>
  );
}