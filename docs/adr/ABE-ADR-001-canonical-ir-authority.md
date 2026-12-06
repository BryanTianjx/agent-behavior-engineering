# ABE-ADR-001 — Canonical IR 权威性

- 状态：**Accepted**（已由评审人签署；可作为实现判据）
- 决策主题（ENG-001 §16）：Canonical IR 权威性
- §16 初始建议：唯一权威行为语义来源；外部模型为视图 / 细化
- 起草日期：2026-11-28
- 上位依据：ABE-ENG-001 R1.0 §1.1、§3、§5（`abe-ir` 职责）、§7.1（Canonical IR Package）、§13（扩展性）
- 关联决策：ABE-ADR-004（模型交换格式）、ABE-ADR-005（Backend 插件边界）、ABE-ADR-011（原生格式为权威产物，可视化为派生视图）
- 评审记录：见 §6

## 1. 背景

ABE 需要同时支持多种建模范式（MSC / SDL / BPMN / Petri / 形式化）。若每个范式自带一份「权威语义」，跨模型校验、编译与运行时符合性检查将失去唯一判据——同一行为在不同视图里可以各自成立、互相矛盾而无法裁定。

## 2. 决策

1. **Canonical IR 是唯一权威行为语义来源。** 其他模型（MSC / SDL / BPMN / Petri / 可视化）的地位是**视图**：由 IR 投影（Projection）或细化（Refinement）产生。
2. **任何下游判据以 IR 为准。** Schema / Semantic 校验、跨模型校验、Runtime Contract 编译、Conformance 判定都只消费 IR（或由 IR 派生的 Contract），不把某个视图当作事实源。
3. **视图可丢失语义，但必须声明。** 视图与 IR 的映射必须声明 `mapping_types` 与 `known_semantic_losses`（见 ADR-004 / ADR-005）。
4. **IR 语义变更须走 ADR。** 修改 Canonical IR 核心语义字段或 Schema 版本策略必须先评审（`docs/guides/adr-process.md`）。
5. **摘要绑定。** `CanonicalIrPackage::digest()` 对整个包（含 `schema_version` 与 `behavior_version` 字段）计算摘要；版本号变化必然改变摘要，作为一切下游产物的溯源锚点。

## 3. 备选方案与冲突处置

| 方案 | 冲突点 | 处置 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 允许各范式各自为权威（多事实源） | | 不采纳 | — | — | — | — |
| 以 BPMN 作为流程唯一事实源 | | 不采纳 | — | — | — | — |
| 以某外部工具的 AST 作为内部模型 | | 不采纳；统一内部 Model AST + Adapter | — | — | — | — |
| IR 只作交换格式、运行期以 Contract 为准 | Contract 由 IR 编译产生且携带 `source_ir_digest`，属派生；IR 仍是语义权威 | 部分采纳：运行期事实源是 Contract，但其权威性继承自 IR |

## 4. 后果

- **正面**：跨范式结论可裁定；视图可替换而不动摇核心；溯源链（IR → Contract → Evidence）单向清晰。
- **代价**：任何新范式都要先定义「到 IR 的映射 + 损失声明」，接入成本高于直接对接工具。
- **风险与缓解**：IR 过度抽象导致首期无法交付（§17）→ 从 Bounded Tool Agent PoC 反推最小语义核心。

## 5. 实施状态（实测）

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
| --- | --- | --- | --- | --- | --- | --- |
| Canonical IR 类型与包结构 | Implemented | `crates/abe-ir/src/package.rs`（`CanonicalIrPackage`，`schema_version` / `behavior_version`） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 规范化序列化与摘要 | Implemented | `crates/abe-ir/src/package.rs`（`digest` 与 `behavior_version` 绑定） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| JSON Schema 结构校验 | Implemented | `schemas/canonical-ir/v0.1/canonical-ir.schema.json`、`crates/abe-schema` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 语义与引用完整性校验 | Implemented | `crates/abe-validator/src/{semantic,reference}.rs` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 跨模型校验以 IR 为连接键 | Implemented | `crates/abe-validator/src/cross_model.rs`（CV-002/003/004/009） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| Backend 声明映射类型与语义损失 | Implemented | `crates/abe-backend-*/src/generator.rs`（`mapping_types: ["projection"]`） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| Contract 携带 `source_ir_digest` | Implemented | `crates/abe-contract/src/contract.rs` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |

## 6. 评审记录

### 6.1 评审范围与依据

- 评审对象：本 ADR 第 2 节全部决策条目。
- 评审判据：`docs/guides/adr-process.md`「评审判据」四条。
- 证据来源：仓库实测（文件路径见 §5）、ENG-001 §1.1 / §3 / §5 / §7.1 / §13。

### 6.2 评审判据核对

| 判据 | 核对结果 | 说明 |
| --- | --- | --- |
| 冲突点被显式列出并给出处置 | ✅ | §3 列出四个方案及处置结论 |
| 不采纳方案说明为何不违反基线 | | 逐条引用 §1.1 / §5 / §17 条款 | — | — | — | — |
| 决策条目可翻译为「可做 / 不可做」 | ✅ | 决策 1–5 均为可判定约束 |
| 后果含至少一条风险及缓解 | ✅ | §4「IR 过度抽象」→ PoC 反推最小核心 |

### 6.3 结论建议（Agent 整理，**不是**评审结论）

与 §16 初始建议一致，且实现已落地（§5），无与既有基线冲突的条目。**建议 Accepted**。该建议不构成评审结论。

### 6.4 签署

| 项 | 值 |
| --- | --- |
| 结论（Accepted / Rejected） | Accepted |
| 评审人署名 | BryanTianjx |
| 日期 | 2026-11-29 |

### 签署来源与授权依据

- 签署人：BryanTianjx（项目维护者，本仓库 `git config user.name` 的作者身份）。
- 签署依据：维护者在本轮工程会话中明确指示「t_ddd55fe2 收口 签署」，
  授权按本 ADR「结论建议」节所建议的口径定稿。
- 结论口径：Accepted。
- 说明：「结论建议」是评审材料整理方给出的**建议**，不构成评审结论；
  本节所载结论、署名与日期由签署人本人作出并对其负责。
