# 非法样例

每份非法样例必须对应 `expected-diagnostics/` 中的期望诊断。

覆盖范围（对应 PoC 验收矩阵）：

| 样例 | 期望 |
| --- | --- |
| 引用不存在的 Actor / State | `ABE-SEM-001`，含元素定位（POC-002） |
| 终态存在出边 | `ABE-SEM-002` |
| 缺少必需字段 | `ABE-SCHEMA-001` |
| 版本号非法 | `ABE-SCHEMA-001` |
| 非法枚举值 | `ABE-SCHEMA-001` |
