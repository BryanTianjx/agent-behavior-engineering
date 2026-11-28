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

### 本轮补强（E5 符合性负向测试面）

- **Conformance 负向检测**（`abe-conformance`）
  - 事件乱序 `ABE-CONF-013`、事件缺失 `ABE-CONF-014`、时钟偏差 `ABE-CONF-015`
    均为 error 级诊断 → 结论只能是 `PARTIAL`（缺可信观测时不得判定完整符合）。
  - 证据伪造 `ABE-CONF-016`（载荷摘要与 `integrity_digest` 不符）与
    `ABE-CONF-017`（`trust_level` 越过该条证据的策略值）记为违规 →
    结论为 `NON_CONFORMANT`。
  - 新增 `PayloadRepository` 与 `check_with_payloads`：只有重算载荷摘要才可能
    声称完整性已校验；未提供载荷时 `assurance_note` 明确披露该限制。
- **四态序列化名称**修正为规范写法 `CONFORMANT` / `NON_CONFORMANT` /
  `PARTIAL` / `INCONCLUSIVE`（此前 `Conforming` 被序列化为 `CONFORMING`，
  与 ABE-ADR-011 的四态命名不一致）。
- **负向 fixture**：`fixtures/conformance/` 新增 5 份轨迹
  （乱序 / 缺失 / 时钟偏差 / 摘要不符 / 信任越级），
  期望诊断在 `fixtures/expected-diagnostics/<同名>.json`；
  `crates/abe-conformance/tests/negative_trajectories.rs` 逐份校验
  「具体态 + 非 CONFORMANT + error 级诊断」。

### 本轮修复的真实缺陷

- **参考 Runtime 证据信任等级自证**：`record_tool_evidence` 把工具结果直接写成
  `trust_level = externally_confirmed`，而 `TrustPolicy::evaluate(Tool, ToolResult,
  Verified)` 的策略值只有 `self_reported` —— Runtime 自己产出的证据按策略评级比
  其声明低两级，等于工具给自己升了两级。现改为**一律取策略值**
  （`record_runtime_evidence` 同样改走 `evaluate`），并把 `ABE-CONF-017` 的上界
  从「生产者类别的固定上限」收紧为「该条证据的策略值」：
  `Tool` 只有在 `evidence_type = external_confirmation`（工具代理外部系统的确认
  回执）时才能声明 `externally_confirmed`，`tool_result` 声明更高即为越级。
- **契约 `EV-TOOLRESULT` 的信任要求**：原 `externally_confirmed` 只有依赖
  「自证」才能满足，属不可诚实达成的要求；修正为 `self_reported`，与
  `TrustPolicy::evaluate` 一致。工具结果的保证改由 `integrity_digest`
  （`ABE-CONF-016`）、`tool_call_id` 关联与时钟偏差（`ABE-CONF-015`）承担。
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
- **证据要求未绑定生产者（冒名面）**：强制证据的「是否齐备」判定只比较
  `evidence_type` 与 `trust_level`，不看 `producer_kind` / `source` —— 信任等级按
  策略下调后，一份 `agent + tool_result + self_reported` 的信封即可冒充工具产物
  满足 `EV-TOOLRESULT`（Agent 的策略上界正是 `self_reported`，连 `ABE-CONF-017`
  都不会触发）；`runtime + tool_result + runtime_observed` 同理。现要求匹配同时
  绑定 `producer_kind`（IR 新增可选字段 `evidence_requirements[].producer_kind`，
  编译进契约同名字段）与 `source`（等于信封 `producer`，或为 `source_ref` 的整段
  前缀），**缺失绑定按「不可满足」处理**，诊断点名缺失维度（`ABE-CONF-010`）；
  参考 Runtime 的证据自报名改为契约声明的来源（`read-only-tool` 而非内部代号
  `reference-tool`），否则它自己产出的证据满足不了自己消费的契约。

### 已知限制

- 外部形式化工具（TLC / Alloy Analyzer）尚未锁定版本并纳入可复现安装流程；
  在此之前 `abe verify` 返回 `UNKNOWN`。
- 跨模型验证规则引擎（CV-001…CV-010）尚未实现；当前仅有单模型语义校验。
- 参考 Runtime 尚未实现，PoC 的「Runtime 拒绝非法动作」仍由契约比对替代。
- 证据要求的生产者绑定只校验**声明的身份**（`producer_kind` / `producer` /
  `source_ref`），不做签名与身份认证：伪造自报名的信封仍可能满足要求，
  需 ABE-ADR-008 的签名 / 校验机制补足。
- `fixtures/{invalid,warnings,cross-model}` 下的 IR 样例尚未声明
  `evidence_requirements[].producer_kind`；这些样例不参与符合性证据匹配，
  若被 `abe conformance` 使用，其证据要求按「不可满足」处理（fail-closed）。
- `research-agent` 与 `durable-toolcall` 示例尚未落地。
