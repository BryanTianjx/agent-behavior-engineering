# Backend 语义损失报告（ABE-CV-02 / ABE-CV-02-FU）

> **本文件由测试生成，禁止手工编辑。** 语义损失的唯一权威来源是各 Backend 的
> `BackendDescriptor.known_semantic_losses`（ABE-ENG-001 §8.2）；本文件是它的可读呈现，
> 外加往返保真契约与观测缺口。重新生成：`ABE_UPDATE_REPORT=1 cargo test -p abe-cli --test backend_round_trip`。

## 1. 判据

- 语义损失的权威来源：`BackendDescriptor.known_semantic_losses`。
- 一致性由两条测试钉住（`cargo test -p abe-cli --test backend_round_trip`）：
  1. `semantic_loss_report_declared_losses_match_descriptor`：每个 Backend 的「声明损失」逐条**等于**该 Backend 描述符的 `known_semantic_losses`（顺序、文本都相同）；
  2. `semantic_loss_report_is_current`：本文件与生成器输出**逐字节相同**（禁止手工修改造成两处说法不同）。
- 报告的「观测缺口」每条都必须以「已声明」标注，且该条损失**逐字**出现在 `known_semantic_losses` 中（`semantic_loss_report_observed_gaps_are_tracked`）：缺口要么被修复，要么被显式声明，不允许「未声明」。
- 各 Backend 的**子集语言版本**在 §2.1 逐条列出「写出 / 读取器仍接受的旧形态 / 旧版读取器处理新版产物」：写出列必须等于描述符且等于生成物头部（`subset_language_versions_match_report_and_writer`），旧形态必须真的可解析（`subset_language_readers_accept_previous_versions`）。
- 本报告**不**作出「模型验证通过」的判定。往返等价只覆盖各 Backend 声明的语义子集；未比较的维度在 §3.x.2 显式列出并在 §3.x.3 说明声明状态。

## 2. 基线事实

| 项目 | 值 |
| --- | --- |
| 固定 IR | `examples/tool-agent/canonical-ir.json` |
| IR 摘要（sha256） | `0a742c99c254c825c25f411057ae32726ad6c48f387881b28a6192947ec58aa4` |
| Golden 基线 | `fixtures/golden/{msc,sdl,bpmn}.golden` + `manifest.json` |
| 复现生成 | `abe model generate --backend <msc\|sdl\|bpmn> --ir examples/tool-agent/canonical-ir.json --output <dir>` |
| 网关 | `tools/scripts/abe-gate.sh`（fmt / clippy -D warnings / test / 产物归属审计） |

### 2.1 子集语言版本与读写口径（QA-R2-003）

| Backend | 写出（`supported_language_version`） | 读取器仍接受的旧形态 | 旧版读取器处理新版产物 |
| --- | --- | --- | --- |
| `msc` | `0.2.0` | `0.1.0` | 0.1.0 读取器把关键字 `message` 当作发送方（实测 `sender=message`、`receiver=tool`、0 条诊断）→ 静默误读，新版产物必须配新版读取器 |
| `sdl` | `0.2.0` | `0.1.0` | 0.1.0 时代的 SDL 读取器（`2a15b37:crates/abe-backend-sdl/src/generator.rs:156` 的 `ModelBackend::parse`）对 0.1.0 形态产物 `RESULT ok`（`states=8` / `transitions=8` / 0 条诊断），对 0.2.0 产物返回 `Err` + 8 条 `ABE-PARSE` error（`invalid SDL transition identifier`，13–20 行）→ **明确拒绝**，不是误读、也不是忽略；0.2.0 产物必须配 0.2.0 读取器，该结论为实测而非文法推理（`crates/abe-backend-sdl/src/` 无同名自由函数 `parse_sdl`，但 `SdlBackend::parse` 存在） |
| `bpmn` | `0.1.0` | `0.1.0` | 产物的**结构**已变（父卡新增 `startEvent` / `intermediateCatchEvent` / `endEvent` 状态节点与 `<abe:irElementRef kind="state">`、`<abe:irTransition>`；`abe` 扩展命名空间未变）：0.1.0 读取器对这些新元素是**忽略**而不是误读（实测 `activities=5`、`states=0`、`transitions=0`、0 条诊断）→ 静默降级（状态机读成空，非误读）；按本表口径 bpmn 仍为 `0.1.0`，代价是旧读取器读不到状态机 |

- 版本号只随**文法**变化而升：写出方新增必选记号、既有读取器会**误读或拒绝**（而不是忽略）时，必须升 `supported_language_version`，否则读取方无法从产物判断自己能否正确解析；读取器只是**忽略**新增元素（读成空但不报错）时按本表口径不升，代价须在该行写明。
- 「写出」列逐条等于描述符 `supported_language_version`，并由生成物头部 `subset <version>` 复核（`subset_language_versions_match_report_and_writer`）。
- 「读取器仍接受的旧形态」列不是声称：每个版本都用真实旧形态文档实测解析（`subset_language_readers_accept_previous_versions`）。

## 3. `msc`

| 字段 | 值 |
| --- | --- |
| backend_id | `msc` |
| backend_version | `0.1.0` |
| supported_language_version | `0.2.0` |
| mapping_types | `projection` |
| capabilities | `generate`、`parse`、`round_trip` |
| supported_ir_features | `actors`、`interactions`、`messages` |
| unsupported_features | `actions`、`concurrency`、`htn`、`states`、`timing`、`transitions` |
| external_tool | （无） |
| execution_mode | `in_process` |
| determinism | `deterministic` |
| supports_diagnostic_locations | `true` |
| resource_limits | `input limited to 8 MiB and nesting depth 32` |
| Golden 基线 | `fixtures/golden/msc.golden` |
| 往返测试 | `round_trip_msc_preserves_declared_semantic_subset` |

### 3.1 声明损失（= `known_semantic_losses`）

<!-- declared-losses:msc:start -->
1. IR states, transitions and actions are not represented in the MSC subset
2. guards are not represented in the MSC subset
3. timing and concurrency semantics are out of subset scope
<!-- declared-losses:msc:end -->

### 3.2 往返保真契约

测试：`round_trip_msc_preserves_declared_semantic_subset`。理由：MSC 子集输出参与者声明与消息序列（含 IR 消息标识）；states / transitions / actions 不进入模型，已逐条声明为语义损失。

| 维度 | 是否比较 | 比较字段 / 说明 |
| --- | --- | --- |
| `states` | 不比较 | 见 §3.3 观测缺口（已声明损失） |
| `transitions` | 不比较 | 见 §3.3 观测缺口（已声明损失） |
| `messages` | 比较 | `id`（IR `MSG-*`）+ `sender` + `receiver` + `name`（按 IR 顺序） |
| `activities` | 不比较 | 见 §3.3 观测缺口（已声明损失） |
| `participants` | 比较 | `id` + `name`（IR `display_name`）+ 声明顺序 |

### 3.3 观测缺口（逐条标注声明状态）

- **已声明（IR states, transitions and actions are not represented in the MSC subset）**（`states / transitions / actions`）：MSC 生成物只承载参与者与消息：`states` / `transitions` / `actions` 不进入模型，解析后的 AST 中 states 与 transitions 恒为空；描述符已不再声明支持这些 IR 特性，并把它们列入 `unsupported_features`。
- **已声明（guards are not represented in the MSC subset）**（`guards`）：MSC 子集没有守卫概念：IR 转换的 `guard` 不进入生成物。
- **已声明（timing and concurrency semantics are out of subset scope）**（`timing / concurrency`）：时间与并发语义不在 MSC 子集范围内。

## 4. `sdl`

| 字段 | 值 |
| --- | --- |
| backend_id | `sdl` |
| backend_version | `0.1.0` |
| supported_language_version | `0.2.0` |
| mapping_types | `projection` |
| capabilities | `generate`、`parse`、`round_trip` |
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
1. SDL carries state identifiers only: state display names are not preserved
2. SDL guard expressions are carried as opaque text
3. concurrent regions are out of subset scope
<!-- declared-losses:sdl:end -->

### 4.2 往返保真契约

测试：`round_trip_sdl_preserves_declared_semantic_subset`。理由：SDL 子集输出状态机骨架：状态标识 + 精确种类，转换标识 + 端点 + 触发事件 + 守卫 + 动作引用（效果后缀与触发事件已分离）。

| 维度 | 是否比较 | 比较字段 / 说明 |
| --- | --- | --- |
| `states` | 比较 | `id` + `kind`（IR `StateKind` 六值）+ `initial` / `terminal`（按 IR 顺序） |
| `transitions` | 比较 | `source` + `target` + `id` + `trigger` + `guard`（文本按去首尾空白比较） + `action_refs`（按 IR 顺序） |
| `messages` | 不比较 | 见 §4.3 观测缺口（已声明损失） |
| `activities` | 不比较 | 见 §4.3 观测缺口（已声明损失） |
| `participants` | 不比较 | 见 §4.3 观测缺口（已声明损失） |

### 4.3 观测缺口（逐条标注声明状态）

- **已声明（SDL carries state identifiers only: state display names are not preserved）**（`state names`）：SDL 子集用状态标识代替显示名：IR `state.name` 不进入生成物，解析后按标识恢复。
- **已声明（SDL guard expressions are carried as opaque text）**（`guard expressions`）：守卫以 `guard("…")` 的受控文本承载，不做表达式级保真（求值仍由 Validator / Backend 承担）。
- **已声明（concurrent regions are out of subset scope）**（`concurrent regions`）：并发区域（多状态机并行）不在 SDL 子集范围内。

## 5. `bpmn`

| 字段 | 值 |
| --- | --- |
| backend_id | `bpmn` |
| backend_version | `0.1.0` |
| supported_language_version | `0.1.0` |
| mapping_types | `projection` |
| capabilities | `generate`、`parse`、`round_trip` |
| supported_ir_features | `actions`、`states`、`transitions`、`workflows` |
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
1. BPMN tasks are not wired by sequence flows: IR workflow action ordering is not represented
2. IR workflow membership (`workflows[].transition_refs`) is not represented in the BPMN subset
3. compensation and timer events are out of subset scope
<!-- declared-losses:bpmn:end -->

### 5.2 往返保真契约

测试：`round_trip_bpmn_preserves_declared_semantic_subset`。理由：BPMN 子集用流程节点承载状态（`abe:irElementRef kind="state"`）、顺序流承载转换（`abe:irTransition` 记录标识 / 端点 / 动作引用，`conditionExpression` 记录守卫）、task 承载动作。

| 维度 | 是否比较 | 比较字段 / 说明 |
| --- | --- | --- |
| `states` | 比较 | `id` + `kind`（IR `StateKind` 六值）+ `initial` / `terminal`（按 IR 顺序） |
| `transitions` | 比较 | `source` + `target` + `id` + `trigger` + `guard`（文本按去首尾空白比较） + `action_refs`（按 IR 顺序） |
| `messages` | 不比较 | 见 §5.3 观测缺口（已声明损失） |
| `activities` | 比较 | `ir_element_ref`（IR 动作标识）+ `name`（按 IR 顺序） |
| `participants` | 不比较 | 见 §5.3 观测缺口（已声明损失） |

### 5.3 观测缺口（逐条标注声明状态）

- **已声明（BPMN tasks are not wired by sequence flows: IR workflow action ordering is not represented）**（`workflow action ordering`）：`<task>` 是活动目录，不由顺序流按 IR 工作流排序：`workflows[].action_refs` 的顺序不进入 BPMN 图（状态转换图本身完整）。
- **已声明（IR workflow membership (`workflows[].transition_refs`) is not represented in the BPMN subset）**（`workflow membership`）：`workflows[]` 的分组成员关系不进入生成物，也不进入 `ModelAst`：生成物里没有工作流标识 / 名称，`transition_refs` 的分组无法从 sequenceFlow 反推（全部转换都被投影，但「哪条转换属于哪个工作流」丢失）。
- **已声明（compensation and timer events are out of subset scope）**（`compensation / timer events`）：补偿事件与定时事件不在 BPMN 子集范围内。

## 6. 一致性约束

- 每个 Backend 的「声明损失」小节与该 Backend 的 `BackendDescriptor.known_semantic_losses` **逐条相等**（条数、顺序、文本都相同），由 `semantic_loss_report_declared_losses_match_descriptor` 断言。断言失败即视为「报告与描述符两处说法不同」，不得合并。
- 本文件与 `render_report` 的输出**逐字节相同**，由 `semantic_loss_report_is_current` 断言；手工编辑必然失败（`ABE_UPDATE_REPORT=1` 才能重新生成）。
- §3.x.3 / §4.x.3 / §5.x.3 的每条观测缺口都必须标注为「已声明（<loss>）」且该 loss 逐字出现在 `known_semantic_losses` 中（`semantic_loss_report_observed_gaps_are_tracked`）；未修复的缺口**不得**以「未声明」状态留在报告里。

