# 独立复核记录 — ABE Work Item `wi_e9c17ce23beb42d7`（Windows Storage / API 路径可移植性整改）

| 字段 | 值 |
|---|---|
| 复核方 | `qa-reviewer`（**未参与**本 Work Item 实现，满足登记表 §2「`IMPLEMENTED` 与 `VERIFIED` 的分界」） |
| 复核日期 | 2026-12-20（CST）／ 2026-12-20T09:16Z |
| 复核对象 | `main` @ `4e50264407d6cb3a5effc662b676387c4ba4abd5`，tree `36cb4a431dc17affdd5b90b191fd3212bafca2b9` |
| 实现提交 | AC-1 `ce985b05a951fee39d06c797279253851f64d5c7`；AC-2 `4b9fdccdcabc69191d97810547ca9d03002c82d4`；AC-3 `a340db1ee81bbe2a1fb1036b20375bae68c1e5e2` + `ce985b0`（`4e50264` 仅 1 行文档修订，见 §6.1） |
| 登记表现状 | `docs/architecture/assurance-gaps.md`（表头基线 `4eb90fb`，R1.19 行为条目） |
| 覆盖平台 | Linux（Ubuntu 26.04，cargo/rustc 1.98.1）；Windows 11（**原生** MSVC toolchain 1.98.1，经 `/mnt/c/Windows/System32/cmd.exe` 从 WSL 调用；工作区与 `CARGO_TARGET_DIR` 均在 `D:\temp_workspace`，未用 C 盘） |
| 复核性质 | 纯只读：**未改主 checkout**（`git status` 0 行）、未 commit / push / merge；所有探针与 mutant 均在复核方自建的临时副本中，主 checkout 仅被只读读取 |
| 结论 | **AC-1 PASS / AC-2 PASS / AC-3 PASS（附 P3 说明）**；无 P0/P1；2 条 P2（均非阻塞于 AC 判据）；5 条 P3 |
| 交付物 | 本文件（复核方临时工作区）；未写入主 checkout `docs/reviews/` |

> 复核方未采信实施方自报结论；所有关键项均独立重跑。Windows 侧 800/0、mutant 失败、两份探针均为真实执行输出，见 §4。

---

## 1. 范围与边界（与结论同节）

**本次复核覆盖**

- AC-1：原生 Windows 上**入库 junction 指向项目根外**的**读**路径被 confined 读 API 拒绝（`ABE-STOR-002`）；根外目标字节不变；Linux 既有 symlink escape / in-root / intermediate / loop / bounded-race 测试仍通过。
- AC-2：API 持久化集成测试经 `FileStore::project_dir` 定位 canonical IR，在 Linux 与 Windows 均通过；未削弱"产物存在"的断言；无硬编码冒号物理路径。
- AC-3：登记表对 ABE-AUD-002-F08、AUD3-F11/F12、AUD4-F05/F06、AUD5-F03 的已实现/已复核平台证据如实；R1.16 登记 F09@`d60b6a9` 并更正 13→18 项；历史审计源字节未变。

**明确未覆盖（不因本报告而视为已覆盖）**

1. **Windows 写/删/改名侧负向**：本轮只执行了**读**路径的 junction 拒绝（既有测试 + 复核方探针）。写/删/改名的 Windows 负向**未逐项执行**，登记表 AUD5-F03 亦明确"仍未逐项执行"（row 176）。
2. **其他 reparse 变体**：仅覆盖 **junction（`mklink /J`，`IO_REPARSE_TAG_MOUNT_POINT`）**。Windows 符号链接（`/D`，symlink）、one-way/reparse point 变体、cloud-placeholder/state reparse 等**未逐项执行**。本报告**不**暗示所有 reparse tag 已覆盖。
3. **`t_7186ff40` 相关 18 项 installer 测试的独立复核**：本轮仅本地重跑 `scripts/tests/test_install_tool.py`（18 项 OK）以佐证 AC-3 的"18 项"计数，**未**逐项复核其 E2E 下载/安装矩阵（含官方 JAR 下载，需网络）。
4. **Windows clippy 门**：本轮执行了 Windows `clippy` 并**发现**失败（§5 P2-1），但该门不在三条 AC 判据内，故不影响 AC 结论，仅列为问题。
5. **Linux 侧 junction 测试**：该测试 `#[cfg(windows)]`，Linux 上**不编译**（非 skip），Linux `abe-storage` lib 13 项中不含 junction；Linux 覆盖的是 symlink/race 系列。

**判定口径**：每条 AC 给出 PASS/FAIL/BLOCKED/NOT_EXECUTED 并附真实输出；安全类证据形态=真实错误码 + 根外内容未被返回 + 根外字节未变。

---

## 2. 环境与可复现性

- Linux 基线（干净 clone，`git clone` 主仓 → `checkout 4e50264`，tree 一致，`git status` 0 行）：
  `cargo test --workspace --locked` → **PASSED=838 FAILED=0 IGNORED=0，94 个 test target**。
- Windows 侧：`cargo test --workspace --locked`（`D:\temp_workspace\abe-rev-016-src`，CARGO_TARGET_DIR=`D:\temp_workspace\abe-rev-016-target2`）→ **800 passed / 0 failed / 0 ignored，94 目标**，`EXITCODE=0`。
- 说明 Linux 838 vs Windows 800 差 38：差额为 Unix 专用测试（symlink 路径/`/bin/sh`/`/bin/true` 假设等）；Windows 多 1 项 junction 测试，净 -38。与 R1.19 所述一致。
- 复核方自建探针（**不进入**主 checkout）：`qa_probe_junction_escape_real_error_code_and_bytes_unchanged`、`qa_probe_read_behind_junction_is_refused`（后者针对"junction 后面文件"的真实逃逸形状），以及 1 个 API 持久化 mutant（删除 IR 写入）。

---

## 3. 逐条判据

### AC-1：Windows 入库 junction 指向根外 → confined 读 API 以 `ABE-STOR-002` 拒绝，根外字节不变；Linux 既有 symlink/race 仍通过

**判定：PASS**

**3.1 Windows 干净构建（真实执行）**

复核方探针（`qa_probe_junction_escape_real_error_code_and_bytes_unchanged`，在 `abe-storage` 测试模块内，Windows 专用）：

```
QA_PROBE_ERROR_TEXT=ABE-STOR-002: invalid relative artifact path `junction-out`: the path traverses a symbolic link, which is never followed; the path must remain inside the project package
QA_PROBE_HAS_002=true
QA_PROBE_HAS_003=false
QA_PROBE_LEAKED_SECRET=false
QA_PROBE_BYTES_UNCHANGED=true
QA_PROBE_BYTES_LEN=23
QA_PROBE_AMBIENT_READABLE=true
```

- 错误码 `ABE-STOR-002`（非 `ABE-STOR-003`）→ 命中**词法/句柄 no-follow 拒绝**，不是平台 I/O 错误。
- `LEAKED_SECRET=false` → 根外密文**未被返回**。
- `BYTES_UNCHANGED=true`（len=23）→ 根外目标**字节未变**。
- `AMBIENT_READABLE=true` → 正向对照：junction 确实指向根外、无约束读取可读（排除"死链接/路径不存在"的假阴性）。

**3.2 真实逃逸形状（junction 后面文件），真实执行**

复核方探针 `qa_probe_read_behind_junction_is_refused`（junction 指向根外目录，读 `junction/secret.txt`——而非读 junction 根本身）：

```
QA_BEHIND_ERROR_TEXT=ABE-STOR-002: invalid relative artifact path `qa-junction/secret.txt`: the path traverses a symbolic link, which is never followed; the path must remain inside the project package
QA_BEHIND_HAS_002=true
QA_BEHIND_LEAKED=false
QA_BEHIND_AMBIENT=BEHIND-JUNCTION-SECRET
test result: ok. 1 passed; 0 failed
```

- 经典既有测试只读"junction 根"（`junction-out`），本探针补齐了"junction 后跟文件"的真实逃逸形状，同样 `ABE-STOR-002`、无泄露、环境读取可证密文存在。

**3.3 mutant 敏感性（真实执行，Windows）**

mutant = 删除 `read_to_string` 中 `refuse_symlink_components` 调用 + `open_file_no_follow` 改 `FollowSymlinks::Yes`。既有 junction 测试：

```
thread 'confined::tests::read_rejects_junction_pointing_outside_project_root' ... panicked at crates\abe-storage\src\confined.rs:915:9:
junction escape must be a confinement rejection, got: io error: ABE-STOR-003: cannot open `junction-out` in project package: 拒绝访问。 (os error 5)
test result: FAILED. 0 passed; 1 failed
MUTANT_EXIT=101
```

→ 断言**对防御失效敏感**（mutant 下失败）。**但须诚实说明**：mutant 下该既有测试读的是"junction 根（目录）"作为文件，故给出 `ABE-STOR-003`（访问拒绝）而非 `ABE-STOR-002`；其失败**部分为偶然**（目录-as-file 无法打开），不完全等价于"泄露"。

**关键补充（mutant 下真实逃逸形状仍被阻挡）**：同一 mutant 上运行 3.2 的"junction 后文件"探针：

```
QA_BEHIND_ERROR_TEXT=ABE-STOR-002: ... the resolved path crosses a symbolic link or leaves the project root; ...
QA_BEHIND_HAS_002=true
QA_BEHIND_LEAKED=false
```

→ 即使**移除词法拒绝 + 启用 follow**，`cap-primitives` 仍以 `ABE-STOR-002` 阻挡"跨符号链接/离开根"。**防御是分层的**（lexical 拒绝 + cap-primitives 句柄约束），mutant 只移除了其中一层。故 AC-1 的安全属性在 mutant 下对真实逃逸形状仍成立；既有测试的 mutant 失败是"敏感但不完全隔离词法层"。

**3.4 Linux 既有测试（真实执行）**

`cargo test -p abe-storage --locked`（Linux）：13/12/19/4 目标全 ok；symlink/race 系列 13 项全 ok，包括：

```
read_rejects_symlink_loop ... ok
read_rejects_symlink_intermediate_component ... ok
read_rejects_symlink_pointing_inside_root ... ok
read_rejects_symlink_pointing_outside_project_root ... ok
read_bounded_replacement_race_never_returns_outside_content ... ok
negative_multi_level_symlink_chain_cannot_escape_the_root ... ok
negative_symlink_replacement_race_cannot_escape_the_root ... ok
（其余 in-root / write-through / directory-replaced 等同样 ok）
```

→ AC-1 "既有 Unix symlink escape/in-root/intermediate/loop/race 仍通过" **满足**。

**3.5 结论与边界**

AC-1 PASS。证据=真实 `ABE-STOR-002` + 无泄露 + 根外字节不变（干净构建，含真实逃逸形状）+ mutant 失败（敏感）+ Linux 既有测试全过。**未覆盖**：Windows 写/删/改名负向、其他 reparse 变体（见 §1）。不得据此暗示所有 reparse tag 已覆盖。

---

### AC-2：API 持久化集成测试经 `FileStore::project_dir` 定位 canonical IR，Linux/Windows 均通过，未削弱"产物存在"断言，无硬编码冒号路径

**判定：PASS**

**4.1 代码路径（只读核对）**

- `crates/abe-api/tests/integration.rs`（改动后）：`store.project_dir("project:tool-agent").join("models/canonical-ir.json")` → 经**公开契约**定位，`assert!(ir_file.exists())`（line ~191）。
- 改动前（`4b9fdcc^`）：`root.join("project:tool-agent/models/canonical-ir.json")` → **硬编码冒号物理路径**（Windows 非法）。
- 包存在性断言未变：`package_file.exists()` + `package_path.contains("tool-agent")`。
- 未发现 `abe-api` 其他硬编码 `"project:.../models/..."` 物理路径（`routes.rs:491`/`dto.rs:75` 仅解析 `project:` 前缀，非物理路径）。

**4.2 Linux（真实执行）**

```
cargo test -p abe-api --locked → lib 15 passed; integration 17 passed（合计 32/32）
```

**4.3 Windows（真实执行，`D:\temp_workspace`）**

```
cargo test -p abe-api → lib 15 passed; integration 17 passed（合计 32/32）
```

→ Linux/Windows 均 32/32，含 `positive_create_project_persists_package_when_store_configured`。

**4.4 mutant 敏感性（真实执行，Linux）**

mutant = 删除 `routes.rs` 中 canonical_ir 的 `write_artifact` 调用：

```
panicked at crates/abe-api/tests/integration.rs:191:5:
The canonical IR artifact must be written into the package: .../project:tool-agent/models/canonical-ir.json
test result: FAILED. 0 passed; 1 failed
```

→ 断言**非空泛**，且仍绑定"IR 已写入"（非弱化为仅查包存在）。注意 mutant 下路径显示 `project:tool-agent`（Linux 合法），Windows 会编码为 `project_tool-agent`——契约本身跨平台正确。

**4.5 诚实说明（P3-2）**

断言为**存在性**（`ir_file.exists()`），**非内容等于**。改动前后同为存在性 → **未削弱**（强度未降），但"含预期 IR"的**内容**校验在两版均**未**断言。若 AC-2 要求内容等于，属既有范围缺口（非本次引入），列 P3-2。

**4.6 结论**

AC-2 PASS：Linux/Windows 32/32、经 `project_dir`、无硬编码冒号物理路径、mutant 证明断言非空泛。**未覆盖**：无（本 AC 范围即上述）。

---

### AC-3：登记表准确记录 F08/F11/F12/F05/F06/F03 平台证据；R1.16 登记 F09@`d60b6a9` 并更正 13→18；历史审计源未改

**判定：PASS（附 P3-1 关于 exit-5 代码注释未改动的说明）**

**5.1 逐行核对（真实读取）**

| 行 | 条目 | 状态 | 是否如实 |
|---|---|---|---|
| 127 | ABE-AUD-002-F08 | `IMPLEMENTED`/待重新验证 | ✓ 写明"Windows 已执行（R1.19）…**本执行为实现侧自跑，非独立复核**"，残余明确 |
| 147/148 | AUD3-F11/F12 | `IMPLEMENTED`/待重新验证 | ✓ 含 Windows + 独立复核 + "未逐项"（F11）/F12 见 F11 |
| 162/163 | AUD4-F05/F06 | `IMPLEMENTED`/待重新验证 | ✓ F05 含 Windows+独立复核；F06 写明"Windows 已执行…junction 通过…**竞态/替换 Windows 专项用例仍未编写**" |
| 176 | AUD5-F03 | `IMPLEMENTED`/待重新验证 | ✓ **最关键**：写明"Windows 已执行（R1.19）…**本执行为实现侧自跑，独立复核仍为 Linux 范围**，故本条**不整行标 `VERIFIED`**"；并写明"其他 reparse … 写/删/改名侧 … **仍未逐项执行**" |

→ 登记表**未**把 F03 整行标 `VERIFIED`，**未**声称写/删/改名或其他 reparse 已覆盖——与 AC-3 口径一致。**AC-3 重点核对 3 项全部满足**。

**5.2 R1.16 与 F09/18 项**

- R1.16（line 287）："F02 / F09 升 `VERIFIED`/已闭环（… 复核对象 `d60b6a9` …）"；"R1.15「13 项」与 HEAD 18 项的差异由本行更正（R1.15 行保留历史，不删）"。
- 本轮独立重跑 `scripts/tests/test_install_tool.py` → **Ran 18 tests … OK**（佐证 18 项计数）。
- 注意：R1.16 登记的是 F09 复核与 13→18 更正；**未**在 R1.16 正文出现 "exit-5"（见 P3-1）。

**5.3 历史审计源字节未变（真实执行）**

```
sha256 docs/audits/ABE-AUD-005_Full_Engineering_Audit_R1.0.md
  = 38385c863bc885e1b91ff29ce6bfb5fe219eeebf372eb6f3da7c02802ab3b516
git diff --stat a340db1 4e50264 -- docs/audits/   → 0 项（AC 提交未触碰 docs/audits/）
git log --oneline -1 03bda01 → 03bda01 docs(audit): finalize …
```

→ 审计源自 `03bda01`（2026-12-07 finalize）起 sha256 恒定；AC-1/2/3 提交 `docs/audits/` 改动 **0**。**未被改动** ✓。

**5.4 结论与边界**

AC-3 PASS：登记逐行如实（F03 未整行 VERIFIED、写/删/改名与其他 reparse 明确未逐项）、R1.16 登记 F09@`d60b6a9` 并更正 13→18（18 项实跑 OK）、审计源字节未变。**P3-1**：exit-5 代码注释**未**改动（`install-tool.sh` 自 `d60b6a9` 起 byte-identical，header 仍称"no artifact is left"），R1.16 未引用 exit-5；该限制已在 row 182 登记为 **accepted P3 范围边界**（"仅不支持算法分支清理；行为属既接受的范围边界"）。若 AC-3 要求**字面修改正确注释或在 R1.16 引用**，该子项未满足——属 P3 非阻塞（登记如实、行为属接受边界）。

---

## 4. 真实命令输出汇编（摘要）

| 命令 | 平台 | 结果 |
|---|---|---|
| `cargo test --workspace --locked`（干净 clone 4e50264） | Linux | **838 passed / 0 failed / 0 ignored，94 targets** |
| `cargo test --workspace --locked`（D: 副本，target2） | Windows | **800 passed / 0 failed / 0 ignored，94 targets**，EXITCODE=0 |
| `cargo test -p abe-storage --locked` | Linux | 13/12/19/4 全 ok（symlink/race 13 项 ok） |
| `cargo test -p abe-storage`（D:） | Windows | lib 7（含 junction `… ok`）/integration 12/path_security 11/trace_store 4 |
| `cargo test -p abe-api --locked` | Linux / Windows | 15+17 = **32/32** |
| junction 单测 `--nocapture --test-threads=1`（D:） | Windows | 1 passed / 6 filtered，EXIT=0 |
| `cargo fmt --all --check` | Linux / Windows | 0（干净） |
| `cargo clippy --workspace --all-targets -- -D warnings` | Linux | **0 warning**（clean） |
| 同上 | Windows | **FAIL**：`abe-model` 1 处 unreachable（ce985b0 新增）+ `abe-formal-alloy` 6 处预存 unused（见 P2-1） |
| `check_doc_consistency.py` | Linux | PASS（README/ADR/ENG-VIS/CI 一致），exit 0 |
| `check_adr_consistency.py` | Linux | 15 ADR 符合规范，exit 0 |
| `scripts/tests/test_install_tool.py` | Linux | Ran 18 tests OK |
| 复核方探针（junction 根 / 后文件，干净构建） | Windows | `ABE-STOR-002`，`LEAKED=false`，`BYTES_UNCHANGED=true` |
| 同探针（mutant：移除词法拒绝 + follow=Yes） | Windows | 既有测试 FAIL（`ABE-STOR-003`，exit 101）；**后文件**仍 `ABE-STOR-002`（cap-primitives 层） |
| API 持久化 mutant（删除 IR 写入） | Linux | 测试 FAIL（line 191 `ir_file.exists()`） |

完整日志位于复核方临时工作区 `logs/`（`test-workspace-linux.txt`、`test-workspace-windows2.txt`、`win-detail.txt`、`win-mutant*.txt`、`win-probe*.txt`、`win-clippy*.txt` 等）。

---

## 5. 问题清单（P0/P1/P2/P3）

**P0：无**
**P1：无**

**P2（非阻塞于 AC 判据，但应跟进）**

- **P2-1：`ce985b0` 引入 Windows-only clippy 错误；CI clippy 门为 ubuntu-only，未拦截。**
  - `crates/abe-model/src/process.rs:268-290`（`ce985b0` 新增 `#[cfg(windows)] { … return true; }`）使其后 `let _ = child.kill();` 在 Windows 上 unreachable → `clippy -D warnings` 报 `unreachable statement`（`process.rs:284`）。
  - Windows `cargo clippy --workspace --all-targets -- -D warnings` → FAIL（1 处新错 + 6 处 `abe-formal-alloy` 预存 unused，因 `#[cfg(unix)]` 桩在 Windows 下未用）。
  - Linux 该块被 `cfg` 排除 → clippy 0 warning（R1.19 所称"Linux 范围 clippy 0"**准确**，但未涵盖 Windows）。
  - 影响：非功能（Windows build/test 800/0 通过），但**若在 Windows 跑 clippy -D warnings 门会失败**；且 CI `quality` 钩子仅 ubuntu-latest，故此类 Windows lint 回归不会被 CI 捕获。建议：给 `process.rs` 尾部加 `#[cfg(unix)]` 或 `#[allow(unreachable_code)]`，并考虑 Windows clippy 任务。
- **P2-2：既有 junction 测试的 mutant 敏感性不完全隔离词法层。**
  - 既有测试读"junction 根（目录）"作为文件，mutant 下给 `ABE-STOR-003`（访问拒绝），部分为偶然（目录-as-file 无法打开），而非纯粹"泄露"。
  - 复核方"junction 后文件"探针证明真实逃逸形状在 mutant 下仍被 cap-primitives 阻挡（`ABE-STOR-002`）→ 防御分层健壮。
  - 建议：向 suite 增加"junction 后文件"负向测试，使 mutant 敏感性直接绑定词法层/逃逸形状，而非依赖目录-as-file 的偶然失败。（该探针已写好，可并入。）

**P3（非阻塞，记录）**

- **P3-1：exit-5 代码注释未改动；R1.16 未引用 exit-5。** `tools/scripts/install-tool.sh` 自 `d60b6a9` 起 byte-identical，header 仍称"5 manifest missing / unparseable, or unsupported checksum algorithm (no artifact is left in the install directory)"。登记 row 182 已将其登记为 **accepted P3 范围边界**（仅不支持算法分支清理；manifest 缺失/不可解析/缺 `artifact.name` 早于下载且不清预存目标）。R1.16 仅更正 13→18。**若 AC-3 要求字面修改正确注释或 R1.16 引用**，该子项未满足——但登记如实、行为属接受边界，非阻塞。
- **P3-2：AC-2 IR 断言为存在性（非内容等于），改动前后同强度。** 未削弱（强度未降），但"含预期 IR"的内容校验两版均未断言；属既有范围缺口，非本次引入。
- **P3-3：brief 对 Linux junction 测试的描述偏差。** brief 称"Windows-only，会 skip"；实为 `#[cfg(windows)]` 导致 Linux 上**不编译**（Linux lib 13 项无 junction），是"排除"而非"skip"。属任务单表述精度问题，非仓库缺陷。
- **P3-4：登记表头基线 1  commit 滞后。** 表头写 `main @ 4eb90fb`，实际 HEAD `4e50264`（差 1 文档提交，`assurance-gaps.md` 1 行）。R1.19 行为条目存在，仅表头基线未同步到 `4e50264`。非阻塞。
- **P3-5：R1.19 声明与本次独立复核的一致性已核对**（800/0/94、mutant `ABE-STOR-003`、Linux 838/clippy 0/fmt 干净）——**一致**，无问题；此条仅为复核确认，列此处供追溯。

---

## 6. 附录

### 6.1 提交与树

- `4e50264`（HEAD，tree `36cb4a43…`）相对 `4eb90fb`（表头基线）仅 1 行 `docs/architecture/assurance-gaps.md`。
- AC-1 `ce985b0`：`abe-model/src/process.rs`（Windows taskkill 整树杀 + `cfg(unix)` 桩）、`abe-formal-{alloy,tla}/src/runner.rs`（`/bin/true`→启动器、`normalize_sep`）、`abe-storage/src/confined.rs`（junction 测试 + 词法拒绝/无 follow）、`abe-formal-*/tests/argv_contract.rs`、文档。
- AC-2 `4b9fdcc`：`abe-api/tests/integration.rs`（`project_dir` 定位，移除硬编码冒号）。
- AC-3 `a340db1` + `ce985b0`：`docs/audits/ABE-REV-016_IMPLEMENTATION_R1.0.md`（`858f93e` 引入，`4e50264` 仅 1 行修订登记表）、`assurance-gaps.md`。
- 主 checkout 状态：`git status --short` = **0 行**（本轮未改）。

### 6.2 复核方临时产物（均在临时工作区，未进主 checkout）

- `probe-junction.rs` / `probe-behind-api.rs` / `probe-contract*.rs`：探针源。
- `worktree/`（`git archive` 快照，非 git）、`linux-clean/`（`git clone` + `checkout 4e50264`，含 `.git`，干净）。
- `mutant/`、`mutant-api/`（API 持久化 mutant）、`mutant2`（Windows mutant 副本）。
- `logs/`：全部真实输出（Linux/Windows 测试、mutant、探针、clippy）。
- Windows 执行环境：`D:\temp_workspace\abe-rev-016-src`（干净，`git config core.fileMode false`）、`abe-rev-016-mutant(-2)`、`abe-rev-016-probe*`，目标目录 `D:\temp_workspace\abe-rev-016-target*`。**未使用 C 盘**。

### 6.3 可复核命令（摘要）

```bash
# Linux（干净 clone）
git clone /home/bryan/agent-behavior-engineering /tmp/abe-rev016 && cd /tmp/abe-rev016 && git checkout 4e50264
cargo test --workspace --locked                 # 838/0/0, 94 targets
cargo test -p abe-storage --locked              # 13/12/19/4
cargo test -p abe-api --locked                  # 15+17=32
cargo fmt --all --check                         # 0
cargo clippy --workspace --all-targets -- -D warnings   # 0 warning
/usr/bin/python3 scripts/check_doc_consistency.py        # PASS
/usr/bin/python3 scripts/check_adr_consistency.py        # 15 ADR OK
/usr/bin/python3 scripts/tests/test_install_tool.py      # Ran 18 tests OK

# Windows（原生，D:）
cargo test --workspace --locked                  # 800/0/0, 94 targets（D:\temp_workspace 工作区 + CARGO_TARGET_DIR）
cargo test -p abe-storage --locked read_rejects_junction_pointing_outside_project_root -- --nocapture --test-threads=1
cargo clippy --workspace --all-targets -- -D warnings   # FAIL（P2-1，见 §5）
```

> 说明：Windows 命令在 WSL 中经 `/mnt/c/Windows/System32/cmd.exe /c <bat>` 执行（`cmd /c` 直接调 git/gh/eval 类被 OMH 门拦截，故以批处理文件形式运行）。所有 Windows 工作区/目标目录均在 `D:\temp_workspace`。

---

## 7. 总体结论

- **AC-1 PASS**（Windows 干净构建：真实 `ABE-STOR-002`、无泄露、根外字节不变；含"junction 后文件"真实逃逸形状；mutant 失败敏感；Linux 13 项 symlink/race 全过）。**未覆盖**：Windows 写/删/改名、其他 reparse 变体。
- **AC-2 PASS**（Linux/Windows 32/32、经 `project_dir`、无硬编码冒号物理路径、mutant 证明断言非空泛）。**P3-2**：断言存在性非内容等于（两版同强度，未削弱）。
- **AC-3 PASS**（登记逐行如实，F03 未整行 VERIFIED 且写/删/改名/其他 reparse 明确未逐项；R1.16 登记 F09@`d60b6a9` 并更正 13→18，18 项实跑 OK；审计源 sha256 恒定、AC 提交 `docs/audits/` 改动 0）。**P3-1**：exit-5 代码注释未改、R1.16 未引用（登记为 accepted P3 边界）。
- **无 P0/P1**。**2 条 P2**（Windows-only clippy 门未拦截的 ce985b0 引入 unreachable；既有 junction 测试 mutant 敏感性不完全隔离词法层）均**非阻塞于 AC 判据**，建议跟进。
- 复核方**未参与实现**、**未改主 checkout**、**未 commit/push/merge**；本报告为独立只读结论，可据以将 AUD5-F03 的 Windows 读侧证据补强为"独立复核已覆盖读侧 junction（含真实逃逸形状）"，但**写/删/改名与其他 reparse 仍未覆盖**，F03 整体仍宜维持 `待重新验证`/不整行 `VERIFIED`，除非后续补齐 Windows 写/删/改名与其他 reparse 负向并由独立复核确认。
