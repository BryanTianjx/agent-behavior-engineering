# 期望诊断

与 `fixtures/invalid/` 一一对应。每份文件记录：

```json
{
  "code": "ABE-SEM-001",
  "severity": "error",
  "category": "semantic",
  "element_refs": ["actor:ghost_actor"]
}
```

校验规则：

- 实际诊断必须**包含**期望的全部字段（额外诊断允许，但期望项缺失即失败）。
- 期望项不得为空 —— 「空报告」不构成通过。
