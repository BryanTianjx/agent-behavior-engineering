# claude — Claude Code 接入契约

本目录是 **Claude Code** 作为外部 Agent Runtime 的接入契约样例：事件模型映射、
可观测性能力、证据来源，以及**它实际强制执行的 Contract Feature 清单**。

- 事件样例：`events.example.json`
- 证据样例：`evidence.example.json`（载荷在 `payload/`）
- 机器可读的特性声明：`capability-declaration.md`

> **本目录不含接入实现代码（E6 范围外），也不宣称 Claude Code 已通过符合性验收。**
> 本卡**未**安装 claude CLI，涉及该 Runtime 具体行为的地方一律标注"待适配器核实"；
> 未核实的能力按 `unknown` 处理，**不映射为已强制**。

## 1. 责任边界

| 事 | 负责方 |
| --- | --- |
| 产出 Runtime Event / Evidence Envelope | 接入适配器（消息流 / hook 采集） |
| 在派发前强制执行 Contract 约束 | 适配器；Claude Code 侧权限规则只做工具级拦截 |
| 声明实际强制的 Contract Feature | 本目录 `capability-declaration.md` |
| 判定业务完成 | 接入方 Completion Authority |

## 2. 事件模型

Claude Code 的执行语义是"消息（assistant / user）→ 内容块（含 `tool_use` / `tool_result`）"，
配合权限决策（allow / deny / ask）与 hook 回调。ABE 需要"执行 → 尝试 → 工具调用"三级标识。

| 外部语义（适配器需按锁定版本映射） | → `RuntimeEventKind` | 必备字段 | 样例 |
| --- | --- | --- | --- |
| 契约状态发生变化 | `state_transition` | `source_state`、`target_state`、`behavior_element_refs` | `evt-claude-001/002/004/007/009/010` |
| 内容块 `tool_use` 被派发 | `action_dispatched` + `tool_call` | `action_id`；`tool_call_id` 建议直接采用 `tool_use.id` | `evt-claude-005/006` |
| 内容块 `tool_result` 回填 | `evidence_produced` | 引用指向证据 | `evt-claude-008` |
| 权限决策为 deny / 调用失败 | `action_rejected` | 拒绝原因写入 `behavior_element_refs` | 本样例为合法轨迹，不含拒绝事件 |
| 会话/执行结束 | `execution_completed` | 引用指向终态 | `evt-claude-011` |

要点：

- `tool_use.id` 天然稳定且与 `tool_result` 一一对应，是理想的 `tool_call_id` 来源
  （I3「每次派发都有稳定 tool_call_id」）。**但必须核实**同一会话内不重用。
- 文本/思考块不产生事件；只有状态、动作、工具、证据、完成五类语义才映射。
- `observed_at` 由适配器写入，必须是可解析的 RFC 3339 UTC。

## 3. 可观测性能力

| 能力 | 可得性 | 采集方式 | 缺口 |
| --- | --- | --- | --- |
| 工具调用/结果配对 | 高 | 消息流里的 `tool_use` / `tool_result` 内容块 | 需要按 `tool_use.id` 做配对，缺一条即证据不完整 |
| 权限决策 | 中 | 权限规则（allow/deny/ask）命中结果；hook 回调 | 决策可能只体现为"没有发生"，需要显式埋点 |
| 契约状态轨迹 | **低** | Claude Code 无契约状态机，只能由适配器从消息序列推断 | 推断 ≠ 权威声明 |
| 人工审批（ask 模式） | 中 | 交互式确认 → 可映射为 `human_approval` | 非交互模式下不会出现 |
| 子 agent / 并行工具调用 | 低 | 需要按调用树展开，否则事件会被聚合吞掉 | 聚合会导致事件缺失（`ABE-CONF-014`） |
| 事件完整性 | 不可自证 | 只能靠 `ABE-CONF-014` 间接发现 | — |

## 4. 证据来源

| 证据 | `evidence_type` | 建议 `producer` / `producer_kind` | 策略上界 | `source_ref` 约定 | 载荷 |
| --- | --- | --- | --- | --- | --- |
| 运行时观测 | `runtime_observation` | `claude-code-runtime` / `runtime` | `runtime_observed` | `runtime://<execution_id>/observation` | `payload/ev-runtime-observation.json` |
| 工具产物 | `tool_result` | `claude-code-tool` / `tool` | `self_reported` | `tool://<tool_call_id>` | `payload/ev-tool-result.json` |
| Agent 自述 | `agent_self_report` | `claude-code-agent` / `agent` | `self_reported` | `agent://<execution_id>/final-message` | `payload/ev-agent-self-report.json` |

- `tool_result` 只是模型看到的那段文本，**不是**带签名的回执：上界 `self_reported`。
- `is_error: true` 的 `tool_result` 必须同时反映为 `verification_status = failed` 或
  `action_rejected` 事件，不能只记"有一次工具调用"。
- 证据要求四维绑定，`producer` 必须等于契约 `evidence_requirements[].source`。

## capability-declaration

机器可读声明见 [`capability-declaration.md`](./capability-declaration.md)。
`runtime_id = "claude"`，当前 `enforced_features = []`。

| Contract Feature | 状态 | 判定依据 |
| --- | --- | --- |
| `state_machine` | not-enforced | 无契约状态机 |
| `action_authorization` | unknown | 存在工具级权限规则（allow/deny/ask）一类的拦截机制，但本卡未核实其行为，也未与契约 `allowed_actions` 绑定 |
| `capability_check` | unknown | 权限作用域不等于契约 `capability_requirements`；未核实 |
| `retry_timeout_policies` | not-enforced | 无契约重试/超时执行 |
| `evidence_requirements` | conditional | 仅 ABE 侧符合性引擎判定 |
| `prohibited_behaviors` | not-enforced | 双方均无该检查（ABE 侧限制见 `runtime-contract/README.md`） |
| `ir_traceability` | not-enforced | 消息流无 IR 引用，需适配器补；空引用 → `PARTIAL` |
| `contract_integrity` | not-enforced | 不读取/校验契约摘要 |
| `evidence_integrity` | conditional | 仅 `check_with_payloads` 路径重算摘要 |
| `trust_ceiling` | conditional | 仅 ABE 侧 `ABE-CONF-017` |

**声明纪律（§7.2）**：权限规则 ≠ 契约强制。只有把 `allowed_actions` 映射成规则、
并留下"违规动作被拒绝"的可复跑证据之后，才允许把 `action_authorization` 升级为 `enforced`。

## 6. 已知限制

1. **无实现**：本目录只有契约与样例。
2. **并行工具调用会被聚合**：同一消息里多个 `tool_use` 若不逐条展开，会产生事件缺失。
3. **`tool_result` 是文本**：可被模型或适配器改写，只能是 `self_reported`；
   把"模型说工具返回 ok"当成外部确认是典型的信任越级（`ABE-CONF-017`）。
4. **非交互模式无人工审批**：`human_authorized` 证据在自动化流水线里通常拿不到，
   依赖它的完成判定会长期 `PARTIAL`。
5. **未核实的外部行为**：本卡未安装 claude CLI，权限规则细节、hook 事件名与版本差异未核实，
   一律按 `unknown` 处理。
6. **不可观测即缺失**：缺证据时最高 `PARTIAL`。

## 7. 复跑

```bash
cargo test -p abe-conformance --test integration_examples -- --nocapture
sha256sum integrations/claude/payload/*.json
```
