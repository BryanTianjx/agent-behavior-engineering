import { describe, expect, it } from 'vitest';
import { renderToStaticMarkup } from 'react-dom/server';
import { RuntimeExplorer } from './RuntimeExplorer';
import type { RuntimeArtifact, RuntimeEventRef } from '../types';

function makeArtifact(
  kind: string,
  events: RuntimeEventRef[],
  overrides: Partial<RuntimeArtifact> = {},
): RuntimeArtifact {
  return {
    kind,
    version: '0.1.0',
    source_path: `/tmp/${kind}.json`,
    sha256: '0'.repeat(64),
    payload: { events },
    truncated: false,
    redacted: false,
    ...overrides,
  };
}

describe('Runtime artifact kind guard (Issue #63)', () => {
  it('reads an event list only from a runtime_trace artifact', () => {
    // An `assurance` artifact is declared to carry assurance facts, not an event
    // list; its payload must not be reinterpreted as one.
    const artifacts = [
      makeArtifact('runtime_trace', [
        { event_id: 'e1', seq: 1, execution_id: 'exec-1', event_time: 't1', observed_at: 't1' },
      ]),
      makeArtifact('assurance', [
        { event_id: 'not-an-event', seq: 2, execution_id: 'exec-1', event_time: 't2', observed_at: 't2' },
      ]),
    ];
    const html = renderToStaticMarkup(<RuntimeExplorer artifacts={artifacts} />);
    expect(html).toContain('e1');
    expect(html).not.toContain('not-an-event');
    expect(html).toContain('Total events: 1');
  });

  it('does not guess the semantics of an unknown artifact kind', () => {
    const artifacts = [
      makeArtifact('some_future_kind', [
        { event_id: 'guessed-event', seq: 1, execution_id: 'exec-1', event_time: 't1', observed_at: 't1' },
      ]),
    ];
    const html = renderToStaticMarkup(<RuntimeExplorer artifacts={artifacts} />);
    expect(html).not.toContain('guessed-event');
    expect(html).toContain('Total events: 0');
    // The artifact is still listed as an artifact of its declared kind.
    expect(html).toContain('some_future_kind: 1');
  });
});

describe('Runtime Explorer vertical slice (VIS-R11-009 / Issue #68)', () => {
  it('shows execution summary with per-kind breakdown', () => {
    const artifacts = [
      makeArtifact('runtime_trace', [
        { event_id: 'e1', seq: 1, execution_id: 'exec-1', event_time: 't1', observed_at: 't1' },
        { event_id: 'e2', seq: 2, execution_id: 'exec-1', event_time: 't2', observed_at: 't2' },
      ]),
      makeArtifact('assurance', []),
    ];
    const html = renderToStaticMarkup(<RuntimeExplorer artifacts={artifacts} />);
    expect(html).toContain('Artifacts: 2');
    expect(html).toContain('runtime_trace: 1 · assurance: 1');
    expect(html).toContain('Total events: 2');
  });

  it('renders event timeline with execution_id, seq, timestamps', () => {
    const artifacts = [
      makeArtifact('runtime_trace', [
        {
          event_id: 'evt-abc',
          seq: 3,
          execution_id: 'exec-xyz',
          event_time: '2026-12-07T10:00:00Z',
          observed_at: '2026-12-07T10:00:01Z',
        },
      ]),
    ];
    const html = renderToStaticMarkup(<RuntimeExplorer artifacts={artifacts} />);
    expect(html).toContain('evt-abc');
    expect(html).toContain('#3');
    expect(html).toContain('exec-xyz');
    expect(html).toContain('2026-12-07T10:00:00Z');
    expect(html).toContain('2026-12-07T10:00:01Z');
  });

  it('shows source artifacts with sha256 digest', () => {
    const artifacts = [
      makeArtifact('runtime_trace', [], {
        source_path: '/tmp/trace.json',
        sha256: 'deadbeef1234567890abcdef',
      }),
    ];
    const html = renderToStaticMarkup(<RuntimeExplorer artifacts={artifacts} />);
    expect(html).toContain('/tmp/trace.json');
    expect(html).toContain('deadbeef12345678…');
  });

  it('shows "no runtime events" when empty', () => {
    const html = renderToStaticMarkup(<RuntimeExplorer artifacts={[]} />);
    expect(html).toContain('No runtime events in the bundle.');
  });

  it('shows truncated and redacted flags', () => {
    const artifacts = [
      makeArtifact('runtime_trace', [], { truncated: true, redacted: true }),
    ];
    const html = renderToStaticMarkup(<RuntimeExplorer artifacts={artifacts} />);
    expect(html).toContain('Truncated');
    expect(html).toContain('yes');
    expect(html).toContain('Redacted');
    expect(html).toContain('yes');
  });

  it('shows event detail with span links when selected', () => {
    const artifacts = [
      makeArtifact('runtime_trace', [
        {
          event_id: 'evt-span',
          seq: 1,
          execution_id: 'exec-1',
          event_time: 't1',
          observed_at: 't2',
          attempt_id: 'att-1',
          tool_call_id: 'tc-1',
          persisted_at: 't3',
          clock_source: 'system',
          parent_span_id: 'span-parent',
          span_id: 'span-child',
        },
      ]),
    ];
    // First render timeline, then select the event by simulating a click is not
    // possible in SSR; selection is client-only. We verify the timeline row
    // contains span info and basic event fields rendered server-side.
    const html = renderToStaticMarkup(<RuntimeExplorer artifacts={artifacts} />);
    expect(html).toContain('evt-span');
    expect(html).toContain('#1');
    expect(html).toContain('exec-1');
    expect(html).toContain('t1');
    expect(html).toContain('t2');
    expect(html).toContain('span span-child');
    expect(html).toContain('parent span-parent');
    // attempt_id/tool_call_id/persisted_at/clock_source render only in the
    // client-side detail panel after a click; SSR renders the timeline only.
  });

  it('handles undefined artifacts gracefully', () => {
    const html = renderToStaticMarkup(<RuntimeExplorer artifacts={undefined} />);
    expect(html).toContain('Artifacts: 0');
    expect(html).toContain('No runtime events in the bundle.');
  });

  it('marks read-only / offline-inspectable', () => {
    const html = renderToStaticMarkup(<RuntimeExplorer artifacts={[]} />);
    expect(html).toContain('Read-only, offline-inspectable');
    expect(html).toContain('Bundle DTO only');
  });
});
