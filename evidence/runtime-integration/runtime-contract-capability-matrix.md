# 参考 Runtime（runtime-contract）能力对照表（ABE-TD-005）

对应任务：ABE-TD-005 第三方 Runtime 兼容性边界
风险等级：P0
依赖：—
基线：main @ 70a5b8e

## 说明

`integrations/runtime-contract/` 是参考 Runtime（`crates/abe-conformance/src/runtime.rs`，`runtime_id = "reference"`）的消费样例。它是本仓库内唯一有真实运行时强制点的目录，3 项特性标注为“实测成立”，其余为“契约声明”或“conditional”。

## 对照表

| Contract Feature | 状态 | 判定依据 | 执行证据（参考 Runtime 侧） |
|---|---|---|---|
| `state_machine` | 实测成立 | `ReferenceRuntime::transition` 只接受 `allowed_transitions` 中的转换，否则 `TransitionNotAllowed` | `crates/abe-conformance/src/runtime.rs`；`tests/reference_runtime_poc.rs` |
| `action_authorization` | 实测成立 | `dispatch` 检查动作在 `allowed_actions`、且当前状态在 `action_constraints.allowed_in_states` | `crates/abe-conformance/src/runtime.rs`（`ActionNotAllowed` / `ActionNotAllowedInState`）；`tests/reference_runtime_poc.rs` |
| `capability_check` | 实测成立 | `dispatch` 检查 `capability_requirements` 对应的 capability 是否已授予，缺则 `MissingCapability`（POC-006） | `crates/abe-conformance/src/runtime.rs`；`tests/reference_runtime_poc.rs` |
| `retry_timeout_policies` | 契约声明 | 契约字段存在，但参考 Runtime 未实现重试/超时执行 | `runtime.rs` 无对应分支 |
| `evidence_requirements` | conditional | 由 ABE 侧 `ConformanceEngine` 判定（未满足 → error 诊断 → `PARTIAL`）；参考 Runtime 自身不阻断 | `report.rs` `unmet_evidence` |
| `prohibited_behaviors` | conditional | `ConformanceEngine` 检查已执行事件是否携带显式 `prohibited_behaviors` 元素引用（`ABE-CONF-022`）及 `action_constraints.allowed_in_states`（`ABE-CONF-021`）；自然语言 `description` 谓词仍不求值 | `report.rs` |
| `ir_traceability` | conditional | 参考 Runtime 产出 `behavior_element_refs`；“必须可关联”由 ABE 侧判（空引用 → `ABE-CONF-011` → `PARTIAL`） | `report.rs` `unlinked_events` |
| `contract_integrity` | conditional | `ReferenceRuntime::new` 拒绝含秘密标记的契约；`new_verified` 校验契约摘要与 `source_ir_digest`；默认 `new()` 不自持期望摘要 | `runtime.rs` |
| `evidence_integrity` | conditional | 只有 `ConformanceEngine::check_with_payloads` 会重算摘要；`check()` 不重算，并在 `assurance_note` 写明 `NOT re-verified` | `report.rs` |
| `trust_ceiling` | conditional | 由 ABE 侧 `TrustPolicy::is_trust_escalation` 判（`ABE-CONF-017`）；生产者自己不设防 | `trust.rs`、`report.rs` |

## 统计

- `enforced`（实测成立）：3 项（`state_machine`、`action_authorization`、`capability_check`）
- `conditional`：6 项（`evidence_requirements`、`prohibited_behaviors`、`ir_traceability`、`contract_integrity`、`evidence_integrity`、`trust_ceiling`）
- `not-enforced` / 契约声明：1 项（`retry_timeout_policies`）
- `unknown`：0 项

与 `integrations/runtime-contract/capability-declaration.md` 一致：`enforced_features = [state_machine, action_authorization, capability_check]`，其余 7 项在 `declared_unenforced_features`。

## 复跑

```bash
cargo test -p abe-conformance --test integration_examples -- --nocapture
sha256sum integrations/runtime-contract/payload/*.json
```

## 变更记录

| 版本 | 日期 | 变更 | 依据 |
|---|---|---|---|
| R1.0 | 2026-12-26 | 建立参考 Runtime 能力对照表；3 项实测成立，7 项 conditional/契约声明 | `integrations/runtime-contract/README.md` §capability-declaration |
