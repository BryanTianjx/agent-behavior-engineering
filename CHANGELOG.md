# 变更日志

本文件记录 ABE 项目的显著变更。格式参考 [Keep a Changelog](https://keepachangelog.com/)，
版本号遵循 [语义化版本](https://semver.org/lang/zh-CN/)。

## [Unreleased]

### 已完成

- **E0 Repo Bootstrap**：建立 22 crate 的 Cargo Workspace，冻结依赖方向分层
  （ABE-ENG-001 §5.1），接入 `cargo fmt` / `clippy -D warnings` / `test` 质量门禁。
- **Canonical IR v0.1**：强类型 IR 类型、引用模型、规范化序列化与摘要
  （ABE-ENG-001 §7.1）。
- **JSON Schema 2020-12 子集**：`canonical-ir` / `behavior-profile` /
  `runtime-contract` / `evidence` 四套 Schema，结构校验与语义校验分离。
- **Validator**：引用完整性与 R1.0 语义规则集（终态出边、可达性、证据与
  capability 绑定）。
- **Backend Adapter**：`ModelBackend` 契约 + MSC / SDL / BPMN 三个原生格式后端。
- **可视化层**：`VisualizationBackend` 契约 + Mermaid 派生视图
  （ABE-ADR-011）。原生格式仍为权威产物。
- **Compiler**：带 fail-closed 门禁的 Runtime Contract 生成 + Mapping Manifest
  （含映射类型、假设与语义损失）。
- **Evidence / Conformance**：Evidence Envelope、信任策略（Agent 自述封顶
  `SelfReported`）与四态符合性判定。
- **形式化适配器**：TLA+ 与 Alloy 的受限子进程 Adapter；工具不可用时返回
  `UNKNOWN`，不当作通过。
- **CLI**：`init` / `validate` / `model generate` / `model check` / `visualize` /
  `verify` / `compile` / `conformance` / `report`。
- **REST API**：`/v1/projects`、`/v1/projects/{id}/validate`、
  `/v1/projects/{id}/contracts`、`/v1/conformance/checks`、`/v1/jobs/{job_id}`。
- **PoC 资产**：Tool Agent 端到端样例与 6 类符合性轨迹 fixture。
- **文档**：ABE-ADR-011（原生格式为权威产物，可视化为派生视图）。

### 本轮新增（负向 Fixture / Cross-model Validator / 参考 Runtime）

- **负向 Fixture 矩阵**
  - `fixtures/invalid/`（7 份，必须产生 error 级诊断）
    与 `fixtures/warnings/`（3 份，仅产生 warning 级诊断，
    在 `--strict` 下阻断）**分离**：避免「仅告警样例混在必须阻断的目录里」。
  - `fixtures/expected-diagnostics/` 逐份声明期望诊断；
    期望项缺失即测试失败（防止错误被静默忽略）。
  - 新增测试 `crates/abe-validator/tests/fixture_matrix.rs`：
    每份 invalid fixture 必须至少一个 error；每份 warning fixture 不得含 error；
    期望诊断必须全部命中；示例 IR 本身必须无 error（反向保证基线合法）。
- **Cross-model Validator**（`abe-validator::cross_model`）
  - `CrossModelRule` trait + `CrossModelValidator` 规则引擎；
    规则可分布在不同层级 crate，由调用方组合。
  - 已实现 CV-002（BPMN/SDL ↔ IR）、CV-003（BPMN ↔ MSC 交互完整性）、
    CV-004（MSC ↔ SDL 状态一致性）、CV-009（IR ↔ Runtime Contract 覆盖）。
  - IR 是**连接键**：各视图都是 IR 的派生投影，跨模型检查回答
    「视图是否忠实反映 IR、视图之间是否自洽」，IR 永远是判据。
  - `abe cross-check` CLI 命令。
- **参考 Runtime**（`abe-conformance::runtime`）
  - 消费 Runtime Contract，在派发前强制检查
    **状态 → 动作授权 → Capability** 三道门禁。
  - POC-006（缺 Capability）与 POC-007（非法状态）**真的被拒绝**，
    拒绝本身记录为可观测的 `ActionRejected` 事件并带元素引用。
  - 契约无初始状态时**拒绝启动**（fail-closed）。
  - `abe run` CLI 命令，产出 `events.json` / `evidence.json`。
  - 明确边界：**不**取代 Completion Authority，**不**持有长期凭据，
    **不**执行真实外部副作用（由注入的 `ToolExecutor` 负责）。
- **新增语义规则 SEM-006**
  - 要求 capability 或非 low 风险的动作必须绑定到至少一条转换；
    否则 Runtime Contract 无法约束其可派发状态，
    不变量（如 I2）会被静默丢失 —— 「转换伪无损」风险变体。

### 本轮新增（ABE VIS Phase 1：静态模型可视化）

- **统一节点标识**（`abe-model::visualization::diagram`）
  - `DiagramNode`（`node_id` + `ir_element_ref` + 属性）与 `DiagramEdge`
    （`source` / `target` / `relation` / `ir_element_ref`）：节点 id 由 IR 元素引用
    或 crate 名派生，**不依赖** Mermaid 行号或图形坐标；同一 IR 元素在不同视图中
    得到同一 `node_id`。
  - `DiagramArtifact`：携带 `source_ir_digest` / `source_facts_digest`、
    `is_derived_view`、`known_semantic_losses`，并可从 IR 派生视图无损转换为
    `ModelArtifact`（两条渲染路径共用同一份内容，不允许漂移）。
  - `DiagramTraceIndex`：节点 ⇄ IR 元素**双向**定位索引。
- **视图扩展**：`sequence` / `state` / `flowchart` / `activity` / `workflow` /
  `architecture` / `dependency`。`sequence` / `state` 的视图文面保持不变；
  `flowchart` 的文面已随统一节点模型重写（节点改用形状语法内联标签、转换改用
  `A --> B: label` 标签位，并去掉按 `action_refs` 生成的 5 条无意义动作自环），
  原因是旧文面把状态与动作混写在同一节点语法里，自环也不表达任何 IR 关系。
  仓库内示例产物 `examples/tool-agent/generated/diagrams/*.mmd` 已用新 CLI 重新生成，
  同时修正了 `state` 视图 `WAITING_TOOL --> RUNNING` 标签的基线遗留漂移
  （旧文件写 `collect_result`，工具输出为 `message:MSG-002`）。
- **架构事实单一来源**（`abe_core::architecture`）：crate 分层表与内部 path 依赖
  从架构门禁测试中抽出，门禁与依赖视图消费同一份事实，视图不可能与门禁结论漂移；
  未登记分层的 crate 会让事实构造直接失败，而不是让规则静默失效。
- **IR 引用补齐**：`ElementRefKind` 增加 `Message` / `Resource`（IR 已存在但此前
  无法引用）；新增 `CanonicalIrPackage::contains_element` 作为「节点可定位到 IR 元素」
  的判据入口。
- **导出**：`svg` / `png` / `pdf` 三种格式，内置确定性布局与写出器（PNG 使用内置
  光栅器 + stored-deflate 编码器，PDF 使用基础字体），**不依赖外部工具**；
  PNG / PDF 的非 ASCII 标签降级为 `?` 并写入导出 `warnings`（文本保真用 SVG）。
- **CLI**：`abe visualize --view <v>` / `--format <f>` / `--architecture-root <root>` /
  `--json`（打印节点级追溯索引）。

### 本轮修复的真实缺陷

- **MSC 解析器**：在 `=>` 处切分后却把 sender 与 receiver 都从右侧读取，
  导致 receiver 恒为空，**所有 MSC 消息都解析失败**。
- **SDL 解析器**：用未 trim 的目标状态构造 `StableId`，所有转换都解析失败。
- **BPMN 解析器**：未提取 `abe:irElementRef` 扩展，
  导致「活动未映射到 IR Action」（POC-005）**无法检出**。
- **BPMN 生成器**：`abe:` 命名空间未声明，扩展元素不是合法 XML。
- **CLI `validate --json`**：结构层失败时只输出 stderr 字符串，
  没有 JSON 诊断 —— 违反 ENG-001 §10「所有验证命令均应支持机器可读 JSON 诊断」。
- **示例 IR**：`dispatch_read_tool` 未绑定到任何转换，
  契约无法表达不变量 I2「只能在 WAITING_TOOL 派发」；
  `TR-004` 的触发器语义错误（用了动作触发而非消息触发）。

### 已知限制

- 外部形式化工具（TLC / Alloy Analyzer）尚未锁定版本并纳入可复现安装流程；
  在此之前 `abe verify` 返回 `UNKNOWN`。
- 跨模型验证规则引擎（CV-001…CV-010）尚未实现；当前仅有单模型语义校验。
- 参考 Runtime 尚未实现，PoC 的「Runtime 拒绝非法动作」仍由契约比对替代。
- `research-agent` 与 `durable-toolcall` 示例尚未落地。
