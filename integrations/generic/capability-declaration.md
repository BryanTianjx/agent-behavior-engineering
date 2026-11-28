# capability-declaration — generic（模板）

`runtime_id = "my-runtime"`（占位，接入方替换）。结构为 `abe_contract::RuntimeCompatibility`
（ABE-ENG-001 §7.2）。

**模板默认状态**：`enforced_features = []`，其余十项全部列在 `declared_unenforced_features`。
这不是"能力不足"，而是"尚未声明"——接入方必须逐项填实，缺证据的项保持未声明。

```json
{
  "runtime_id": "my-runtime",
  "min_contract_version": "0.1.0",
  "max_contract_version": "0.1.0",
  "enforced_features": [],
  "declared_unenforced_features": [
    "state_machine",
    "action_authorization",
    "capability_check",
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

## 填写步骤

1. 逐条过 `README.md` 的状态词表，给十项各定一个状态；
2. 只有 `enforced` 进 `enforced_features`，其余全部留在 `declared_unenforced_features`；
3. 每个 `enforced` 必须在 README 表格里写出**强制点**（代码位置或命令）与**可复跑证据**；
4. 跑 `cargo test -p abe-conformance --test integration_examples`：该测试会校验
   两个列表不重叠、且恰好覆盖十项 Contract Feature 词表。

## 反例（不要这样写）

- 把 `native-unbound`（有机制但未绑定契约）写进 `enforced_features` → 伪装；
- 把 `unknown`（无证据）当成"通过" → 缺证据判定成功；
- 只跑通一条正向轨迹就声明 `prohibited_behaviors` 已强制 → 正向轨迹无法证明禁止项被检查。
