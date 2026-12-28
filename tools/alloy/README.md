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
| 校验 | `sha256` 已锁定（`6b8c1cb5…d78d`；完整值见 `tool.lock.json` → `artifact.checksum.value`；2026-12-18 经官方 v6.2.0 正式下载核对） |
| 前置 | Java **>= 11** |

> 版本号只来自 `tool.lock.json`（Rust 侧 `include_str!` 内嵌并解析），代码中
> 没有写死版本字符串。

### 历史：此前的 `null` 与失败关闭（2026-12-18 起已不适用）

Alloy 6.2.0 的发布页曾未公布产物摘要。为避免编造一个无法验证的哈希，清单当时
把 `artifact.checksum.value` 置为 `null`，并让 `install-tool.sh` **失败关闭**：

- `install-tool.sh alloy` 会下载产物、打印实际 `sha256`、以退出码 3 结束，
  并把未安装的 `.part` 清出 `tools/*/artifacts/`，不宣称「已安装」；
- 维护者在能证明来源的机器上核对后，把该摘要写回 `tool.lock.json`（2026-12-18
  已完成，来源与日期记录在 `tool.lock.json` 的 `artifact.checksum.source`）；
- 之后 `verify-tool.sh alloy` 才会以退出码 0 通过。

该设计是**最初安装的刻意门禁**，不是遗漏：ABE 不使用未校验的外部工具产出任何
验证结论。失败关闭分两档：清单缺校验和时 `install-tool.sh` 只打印实际摘要并以
退出码 3 结束、不安装；校验和已存在但下载产物与登记值不匹配时以退出码 4 结束
并将已存在产物移出安装路径。当前锁文件已有真值，正常安装不会触发；若将来
再次留空，脚本仍会以 3 退出。

## 可复现安装

```bash
java -version                              # 需要 Java 11+
tools/scripts/install-tool.sh alloy        # 下载 + 摘要打印/校验
tools/scripts/verify-tool.sh alloy         # 校验是否与登记一致
```

产物落在 `tools/alloy/artifacts/`（不入版本控制）。

## 运行方式

`AlloyRunner` 按登记清单启动通用运行时 + 登记的 jar：

```bash
java -jar <workdir>/org.alloytools.alloy.dist.jar <workdir>/<projection>.als
```

- `<workdir>` 是 `AlloyRunner` 的工作目录（默认 `<system temp>/abe-formal-alloy`）；
  `install-tool.sh` 把产物放到 `tools/alloy/artifacts/`，实际使用前要么把它放进
  工作目录，要么用 `AlloyRunner::with_jar(<path>)` 指定。
- `-jar` 之后的实参**必须**是 Analyzer 产物，模型路径是最后一个参数。此前实现把
  `.als` 直接放在 `-jar` 之后，java 会报 `Unable to access jarfile`（QA-002）。
- 参数顺序即契约，由 `crates/abe-formal-alloy/tests/argv_contract.rs` 与
  `tools/alloy/tool.lock.json` 的 `invocation` 逐 token 比对钉住。

`java` 或登记的 jar 任一缺失时 `is_available()` 为 `false`，
`abe verify --verifier alloy` 输出 `UNKNOWN` 且退出码非 0（ABE-ENG-001 §8.3）。
产物校验值已锁定（见上），因此只有 `sha256` 与 `tool.lock.json` 一致时，
`verify-tool.sh alloy` 才会以退出码 0 通过；缺失或未锁定、不匹配分别以
退出码 3/4 失败。

Adapter 只负责把投影模型交给 Analyzer 并归一化输出，**不**声称 ALS 语义投影
已经完备（不变量与性质体的投影语义见 E3-02 的后续卡）。

## 版本升级流程

1. 更新 `tool.lock.json`（版本、URL、校验值、`size_bytes`）。
2. 重跑 `install-tool.sh` + `verify-tool.sh`。
3. 在 `CHANGELOG.md` 记录变更。

> 当前状态：本机未安装 Java / Alloy（无网络授权），Alloy 验证结论一律为
> `UNKNOWN`。
