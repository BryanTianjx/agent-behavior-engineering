# 集成资产

| 目录 | 内容 |
| --- | --- |
| `runtime-contract/` | Runtime Contract 的消费样例（各接入方一份） |
| `codex/` | Codex 接入：事件与证据的映射约定 |
| `hermes/` | Hermes 接入：事件与证据的映射约定 |
| `claude/` | Claude 接入：事件与证据的映射约定 |
| `generic/` | 通用接入模板（自定义 Agent Runtime） |

每个接入目录应包含：

1. `README.md` —— 该 Runtime 的事件模型、可观测性能力与证据来源说明；
2. `events.example.json` —— 样例 Runtime Event 序列；
3. `evidence.example.json` —— 样例 Evidence Envelope 序列；
4. `capability-declaration.md` —— 该 Runtime **实际强制执行**的 Contract 特性清单；
5. `payload/` —— 样例证据的载荷字节（证据的 `integrity_digest` 是这些字节的 SHA-256，
   缺载荷时完整性无法重算，符合性结论最高只能是 `PARTIAL`）。

第 4 项是强制的：Runtime 必须声明自己实际强制执行的 Contract Feature，
**未实现的约束不得伪装为已执行**（ABE-ENG-001 §7.2）。

## Contract Feature 词表（十项）

声明里的特性名只能取自下表，必要时才扩展（扩展需同步
`crates/abe-conformance/tests/integration_examples.rs` 的 `FEATURE_UNIVERSE`）：

| Feature | 契约来源（§7.2 / §7.3） |
| --- | --- |
| `state_machine` | `allowed_states`、`allowed_transitions` |
| `action_authorization` | `allowed_actions`、`action_constraints` |
| `capability_check` | `capability_requirements` |
| `retry_timeout_policies` | `retry_and_timeout_policies` |
| `evidence_requirements` | `evidence_requirements`（完成所需强制证据） |
| `prohibited_behaviors` | `prohibited_behaviors` |
| `ir_traceability` | §7.2「每个 Action/Transition 必须能追溯到 IR element_id」 |
| `contract_integrity` | §7.2「可签名/摘要校验的不可变发布物」 |
| `evidence_integrity` | §7.3 `integrity_digest` 必须能对载荷重算 |
| `trust_ceiling` | §11 信任等级由验证策略决定，生产者不得自证升级 |

## 状态词表

| 状态 | 含义 |
| --- | --- |
| `enforced` | 该 Runtime 在派发/转换前**真的拒绝**违规行为，且有可复跑证据 |
| `conditional` | 强制发生在 ABE 侧，且只在特定调用路径生效（如摘要只在 `check_with_payloads` 重算） |
| `native-unbound` | 有原生机制可等价强制，但**未与契约绑定** → 不得计为 `enforced` |
| `not-enforced` | 明确不强制，必须写进 `declared_unenforced_features` |
| `unknown` | 没有证据可判定（默认值）—— **不得**映射为通过 |

`RuntimeCompatibility` 只有 `enforced_features` / `declared_unenforced_features` 两个字段，
所以 `conditional` / `native-unbound` / `unknown` 在机器可读层都落在
`declared_unenforced_features`；逐项细分状态写在各目录 README 的
`## capability-declaration` 一节。当前的强制事实见
[`runtime-contract/README.md`](./runtime-contract/README.md)。
