# ABE-REV-012 / AUD5-F03 独立复核记录 R1.0 — Storage 句柄级 no-follow 读路径

| 属性 | 内容 |
| --- | --- |
| 文档标识 | `ABE-REV-012-F03-IR` |
| 文档路径 | `docs/reviews/ABE-REV-012-F03-INDEPENDENT-REVIEW_R1.0.md` |
| 文档类型 | 独立复核记录（Independent Review Record）—— 不是审计报告，不是实施报告 |
| 复核对象 | `6ab501c`（merge；代码与 `014a4a2` 完全一致：`git diff 014a4a2 6ab501c -- crates/` 为空） |
| 被复核提交 sha | `014a4a2`（实施）/ `6ab501c`（merge）；tree `ec7420eb1a091a86aec0216c96d5e8115ec3d674` |
| 复核方 | `qa-reviewer`（**未参与**该条目的实现，满足登记表 §2「`IMPLEMENTED` 与 `VERIFIED` 的分界」） |
| 复核卡 | `t_b15fc085`（ABE 看板 `abe`） |
| 复核日期 | 2026-12-18 |
| 复核范围 | **仅 Linux 执行范围**（本机为 WSL2 Ubuntu，无 MSVC/mingw Windows 工具链） |
| 结论 | **PASS（Linux 执行范围）；P0/P1/P2 = 0，P3 = 2（非阻塞）** |
| 登记条目 | `docs/architecture/assurance-gaps.md` §4.5 `AUD5-F03`（P1） |

---

## 1. 为什么是独立复核

登记表的实现者与复核者分离要求来自 `docs/architecture/assurance-gaps.md` §2：
`IMPLEMENTED` 只看代码在不在，`VERIFIED` 要求复核方**没有参与该条目的实现**。

- 实施方：`software-engineer`（提交 `014a4a2`，合并为 `6ab501c`）。
- 复核方：`qa-reviewer`，在独立 detached worktree 与独占 `CARGO_TARGET_DIR` 中执行，
  未修改被审查仓库（复核时 `git status` 为 0 行）。
- 复核方未采信实施方自报结论，全部关键项独立重跑。

## 2. 复核判定

### 2.1 关键验证（独立重跑）

| 检查 | 实测结果 |
| --- | --- |
| `cargo fmt --all -- --check` | 退出 0 |
| `cargo clippy -p abe-storage --all-targets -- -D warnings` | 退出 0，0 warning |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 退出 0，0 warning（全 workspace） |
| `cargo test --workspace --locked` | **853 passed / 0 failed**（含本次 15 项独立对抗测试）；交付物自身 838 passed / 0 failed |
| `cargo test --locked -p abe-storage -p abe-conformance` | 退出 0，17 个测试目标全部 ok（abe-storage：lib 13 + 独立 15 + integration 12 + path_security 19 + trace_store 4；abe-conformance：125/22/4/11/5/16/10/9/5/11） |
| `PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s scripts/tests` | 42 项 OK，退出 0 |
| `cargo test -p abe-storage --locked` | 3/3 通过 |
| tree 校验 | `git rev-parse 6ab501c^{tree}` = `ec7420eb1a091a86aec0216c96d5e8115ec3d674`，与复核任务卡指定 tree 一致 |

### 2.2 15 项独立对抗测试（复核方自建，未提交进交付物）

外指向 symlink / 内指向 symlink / 中间分量 symlink / 符号链接环 / 悬空 symlink、
final 分量并发替换 / 父目录并发替换 / 项目目录被替换（持有句柄仍读原 inode、新 open 拒绝）、
经 symlink 写 / 删 / 改拒绝、硬链接接受风险、非 UTF-8、词法门禁。

4 次独立全量运行 + 1 次 workspace 运行全部通过。

### 2.3 被复核的实现事实

- `read_to_string` / `read` 仅接受 `&Dir`（`crates/abe-storage/src/confined.rs:336` / `:349`）。
- 打开路径为 `Dir::open_with` + `FollowSymlinks::No`（`:378-391`），即 cap-primitives 4.0.3 的
  `O_NOFOLLOW` + openat2 `RESOLVE_BENEATH`；旧的环境绝对路径 `std::fs::File::open(&full_path)`
  与忽略 `_dir` 的签名**已移除**。
- 写 / 删 / 改名同样改为句柄相对（`:403` / `:501` / `:513`）。

## 3. P3 观察（非阻塞，不影响验收）

| ID | 问题 | 位置 |
| --- | --- | --- |
| QA-001 | 注释称 Windows 下 cap-primitives「不设置 `FILE_FLAG_OPEN_REPARSE_POINT`」，实际会设置（cap-primitives-4.0.3 `windows/fs/oflags.rs:25-33` + post-open 检查），且与同文件 `:872-880` 的测试注释自相矛盾。不影响 Linux 行为。 | `crates/abe-storage/src/confined.rs:366-368` |
| QA-002 | 模块策略称 `.` 分量被拒绝，但 `Path::components()` 会归一化**内部** `.`（实测 `"a/./b"` → `[Normal("a"), Normal("b")]`），因此存储路径与解析路径不字节一致。自 #34 起既有，**非** `014a4a2` 引入；无 confinement 影响。 | `crates/abe-storage/src/confined.rs`（策略段与 `Component::CurDir` 分支） |

## 4. 范围限制（必须随结论一并引用）

- **Windows 负向覆盖（junction / 其他 reparse point）未执行**：复核环境为 WSL2 Ubuntu，
  无 MSVC/mingw Windows 工具链；正向用例由 CI matrix（`Storage Path Safety (windows-latest)`）覆盖。
- 该限制由独立卡 `t_67eb07f2`（Windows Storage 全量与负向回归）跟踪。
- 因此本记录**不构成**「Windows reparse 隔离已验证」的证据；
  `AUD5-F03` 不得整行标为「已闭环」，只能记为「Linux 复核通过 / Windows 未执行」。

## 5. 复核方建议（非阻塞）

1. 更正 QA-001 的注释。
2. 处理 QA-002：或在词法层拒绝内部 `.`，或修改策略/注释并补测试。
3. 考虑把 4 项互补用例上游化（父目录竞态、项目目录替换、经中间 symlink 写/改名、只删链接本体）。
4. 按登记表维护规则 1 更新 `AUD5-F03` 行（已完成，见登记表 R1.16）。

## 6. 原始交接的归档说明

复核执行时生成的原始报告 `ABE-AUD-005-F03-QA-REPORT.md` 写在复核方的临时工作区
（`/home/bryan/abe-qa-build/qa-f03/`），该临时目录已被清理，原件未随交付物入库。
本文档是**看板卡 `t_b15fc085` 上复核方结构化交接的原样归档**（含全部复核结论、
实测数字与 P3 条目），内容与原件一致；原件缺失这一事实本身在此登记，不作隐去。

## 7. 可复核命令

```bash
# 被复核实现与本记录所述提交一致
git diff 014a4a2 6ab501c -- crates/            # 期望无输出
git rev-parse 6ab501c^{tree}                  # 期望 ec7420eb1a091a86aec0216c96d5e8115ec3d674
git diff 6ab501c HEAD -- crates/ scripts/ .github/ Cargo.toml Cargo.lock   # 期望无输出（后续提交仅 docs）

# 复核方记录的实测基线（当前 main）
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s scripts/tests
```
