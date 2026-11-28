# capability-declaration — hermes

`runtime_id = "hermes"`。结构为 `abe_contract::RuntimeCompatibility`（ABE-ENG-001 §7.2）。

`enforced_features` 为空：本仓库没有 Hermes 接入实现。Hermes 的危险命令审批系统确实会拦截
命令，但它是（a）命令级而非契约级、（b）可被 `--yolo` 整体关闭、（c）未与契约
`allowed_actions` 绑定，因此**不构成对 Contract Feature 的强制执行**（`native-unbound`）。

```json
{
  "runtime_id": "hermes",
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

逐特性细分状态（`not-enforced` / `native-unbound` / `unknown` / `conditional`）见
[`README.md` 的 capability-declaration 一节](./README.md#capability-declaration)。

## 升级为 enforced 的前提

1. 接入实现（hooks 或会话数据库导出器）落地；
2. 一条可复跑命令证明**违规动作被真的拒绝**（例如把契约 `allowed_actions` 映射为
   审批 allowlist 后，构造一个未授权动作并观察拒绝事件）；
3. 记录 `--yolo` / 审批开关取值，证明拦截不是"恰好没人试"；
4. 证据交给第三方在干净环境重放。

缺任一项，该特性必须继续按未强制/未知声明。
