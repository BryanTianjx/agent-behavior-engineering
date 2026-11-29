/**
 * 只读 bundle 的加载与校验。
 *
 * 三条硬约束在这里被**执行**，而不是写在注释里：
 * 1. 契约版本必须存在且受支持 —— 缺失即拒绝加载，不静默降级（ADR-012 决策 9）；
 * 2. `read_only.writes_back_to_ir` 必须为 `false` —— 否则拒绝加载（决策 3）；
 * 3. 每个视图节点必须携带追溯锚点 `node_id`（决策 8）；缺失则拒绝加载。
 *
 * 校验失败一律抛错，由 UI 显式展示原因。工作台**不会**退回到「猜一份模型状态」。
 */

import type { WorkspaceBundle } from './types';

/** 本工作台支持的契约版本。 */
export const SUPPORTED_BUNDLE_SCHEMA_VERSION = 'abe-workspace-bundle/v0.1';

/** bundle 校验失败。 */
export class BundleRejected extends Error {
  readonly reason: string;

  constructor(reason: string) {
    super(reason);
    this.name = 'BundleRejected';
    this.reason = reason;
  }
}

function fail(reason: string): never {
  throw new BundleRejected(reason);
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/**
 * 校验并返回 bundle。
 *
 * @param raw 已解析的 JSON（未解析的文本请先用 {@link parseBundleText}）。
 */
export function parseBundle(raw: unknown): WorkspaceBundle {
  if (!isRecord(raw)) fail('bundle 不是 JSON 对象');

  const version = raw['bundle_schema_version'];
  if (typeof version !== 'string' || version.length === 0) {
    // 决策 9：无版本字段的 bundle 必须被拒绝，不得静默降级
    fail('bundle 缺少 bundle_schema_version，拒绝加载（ABE-ADR-012 决策 9）');
  }
  if (version !== SUPPORTED_BUNDLE_SCHEMA_VERSION) {
    fail(
      `bundle 契约版本 \`${version}\` 不受支持（本工作台只读 ${SUPPORTED_BUNDLE_SCHEMA_VERSION}）`,
    );
  }

  const readOnly = raw['read_only'];
  if (!isRecord(readOnly)) fail('bundle 缺少 read_only 契约声明');
  if (readOnly['writes_back_to_ir'] !== false) {
    // 决策 3：只读工作台不接受任何「可写回」的 bundle
    fail('bundle 声明了写回 Canonical IR 的通道（writes_back_to_ir != false），拒绝加载');
  }

  const models = raw['models'];
  if (!Array.isArray(models) || models.length === 0) {
    fail('bundle 不含任何模型；工作台没有其它事实来源可用');
  }

  const bundle = raw as unknown as WorkspaceBundle;
  for (const model of bundle.models) {
    if (!isRecord(model) || !Array.isArray(model.views)) {
      fail('bundle 中的模型结构非法（缺少 views）');
    }
    for (const view of model.views) {
      const nodes = view.artifact?.nodes;
      if (!Array.isArray(nodes)) fail(`视图 \`${view.view}\` 缺少节点列表`);
      for (const node of nodes) {
        if (typeof node.node_id !== 'string' || node.node_id.length === 0) {
          fail(`视图 \`${view.view}\` 存在缺失 node_id 的节点（决策 8：追溯锚点不得被重编或丢弃）`);
        }
      }
    }
  }

  return bundle;
}

/** 解析 bundle 文本。 */
export function parseBundleText(text: string): WorkspaceBundle {
  let raw: unknown;
  try {
    raw = JSON.parse(text);
  } catch (error) {
    fail(`bundle 不是合法 JSON：${(error as Error).message}`);
  }
  return parseBundle(raw);
}

/** 覆盖率百分比（保留一位小数）；分母为 0 时返回 `null`（不伪造 0%）。 */
export function coveragePercent(
  covered: number,
  total: number,
): number | null {
  if (total <= 0) return null;
  return Math.round((covered / total) * 1000) / 10;
}
