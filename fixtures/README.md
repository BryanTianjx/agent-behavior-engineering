# 测试 Fixture

| 目录 | 用途 |
| --- | --- |
| `valid/` | 合法 IR / Contract / Evidence 样例（必须全部通过验证） |
| `invalid/` | 非法样例，每份必须产生**至少一个 error 级**诊断 |
| `warnings/` | 仅产生 warning 级诊断的样例（非 strict 不阻断，`--strict` 阻断） |
| `expected-diagnostics/` | 期望诊断（文件名与被测 fixture 同名） |
| `golden/` | Backend 生成结果的快照（Golden Test 基线） |
| `cross-model/` | 跨模型验证样例（人为注入的不一致） |

**为什么 `invalid/` 与 `warnings/` 必须分开**：`invalid/` 的语义是
「必须阻断」，因此每份必须至少一个 error 级诊断；
`warnings/` 的语义是「提示但不阻断」，若混入 error 就说明它其实属于 `invalid/`。
该边界由 `crates/abe-validator/tests/fixture_matrix.rs` 强制执行。

要求（ABE-ENG-001 §4、§14）：

- 每个 Backend 必须有**正向、负向和边界**用例。
- 非法样例必须稳定失败并给出结构化诊断 —— 错误状态不得通过空报告或默认成功掩盖。
- 期望诊断文件与实际诊断不一致时，测试必须失败（防止「错误被静默忽略」）。
- 期望诊断文件的文件名与被测 fixture **完全同名**（例：
  `fixtures/invalid/dangling-actor-reference.json` ↔
  `fixtures/expected-diagnostics/dangling-actor-reference.json`）。
