# Research Agent 示例（PoC 场景 B）

对应 ABE-IMPL-001 §3 场景 B：分解研究任务、并行检索、汇总、处理冲突。

**状态：未实现**（R1.0 首期 PoC 只冻结场景 A 与 C 的语义）。

计划必需的模型与验证（ABE-IMPL-001 §3）：

- 必需：HTN、BPMN、MSC、SDL、Petri Net
- 形式化：Petri Net 并发分析

与场景 A 的差异：研究 Agent 涉及**并行检索**与**冲突处理**，
因此 Petri 网投影（并发与同步）是必需模型而非推荐模型。
