import { describe, expect, it } from 'vitest';
import { renderToStaticMarkup } from 'react-dom/server';
import { AssuranceExplorer } from './AssuranceExplorer';
import type { AssuranceReport } from '../types';

function makeReport(overrides: Partial<AssuranceReport> = {}): AssuranceReport {
  return {
    status: 'CONFORMANT',
    evidence_integrity_status: 'VERIFIED',
    violations: [],
    diagnostics: [],
    checked_events: 10,
    checked_evidence: 5,
    assurance_note: 'all good',
    ...overrides,
  };
}

describe('Assurance Explorer vertical slice (VIS-R11-011 / Issue #70)', () => {
  it('shows verdict with status, evidence integrity, counts', () => {
    const report = makeReport({
      status: 'NON_CONFORMANT',
      evidence_integrity_status: 'FAILED',
      checked_events: 100,
      checked_evidence: 50,
    });
    const html = renderToStaticMarkup(<AssuranceExplorer report={report} />);
    expect(html).toContain('NON_CONFORMANT');
    expect(html).toContain('FAILED');
    expect(html).toContain('100');
    expect(html).toContain('50');
    expect(html).toContain('<dt>Violations</dt>');
    expect(html).toContain('<dd>0</dd>');
    expect(html).toContain('<dt>Diagnostics</dt>');
    expect(html).toContain('<dd>0</dd>');
  });

  it('renders violations list', () => {
    const report = makeReport({
      violations: [
        {
          kind: 'unauthorized_transition',
          description: 'transition S1 -> S2 not allowed',
          event_id: 'evt-1',
          element_refs: ['state:S1', 'state:S2'],
        },
      ],
    });
    const html = renderToStaticMarkup(<AssuranceExplorer report={report} />);
    expect(html).toContain('<dt>Violations</dt>');
    expect(html).toContain('<dd>1</dd>');
    expect(html).toContain('unauthorized_transition');
    expect(html).toContain('evt-1');
    expect(html).toContain('state:S1');
  });

  it('renders diagnostics with severity and code', () => {
    const report = makeReport({
      diagnostics: [
        {
          code: 'ABE-CONF-021',
          severity: 'error',
          category: 'conformance',
          message: 'action not allowed in state',
          element_refs: ['action:dispatch_read_tool'],
          remediation_hint: 'only dispatch in allowed states',
        },
      ],
    });
    const html = renderToStaticMarkup(<AssuranceExplorer report={report} />);
    expect(html).toContain('<dt>Diagnostics</dt>');
    expect(html).toContain('<dd>1</dd>');
    expect(html).toContain('ABE-CONF-021');
    expect(html).toContain('action not allowed in state');
  });

  it('shows assurance note', () => {
    const report = makeReport({ assurance_note: 'custom note here' });
    const html = renderToStaticMarkup(<AssuranceExplorer report={report} />);
    expect(html).toContain('custom note here');
  });

  it('shows no report message when undefined', () => {
    const html = renderToStaticMarkup(<AssuranceExplorer report={undefined} />);
    expect(html).toContain('No assurance report in the bundle.');
  });

  it('verdict severity classes map correctly', () => {
    const conformant = renderToStaticMarkup(
      <AssuranceExplorer report={makeReport({ status: 'CONFORMANT' })} />,
    );
    expect(conformant).toContain('badge badge--ok');

    const nonConformant = renderToStaticMarkup(
      <AssuranceExplorer report={makeReport({ status: 'NON_CONFORMANT' })} />,
    );
    expect(nonConformant).toContain('badge badge--warn');

    const partial = renderToStaticMarkup(
      <AssuranceExplorer report={makeReport({ status: 'PARTIAL' })} />,
    );
    expect(partial).toContain('badge badge--caution');

    const inconclusive = renderToStaticMarkup(
      <AssuranceExplorer report={makeReport({ status: 'INCONCLUSIVE' })} />,
    );
    expect(inconclusive).toContain('badge badge--caution');

    for (const status of ['TIMEOUT', 'TOOL_ERROR', 'UNKNOWN'] as const) {
      const rendered = renderToStaticMarkup(
        <AssuranceExplorer report={makeReport({ status })} />,
      );
      expect(rendered).toContain('badge badge--warn');
      expect(rendered).not.toContain('badge badge--ok');
    }

    const unknownIntegrity = renderToStaticMarkup(
      <AssuranceExplorer
        report={makeReport({ status: 'PARTIAL', evidence_integrity_status: 'UNKNOWN' })}
      />,
    );
    expect(unknownIntegrity).toContain('badge badge--warn');
    expect(unknownIntegrity).not.toContain('badge badge--ok');
  });

  it('never renders a pass when the report is missing or integrity is unknown', () => {
    const missing = renderToStaticMarkup(<AssuranceExplorer report={undefined} />);
    expect(missing).toContain('No assurance report in the bundle.');
    expect(missing).not.toContain('CONFORMANT');

    const unknownIntegrity = renderToStaticMarkup(
      <AssuranceExplorer
        report={makeReport({ status: 'PARTIAL', evidence_integrity_status: 'UNKNOWN' })}
      />,
    );
    expect(unknownIntegrity).toContain('UNKNOWN');
    expect(unknownIntegrity).toContain('badge badge--warn');
    expect(unknownIntegrity).not.toContain('badge badge--ok');
  });

  it('shows all five coverage dimensions as not evaluated when the report omits them', () => {
    const html = renderToStaticMarkup(<AssuranceExplorer report={makeReport()} />);
    expect(html).toContain('Coverage dimensions');
    for (const dimension of ['Projection', 'Model', 'Requirement', 'Runtime', 'Test']) {
      expect(html).toContain(dimension);
    }
    expect(html).toContain('not evaluated');
    expect(html).not.toContain('PASS');
  });

  it('renders evaluated coverage values when supplied', () => {
    const dimension = { evaluated: true, covered: 8, total: 10, note: null };
    const report = makeReport({
      coverage: {
        projection: dimension,
        model: dimension,
        requirement: dimension,
        runtime: dimension,
        test: dimension,
      },
    });
    const html = renderToStaticMarkup(<AssuranceExplorer report={report} />);
    expect(html).toContain('8 / 10');
    expect(html).toContain('evaluated');
  });

  it('renders diagnostic list row with code and message', () => {
    // SSR renders the diagnostic list; client-side click opens the detail panel.
    const report = makeReport({
      diagnostics: [
        {
          code: 'ABE-EVID-004',
          severity: 'error',
          category: 'evidence',
          message: 'digest mismatch',
          element_refs: ['evidence:ev-1'],
          remediation_hint: 're-collect with correct digest',
        },
      ],
    });
    const html = renderToStaticMarkup(<AssuranceExplorer report={report} />);
    expect(html).toContain('ABE-EVID-004');
    expect(html).toContain('digest mismatch');
  });

  it('renders read-only / offline-inspectable marker', () => {
    const html = renderToStaticMarkup(<AssuranceExplorer report={makeReport()} />);
    expect(html).toContain('Read-only, offline-inspectable');
    expect(html).toContain('Verdict decided by Rust ConformanceEngine');
  });
});
