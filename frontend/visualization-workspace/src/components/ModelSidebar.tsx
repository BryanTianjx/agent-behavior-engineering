import type { WorkspaceModel } from '../types';

interface ModelSidebarProps {
  models: WorkspaceModel[];
  selectedIndex: number;
  onSelect: (index: number) => void;
  comparisonCount: number;
}

function shortDigest(digest: string): string {
  return digest.length > 12 ? `${digest.slice(0, 12)}…` : digest;
}

/** 多模型导航。 */
export function ModelSidebar({
  models,
  selectedIndex,
  onSelect,
  comparisonCount,
}: ModelSidebarProps) {
  return (
    <aside className="sidebar" aria-label="多模型导航">
      <h2 className="sidebar__title">模型（{models.length}）</h2>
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
                    {model.ir_element_census.total} IR 元素 · {model.views.length} 视图
                  </span>
                </span>
                <span className="model-card__digest" title={model.source_ir_digest}>
                  IR 摘要 {shortDigest(model.source_ir_digest)}
                </span>
              </button>
            </li>
          );
        })}
      </ul>
      <div className="sidebar__foot muted">
        <p>版本比较对：{comparisonCount}</p>
        <p>视图由 Rust 侧 `abe visualize` 派生；工作台只渲染。</p>
      </div>
    </aside>
  );
}
