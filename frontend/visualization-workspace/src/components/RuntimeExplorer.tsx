import { useMemo, useState } from 'react';
import type { RuntimeArtifact, RuntimeEventRef } from '../types';

interface RuntimeExplorerProps {
  artifacts: RuntimeArtifact[] | undefined;
}

/**
 * Extract the event array from a runtime_trace artifact payload, if present.
 *
 * Only the `runtime_trace` kind is declared to carry an event list. Any other kind —
 * including an unknown one — contributes no events rather than having its payload
 * interpreted (Issue #63: an unknown artifact kind must not be guessed).
 */
function eventsFromArtifact(artifact: RuntimeArtifact): RuntimeEventRef[] {
  if (artifact.kind !== 'runtime_trace') return [];
  const payload = artifact.payload as Record<string, unknown> | undefined;
  const events = payload?.['events'];
  if (!Array.isArray(events)) return [];
  return events as unknown as RuntimeEventRef[];
}

/** Execution summary: counts by kind, total events, first/last observed time. */
function summary(artifacts: RuntimeArtifact[]) {
  const byKind: Record<string, number> = {};
  let totalEvents = 0;
  for (const a of artifacts) {
    byKind[a.kind] = (byKind[a.kind] ?? 0) + 1;
    totalEvents += eventsFromArtifact(a).length;
  }
  return { byKind, totalEvents };
}

/**
 * Runtime Explorer: minimal read-only vertical slice.
 *
 * Shows execution summary (artifact count, per-kind breakdown, total events),
 * an event list/timeline extracted from the runtime_trace payload, and per-event
 * detail (execution_id, event_id, seq, timestamps, span links). All data comes
 * from the strong-typed Bundle DTO; the frontend computes nothing itself.
 *
 * Read-only, offline-inspectable, traceable to source artifact digest (sha256).
 */
export function RuntimeExplorer({ artifacts }: RuntimeExplorerProps) {
  const arts = artifacts ?? [];
  const { byKind, totalEvents } = useMemo(() => summary(arts), [arts]);
  const [selectedEventId, setSelectedEventId] = useState<string | null>(null);

  const events = useMemo(
    () => arts.flatMap((a) => eventsFromArtifact(a)),
    [arts],
  );

  const selected = events.find((e) => e.event_id === selectedEventId);

  return (
    <section className="runtime-explorer" aria-label="Runtime Explorer">
      <header className="runtime-explorer__head">
        <h2>Runtime Explorer</h2>
        <p className="muted">
          Read-only, offline-inspectable. Data from Bundle DTO only; no frontend-side computation.
        </p>
      </header>

      <div className="runtime-explorer__summary">
        <h3>Execution summary</h3>
        <ul className="plain-list">
          <li>
            Artifacts: {arts.length}{' '}
            <span className="muted">
              ({Object.entries(byKind)
                .map(([k, c]) => `${k}: ${c}`)
                .join(' · ')})
            </span>
          </li>
          <li>Total events: {totalEvents}</li>
          <li>
            Truncated:{' '}
            <span className={arts.some((a) => a.truncated) ? 'badge badge--warn' : 'badge badge--ok'}>
              {arts.some((a) => a.truncated) ? 'yes' : 'no'}
            </span>
          </li>
          <li>
            Redacted:{' '}
            <span className={arts.some((a) => a.redacted) ? 'badge badge--warn' : 'badge badge--ok'}>
              {arts.some((a) => a.redacted) ? 'yes' : 'no'}
            </span>
          </li>
        </ul>
        <h4>Source artifacts</h4>
        <ul className="plain-list">
          {arts.map((a) => (
            <li key={a.source_path}>
              <code>{a.kind}@{a.version}</code>{' '}
              <span className="muted">({a.source_path})</span>
              <br />
              <span className="muted">sha256 {a.sha256.slice(0, 16)}…</span>
            </li>
          ))}
        </ul>
      </div>

      <div className="runtime-explorer__events">
        <h3>Event timeline ({events.length} events)</h3>
        {events.length === 0 ? (
          <p className="muted">No runtime events in the bundle.</p>
        ) : (
          <ul className="plain-list">
            {events.map((e) => (
              <li
                key={e.event_id}
                className={`event-item${selectedEventId === e.event_id ? ' event-item--selected' : ''}`}
                onClick={() => setSelectedEventId(e.event_id)}
              >
                <span className="muted">#{e.seq}</span>
                <code>{e.event_id}</code>
                <span className="muted">· {e.execution_id}</span>{' '}
                <span className="muted">[{e.event_time} → {e.observed_at}]</span>
                {e.span_id ? (
                  <span className="muted">· span {e.span_id}</span>
                ) : null}
                {e.parent_span_id ? (
                  <span className="muted">· parent {e.parent_span_id}</span>
                ) : null}
              </li>
            ))}
          </ul>
        )}
      </div>

      {selected ? (
        <div className="runtime-explorer__detail">
          <h3>Event detail</h3>
          <dl className="kv">
            <dt>event_id</dt>
            <dd><code>{selected.event_id}</code></dd>
            <dt>seq</dt>
            <dd>{selected.seq}</dd>
            <dt>execution_id</dt>
            <dd><code>{selected.execution_id}</code></dd>
            {selected.attempt_id ? (
              <>
                <dt>attempt_id</dt>
                <dd><code>{selected.attempt_id}</code></dd>
              </>
            ) : null}
            {selected.tool_call_id ? (
              <>
                <dt>tool_call_id</dt>
                <dd><code>{selected.tool_call_id}</code></dd>
              </>
            ) : null}
            <dt>event_time</dt>
            <dd><code>{selected.event_time}</code></dd>
            <dt>observed_at</dt>
            <dd><code>{selected.observed_at}</code></dd>
            {selected.persisted_at ? (
              <>
                <dt>persisted_at</dt>
                <dd><code>{selected.persisted_at}</code></dd>
              </>
            ) : null}
            {selected.clock_source ? (
              <>
                <dt>clock_source</dt>
                <dd><code>{selected.clock_source}</code></dd>
              </>
            ) : null}
            {selected.parent_span_id ? (
              <>
                <dt>parent_span_id</dt>
                <dd><code>{selected.parent_span_id}</code></dd>
              </>
            ) : null}
            {selected.span_id ? (
              <>
                <dt>span_id</dt>
                <dd><code>{selected.span_id}</code></dd>
              </>
            ) : null}
          </dl>
          <button type="button" onClick={() => setSelectedEventId(null)}>
            Back to timeline
          </button>
        </div>
      ) : null}
    </section>
  );
}
