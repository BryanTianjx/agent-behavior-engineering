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

TLC 不在 `PATH` 上时，Adapter 的 `is_available()` 为 `false`，`abe verify
--verifier tla` 对每条性质输出 `UNKNOWN` 并以非 0 退出码结束 —— 这是既定语义
（ABE-ENG-001 §8.3：`UNKNOWN` 不得映射为通过）。

本仓库的 `TlcRunner` 期望 `PATH` 上存在名为 `tlc2` 的启动器（一个包装
`java -cp tla2tools.jar tlc2.TLC "$@"` 的脚本，或 TLC 官方发行提供的等价入口）。
`tool.lock.json` 的 `invocation` 字段记录规范化调用形式，供编排与人工复核使用；
Adaper 不解析该字段来执行命令。

## 版本升级流程

1. 修改 `tool.lock.json` 的 `version` / `artifact.url` / `artifact.size_bytes` /
   `artifact.checksum.value`（取值来自上游发布页公布的校验和）。
2. 重新执行 `install-tool.sh` + `verify-tool.sh`。
3. 在 `CHANGELOG.md` 记录版本变更与重跑过的验收集合。

> 当前状态：本机**未**安装 Java / TLC（无网络授权），因此 TLA+ 相关的验证结论
> 一律为 `UNKNOWN`；本目录只保证「版本已登记、安装可复现、校验方式明确」。
