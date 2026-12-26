# Codex 第三方 Runtime 能力对照表（ABE-TD-005）

对应任务：ABE-TD-005 第三方 Runtime 兼容性边界
风险等级：P0
依赖：ABE-TD-001 / TD-002 / TD-003 / TD-004（均 `TESTED`）
基线：main @ 70a5b8e

## 说明

Codex 侧**不含接入实现代码**（`integrations/codex/` 只有契约与样例），未安装 codex CLI。全部 10 项特性标注为“契约声明”或“未知”，不得映射为已强制。

## 对照表

| Contract Feature | 状态 | 判定依据 | 执行证据（Codex 侧） |
|---|---|---|---|
| `state_machine` | 契约声明 | Codex 无契约状态概念；`state_transition` 只能由适配器推断 | 无运行时强制点；`integrations/codex/README.md` §3 “契约状态轨迹：低” |
| `action_authorization` | 未知 | Codex 存在审批/沙箱一类策略机制，但本卡未核实其行为，也未与契约 `allowed_actions` 绑定 | 未核实，不填 |
| `capability_check` | 未知 | 沙箱作用域不等于契约 `capability_requirements`；未核实 | 未核实，不填 |
| `retry_timeout_policies` | 契约声明 | 无契约重试/超时执行实现 | 无运行时强制点 |
| `evidence_requirements` | conditional | 仅 ABE 侧 `ConformanceEngine` 判定 | `crates/abe-conformance/src/report.rs` `unmet_evidence` |
| `prohibited_behaviors` | 契约声明 | Codex 无契约禁止项概念 | 无运行时强制点 |
| `ir_traceability` | 契约声明 | Codex 事件不含 IR 元素引用，需适配器补 | 无运行时强制点 |
| `contract_integrity` | 契约声明 | Codex 不读取/校验 Runtime Contract 摘要 | 无运行时强制点 |
| `evidence_integrity` | conditional | 仅 `ConformanceEngine::check_with_payloads` 重算摘要 | `crates/abe-conformance/src/report.rs` `check_with_payloads` |
| `trust_ceiling` | conditional | 仅 ABE 侧 `ABE-CONF-017` 拦截越级声明 | `crates/abe-evidence/src/trust.rs` `is_trust_escalation` |

## Codex 认证事实（保留，不降级）

- `codex login status ⇒ Not logged in`：Codex 侧认证属用户专属步骤，不可由 agent 代办。本表不把此事实降级为“不可用”或“已支持”。

## 统计

- `enforced`：0 项
- `conditional`：3 项
- `native-unbound`：0 项
- `not-enforced` / 契约声明：5 项
- `unknown`：2 项（`action_authorization`、`capability_check`）

`enforced_features = []`，其余全部列入 `declared_unenforced_features`，与 `integrations/codex/capability-declaration.md` 一致。

## 复跑

```bash
cargo test -p abe-conformance --test integration_examples -- --nocapture
sha256sum integrations/codex/payload/*.json
```

## 变更记录

| 版本 | 日期 | 变更 | 依据 |
|---|---|---|---|
| R1.0 | 2026-12-26 | 建立 Codex 能力对照表；全部 10 项非 enforced；保留 `Not logged in` 事实 | `integrations/codex/README.md`；未安装 codex CLI，全部标未知 |
