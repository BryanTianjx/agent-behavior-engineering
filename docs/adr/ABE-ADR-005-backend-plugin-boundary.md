# ABE-ADR-005 — Backend 插件边界

- 状态：**Accepted**（已由评审人签署；可作为实现判据）
- 决策主题（ENG-001 §16）：Backend 插件边界
- §16 初始建议：Trait + Adapter；不加载任意不可信动态代码
- 起草日期：2026-11-28
- 上位依据：ABE-ENG-001 R1.0 §4、§5（Backend crate 职责与禁止项）、§5.1（依赖方向）、§8.1–§8.2（Trait 与 Descriptor）、§11（安全与可信边界）、§17（插件安全风险）
- 关联决策：ABE-ADR-001（IR 权威性）、ABE-ADR-004（模型交换格式）、ABE-ADR-006（形式化工具运行方式）、ABE-ADR-011（可视化后端同构）
- 评审记录：见 §6

## 1. 背景

Backend 是「IR → 原生模型」的转换实现，数量会增长（MSC / SDL / BPMN，未来 UML / SCXML / PlantUML）。若通过动态库加载第三方实现，等于把任意代码执行引入 ABE 进程；若不做契约化，则每个后端各自定义能力与损失，无法统一门禁。

## 2. 决策

1. **Backend 以 Trait + 静态 Adapter 接入。** `ModelBackend`（`generate` / `parse` / `validate` / `descriptor` / `check_capabilities`）定义契约；编译期静态链接，不做插件扫描。
2. **不加载任意不可信动态代码。** 不使用 `dlopen` / 动态库插件；需要外部工具时按 ADR-006 以受限子进程运行。
3. **能力必须自声明。** `BackendDescriptor` 必须声明：`backend_id`、`backend_version`、`supported_language_version`、`supported_ir_features`、`unsupported_features`、`mapping_types`、`generate/parse/round_trip` 支持情况、外部工具与版本、资源限制、诊断定位能力、确定性等级、`known_semantic_losses`（§8.2）。
4. **能力不足必须显式失败。** `check_capabilities` 返回 `CapabilityReport`；不支持的 IR 特性不得静默降级或丢弃。
5. **后端不得定义 Canonical IR 语义。** Backend 只能消费 IR，不得反向修改 IR 语义，也不得执行 Runtime 状态机。
6. **每个 Backend 必须自带正 / 负 / 边界用例**（§4「测试」行），并纳入 CI Golden 校验。

## 3. 备选方案与冲突处置

| 方案 | 冲突点 | 处置 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 动态库插件（`libloading` 扫描目录） | | 不采纳 | — | — | — | — |
| WASM 沙箱插件 | | 延后，须先立 ADR | — | — | — | — |
| 每个 Backend 独立子进程 | | 不采纳（仅外部工具用子进程） | — | — | — | — |
| Trait + 静态 Adapter + Descriptor 声明 | 与 §5 / §8.1 / §8.2 一致 | **采纳** |

## 4. 后果

- **正面**：无任意代码执行面；能力与损失可被编译器与校验器统一消费；新增后端不改核心。
- **代价**：新增 Backend 需要随 ABE 一起编译发布，不能热插拔；Descriptor 维护成本转移给后端作者。
- **风险与缓解**：Descriptor 与实际行为不一致 → CI 以 Golden / 往返用例校验产物，Descriptor 与产物共同回归。

## 5. 实施状态（实测）

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
| --- | --- | --- | --- | --- | --- | --- |
| `ModelBackend` Trait | Implemented | `crates/abe-model/src/backend.rs`（`pub trait ModelBackend`） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| `BackendDescriptor` 能力声明 | Implemented | `crates/abe-model/src/backend.rs`；`crates/abe-backend-*/src/generator.rs` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| MSC / SDL / BPMN 三个静态 Adapter | Implemented | `crates/abe-backend-{msc,sdl,bpmn}` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 动态库加载 | **未实现**（决策禁止） | 仓库内无 `libloading` / `dlopen` 依赖（实测 grep 无命中） |
| 内存安全基线 | Implemented | 各 crate 声明 `#![forbid(unsafe_code)]`（实测 23 处） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 可视化后端同构接入 | Implemented | `crates/abe-model/src/visualization/mod.rs`（`VisualizationBackend`） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |

## 6. 评审记录

### 6.1 评审范围与依据

- 评审对象：本 ADR 第 2 节决策 1–6。
- 评审判据：`docs/guides/adr-process.md`「评审判据」四条。
- 证据来源：`crates/abe-model/src/backend.rs`、`crates/abe-backend-*/src/*.rs`、`Cargo.toml` 依赖树。

### 6.2 评审判据核对

| 判据 | 核对结果 | 说明 |
| --- | --- | --- |
| 冲突点被显式列出并给出处置 | ✅ | §3 四个方案及处置 |
| 不采纳方案说明为何不违反基线 | | 引用 §11 / §17 / §4 | — | — | — | — |
| 决策可翻译为「可做 / 不可做」 | ✅ | 决策 2、5 为禁止性判据 |
| 后果含风险及缓解 | ✅ | §4 Descriptor 漂移 → Golden 回归 |

### 6.3 结论建议（Agent 整理，**不是**评审结论）

与 §16 初始建议一致，无动态加载实现（符合禁止性条款）。**建议 Accepted**。该建议不构成评审结论。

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
