import type { WorkspaceModel } from '../types';

const CENSUS_KEYS = [
  'requirements',
  'actors',
  'goals',
  'tasks',
  'actions',
  'states',
  'transitions',
  'interactions',
  'workflows',
  'constraints',
  'evidence_requirements',
  'resources',
  'messages',
  'trace_links',
] as const;

/**
 * Display of diagnostics and validation results.
 *
 * `status` / `blocking_count` / diagnostic entries are all taken verbatim from the Rust-side `Validator` result;
 * the UI does not recompute, rewrite, or map `UNKNOWN`-like values to a pass (ADR-012 Decision 7 / VIS-001 §3.5).
 */
export function DiagnosticsView({ model }: { model: WorkspaceModel }) {
  const validation = model.validation;
  const pass = validation.status === 'PASS';

  return (
    <section className="diagnostics">
      <div className="diagnostics__head">
        <div>
          <h2>
            Diagnostics and validation · <code>{model.label}</code>
          </h2>
          <p className="muted">
            The result is produced by the Rust-side `Validator` + Schema validation; the workbench only renders and does not take part in the verdict.
          </p>
        </div>
        <span className={`badge badge--large ${pass ? 'badge--ok' : 'badge--fail'}`}>
          {validation.status}
        </span>
      </div>

      <div className="stat-grid">
        <div className="stat">
          <span className="stat__label">Blocking diagnostics</span>
          <span className="stat__value">{validation.blocking_count}</span>
        </div>
        <div className="stat">
          <span className="stat__label">Warnings</span>
          <span className="stat__value">{validation.warning_count}</span>
        </div>
        <div className="stat">
          <span className="stat__label">Schema validation</span>
          <span className="stat__value stat__value--text">{validation.schema_validation}</span>
        </div>
        <div className="stat">
          <span className="stat__label">IR Schema version</span>
          <span className="stat__value stat__value--text">{model.ir_schema_version}</span>
        </div>
        <div className="stat">
          <span className="stat__label">Behavior version</span>
          <span className="stat__value stat__value--text">{model.behavior_version}</span>
        </div>
      </div>

      <p className="note">
        Criterion: `PASS` only means **model checks** found no blocking diagnostics; it does not mean runtime correctness
        (ABE-VIS-001 §3.5). Runtime and conformance verdicts must come from `abe trace` / `abe assurance` /
        `abe conformance`; this workbench does not recompute them.
      </p>

      <h3>IR model element census (coverage denominator)</h3>
      <table className="table table--compact">
        <thead>
          <tr>
            <th>Element class</th>
            <th>Count</th>
          </tr>
        </thead>
        <tbody>
          {CENSUS_KEYS.map((key) => (
            <tr key={key}>
              <td>{key}</td>
              <td>{model.ir_element_census[key]}</td>
            </tr>
          ))}
          <tr className="row--total">
            <td>total (coverage denominator)</td>
            <td>{model.ir_element_census.total}</td>
          </tr>
        </tbody>
      </table>
      <p className="muted">{model.ir_element_census.basis}</p>

      <h3>Structured diagnostics</h3>
      {validation.diagnostics.length === 0 ? (
        <p className="muted">The Rust side reported no diagnostic entries.</p>
      ) : (
        <table className="table">
          <thead>
            <tr>
              <th>Code</th>
              <th>Severity</th>
              <th>Category</th>
              <th>Message</th>
              <th>Related elements</th>
            </tr>
          </thead>
          <tbody>
            {validation.diagnostics.map((diagnostic, index) => (
              <tr key={`${diagnostic.code}-${index}`}>
                <td>
                  <code>{diagnostic.code}</code>
                </td>
                <td>{diagnostic.severity}</td>
                <td>{diagnostic.category}</td>
                <td>{diagnostic.message}</td>
                <td>
                  {(diagnostic.element_refs ?? []).map((ref) => (
                    <code key={ref} className="pill">
                      {ref}
                    </code>
                  ))}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </section>
  );
}
