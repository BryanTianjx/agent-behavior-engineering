# ABE-AUD-006 全面工程与安全审计 R1.0

| 属性 | 值 |
|---|---|
| 审计编号 | ABE-AUD-006 |
| 版本 | R1.0 |
| 日期 | 2026-12-27 |
| 仓库 | `BryanTianjx/agent-behavior-engineering` |
| 基线 | `main@a808e9caa16bd91263b484af10e6f89a95f4f92a` |
| 上轮基线 | ABE-AUD-005: `506146941cf7342706c75caee1da08c8fd1c9550` |
| 变更跨度 | main 比 AUD-005 基线前进 5 commits（四项 Dependabot 已入主线；本轮审计后追加 9 个整改 commit，尚未 push） |
| 审计状态 | Completed — Findings Open |
| 总体判定 | **NOT READY FOR PRODUCTION：主线 CI 未通过（3 个失败 Job，代码已修复待重跑验证）；信任回退边界、时间语义、持久化 ReplayGuard 部署配置、分支保护、独立复核仍存在缺口** |
| 方法 | GitHub 源码与文档静态审阅、GitHub Actions run/job 核验（Run #52122903055）、本地重现失败单元测试、开放 Issues 与 PR 状态复核 |

> 本报告以当前 main commit `a808e9caa16bd91263b484af10e6f89a95f4f92a` 为唯一代码事实基线。不把历史报告（ABE-AUD-005 及以前）中的失败继续当作当前事实；每项发现均按 `FIXED` / `CONFIRMED` / `DESIGN GAP` / `INSUFFICIENT EVIDENCE` / `REGRESSION` 分类，不与历史结论混淆。

---

## 1. 执行摘要

ABE 从架构原型推进到具备真实 Runtime 接入和部分可信证据验证能力的 Engineering Preview，但未达到可发布的 Production Candidate。核心架构方向成立（Canonical IR → Contract → Real Runtime → Runtime Event → Evidence → Consumer Verification → Conformance Verdict），但可信证据链、执行恢复、跨平台安全验证和工程验收之间尚未完全闭环。

本轮审计在 ABE-AUD-005 基线之上重新核验，发现：
- 上一轮的多项问题已得到实质修复（四项 Dependabot 已入主线；Trust 默认 `strict_no_verifier=true`；SQLite 持久化 ReplayGuard 已实现；时钟 Epoch 部分修复；Windows 错误码 681 映射；Hermes 真实 Runtime E2E 已有新提交）。
- 同时发现/确认新的安全边界问题：无身份 Runtime 仍可跃升至 `RuntimeObserved`（trust.rs 回退路径）、API 时钟异常 fail-open（routes.rs `now_unix`）、Collector `clock_source` 硬编码 "system"、Hermes 缺失时间戳填充 0。
- 工程治理层面：三份整改文档基线落后于当前 main，状态数据互相冲突（Pending Plan TESTED=8 与 Tracker TESTED=10）；分支保护已被删除（main 无任何保护）；`ABE-AUD-005` 仍标记为最新审计，基线远落后。

本轮代码层面已完成 9 个整改 commit（本地，未 push），覆盖 CI 阻塞项、P1 安全缺口、TD-007 负向测试、ADR-015 正式文档。待 push 触发 CI 重跑验证。

---

## 2. 发现分类与统计

| 分类 | 数量 | 说明 |
|---|---|---|
| FIXED | 9 | 本轮代码/文档已修复并 commit，待 push 后 CI 重跑验证 |
| PARTIALLY FIXED | 0 | — |
| REGRESSION | 0 | — |
| CONFIRMED | 5 | 确认仍存在，需后续修复或环境配置 |
| DESIGN GAP | 1 | 设计层面缺口，需架构决策 |
| INSUFFICIENT EVIDENCE | 4 | 证据不足，需独立复核或额外环境 |

---

## 3. FIXED — 本轮已修复（待 CI 重跑）

| ID | 发现 | 优先级 | 修复位置 | Commit | 建议 |
|---|---|---|---|---|---|
| F-01 | Hermes 退出码测试与实现契约不一致（`tool_exit_code` 结构化零值回退到文本扫描） | P0 | `crates/abe-cli/src/runtime_hermes.rs` | `9a87085a` | push 后触发 CI 重跑，确认 Format/Lint/Build/Test 全绿 |
| F-02 | Linux Storage mount-boundary 测试在无 namespace 能力 Runner 上 panic 而非 skip | P1 | `crates/abe-storage/tests/confinement_boundaries.rs` | `acbf6a19` | push 后触发 CI 重跑，确认 Storage Path Safety (ubuntu) 全绿 |
| F-03 | 无 producer identity 的 Runtime Evidence 仍可获得 `RuntimeObserved`（trust 回退边界） | P1 | `crates/abe-evidence/src/trust.rs:139-151` | `3b4a5eb3` | 新增负向测试 `runtime_without_identity_cannot_reach_runtime_observed` |
| F-04 | API 时钟不可用时返回 0（Unix Epoch），导致密钥有效期判断 fail-open | P1 | `crates/abe-api/src/routes.rs:149-154, 179` | `08473462` | `now_unix()` 改为 `Result`，时钟不可用返回 503 `clock_unavailable` |
| F-05 | Hermes 输入缺少 `timestamp` 时填充 0（伪造 Epoch） | P1 | `crates/abe-cli/src/runtime_hermes.rs:1217-1223` | `f9b721f4` | `timestamp_rfc3339(0)` 返回空字符串 |
| F-06 | Collector 5 处 + Hermes adapter 2 处 `clock_source` 硬编码 `Some("system")`，不可证实 | P1 | `crates/abe-conformance/src/collector.rs`, `crates/abe-cli/src/runtime_hermes.rs` | `a3c15661` | 改为 `None`（未知） |
| F-07 | 持久化 ReplayGuard 仅在测试中使用，无 API 层配置证据 | P1 | `crates/abe-api/tests/integration.rs` | `2d9ab78b` | 集成测试改用 `new_persistent()`；新增跨重启重放拒绝测试 |
| F-08 | TD-007 Evidence Integrity 缺少篡改/截断/重排负向测试 | P2 | `crates/abe-conformance/tests/negative_trajectories.rs` | `eb183e7a` | 新增 3 个单元测试，全部通过 |
| F-09 | TD-008 Provenance 可信性缺少“已断言 vs 已核验”正式分离文档 | P2 | `docs/adr/ABE-ADR-015-provenance-asserted-vs-verified.md` | `c5b4afbb` | 新建 ADR-015，定义 provenance 链已断言/已核验分离 |

---

## 4. CONFIRMED — 确认仍存在

| ID | 发现 | 优先级 | 证据 | 建议 |
|---|---|---|---|---|
| C-01 | 主线 CI 未通过：Format/Lint/Build/Test、Quality Gate (Deep)、Storage Path Safety (ubuntu-latest) 失败 | P0 | Run #52122903055，3 个失败 Job；Fuzz ×4 / Mutation 均 success | 推送 F-01/F-02 修复，触发 CI 重跑，确认全绿 |
| C-02 | Linux Storage 测试因 Runner 缺 user/mount namespace 权限无法执行（`unshare ... /proc/self/uid_map: Operation not permitted`） | P1 | CI 日志；非代码缺陷，环境能力不足 | 配置具备 namespace 能力的 Runner，或将 mount-boundary 测试拆分为专用环境测试；不直接跳过 |
| C-03 | 生产 API 的持久化 ReplayGuard 部署配置未确认（`abe-api` 为库 crate，无生产 `main` 入口；`Verifier::new()` 默认内存 Guard） | P1 | 源码检查：`verification.rs:631-651`，无 `new_persistent()` 生产调用点 | 在 API 启动入口使用 `new_persistent()`；检查 SQLite 文件路径与权限；服务重启后真实 API 级重放测试 |
| C-04 | Hermes E2E 独立复核 ABE-REV-020 裁定未返回；G1–G8 均为 `NOT ASSESSED` | P1 | 文档：`ABE-ASSURANCE-CLOSURE-REPORT.md`、`ABE-REMEDIATION-TRACKER-R1.md` | 等待独立复核方裁定，再申请登记表升级 |
| C-05 | main 分支无任何分支保护（ruleset 已删除，传统保护亦 404 "Branch not protected"） | P1 | GitHub API `rules/branches/main` 返回 `[]`，`branches/main/protection` 返回 404 | 配置 ruleset，启用 13 项 Required Status Checks、PR 审批、禁止 force-push（Issue #77） |

---

## 5. DESIGN GAP — 设计层面缺口

| ID | 发现 | 优先级 | 建议 |
|---|---|---|---|
| D-01 | `abe-api` 为纯库 crate，无生产二进制入口，无法在服务启动时配置 `Verifier::new_persistent()`；持久化 ReplayGuard 无法在生产路径上落地 | P1 | 增加 API 启动二进制入口（`src/main.rs`），在 `serve()` 前构造 `Verifier::new_persistent()` 并注入 `ApiState`；或在 `serve()` 内部按环境变量配置持久化 Guard |

---

## 6. INSUFFICIENT EVIDENCE — 证据不足

| ID | 发现 | 优先级 | 缺失证据 | 建议 |
|---|---|---|---|---|
| I-01 | Windows Symlink Swap 竞态验证（TD-017）及 Reparse Point 变体（TD-016 部分）未在 Windows 原生环境执行 | P1 | WS2 无法运行 Windows 原生测试；现有证据仅为 junction 负向 5/5 | 在 Windows 机器上执行 `cargo test -p abe-storage`，覆盖 symlink/reparse point 负向、写/删/改名 |
| I-02 | Hermes E2E 独立复核报告 ABE-REV-020 裁定未返回 | P1 | 复核于 2026-12-26 发起，裁定未返回 | 等待独立复核方签署，归档进 `docs/reviews/` |
| I-03 | 分支保护 Ruleset 实时配置未复核（已被删除） | P1 | GitHub API 确认 main 无保护 | 配置 ruleset 后用 `gh api repos/{owner}/{repo}/rules/branches/main` 逐项核对 |
| I-04 | Fuzz / Mutation 最终结论（CI Run #52122903055 检查时已 success，但需保留为最终证据） | P0 | CI 元数据显示 success | 保留 CI 工件作为最终证据，无需额外操作 |

---

## 7. 与 ABE-AUD-005 的差异对比

ABE-AUD-005 基线 `50614694...`，当前 main `a808e9ca...`。主要差异：

| 维度 | ABE-AUD-005（旧基线） | ABE-AUD-006（当前基线） |
|---|---|---|
| main HEAD | `506146941cf7342706c75caee1da08c8fd1c9550` | `a808e9caa16bd91263b484af10e6f89a95f4f92a` |
| CI 状态 | Mutation Gate 失败，主线 CI 不绿 | 3 个失败 Job（代码已修复待重跑），Fuzz/Mutation success |
| Trust 策略 | Producer 自报 RuntimeObserved 可提升（REST 路径） | 默认 `strict_no_verifier=true`，但无身份回退路径仍存（F-03 已修复代码，待重跑） |
| 时钟 Epoch | Collector 和 API 均存在 Epoch 回退 | Collector Epoch 已修复（F-05/F-06）；API `now_unix()` 已 fail-closed（F-04，待重跑） |
| ReplayGuard | 内存 Guard，无持久化证据 | SQLite 持久化已实现；集成测试已改用 `new_persistent()`（F-07，待重跑） |
| 分支保护 | main 无保护 | main 无保护（已被删除，Issue #77 未解决） |
| 审计基线 | ABE-AUD-005 为最新 | 本报告 ABE-AUD-006 取代，基线锁定当前 main |

---

## 8. 整改优先级建议

**Phase 1 — 恢复 CI（最高优先级，推送 F-01/F-02 后重跑）**

1. `git push origin main`，触发 GitHub Actions CI 重跑 Run #52122903055 的后续 run。
2. 确认 Format/Lint/Build/Test、Quality Gate (Deep)、Storage Path Safety (ubuntu) 全绿。
3. 等待 Fuzz / Mutation 全部结束并检查报告（已 success，保留工件）。
4. 重新运行完整主线 CI，确认全绿。

**Phase 2 — Trust 与时间语义（安全优先，代码已修复待重跑）**

1. 验证 F-03/F-04/F-05/F-06 在 CI 上全部通过。
2. 配置具备 namespace 能力的 Runner（C-02）。
3. 增加 API 层 `ClockUnavailable` 负向测试；增加启用 Verifier 时的负向测试。

**Phase 3 — Assurance 闭环**

1. 完成 Hermes E2E 独立复核（ABE-REV-020，C-04）。
2. 完成 Evidence Integrity 四类负向测试（F-08 已完成）。
3. 完成 Durable Execution 崩溃注入（TD-011~013，代码已有测试覆盖）。
4. 完成 Storage Symlink Swap / Reparse Point 验证（I-01，需 Windows 环境）。
5. 完成 SBOM、License、Toolchain、Release Evidence 复核（TD-019~023）。

**Phase 4 — 工程治理**

1. 三份整改文档基线已同步至当前 main（本报告 Phase 4-1 已完成）。
2. 本报告 ABE-AUD-006 取代 ABE-AUD-005 为最新审计；建议在 `docs/audits/README.md` 追加本报告条目。
3. 实时验证 Ruleset 与 Required Status Checks（C-05 / Issue #77）。
4. 清理重复和过期 Issues（#117 在 TUI-only 范围下可标记 Deferred / Out of Scope）。
5. 解决品牌规范与发布文档一致性（JIANMU/建木 品牌已于 2026-12-27 放弃，相关文档归档至 `docs/brand/archived/`，README 品牌标题已移除；后续品牌命名需重新进行全球商标冲突检索后另行决定）。

---

## 9. 验证证据边界

| 发现 | 证据等级 | 验证方式 |
|---|---|---|
| F-01 Hermes 退出码测试 | 已本地重现失败，修复后通过 | `cargo test -p abe-cli --lib runtime_hermes::tests::the_exit_code_is_read_from_the_reported_tool_output` |
| F-02 Linux Storage skip | 已本地验证不再 panic | `cargo test -p abe-storage --test confinement_boundaries negative_mount_boundary` |
| F-03 Trust 无身份回退 | 代码静态分析 + 25/25 trust 测试通过 | `cargo test -p abe-evidence --lib trust::tests` |
| F-04 API 时钟 fail-closed | 代码静态分析 + 18/18 abe-api 集成测试通过 | `cargo test -p abe-api --locked` |
| F-05 Hermes 时间戳 | 代码静态分析 + 11/11 abe-cli lib 测试通过 | `cargo test -p abe-cli --lib runtime_hermes::tests` |
| F-06 Collector clock_source | 代码静态分析 + abe-conformance / abe-cli 全绿 | `cargo test -p abe-conformance --locked` |
| F-07 持久化 ReplayGuard | 代码静态分析 + 跨重启重放拒绝测试通过 | `cargo test -p abe-api --test integration persistent_replay_guard` |
| F-08 TD-007 负向测试 | 19/19 negative_trajectories 测试通过 | `cargo test -p abe-conformance --test negative_trajectories` |
| C-01 CI 失败 | CI 元数据确认 | `gh api repos/.../actions/runs/52122903055/jobs` |
| C-05 分支保护 | GitHub API 确认 404 | `gh api repos/.../branches/main/protection` |

**未检查（Not checked）**：生产 API 启动入口（库 crate 无 main）、Windows 原生存储测试（I-01）、分支保护配置后的实时 Ruleset 核验（C-05）、Hermes E2E 独立复核裁定（C-04）。

---

## 10. 结论

本轮审计在 ABE-AUD-005 基线之上重新核验，确认实质性工程进展，但总体判定保持 **NOT READY FOR PRODUCTION**。当前阶段应定义为 **Engineering Preview — Assurance Hardening**。

下一阶段不应继续追求 Crate 数量、Backend 数量或界面数量，而应把现有架构的可信性证明做扎实：优先推送本地已修复的 9 个 commit 并取得 CI 全绿证据，再处理分支保护、持久化 ReplayGuard 部署、独立复核和跨平台存储验证。

---

### 附录：审计基线锁定

本报告基线锁定 `main@a808e9caa16bd91263b484af10e6f89a95f4f92a`。后续任何基于本报告的整改或复核，均应以此 commit 为事实参照，不得直接引用 ABE-AUD-005 或更早报告中的行号、CI 结论或发现编号作为当前事实。
