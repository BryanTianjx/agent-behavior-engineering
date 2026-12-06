# ABE-ADR-003 — 项目存储

- 状态：**Accepted**（已由评审人签署；可作为实现判据）
- 决策主题（ENG-001 §16）：项目存储
- §16 初始建议：文件包优先，SQLite 作为本地索引 / 状态存储
- 起草日期：2026-11-28
- 上位依据：ABE-ENG-001 R1.0 §4（存储选型）、§5（`abe-storage` 职责）、§6（仓库目录与产物入库）、§9.2（API 侧幂等导入）
- 关联决策：ABE-ADR-002（模块化单体）、ABE-ADR-008（Evidence 信任模型）
- 评审记录：见 §6

## 1. 背景

ABE 项目包要能在 Git 中评审、能被人直接阅读、能在无服务端的干净环境复跑。同时需要按 `project_id` / `artifact_id` 快速检索产物。把二者混为一谈会带来两种失败：数据库成为事实源导致不可 diff、或纯文件导致索引全量扫描。

## 2. 决策

1. **文件包是权威存储。** 项目 manifest、IR、模型产物、报告以文件形式落盘并纳入版本控制；可 Git diff。
2. **SQLite 仅作本地索引与状态存储。** 索引记录 `project_id` / `artifact_id` / `artifact_kind` / `relative_path` / `digest`，**不**定义领域语义、**不**作为行为事实来源。
3. **索引可重建。** 索引丢失可由文件包重建；不得出现「索引里有、文件里没有」被当作有效状态。
4. **摘要为一致性锚点。** 文件内容的 `digest` 是索引与文件之间的一致性判据。
5. **多人协作再评估 PostgreSQL。** R1.0 不引入服务端数据库；引入须另立 ADR。

## 3. 备选方案与冲突处置

| 方案 | 冲突点 | 处置 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 以 SQLite 为唯一存储（含 IR 与产物正文） | | 不采纳 | — | — | — | — |
| 纯文件、无索引 | | 不采纳（索引作为派生） | — | — | — | — |
| 首期直接上 PostgreSQL | | 延后 | — | — | — | — |
| 文件包 + SQLite 索引（索引可重建） | 与 §4 / §5 一致 | **采纳** |

## 4. 后果

- **正面**：项目包可用 Git 评审与回滚；索引损坏不致命；干净环境可复跑。
- **代价**：需要维护文件与索引之间的一致性检查。
- **风险与缓解**：索引与文件漂移 → 以 `digest` 比对并在不一致时报错，而不是静默采用索引值。

## 5. 实施状态（实测）

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
| --- | --- | --- | --- | --- | --- | --- |
| 文件包存储（manifest + 摘要） | Implemented | `crates/abe-storage/src/file_store.rs`（`FileStore`、`StoredProject`） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| SQLite 本地索引 | Implemented | `crates/abe-storage/src/sqlite_index.rs`（`SqliteIndex`、`IndexRow`） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 「索引非事实源」声明 | Implemented | `crates/abe-storage/src/sqlite_index.rs` 模块文档 | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 项目 manifest / 包结构 | Implemented | `crates/abe-project/src/{manifest,package}.rs` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 产物追溯图 | Implemented | `crates/abe-project`（`ArtifactGraph` / `ArtifactNode`） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 服务端数据库（PostgreSQL） | | — | — | — | — | — |

## 6. 评审记录

### 6.1 评审范围与依据

- 评审对象：本 ADR 第 2 节决策 1–5。
- 评审判据：`docs/guides/adr-process.md`「评审判据」四条。
- 证据来源：`crates/abe-storage/src/*.rs`、`crates/abe-project/src/*.rs`、ENG-001 §4 / §5 / §6。

### 6.2 评审判据核对

| 判据 | 核对结果 | 说明 |
| --- | --- | --- |
| 冲突点被显式列出并给出处置 | ✅ | §3 四个方案及处置 |
| 不采纳方案说明为何不违反基线 | | 引用 §4 / §5 / §6 | — | — | — | — |
| 决策可翻译为「可做 / 不可做」 | ✅ | 决策 2、3 为禁止性判据 |
| 后果含风险及缓解 | ✅ | §4 索引漂移 → digest 比对 |

### 6.3 结论建议（Agent 整理，**不是**评审结论）

与 §16 初始建议一致，落点与代码一致。**建议 Accepted**。该建议不构成评审结论。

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
