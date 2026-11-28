# 测试 Fixture

| 目录 | 用途 |
| --- | --- |
| `valid/` | 合法 IR / Contract / Evidence 样例（必须全部通过验证） |
| `invalid/` | 非法样例，每份必须产生**至少一个 error 级**诊断 |
| `warnings/` | 仅产生 warning 级诊断的样例（非 strict 不阻断，`--strict` 阻断） |
| `expected-diagnostics/` | 期望诊断（文件名与被测 fixture 同名） |
| `golden/` | Backend 生成结果的快照（Golden Test 基线） |
| `cross-model/` | 跨模型验证样例（人为注入的不一致） |
| `conformance/` | 符合性（Conformance）负向轨迹：乱序 / 缺失 / 时钟偏差 / 证据伪造 |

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

## 符合性负向轨迹（`fixtures/conformance/`）

每份轨迹由 `events.json` + `evidence.json`（证据完整性场景另有 `payload/`）组成，
期望结论与期望诊断写在 `fixtures/expected-diagnostics/<同名>.json`：

| fixture | 注入的缺陷 | 期望结论 | 诊断码 |
| --- | --- | --- | --- |
| `out-of-order-events` | 事件声明顺序与 `observed_at` 时间序矛盾 | `PARTIAL` | `ABE-CONF-013` |
| `missing-events` | 出现「从未到达过的状态」作为转换源（缺前序事件） | `PARTIAL` | `ABE-CONF-014` |
| `clock-skew` | 证据与对应工具调用事件的观测时间相差超过容差（默认 300s） | `PARTIAL` | `ABE-CONF-015` |
| `forged-digest` | 载荷被改写，与声明的 `integrity_digest` 不符 | `NON_CONFORMANT` | `ABE-CONF-016` |
| `trust-escalation` | Agent 自述证据声明 `trust_level = human_authorized`（越级） | `NON_CONFORMANT` | `ABE-CONF-017` |

约束（ABE-ENG-001 §14）：

- 每个场景都必须判定为四态中的**具体一态**，且**不得**是 `CONFORMANT`；
- 证据完整性必须重算摘要（`PayloadRepository`），缺载荷时不得声称完整性已校验；
- 证据的 `trust_level` 必须是策略值（`TrustPolicy::evaluate`）：`tool_result`
  （`producer_kind = tool`）只能是 `self_reported`，声明更高即触发 `ABE-CONF-017`；
- 校验入口：`crates/abe-conformance/tests/negative_trajectories.rs`。
