# Alloy Analyzer — 版本锁定与可复现安装

ABE 的 Alloy Adapter（`crates/abe-formal-alloy`）只读取本目录的登记清单
`tool.lock.json` 得到「锁定版本」，并以受限子进程调用本机安装的 Analyzer
（ABE-ENG-001 §4、§11）。

## 锁定版本（唯一事实来源：`tool.lock.json`）

| 项 | 值 |
| --- | --- |
| 工具 | Alloy Analyzer（`org.alloytools.alloy.dist.jar`） |
| 版本 | **6.2.0**（2025-01-09） |
| 下载 | <https://github.com/AlloyTools/org.alloytools.alloy/releases/download/v6.2.0/org.alloytools.alloy.dist.jar> |
| 校验 | `sha256` **未锁定**（上游 v6.2.0 未公布校验和，见下） |
| 前置 | Java **>= 11** |

> 版本号只来自 `tool.lock.json`（Rust 侧 `include_str!` 内嵌并解析），代码中
> 没有写死版本字符串。

### 校验值为何是 `null`

Alloy 6.2.0 的发布页未公布产物摘要。为避免编造一个无法验证的哈希，清单把
`artifact.checksum.value` 明确置为 `null`，并让脚本**失败关闭**：

- `install-tool.sh alloy` 会下载产物、打印实际 `sha256`、以退出码 3 结束，
  不宣称「已安装」；
- 维护者在能证明来源的机器上核对后，把该摘要写回 `tool.lock.json`；
- 之后 `verify-tool.sh alloy` 才能以退出码 0 通过。

这一步是**首期安装的刻意的门禁**，不是遗漏：ABE 不使用未校验的外部工具产出
任何验证结论。

## 可复现安装

```bash
java -version                              # 需要 Java 11+
tools/scripts/install-tool.sh alloy        # 下载 + 摘要打印/校验
tools/scripts/verify-tool.sh alloy         # 校验是否与登记一致
```

产物落在 `tools/alloy/artifacts/`（不入版本控制）。

## 运行方式

`AlloyRunner` 期望 `PATH` 上存在 `java`；absence 时 `is_available()` 为
`false`，`abe verify --verifier alloy` 输出 `UNKNOWN` 且退出码非 0
（ABE-ENG-001 §8.3）。

Alloy 6.2.0 起提供命令行入口（`java -jar alloy.jar help`）。`tool.lock.json`
的 `invocation` 字段记录规范化调用形式；Adapter 当前只把模型路径交给启动器，
并不声称已经完成 ALS 语义投影与反例解析。

## 版本升级流程

1. 更新 `tool.lock.json`（版本、URL、校验值、`size_bytes`）。
2. 重跑 `install-tool.sh` + `verify-tool.sh`。
3. 在 `CHANGELOG.md` 记录变更。

> 当前状态：本机未安装 Java / Alloy（无网络授权），Alloy 验证结论一律为
> `UNKNOWN`。
