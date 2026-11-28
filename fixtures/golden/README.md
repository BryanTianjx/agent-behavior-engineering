# Golden Test 基线

Backend 生成结果的规范化快照。

规则（ABE-ENG-001 §14）：

- 输入固定、输出快照版本化。
- Backend 变更必须更新基线，并在 PR 中说明**语义损失**是否发生变化。
- 快照必须可复现：同一 IR + 同一 Backend 版本 + 同一规则集版本 → 同一输出。

## 文件

| 文件 | 内容 |
| --- | --- |
| `msc.golden` | `abe-backend-msc` 对固定 IR 的 MSC 子集输出 |
| `sdl.golden` | `abe-backend-sdl` 对固定 IR 的 SDL 子集输出 |
| `bpmn.golden` | `abe-backend-bpmn` 对固定 IR 的 BPMN 2.0 XML 子集输出 |
| `manifest.json` | 固定 IR 摘要、各基线文件摘要（sha256）、Backend 版本与规则集版本 |

固定输入：`examples/tool-agent/canonical-ir.json`（摘要记录在 `manifest.json`
的 `source_ir_digest`）。

## 规范化

生成结果是确定性的；入库前只做以下规范化，规则同样记录在 `manifest.json`：

1. `CRLF → LF`；
2. 去掉行尾空白；
3. 文件以单个换行结尾。

`manifest.json` 的 `golden_digest` 是**入库字节**的 sha256，可直接用
`sha256sum fixtures/golden/<backend>.golden` 复核；`artifact_digest` 是生成器
原始输出的摘要，等于 `abe model generate` 打印的 digest（两者仅在规范化改变了
字节时不同，例如补齐文件末尾换行）。

## 重新生成

```bash
ABE_UPDATE_GOLDEN=1 cargo test -p abe-cli --test backend_round_trip
```

生成器或固定 IR 变化时，先跑上述命令更新基线，再在 PR 中说明：

- 输出差异的原因（生成器变更 / IR 变更 / 规则集变更）；
- 「语义损失」是否发生变化（对照 `docs/reports/backend-semantic-losses.md`）。

基线过期时 `golden_*_matches_committed_baseline` 会失败，并指出是哪个文件。
禁止手工编辑 `.golden` 文件：摘要校验与往返测试都以生成结果为准。
