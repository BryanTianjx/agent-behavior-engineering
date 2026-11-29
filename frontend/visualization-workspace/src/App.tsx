import { useEffect, useMemo, useState } from 'react';

import { BundleRejected, parseBundleText } from './bundle';
import { ComparisonView } from './components/ComparisonView';
import { DiagnosticsView } from './components/DiagnosticsView';
import { GraphView } from './components/GraphView';
import { ModelSidebar } from './components/ModelSidebar';
import { ReadOnlyBanner } from './components/ReadOnlyBanner';
import { TraceExplorer } from './components/TraceExplorer';
import { TracePanel } from './components/TracePanel';
import type { WorkspaceBundle } from './types';

/**
 * bundle 位置：构建产物旁的静态文件。
 *
 * 唯一的数据获取方式是 **GET 一个静态 JSON**（ADR-012 决策 3）：
 * 工作台不调用任何后端写接口，也不保存前端侧模型状态。
 */
const BUNDLE_URL = `${import.meta.env.BASE_URL}workspace-bundle.json`;

type LoadState =
  | { status: 'loading' }
  | { status: 'error'; message: string }
  | { status: 'ready'; bundle: WorkspaceBundle };

type Tab = 'graph' | 'compare' | 'trace' | 'diagnostics';

const TABS: { id: Tab; label: string }[] = [
  { id: 'graph', label: '节点关系' },
  { id: 'compare', label: '版本比较' },
  { id: 'trace', label: '追溯关系' },
  { id: 'diagnostics', label: '诊断与验证' },
];

export default function App() {
  const [state, setState] = useState<LoadState>({ status: 'loading' });
  const [modelIndex, setModelIndex] = useState(0);
  const [tab, setTab] = useState<Tab>('graph');
  const [selectedView, setSelectedView] = useState<string | null>(null);
  const [selectedNodeId, setSelectedNodeId] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    fetch(BUNDLE_URL, { headers: { Accept: 'application/json' } })
      .then(async (response) => {
        if (!response.ok) {
          throw new Error(`HTTP ${response.status}：无法读取 ${BUNDLE_URL}`);
        }
        return response.text();
      })
      .then((text) => {
        if (!alive) return;
        setState({ status: 'ready', bundle: parseBundleText(text) });
      })
      .catch((error: unknown) => {
        if (!alive) return;
        const hint =
          error instanceof BundleRejected
            ? `bundle 被拒绝：${error.reason}`
            : (error as Error).message;
        setState({
          status: 'error',
          message: `${hint}\n\n请先生成只读 bundle：在 frontend/visualization-workspace 执行 \`npm run data\`（需要仓库根目录已 cargo build -p abe-cli）。`,
        });
      });
    return () => {
      alive = false;
    };
  }, []);

  const bundle = state.status === 'ready' ? state.bundle : null;
  const model = bundle?.models[modelIndex] ?? null;

  const views = useMemo(() => model?.views ?? [], [model]);
  const activeView = useMemo(
    () => views.find((candidate) => candidate.view === selectedView) ?? views[0],
    [views, selectedView],
  );

  // 切换模型时回到该模型的第一个视图，并清除节点选择
  useEffect(() => {
    setSelectedView(views[0]?.view ?? null);
    setSelectedNodeId(null);
  }, [views]);

  if (state.status === 'loading') {
    return (
      <div className="app app--center">
        <p>正在加载只读 bundle…</p>
      </div>
    );
  }

  if (state.status === 'error') {
    return (
      <div className="app app--center">
        <div className="load-error">
          <h1>工作台无法启动</h1>
          <p className="error">{state.message}</p>
          <p className="muted">
            工作台不会在缺少 bundle 时伪造模型状态（ABE-ADR-012 决策 9：无版本 / 无契约的
            bundle 必须拒绝加载）。
          </p>
        </div>
      </div>
    );
  }

  const readyBundle = state.bundle;

  return (
    <div className="app">
      <header className="app__header">
        <div>
          <h1>ABE 模型工作台</h1>
          <p className="muted">Phase 2 · 只读渲染 · React Flow + ELK.js</p>
        </div>
        <div className="app__header-right muted">
          <span>
            模型 {readyBundle.models.length} · 视图{' '}
            {readyBundle.models.reduce((sum, item) => sum + item.views.length, 0)} · 比较对{' '}
            {readyBundle.comparisons.length}
          </span>
          {readyBundle.runtime_artifacts && readyBundle.runtime_artifacts.length > 0 ? (
            <span>运行时产物 {readyBundle.runtime_artifacts.length}</span>
          ) : null}
        </div>
      </header>

      <ReadOnlyBanner bundle={readyBundle} />

      <div className="app__body">
        <ModelSidebar
          models={readyBundle.models}
          selectedIndex={modelIndex}
          onSelect={(index) => setModelIndex(index)}
          comparisonCount={readyBundle.comparisons.length}
        />

        <main className="app__main">
          <nav className="tabs" role="tablist" aria-label="工作台功能">
            {TABS.map((entry) => (
              <button
                key={entry.id}
                type="button"
                role="tab"
                aria-selected={tab === entry.id}
                className={`tab${tab === entry.id ? ' tab--active' : ''}`}
                onClick={() => setTab(entry.id)}
              >
                {entry.label}
              </button>
            ))}
          </nav>

          {!model ? (
            <p className="empty">bundle 中没有模型。</p>
          ) : (
            <>
              {tab === 'graph' ? (
                <div className="graph-layout">
                  <GraphView
                    views={views}
                    selectedView={activeView?.view ?? ''}
                    onSelectView={(view) => {
                      setSelectedView(view);
                      setSelectedNodeId(null);
                    }}
                    onSelectNode={setSelectedNodeId}
                  />
                  <TracePanel
                    view={activeView}
                    selectedNodeId={selectedNodeId}
                    onClear={() => setSelectedNodeId(null)}
                  />
                </div>
              ) : null}

              {tab === 'compare' ? (
                <ComparisonView models={readyBundle.models} comparisons={readyBundle.comparisons} />
              ) : null}

              {tab === 'trace' ? <TraceExplorer model={model} /> : null}

              {tab === 'diagnostics' ? <DiagnosticsView model={model} /> : null}
            </>
          )}

          {model ? (
            <footer className="app__footer">
              <span>
                导航模型 <strong>{model.label}</strong> · <code>{model.model_id}</code> ·{' '}
                v{model.behavior_version} · 来源 <code>{model.source_path}</code>
              </span>
              <span className="muted" title={model.source_ir_digest}>
                来源 IR 摘要 <code>{model.source_ir_digest}</code>
              </span>
            </footer>
          ) : null}
        </main>
      </div>
    </div>
  );
}
