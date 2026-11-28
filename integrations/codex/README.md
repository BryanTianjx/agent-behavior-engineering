# codex — Codex 接入契约

本目录是 **Codex（OpenAI Codex CLI / codex app-server）** 作为外部 Agent Runtime 的接入契约样例：
该 Runtime 的事件模型如何映射到 ABE 的 `RuntimeEvent`、能观测到什么、证据从哪来、
以及**它实际强制执行的 Contract Feature 清单**。

- 事件样例：`events.example.json`
- 证据样例：`evidence.example.json`（载荷在 `payload/`）
- 机器可读的特性声明：`capability-declaration.md`

> **本目录不含接入实现代码（E6 范围外），也不宣称 Codex 已通过符合性验收。**
> 本卡**未**安装 codex CLI，因此下文涉及 Codex 具体行为的地方一律标注为"待适配器核实"；
> 没有核实证据的能力一律按 `unknown` 处理，**不映射为已强制**。

## 1. 责任边界

| 事 | 负责方 |
| --- | --- |
| 产出 Runtime Event / Evidence Envelope | 接入适配器（把 Codex 的执行语义翻译成 ABE 事件模型） |
| 在派发前强制执行 Contract 约束 | Codex + 适配器（Codex 侧策略：审批/沙箱；适配器侧：契约检查） |
| 声明实际强制的 Contract Feature | 本目录 `capability-declaration.md` |
| 判定业务完成 | 接入方 Completion Authority |

两种接入形态（由接入方选择，本卡不实现任何一种）：

1. **直接对接** Codex CLI / app-server 的事件流与工具执行；
2. **经 Hermes 宿主**：Hermes 提供 `hermes codex-runtime` 子命令来管理可选的 codex app-server
   runtime（`hermes --help` 可见），此时采集点落在宿主侧，见 `integrations/hermes/`。

## 2. 事件模型

Codex 的执行语义是"会话 → 轮次（turn）→ 条目（item，含消息、推理、工具/函数调用与输出）"。
ABE 要求的是"执行（execution）→ 尝试（attempt）→ 工具调用（tool_call）"三级标识，
**两者的映射由适配器负责，且映射本身必须写进接入文档**（否则轨迹无法复核）。

| 外部语义（适配器需按锁定版本映射） | → `RuntimeEventKind` | 必备字段 | 样例 |
| --- | --- | --- | --- |
| 契约状态发生变化 | `state_transition` | `source_state`、`target_state`、`behavior_element_refs` | `evt-codex-001/002/004/007/009/010` |
| 模型发起一次工具/函数调用 | `action_dispatched` + `tool_call` | `action_id`；`tool_call_id` 必须稳定（I3） | `evt-codex-005/006` |
| 工具输出回填 | `evidence_produced` | `behavior_element_refs` 指向对应证据 | `evt-codex-008` |
| 调用/转换被拒绝（审批拒绝、非法状态） | `action_rejected` | 拒绝原因写入 `behavior_element_refs` | 本样例为合法轨迹，不含拒绝事件 |
| 轮次/执行结束 | `execution_completed` | `behavior_element_refs` 指向终态 | `evt-codex-011` |

字段级约束（与 `crates/abe-conformance/src/events.rs` 一致）：

- `event_id` / `execution_id` / `attempt_id` / `tool_call_id` / `action_id` /
  `source_state` / `target_state` 都是 `StableId`：非空、≤200 字符、字符集 `[A-Za-z0-9._:-]`。
- `observed_at` 必须是可解析的 RFC 3339 UTC 时间戳；不可解析 = 时间序无法建立（`ABE-CONF-013`）。
- `behavior_element_refs` 不能为空，否则 `ABE-CONF-011` → `PARTIAL`（POC-011）。
- 同一 `tool_call_id` 不得在两条不同调用之间复用（否则证据会串号）。

## 3. 可观测性能力

| 能力 | 可得性 | 说明 / 采集方式 | 缺口 |
| --- | --- | --- | --- |
| 工具调用与输出 | 高 | Codex 的工具/函数调用与输出是执行的一等公民，可从事件流或日志逐条采集 | 需适配器按版本核对事件形态 |
| 契约状态轨迹 | **低** | Codex 没有 ABE 的"契约状态"概念，`state_transition` 只能由适配器**推断** | 推断 ≠ 运行时权威声明；轨迹完整性无法自证 |
| 动作拒绝 | 中 | 审批拒绝、策略拦截可映射为 `action_rejected` | 拒绝可能不进入事件流 → 事件缺失 |
| 稳定的 tool_call_id | 中 | 需适配器自行生成并回填（Codex 侧标识的稳定性待核实） | 缺失则 POC-011 无法通过 |
| 时间戳 | 中 | 适配器写入 `observed_at`；需保证同一执行内单调 | 时钟基不同会触发 `ABE-CONF-015` |
| 重试/中断 | 低 | 轮次重试与中断语义需适配器显式建模为 `attempt_id` | 未建模时同一次执行会被并成一条轨迹 |
| 事件完整性（有无漏采） | **不可自证** | 只能靠 `ABE-CONF-014`（源状态从未到达）间接发现 | 漏采在缺失前后状态时可能悄悄通过 |

结论：Codex 侧可观测性足以支撑**事件级**轨迹与**工具证据**，但**不足以自证状态轨迹的完整性**。
因此只凭 Codex 事件得出的符合性结论最高只能是 `PARTIAL`，除非另有一条独立观测（宿主的
`runtime_observation` 证据）补齐。

## 4. 证据来源

信任等级只能由 `abe_evidence::TrustPolicy`（`crates/abe-evidence/src/trust.rs`）决定：

| 证据 | `evidence_type` | 建议 `producer` / `producer_kind` | 策略上界 | `source_ref` 约定 | 载荷 |
| --- | --- | --- | --- | --- | --- |
| 运行时观测 | `runtime_observation` | `codex-runtime` / `runtime` | `runtime_observed` | `runtime://<execution_id>/observation` | `payload/ev-runtime-observation.json` |
| 工具产物 | `tool_result` | `codex-shell-tool` / `tool` | `self_reported` | `tool://<tool_call_id>` | `payload/ev-tool-result.json` |
| Agent 自述 | `agent_self_report` | `codex-agent` / `agent` | `self_reported` | `agent://<execution_id>/final-message` | `payload/ev-agent-self-report.json` |

- `tool_result` 的上界是 `self_reported`：工具产物只是工具自己的说法，**不得**声明
  `externally_confirmed`（除非证据类型是 `external_confirmation`，即工具转呈外部系统确认）。
- `agent_self_report` 永远不高于 `self_reported`，**不能**作为完成依据（§12.2 I5）。
- 证据要求是四维绑定（`evidence_type` + `producer_kind` + `source` + `trust_level`），
  所以 `producer` 命名必须与契约 `evidence_requirements[].source` 对齐，否则"有证据"也判不满足。

## capability-declaration

机器可读声明见 [`capability-declaration.md`](./capability-declaration.md)。
`runtime_id = "codex"`，当前 `enforced_features = []` —— **Codex 侧没有任何一项 Contract Feature
被本仓库强制，因为接入实现尚未落地**。

状态词表：`enforced`（实际强制，有可复跑证据） / `conditional`（仅 ABE 侧特定路径强制） /
`not-enforced`（不强制） / `native-unbound`（有原生机制可等价强制，但未与契约绑定，故不计为强制） /
`unknown`（无证据可判定）。

| Contract Feature | 状态 | 判定依据 |
| --- | --- | --- |
| `state_machine` | not-enforced | Codex 无契约状态概念；适配器只能推断，不能强制 |
| `action_authorization` | unknown | Codex 存在审批/沙箱一类策略机制，但本卡未核实其行为，也未与契约 `allowed_actions` 绑定 |
| `capability_check` | unknown | 同上；沙箱作用域不等于契约 `capability_requirements` |
| `retry_timeout_policies` | not-enforced | 无契约重试/超时执行实现 |
| `evidence_requirements` | conditional | 只能由 ABE 侧符合性引擎判定（未满足 `evidence_requirements` → `PARTIAL`） |
| `prohibited_behaviors` | not-enforced | Codex 无契约禁止项概念；ABE 侧检查亦未实现（见 `integrations/runtime-contract/README.md` 限制 1） |
| `ir_traceability` | not-enforced | Codex 事件不含 IR 元素引用，引用由适配器补；空引用 → `PARTIAL` |
| `contract_integrity` | not-enforced | Codex 不读取/校验 Runtime Contract 摘要 |
| `evidence_integrity` | conditional | 仅当 ABE 侧 `check_with_payloads` 重算摘要时生效 |
| `trust_ceiling` | conditional | 仅 ABE 侧 `ABE-CONF-017` 拦截越级声明 |

**声明纪律（ABE-ENG-001 §7.2）**：接入实现落地并跑通真实轨迹之前，Codex 不得声明任何
`enforced` 特性；`unknown` 不得被读成"通过"，`not-enforced` 不得被读成"不可能"。

## 6. 已知限制

1. **无实现**：本目录只有契约与样例，没有采集器或适配器。
2. **状态轨迹靠推断**：Codex 不持有 ABE 状态机，`state_transition` 是适配器的推断结果；
   推断来源（条目序列）必须随接入文档一起交付，否则轨迹不可复核。
3. **不可观测即缺失**：审批拒绝、重试、中断如果没有进入事件流，符合性结论只能是
   `PARTIAL`，**不得**判 `CONFORMANT`。
4. **工具产物是自述级**：`tool_result` 只能作为 `self_reported` 证据；
   "模型说成功了"与"工具确实返回了"是两件事，后者仍不等于"业务完成"。
5. **未核实的外部行为**：本卡未安装 codex CLI，Codex 的审批/沙箱细节、事件字段名与版本
   差异一律未核实，故一律按 `unknown` 处理。
6. 不使用 `attempt_id` 时，重试会被并进同一条轨迹，导致"重复事件"与"乱序"两类误判。

## 7. 复跑

```bash
cargo test -p abe-conformance --test integration_examples -- --nocapture
sha256sum integrations/codex/payload/*.json    # 与 evidence.example.json 的 integrity_digest 对照
```
