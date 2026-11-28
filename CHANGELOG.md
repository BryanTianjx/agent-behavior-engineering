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

### 本轮新增（E3 Petri Net 分析 / 外部工具版本登记）

- **Petri Net 分析落地**（`abe-analysis-petri`，POC-014）
  - 从「结构启发式」改为真正的 **P/T 网标记图分析**：`net` 模块定义位置 /
    迁移 / 标记与点火语义（含弧权重、悬空弧不使能），`analysis` 模块在标记图上
    做有界广度优先探索。
  - **死锁**判定：可达标记中无任何迁移使能，且该标记不是终态标记
    （`PetriPlace::final_marking`）。终态无出边属于正常结束，**不再**被误报。
  - **可达性**判定：从初始标记可到达的位置集合；不可达位置、循环行为、
    终态可达性均可报告。
  - 探索有上限（默认 10 000 标记），**截断即结论不完整** ⇒ `UNKNOWN`，
    不得把「没找到反例」当成「已证明」（ENG-001 §8.3）。
  - 新增 `PetriVerifier`（`FormalVerifier` 适配，`isolation = in_process`，
    `external_tool_version = None`）与 `abe verify --verifier petri`。
  - `fixtures/petri/`（4 份：互等资源死锁、非终态死路、全可达正向流、不可达状态）
    与集成测试 `crates/abe-analysis-petri/tests/poc014_petri.rs`。
- **外部工具版本登记机制**（ENG-001 §4、§11）
  - `abe_core::toolpin`：`abe.toolpin/v1` 清单 DTO 与校验（占位版本
    `pinned` / `latest` / `unknown` 等一律拒绝）。
  - `tools/tla/tool.lock.json`（TLC **1.7.4**，`tla2tools.jar`，
    上游公布的 sha1 已登记）与 `tools/alloy/tool.lock.json`
    （Alloy Analyzer **6.2.0**，上游未公布摘要 ⇒ 显式 `null` + 失败关闭）。
  - `abe-formal-tla` / `abe-formal-alloy` 的 `external_tool_version` 与
    `external_tool` 改为从登记清单读取（`include_str!` 内嵌 + 解析），
    代码中不再有 `"pinned"` 字面量；登记无效时返回 `None`（未知）。
  - `tools/scripts/install-tool.sh` / `verify-tool.sh`：可复现下载 + 摘要校验，
    **没有校验值就不算安装成功**（退出码 3）。
  - `abe-backend-sdl` 不再声明未登记的外部工具版本（纯 Rust 子集实现，
    `external_tool_version = None`）；`tools/opengeode/README.md` 记录接入前置条件。
- **缺陷修复**：TLA+/Alloy 工具不可用时构造的诊断此前被丢弃，现在随
  `VerificationReport` 返回并由 `abe verify` 输出（说明「为什么是 UNKNOWN」）。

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
