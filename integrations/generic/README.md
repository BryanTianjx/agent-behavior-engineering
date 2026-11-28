# generic — 自定义 Agent Runtime 接入模板

本目录是**通用接入模板**：任何自研 Agent Runtime 接入 ABE 时，从这五个文件抄起，
把 `<my-runtime>` / `my-*` 换成自己的标识即可。它不是某个具体产品的接入契约，
因此所有能力状态默认为 `unknown` —— 由接入方逐项填实。

- 事件样例：`events.example.json`（合法轨迹，可直接跑符合性检查）
- 证据样例：`evidence.example.json`（载荷在 `payload/`）
- 机器可读的特性声明：`capability-declaration.md`

> **模板本身不含接入实现，也不代表任何 Runtime 已通过验收。**
> 未填实的格子必须保留 `unknown`；把模板的默认值当成"已支持"就是伪装。

## 1. 接入七步（顺序不可跳）

1. **定义执行标识**：一次业务执行 = 一个 `execution_id`；一次重试 = 新的 `attempt_id`。
   进去重键的是 `event_id` / `evidence_id`，二者必须幂等（重复提交不得重复计数，POC-012）。
2. **对齐状态名**：`allowed_states` 的 `state_id` 原样使用，不要另起名字。
   状态别名会让 `is_transition_allowed` 直接判违规。
3. **埋事件点**：六类事件（见 §2）在**产生的那一刻**写 `observed_at`，不要事后补。
4. **产证据**：每条证据都要有载荷字节 + `integrity_digest`（载荷的 SHA-256），
   否则完整性无法重算，只能得 `PARTIAL`。
5. **算信任等级**：只允许调用 `TrustPolicy::evaluate` 的结果，禁止手写更高等级。
6. **声明能力**：填 `capability-declaration.md`，只写**真的强制了**的项。
7. **跑验收**：`cargo test -p abe-conformance --test integration_examples` +
   自己的一条负向用例（违规动作必须被拒绝，POC-006/007）。

## 2. 事件模型

| 语义 | `kind` | 必备字段 | 说明 |
| --- | --- | --- | --- |
| 状态变化 | `state_transition` | `source_state`、`target_state` | 源状态必须是轨迹中"已到达"的状态，否则 `ABE-CONF-014` |
| 动作派发 | `action_dispatched` | `action_id`（工具调用还需 `tool_call_id`） | 动作必须在 `allowed_actions` 内 |
| 动作被拒 | `action_rejected` | `action_id` 或状态引用；原因写入 `behavior_element_refs` | 拒绝事件是最有价值的负向证据 |
| 工具调用 | `tool_call` | `tool_call_id`、`action_id` | `tool_call_id` 稳定且不复用（I3） |
| 证据产出 | `evidence_produced` | `behavior_element_refs` 指向证据 | 让证据与轨迹可交叉定位 |
| 执行完成 | `execution_completed` | 引用指向终态 | **不等于**业务完成（I5） |

公共约束：

- 所有标识是 `StableId`：非空、≤200 字符、字符集 `[A-Za-z0-9._:-]`。
  推荐 `namespace:local` 写法（`exec:run-1`、`tc:run-1/1`）。
- `observed_at` 为可解析的 RFC 3339 UTC；同一 `execution_id` 内必须单调不减。
- `behavior_element_refs` 不得为空；内容用 `state:<id>` / `action:<id>` / `evidence:<id>` 形式，
  与 IR 的 `element_id` 对齐。

## 3. 可观测性能力（接入方自评表）

| 能力 | 你的 Runtime 是否能提供 | 采集方式 | 若为否的后果 |
| --- | --- | --- | --- |
| 状态变化的权威来源 | ☐ 是 ☐ 否 | | 轨迹靠推断 → 完整性不可自证 |
| 工具调用的稳定标识 | ☐ 是 ☐ 否 | | 证据无法与调用配对 → `PARTIAL` |
| 工具返回值原文字节 | ☐ 是 ☐ 否 | | `integrity_digest` 无法重算 → `PARTIAL` |
| 拒绝/异常事件 | ☐ 是 ☐ 否 | | 负向行为不可观测，POC-009 无法判定 |
| 单调时钟 | ☐ 是 ☐ 否 | | 乱序/时钟偏差 → `ABE-CONF-013/015` |
| 重试的可区分性 | ☐ 是 ☐ 否 | | 重试被并进同一轨迹 |

## 4. 证据来源

| 证据 | `evidence_type` | `producer` / `producer_kind` | 策略上界 | `source_ref` 约定 |
| --- | --- | --- | --- | --- |
| 运行时观测 | `runtime_observation` | `my-runtime` / `runtime` | `runtime_observed` | `runtime://<execution_id>/observation` |
| 工具产物 | `tool_result` | `my-tool` / `tool` | `self_reported` | `tool://<tool_call_id>` |
| Agent 自述 | `agent_self_report` | `my-agent` / `agent` | `self_reported` | `agent://<execution_id>/final-message` |

- 上界来自 `abe_evidence::TrustPolicy::max_assertable`（`crates/abe-evidence/src/trust.rs`）：
  `agent` → `self_reported`，`runtime` → `runtime_observed`，`tool` → `self_reported`，
  `external_system` / `test_harness` → `externally_confirmed`，`human` → `human_authorized`，
  `verification_status = failed` → `unverified`。
- 想拿 `externally_confirmed` 只有两条路：外部系统自己产出（`producer_kind = external_system`），
  或工具**转呈**外部确认（`evidence_type = external_confirmation`）。
- 证据要求按 `evidence_type` + `producer_kind` + `source` + `trust_level` 四维绑定；
  `producer` 必须与契约 `evidence_requirements[].source` 一致。

## capability-declaration

机器可读声明见 [`capability-declaration.md`](./capability-declaration.md)（模板，默认全 `unknown`）。
填写规则：

| 状态 | 什么时候可以写 |
| --- | --- |
| `enforced` | 你的 Runtime 在派发/转换前**真的拒绝**了违规行为，且有可复跑证据（同时写进 `enforced_features`） |
| `conditional` | 强制发生在 ABE 侧、且只在特定调用路径生效（例如摘要校验只在 `check_with_payloads`） |
| `native-unbound` | 有原生机制可等价强制，但没和契约绑定（**不得**计入 `enforced_features`） |
| `not-enforced` | 明确不强制 |
| `unknown` | 没有证据可判定（**默认值**，缺证据不得升级） |

十条 Contract Feature 的完整清单与语义见
[`../runtime-contract/README.md`](../runtime-contract/README.md) 的 capability-declaration 一节。
`enforced_features` ∪ `declared_unenforced_features` 必须恰好覆盖这十项且不重叠（测试会校验）。

## 6. 已知限制（模板层面）

1. 样例轨迹对应 `examples/tool-agent/generated/tool-agent.contract.json`；换成自己的契约后，
   状态名、动作名、证据要求的 `source` 都要同步改，否则样例只是"能解析"而不再符合。
2. 样例不覆盖：重试、并发、多工具并行、事件乱序、证据伪造。负向面请以
   `fixtures/conformance/` 下的用例为范本自建。
3. 模板不提供采集器、不提供 schema 校验、不提供签名/摘要校验——这些属后续阶段。
4. `prohibited_behaviors` 与 `retry_and_timeout_policies` 在 ABE 侧也没有强制执行点
   （见 `../runtime-contract/README.md`），不要让模板暗示它们已被检查。

## 7. 复跑

```bash
cargo test -p abe-conformance --test integration_examples -- --nocapture
sha256sum integrations/generic/payload/*.json
```
