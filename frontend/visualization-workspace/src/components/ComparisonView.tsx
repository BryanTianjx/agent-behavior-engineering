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
        {title} ({items.length})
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
 * Model version comparison.
 *
 * All differences (whether the digest changed, element census deltas, per-view node / edge / label changes)
 * are computed on the Rust side in the bundle; this view **only renders** (ADR-012 Decision 7).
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
    return <p className="empty">No comparison pairs available in the bundle (at least two models are required).</p>;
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
          {comparison.same_package ? 'Same-package version comparison' : 'Cross-model comparison'}
        </span>
        <strong>
          {labelOf(models, comparison.left_model_id, comparison.left_behavior_version)} →{' '}
          {labelOf(models, comparison.right_model_id, comparison.right_behavior_version)}
        </strong>
        <span className={`badge ${comparison.ir_digest_changed ? 'badge--fail' : 'badge--ok'}`}>
          IR digest{comparison.ir_digest_changed ? ' changed' : ' unchanged'}
        </span>
      </div>

      <div className="comparison__digests">
        <div>
          <span className="muted">Left IR digest</span>
          <code title={comparison.left_ir_digest}>{comparison.left_ir_digest.slice(0, 16)}…</code>
        </div>
        <div>
          <span className="muted">Right IR digest</span>
          <code title={comparison.right_ir_digest}>{comparison.right_ir_digest.slice(0, 16)}…</code>
        </div>
        <div className="muted">
          Total IR elements on both sides:
          {modelOf.get(`${comparison.left_model_id}@${comparison.left_behavior_version}`)?.ir_element_census.total ?? '—'}
          {' → '}
          {modelOf.get(`${comparison.right_model_id}@${comparison.right_behavior_version}`)?.ir_element_census.total ?? '—'}
        </div>
      </div>

      <h3>IR model element census differences</h3>
      {comparison.census.length === 0 ? (
        <p className="muted">Element-class counts are identical (differences are determined at the view level).</p>
      ) : (
        <table className="table table--compact">
          <thead>
            <tr>
              <th>Element class</th>
              <th>Left</th>
              <th>Right</th>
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

      <h3>Per-view differences</h3>
      {!hasViewDiff ? (
        <p className="muted">The right-side derived views are identical to the left (no additions / deletions / relabels).</p>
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
                  {empty ? <span className="muted"> · no change</span> : null}
                </h4>
                <DiffList title="Added nodes" items={view.nodes_added} />
                <DiffList title="Removed nodes" items={view.nodes_removed} />
                {view.nodes_relabeled.length > 0 ? (
                  <div className="diff-list">
                    <h4>Relabeled ({view.nodes_relabeled.length})</h4>
                    <ul className="plain-list">
                      {view.nodes_relabeled.map((change) => (
                        <li key={change.node_id}>
                          <code>{change.node_id}</code>: {change.left_label} →{' '}
                          <strong>{change.right_label}</strong>
                        </li>
                      ))}
                    </ul>
                  </div>
                ) : null}
                <DiffList title="Added edges" items={view.edges_added} />
                <DiffList title="Removed edges" items={view.edges_removed} />
              </article>
            );
          })}
        </div>
      )}
    </section>
  );
}
