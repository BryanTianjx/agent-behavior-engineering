---
文档类型：工作包证据说明
工作包：P3 · Storage Safety 与 Windows 原生验证
任务：ABE-TD-015 ~ 018
建立日期：2026-12-26
更新日期：2026-12-28
状态：部分归档（TD-016 / TD-017 部分覆盖）
---

# P3 · Storage Safety 与 Windows 原生验证 · 证据区

本目录是 ABE-TD-015 ~ 018 的**实施侧证据**归档区。规范见
[`../README.md`](../README.md)（可复跑 / 可校验 / 不粉饰 三条硬规则）与
[`../../ABE-REMEDIATION-PLAN-R1.md`](../../ABE-REMEDIATION-PLAN-R1.md) §8。

## 产物清单

| 文件 | 任务 | 说明 |
| --- | --- | --- |
| `ABE-TD-016-017-reparse-windows.out` | TD-016 / TD-017 | Windows 原生 `cargo test` 完整输出（10 passed / 0 failed） |
| `ABE-TD-016-017-reparse-windows-run2.out` | TD-016 / TD-017 | 第二次独立运行（可重复性证据） |
| `ABE-TD-016-017-storage-suite-windows.out` | TD-016 / TD-017 | 全 `abe-storage` 套件（58 passed / 0 failed，8 块） |
| `ABE-TD-016-017-linux-build-gate.out` | TD-016 / TD-017 | **Linux 构建门禁**：新测试目标在 Linux 上编译通过（0 测试，因文件带 `#![cfg(windows)]` crate 级门禁）+ Linux clippy exit 0 + Linux 全套 60 passed / 0 failed |
| `ABE-TD-016-017-mutation-base-windows.out` | TD-016 | mutation 基线（无变异）：10 passed / 0 failed |
| `ABE-TD-016-017-mutation-dir-follow-windows.out` | TD-016 | **目录 no-follow（根路径）**：**exit 101 / 9 passed / 1 FAILED** ← AC-3 证据 |
| `ABE-TD-016-017-mutation-file-follow-windows.out` | TD-016 | 文件 no-follow：exit 0 / 10 passed |
| `ABE-TD-016-017-mutation-reparse-check-windows.out` | TD-016 | reparse 属性检查：exit 0 / 10 passed |
| `ABE-TD-016-017-mutation-lexical-windows.out` | TD-016 | 词法遍历层：exit 0 / 10 passed |
| `ABE-TD-016-017-mutation-combined-windows.out` | TD-016 | **四层组合**：**exit 101 / 9 passed / 1 FAILED** ← AC-3 证据 |
| `reparse-matrix.md` | TD-016 | reparse 变体矩阵：逐变体期望结论 / 实测结果 / 未覆盖清单 |
| `symlink-swap-runs.md` | TD-017 | 竞态重复执行统计 + mutation 敏感性 + 已登记缺口 |
| `windows-env-fingerprint.md` | TD-016 / TD-017 | OS / 工具链 / 权限 / reparse point 能力指纹 |
| `manifest.json` | TD-015 ~ 018 | 机器可读清单（命令 / 退出码 / sha256 / limitations） |

## 预期但尚未产出的产物

- `ABE-TD-015-junction-windows.out` — TD-015 的原始输出本轮**未重新归档**；
  基线 `manifest.json` 中记录的 TD-015 证据来自 2026-12-26 的 `D:\abe-td015` 检出。
  本轮未复跑 TD-015 的 junction 用例（TD-015 已 TESTED，不在本任务范围）。
- `cross-platform-diff.md` — TD-018 产物，不在本任务范围。
- `ABE-WINDOWS-STORAGE-SAFETY-REPORT-R1.0.md` — 工作包报告，待 TD-016 ~ 018 齐备后汇总。

## 当前状态

| 项 | 值 |
| --- | --- |
| 已归档任务数 | **3**（TD-015；TD-016 / TD-017 **部分覆盖**） |
| 已产出 `manifest.json` | **是** |
| TD-015 实测结果 | junction 负向 **5/5 通过**；`cargo test --workspace` **873 passed / 0 failed**（exit 0）；clippy **0 诊断** |
| TD-016 实测结果 | **部分覆盖**：one-way junction（`IO_REPARSE_TAG_LX_SYMLINK`）变体真实执行并被拒绝（`ABE-STOR-004` / `ABE-STOR-002`）；目录/文件符号链接 **显式 SKIP**（`raw_os_error=1314`） |
| TD-017 实测结果 | **部分覆盖**：junction 换入竞态真实执行（200 写 × 多次独立运行，零逃逸，含正向对照）；5 个符号链接竞态/负向用例 **显式 SKIP** |
| 全 `abe-storage` 套件 | **58 passed / 0 failed / 0 ignored**（8 个 test result 块），exit 0 |
| clippy / fmt | `cargo clippy -p abe-storage --all-targets --locked -- -D warnings` → exit 0；`cargo fmt --all --check` → exit 0 |
| Linux 构建门禁 | **已修** —— 测试文件带 crate 级 `#![cfg(windows)]`，在 Linux 上编译通过并报 0 测试；Linux clippy exit 0；Linux 全 `abe-storage` 套件 60 passed / 0 failed。（**修前**：Linux 上 `error[E0425]: cannot find function fixture_root in this scope` —— 共享的 `TempRoot` 调用了仅 Windows 存在的 `fixture_root()`，会让 Ubuntu CI job 变红） |
| 逐项 mutation（AC-3） | **达成**：关闭根路径 no-follow（`ABE_MUTATE_FOLLOW_SYMLINKS`）或组合关闭四层 → 存储根用例**必须失败**（exit 101 / 9 passed / 1 FAILED）；属性检查与词法层单独关闭不致失败（根拒绝的必要条件是根路径 no-follow 打开） |
| 可重复性 | 连续 3 次运行，SKIP 计数恒为 **7**，存储根用例每次真实执行 |
| 独立复核报告 | **未开始** —— 本目录是**实施侧**执行，按登记表 §7 规则 1 / 6 **不能**自行关闭任何行 |

### 已登记缺口（不得以"用例通过"掩盖）

1. TD-016 的符号链接变体、TD-017 的符号链接竞态变体均 **SKIP**（权限阻塞）。
2. one-way junction 只验证**拒绝路径**；"跟随后逃逸"路径需原生符号链接。
3. **路径分量用例与竞态用例对 mutation 不敏感**（断言安全属性，拒绝会迁移到另一层）。AC-3 仅对存储根用例成立。
4. 竞态真实交换次数仅个位数到十位数（`mklink /J` 为进程启动）。
5. 未覆盖 reparse 类型：自定义 tag、cloud placeholder、volume mount point。
6. **WSL 桥接在负载下不稳定**（实测 `WSAETIMEDOUT`）；已加 4 次重试 + fixture 落在快速 DrvFs 卷，CI 上仍须检查 SKIP 计数而非仅看退出码。
7. **G4 Storage Safety 不得裁定。**
8. **`scripts/check_adr_consistency.py` 在本分支上 exit 1 —— 上游既有缺陷，非本工作包回归。** 同一门禁在基线 `c759d257` 上以**完全相同的 3 条错误**失败：`docs/adr/ABE-ADR-015-provenance-asserted-vs-verified.md` §5 的三行（`ChainLink.verified` / `ChainLink.source_kind` / `ChainVerdict::Verified`）在「提交哈希」列填了占位符 `—`，而门禁要求 `Implemented` 行携带真实 commit。ADR-015 由上游 `c5b4afb` 引入；本工作包 `git diff c759d257..HEAD -- docs/adr/` 为空，未触碰任何 ADR 文件。修复 ADR-015 超出 TD-016/TD-017 范围，**刻意未做**，另按 ABE-TD-024 类（main 上治理门禁红）单独跟踪。

### 基线与 rebase

- 实测基线：`a808e9caa16bd91263b484af10e6f89a95f4f92a`（含 `ae4e50f` —— TD-015 的 681 → `ABE-STOR-004` 映射，TD-016 存储根用例直接依赖该行为）。
- 提交前已 rebase 到上游最新 `c759d257d04a0056ef54024b17531cce288a1e7e`（GitHub `main`），**无冲突**：上游对该 tracker 文件的改动仅是头部「基线 commit」字段，与 TD-016/TD-017 行无重叠。rebase 后 blob 与 sha256 全部不变（`MISMATCHES AFTER REBASE: 0`）。

> 独立复核方**不得**把实施侧证据当作复核结论；复核结论必须落在
> `docs/reviews/` 并登记进 `docs/reviews/README.md` 清单。
