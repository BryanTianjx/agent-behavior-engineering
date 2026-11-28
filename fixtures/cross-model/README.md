# 跨模型 Fixture（`fixtures/cross-model/`）

本目录存放**人为注入不一致**的跨模型样例，用于验证 `abe-validator::cross_model`
的 CV 规则。约定（ABE-ENG-001 §10、ABE-ARCH-001 §9）：

- 负向样例必须**稳定失败**：注入的不一致必须被检出，且诊断带元素定位
  （`element_refs` 非空）；空报告不构成通过。
- 期望诊断存放在 `fixtures/expected-diagnostics/<同名>.json`；
  实际诊断必须**包含**期望项，额外诊断允许。
- 基座 IR 是 `missing-msc-response.ir.json`：其他 IR 变体都由它派生，
  只改动与所测规则相关的字段。

## 文件清单

| 规则 | 负向样例 | 期望诊断 | 注入的不一致 |
| --- | --- | --- | --- |
| CV-001 | `cv001-htn-uncovered.bpmn` + `cv001-htn-coverage.ir.json` | `cv001-htn-uncovered.json` | BPMN 活动未被任务分解覆盖；未映射活动未在 `abe:unmappedBpmnActivities` 中声明 |
| CV-005 | `cv005-petri-conflict.petri.json` + `cv005-petri-conflict.ir.json` | `cv005-petri-conflict.json` | 并发状态缺位置；同步弧指向不存在的位置；可变资源互斥位置容量为 2 |
| CV-006 | `cv006-policy-violations.dmn.json` | `cv006-policy-violations.json` | 决策允许被 `prohibition` 约束的动作却未承认该约束；允许动作但缺 capability；结果值不可解释；引用不存在的动作 |
| CV-007 | `cv007-stale-module.tla` + `cv007-stale-module.ir.json` | `cv007-stale-module.json` | TLA+ 模块与 IR 不同步：摘要不符、缺状态、缺动作、不变量不可追溯 |
| CV-008 | `cv008-timing-gaps.uppaal.json` | `cv008-timing-gaps.json` | 时钟假设为空；时钟上界与 IR 超时不一致；时钟引用不存在的动作 |
| CV-010 | `cv010-evidence-gaps.runtime.json` | `cv010-evidence-gaps.json` | 事件引用不存在的 IR 元素；证据来源不可信；未与事件关联；载荷缺失；必需证据缺失 |

## 正向样例

| 规则 | 正向样例 | 说明 |
| --- | --- | --- |
| CV-001 | `cv001-htn-covered.bpmn` | 全部活动被任务分解覆盖，未映射活动已声明 |
| CV-005 | `cv005-petri-consistent.petri.json` | `project_to_petri_net` 对 `missing-msc-response.ir.json` 的投影快照 |
| CV-006 | `cv006-policy-consistent.dmn.json` | 决策表承认 `CON-001` 并声明 capability |
| CV-008 | `cv008-timing-consistent.uppaal.json` | 每个超时动作都有上界一致、假设明确的时钟 |
| CV-010 | `cv010-evidence-consistent.runtime.json` | 证据来源、完整性、可信级别与事件关联齐备 |
| CV-007 | 无 fixture | 正向样例直接使用 `abe_formal_tla::project_to_tla` 的实时投影 |

## 视图形态

CV-005 / CV-006 / CV-007 / CV-008 的视图是各投影产物的**最小结构化镜像**
（`PetriView` / `DecisionView` / `TlaView` / `UppaalView`），定义在
`crates/abe-validator/src/cross_model.rs`。`abe-validator` 位于 L3，
不得反向依赖 L4 的 `abe-analysis-petri` / `abe-formal-tla`，
因此这些镜像是上层填充的稳定 DTO，而不是直接引用投影 crate 的类型。

**这些样例只验证「映射与覆盖」**：模型生成成功不等于模型验证通过；
外部形式化工具不可用时结论必须是 `UNKNOWN`，不得由跨模型规则映射为通过。

## 与语义校验的关系

基座 IR `missing-msc-response.ir.json` 本身带有既有的 `ABE-SEM-006` 诊断
（`dispatch_read_tool` 未绑定到任何转换），派生的 IR 变体继承该状态。
本目录样例只用于检验**跨模型规则**，不承担「IR 语义合法」的职责；
IR 合法性由 `fixtures/valid/` 与 `fixtures/invalid/` 覆盖。
