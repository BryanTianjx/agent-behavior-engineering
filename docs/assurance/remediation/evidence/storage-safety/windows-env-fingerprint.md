# Windows 原生执行环境指纹

**采集时间**：2026-12-28（UTC+08:00）
**采集位置**：Windows 11 原生 shell（MSYS2 / Git-Bash on Windows）

---

## 1. 操作系统

| 项 | 值 | 采集命令 |
|---|-----|---------|
| Windows 版本 | `Microsoft Windows [版本 10.0.26200.10251]` | `cmd /c ver` |
| Build | `26200` | `reg query HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion /v CurrentBuildNumber` |
| Display Version | `25H2` | `reg query ... /v DisplayVersion` |
| 架构 | `x86_64` | `rustc -vV` |
| Shell | MSYS_NT-10.0-26200（Git-Bash / MSYS2） | `uname -a` |

**原生性判定**：Rust 目标三元组为 `x86_64-pc-windows-msvc`，链接器为 MSVC
链接器，测试二进制为 Windows PE。**这是 Windows 原生执行，不是 WSL 内的
Linux 侧模拟。**

## 2. 工具链

| 项 | 值 |
|---|---|
| cargo | `cargo 1.98.1 (797e8a9bc 2026-08-05)` |
| rustc | `rustc 1.98.1 (48a229cea 2026-09-01)` |
| rust-toolchain.toml | `channel = "1.98.1"`（与上表一致） |

## 3. 权限状态

| 项 | 值 | 采集命令 / 证据 |
|---|-----|----------------|
| 管理员提升 | **否** | `cmd /c "net session"` → `拒绝访问`（错误 5） |
| `SeCreateSymbolicLinkPrivilege` | **不可用** | `symlink_file` / `symlink_dir` → `raw_os_error=1314`（`ERROR_PRIVILEGE_NOT_HELD`，"客户端没有所需的特权"） |
| Developer Mode（机器级 HKLM） | **未启用** | `reg query "HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock"` → `错误: 系统找不到指定的注册表项或值。` |
| Developer Mode（用户级 HKCU） | 已写入但**无效** | `HKCU\...\AppModelUnlock\AllowDevelopmentWithoutDevLicense = 0x1`，该键对符号链接创建无影响（实测仍为 1314） |
| UAC `EnableLUA` | `0x1`（已启用） | `reg query HKLM\...\Policies\System /v EnableLUA` |
| UAC `ConsentPromptBehaviorAdmin` | `0x5` | 同上 |
| UAC `PromptOnSecureDesktop` | `0x1` | 同上 |
| UAC 提权尝试 | **被拒绝** | `ShellExecuteW(runas)` → `rc=5`；`cmd /c start` → 失败 |

## 4. 文件系统 / 路径对象能力

| 能力 | 结果 | 证据 |
|------|------|------|
| `mklink /J`（目录 junction） | **可用** | `exit_ok=true`；对象带 `FILE_ATTRIBUTE_REPARSE_POINT`（attrs `0x410`），`is_symlink=true` |
| `mklink /D`（目录符号链接） | 不可用 | 错误 1314 |
| `mklink`（文件符号链接） | 不可用 | 错误 1314 |
| `FSCTL_SET_REPARSE_POINT`（Windows 原生 API） | 不可用 | `DeviceIoControl` 返回 87 / 301 / 1；且 workspace `unsafe_code = "forbid"` |
| WSL `ln -s` on `/mnt/d`（→ `IO_REPARSE_TAG_LX_SYMLINK`） | **可用** | Windows 侧 `attrs=0x420`，`is_symlink=true`，`FILE_ATTRIBUTE_REPARSE_POINT=true` |
| WSL `ln -s` on `/mnt/c` | **可用** | 同上 |
| DrvFs symlink 的目标可被 Windows 解析 | **否** | 读取报 `os error 1920`（"系统无法访问此文件"） |

### 4.1 WSL 环境

| 项 | 值 |
|---|---|
| 发行版 | `Ubuntu-26.04`（Running, WSL2） |
| `/mnt/c` 挂载 | `9p`（`drvfs;path=C:\`） |
| `/mnt/d` 挂载 | `9p`（`drvfs;path=D:\`） |

## 5. 仓库状态

| 项 | 值 |
|---|---|
| 基线 commit | `a808e9caa16bd91263b484af10e6f89a95f4f92a` |
| 基线 tree | 与 `github/main` 同步（经 `git fetch` 取回） |
| 工作树 | `D:\temp_workspace\abe-td016-017`（`git worktree add`，detached HEAD @ `a808e9ca`） |
| 本地原检出 | `D:\abe-td015` @ `790022045a7a4330e2965c537dc136fd714e4d5a`（较基线旧） |

### 5.1 基线漂移记录

任务书声明基线为 `a808e9ca`；本地主检出当时停在 `7900220`（较旧）。
已核实 `a808e9ca` 是 `7900220` 的后继，且包含 TD-015 相关的 Windows 修复：

```
ae4e50f fix(storage): map Windows symlink-root error 681 to ABE-STOR-004
```

该修复把 Windows 上「打开符号链接根返回 OS error 681」映射为
`ABE-STOR-004`。TD-016 的存储根用例直接依赖这一行为，因此在
`a808e9ca` 上执行是必要的，不是可选的。

### 5.2 生产代码改动

**无。** `crates/abe-storage/src/confined.rs` 在基线与测试结束时**逐字节相同**
（`git diff --exit-code` 通过）。mutation 探针仅在执行期间临时生效，
已在证据采集后还原。

新增文件仅一个：
`crates/abe-storage/tests/windows_reparse_boundaries.rs`（测试用例）。
