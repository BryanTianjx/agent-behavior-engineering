# Canonical IR Schema 兼容性报告

> 本文件由 `abe schema compatibility-report` 生成，请勿手工编辑。
> 重新生成：`abe schema compatibility-report --baseline-ref <ref> --current <schema> --json-out <report.json> --markdown-out <report.md>`

| 项 | 基线 | 当前 |
| --- | --- | --- |
| 来源 | `schemas/canonical-ir/v0.1/canonical-ir.schema.json` | `fixtures/schema-compatibility/next/canonical-ir.schema.json` |
| `$id` | `https://abe.dev/schemas/canonical-ir/v0.1/canonical-ir.schema.json` | `https://abe.dev/schemas/canonical-ir/v0.2/canonical-ir.schema.json` |
| SHA-256 | `d7b08cd45e179f27f5df94ba10415b556f545db9d9fc0d3770c2420cd1164001` | `fe6a90227cae7e3d59b2d6e196aafb0fd338f67498429aaa2286e6fcb897a886` |
| 字节数 | 9597 | 9916 |

## 结论：破坏性变更（4 项中 2 项破坏兼容）

按《版本兼容与迁移策略》（ABE-POL-VER-001）§3.2，破坏性变更必须升 `schema_version` 主版本并提供迁移报告；发布门禁会因本报告失败。

破坏性项：

- /properties/agent_definition/properties/description：删除字段
- /properties/package_id：`pattern`："^[A-Za-z0-9._:-]{1,200}$" → "^[A-Za-z0-9._:-]{1,120}$"

## 新增字段（1）

| 字段路径 | 破坏性 | 说明 |
| --- | --- | --- |
| `/properties/agent_definition/properties/metadata` | 否 | 新增可选字段 |

## 删除字段（1）

| 字段路径 | 破坏性 | 说明 |
| --- | --- | --- |
| `/properties/agent_definition/properties/description` | 是 | 删除字段 |

## 变更字段（2）

| 字段路径 | 破坏性 | 说明 |
| --- | --- | --- |
| `/properties/agent_definition/properties/kind` | 否 | `enum`："coding"\|"high_assurance"\|"multi_agent"\|"research"\|"simple_tool"\|"workflow" → "coding"\|"high_assurance"\|"hybrid"\|"multi_agent"\|"research"\|"simple_tool"\|"workflow" |
| `/properties/package_id` | 是 | `pattern`："^[A-Za-z0-9._:-]{1,200}$" → "^[A-Za-z0-9._:-]{1,120}$" |

