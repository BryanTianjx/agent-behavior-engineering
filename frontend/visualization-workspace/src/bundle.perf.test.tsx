// @vitest-environment jsdom
import { existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { act } from 'react';
import { createRoot } from 'react-dom/client';

import { parseBundle } from './bundle';
import { TraceMatrix } from './components/TraceMatrix';

/**
 * Checked-in performance fixture: the real 20x bundle produced by
 * `scripts/bench_bundle.py` (large scale), re-bundled with a relative source
 * path so the fixture is portable. `npm run test` works from a clean checkout
 * without building Rust or generating `target/bench` output.
 *
 * Regenerate from the repository root:
 *   python3 scripts/bench_bundle.py
 *   ./target/debug/abe workspace bundle \
 *     --model target/bench/bench_ir_x20.json \
 *     --out frontend/visualization-workspace/fixtures/bench/workspace-bundle.large.json
 *
 * The fixture is test input, not a source of truth. A missing, truncated or
 * corrupt file fails the test explicitly (never skips).
 *
 * npm scripts run with the package directory as cwd, so the fixture is resolved
 * relative to that root (the same convention as the previous target/bench path).
 */
const bundlePath = resolve(
  process.cwd(),
  'fixtures/bench/workspace-bundle.large.json',
);

/**
 * Issue #72 frontend benchmark (browser-like DOM, not a real browser engine):
 * measures authoritative bundle parse, client render of the traceability matrix,
 * and a row-select interaction on the large (20x) generated bundle.
 * Real first-paint/compositing and device-specific interaction timing need a
 * browser runner (e.g. Playwright); this harness covers the JS-side path.
 */
describe('frontend bundle performance (Issue #72)', () => {
  it('parses, renders and handles a click within budgets', async () => {
    (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
    expect(existsSync(bundlePath), `performance fixture missing: ${bundlePath}`).toBe(true);

    const text = readFileSync(bundlePath, 'utf8');
    // Guard against silently substituting the small bundle or an empty file.
    expect(text.length).toBeGreaterThan(100_000);

    const parseStart = performance.now();
    const bundle = parseBundle(JSON.parse(text));
    const parseMs = performance.now() - parseStart;

    expect(bundle.models).toHaveLength(1);
    expect(bundle.models[0].model_id).toContain('x20');
    const nodeCount = bundle.models[0].views.reduce(
      (total, view) => total + view.artifact.nodes.length,
      0,
    );
    expect(nodeCount).toBeGreaterThan(0);

    const container = document.createElement('div');
    document.body.appendChild(container);
    const root = createRoot(container);
    const selected: string[] = [];

    const renderStart = performance.now();
    await act(async () => {
      root.render(
        <TraceMatrix
          model={bundle.models[0]}
          onSelectElement={(elementRef) => selected.push(elementRef)}
        />,
      );
    });
    const renderMs = performance.now() - renderStart;

    const button = container.querySelector('button');
    const clickStart = performance.now();
    await act(async () => {
      button?.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    });
    const clickMs = performance.now() - clickStart;

    // eslint-disable-next-line no-console
    console.log(
      JSON.stringify({
        bundle_bytes: text.length,
        nodes: nodeCount,
        parse_ms: Number(parseMs.toFixed(2)),
        render_ms: Number(renderMs.toFixed(2)),
        click_ms: Number(clickMs.toFixed(2)),
        selected: selected.length,
      }),
    );

    expect(parseMs).toBeLessThan(2000);
    expect(renderMs).toBeLessThan(2000);
    expect(clickMs).toBeLessThan(1000);
    expect(selected.length).toBeGreaterThan(0);

    await act(async () => root.unmount());
    container.remove();
  });
});