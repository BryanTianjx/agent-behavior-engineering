# ABE-ADR-004 — 模型交换格式

- 状态：**Accepted**（已由评审人签署；可作为实现判据）
- 决策主题（ENG-001 §16）：模型交换格式
- §16 初始建议：IR JSON；MSC / SDL / BPMN 保持原生格式并附 Manifest
- 起草日期：2026-11-28
- 上位依据：ABE-ENG-001 R1.0 §4（序列化 / MSC / SDL / BPMN 选型）、§6（生成物 manifest 要求）、§7.1、§8.2（`BackendDescriptor`）、§17（伪无损风险）
- 关联决策：ABE-ADR-001（Canonical IR 权威性）、ABE-ADR-005（Backend 插件边界）、ABE-ADR-011（原生格式为权威产物，可视化为派生视图）
- 评审记录：见 §6

## 1. 背景

两种极端都不可接受：把一切统一成单一中间格式（丢失范式原生语义与专业工具兼容性），或允许各范式自由产出而无交换契约（无法跨模型校验、无法复现、无法声明语义损失）。

## 2. 决策

1. **IR 以 JSON + JSON Schema 2020-12 子集交换。** `schemas/canonical-ir/<version>/` 为结构契约；Schema 校验与语义校验分离。
2. **MSC / SDL / BPMN 保持原生格式。** MSC 走 ITU-T Z.120 子集、SDL 走 Z.100 / OpenGEODE 子集、BPMN 走 BPMN 2.0 XML 子集；不把某一种格式当作通用载体。
3. **每个产物必须附 Transformation Manifest。** 最少包含：源 IR 标识与摘要、目标版本、映射类型、语义损失、假设、规则集版本、Backend 版本、工具链版本（对应 `crates/abe-transform/src/manifest.rs` 的 `TransformationManifest`）。
4. **映射类型必须显式。** `Lossless` / `Refinement` / `Projection` / `Approximation` 四类；`Projection` 与 `Approximation` 必须列损失。
5. **禁止隐式丢弃语义。** 无法表达的构造必须出现在 `known_semantic_losses`，并在人类可读输出中呈现（§17 伪无损风险）。
6. **外部解析器不泄漏 AST。** 第三方工具的内部 AST 不得进入 Domain / IR（§5 `abe-model` 职责）。

## 3. 备选方案与冲突处置

| 方案 | 冲突点 | 处置 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 统一输出为 Mermaid / 单一文本格式 | | 不采纳（可视化作为派生视图，见 ADR-011） | — | — | — | — |
| 以 XMI 作为统一交换格式 | | 延后至 R1.1+，须先立 ADR | — | — | — | — |
| IR JSON + 原生格式 + Manifest | 与 §4 / §6 / §8.2 一致 | **采纳** |
| 无 Manifest，仅输出模型文本 | | 不采纳 | — | — | — | — |

## 4. 后果

- **正面**：原生格式可被专业工具继续使用；每个产物可独立复现与审计；语义损失可见。
- **代价**：每个 Backend 都要维护 Manifest 与损失清单；跨格式比较需额外的跨模型规则。
- **风险与缓解**：伪无损声明 → Manifest 中 `mapping_types` 与 `known_semantic_losses` 为必填，CI Golden 用例校验产物稳定。

## 5. 实施状态（实测）

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
| --- | --- | --- | --- | --- | --- | --- |
| IR JSON 序列化 + Schema | Implemented | `crates/abe-ir`、`schemas/canonical-ir/v0.1/canonical-ir.schema.json` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| MSC / SDL / BPMN 原生后端 | Implemented | `crates/abe-backend-{msc,sdl,bpmn}` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 映射类型枚举 | Implemented | `crates/abe-transform/src/manifest.rs`（`MappingType::{Lossless,Refinement,Projection,Approximation}`） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| Transformation Manifest | Implemented | `crates/abe-transform/src/manifest.rs`、`crates/abe-model/src/artifact.rs` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 语义损失声明 | Implemented | `BackendDescriptor.known_semantic_losses`、`crates/abe-backend-*/src/generator.rs` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 产物可复现（CI diff 校验） | Implemented | `.github/workflows/ci.yml` → `schema-fixtures` job（三种后端 `diff -r`） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| JSON 作为通用交换格式（含可视化） | 部分 | 可视化走 Mermaid 派生（ADR-011），不参与交换 |

## 6. 评审记录

### 6.1 评审范围与依据

- 评审对象：本 ADR 第 2 节决策 1–6。
- 评审判据：`docs/guides/adr-process.md`「评审判据」四条。
- 证据来源：`crates/abe-transform/src/manifest.rs`、`crates/abe-backend-*/src/generator.rs`、`.github/workflows/ci.yml`。

### 6.2 评审判据核对

| 判据 | 核对结果 | 说明 |
| --- | --- | --- |
| 冲突点被显式列出并给出处置 | ✅ | §3 四个方案及处置 |
| 不采纳方案说明为何不违反基线 | | 引用 §4 / §5 / §6，并指向 ADR-011 的替代路径 | — | — | — | — |
| 决策可翻译为「可做 / 不可做」 | ✅ | 决策 4、5、6 为禁止性判据 |
| 后果含风险及缓解 | ✅ | §4 伪无损 → 必填损失声明 + Golden |

### 6.3 结论建议（Agent 整理，**不是**评审结论）

与 §16 初始建议一致。**建议 Accepted**。该建议不构成评审结论。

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
