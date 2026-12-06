# ABE-ADR-013 — Action 约束状态的推导口径

- 状态：**Under Review**（评审材料已成文，等待人工评审人签署；签署前不得作为实现判据）
- 决策主题：`action_constraints.allowed_in_states` 的推导口径
- 起草日期：2026-12-06
- 起草依据：ABE-AUD-002 R1.0（`docs/audit/ABE-AUD-002_全面工程审计与整改基线_R1.0.md`）、
  审计基线 `a3c0b9f0897889e4b4bd705176b02151947f1934`
- 上位依据：ABE-ADR-001（Canonical IR 权威性）、ABE-ADR-007（Runtime Contract 责任）、
  ABE-ADR-009（Conformance 四态）、ABE-ENG-001 §5.1
- 关联决策：ABE-ADR-009（符合性四态；本 ADR 影响其规则级结果的粒度）
- 关联 Issue：[#8 ABE-005 Conformance Semantics](https://github.com/BryanTianjx/agent-behavior-engineering/issues/8)
- 评审记录：见 §6

## 1. 背景

`abe-compiler` 把 IR 的 `BehaviorTransition.action_refs` 投影为 Runtime Contract 的
`ActionConstraint.allowed_in_states`。`abe-conformance` 的符合性检查据此判定
「动作是否在允许的状态被派发」。

审计基线 `a3c0b9f` 首次在符合性检查中**真正执行**了该约束
（`crates/abe-conformance/src/report.rs`，`ABE-CONF-021`）。该提交**没有**同步更新
仓库内已提交的示例轨迹 fixture，于是 `main` 的 CI 全红：

```
Format / Lint / Build / Test: failure
IR Schema Compatibility: failure
Schema Fixtures: failure
Release Artifacts: failure
```

失败用例（`cargo test -p abe-cli --test example_packs`）：

```
durable_toolcall_success_trajectory_conforms
durable_toolcall_unknown_outcome_is_not_conforming_and_is_not_retried
research_agent_conflict_trajectory_conforms
research_agent_success_trajectory_conforms
research_agent_unknown_outcome_branch_is_not_conforming
```

诊断形如：
`event `e9` executed action `resolve_conflict` in disallowed state `CONFLICT_REVIEW``。

## 2. 事实认定（实测）

### 2.1 编译器当前的推导口径

`crates/abe-compiler/src/compiler.rs`：`allowed_in_states` = 携带该 action 的
transition 的 **source_state** 集合。既有单元测试
`action_constraints_bind_actions_to_the_ir_source_states` 锚定了该口径。

### 2.2 参考 Runtime 的强制口径

`crates/abe-conformance/src/runtime.rs` 的 `dispatch()`：

- 读取 `self.state.current_state`；
- 若 `!constraint.allowed_in_states.contains(current_state)` → 拒绝
  （`RejectionReason::ActionNotAllowedInState`）；
- 派发事件的 `source_state` 记录为 `current_state`。

即：**动作在 `current_state` 执行，且 `current_state` 必须落在 `allowed_in_states` 内。**

### 2.3 IR 本身没有规定动作相对迁移的执行位置

`crates/abe-ir/src/transition.rs` 对 `action_refs` 的定义是
「Reference to the action executed on trigger.」，未规定该动作发生在迁移**之前**
还是**之后**。仓库内两个已提交示例同时存在两种读法：

| 示例 | 动作 | 关联 transition | fixture 记录的状态 | 符合 source 口径 | 符合 target 口径 |
| --- | --- | --- | --- | --- | --- |
| `tool-agent` | `dispatch_read_tool` | TR-004 `WAITING_TOOL → RUNNING` | `WAITING_TOOL` | 是 | 否 |
| `research-agent` | `dispatch_search_primary` | TR-R2 `DECOMPOSING → SEARCHING_PRIMARY` | `SEARCHING_PRIMARY` | 否 | 是 |
| `research-agent` | `resolve_conflict` | TR-R6 `AGGREGATING → CONFLICT_REVIEW` | `CONFLICT_REVIEW` | 否 | 是 |
| `durable-toolcall` | `invoke_external_system` | TR-D2 `PREPARED → CALLING_EXTERNAL` | `CALLING_EXTERNAL` | 否 | 是 |

**两种口径各自都能在已提交示例中找到反例**，因此无法仅凭示例判定哪一种是
「正确」的唯一语义。

### 2.4 修正示例 fixture 不可行

把 fixture 的动作状态改写为 source_state 会破坏轨迹的语义连贯性，并与
`examples/durable-toolcall/README.md` 声明的状态机骨架
（`CREATED → PREPARED → CALLING_EXTERNAL → WAITING_RESULT → RECORDED → SUCCEEDED`）
直接矛盾：外部调用动作 `invoke_external_system` 的 `preconditions` 是
`idempotency key recorded`（由 `prepare_call` 在 `PREPARED` 产出），
其 `effects` 是 `external call dispatched`，语义上发生在 `CALLING_EXTERNAL`。
同理，`research-agent` 的 `I1` 不变量只约束顺序
（`decompose_task precedes any dispatch_search_* action`），不约束执行状态。

## 3. 待评审的决策

> **本 ADR 的实现已先于评审落地**（见 §5），按 `docs/adr/README.md` 的签署规则，
> 评审时须显式确认该事实。

### 方案 A（本次已实现，待签署）：允许关联迁移的**两端**状态

`allowed_in_states` = 该 action 关联的所有 transition 的
`source_state ∪ target_state`。

- **理由**：Canonical IR 未规定动作相对迁移的执行位置（§2.3）。把契约钉死到
  单一端点，等于在 Runtime Contract 中**断言 IR 从未声明的语义**（ADR-001：
  IR 是唯一权威语义来源，Contract 不得反向定义 IR 语义）。两端并集是
  IR 已声明信息的最小忠实投影。
- **强制力未被削弱**：动作仍只能在其自身 transition 触及的状态执行；
  在完全无关的状态派发仍然是违规（`ABE-CONF-021` 继续生效）。
- **代价**：`allowed_in_states` 的集合变大，理论上放宽了约束。

### 方案 B：保留单一 source_state 口径，修正示例 fixture

- **冲突点**：§2.4 已证明修正 fixture 会与示例 README 声明的状态机骨架矛盾，
  且需要同时修改 `tool-agent` 之外的多个示例与其 README。
- **处置**：不采纳（除非评审人认为 source_state 才是唯一正确语义，并同时接受
  示例文档与轨迹的连带修改）。

### 方案 C：保留单一 source_state 口径，放宽符合性检查

- **冲突点**：等于让符合性检查不再执行 `ABE-CONF-021`，回到「模块存在 ≠ 保证成立」
  的状态（违反 CONTRIBUTING「UNKNOWN / TIMEOUT / TOOL_ERROR 不得映射为通过」
  与 ADR-009 决策 5 的同等原则）。
- **处置**：不采纳。

### 方案 D：在 IR Schema 中新增显式字段（如 `action.execution_state`）

- **优点**：消除歧义的根本解法。
- **代价**：属于 Canonical IR 的破坏性语义变更，按 CONTRIBUTING「修改前必须先走 ADR」
  与 ABE-ENG-001 §15（Schema 版本独立演进 + 迁移说明）需独立立项与版本升级，
  超出本次整改基线范围。
- **处置**：登记为后续待办（见 §7），不阻塞本次修复。

## 4. 后果

- **正面**：`main` 的 CI 从「四个 Job 全红」恢复到可运行；`ABE-CONF-021` 的强制力
  保持有效（动作不得在无关状态执行）；不引入 IR 未声明的语义断言。
- **代价**：契约中 `allowed_in_states` 不再精确指向「动作触发迁移的状态」，
  接入方 Runtime 的拒绝逻辑更宽松。
- **风险与缓解**：若某接入方 Runtime 依赖「动作必须触发迁移」这一更强保证，
  该保证不再由 Contract 表达 → 以 §7 的待办（IR 显式字段 / IR 语义澄清）闭合，
  并在本 ADR 签署时明确记录该风险已被接受。

## 5. 实施状态（实测）

| 项 | 状态 | 落点 |
| --- | --- | --- |
| 编译器按两端状态推导 `allowed_in_states` | 已实现 | `crates/abe-compiler/src/compiler.rs` |
| 单元测试锚定新口径 | 已实现 | 同文件 `action_constraints_bind_actions_to_the_states_of_their_transition` |
| 符合性检查继续执行 `ABE-CONF-021` | 已有（`a3c0b9f` 引入） | `crates/abe-conformance/src/report.rs` |
| 负向测试：动作在无关状态派发仍被判违规 | 已实现 | 同文件 `action_in_a_state_its_transition_does_not_touch_is_non_conformant` |
| 生成产物与源 IR 重新对齐 | 已实现 | `examples/tool-agent/generated/`（contract / manifest / msc / sdl） |

## 6. 评审记录

| 结论 | 评审人署名 | 日期 |
| --- | --- | --- |
| （待填） | （待填） | （待填） |

> Agent 不得代签本表。

## 7. 遗留待办

1. ~~补充负向测试：动作在与自身 transition 无关的状态被派发时，必须被判违规~~
   （钉住方案 A 未削弱强制力这一前提）。**已完成**，见 §5。
2. 登记 IR 语义澄清待办：Canonical IR 是否需要显式表达「动作相对迁移的执行位置」
   （方案 D）；若需要，按 ABE-ENG-001 §15 走独立 Schema 版本与迁移说明。
3. 在 ABE-ADR-009 中同步本决策对规则级结果粒度的影响（`ABE-CONF-021` 的判定口径）。
4. 复核 `docs/adr/ABE-ADR-008-evidence-trust-model.md` 与
   `docs/adr/ABE-ADR-009-conformance-four-state.md` 的事实状态
   （ABE-AUD-002 F10 要求按测试与 CI 证据确定状态，不得凭代码存在标记 Verified）。
