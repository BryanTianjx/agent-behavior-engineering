# Backend 语义损失报告（ABE-CV-02）

> **本文件由测试生成，禁止手工编辑。** 语义损失的唯一权威来源是各 Backend 的
> `BackendDescriptor.known_semantic_losses`（ABE-ENG-001 §8.2）；本文件是它的可读呈现，
> 外加往返保真契约与观测缺口。重新生成：`ABE_UPDATE_REPORT=1 cargo test -p abe-cli --test backend_round_trip`。

## 1. 判据

- 语义损失的权威来源：`BackendDescriptor.known_semantic_losses`。
- 一致性由两条测试钉住（`cargo test -p abe-cli --test backend_round_trip`）：
  1. `semantic_loss_report_declared_losses_match_descriptor`：每个 Backend 的「声明损失」逐条**等于**该 Backend 描述符的 `known_semantic_losses`（顺序、文本都相同）；
  2. `semantic_loss_report_is_current`：本文件与生成器输出**逐字节相同**（禁止手工修改造成两处说法不同）。
- 本报告**不**改变任何 Backend 的生成语义，也**不**作出「模型验证通过」的判定。往返等价只覆盖各 Backend 声明的语义子集；未比较的维度在 §3.x.3 显式列出。

## 2. 基线事实

| 项目 | 值 |
| --- | --- |
| 固定 IR | `examples/tool-agent/canonical-ir.json` |
| IR 摘要（sha256） | `0a742c99c254c825c25f411057ae32726ad6c48f387881b28a6192947ec58aa4` |
| Golden 基线 | `fixtures/golden/{msc,sdl,bpmn}.golden` + `manifest.json` |
| 复现生成 | `abe model generate --backend <msc\|sdl\|bpmn> --ir examples/tool-agent/canonical-ir.json --output <dir>` |
| 网关 | `tools/scripts/abe-gate.sh`（fmt / clippy -D warnings / test） |

## 3. `msc`

| 字段 | 值 |
| --- | --- |
| backend_id | `msc` |
| backend_version | `0.1.0` |
| supported_language_version | `0.1.0` |
| mapping_types | `projection` |
| capabilities | `generate`、`parse`、`round_trip` |
| supported_ir_features | `interactions`、`messages`、`states`、`transitions` |
| unsupported_features | `concurrency`、`htn`、`timing` |
| external_tool | （无） |
| execution_mode | `in_process` |
| determinism | `deterministic` |
| supports_diagnostic_locations | `true` |
| resource_limits | `input limited to 8 MiB and nesting depth 32` |
| Golden 基线 | `fixtures/golden/msc.golden` |
| 往返测试 | `round_trip_msc_preserves_declared_semantic_subset` |

### 3.1 声明损失（= `known_semantic_losses`）

<!-- declared-losses:msc:start -->
1. guards are not represented in the MSC subset
2. timing and concurrency semantics are out of subset scope
<!-- declared-losses:msc:end -->

### 3.2 往返保真契约

测试：`round_trip_msc_preserves_declared_semantic_subset`。理由：MSC 子集输出只包含参与者声明与消息序列；states / transitions / actions 不进入模型。

| 维度 | 是否比较 | 比较字段 / 说明 |
| --- | --- | --- |
| `states` | 不比较 | 见 §3.3 观测缺口 |
| `transitions` | 不比较 | 见 §3.3 观测缺口 |
| `messages` | 比较 | `sender` + `receiver` + `name`（按 IR 顺序；消息标识 `MSG-*` 不比较） |
| `activities` | 不比较 | 见 §3.3 观测缺口 |

### 3.3 观测缺口（**未**在 `known_semantic_losses` 中声明）

- **未声明**（`states / transitions`）：MSC 生成物只承载参与者与消息，`states` / `transitions` / `actions` 不进入模型；解析后的 AST 中 states 与 transitions 恒为空，而描述符 `supported_ir_features` 却声明支持 `states` 与 `transitions`。
- **未声明**（`message identity`）：IR 消息标识（`MSG-001` / `MSG-002`）不进入生成物；解析按名称重建为 `message:<NAME>`，同名消息会合并为同一节点，标识不可恢复。
- **未声明**（`participants`）：参与者声明不进入 AST：解析器只把端点写进消息的 sender/receiver，参与者显示名与声明顺序不可恢复。
- 上述未声明缺口不在本卡内修复（卡面 out of scope：等价性问题另开卡），由后续卡追踪：ABE-CV-02-FU — Backend 往返等价性缺口修复（SDL trigger/action、BPMN sequenceFlow、MSC 状态与转换）。

## 4. `sdl`

| 字段 | 值 |
| --- | --- |
| backend_id | `sdl` |
| backend_version | `0.1.0` |
| supported_language_version | `0.1.0` |
| mapping_types | `projection` |
| capabilities | `generate`、`parse` |
| supported_ir_features | `actions`、`states`、`transitions` |
| unsupported_features | `bpmn`、`htn`、`timing` |
| external_tool | `opengeode` |
| execution_mode | `in_process` |
| determinism | `deterministic` |
| supports_diagnostic_locations | `true` |
| resource_limits | `input limited to 8 MiB and nesting depth 32` |
| Golden 基线 | `fixtures/golden/sdl.golden` |
| 往返测试 | `round_trip_sdl_preserves_declared_semantic_subset` |

### 4.1 声明损失（= `known_semantic_losses`）

<!-- declared-losses:sdl:start -->
1. SDL guard expressions are carried as opaque text
2. concurrent regions are out of subset scope
<!-- declared-losses:sdl:end -->

### 4.2 往返保真契约

测试：`round_trip_sdl_preserves_declared_semantic_subset`。理由：SDL 子集输出状态机骨架：状态与转换（source/target）保持；trigger 文本被效果后缀污染，不参与比较。

| 维度 | 是否比较 | 比较字段 / 说明 |
| --- | --- | --- |
| `states` | 比较 | `id` + `initial` + `terminal`（IR `StateKind` 的六值降级为两位：`INITIAL` 与 `TERMINAL_*` 保留，`WAITING`/`NORMAL` 与三种终态之间的区分不比较） |
| `transitions` | 比较 | `source` + `target`（按 IR 顺序；`trigger` / `guard` / `action_refs` 不比较） |
| `messages` | 不比较 | 见 §4.3 观测缺口 |
| `activities` | 不比较 | 见 §4.3 观测缺口 |

### 4.3 观测缺口（**未**在 `known_semantic_losses` 中声明）

- **未声明**（`trigger`）：生成器把 `[action(...)]` 效果后缀追加在触发事件之后，解析器把整段（含后缀）当作 `trigger`；带 `action_refs` 的转换其 trigger 文本被污染。
- **未声明**（`guard / action_refs`）：解析器不恢复 `guard`（恒为 `None`），`action_refs` 在 AST 中无对应字段：生成物里的守卫与动作后缀只能作为不可解析文本保留。
- **未声明**（`state kind`）：解析只恢复 `initial` / `terminal` 两位：`WAITING` 与 `NORMAL` 不可区分，`TERMINAL_SUCCESS` / `TERMINAL_FAILURE` / `TERMINAL_CANCELLED` 三者不可区分。
- **未声明**（`round_trip capability`）：描述符 `capabilities` 不含 `RoundTrip`，而 MSC / BPMN 在同样存在损失的情况下都声明了 `RoundTrip`：三者对「往返」的判定口径不一致（本基线只在各自声明的子集上验证等价）。
- 上述未声明缺口不在本卡内修复（卡面 out of scope：等价性问题另开卡），由后续卡追踪：ABE-CV-02-FU — Backend 往返等价性缺口修复（SDL trigger/action、BPMN sequenceFlow、MSC 状态与转换）。

## 5. `bpmn`

| 字段 | 值 |
| --- | --- |
| backend_id | `bpmn` |
| backend_version | `0.1.0` |
| supported_language_version | `0.1.0` |
| mapping_types | `projection` |
| capabilities | `generate`、`parse`、`round_trip` |
| supported_ir_features | `actions`、`transitions`、`workflows` |
| unsupported_features | `dmn`、`htn`、`timing` |
| external_tool | （无） |
| execution_mode | `in_process` |
| determinism | `deterministic` |
| supports_diagnostic_locations | `true` |
| resource_limits | `input limited to 8 MiB and nesting depth 32` |
| Golden 基线 | `fixtures/golden/bpmn.golden` |
| 往返测试 | `round_trip_bpmn_preserves_declared_semantic_subset` |

### 5.1 声明损失（= `known_semantic_losses`）

<!-- declared-losses:bpmn:start -->
1. BPMN sequence flows do not carry the IR guard expressions
2. compensation and timer events are out of subset scope
<!-- declared-losses:bpmn:end -->

### 5.2 往返保真契约

测试：`round_trip_bpmn_preserves_declared_semantic_subset`。理由：BPMN 子集把动作映射为 task；sequenceFlow 解析后不恢复为转换，状态与转换不参与比较。

| 维度 | 是否比较 | 比较字段 / 说明 |
| --- | --- | --- |
| `states` | 不比较 | 见 §5.3 观测缺口 |
| `transitions` | 不比较 | 见 §5.3 观测缺口 |
| `messages` | 不比较 | 见 §5.3 观测缺口 |
| `activities` | 比较 | `ir_element_ref`（IR 动作标识）+ `name`（按 IR 顺序） |

### 5.3 观测缺口（**未**在 `known_semantic_losses` 中声明）

- **未声明**（`transitions (sequenceFlow)`）：解析器只统计 `<sequenceFlow>` 数量，不生成 `TransitionNode`：解析后的 transitions 恒为空，顺序流端点与名称不可恢复。
- **未声明**（`sequence flow endpoints`）：生成器用「触发动作 / 进入目标状态的首个动作」启发式推导顺序流端点，无动作时退回 `State_*` 占位；推导出的端点不等于 IR 转换图。
- **未声明**（`workflow scope`）：只为 `workflows[].transition_refs` 声明过的转换生成顺序流；未出现在工作流中的转换（示例 IR 的 TR-007 / TR-008）不进入 BPMN。
- 上述未声明缺口不在本卡内修复（卡面 out of scope：等价性问题另开卡），由后续卡追踪：ABE-CV-02-FU — Backend 往返等价性缺口修复（SDL trigger/action、BPMN sequenceFlow、MSC 状态与转换）。

## 6. 一致性约束

- 每个 Backend 的「声明损失」小节与该 Backend 的 `BackendDescriptor.known_semantic_losses` **逐条相等**（条数、顺序、文本都相同），由 `semantic_loss_report_declared_losses_match_descriptor` 断言。 断言失败即视为「报告与描述符两处说法不同」，不得合并。
- 本文件与 `render_report` 的输出**逐字节相同**，由 `semantic_loss_report_is_current` 断言； 手工编辑必然失败（`ABE_UPDATE_REPORT=1` 才能重新生成）。
- §3.x.3 / §4.x.3 / §5.x.3 的观测缺口**不改变**上述一致性要求：它们显式标注为「未声明」， 并指向后续卡，而不是被静默当成已声明损失或「通过」。

