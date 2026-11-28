# 合法样例集（fixtures/valid）

本目录的每份 `*.json` 都是**必须通过**结构校验（`schemas/canonical-ir/v0.1/canonical-ir.schema.json`）
与语义校验（`abe-validator` 内置规则集）的 Canonical IR Package。

| 文件 | 覆盖场景 | 关键结构 |
| --- | --- | --- |
| `bounded-tool-agent.json` | BP-01 简单工具调用 Agent（与 `examples/tool-agent` 同源） | 8 个状态、8 个转换、2 条消息 + 1 个交互场景 |
| `approval-workflow-agent.json` | BP-02 人工审批流程 Agent | 等待态 `UNDER_REVIEW`、人工授权证据 `EV-APPROVAL`、带守卫的分支转换 |
| `research-agent.json` | BP-03 研究型 Agent | 只读来源工具、交叉核对能力、工具结果证据 `EV-SOURCES` |

强制规则由 `crates/abe-validator/tests/fixture_matrix.rs::every_valid_fixture_passes_schema_and_semantics`
执行：

- 文件数不得少于 3，否则测试失败（防止合法样例集被清空后仍然「全绿」）；
- 每份样例不得产生任何 error 级诊断；
- 每份样例必须能反序列化为 `CanonicalIrPackage`。

新增合法样例时必须同时满足以上三条，否则视为负向样例，应放入 `fixtures/invalid/`。
