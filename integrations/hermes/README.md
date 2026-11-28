# hermes — Hermes Agent 接入契约

本目录是 **Hermes Agent** 作为外部 Agent Runtime 的接入契约样例：事件模型映射、
可观测性能力、证据来源，以及**它实际强制执行的 Contract Feature 清单**。

- 事件样例：`events.example.json`
- 证据样例：`evidence.example.json`（载荷在 `payload/`）
- 机器可读的特性声明：`capability-declaration.md`

> **本目录不含接入实现代码（E6 范围外），也不宣称 Hermes 已通过符合性验收。**
> 下文关于 Hermes 的说法只依据本机 `hermes` 命令的 `--help` 输出（可复跑，见 §3）；
> 未核实到的能力按 `unknown` 处理，**不映射为已强制**。

## 1. 责任边界

| 事 | 负责方 |
| --- | --- |
| 产出 Runtime Event / Evidence Envelope | 接入适配器（用 hooks 或会话数据库导出） |
| 在派发前强制执行 Contract 约束 | 适配器；Hermes 侧的审批系统只做命令级拦截，不等于契约强制 |
| 声明实际强制的 Contract Feature | 本目录 `capability-declaration.md` |
| 判定业务完成 | 接入方 Completion Authority |

## 2. 事件模型

Hermes 的执行语义是"会话（session）→ 轮次 → 工具调用（含审批）"，另有 kanban 任务事件流。
ABE 需要"执行 → 尝试 → 工具调用"三级标识，映射由适配器负责。

| 外部语义 | → `RuntimeEventKind` | 必备字段 | 样例 |
| --- | --- | --- | --- |
| 契约状态发生变化 | `state_transition` | `source_state`、`target_state`、`behavior_element_refs` | `evt-hermes-001/002/004/007/009/010` |
| 工具调用发起 | `action_dispatched` + `tool_call` | `action_id`；稳定 `tool_call_id`（I3） | `evt-hermes-005/006` |
| 工具输出回填 | `evidence_produced` | 引用指向证据 | `evt-hermes-008` |
| 审批被拒 / 命令被拦截 | `action_rejected` | 拒绝原因写入 `behavior_element_refs` | 本样例为合法轨迹，不含拒绝事件 |
| 会话/执行结束 | `execution_completed` | 引用指向终态 | `evt-hermes-011` |

字段级约束同 `crates/abe-conformance/src/events.rs`：`StableId` 字符集 `[A-Za-z0-9._:-]`、
`observed_at` 必须可解析的 RFC 3339 UTC、`behavior_element_refs` 不得为空（否则 `PARTIAL`）。
**kanban 卡片状态不是契约状态**：`Ready/Running/Review/Done` 属于任务编排，不能直接当作
`state_transition` 写入轨迹。

## 3. 可观测性能力

Hermes 提供三类可落地的采集点（本机 `hermes --help` / `hermes hooks --help` 可复核）：

| 采集点 | 命令所见 | 可采集到 | 备注 |
| --- | --- | --- | --- |
| Shell hooks | `hermes hooks list \| test \| doctor`：inspect hooks declared in `~/.hermes/config.yaml`，可对合成 payload 试跑 | 工具调用前后、会话起止等事件 | 最接近"实时事件流"的通道；hook 失败本身也是可观测事实 |
| 会话数据库 | `~/.hermes/profiles/<profile>/state.db`（会话与审批历史） | 工具调用记录、审批决定 | 事后导出，时间戳为落库时间 |
| 审批系统 | `hermes approvals suggest \| test`：dangerous-command approval system，维护 `command_allowlist` | 人工审批决定（→ `human_approval` 证据） | `--yolo` 会**绕过**全部审批提示，必须以命令行为准记录 |

| 能力 | 可得性 | 缺口 |
| --- | --- | --- |
| 工具调用与输出 | 高 | 需 hook 覆盖所有工具通道 |
| 人工审批决定 | 高（唯一可拿到 `human_authorized` 的通道） | `--yolo` / 自动放行会让"无审批"与"审批通过"难以区分 |
| 契约状态轨迹 | **低** | Hermes 无契约状态机；只能由适配器推断 |
| 事件完整性 | 不可自证 | 只能靠 `ABE-CONF-014` 间接发现 |
| 时钟 | 中 | 落库时间 ≠ 事件发生时间，混用会触发 `ABE-CONF-015` |

## 4. 证据来源

| 证据 | `evidence_type` | 建议 `producer` / `producer_kind` | 策略上界 | `source_ref` 约定 | 载荷 |
| --- | --- | --- | --- | --- | --- |
| 运行时观测 | `runtime_observation` | `hermes-runtime` / `runtime` | `runtime_observed` | `runtime://<execution_id>/observation` | `payload/ev-runtime-observation.json` |
| 工具产物 | `tool_result` | `hermes-terminal-tool` / `tool` | `self_reported` | `tool://<tool_call_id>` | `payload/ev-tool-result.json` |
| 人工审批 | `human_approval` | `operator:local-1` / `human` | `human_authorized` | `approval://<approval_id>` | `payload/ev-approval.json` |
| Agent 自述 | `agent_self_report` | `hermes-agent` / `agent` | `self_reported` | `agent://<execution_id>/final-message` | `payload/ev-agent-self-report.json` |

注意：

- 审批证据是最强的一档（`human_authorized`），但它只证明"有人批准了这个动作"，
  **不**证明工具返回值真实，也不证明业务完成。
- `producer` 里不要放真实姓名或工号（互操作要求它出现在证据里）：用 `operator:<local-id>`。
- 证据要求四维绑定，`producer` / `source_ref` 必须与契约 `evidence_requirements[].source` 对齐。

## capability-declaration

机器可读声明见 [`capability-declaration.md`](./capability-declaration.md)。
`runtime_id = "hermes"`，当前 `enforced_features = []`。

| Contract Feature | 状态 | 判定依据 |
| --- | --- | --- |
| `state_machine` | not-enforced | Hermes 无契约状态机 |
| `action_authorization` | native-unbound | 危险命令审批系统确实会阻断需审批的命令（`hermes approvals`、`--yolo` 说明），但它是命令级、可被 `--yolo` 整体关闭，且未与契约 `allowed_actions` 绑定 → **不计为强制** |
| `capability_check` | unknown | 存在 egress 凭据注入防火墙、secrets 源等机制（`hermes --help`），但未核实其能否按契约 `capability_requirements` 逐动作绑定 |
| `retry_timeout_policies` | not-enforced | 无契约重试/超时执行 |
| `evidence_requirements` | conditional | 仅 ABE 侧符合性引擎判定 |
| `prohibited_behaviors` | not-enforced | 双方均无该检查（ABE 侧限制见 `runtime-contract/README.md`） |
| `ir_traceability` | not-enforced | Hermes 事件不含 IR 引用，需适配器补；空引用 → `PARTIAL` |
| `contract_integrity` | not-enforced | Hermes 不读取/校验契约摘要 |
| `evidence_integrity` | conditional | 仅 `check_with_payloads` 路径重算摘要 |
| `trust_ceiling` | conditional | 仅 ABE 侧 `ABE-CONF-017` |

**声明纪律（§7.2）**：`native-unbound` 是"有机制但没接上契约"，必须按未强制声明；
把审批系统说成"已强制 `action_authorization`"就是伪装。

## 6. 已知限制

1. **无实现**：本目录只有契约与样例。
2. **审批可被关闭**：`--yolo` 会绕过全部危险命令审批提示（`hermes --help` 原文：
   "Bypass all dangerous command approval prompts"）。以审批为证据的轨迹必须记录该开关的取值，
   否则"无审批记录"无法区分"不需要审批"与"被关掉了"。
3. **hook 覆盖不完备**：hook 未覆盖的通道（子 agent、后台任务）会产生事件缺失，
   只能体现为 `PARTIAL`。
4. **落库时间不等于发生时间**：混用会触发 `ABE-CONF-015`；同一执行内必须统一时钟基。
5. **kanban/任务状态 ≠ 契约状态**：任务编排状态不得写入契约轨迹。
6. **不可观测即缺失**：没有证据时结论最高 `PARTIAL`，不得判 `CONFORMANT`。

## 7. 复跑

```bash
cargo test -p abe-conformance --test integration_examples -- --nocapture
sha256sum integrations/hermes/payload/*.json
hermes hooks --help          # 采集点声明的事实来源
hermes approvals --help      # 审批（human_approval）事实来源
```
