import type { WorkspaceModel } from '../types';
import { viewKindInfo } from '../types';

interface ModelSidebarProps {
  models: WorkspaceModel[];
  selectedIndex: number;
  onSelect: (index: number) => void;
  comparisonCount: number;
}

function shortDigest(digest: string): string {
  return digest.length > 12 ? `${digest.slice(0, 12)}…` : digest;
}

function viewCategorySummary(views: { view: string }[]): string {
  const irDerived = views.filter((v) => {
    try {
      return viewKindInfo(v.view).category === 'ir_derived';
    } catch {
      return false;
    }
  }).length;
  const facts = views.length - irDerived;
  return `${irDerived} IR-derived · ${facts} engineering-facts`;
}

/** Multi-model navigation. */
export function ModelSidebar({
  models,
  selectedIndex,
  onSelect,
  comparisonCount,
}: ModelSidebarProps) {
  return (
    <aside className="sidebar" aria-label="Multi-model navigation">
      <h2 className="sidebar__title">Models ({models.length})</h2>
      <ul className="model-list">
        {models.map((model, index) => {
          const active = index === selectedIndex;
          return (
            <li key={`${model.model_id}@${model.behavior_version}`}>
              <button
                type="button"
                className={`model-card${active ? ' model-card--active' : ''}`}
                onClick={() => onSelect(index)}
                aria-pressed={active}
              >
                <span className="model-card__label">{model.label}</span>
                <span className="model-card__meta">
                  <code>{model.model_id}</code>
                  <span className="badge badge--version">v{model.behavior_version}</span>
                </span>
                <span className="model-card__meta">
                  <span className={`badge ${model.validation.status === 'PASS' ? 'badge--ok' : 'badge--fail'}`}>
                    {model.validation.status}
                  </span>
                  <span className="muted">
                    {model.ir_element_census.total} IR elements · {model.views.length} views · {viewCategorySummary(model.views)}
                  </span>
                </span>
                <span className="model-card__digest" title={model.source_ir_digest}>
                  IR digest {shortDigest(model.source_ir_digest)}
                </span>
              </button>
            </li>
          );
        })}
      </ul>
      <div className="sidebar__foot muted">
        <p>Version comparison pairs: {comparisonCount}</p>
        <p>Views are derived by `abe visualize` on the Rust side; the workbench only renders.</p>
      </div>
    </aside>
  );
}
