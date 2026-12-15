// @vitest-environment jsdom
import { existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { act } from 'react';
import { createRoot } from 'react-dom/client';

import { parseBundle } from './bundle';
import { TraceMatrix } from './components/TraceMatrix';

const bundlePath = resolve(
  process.cwd(),
  '../../target/bench/out_large/workspace-bundle.json',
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
    expect(existsSync(bundlePath)).toBe(true);

    const text = readFileSync(bundlePath, 'utf8');
    const parseStart = performance.now();
    const bundle = parseBundle(JSON.parse(text));
    const parseMs = performance.now() - parseStart;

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