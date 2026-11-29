import { useMemo } from 'react';

import type { WorkspaceBundle } from '../types';

/**
 * 只读约束横幅。
 *
 * 三条约束直接取自 bundle 的 `read_only.statements`（Rust 侧生成），
 * UI 不自行改写措辞 —— 契约的权威表述只有一份。
 *
 * 约束正文默认折叠：它必须**可见**（判据 3 的文档要求），但不该挤占
 * 图、比较、诊断的工作区高度。徽标行始终显示事实来源与写回状态。
 */
export function ReadOnlyBanner({ bundle }: { bundle: WorkspaceBundle }) {
  const statements = useMemo(
    () => bundle.read_only.statements ?? [],
    [bundle.read_only.statements],
  );

  return (
    <section className="readonly-banner" aria-label="只读约束">
      <div className="readonly-banner__head">
        <span className="badge badge--readonly">只读</span>
        <strong>{bundle.read_only.authoritative_source}</strong>
        <span className="muted">是唯一事实来源</span>
        <span className="sep">·</span>
        <span className="muted">{bundle.read_only.bundle_role}</span>
        <span className="sep">·</span>
        <code>{bundle.bundle_schema_version}</code>
        <span className="badge badge--ok">
          writes_back_to_ir = {String(bundle.read_only.writes_back_to_ir)}
        </span>
        <span className="muted">
          生成器 {bundle.generator.name} {bundle.generator.version}
        </span>
        <details className="readonly-banner__details">
          <summary>约束原文（{statements.length}）</summary>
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
