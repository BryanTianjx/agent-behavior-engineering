import { useMemo } from 'react';

import type { WorkspaceBundle } from '../types';

/**
 * Read-only constraints banner.
 *
 * The three constraints come directly from the bundle's `read_only.statements` (generated on the Rust side),
 * the UI does not rephrase them — the contract has only one authoritative wording.
 *
 * The constraint text is collapsed by default: it must be **visible** (the documentation requirement of Criterion 3), but it should not crowd out
 * the height of the graph, comparison, and diagnostic work area. The badge row always shows the source of truth and write-back status.
 */
export function ReadOnlyBanner({ bundle }: { bundle: WorkspaceBundle }) {
  const statements = useMemo(
    () => bundle.read_only.statements ?? [],
    [bundle.read_only.statements],
  );

  return (
    <section className="readonly-banner" aria-label="Read-only constraints">
      <div className="readonly-banner__head">
        <span className="badge badge--readonly">Read-only</span>
        <strong>{bundle.read_only.authoritative_source}</strong>
        <span className="muted">is the only source of truth</span>
        <span className="sep">·</span>
        <span className="muted">{bundle.read_only.bundle_role}</span>
        <span className="sep">·</span>
        <code>{bundle.bundle_schema_version}</code>
        <span className="badge badge--ok">
          writes_back_to_ir = {String(bundle.read_only.writes_back_to_ir)}
        </span>
        <span className="muted">
          Generator {bundle.generator.name} {bundle.generator.version}
        </span>
        <details className="readonly-banner__details">
          <summary>Constraint text ({statements.length})</summary>
          <ul className="readonly-banner__list">
            {statements.map((statement) => (
              <li key={statement}>{statement}</li>
            ))}
          </ul>
        </details>
      </div>
    </section>
  );
}
