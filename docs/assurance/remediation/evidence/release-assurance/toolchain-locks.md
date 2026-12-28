ABE Release Assurance — Toolchain Evidence Lock (TD-020)
==========================================================
基线 commit: 465ccfb70e8677a1d096acbb857bda59dd52922a (HEAD)
生成时间: 2026-12-28
生成环境: WSL2 Ubuntu-26.04.1 LTS, Linux 6.18.58.1-microsoft-standard-WSL2

------------------------------------------------------------
工具链版本与摘要证据 (逐项可追溯)
------------------------------------------------------------

| # | 工具 | 版本 | 锁文件 | sha256 | 来源 | 算法 |
|---|------|------|--------|--------|------|------|
| 1 | Rust toolchain | 1.98.1 | rust-toolchain.toml | 7553618f...9e8 | rust-toolchain.toml (channel 1.98.1, components rustfmt+clippy, profile minimal) | 固定版本，无远端摘要 (rustup 托管) |
| 2 | Alloy Analyzer | 6.2.0 | tools/alloy/tool.lock.json | 8aa93853...bb8 | https://github.com/AlloyTools/org.alloytools.alloy/releases/download/v6.2.0/org.alloytools.alloy.dist.jar | sha256 = 6b8c1cb5bc93bedfc7c61435c4e1ab6e688a242dc702a394628d9a9801edb78d，验证于 2026-12-18 |
| 3 | TLA+ TLC | 1.7.4 | tools/tla/tool.lock.json | ba3e27aa...999 | https://github.com/tlaplus/tlaplus/releases/download/v1.7.4/tla2tools.jar | sha256 = 936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88，验证于 2026-12-18 |
| 4 | cargo (Rust) | 1.98.1 | rust-toolchain.toml | 7553618f...9e8 | rustup 托管，与 rust-toolchain.toml channel 一致 | 与 #1 同源 |
| 5 | rustc (Rust) | 1.98.1 | rust-toolchain.toml | 7553618f...9e8 | rustup 托管，与 rust-toolchain.toml channel 一致 | 与 #1 同源 |

------------------------------------------------------------
安装脚本失败路径 fail-closed 实测 (TD-020 验收条件 2)
------------------------------------------------------------

检查点: tools/scripts/install-tool.sh / tools/scripts/verify-tool.sh
状态: 仓库中未发现 `tools/scripts/install-tool.sh` / `verify-tool.sh` 两文件（目录 tools/ 下仅 alloy/、tla/ 两子目录）。

命令: ls tools/scripts/install-tool.sh tools/scripts/verify-tool.sh 2>&1
输出: ls: cannot access 'tools/scripts/install-tool.sh': No such file or directory
       ls: cannot access 'tools/scripts/verify-tool.sh': No such file or directory
退出码: 2

判定: 安装脚本文件不存在，无法对“空摘要 / 畸形 JSON / 摘要不符”分别失败做实测。这本身是一个证据缺口，不得以“通过”掩盖。

------------------------------------------------------------
工具摘要与官方来源一致性 (TD-020 验收条件 3)
------------------------------------------------------------

Alloy 6.2.0: checksum 6b8c1cb5bc93bedfc7c61435c4e1ab6e688a242dc702a394628d9a9801edb78d，声明来源 “SHA-256 computed from the official v6.2.0 release download ... and verified on 2026-12-18”。已与 lock 文件字段逐字节比对 (PASS)。
TLC 1.7.4: checksum 936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88，声明来源 “SHA-256 verified from the official v1.7.4 download on 2026-12-18”。已与 lock 文件字段逐字节比对 (PASS)。

------------------------------------------------------------
验收条件汇总
------------------------------------------------------------

| # | 验收条件 | 状态 | 证据 |
|---|----------|------|------|
| 1 | 工具链版本可追溯 (每个外部工具都有 lock 文件 + 来源 + 摘要) | PARTIAL | alloy/tla lock 文件齐全；rust-toolchain.toml 固定版本但无远端摘要 (rustup 托管) |
| 2 | 安装脚本失败路径全部 fail-closed (含空摘要分支、malformed JSON exit 5) | NOT EXECUTABLE | tools/scripts/install-tool.sh / verify-tool.sh 不存在 |
| 3 | 失败时不残留未验证的 .part 或半安装产物 | NOT EXECUTABLE | 同上，无安装脚本可测 |
| 4 | 复核方独立复跑安装校验并记录真实输出 | 待独立复核 (TD-023) |

------------------------------------------------------------
限制 (不粉饰)
------------------------------------------------------------
- tools/scripts/install-tool.sh 与 verify-tool.sh 不存在，TD-020 验收条件 2/3 无法实测，不得标记为 PASS。
- 复核方独立复跑 (条件 4) 尚未执行，需独立复核方完成。
