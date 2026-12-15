import { useState } from 'react';
import type { AssuranceReport, CoverageDimension } from '../types';

interface AssuranceExplorerProps {
  report: AssuranceReport | undefined;
}

/** Badge class for assurance status (CONFORMANT=ok, others=caution/warn). */
function verdictClass(status: string): string {
  switch (status) {
    case 'CONFORMANT':
      return 'badge badge--ok';
    case 'NON_CONFORMANT':
      return 'badge badge--warn';
    case 'TIMEOUT':
    case 'TOOL_ERROR':
    case 'UNKNOWN':
      // Tool/execution outcomes are never a pass.
      return 'badge badge--warn';
    default:
      return 'badge badge--caution';
  }
}

function coverageRow(label: string, dimension: CoverageDimension | undefined) {
  if (!dimension) {
    return (
      <tr>
        <td>{label}</td>
        <td className="muted">not evaluated</td>
        <td className="muted">—</td>
        <td className="muted">not carried by this report</td>
      </tr>
    );
  }
  return (
    <tr>
      <td>{label}</td>
      <td>{dimension.evaluated ? 'evaluated' : 'not evaluated'}</td>
      <td>
        {dimension.covered ?? '—'} / {dimension.total ?? '—'}
      </td>
      <td>{dimension.note ?? ''}</td>
    </tr>
  );
}

/** Badge class for diagnostic severity. */
function severityClass(severity: string): string {
  const s = severity.toLowerCase();
  if (s === 'error') return 'badge badge--warn';
  if (s === 'warning') return 'badge badge--caution';
  return 'badge badge--ok';
}

/**
 * Assurance Explorer: minimal read-only vertical slice.
 *
 * Shows the authoritative Assurance report (status, evidence integrity, violations,
 * diagnostics, counts, assurance note) as decided by the Rust-side ConformanceEngine.
 * The frontend renders verbatim; it never recomputes the verdict (ABE-ADR-012 decision 7).
 *
 * Read-only, offline-inspectable, traceable to source artifact digest (sha256).
 */
export function AssuranceExplorer({ report }: AssuranceExplorerProps) {
  const r = report;
  const [selectedDiagnosticIndex, setSelectedDiagnosticIndex] = useState<number | null>(null);

  if (!r) {
    return (
      <section className="assurance-explorer" aria-label="Assurance Explorer">
        <header className="assurance-explorer__head">
          <h2>Assurance Explorer</h2>
          <p className="muted">No assurance report in the bundle.</p>
        </header>
      </section>
    );
  }

  const selected = r.diagnostics[selectedDiagnosticIndex ?? -1];

  return (
    <section className="assurance-explorer" aria-label="Assurance Explorer">
      <header className="assurance-explorer__head">
        <h2>Assurance Explorer</h2>
        <p className="muted">
          Read-only, offline-inspectable. Verdict decided by Rust ConformanceEngine; frontend renders verbatim.
        </p>
      </header>

      <div className="assurance-explorer__verdict">
        <h3>Assurance verdict</h3>
        <dl className="kv">
          <dt>Status</dt>
          <dd>
            <span className={verdictClass(r.status)}>{r.status}</span>
          </dd>
          <dt>Evidence integrity</dt>
          <dd>
            <span className={verdictClass(r.evidence_integrity_status)}>
              {r.evidence_integrity_status}
            </span>
          </dd>
          <dt>Events checked</dt>
          <dd>{r.checked_events}</dd>
          <dt>Evidence items checked</dt>
          <dd>{r.checked_evidence}</dd>
          <dt>Violations</dt>
          <dd>{r.violations.length}</dd>
          <dt>Diagnostics</dt>
          <dd>{r.diagnostics.length}</dd>
        </dl>
        <p className="muted">{r.assurance_note ?? 'No assurance note.'}</p>
      </div>

      <h3>Coverage dimensions (coverage ≠ conformance)</h3>
      <table className="table">
        <thead>
          <tr>
            <th>Dimension</th>
            <th>State</th>
            <th>Covered / total</th>
            <th>Note</th>
          </tr>
        </thead>
        <tbody>
          {coverageRow('Projection', r.coverage?.projection)}
          {coverageRow('Model', r.coverage?.model)}
          {coverageRow('Requirement', r.coverage?.requirement)}
          {coverageRow('Runtime', r.coverage?.runtime)}
          {coverageRow('Test', r.coverage?.test)}
        </tbody>
      </table>
      <p className="muted">
        Uncovered is a coverage metric, never one of the four conformance states; missing coverage
        is rendered as "not evaluated", not as a pass.
      </p>

      {r.violations.length > 0 && (
        <div className="assurance-explorer__violations">
          <h3>Violations ({r.violations.length})</h3>
          <ul className="plain-list">
            {r.violations.map((v, i) => (
              <li key={i} className="violation-item">
                <span className="badge badge--warn">{v.kind}</span>{' '}
                {v.description}
                {v.event_id ? (
                  <span className="muted"> · event {v.event_id}</span>
                ) : null}
                {v.element_refs.length > 0 ? (
                  <span className="muted"> · refs: {v.element_refs.join(', ')}</span>
                ) : null}
              </li>
            ))}
          </ul>
        </div>
      )}

      <div className="assurance-explorer__diagnostics">
        <h3>Diagnostics ({r.diagnostics.length})</h3>
        {r.diagnostics.length === 0 ? (
          <p className="muted">No diagnostics.</p>
        ) : (
          <ul className="plain-list">
            {r.diagnostics.map((d, i) => (
              <li
                key={i}
                className={`diagnostic-item${
                  selectedDiagnosticIndex === i ? ' diagnostic-item--selected' : ''
                }`}
                onClick={() => setSelectedDiagnosticIndex(i)}
              >
                <span className={severityClass(d.severity)}>{d.severity}</span>
                <span className="muted">[{d.code}]</span>{' '}
                {d.message}
              </li>
            ))}
          </ul>
        )}
      </div>

      {selected && (
        <div className="assurance-explorer__detail">
          <h3>Diagnostic detail</h3>
          <dl className="kv">
            <dt>code</dt>
            <dd><code>{selected.code}</code></dd>
            <dt>severity</dt>
            <dd><span className={severityClass(selected.severity)}>{selected.severity}</span></dd>
            <dt>category</dt>
            <dd>{selected.category}</dd>
            <dt>message</dt>
            <dd>{selected.message}</dd>
            {selected.element_refs?.length ? (
              <>
                <dt>element_refs</dt>
                <dd>{selected.element_refs.join(', ')}</dd>
              </>
            ) : null}
            {selected.requirement_refs?.length ? (
              <>
                <dt>requirement_refs</dt>
                <dd>{selected.requirement_refs.join(', ')}</dd>
              </>
            ) : null}
            {selected.remediation_hint ? (
              <>
                <dt>remediation</dt>
                <dd>{selected.remediation_hint}</dd>
              </>
            ) : null}
          </dl>
          <button type="button" onClick={() => setSelectedDiagnosticIndex(null)}>
            Back to diagnostics
          </button>
        </div>
      )}
    </section>
  );
}
