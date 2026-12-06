# ABE-ADR-006 — 形式化工具运行方式

- 状态：**Accepted**（已由评审人签署；可作为实现判据）
- 决策主题（ENG-001 §16）：形式化工具运行方式
- §16 初始建议：受限子进程，工具版本锁定
- 起草日期：2026-11-28
- 上位依据：ABE-ENG-001 R1.0 §4（形式化选型）、§5（`abe-formal-*` 职责）、§8.3（`VerificationReport` 六态）、§11（安全边界）、§12.4（POC-013）、§17
- 关联决策：ABE-ADR-005（Backend 插件边界）、ABE-ADR-009（Conformance 四态）
- 关联文档：[证据策略](../architecture/evidence-policy.md) §6.3
- 评审记录：见 §6

## 1. 背景

TLA+ / TLC 与 Alloy Analyzer 是外部可执行工具，且不属于 ABE 可信代码。直接以库方式链接或允许任意命令行拼接会引入代码执行与不可复现结论；同时形式化工具会返回「未知 / 超时 / 工具错误」这类非二元结果，若被折叠为「未发现问题」，就会产生虚假安全感（§17）。

## 2. 决策

1. **外部形式化工具以受限子进程运行。** 固定可执行文件路径、固定版本、显式超时、内存上限；默认不允许网络访问。
2. **版本锁定。** `VerifierDescriptor` 必须携带 `external_tool` 与 `external_tool_version`；报告必须回显工具版本。
3. **工具不可用时结论为 `UNKNOWN`。** 不得返回 `VERIFIED`，不得省略报告，不得以「没有反例」代替结论。
4. **六态结果不得折叠。** `VERIFIED` / `COUNTEREXAMPLE_FOUND` / `UNKNOWN` / `TIMEOUT` / `TOOL_ERROR` / `UNSUPPORTED` 独立保留；**只有 `VERIFIED` 是通过**。
5. **结论必须带模型边界与假设。** 不得声称「未建模环境性质已被证明」（§5 `abe-formal-tla` 禁止项）。
6. **Adapter 只做投影与归一化。** 性质投影、反例解析、结果归一化在 Adapter 内完成；不把工具私有格式泄漏到上游。

## 3. 备选方案与冲突处置

| 方案 | 冲突点 | 处置 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 进程内链接 TLC / Alloy 库 | | 不采纳 | — | — | — | — |
| shell 拼接命令字符串 | | 不采纳（以结构化参数 + 固定路径调用） | — | — | — | — |
| 工具缺失时跳过并视为通过 | | 不采纳 | — | — | — | — |
| 受限子进程 + 版本锁定 + 六态归一 | 与 §4 / §8.3 / §11 一致 | **采纳** |

## 4. 后果

- **正面**：验证结论可复现、可归因；工具缺失时系统仍然给出诚实的 `UNKNOWN`，而不是伪造通过。
- **代价**：依赖外部工具的安装与版本管理；CI 中形式化用例只能在工具可用时执行。
- **风险与缓解**：工具输出解析漂移 → 以版本锁定 + 结构化解析 + 失败即 `TOOL_ERROR` 处理，绝不降级为通过。

## 5. 实施状态（实测）

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
| --- | --- | --- | --- | --- | --- | --- |
| TLA+ 受限子进程运行器 | Implemented | `crates/abe-formal-tla/src/runner.rs`（`TlcRunner`，`TlcOutcome` 六态） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| Alloy 受限子进程运行器 | Implemented | `crates/abe-formal-alloy/src/runner.rs`（`AlloyRunner`） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 工具不可用 → 全部性质 `Unknown` + 错误诊断 | Implemented | `crates/abe-formal-tla/src/verifier.rs`（`is_available()` 分支） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 只有 `Verified` 算通过 | Implemented | `crates/abe-model/src/verifier.rs`（`VerificationOutcome::is_verified`） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 版本锁定 | Implemented | `VerifierDescriptor.external_tool_version` / `tools/*/tool.lock.json` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 墙钟超时（ABE 子进程监督） | Implemented | `abe-model::process::supervise`：并发排空 stdout/stderr + `process_group(0)` 进程组终止 | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| JVM 堆上限 `-Xmx<heap>M`（ABE-010） | Implemented | `tools/{tla,alloy}/tool.lock.json` 的 `invocation` + runner `command_argv`；生效值来自 `VerificationLimits.memory_limit_mb`，与报告同源。`-Xmx` 约束 JVM 堆，**不是**进程 RSS 硬上限（元空间/直接缓冲区/线程栈不在内）；硬上限需 cgroup v2，GitHub Actions runner 无此权限 | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 假设与模型边界回显 | Implemented | `VerificationReport.assumptions` / `model_boundary` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 网络隔离的实际强制 | **部分**：由运行环境负责，仓库内无独立沙箱证明 | `crates/abe-formal-*/src/runner.rs` |

## 6. 评审记录

### 6.1 评审范围与依据

- 评审对象：本 ADR 第 2 节决策 1–6。
- 评审判据：`docs/guides/adr-process.md`「评审判据」四条。
- 证据来源：`crates/abe-formal-tla/src/{runner,verifier}.rs`、`crates/abe-model/src/verifier.rs`、ENG-001 §8.3 / §11 / §17。

### 6.2 评审判据核对

| 判据 | 核对结果 | 说明 |
| --- | --- | --- |
| 冲突点被显式列出并给出处置 | ✅ | §3 四个方案及处置 |
| 不采纳方案说明为何不违反基线 | | 引用 §11 / §17 | — | — | — | — |
| 决策可翻译为「可做 / 不可做」 | ✅ | 决策 3、4 为硬性判据，已由代码固化 |
| 后果含风险及缓解 | ✅ | §4 解析漂移 → 版本锁定 + TOOL_ERROR |

### 6.3 结论建议（Agent 整理，**不是**评审结论）

与 §16 初始建议一致；「UNKNOWN 不得映射为通过」已由 `is_verified` 与不可用分支固化。**建议 Accepted**，但建议在签署时附注 §5 最后一行（网络隔离缺少仓库内可验证手段）。该建议不构成评审结论。

### 6.4 签署

| 项 | 值 |
| --- | --- |
| 结论（Accepted / Rejected） | Accepted（附注） |
| 评审人署名 | BryanTianjx |
| 日期 | 2026-11-29 |

> **签署附注**：形式化工具的**网络隔离**缺少仓库内可验证手段（见本 ADR §5 最后一行）。该边界不阻断本 ADR 结论，但任何依赖外部工具执行的结论必须标注隔离手段的验证状态。

### 签署来源与授权依据

- 签署人：BryanTianjx（项目维护者，本仓库 `git config user.name` 的作者身份）。
- 签署依据：维护者在本轮工程会话中明确指示「t_ddd55fe2 收口 签署」，
  授权按本 ADR「结论建议」节所建议的口径定稿。
- 结论口径：Accepted（附注）。
- 说明：「结论建议」是评审材料整理方给出的**建议**，不构成评审结论；
  本节所载结论、署名与日期由签署人本人作出并对其负责。
