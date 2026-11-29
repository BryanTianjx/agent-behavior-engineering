# TLA+ / TLC — 版本锁定与可复现安装

ABE 的 TLA+ Adapter（`crates/abe-formal-tla`）**不**自带工具、**不**在构建期下载
工具；它只读取本目录的登记清单 `tool.lock.json` 得到「锁定版本」，并以受限子进程
调用本机安装的 TLC（ABE-ENG-001 §4、§11）。

## 锁定版本（唯一事实来源：`tool.lock.json`）

| 项 | 值 |
| --- | --- |
| 工具 | TLA+ TLC（`tlc2.TLC`） |
| 版本 | **1.7.4**（The Xenophanes release，2024-08-05） |
| 产物 | `tla2tools.jar`（2 274 532 bytes） |
| 下载 | <https://github.com/tlaplus/tlaplus/releases/download/v1.7.4/tla2tools.jar> |
| 校验 | `sha1 bee4a54f3ee3d4afc347c3240ec2d9e93b075104`（上游发布页公布） |
| 前置 | Java **>= 11** |

> 版本号只来自 `tool.lock.json`。Rust 侧通过 `include_str!` 内嵌该清单并解析，
> 因此**不存在**代码里写死版本字符串的路径；清单被改成占位值（`pinned` / `latest`
> 等）时，Adapter 会把 `external_tool_version` 记为 `None`（未知），而不是编造版本。

## 可复现安装

```bash
# 1) 安装 Java 11+（由宿主环境负责，ABE 不代为安装）
java -version

# 2) 按 lock manifest 下载并校验产物
tools/scripts/install-tool.sh tla

# 3) 校验安装是否与登记一致（退出码非 0 即不可用）
tools/scripts/verify-tool.sh tla
```

`install-tool.sh` 把产物放到 `tools/tla/artifacts/tla2tools.jar`（不入版本控制）。
**没有校验值就不算安装成功**：脚本以退出码 3 失败关闭，并打印实际摘要供维护者登记
新值。

## 运行方式

Adapter **不再**假设 `PATH` 上有一个叫 `tlc2` 的包装脚本，而是按登记清单直接启动
通用运行时 + 登记的 jar：

```bash
java -cp <workdir>/tla2tools.jar tlc2.TLC \
     -config <workdir>/<module>.cfg -workers 1 \
     <workdir>/<module>.tla
```

- `launcher`（`java`）与 `main_class`（`tlc2.TLC`）都来自 `tool.lock.json`；
  代码不另写一份启动前缀。
- `<workdir>` 是 `TlcRunner` 的工作目录（默认 `<system temp>/abe-formal-tla`）。
  `install-tool.sh` 把产物放到 `tools/tla/artifacts/tla2tools.jar`，因此实际使用前
  要么把它放进工作目录，要么用 `TlcRunner::with_jar(<path>)` 指定：
  `cp tools/tla/artifacts/tla2tools.jar "${TMPDIR:-/tmp}/abe-formal-tla/"`。
- `-config` 收到的是 `materialize` 生成的 `.cfg`。配置只引用模块里**真实定义**的算子
  （`operator_names` 动态检测）：模块定义了 `Spec` 就写 `SPECIFICATION Spec`（它只覆盖
  结构性的 `Init` / `Next`），否则退回 `INIT` / `NEXT`；只有模块里真的定义了
  `Invariant_*` 算子时才写 `INVARIANT`。本章的投影把性质与不变量降为注释文本，所以
  常规产物里**没有** `INVARIANT` 条目 —— 那表示这些义务**没有被编码**，而不是检查过了。
  TLC 的 `-config` 只接受配置文件，性质 ID 从来不是文件名。
- `materialize` 落盘的 `.tla` **文件名 stem 等于模块头里的 `MODULE <name>`**
  （模块名是投影标识归一化后的标识符，如 `tla:pkg:tool-agent` → `tla_pkg_tool_agent`）。
  TLC/SANY 对不一致的输入报
  `File name '<stem>' does not match the name '<module>' of the top level module it contains.`，
  因此 `materialize` 会核对两者，不一致即失败关闭（QA-001）。
- **`-deadlock` 刻意不传**：TLC 的参数说明是 “if specified, DO NOT CHECK FOR DEADLOCK”。
  传了它，ABE 解析 `Deadlock reached` 的分支就永不可达，存在死锁的规格可能被报成
  「没有错误」；不传即恢复 TLC 默认的死锁检查（QA-002）。
- **`-timeout` 刻意不传**：TLC 1.7.4 的 `-help` / 官方参数表没有这个 CLI 选项。
  墙钟超时由 ABE 的子进程监督强制，结论映射为 `TIMEOUT`；TLC 侧的
  `-Dtlc2.TLC.stopAfter` 并未使用，超时的权威判定属于 ABE（QA-003）。
- 参数顺序即契约，由 `crates/abe-formal-tla/tests/argv_contract.rs` 与
  `tools/tla/tool.lock.json` 的 `invocation` 逐 token 比对钉住。

`java` 或登记的 jar 任一缺失时，`is_available()` 为 `false`，`abe verify
--verifier tla` 对每条性质输出 `UNKNOWN` 并以非 0 退出码结束 —— 这是既定语义
（ABE-ENG-001 §8.3：`UNKNOWN` 不得映射为通过）。只探测 `java` 会把「有 JVM、没 jar」
说成可用，因此可用性同时要求启动器可执行且产物文件存在。

## 版本升级流程

1. 修改 `tool.lock.json` 的 `version` / `artifact.url` / `artifact.size_bytes` /
   `artifact.checksum.value`（取值来自上游发布页公布的校验和）。
2. 重新执行 `install-tool.sh` + `verify-tool.sh`。
3. 在 `CHANGELOG.md` 记录版本变更与重跑过的验收集合。

> 当前状态：本机**未**安装 Java / TLC（无网络授权），因此 TLA+ 相关的验证结论
> 一律为 `UNKNOWN`；本目录只保证「版本已登记、安装可复现、校验方式明确」。
