ABE Release Assurance — Toolchain Evidence Lock (TD-020)
==========================================================
原始基线 commit: 465ccfb70e8677a1d096acbb857bda59dd52922a
复校日期: 2026-12-29
复校环境: WSL2 Ubuntu-26.04.1 LTS, Linux 6.18.58.1-microsoft-standard-WSL2
复校范围: TD-020 验收条件 2 / 3（原记录为 NOT EXECUTABLE）

------------------------------------------------------------
更正声明（2026-12-29）
------------------------------------------------------------

本文件上一版（2026-12-28）声称：

  「仓库中未发现 tools/scripts/install-tool.sh / verify-tool.sh 两文件」
  「目录 tools/ 下仅 alloy/、tla/ 两子目录」

**该陈述是错误的，且不是时间差造成的。** 复核基线 commit
`465ccfb70e8677a1d096acbb857bda59dd52922a` 本身的 git tree 中已经包含这两个文件：

  $ git ls-tree -r --name-only 465ccfb70e8677a1d096acbb857bda59dd52922a -- tools/
  ...
  tools/scripts/install-tool.sh
  tools/scripts/verify-tool.sh

原记录把「无法实测」错误地归因于「文件不存在」，因此把 TD-020 验收条件 2 / 3
标成 NOT EXECUTABLE，并据此得出「证据缺口」的结论。这是**证据陈述错误**，
不是能力缺口。

复核同时发现了原记录与本轮审计都未指出的第二个事实：这两个脚本在仓库中被
提交为 **100644（非可执行）**，而同目录的 abe-gate.sh / check-dispatch-baseline.sh /
wsl2-bootstrap.sh 均为 100755。因此 README 中记录的调用方式
`tools/scripts/install-tool.sh alloy` 在干净 checkout 下必然失败：

  $ tools/scripts/verify-tool.sh alloy
  /bin/bash: tools/scripts/verify-tool.sh: Permission denied
  退出码: 126

本轮整改已修正执行位（`git update-index --chmod=+x`），脚本内容一字未改
（内容摘要见下表，与修正前一致）。

------------------------------------------------------------
工具链版本与摘要证据 (逐项可追溯)
------------------------------------------------------------

| # | 工具 | 版本 | 锁文件 | 内容 sha256 | 来源 | 算法 |
|---|------|------|--------|--------|------|------|
| 1 | Rust toolchain | 1.98.1 | rust-toolchain.toml | 7553618f...9e8 | rust-toolchain.toml (channel 1.98.1, components rustfmt+clippy, profile minimal) | 固定版本，无远端摘要 (rustup 托管) |
| 2 | Alloy Analyzer | 6.2.0 | tools/alloy/tool.lock.json | 8aa93853...bb8 | https://github.com/AlloyTools/org.alloytools.alloy/releases/download/v6.2.0/org.alloytools.alloy.dist.jar | sha256 = 6b8c1cb5bc93bedfc7c61435c4e1ab6e688a242dc702a394628d9a9801edb78d |
| 3 | TLA+ TLC | 1.7.4 | tools/tla/tool.lock.json | ba3e27aa...999 | https://github.com/tlaplus/tlaplus/releases/download/v1.7.4/tla2tools.jar | sha256 = 936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88 |
| 4 | cargo (Rust) | 1.98.1 | rust-toolchain.toml | 7553618f...9e8 | rustup 托管，与 rust-toolchain.toml channel 一致 | 与 #1 同源 |
| 5 | rustc (Rust) | 1.98.1 | rust-toolchain.toml | 7553618f...9e8 | rustup 托管，与 rust-toolchain.toml channel 一致 | 与 #1 同源 |

锁文件与安装脚本的内容摘要（复校时重算，LF 行尾）：

  b60f7778bd57eb61b13250b76b8597185ea9f50210297686d7ebb7ea898c98e9  tools/scripts/install-tool.sh
  fc82867d4be50076806a95e431b871302ad4a77addea9b380935792d984817ef  tools/scripts/verify-tool.sh
  8aa93853331fab79ed3b3c9bd8602bf74b6389c5c47ed4a36d14f6f8de681bb8  tools/alloy/tool.lock.json
  ba3e27aad920f739761da0bd5982d218f7b7144de28af92fcfcdb80c95647999  tools/tla/tool.lock.json
  7553618f800829444096beea3dce84c3d07585efda504c19adb6787369bbd9e8  rust-toolchain.toml

------------------------------------------------------------
安装 / 校验脚本实体证据 (TD-020 验收条件 2 的前置)
------------------------------------------------------------

  $ git ls-files -s tools/scripts/install-tool.sh tools/scripts/verify-tool.sh
  100755 434bf8f7ede3a6d2856ae780228db537b9afabb3 0  tools/scripts/install-tool.sh
  100755 aa00bd4318143b5857e8a0f22bf42899743bd35b 0  tools/scripts/verify-tool.sh

  git blob id（内容寻址，与文件模式无关）:
  434bf8f7ede3a6d2856ae780228db537b9afabb3  tools/scripts/install-tool.sh
  aa00bd4318143b5857e8a0f22bf42899743bd35b  tools/scripts/verify-tool.sh

两脚本自 2026-12-17 起即在仓库中（见 `git log --diff-filter=A -- tools/scripts/install-tool.sh`），
因此「文件不存在」的说法在基线 commit 上就已经不成立。

------------------------------------------------------------
真实下载校验：锁文件摘要与官方产物一致 (TD-020 验收条件 3)
------------------------------------------------------------

命令: tools/scripts/install-tool.sh alloy
输出: installing alloy@6.2.0
        from: https://github.com/AlloyTools/org.alloytools.alloy/releases/download/v6.2.0/org.alloytools.alloy.dist.jar
        to:   tools/alloy/artifacts/org.alloytools.alloy.dist.jar
        OK: org.alloytools.alloy.dist.jar verified (sha256 6b8c1cb5bc93bedfc7c61435c4e1ab6e688a242dc702a394628d9a9801edb78d)
退出码: 0

命令: tools/scripts/install-tool.sh tla
输出: installing tlc@1.7.4
        from: https://github.com/tlaplus/tlaplus/releases/download/v1.7.4/tla2tools.jar
        to:   tools/tla/artifacts/tla2tools.jar
        OK: tla2tools.jar verified (sha256 936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88)
退出码: 0

下载后独立重算（sha256sum）:

  6b8c1cb5bc93bedfc7c61435c4e1ab6e688a242dc702a394628d9a9801edb78d  tools/alloy/artifacts/org.alloytools.alloy.dist.jar
  936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88  tools/tla/artifacts/tla2tools.jar

判定: 两个工具的**官方发布产物**与 `tool.lock.json` 登记的 SHA-256 逐字节一致。
该结论由本轮实际下载得出，不是转述锁文件里的自述字段。
（产物落在 `tools/*/artifacts/`，按 .gitignore 不入版本控制。）

------------------------------------------------------------
失败路径 fail-closed 实测 (TD-020 验收条件 2 / 3)
------------------------------------------------------------

自动化用例（离线可复跑，下载源为 file:// fixture）:

  $ python3 -m unittest scripts.tests.test_install_tool -v
  Ran 18 tests in 17.145s
  OK
  退出码: 0

覆盖的失败路径与断言:

| 场景 | 期望退出码 | 断言 |
|------|-----------|------|
| 清单 checksum 为 null | 3 | 安装目录为空、无 .part 残留 |
| 清单 checksum 为空串 | 3 | 安装目录为空 |
| sha256 不匹配 | 4 | 安装目录为空、无 .part 残留 |
| sha1 不匹配 | 4 | 安装目录为空 |
| 清单 JSON 畸形 | 5 | 不安装 |
| 缺少 artifact.name | 5 | 不安装 |
| checksum 算法不受支持 | 5 | 安装目录为空 |
| 上述失败分支下已存在的旧产物 | 3 / 4 / 5 | 旧产物被隔离移出安装目录（可恢复，但不在安装路径上） |
| 正确 sha256 锁 | 0 | 产物已安装且字节一致 |
| 真实 Alloy 锁 + 官方 v6.2.0 JAR | 0 | 端到端校验通过 |

脚本自身在本机的真实退出码（执行位修复后）:

  $ tools/scripts/verify-tool.sh alloy      -> 退出码 2 (本机无 java launcher，按约定报告不可用，绝不 PASS)
  $ tools/scripts/verify-tool.sh tla        -> 退出码 2 (同上)
  $ tools/scripts/install-tool.sh bogus      -> 退出码 5 (无锁文件)
  $ tools/scripts/install-tool.sh           -> 退出码 5 (用法错误)

判定: 失败路径全部 fail-closed，**不残留未验证的 .part 或半安装产物**。
验收条件 2 / 3 由「NOT EXECUTABLE」更正为 **PASS（有可复跑的自动化证据 + 真实退出码）**。

------------------------------------------------------------
验收条件汇总
------------------------------------------------------------

| # | 验收条件 | 状态 | 证据 |
|---|----------|------|------|
| 1 | 工具链版本可追溯 (每个外部工具都有 lock 文件 + 来源 + 摘要) | PASS | alloy/tla lock 文件齐全且摘要经真实下载核对；rust-toolchain.toml 固定版本但无远端摘要 (rustup 托管) |
| 2 | 安装脚本失败路径全部 fail-closed (含空摘要分支、malformed JSON exit 5) | PASS | `scripts/tests/test_install_tool.py` 18 用例全绿 + 上表真实退出码 |
| 3 | 失败时不残留未验证的 .part 或半安装产物 | PASS | 断言安装目录为空 + 旧产物被隔离 |
| 4 | 复核方独立复跑安装校验并记录真实输出 | 待独立复核 (TD-023) | 复核方须复跑本文件所列命令 |

------------------------------------------------------------
限制 (不粉饰)
------------------------------------------------------------

- 本机没有 java launcher，`verify-tool.sh` 对 alloy / tla 均以退出码 2 报告「不可用」。
  这不是 PASS，也不构成工具可用性证据；形式化验证结论在本机一律为 UNKNOWN。
- CI 的 TLA+ / Alloy job 自行按锁定摘要下载产物，不经过 install-tool.sh；
  两条下载路径必须保持同一摘要，否则会出现「本地绿、CI 红」的漂移。
- 验收条件 4 的独立复核尚未执行，需未参与实现的复核方完成（TD-023）。
