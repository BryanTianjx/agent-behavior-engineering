# capability-declaration — reference runtime

`runtime_id = "reference"`：本仓库内的参考 Runtime（`crates/abe-conformance/src/runtime.rs`）。
声明结构是 `abe_contract::RuntimeCompatibility`（ABE-ENG-001 §7.2），字段语义：

- `enforced_features` —— **实际强制执行**的 Contract Feature，必须有可复跑的强制点；
- `declared_unenforced_features` —— 未声明为已强制的其余特性（"未强制"不代表"不可能"）。

机器可读声明：

```json
{
  "runtime_id": "reference",
  "min_contract_version": "0.1.0",
  "max_contract_version": "0.1.0",
  "enforced_features": [
    "state_machine",
    "action_authorization",
    "capability_check"
  ],
  "declared_unenforced_features": [
    "retry_timeout_policies",
    "evidence_requirements",
    "prohibited_behaviors",
    "ir_traceability",
    "contract_integrity",
    "evidence_integrity",
    "trust_ceiling"
  ]
}
```

逐特性的强制点、`conditional` 与 `not-enforced` 的区分理由，见
[`README.md` 的 capability-declaration 一节](./README.md#capability-declaration)。

## 校验方式

`crates/abe-conformance/tests/integration_examples.rs` 会：

1. 解析上面的 JSON 为 `RuntimeCompatibility`；
2. 断言 `enforced_features` 与 `declared_unenforced_features` 不重叠，
   且两者**恰好覆盖** Contract Feature 词表（`STATE_FEATURE_UNIVERSE`，10 项）；
3. 断言 `enforced_features` 与 `examples/tool-agent/generated/tool-agent.contract.json`
   的 `runtime_compatibility.enforced_features` 完全一致。

第 3 条是交叉校验：契约里的声明与本文档的声明必须来自同一份事实，
否则同一运行时会出现两套"我强制了什么"。
