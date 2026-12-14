import { describe, expect, it } from 'vitest';

import {
  BundleRejected,
  coveragePercent,
  parseBundle,
  parseBundleText,
  SUPPORTED_BUNDLE_SCHEMA_VERSION,
} from './bundle';

/** Build a minimal valid bundle (only the fields required for validation). */
function minimalBundle(overrides: Record<string, unknown> = {}) {
  return {
    bundle_schema_version: SUPPORTED_BUNDLE_SCHEMA_VERSION,
    generator: { name: 'test', version: '0.0.0' },
    read_only: {
      authoritative_source: 'Canonical IR',
      bundle_role: 'read-only derived projection',
      writes_back_to_ir: false,
      statements: ['ABE-ADR-011 Decision 1', 'ABE-VIS-001 §3.2', 'ABE-ADR-012 Decision 3'],
    },
    models: [
      {
        model_id: 'pkg:test',
        label: 'test',
        behavior_version: '0.1.0',
        source_ir_digest: 'a'.repeat(64),
        views: [
          {
            view: 'state',
            artifact: {
              diagram_id: 'diagram:test:state',
              view: 'state',
              backend_id: 'mermaid',
              backend_version: '0.1.0',
              nodes: [{ node_id: 'state:INIT', node_type: 'state', label: 'INIT' }],
              edges: [],
              content: 'stateDiagram-v2\n  [*] --> INIT',
              content_digest: 'b'.repeat(64),
              source_ir_digest: 'c'.repeat(64),
              source_facts_digest: undefined,
              is_derived_view: true,
              is_native_artifact: false,
              known_semantic_losses: ['Mermaid does not represent guards'],
            },
            trace_index: { node_to_element: {}, element_to_nodes: {} },
            projection_coverage: {
              covered_ir_elements: 1,
              model_element_total: 2,
              percent_basis_points: 5000,
              denominator_basis: 'ir_elements',
              counting_scope: 'all_states',
            },
          },
        ],
      },
    ],
    comparisons: [],
    ...overrides,
  };
}

describe('parseBundle', () => {
  it('accepts a bundle conforming to the contract', () => {
    const bundle = parseBundle(minimalBundle());
    expect(bundle.models).toHaveLength(1);
    expect(bundle.read_only.writes_back_to_ir).toBe(false);
  });

  it('rejects a bundle missing bundle_schema_version (Decision 9, no silent downgrade)', () => {
    const raw = minimalBundle();
    delete (raw as Record<string, unknown>)['bundle_schema_version'];
    expect(() => parseBundle(raw)).toThrow(BundleRejected);
    expect(() => parseBundle(raw)).toThrow(/bundle_schema_version/);
  });

  it('rejects an unsupported contract version', () => {
    expect(() => parseBundle(minimalBundle({ bundle_schema_version: 'abe-workspace-bundle/v9.9' }))).toThrow(
      /is unsupported/,
    );
  });

  it('rejects a bundle declaring write-back to IR (Decision 3)', () => {
    const raw = minimalBundle();
    (raw['read_only'] as Record<string, unknown>)['writes_back_to_ir'] = true;
    expect(() => parseBundle(raw)).toThrow(/writes back to Canonical IR/);
  });

  it('rejects a node missing node_id (Decision 8: traceability anchor)', () => {
    const raw = minimalBundle();
    const views = (raw['models'] as Array<{ views: Array<{ artifact: { nodes: unknown[] } }> }>)[0]
      .views;
    views[0].artifact.nodes.push({ node_type: 'state', label: 'NO_ID' });
    expect(() => parseBundle(raw)).toThrow(/node_id/);
  });

  it('rejects an empty model set (the workbench has no other source of truth)', () => {
    expect(() => parseBundle(minimalBundle({ models: [] }))).toThrow(/contains no models/);
  });

  it('rejects a bundle with duplicate node_id within a view (Issue #63)', () => {
    const raw = minimalBundle();
    const views = (raw['models'] as Array<{ views: Array<{ artifact: { nodes: { node_id: string; node_type: string; label: string }[] } }> }>)[0]
      .views;
    views[0].artifact.nodes.push({ ...views[0].artifact.nodes[0] });
    expect(() => parseBundle(raw)).toThrow(/duplicate node_id/);
  });

  it('rejects a bundle with duplicate edge_id within a view (Issue #63)', () => {
    const raw = minimalBundle();
    const views = (raw['models'] as Array<{ views: Array<{ artifact: { edges: unknown[] } }> }>)[0]
      .views;
    views[0].artifact.edges.push({
      edge_id: 'edge-1',
      source: 'state:INIT',
      target: 'state:INIT',
      relation: 'transition',
    });
    views[0].artifact.edges.push({
      edge_id: 'edge-1',
      source: 'state:INIT',
      target: 'state:INIT',
      relation: 'transition',
    });
    expect(() => parseBundle(raw)).toThrow(/duplicate edge_id/);
  });

  it('rejects an edge whose source references a nonexistent node (Issue #63)', () => {
    const raw = minimalBundle();
    const views = (raw['models'] as Array<{ views: Array<{ artifact: { edges: unknown[] } }> }>)[0]
      .views;
    views[0].artifact.edges.push({
      edge_id: 'edge-bad',
      source: 'state:DOES_NOT_EXIST',
      target: 'state:INIT',
      relation: 'transition',
    });
    expect(() => parseBundle(raw)).toThrow(/references a nonexistent node/);
  });

  it('rejects an edge whose target references a nonexistent node (Issue #63)', () => {
    const raw = minimalBundle();
    const views = (raw['models'] as Array<{ views: Array<{ artifact: { edges: unknown[] } }> }>)[0]
      .views;
    views[0].artifact.edges.push({
      edge_id: 'edge-bad',
      source: 'state:INIT',
      target: 'state:DOES_NOT_EXIST',
      relation: 'transition',
    });
    expect(() => parseBundle(raw)).toThrow(/references a nonexistent node/);
  });

  it('rejects trace_index.node_to_element referencing a nonexistent node (Issue #64)', () => {
    const raw = minimalBundle();
    const views = (raw['models'] as Array<{ views: Array<{ trace_index: unknown }> }>)[0].views;
    views[0].trace_index = {
      node_to_element: { 'state:GHOST': 'ir:element:999' },
      element_to_nodes: {},
    };
    expect(() => parseBundle(raw)).toThrow(/references a nonexistent node/);
  });

  it('rejects trace_index.element_to_nodes with element not in node_to_element (Issue #64)', () => {
    const raw = minimalBundle();
    const views = (raw['models'] as Array<{ views: Array<{ trace_index: unknown }> }>)[0].views;
    views[0].trace_index = {
      node_to_element: {},
      element_to_nodes: { 'ir:element:orphan': ['state:INIT'] },
    };
    expect(() => parseBundle(raw)).toThrow(/not present in node_to_element/);
  });

  it('rejects an IR-derived view missing source_ir_digest (Issue #63)', () => {
    const raw = minimalBundle();
    const views = (raw['models'] as Array<{ views: Array<{ artifact: unknown }> }>)[0].views;
    delete (views[0].artifact as Record<string, unknown>)['source_ir_digest'];
    expect(() => parseBundle(raw)).toThrow(/source_ir_digest/);
  });

  it('rejects a view missing known_semantic_losses (Issue #63)', () => {
    const raw = minimalBundle();
    const views = (raw['models'] as Array<{ views: Array<{ artifact: unknown }> }>)[0].views;
    delete (views[0].artifact as Record<string, unknown>)['known_semantic_losses'];
    expect(() => parseBundle(raw)).toThrow(/known_semantic_losses/);
  });

  it('rejects projection_coverage with covered exceeding total (Issue #63)', () => {
    const raw = minimalBundle();
    const views = (raw['models'] as Array<{ views: Array<{ projection_coverage: unknown }> }>)[0]
      .views;
    views[0].projection_coverage = {
      covered_ir_elements: 5,
      model_element_total: 2,
      percent_basis_points: 25000,
      denominator_basis: 'ir_elements',
      counting_scope: 'all_states',
    };
    expect(() => parseBundle(raw)).toThrow(/exceeds/);
  });

  it('accepts a real generated bundle structure (when public/ exists)', async () => {
    const { existsSync, readFileSync } = await import('node:fs');
    const { join } = await import('node:path');
    const path = join(process.cwd(), 'public', 'workspace-bundle.json');
    if (!existsSync(path)) return;
    const bundle = parseBundleText(readFileSync(path, 'utf8'));
    expect(bundle.models.length).toBeGreaterThanOrEqual(2);
    expect(bundle.comparisons.length).toBeGreaterThanOrEqual(1);
    expect(bundle.read_only.writes_back_to_ir).toBe(false);
  });
});

describe('parseBundleText', () => {
  it('gives a clear error for invalid JSON', () => {
    expect(() => parseBundleText('{not json')).toThrow(BundleRejected);
  });
});

describe('coveragePercent', () => {
  it('returns null when the denominator is 0 (no fabricated 0%)', () => {
    expect(coveragePercent(0, 0)).toBeNull();
  });

  it('rounds to one decimal place', () => {
    expect(coveragePercent(1, 3)).toBeCloseTo(33.3, 1);
    expect(coveragePercent(2, 4)).toBe(50);
  });

  it('returns null when the numerator exceeds the denominator (Issue #62)', () => {
    // An impossible ratio must not be displayed as a valid percentage.
    expect(coveragePercent(5, 2)).toBeNull();
  });

  it('returns null for negative or non-finite values (Issue #62)', () => {
    expect(coveragePercent(-1, 10)).toBeNull();
    expect(coveragePercent(1, -10)).toBeNull();
    expect(coveragePercent(Number.NaN, 10)).toBeNull();
    expect(coveragePercent(1, Number.NaN)).toBeNull();
    expect(coveragePercent(Number.POSITIVE_INFINITY, 10)).toBeNull();
    expect(coveragePercent(1, Number.POSITIVE_INFINITY)).toBeNull();
  });
});

describe('runtime artifact kinds (Issue #63)', () => {
  it('accepts the declared runtime artifact kinds', () => {
    for (const kind of ['runtime_trace', 'assurance']) {
      const bundle = parseBundle(
        minimalBundle({
          runtime_artifacts: [
            {
              kind,
              version: 'v0.1',
              source_path: `artifacts/${kind}.json`,
              sha256: 'd'.repeat(64),
              payload: kind === 'runtime_trace' ? [] : { status: 'CONFORMANT' },
              truncated: false,
              redacted: false,
            },
          ],
        }),
      );
      expect(bundle.runtime_artifacts?.[0]?.kind).toBe(kind);
    }
  });

  it('rejects a runtime artifact with an unknown kind (Issue #63)', () => {
    // An unknown kind must be rejected, not guessed: the workbench never interprets
    // an artifact it cannot identify.
    expect(() =>
      parseBundle(
        minimalBundle({
          runtime_artifacts: [
            {
              kind: 'totally_unknown_kind',
              version: 'v0.1',
              source_path: 'artifacts/unknown.json',
              sha256: 'd'.repeat(64),
              payload: { events: [] },
              truncated: false,
              redacted: false,
            },
          ],
        }),
      ),
    ).toThrow(/unknown kind/);
  });

  it('rejects a runtime artifact with a missing kind (Issue #63)', () => {
    expect(() =>
      parseBundle(
        minimalBundle({
          runtime_artifacts: [
            {
              version: 'v0.1',
              source_path: 'artifacts/kindless.json',
              sha256: 'd'.repeat(64),
              payload: {},
              truncated: false,
              redacted: false,
            },
          ],
        }),
      ),
    ).toThrow(/unknown kind/);
  });

  it('rejects runtime_artifacts that is not an array (Issue #63)', () => {
    expect(() =>
      parseBundle(minimalBundle({ runtime_artifacts: { kind: 'runtime_trace' } })),
    ).toThrow(/runtime_artifacts must be an array/);
  });
});

describe('runtime artifact contract v0.1 (Issue #67)', () => {
  const artifact = (overrides: Record<string, unknown>) => ({
    kind: 'runtime_trace',
    version: 'v0.1',
    source_path: 'artifacts/trace.json',
    sha256: 'd'.repeat(64),
    payload: [],
    truncated: false,
    redacted: false,
    ...overrides,
  });

  it('accepts a valid v0.1 runtime trace and assurance artifact', () => {
    const bundle = parseBundle(
      minimalBundle({
        runtime_artifacts: [
          artifact({ payload: [] }),
          artifact({
            kind: 'assurance',
            payload: { status: 'CONFORMANT', evidence_integrity_status: 'VERIFIED' },
          }),
        ],
      }),
    );
    expect(bundle.runtime_artifacts).toHaveLength(2);
  });

  it('rejects an unsupported runtime artifact version', () => {
    expect(() =>
      parseBundle(minimalBundle({ runtime_artifacts: [artifact({ version: 'v0.2' })] })),
    ).toThrow(/unsupported version/);
  });

  it('rejects a runtime_trace payload that is neither an array nor an events object', () => {
    expect(() =>
      parseBundle(
        minimalBundle({
          runtime_artifacts: [artifact({ payload: { nope: true } })],
        }),
      ),
    ).toThrow(/runtime_trace payload/);
  });

  it('rejects duplicate runtime event identity', () => {
    const payload = [
      { event_id: 'tc-1', execution_id: 'exec-1', seq: 0 },
      { event_id: 'tc-1', execution_id: 'exec-1', seq: 1 },
    ];
    expect(() =>
      parseBundle(minimalBundle({ runtime_artifacts: [artifact({ payload })] })),
    ).toThrow(/duplicate runtime event/);
  });

  it('rejects an assurance payload with an unknown status', () => {
    expect(() =>
      parseBundle(
        minimalBundle({
          runtime_artifacts: [artifact({ kind: 'assurance', payload: { status: 'MAYBE' } })],
        }),
      ),
    ).toThrow(/unknown assurance status/);
  });
});
