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
 * 诊断与验证结果展示。
 *
 * `status` / `blocking_count` / 诊断条目全部逐字取自 Rust 侧 `Validator` 结果；
 * UI 不重算、不改写、不把 `UNKNOWN` 之类映射为通过（ADR-012 决策 7 / VIS-001 §3.5）。
 */
export function DiagnosticsView({ model }: { model: WorkspaceModel }) {
  const validation = model.validation;
  const pass = validation.status === 'PASS';

  return (
    <section className="diagnostics">
      <div className="diagnostics__head">
        <div>
          <h2>
            诊断与验证 · <code>{model.label}</code>
          </h2>
          <p className="muted">
            结果由 Rust 侧 `Validator` + Schema 校验产出；工作台只渲染，不参与判定。
          </p>
        </div>
        <span className={`badge badge--large ${pass ? 'badge--ok' : 'badge--fail'}`}>
          {validation.status}
        </span>
      </div>

      <div className="stat-grid">
        <div className="stat">
          <span className="stat__label">阻断级诊断</span>
          <span className="stat__value">{validation.blocking_count}</span>
        </div>
        <div className="stat">
          <span className="stat__label">警告</span>
          <span className="stat__value">{validation.warning_count}</span>
        </div>
        <div className="stat">
          <span className="stat__label">Schema 校验</span>
          <span className="stat__value stat__value--text">{validation.schema_validation}</span>
        </div>
        <div className="stat">
          <span className="stat__label">IR Schema 版本</span>
          <span className="stat__value stat__value--text">{model.ir_schema_version}</span>
        </div>
        <div className="stat">
          <span className="stat__label">行为版本</span>
          <span className="stat__value stat__value--text">{model.behavior_version}</span>
        </div>
      </div>

      <p className="note">
        口径：`PASS` 只表示**模型检查**未发现阻断级诊断，不等于运行时正确
        （ABE-VIS-001 §3.5）。运行时与符合性结论须由 `abe trace` / `abe assurance` /
        `abe conformance` 产出，本工作台不重算。
      </p>

      <h3>IR 模型元素普查（覆盖率分母）</h3>
      <table className="table table--compact">
        <thead>
          <tr>
            <th>元素类</th>
            <th>数量</th>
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
            <td>total（覆盖率分母）</td>
            <td>{model.ir_element_census.total}</td>
          </tr>
        </tbody>
      </table>
      <p className="muted">{model.ir_element_census.basis}</p>

      <h3>结构化诊断</h3>
      {validation.diagnostics.length === 0 ? (
        <p className="muted">Rust 侧未报告任何诊断条目。</p>
      ) : (
        <table className="table">
          <thead>
            <tr>
              <th>代码</th>
              <th>级别</th>
              <th>类别</th>
              <th>消息</th>
              <th>关联元素</th>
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
