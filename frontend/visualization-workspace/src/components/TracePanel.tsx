import type { WorkspaceView } from '../types';

interface TracePanelProps {
  view: WorkspaceView | undefined;
  selectedNodeId: string | null;
  onClear: () => void;
}

/**
 * Traceability relation display (single-node view).
 *
 * Forward: node → IR element (`node_to_element`);
 * Reverse: IR element → other nodes in the same view (`element_to_nodes`).
 * Both directions read the bundle's `DiagramTraceIndex` directly; the frontend does not infer anything.
 */
export function TracePanel({ view, selectedNodeId, onClear }: TracePanelProps) {
  if (!view) {
    return <p className="empty">This model has no derived views, so there is no traceability index.</p>;
  }

  const node = view.artifact.nodes.find((candidate) => candidate.node_id === selectedNodeId);
  const elementRef = selectedNodeId ? view.trace_index.node_to_element[selectedNodeId] : undefined;
  const sharing = elementRef ? view.trace_index.element_to_nodes[elementRef] ?? [] : [];

  return (
    <section className="trace-panel" aria-label="Traceability relations">
      <header className="trace-panel__head">
        <h3>Traceability</h3>
        {selectedNodeId ? (
          <button type="button" className="link" onClick={onClear}>
            Clear selection
          </button>
        ) : null}
      </header>

      {!node ? (
        <p className="muted">Click a node on the graph to see the bidirectional mapping between `node_id` ⇄ `ir_element_ref`.</p>
      ) : (
        <div className="trace-panel__body">
          <dl className="kv">
            <dt>node_id</dt>
            <dd>
              <code>{node.node_id}</code>
            </dd>
            <dt>node_type</dt>
            <dd>{node.node_type}</dd>
            <dt>label</dt>
            <dd>{node.label}</dd>
            <dt>ir_element_ref</dt>
            <dd>
              <code>{node.ir_element_ref ?? '— (non-IR source)'}</code>
            </dd>
          </dl>

          {node.attributes && Object.keys(node.attributes).length > 0 ? (
            <>
              <h4>attributes</h4>
              <dl className="kv">
                {Object.entries(node.attributes).map(([key, value]) => (
                  <div key={key} className="kv__row">
                    <dt>{key}</dt>
                    <dd>{value}</dd>
                  </div>
                ))}
              </dl>
            </>
          ) : null}

          <h4>Other nodes for the same IR element</h4>
          {sharing.length <= 1 ? (
            <p className="muted">This element is referenced only by the current node in this view.</p>
          ) : (
            <ul className="plain-list">
              {sharing
                .filter((id) => id !== node.node_id)
                .map((id) => (
                  <li key={id}>
                    <code>{id}</code>
                  </li>
                ))}
            </ul>
          )}
        </div>
      )}
    </section>
  );
}
