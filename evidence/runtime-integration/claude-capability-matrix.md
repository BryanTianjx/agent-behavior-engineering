# Claude Code 第三方 Runtime 能力对照表（ABE-TD-005）

对应任务：ABE-TD-005 第三方 Runtime 兼容性边界
风险等级：P0
依赖：ABE-TD-001 / TD-002 / TD-003 / TD-004（均 `TESTED`）
基线：main @ 70a5b8e

## 说明

Claude Code 侧**不含接入实现代码**（`integrations/claude/` 只有契约与样例），未安装 claude CLI。全部 10 项特性标注为“契约声明”或“未知”，不得映射为已强制。

## 对照表

| Contract Feature | 状态 | 判定依据 | 执行证据（Claude Code 侧） |
|---|---|---|---|
| `state_machine` | 契约声明 | Claude Code 无契约状态机；`state_transition` 只能由适配器从消息序列推断 | 无运行时强制点；`integrations/claude/README.md` §3 “契约状态轨迹：低” |
| `action_authorization` | 未知 | 存在工具级权限规则（allow/deny/ask），但本卡未核实其行为，也未与契约 `allowed_actions` 绑定 | 未核实，不填 |
| `capability_check` | 未知 | 权限作用域不等于契约 `capability_requirements`；未核实 | 未核实，不填 |
| `retry_timeout_policies` | 契约声明 | 无契约重试/超时执行实现 | 无运行时强制点 |
| `evidence_requirements` | conditional | 仅 ABE 侧 `ConformanceEngine` 判定 | `crates/abe-conformance/src/report.rs` `unmet_evidence` |
| `prohibited_behaviors` | 契约声明 | Claude Code 与 ABE 均无运行时禁止项检查 | 无运行时强制点 |
| `ir_traceability` | 契约声明 | 消息流无 IR 引用，需适配器补；空引用 → `PARTIAL` | 无运行时强制点 |
| `contract_integrity` | 契约声明 | Claude Code 不读取/校验 Runtime Contract 摘要 | 无运行时强制点 |
| `evidence_integrity` | conditional | 仅 `ConformanceEngine::check_with_payloads` 重算摘要 | `crates/abe-conformance/src/report.rs` `check_with_payloads` |
| `trust_ceiling` | conditional | 仅 ABE 侧 `ABE-CONF-017` 拦截越级声明 | `crates/abe-evidence/src/trust.rs` `is_trust_escalation` |

## 统计

- `enforced`：0 项
- `conditional`：3 项
- `native-unbound`：0 项
- `not-enforced` / 契约声明：5 项
- `unknown`：2 项（`action_authorization`、`capability_check`）

`enforced_features = []`，其余全部列入 `declared_unenforced_features`，与 `integrations/claude/capability-declaration.md` 一致。

## 复跑

```bash
cargo test -p abe-conformance --test integration_examples -- --nocapture
sha256sum integrations/claude/payload/*.json
```

## 变更记录

| 版本 | 日期 | 变更 | 依据 |
|---|---|---|---|
| R1.0 | 2026-12-26 | 建立 Claude Code 能力对照表；全部 10 项非 enforced | `integrations/claude/README.md`；未安装 claude CLI，全部标未知 |
