# TD-016 · Windows Reparse Point 变体矩阵

**基线**：`a808e9caa16bd91263b484af10e6f89a95f4f92a`（main，含 TD-015 修复后的
`ae4e50f fix(storage): map Windows symlink-root error 681 to ABE-STOR-004`）
**执行环境**：Windows 11 原生（25H2, build 26200.10251），`x86_64-pc-windows-msvc`
**执行命令**：
`cargo test -p abe-storage --test windows_reparse_boundaries -- --nocapture`
**结果**：`test result: ok. 10 passed; 0 failed; 0 ignored`
**原始输出**：`ABE-TD-016-017-reparse-windows.out`

---

## 1. 核心原则

Junction、symlink、其他 reparse point **不是完全等价的路径对象**。
TD-015 只证明 junction 负向通过；本矩阵不把该结论外推到其它变体。

每种变体有**独立用例**和**明确期望结论**（`ReparseConclusion` 枚举）。
「显式不支持」必须**失败关闭**，不得静默放行。

---

## 2. 变体矩阵

| # | 变体 | 创建方式 | 需要权限 | 用例 | 期望结论 | 本次实测 | 诊断码 |
|---|------|---------|---------|------|---------|---------|--------|
| 1 | 目录符号链接（存储根） | `symlink_dir` | Developer Mode / 管理员 | `td016_directory_symlink_storage_root_is_refused` | 拒绝 | **SKIP**（os error 1314） | — |
| 2 | 文件符号链接（项目目录） | `symlink_file` | Developer Mode / 管理员 | `td016_file_symlink_project_directory_is_refused` | 拒绝 | **SKIP**（os error 1314） | — |
| 3 | One-Way Junction（项目内路径分量） | `IO_REPARSE_TAG_LX_SYMLINK`（经 WSL 创建） | **无** | `td016_one_way_junction_inside_the_project_is_refused` | 拒绝 | **PASS** | `ABE-STOR-002` |
| 3b | One-Way Junction（存储根） | 同上 | **无** | `td016_one_way_junction_storage_root_is_refused` | 拒绝 | **PASS** | `ABE-STOR-004` |
| 4 | 文件符号链接（项目内路径分量） | `symlink_file` | Developer Mode / 管理员 | `td017_write_through_an_existing_symlink_is_refused` 等 | 拒绝 | **SKIP**（os error 1314） | — |
| 5 | 自定义（非 Microsoft）reparse tag | `FSCTL_ADD_REPARSE_POINT` | 需 `unsafe`（workspace forbid） | — | 拒绝 | **未覆盖** | — |

### 2.1 逐条说明

**#1 / #2 / #4 —— 需要 Developer Mode 的原生符号链接**

本机 Developer Mode 的 HKLM 键不存在：

```
reg query "HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock"
→ 错误: 系统找不到指定的注册表项或值。
```

`std::os::windows::fs::symlink_file` / `symlink_dir` 因此返回
`raw_os_error=1314`（`ERROR_PRIVILEGE_NOT_HELD`，"客户端没有所需的特权"）。
UAC 提权也被系统拒绝（`ShellExecuteW(runas)` → `rc=5`）。

这三个用例**显式打印 `ABE-STORAGE-SKIP` 并返回**，不计入通过。
它们在具备权限的机器上会真正执行。

**#3 / #3b —— One-Way Junction（本次的核心新增覆盖）**

这是本次唯一**在无管理员权限下真正执行**的 reparse 变体，且它是
TD-016 明确点名的变体。

关键实测事实：WSL 在 `/mnt/d`（DrvFs）上用 `ln -s` 创建的符号链接，
在 **Windows 原生侧**是一个真实的 NTFS reparse point：

```
std::fs::symlink_metadata(link).file_type().is_symlink()  == true
metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0   (0x420)
```

因此 ABE 的两层防御都能被真实触发，诊断码分别为：

- 存储根场景 → `ABE-STOR-004`（"the storage root is a symbolic link, which is never followed"）
- 项目内路径分量场景 → `ABE-STOR-002`（"the path traverses a symbolic link, which is never followed"）

**已记录的边界**：DrvFs one-way junction 存储的是 WSL 形式的目标
（`/mnt/d/...`），**Windows 侧无法解析**（读取报 os error 1920）。
因此该变体验证的是**拒绝路径**，不能验证"跟随后逃逸"路径。
后者需要 Windows 原生符号链接（#1 / #2 / #4）。

**#5 —— 自定义 reparse tag**

未能覆盖，原因有二，均为硬约束：

1. workspace 设定 `[workspace.lints.rust] unsafe_code = "forbid"`，
   加上 crate 根的 `#![forbid(unsafe_code)]`，测试文件**不得**直接调用
   `FSCTL_ADD_REPARSE_POINT`（该 API 需要 `unsafe`）。
2. 即便允许 `unsafe`，`FSCTL_ADD_REPARSE_POINT` 配合非 Microsoft tag
   需要已注册的 GUID，本机无该注册。

**这是本项已知的未覆盖范围，不是"安全"的结论。**

---

## 3. 未覆盖的 reparse 类型（逐条列出）

| 类型 | 未覆盖原因 |
|------|-----------|
| 目录符号链接 / 文件符号链接 | 需要 `SeCreateSymbolicLinkPrivilege`；本机 Developer Mode 未启用，UAC 提权被拒 |
| Cloud placeholder（`IO_REPARSE_TAG_WCI` / `WCI2`） | 需要 OneDrive 云文件占位符环境；本机无该环境 |
| 自定义（非 Microsoft）reparse tag | workspace `unsafe_code = "forbid"`；且需已注册 GUID |
| `IO_REPARSE_TAG_APPEXECLINK` | 同上（`unsafe` + 需专用应用） |
| 挂载点 reparse（volume mount point） | 需要 `FSCTL_SET_VOLUME_MOUNT_POINT` 与卷管理权限 |
| WSL `drvfs` 之外的 LX tag 变体 | 需 `unsafe` 构造 |

---

## 4. Mutation 敏感性

计划 AC-3 要求：故意削弱防御后，对应用例**必须失败**。

| Mutation | 目标层 | 退出码 | 结果 |
|----------|--------|--------|------|
| base（无变异） | — | 0 | 10 passed / 0 failed |
| **`ABE_MUTATE_FOLLOW_SYMLINKS`** | 目录路径（**存储根**走这条） | **101** | **9 passed / 1 FAILED** ✓ |
| `ABE_MUTATE_FOLLOW_SYMLINKS_FILE` | 文件路径 | 0 | 10 passed / 0 failed |
| `ABE_MUTATE_DISABLE_REPARSE_CHECK` | reparse 属性检查 | 0 | 10 passed / 0 failed |
| `ABE_MUTATE_DISABLE_SYMLINK_REFUSAL` | 词法遍历层 | 0 | 10 passed / 0 failed |
| **组合（四层全关）** | 全部 | **101** | **9 passed / 1 FAILED** ✓ |

失败信息精确指向层迁移：

```
thread 'td016_one_way_junction_storage_root_is_refused' panicked at
  crates\abe-storage\tests\windows_reparse_boundaries.rs:664:5:
a reparse-point storage root must be refused with ABE-STOR-004
  (the root-specific code), got: io error: cannot open storage root:
  Unsupported reparse point type
```

原始输出：`ABE-TD-016-017-mutation-{base,dir-follow,file-follow,reparse-check,lexical,combined}-windows.out`

### 4.1 AC-3 达成 —— 靠的是「断言特定诊断码」

存储根用例断言**特定的 `ABE-STOR-004`**，并且显式断言**不得**退化为
`ABE-STOR-002` / `ABE-STOR-003`。当根路径的 no-follow 防御被削弱时，
拒绝退化成一个无 ABE 码的 I/O 错误，断言立即捕获。

这与「断言安全属性」（被拒绝 + 外部字节不变）的用例不同：后者在 mutation
下依然成立，因为拒绝**迁移到了另一层**而不是消失。

**因此：AC-3 对 one-way junction 存储根用例成立；对路径分量用例与竞态用例
不成立**（后两者断言的是安全属性）。

### 4.2 ⚠️ 对早前两次结论的更正

本工作包的初稿曾两次记下错误的 mutation 结论，现均已更正并保留记录：

1. **「exit 101 / 1 FAILED」曾被记为已达成**——当时不可复现。根因有二：
   - 断言当时接受**任一** ABE 码，而不是特定码；
   - 更关键：mutation 脚本用 `replace(a, m, 1)` 只替换了**第一个**
     `options.follow(FollowSymlinks::No)`，而文件中该调用出现**两次**
     ——`open_file_no_follow`（文件路径）在前，`no_follow_directory_options`
     （**存储根路径**）在后。**存储根路径根本没被变异。**
2. 改为特定码断言 + 给三条路径分别设独立开关后，结论**稳定可复现**。

### 4.3 各层的分工（由逐项 mutation 测得）

| 层 | 开关 | 移除后存储根是否仍被拒 | 承担者 |
|---|------|----------------------|-------|
| 目录 no-follow（根路径） | `ABE_MUTATE_FOLLOW_SYMLINKS` | **否 → 用例失败** | 根拒绝的**必要条件** |
| 文件 no-follow | `ABE_MUTATE_FOLLOW_SYMLINKS_FILE` | 是 | 只保护文件打开路径 |
| reparse 属性检查 | `ABE_MUTATE_DISABLE_REPARSE_CHECK` | 是 | 纵深防御（非根路径必需） |
| 词法遍历层 | `ABE_MUTATE_DISABLE_SYMLINK_REFUSAL` | 是 | 路径分量场景的主防线 |

**关键结论**：存储根的拒绝**依赖**根路径的 no-follow 打开；属性检查与词法层
在该场景下是**冗余的纵深防御**。这正是「多层独立防御」的一个具体量化。

### 4.4 竞态用例的额外缺口

`td017_reparse_point_swap_race_write_never_escapes` 在所有 mutation 下均通过
（`accepted=200, refused=0`）。其零逃逸由 cap-primitives 层与平台约束保证，
而非本模块的词法层。此项按登记要求如实记录，不以"用例通过"掩盖。

---

## 5. 结论

| 项 | 结论 |
|---|------|
| TD-016 是否可裁为 TESTED | **否**（部分覆盖） |
| 已覆盖 | One-Way Junction 变体（存储根 + 项目内路径分量），真实执行、零逃逸、诊断码明确 |
| 未覆盖 | 目录/文件符号链接（权限阻塞）、自定义 tag、cloud placeholder、volume mount point |
| 关键限制 | 已覆盖变体只验证**拒绝路径**；"跟随后逃逸"路径需原生符号链接 |
| G4 Storage Safety | **不得裁定** —— 仍需具备 `SeCreateSymbolicLinkPrivilege` 的 Windows 环境 |
