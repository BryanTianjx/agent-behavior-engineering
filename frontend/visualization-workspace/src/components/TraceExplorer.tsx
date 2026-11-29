import { useMemo, useState } from 'react';

import type { WorkspaceModel } from '../types';

interface Row {
  elementRef: string;
  view: string;
  nodes: string[];
}

/**
 * 追溯关系浏览器（跨视图）。
 *
 * 把每个视图的 `element_to_nodes` 排成可搜索的行：给定 IR 元素，
 * 能看到它在哪些派生视图里被哪些节点引用 —— 这是「追溯关系展示」的
 * 反向视角，直接来自 bundle，不做任何推断。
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
          <h2>追溯关系（跨视图）</h2>
          <p className="muted">
            {elementCount} 个被视图覆盖的 IR 元素 / 模型共 {model.ir_element_census.total} 个
            （覆盖率分母是 IR 模型元素，不是图形节点） · {rows.length} 条「元素 × 视图」记录
          </p>
        </div>
        <input
          className="search"
          type="search"
          placeholder="搜索 IR 元素 / 视图 / node_id"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          aria-label="搜索追溯关系"
        />
      </div>

      {filtered.length === 0 ? (
        <p className="empty">没有匹配的追溯记录。</p>
      ) : (
        <table className="table">
          <thead>
            <tr>
              <th>IR 元素</th>
              <th>视图</th>
              <th>引用该元素的 node_id</th>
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
