# Schema 兼容性报告自测夹具

`next/canonical-ir.schema.json` 是 **自测夹具**，不是 Canonical IR 的正式版本，
不得用于校验真实项目包。

它由 `schemas/canonical-ir/v0.1/canonical-ir.schema.json` 派生，刻意同时包含四类变更，
用来让 `abe schema compatibility-report` 的三类清单（新增 / 删除 / 变更）
都有真实内容，并覆盖「兼容」与「破坏」两种判定：

| 变更 | 位置 | 期望判定 |
| --- | --- | --- |
| 新增可选字段 `metadata` | `/properties/agent_definition/properties/metadata` | 新增，兼容 |
| 删除字段 `description` | `/properties/agent_definition/properties/description` | 删除，破坏 |
| `kind` 枚举新增 `hybrid` | `/properties/agent_definition/properties/kind` | 变更，兼容 |
| `package_id` 长度上限 200 → 120 | `/properties/package_id` | 变更，破坏（收紧约束） |

用法（基线取仓库内 v0.1，当前取夹具）：

```bash
abe schema compatibility-report \
  --baseline schemas/canonical-ir/v0.1/canonical-ir.schema.json \
  --current fixtures/schema-compatibility/next/canonical-ir.schema.json \
  --json-out /tmp/ir-schema-compat.json \
  --markdown-out /tmp/ir-schema-compat.md
```

真实 Schema 的真实基线取自 git 引用（例如 `--baseline-ref origin/main`），
不依赖任何本地临时副本。

## 报告样本（判据 1 的自证物）

`expected-report.json` / `expected-report.md` 是上面那条命令产出的**逐字节样本**，
不是手写文件。三份清单都非空（新增 1 / 删除 1 / 变更 2），并判定为破坏性变更，
因此它同时是「工具能产出结构化报告」与「破坏性变更会被识别」的证据。

`cargo test -p abe-cli --test schema_compatibility_cli` 中的
`fixture_report_matches_committed_golden_sample` 会重新生成并与样本逐字节比对：
样本过期（Schema / 夹具 / 报告格式变动后未重新生成）即失败。

约束：夹具只能描述**假想**演进，任何真实 Schema 变更都必须按
《版本兼容与迁移策略》（ABE-POL-VER-001）§3.2 处理并与真实报告一起提交。
