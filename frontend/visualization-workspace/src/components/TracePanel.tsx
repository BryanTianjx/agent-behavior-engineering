import type { WorkspaceView } from '../types';

interface TracePanelProps {
  view: WorkspaceView | undefined;
  selectedNodeId: string | null;
  onClear: () => void;
}

/**
 * 追溯关系展示（单节点视角）。
 *
 * 正向：节点 → IR 元素（`node_to_element`）；
 * 反向：IR 元素 → 同视图内其它节点（`element_to_nodes`）。
 * 两个方向都直接读 bundle 里的 `DiagramTraceIndex`，前端不自行推导。
 */
export function TracePanel({ view, selectedNodeId, onClear }: TracePanelProps) {
  if (!view) {
    return <p className="empty">该模型没有派生视图，无追溯索引。</p>;
  }

  const node = view.artifact.nodes.find((candidate) => candidate.node_id === selectedNodeId);
  const elementRef = selectedNodeId ? view.trace_index.node_to_element[selectedNodeId] : undefined;
  const sharing = elementRef ? view.trace_index.element_to_nodes[elementRef] ?? [] : [];

  return (
    <section className="trace-panel" aria-label="追溯关系">
      <header className="trace-panel__head">
        <h3>追溯</h3>
        {selectedNodeId ? (
          <button type="button" className="link" onClick={onClear}>
            清除选择
          </button>
        ) : null}
      </header>

      {!node ? (
        <p className="muted">在图上点选节点以查看 `node_id` ⇄ `ir_element_ref` 的双向定位。</p>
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
              <code>{node.ir_element_ref ?? '—（非 IR 来源）'}</code>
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

          <h4>同一 IR 元素的其它节点</h4>
          {sharing.length <= 1 ? (
            <p className="muted">该元素在本视图中只被当前节点引用。</p>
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
