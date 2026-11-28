# capability-declaration — codex

`runtime_id = "codex"`。结构为 `abe_contract::RuntimeCompatibility`（ABE-ENG-001 §7.2）。

- `enforced_features` —— **实际强制执行**的 Contract Feature。当前为空：
  本仓库没有 Codex 接入实现（E6 明确不做），不存在可复跑的强制点。
- `declared_unenforced_features` —— 其余全部特性。其中 `unknown`（无证据）与
  `not-enforced`（明确不强制）在机器可读层无法区分（结构只有这两个字段），
  细分状态见 [`README.md` 的 capability-declaration 一节](./README.md#capability-declaration)。

```json
{
  "runtime_id": "codex",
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

## 升级为 enforced 的前提（接入实现验收清单）

任何一项要从未声明改为 `enforced_features`，必须同时具备：

1. 接入实现代码（本目录当前没有，属后续阶段）；
2. 一条可复跑的命令，能证明该约束**真的拒绝了**违规派发/转换（不是"生成成功"）；
3. 该证据随卡片交付，且能被第三方在干净环境重放。

三项缺一，状态必须停留在 `unknown` / `not-enforced`，不得写入 `enforced_features`。
