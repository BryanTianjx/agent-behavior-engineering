# Generic 自定义 Agent Runtime 能力对照表（ABE-TD-005）

对应任务：ABE-TD-005 第三方 Runtime 兼容性边界
风险等级：P0
依赖：—
基线：main @ 70a5b8e

## 说明

`integrations/generic/` 是通用接入模板，不是某个具体产品的接入契约。模板本身不含接入实现，所有能力状态默认为 `unknown`，由接入方逐项填实。缺证据的项保持 `unknown`，**不得**把模板默认值当成“已支持”。

## 对照表

| Contract Feature | 状态 | 判定依据 | 执行证据（Generic 侧） |
|---|---|---|---|
| `state_machine` | 未知 | 模板默认；接入方需自评并填实 | 无（模板） |
| `action_authorization` | 未知 | 模板默认；接入方需自评并填实 | 无（模板） |
| `capability_check` | 未知 | 模板默认；接入方需自评并填实 | 无（模板） |
| `retry_timeout_policies` | 未知 | 模板默认；接入方需自评并填实 | 无（模板） |
| `evidence_requirements` | 未知 | 模板默认；接入方需自评并填实 | 无（模板） |
| `prohibited_behaviors` | 未知 | 模板默认；接入方需自评并填实 | 无（模板） |
| `ir_traceability` | 未知 | 模板默认；接入方需自评并填实 | 无（模板） |
| `contract_integrity` | 未知 | 模板默认；接入方需自评并填实 | 无（模板） |
| `evidence_integrity` | 未知 | 模板默认；接入方需自评并填实 | 无（模板） |
| `trust_ceiling` | 未知 | 模板默认；接入方需自评并填实 | 无（模板） |

## 统计

- `enforced`：0 项
- `conditional`：0 项
- `native-unbound`：0 项
- `not-enforced`：0 项
- `unknown`：10 项（全部）

`enforced_features = []`，其余全部列入 `declared_unenforced_features`，与 `integrations/generic/capability-declaration.md` 一致。

## 复跑

```bash
cargo test -p abe-conformance --test integration_examples -- --nocapture
sha256sum integrations/generic/payload/*.json
```

## 变更记录

| 版本 | 日期 | 变更 | 依据 |
|---|---|---|---|
| R1.0 | 2026-12-26 | 建立 Generic 能力对照表；全部 10 项标未知（模板默认） | `integrations/generic/README.md`；模板未含接入实现 |
