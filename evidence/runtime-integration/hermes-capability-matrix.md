# Hermes 第三方 Runtime 能力对照表（ABE-TD-005）

对应任务：ABE-TD-005 第三方 Runtime 兼容性边界
风险等级：P0
依赖：ABE-TD-001 / TD-002 / TD-003 / TD-004（均 `TESTED`）
基线：main @ 70a5b8e

## 说明

本表为 Hermes Agent 作为外部 Agent Runtime 时，对 ABE 十项 Contract Feature 的实际强制边界做逐项声明。三态：

- **实测成立**：在真实 Hermes 运行时上已通过录制 fixture / live 路径验证，可引用测试用例。
- **契约声明**：仅在契约层声明，未在运行时侧强制执行，不计入 `enforced_features`。
- **未知**：无证据可判定，**不得**映射为已支持或已强制。

`conditional` 表示强制发生在 ABE 侧消费端、且只在特定调用路径生效；`native-unbound` 表示有原生机制但未与契约绑定，均不计为 `enforced`。

## 对照表

| Contract Feature | 状态 | 判定依据 | 执行证据（Hermes 侧） |
|---|---|---|---|
| `state_machine` | 契约声明 | Hermes 无契约状态机；事件可映射为 `state_transition`，但状态机由适配器推断 | 无运行时强制点；`integrations/hermes/README.md` §3 “契约状态轨迹：低” |
| `action_authorization` | native-unbound | Hermes 危险命令审批系统会拦截需审批的命令，但（a）命令级而非契约级、（b）可被 `--yolo` 整体关闭、（c）未与契约 `allowed_actions` 绑定 → **不计为强制** | `hermes approvals suggest \| test`、`--yolo` 开关；未与 `allowed_actions` 绑定 |
| `capability_check` | 未知 | 存在 egress 凭据注入防火墙、secrets 源，但未核实其能否按契约 `capability_requirements` 逐动作绑定 | 未核实，不填 |
| `retry_timeout_policies` | 契约声明 | 无契约重试/超时执行实现 | `crates/abe-conformance/src/runtime.rs` 无对应分支 |
| `evidence_requirements` | conditional | 仅 ABE 侧 `ConformanceEngine` 判定（未满足 → `PARTIAL`）；Hermes 侧不阻断 | `crates/abe-conformance/src/report.rs` `unmet_evidence` |
| `prohibited_behaviors` | 契约声明 | Hermes 与 ABE 均无运行时禁止项检查 | 双方均无该检查 |
| `ir_traceability` | 契约声明 | Hermes 事件不含 IR 元素引用，需适配器补；空引用 → `PARTIAL` | `crates/abe-cli/src/runtime_hermes.rs` `behavior_element_refs` 始终为空 |
| `contract_integrity` | 契约声明 | Hermes 不读取/校验 Runtime Contract 摘要 | 无 `new_verified` 调用于 Hermes 适配器路径 |
| `evidence_integrity` | conditional | 仅 `ConformanceEngine::check_with_payloads` 重算摘要；`check()` 不重算 | `crates/abe-conformance/src/report.rs` `check_with_payloads` |
| `trust_ceiling` | conditional | 仅 ABE 侧 `ABE-CONF-017` 拦截越级声明；生产者自己不设防 | `crates/abe-evidence/src/trust.rs` `is_trust_escalation` |

## 统计

- `enforced`（实际强制，有可复跑证据）：0 项
- `conditional`（仅 ABE 侧特定路径）：3 项（`evidence_requirements`、`evidence_integrity`、`trust_ceiling`）
- `native-unbound`（有机制未绑定契约）：1 项（`action_authorization`）
- `not-enforced`（明确不强制）：4 项（`state_machine`、`retry_timeout_policies`、`prohibited_behaviors`、`contract_integrity`）
- `unknown`（无证据）：2 项（`capability_check`、`ir_traceability`）

`enforced_features = []`，其余全部列入 `declared_unenforced_features`，与 `integrations/hermes/capability-declaration.md` 一致。

## 复跑

```bash
cargo test -p abe-cli --test hermes_real_runtime -- --nocapture
cargo test -p abe-cli --test hermes_exception_recovery -- --nocapture
cargo test -p abe-conformance --test integration_examples -- --nocapture
sha256sum integrations/hermes/payload/*.json
```

## 变更记录

| 版本 | 日期 | 变更 | 依据 |
|---|---|---|---|
| R1.0 | 2026-12-26 | 建立 Hermes 能力对照表；全部 10 项非 enforced；`action_authorization` 标注 native-unbound | `integrations/hermes/README.md`；TD-001~TD-004 实测结果 |
