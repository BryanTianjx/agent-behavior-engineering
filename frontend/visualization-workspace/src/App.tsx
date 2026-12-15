import { useEffect, useMemo, useState } from 'react';

import { BundleRejected, parseBundleText } from './bundle';
import { ComparisonView } from './components/ComparisonView';
import { DiagnosticsView } from './components/DiagnosticsView';
import { GraphView } from './components/GraphView';
import { ModelSidebar } from './components/ModelSidebar';
import { ReadOnlyBanner } from './components/ReadOnlyBanner';
import { TraceExplorer } from './components/TraceExplorer';
import { TracePanel } from './components/TracePanel';
import { TraceMatrix } from './components/TraceMatrix';
import type { WorkspaceBundle } from './types';

/**
 * Bundle location: a static file next to the build artifacts.
 *
 * The only data-fetch method is **GET of a static JSON** (ADR-012 Decision 3):
 * The workbench does not call any backend write interface, nor does it keep frontend-side model state.
 */
const BUNDLE_URL = `${import.meta.env.BASE_URL}workspace-bundle.json`;

type LoadState =
  | { status: 'loading' }
  | { status: 'error'; message: string }
  | { status: 'ready'; bundle: WorkspaceBundle };

type Tab = 'graph' | 'compare' | 'trace' | 'matrix' | 'diagnostics';

const TABS: { id: Tab; label: string }[] = [
  { id: 'graph', label: 'Node relations' },
  { id: 'compare', label: 'Version comparison' },
  { id: 'trace', label: 'Traceability relations' },
  { id: 'matrix', label: 'Trace matrix' },
  { id: 'diagnostics', label: 'Diagnostics and validation' },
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
          throw new Error(`HTTP ${response.status}: unable to read ${BUNDLE_URL}`);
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
            ? `Bundle rejected: ${error.reason}`
            : (error as Error).message;
        setState({
          status: 'error',
          message: `${hint}\n\nFirst generate the read-only bundle: run \`npm run data\` in frontend/visualization-workspace (requires \`cargo build -p abe-cli\` at the repository root).`,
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

  // On model switch, return to the model's first view and clear the node selection
  useEffect(() => {
    setSelectedView(views[0]?.view ?? null);
    setSelectedNodeId(null);
  }, [views]);

  if (state.status === 'loading') {
    return (
      <div className="app app--center">
        <p>Loading read-only bundle…</p>
      </div>
    );
  }

  if (state.status === 'error') {
    return (
      <div className="app app--center">
        <div className="load-error">
          <h1>The workbench cannot start</h1>
          <p className="error">{state.message}</p>
          <p className="muted">
             The workbench does not fabricate model state when the bundle is missing (ABE-ADR-012 Decision 9: a bundle with no version / no contract
            bundle must be rejected from loading).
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
          <h1>ABE Model Workbench</h1>
          <p className="muted">Phase 2 · read-only rendering · React Flow + ELK.js</p>
        </div>
        <div className="app__header-right muted">
          <span>
            Models {readyBundle.models.length} · Views{' '}
            {readyBundle.models.reduce((sum, item) => sum + item.views.length, 0)} · Comparisons{' '}
            {readyBundle.comparisons.length}
          </span>
          {readyBundle.runtime_artifacts && readyBundle.runtime_artifacts.length > 0 ? (
            <span>Runtime artifacts {readyBundle.runtime_artifacts.length}</span>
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
          <nav className="tabs" role="tablist" aria-label="Workbench functions">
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
            <p className="empty">No models in the bundle.</p>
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

              {tab === 'matrix' ? <TraceMatrix model={model} /> : null}

              {tab === 'diagnostics' ? <DiagnosticsView model={model} /> : null}
            </>
          )}

          {model ? (
            <footer className="app__footer">
              <span>
                Navigating model <strong>{model.label}</strong> · <code>{model.model_id}</code> ·{' '}
                v{model.behavior_version} · source <code>{model.source_path}</code>
              </span>
              <span className="muted" title={model.source_ir_digest}>
                Source IR digest <code>{model.source_ir_digest}</code>
              </span>
            </footer>
          ) : null}
        </main>
      </div>
    </div>
  );
}
