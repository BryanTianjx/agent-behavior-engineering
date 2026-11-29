import { describe, expect, it } from 'vitest';

import {
  BundleRejected,
  coveragePercent,
  parseBundle,
  parseBundleText,
  SUPPORTED_BUNDLE_SCHEMA_VERSION,
} from './bundle';

/** 构造一个最小合法 bundle（只包含校验所必需的字段）。 */
function minimalBundle(overrides: Record<string, unknown> = {}) {
  return {
    bundle_schema_version: SUPPORTED_BUNDLE_SCHEMA_VERSION,
    generator: { name: 'test', version: '0.0.0' },
    read_only: {
      authoritative_source: 'Canonical IR',
      bundle_role: 'read-only derived projection',
      writes_back_to_ir: false,
      statements: ['ABE-ADR-011 决策 1', 'ABE-VIS-001 §3.2', 'ABE-ADR-012 决策 3'],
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
              nodes: [{ node_id: 'state:INIT', node_type: 'state', label: 'INIT' }],
              edges: [],
            },
            trace_index: { node_to_element: {}, element_to_nodes: {} },
            projection_coverage: {
              covered_ir_elements: 1,
              model_element_total: 2,
              percent_basis_points: 5000,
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
  it('接受符合契约的 bundle', () => {
    const bundle = parseBundle(minimalBundle());
    expect(bundle.models).toHaveLength(1);
    expect(bundle.read_only.writes_back_to_ir).toBe(false);
  });

  it('拒绝缺少 bundle_schema_version 的 bundle（决策 9，不静默降级）', () => {
    const raw = minimalBundle();
    delete (raw as Record<string, unknown>)['bundle_schema_version'];
    expect(() => parseBundle(raw)).toThrow(BundleRejected);
    expect(() => parseBundle(raw)).toThrow(/bundle_schema_version/);
  });

  it('拒绝不受支持的契约版本', () => {
    expect(() => parseBundle(minimalBundle({ bundle_schema_version: 'abe-workspace-bundle/v9.9' }))).toThrow(
      /不受支持/,
    );
  });

  it('拒绝声明写回 IR 的 bundle（决策 3）', () => {
    const raw = minimalBundle();
    (raw['read_only'] as Record<string, unknown>)['writes_back_to_ir'] = true;
    expect(() => parseBundle(raw)).toThrow(/写回 Canonical IR/);
  });

  it('拒绝缺失 node_id 的节点（决策 8：追溯锚点）', () => {
    const raw = minimalBundle();
    const views = (raw['models'] as Array<{ views: Array<{ artifact: { nodes: unknown[] } }> }>)[0]
      .views;
    views[0].artifact.nodes.push({ node_type: 'state', label: 'NO_ID' });
    expect(() => parseBundle(raw)).toThrow(/node_id/);
  });

  it('拒绝空模型集合（工作台没有其它事实来源）', () => {
    expect(() => parseBundle(minimalBundle({ models: [] }))).toThrow(/不含任何模型/);
  });

  it('接受真实生成的 bundle 结构（public/ 存在时）', async () => {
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
  it('对非法 JSON 给出明确错误', () => {
    expect(() => parseBundleText('{not json')).toThrow(BundleRejected);
  });
});

describe('coveragePercent', () => {
  it('分母为 0 时返回 null（不伪造 0%）', () => {
    expect(coveragePercent(0, 0)).toBeNull();
  });

  it('按一位小数四舍五入', () => {
    expect(coveragePercent(1, 3)).toBeCloseTo(33.3, 1);
    expect(coveragePercent(2, 4)).toBe(50);
  });
});
