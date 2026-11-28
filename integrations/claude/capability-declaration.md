# capability-declaration — claude

`runtime_id = "claude"`。结构为 `abe_contract::RuntimeCompatibility`（ABE-ENG-001 §7.2）。

`enforced_features` 为空：本仓库没有 Claude Code 接入实现，也没有任何"违规动作被拒绝"的
可复跑证据。工具级权限规则属于 `unknown`（存在机制、未核实、未与契约绑定），
不得按已强制声明。

```json
{
  "runtime_id": "claude",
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

逐特性细分状态见 [`README.md` 的 capability-declaration 一节](./README.md#capability-declaration)。

## 升级为 enforced 的前提

1. 接入实现（消息流 / hook 采集器）落地；
2. 把契约 `allowed_actions` 映射为工具级拦截规则，并构造一个未授权调用、观察到拒绝；
3. 一条可复跑命令 + 三方可在干净环境重放的证据；
4. 明确记录权限模式（交互/非交互、是否自动放行），否则"没被拒"无法归因。

缺任一项 → 保持 `unknown`，不得写入 `enforced_features`。
