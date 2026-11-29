import { useMemo, useState } from 'react';

import type { WorkspaceModel } from '../types';

interface Row {
  elementRef: string;
  view: string;
  nodes: string[];
}

/**
 * Traceability relation browser (cross-view).
 *
 * Arranges each view's `element_to_nodes` into searchable rows: given an IR element,
 * you can see in which derived views it is referenced by which nodes — this is the reverse view of "traceability relation display",
 * coming directly from the bundle with no inference.
 */
export function TraceExplorer({ model }: { model: WorkspaceModel }) {
  const [query, setQuery] = useState('');

  const rows = useMemo<Row[]>(() => {
    const collected: Row[] = [];
    for (const view of model.views) {
      for (const [elementRef, nodes] of Object.entries(view.trace_index.element_to_nodes)) {
        collected.push({ elementRef, view: view.view, nodes });
      }
    }
    return collected.sort(
      (left, right) =>
        left.elementRef.localeCompare(right.elementRef) || left.view.localeCompare(right.view),
    );
  }, [model]);

  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (!needle) return rows;
    return rows.filter(
      (row) =>
        row.elementRef.toLowerCase().includes(needle) ||
        row.view.toLowerCase().includes(needle) ||
        row.nodes.some((node) => node.toLowerCase().includes(needle)),
    );
  }, [rows, query]);

  const elementCount = new Set(rows.map((row) => row.elementRef)).size;

  return (
    <section className="trace-explorer">
      <div className="trace-explorer__head">
        <div>
          <h2>Traceability relations (cross-view)</h2>
          <p className="muted">
            {elementCount} IR elements covered by views / {model.ir_element_census.total} in the model
            (the coverage denominator is IR model elements, not graph nodes) · {rows.length} "element × view" records
          </p>
        </div>
        <input
          className="search"
          type="search"
          placeholder="Search IR element / view / node_id"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          aria-label="Search traceability relations"
        />
      </div>

      {filtered.length === 0 ? (
        <p className="empty">No matching traceability records.</p>
      ) : (
        <table className="table">
          <thead>
            <tr>
              <th>IR element</th>
              <th>View</th>
              <th>node_id referencing the element</th>
            </tr>
          </thead>
          <tbody>
            {filtered.map((row) => (
              <tr key={`${row.view}:${row.elementRef}`}>
                <td>
                  <code>{row.elementRef}</code>
                </td>
                <td>{row.view}</td>
                <td>
                  {row.nodes.map((node) => (
                    <code key={node} className="pill">
                      {node}
                    </code>
                  ))}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </section>
  );
}
