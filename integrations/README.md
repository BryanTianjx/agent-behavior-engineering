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
4. `capability-declaration.md` —— 该 Runtime **实际强制执行**的 Contract 特性清单。

第 4 项是强制的：Runtime 必须声明自己实际强制执行的 Contract Feature，
**未实现的约束不得伪装为已执行**（ABE-ENG-001 §7.2）。
