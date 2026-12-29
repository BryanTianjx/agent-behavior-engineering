# ABE-AUD-007 独立技术审计 R1.0

| 属性 | 值 |
|---|---|
| 审计编号 | ABE-AUD-007 |
| 版本 | R1.0 |
| 日期 | 2026-12-29 |
| 仓库 | `BryanTianjx/agent-behavior-engineering` |
| 基线 | `main@31c9e130750b2e37fa87240dbc19d6b47a0e10b0`（2026-12-28 13:09 UTC） |
| 仓库规模 | 22 个 Rust Crate / 827 个 Tree 条目 |
| 最新 CI | Run #223：18 个 Job，17 成功 / 1 失败（ADR Consistency Gate） |
| 审计方式 | 独立技术审计（Independent Technical Audit） |
| 审计状态 | Completed — Findings Open |
| 总体判定 | **NOT READY FOR PRODUCTION**：架构方向成立，可信闭环尚未完成 |

> 本轮不以既有阶段报告中的 PASS 结论作为审计依据，而是尽可能重新核验代码、配置、测试与实际实现。
> **审计边界：只审计，不修改源码，不创建 Commit，不 Push，不 Merge，不 Release。**

---

## 0. 审计口径

本轮严格区分三个层次，避免把「设计成立」「实现完成」「验证可信」混为一谈：

1. **设计正确性**：架构、领域模型、接口与技术路线是否合理。
2. **实现正确性**：代码是否真正实现了设计，是否存在虚假实现、绕过路径与边界缺陷。
3. **验证可信度**：测试是否覆盖真实风险，CI 是否能够证明实现符合要求。

---

## 1. 仓库基线核验

| 检查项 | 结果 |
| --- | --- |
| Format / Lint / Build / Test | PASS |
| Quality Gate (Deep) | PASS |
| Schema Fixtures | PASS |
| TLA+ Model Check | PASS |
| Alloy Model Check | PASS |
| Fuzz Testing（4 个 Parser） | PASS |
| Mutation Testing | PASS |
| Linux Storage Safety | PASS |
| Windows Storage Safety | PASS |
| Windows Clippy | PASS |
| Release Artifacts | PASS |
| **ADR Consistency Gate** | **FAIL** |

Run #223 的失败不是 Rust 编译或测试失败，而是 ADR-015 的 §5 提交哈希证据不符合一致性门禁。
审计时点存在两个相关开放 PR：PR #123（ADR-015 提交哈希修复）、PR #122（Alloy 历史说明修正）。
**两者在审计时点均未进入 main，其修复不可视为主线已完成。**

整改进度：仓库现有整改 Tracker 定义 28 项任务，本轮统计为
**11 OPEN / 0 IN_PROGRESS / 7 IMPLEMENTED / 10 TESTED / 0 VERIFIED / 0 CLOSED**。

> 关键区分：IMPLEMENTED = 已实现；TESTED = 实施方已有自动化测试证据；VERIFIED = 独立复核通过；
> CLOSED = 缺陷治理流程正式关闭。**审计时点无任何一项达到 VERIFIED 或 CLOSED**，
> 因此不得把「已实施 / 已测试」理解为「已独立验收」。

---

## 2. 审计发现清单

| 编号 | 发现 | 优先级 | 审计判定 |
| --- | --- | --- | --- |
| ABE-N01 | 主线 CI 仍然失败（ADR Consistency Gate） | P0 | 已确认 |
| ABE-N02 | 生产 API 的持久化 ReplayGuard 部署闭环未证实 | P1 | 需要复核 |
| ABE-N03 | Windows Reparse Point / Symlink 覆盖不完整 | P1 | 已记录限制 |
| ABE-N04 | Durable Execution 的幂等与部分完成恢复未闭环 | P1 | TD-011 ~ 013 仍 OPEN |
| ABE-N05 | Release Assurance 缺少独立复核 | P1 | TD-023 OPEN |
| ABE-N06 | 分支保护与 Required Checks 未形成可验证治理闭环 | P1 | TD-026 OPEN |
| ABE-N07 | 外部 Runtime 的实际强制执行能力不足 | P1 | 尚不能证明强制执行 |
| ABE-N08 | TUI 交付尚未实现 | P2 | 五项任务均 OPEN |
| ABE-N09 | Release Evidence 存在清单与实际证据完整性问题 | P1 | 已发现 |
| ABE-N10 | 多份审计、计划、Tracker 的基线存在不同步 | P1 | 已发现 |

**ABE-N09 的核心**：
`docs/assurance/remediation/evidence/release-assurance/manifest.json` 中四项制品的 SHA-256 字段
仍是 `PLACEHOLDER_PENDING_GIT_BLOB_HASH`，而同目录的文本清单已列出实际摘要。机器可读 Manifest
因此不能直接作为可验证的制品清单使用；不能因为文本报告中有摘要，就认定机器可读证据已经闭环。

---

## 3. 核心架构审计

### 3.1 架构主链

```
Canonical Behavior IR（唯一权威行为语义 / Schema / Domain Model）
  → MSC / SDL / BPMN Backend（派生模型，不反向修改 IR）
  → Compiler / Runtime Contract（行为约束编译与映射）
  → External Runtime / Reference Runtime（实际执行与事件采集）
  → Evidence / Provenance / Consumer Verification
  → Conformance / Assurance Verdict
```

**评价：总体方向正确。** 值得保留的设计边界：

1. Canonical IR 是唯一事实来源；
2. MSC / SDL / BPMN 是派生模型，不反向修改 IR；
3. ABE 不承担 Agent Loop、模型推理与调度职责；
4. Runtime Contract ≠ Runtime Enforcement；
5. Evidence Digest ≠ Producer 身份认证；
6. Consumer Verification 与 Producer Assertion 分离。

这使 ABE 能独立于 Hermes / Codex / Cursor 等 Agent Runtime 演进。
但**架构设计成立不等于完整执行闭环已经成立**。

### 3.2 分层评价

| 层级 | 当前评价 | 主要问题 |
| --- | --- | --- |
| Core / Domain | 良好 | 需要持续检查领域边界 |
| Canonical IR | 良好 | 需要进一步完善语义表达 |
| Schema / Validator | 良好 | 兼容性与负向测试持续扩展 |
| MSC / SDL / BPMN | 基本具备 | 完整语义映射仍需验证 |
| Petri Analysis | 基础能力具备 | 需要更完整的性质覆盖 |
| TLA+ / Alloy | 有执行适配器 | **尚未编码实际行为性质** |
| Compiler | 基础能力具备 | Contract 与外部执行闭环不足 |
| Reference Runtime | 已具备 | 不能代表真实 Runtime |
| Evidence | 已具备密码学基础 | **生产 ReplayGuard 配置存在缺口** |
| Conformance | 基础能力具备 | 需要更完整的独立证据闭环 |
| Storage | 工程基础较好 | Windows 特殊文件系统边界未完全验证 |
| API / CLI | 已具备 | 服务配置与生产安全治理需要加强 |
| TUI | 尚未实施 | 5 项任务均未开始 |

---

## 4. 重点技术问题

### 4.1 Evidence Trust：生产 ReplayGuard 没有使用持久化实现（P1 · 已确认）

仓库已实现 Ed25519 签名验证、Trust Anchor、Key ID / Version、撤销、过期、Payload Digest 重算、
Consumer Verification Receipt 与 SQLite ReplayGuard。但生产服务启动路径存在问题：

```rust
// crates/abe-cli/src/main.rs（审计时点）
state = state.with_verifier(std::sync::Arc::new(
    abe_evidence::verification::Verifier::new(ring),
));
```

`Verifier::new()` 默认使用 `InMemoryReplayGuard`，而 `Verifier::new_persistent(ring, path)`
虽然存在，却没有任何生产入口使用它。后果：服务重启后 Replay 记录丢失；多实例之间 Replay 状态
不共享；进程级内存保护不能提供生产环境的持久化防重放保证。

> **审计结论：SQLite ReplayGuard 已实现 ≠ 生产 API 已启用持久化 ReplayGuard。**

### 4.2 形式化验证：目前不能证明实际行为性质（P1 · 能力缺口）

TLA+ 投影与 Alloy 投影当前均为 `properties_encoded: false`：IR 中的性质与不变量作为注释保存，
不生成真实的 TLA+ Predicate 或 Alloy Assert / Check。

这是合理的安全设计（避免通过生成恒真性质制造虚假的验证成功），但结论必须明确：
**TLA+ / Alloy CI Job PASS，不代表 ABE 的行为性质已经通过形式化验证。**

当前能证明：投影可生成、外部工具可被调用、参数契约符合预期、工具输出可被解析、
UNKNOWN / TIMEOUT 等结果被正确处理。尚不能证明：所有状态迁移满足行为不变量、所有安全约束成立、
不存在违反行为契约的执行路径。

建议把 E3 拆为 **E3-A（工具链、投影与执行基础设施）** 与
**E3-B（实际性质编码、状态空间验证、反例映射）**；E3-B 完成前不得宣传完整的形式化行为验证能力。

### 4.3 Runtime Integration：真实采集不等于行为强制（P1 · 产品能力边界）

Hermes 集成已取得实质进展（真实进程、真实 stream-json 事件、真实 session ID、多 ToolCall 关联、
执行结果采集、异常恢复、Evidence 生成），但第三方 Runtime 能力矩阵仍记录：

| 能力 | 数量 |
| --- | --- |
| Enforced | 0 |
| Conditional | 3 |
| Native-unbound | 1 |
| Not-enforced | 4 |
| Unknown | 2 |

**目前不能认为 ABE 已经能够强制 Hermes 遵循 Runtime Contract。**
必须区分 Observation / Evidence / Verification / Conformance / **Enforcement** 五层，最后一层尚未形成完整证明。
这也是 ABE 应当保持 Runtime-independent 的原因。

### 4.4 Durable Execution：执行恢复没有闭环（P1 · 未完成）

| 任务 | 审计时点状态 |
| --- | --- |
| TD-010 崩溃一致性 | TESTED |
| TD-011 幂等恢复 | OPEN |
| TD-012 部分完成恢复 | OPEN |
| TD-013 外部副作用验证 | OPEN |
| TD-014 Indeterminate 状态 | TESTED |

**Exactly-once execution 不能仅靠本地事件去重实现**：如果外部工具已经执行成功、但 Runtime 在返回
结果前崩溃，ABE 无法仅凭本地记录判断副作用是否已发生。建议把恢复语义明确分为
Not Started / Dispatching / Outcome Unknown / Completed / Failed / Reconciliation Required，
并建立崩溃注入测试，区分 at-most-once、at-least-once 与真正具备外部幂等保障的执行。

### 4.5 Storage Safety：Windows 验证仍有缺口（P1 · 部分覆盖）

Linux 与 Windows 已有覆盖，Windows Junction 验证有实际运行证据；但目录符号链接变体、文件符号链接
变体、Symlink Swap 竞态、自定义 Reparse Tag、Cloud Placeholder、Volume Mount Point 均未完整覆盖，
部分用例因 `SeCreateSymbolicLinkPrivilege` 不可得而显式 SKIP。

**这不是测试失败，但也不能计为完整安全验证。** 建议保留现有实现，优先补充具备相应权限的
Windows 原生验证环境，不要为追求测试数量而删除边界测试。

---

## 5. Release Assurance 与工程治理审计

### 5.1 Release Evidence 存在真实性问题（P1 · 已确认）

`toolchain-locks.md` 声称 `tools/scripts/install-tool.sh` 与 `verify-tool.sh` **不存在**。
复核结论：**两个文件存在**，且在证据文件所声明的基线 commit
`465ccfb70e8677a1d096acbb857bda59dd52922a` 中就已存在——不是后来添加导致的���间差问题，
而是原始证据本身存在错误。

另有：Alloy README 仍声称 SHA-256 未锁定，但 `tools/alloy/tool.lock.json` 实际已包含 SHA-256。

**审计判断：TD-020 不能仅凭现有报告认定证据有效**，需要重新核对原始命令、脚本内容、锁文件与真实执行输出。

### 5.2 机器可读 Manifest 不完整（P1）

`manifest.json` 的四个产品摘要仍为 `PLACEHOLDER_PENDING_GIT_BLOB_HASH`，机器无法按该 Manifest
验证四个产物。建议：补齐真实 SHA-256；明确区分文件内容摘要与 Git Blob SHA；增加 Manifest Schema
校验；增加自动摘要复算；缺失摘要时直接失败。

### 5.3 文档一致性问题（P1）

| 文件 | 问题 |
| --- | --- |
| ABE-AUD-006 | 审计基线仍是 a808e9c，当前 main 已到 31c9e130 |
| Roadmap R1.0 | 仍引用旧的 ABE-AUD-003 和 PR #58 状态 |
| frontend README | 仍将 ADR-014 描述为 Under Review；仍描述 Web + TUI 双入口提案 |
| Alloy README | 仍描述 SHA-256 未锁定 |
| `runtime_hermes.rs` | 模块注释仍写 `clock_source=system`，实际代码使用 Hermes 或 None |

ABE-ADR-014 实际已 Accepted，并明确：当前阶段 TUI-only、Web UI 不属于当前阶段交付范围、
现有 Web 前端仅保留为历史 / 实验性资产、不建设桌面 GUI。因此这些文档需要统一，
但**不应恢复 Web UI 开发**。

### 5.4 分支保护（P1）

TD-026 仍为 OPEN。本轮 GitHub API 对实时分支保护读取返回权限错误，因此**没有**把历史报告中的
分支保护结论冒充为本轮实时核验结果。仍需维护者实际检查 Required Status Checks、PR 审批策略、
Force Push 限制、Branch Ruleset、管理员绕过权限。建议将分支治理列为发布前强制验收项。

---

## 6. 产品成熟度评估

当前阶段：**Engineering Preview — Assurance Hardening**。当前不具备 Production Ready 依据。

| 产品能力 | 成熟度判断 |
| --- | --- |
| 行为建模 | 基础成熟 |
| 多模型 Backend | 基础成熟 |
| Schema / Validation | 基础成熟 |
| 形式化验证 | 基础设施阶段 |
| Runtime Contract | 基础能力具备 |
| Evidence Trust | 需要生产配置整改 |
| Provenance | 待独立复核 |
| Durable Execution | 未闭环 |
| Runtime Enforcement | 未证明 |
| TUI | 未实施 |
| Release Assurance | 未闭环 |

**ABE 的主要问题已经不是 Rust Workspace 是否能构建，也不是有没有足够多的 Crate，而是：**
能否证明一个真实 Agent 的行为确实按照 Canonical IR 定义的契约执行，
并且这些证明可以由独立消费者重新验证。这是 ABE 从工程原型走向真正行为保障平台的关键。

---

## 7. 整改优先级与行动路线

原则：**不继续扩展功能数量，优先完成现有能力的可信闭环。**

### P0 — 主线恢复（当前阻断）

1. 处理 PR #123（ADR-015 提交哈希修复）。
2. 处理 PR #122（Alloy 历史说明修正）。
3. 重新运行 main 全量 CI。
4. 确认所有 Job 成功。
5. 核实 Required Checks 配置。

### P1 — 可信执行与证据闭环

1. 修复生产 ReplayGuard 持久化配置。
2. 重新核验 TD-020 工具链证据。
3. 修复 Release Manifest。
4. 完成 TD-011 / TD-012 / TD-013。
5. 补齐 Windows Reparse Point 与 Symlink 验证。
6. 完成 Hermes E2E 独立复核。
7. 完成 TD-023 Release Assurance 独立复核。

### P2 — 核心能力完善

1. TLA+ / Alloy 实际性质编码。
2. 完善 Runtime Enforcement 接入机制。
3. 完成 TUI-001 ~ TUI-005。
4. 清理 Roadmap、ADR、README 与审计报告的历史状态。
5. 完成跨平台与供应链发布验收。

### 最终发布门禁

- CI 全绿；
- 所有 P0 / P1 整改完成；
- 关键整改取得独立 VERIFIED 证据；
- 真实 Runtime 端到端符合性验证；
- 形式化验证能力声明与实际实现一致；
- Release Assurance 完成独立复核。

---

## 8. 最终审计结论

**NOT READY FOR PRODUCTION —— ABE：架构方向成立，可信闭环尚未完成。**

本轮确认的主要问题：1 项 P0 主线 CI 阻断；多项 P1 生产可信性与验证完整性缺口；
多项 P2 文档、TUI 与形式化能力建设任务；现有 Release Assurance 证据需要重新核验。

建议维持 **Engineering Preview — Assurance Hardening**，不进入 Production Candidate。

---

## 9. 本轮审计范围与限制

本轮实际完成：GitHub 当前 main 与 827 个 Tree 条目的结构核验；22 个 Crate 的 Workspace 架构核验；
关键 Trust、API、Runtime、Storage、Formal Methods 源码检查；CI Run #223 的 Job 状态与失败日志检查；
28 项整改 Tracker 检查；Release Assurance 原始证据与对应 Git 基线交叉核对；两个开放 PR 的状态检查；
TUI-only 架构决策与现有资产一致性检查。

**未**在本轮重新执行本地 `cargo test --workspace`、Mutation、Fuzz 或 Windows 原生测试：
测试通过结论引用的是远端 CI 与仓库已有证据，不代表本轮独立复跑。
审计执行边界为只读审计，不修改源码、不创建 Commit、不 Push、不 Merge、不 Release。

---

## 10. 整改响应

本轮发现的逐条处置（已修复 / 未修复 / 需外部条件 / 需独立复核）登记在
`docs/assurance/remediation/ABE-REMEDIATION-AUDIT-R2-RESPONSE.md`；
整改状态以 `docs/assurance/remediation/ABE-REMEDIATION-TRACKER-R1.md` 为唯一实时来源。
