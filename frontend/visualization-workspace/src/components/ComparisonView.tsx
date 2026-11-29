import { useMemo, useState } from 'react';

import type { ModelComparison, WorkspaceModel } from '../types';

interface ComparisonViewProps {
  models: WorkspaceModel[];
  comparisons: ModelComparison[];
}

function labelOf(models: WorkspaceModel[], modelId: string, version: string): string {
  const match = models.find((model) => model.model_id === modelId);
  return `${match?.label ?? modelId} v${version}`;
}

function DiffList({ title, items }: { title: string; items: string[] }) {
  if (items.length === 0) return null;
  return (
    <div className="diff-list">
      <h4>
        {title}（{items.length}）
      </h4>
      <ul className="plain-list">
        {items.map((item) => (
          <li key={item}>
            <code>{item}</code>
          </li>
        ))}
      </ul>
    </div>
  );
}

/**
 * 模型版本比较。
 *
 * 所有差异（摘要是否变化、元素普查增量、逐视图节点 / 边 / 标签变化）
 * 都由 Rust 侧在 bundle 里算好，这里**只渲染**（ADR-012 决策 7）。
 */
export function ComparisonView({ models, comparisons }: ComparisonViewProps) {
  const [index, setIndex] = useState(0);

  const comparison = comparisons[index];

  const modelOf = useMemo(() => {
    const byId = new Map<string, WorkspaceModel>();
    for (const model of models) byId.set(`${model.model_id}@${model.behavior_version}`, model);
    return byId;
  }, [models]);

  if (!comparison) {
    return <p className="empty">bundle 中没有可用的比较对（需要至少两个模型）。</p>;
  }

  const hasViewDiff = comparison.views.some(
    (view) =>
      view.nodes_added.length > 0 ||
      view.nodes_removed.length > 0 ||
      view.nodes_relabeled.length > 0 ||
      view.edges_added.length > 0 ||
      view.edges_removed.length > 0,
  );

  return (
    <section className="comparison">
      <div className="comparison__picker">
        {comparisons.map((candidate, candidateIndex) => (
          <button
            key={`${candidate.left_model_id}-${candidate.right_model_id}-${candidateIndex}`}
            type="button"
            className={`chip${candidateIndex === index ? ' chip--active' : ''}`}
            onClick={() => setIndex(candidateIndex)}
          >
            {labelOf(models, candidate.left_model_id, candidate.left_behavior_version)} →{' '}
            {labelOf(models, candidate.right_model_id, candidate.right_behavior_version)}
          </button>
        ))}
      </div>

      <div className="comparison__head">
        <span
          className={`badge ${comparison.same_package ? 'badge--version' : 'badge--coverage'}`}
        >
          {comparison.same_package ? '同包版本比较' : '跨模型比较'}
        </span>
        <strong>
          {labelOf(models, comparison.left_model_id, comparison.left_behavior_version)} →{' '}
          {labelOf(models, comparison.right_model_id, comparison.right_behavior_version)}
        </strong>
        <span className={`badge ${comparison.ir_digest_changed ? 'badge--fail' : 'badge--ok'}`}>
          IR 摘要{comparison.ir_digest_changed ? '已变化' : '未变化'}
        </span>
      </div>

      <div className="comparison__digests">
        <div>
          <span className="muted">左 IR 摘要</span>
          <code title={comparison.left_ir_digest}>{comparison.left_ir_digest.slice(0, 16)}…</code>
        </div>
        <div>
          <span className="muted">右 IR 摘要</span>
          <code title={comparison.right_ir_digest}>{comparison.right_ir_digest.slice(0, 16)}…</code>
        </div>
        <div className="muted">
          两侧 IR 元素总数：
          {modelOf.get(`${comparison.left_model_id}@${comparison.left_behavior_version}`)?.ir_element_census.total ?? '—'}
          {' → '}
          {modelOf.get(`${comparison.right_model_id}@${comparison.right_behavior_version}`)?.ir_element_census.total ?? '—'}
        </div>
      </div>

      <h3>IR 模型元素普查差异</h3>
      {comparison.census.length === 0 ? (
        <p className="muted">各元素类数量一致（差异以视图级变化为准）。</p>
      ) : (
        <table className="table table--compact">
          <thead>
            <tr>
              <th>元素类</th>
              <th>左</th>
              <th>右</th>
              <th>Δ</th>
            </tr>
          </thead>
          <tbody>
            {comparison.census.map((delta) => (
              <tr key={delta.element_kind}>
                <td>{delta.element_kind}</td>
                <td>{delta.left}</td>
                <td>{delta.right}</td>
                <td className={delta.delta > 0 ? 'delta-up' : 'delta-down'}>
                  {delta.delta > 0 ? `+${delta.delta}` : delta.delta}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}

      <h3>逐视图差异</h3>
      {!hasViewDiff ? (
        <p className="muted">右侧与左侧的派生视图完全一致（无新增 / 删除 / 改标签）。</p>
      ) : (
        <div className="diff-grid">
          {comparison.views.map((view) => {
            const empty =
              view.nodes_added.length === 0 &&
              view.nodes_removed.length === 0 &&
              view.nodes_relabeled.length === 0 &&
              view.edges_added.length === 0 &&
              view.edges_removed.length === 0;
            return (
              <article key={view.view} className={`diff-card${empty ? ' diff-card--empty' : ''}`}>
                <h4>
                  {view.view}
                  {empty ? <span className="muted"> · 无变化</span> : null}
                </h4>
                <DiffList title="新增节点" items={view.nodes_added} />
                <DiffList title="删除节点" items={view.nodes_removed} />
                {view.nodes_relabeled.length > 0 ? (
                  <div className="diff-list">
                    <h4>改标签（{view.nodes_relabeled.length}）</h4>
                    <ul className="plain-list">
                      {view.nodes_relabeled.map((change) => (
                        <li key={change.node_id}>
                          <code>{change.node_id}</code>：{change.left_label} →{' '}
                          <strong>{change.right_label}</strong>
                        </li>
                      ))}
                    </ul>
                  </div>
                ) : null}
                <DiffList title="新增边" items={view.edges_added} />
                <DiffList title="删除边" items={view.edges_removed} />
              </article>
            );
          })}
        </div>
      )}
    </section>
  );
}
