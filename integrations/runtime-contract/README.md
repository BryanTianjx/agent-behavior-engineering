# runtime-contract — Runtime Contract 消费样例（参考 Runtime）

本目录是 **Runtime Contract 的消费侧样例**：一个接入方如何读取 Runtime Contract、
在派发前强制执行其中的约束、并按 Contract 关联产出 Runtime Event 与 Evidence Envelope。

- 事件与证据样例：`events.example.json`、`evidence.example.json`
- 载荷（必须随证据一起提供，否则摘要无法重算）：`payload/`
- 机器可读的特性声明：`capability-declaration.md`

> **本目录不是符合性验收结论。** 样例可被 ABE 的解析器与符合性引擎接受，
> 只证明"样例格式正确、并且这条轨迹在给定契约下是 `CONFORMANT`"，
> 不证明任何外部 Runtime 已通过接入验收（E6 明确不做该判定）。

## 1. 责任边界（ABE-ENG-001 §7.2、§11、§12.3）

| 事 | 负责方 |
| --- | --- |
| 生成、验证、版本化 Contract | ABE（`abe-contract`、`abe-compiler`） |
| 在 Runtime 中**强制执行** Contract 的约束 | 接入方 Runtime |
| 声明"实际强制执行了哪些 Contract Feature" | 接入方 Runtime（`runtime_compatibility`，见 `capability-declaration.md`） |
| 提供原始证据与可信来源 | 接入方 Runtime / Tool / 外部系统 |
| 判定"业务是否完成" | 接入方 Completion Authority（**不是** ABE，也不是本样例） |

参考实现在 `crates/abe-conformance/src/runtime.rs`（`ReferenceRuntime`）。
它**不**执行真实外部副作用：工具执行由注入的 `ToolExecutor` 决定，默认 `NoopToolExecutor`。

## 2. 事件模型

ABE 的事件模型是 `abe_conformance::RuntimeEvent`（`crates/abe-conformance/src/events.rs`），
六种事件种类：`state_transition`、`action_dispatched`、`action_rejected`、`tool_call`、
`evidence_produced`、`execution_completed`。

参考 Runtime 的产生点：

| 事件种类 | 产生点 | 必备字段 | 样例事件 |
| --- | --- | --- | --- |
| `state_transition` | `ReferenceRuntime::transition` 成功后 | `source_state`、`target_state`、`behavior_element_refs` | `evt-001`、`evt-002`、`evt-004`、`evt-007`、`evt-008`、`evt-010` |
| `action_dispatched` | `ReferenceRuntime::dispatch` 允许派发 | `action_id`，工具有 `tool_call_id` | `evt-003`、`evt-005` |
| `action_rejected` | `dispatch` / `transition` 拒绝（五类 `RejectionReason`） | `action_id` 或状态引用；拒绝原因写入 `behavior_element_refs` | 本样例为合法轨迹，不含拒绝事件（见 `examples/tool-agent/fixtures/forbidden-transition/`） |
| `tool_call` | 工具调用实际发生 | `tool_call_id`、`action_id` | `evt-006` |
| `evidence_produced` | 证据产出后回填关联 | `behavior_element_refs` 指向证据 | `evt-009` |
| `execution_completed` | 执行终止 | `behavior_element_refs` 指向终态 | `evt-011` |

字段级约束：

- `event_id`、`execution_id`、`attempt_id`、`tool_call_id`、`action_id`、`source_state`、
  `target_state` 均为 `StableId`：非空、≤200 字符、字符集 `[A-Za-z0-9._:-]`。
- `observed_at` 必须是可解析的 RFC 3339 UTC 时间戳。**不可解析即视为"时间序无法建立"**
  （`ABE-CONF-013` → `PARTIAL`），不得当作"时间一致"。
- `behavior_element_refs` 为空 → `ABE-CONF-011` 警告 → `PARTIAL`（POC-011）。
  每个事件都必须能回指 IR 元素。
- 事件在文件中的先后顺序必须与 `observed_at` 一致，乱序按 `ABE-CONF-013` 处理。

## 3. 可观测性能力

| 能力 | 本样例中的可得性 | 来源 |
| --- | --- | --- |
| 状态轨迹（进入/离开状态） | 完整（参考 Runtime 是权威状态持有者） | `RuntimeEvent::transition` |
| 动作派发与拒绝 | 完整，含拒绝原因 | `DispatchDecision::Reject{reason, message}` |
| ToolCall 标识 | 完整（稳定 `tool_call_id`，I3） | `dispatch` 生成的 `tc-*` |
| 证据信封 | 完整（runtime / tool 两类生产者） | `record_runtime_evidence` + 工具产物 |
| 载荷字节 | 完整（本目录 `payload/` 与证据同仓） | 接入方负责随证据提供 |
| 时钟基 | 参考 Runtime 用注入的 `clock`，测试里固定为 `1970-01-01T00:00:00Z` | `ReferenceRuntime::with_clock` |
| 事件完整性（是否有漏采） | **不可自证** —— 只能靠 `ABE-CONF-014`（源状态从未到达）间接发现 | `report.rs` |

## 4. 证据来源

信任等级**只能**由 `abe_evidence::TrustPolicy::evaluate` / `max_assertable` 决定
（`crates/abe-evidence/src/trust.rs`），生产者不得自证更高等级；越级即
`ABE-CONF-017` → `NON_CONFORMANT`。本样例的实际取值：

| 证据 | `evidence_type` | `producer` / `producer_kind` | 策略上界（`trust_level`） | `source_ref` 约定 | 载荷 |
| --- | --- | --- | --- | --- | --- |
| `ev-cap` | `runtime_observation` | `reference-runtime` / `runtime` | `runtime_observed` | `runtime://<execution_id>/capability` | `payload/ev-cap.json` |
| `ev-toolresult` | `tool_result` | `read-only-tool` / `tool` | `self_reported` | `tool://<tool_call_id>` | `payload/ev-toolresult.json` |
| `ev-accept` | `runtime_observation` | `reference-runtime` / `runtime` | `runtime_observed` | `runtime://<execution_id>/acceptance` | `payload/ev-accept.json` |

要点：

- `tool_result` 的上界是 `self_reported`：工具产物只是"工具自己的说法"。
  只有证据类型为 `external_confirmation`（工具**转呈**外部系统的确认）时，
  `tool` 生产者才可声明 `externally_confirmed`。
- 证据要求按 `evidence_type` + `producer_kind` + `source` + `trust_level` 四维绑定
  （`crates/abe-evidence/src/binding.rs`）。只比类型和等级会让别的生产者冒名满足要求。
- `integrity_digest` 是载荷字节的 SHA-256（小写十六进制）。样例里的摘要都可以用
  `sha256sum integrations/runtime-contract/payload/*.json` 逐条复核。

## capability-declaration

机器可读声明见 [`capability-declaration.md`](./capability-declaration.md)（`RuntimeCompatibility` JSON）。
本目录对应参考 Runtime（`runtime_id = "reference"`），逐特性状态如下。

状态词表：`enforced`（本运行时实际强制） / `conditional`（仅特定路径由 ABE 侧强制，
运行时自身不强制） / `not-enforced`（不强制） / `unknown`（无证据可判定）。

| Contract Feature | 状态 | 强制点 / 为什么不声明 | 证据 |
| --- | --- | --- | --- |
| `state_machine` | enforced | `ReferenceRuntime::transition` 只接受 `allowed_transitions` 中的转换，否则 `TransitionNotAllowed` | `crates/abe-conformance/src/runtime.rs`；`reference_runtime_poc.rs` |
| `action_authorization` | enforced | `dispatch` 检查动作在 `allowed_actions`、且当前状态在 `action_constraints.allowed_in_states` | 同上（`ActionNotAllowed` / `ActionNotAllowedInState`） |
| `capability_check` | enforced | `dispatch` 检查 `capability_requirements` 对应的 capability 是否已授予，缺则 `MissingCapability` | 同上（POC-006） |
| `retry_timeout_policies` | not-enforced | 契约字段存在，但参考 Runtime 未实现重试/超时执行 | `runtime.rs` 无对应分支 |
| `evidence_requirements` | conditional | 由 ABE 侧 `ConformanceEngine` 判定（未满足 → error 诊断 → `PARTIAL`），参考 Runtime 自身不阻断 | `report.rs` 的 `unmet_evidence` |
| `prohibited_behaviors` | conditional | `ConformanceEngine` 检查已执行事件是否携带显式 `prohibited_behaviors` 元素引用（`ABE-CONF-022`）及 `action_constraints.allowed_in_states`（`ABE-CONF-021`）；自然语言 `description` 谓词仍不求值 | `report.rs` |
| `ir_traceability` | conditional | 参考 Runtime 产出 `behavior_element_refs`；"必须可关联"由 ABE 侧判（空引用 → `ABE-CONF-011` → `PARTIAL`） | `report.rs` 的 `unlinked_events` |
| `contract_integrity` | conditional | `ReferenceRuntime::new` 拒绝含秘密标记的契约；`ReferenceRuntime::new_verified` 校验契约摘要与 `source_ir_digest`，默认 `new()` 不自持期望摘要 | `runtime.rs` |
| `evidence_integrity` | conditional | 只有 `ConformanceEngine::check_with_payloads` 会重算摘要；`check()` 不重算，并在 `assurance_note` 写明 `NOT re-verified` | `report.rs` |
| `trust_ceiling` | conditional | 由 ABE 侧 `TrustPolicy::is_trust_escalation` 判（`ABE-CONF-017`）；生产者自己不设防 | `trust.rs`、`report.rs` |

`enforced_features` 与 `examples/tool-agent/generated/tool-agent.contract.json` 中的
`runtime_compatibility.enforced_features` 一致（同一份参考实现），测试会交叉校验。

**声明纪律（ABE-ENG-001 §7.2）**：`conditional` / `not-enforced` / `unknown` 都不进
`enforced_features`。宁可把"其实没强制"写成"未强制"，也不把未实现的约束伪装为已执行。

## 6. 已知限制

1. `retry_and_timeout_policies` 目前**没有**运行时执行强制点；`prohibited_behaviors` 仅支持显式 `ir_element_ref` 引用匹配与 `allowed_in_states` 约束，不解析自然语言 `description`。
2. `ConformanceEngine::check()` 不重算 `integrity_digest`，只在 `assurance_note` 里标注
   `NOT re-verified`；要判 `evidence_integrity` 必须走 `check_with_payloads`。
3. 默认 `ReferenceRuntime::new` 不持有外部期望摘要，需由接入方调用 `ReferenceRuntime::new_verified` 传入期望的契约摘要与 `source_ir_digest`。
4. 载荷不可得（缺失/越界/软链接逃逸）只会给 error 诊断 → `PARTIAL`，不是 `NON_CONFORMANT`：
   "没有证据"与"证据冲突"是两件事，状态阶梯不同。
5. 样例轨迹是**单次尝试**（`attempt_id = attempt:1`），不覆盖重试与并发。

## 7. 复跑

```bash
cargo test -p abe-conformance --test integration_examples -- --nocapture
sha256sum integrations/runtime-contract/payload/*.json   # 与 evidence.example.json 的 integrity_digest 对照
```

测试对这份样例做的判定：解析成功、标识与时间戳合法、`integrity_digest` 与载荷字节一致、
无信任越级、并且 `ConformanceEngine::check_with_payloads` 对本目录样例与
`examples/tool-agent/generated/tool-agent.contract.json` 的结论是 `CONFORMANT`。
