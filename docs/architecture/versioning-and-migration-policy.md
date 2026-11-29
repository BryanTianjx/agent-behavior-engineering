# 版本兼容与迁移策略（Versioning & Migration Policy）

| 属性 | 内容 |
| --- | --- |
| 文档编号 / 版本 | ABE-POL-VER-001 / 1.0 |
| 状态 | 生效（治理文档） |
| 上位依据 | ABE-ENG-001 R1.0 §7.1（Canonical IR Package）、§7.2（Runtime Contract）、§7.3（Evidence Envelope）、**§15（版本策略与兼容性）**、§14（CI 与质量门禁）、§17（风险清单） |
| 关联决策 | [ABE-ADR-001](../adr/ABE-ADR-001-canonical-ir-authority.md)、[ABE-ADR-004](../adr/ABE-ADR-004-model-exchange-format.md)、[ABE-ADR-007](../adr/ABE-ADR-007-runtime-contract-responsibility.md)、[ABE-ADR-008](../adr/ABE-ADR-008-evidence-trust-model.md) |
| 关联文档 | [证据策略](evidence-policy.md)、[依赖方向约束](dependency-direction.md) |
| 适用对象 | Schema 维护者、Backend / Verifier 作者、Compiler 实现者、项目包迁移执行者、接入方 Runtime 维护者 |

---

## 1. 原则

1. **单一版本号不成立。** 一个 `0.1.0` 不能同时代表软件、IR Schema、Behavior、Profile、Backend、Rule Set、Contract、Evidence 八件事。每个版本对象各自独立演进（ENG-001 §15）。
2. **历史不可静默重解释。** 既有项目包不得因为工具升级而自动用新 Schema 或新规则重新解释（ENG-001 §15 第二条）。
3. **迁移必须显式且留痕。** 任何跨版本解释都必须是一次显式迁移，产出迁移报告；报告是迁移的一部分，不是可选文档。
4. **破坏性变更升主版本。** 语义破坏一律升主版本；新增可选字段或能力按兼容规则演进（ENG-001 §15 第三条）。
5. **一切可复现。** 所有转换必须能追溯到确切规则版本与工具版本，支持历史产物复现（ENG-001 §15 第四条）。

## 2. 版本对象总表（ENG-001 §15 全量）

| # | 版本对象 | 独立版本字段 | 演进粒度 | 谁负责升版 | 破坏性判定 |
| --- | --- | --- | --- | --- | --- |
| 1 | **ABE Product** | `product_version` | 软件发布 | 维护者 | 二进制 / CLI 行为不兼容 |
| 2 | **Canonical IR Schema** | `schema_version` | 结构兼容性 | Schema 维护者 | 既有包无法通过校验 |
| 3 | **Behavior Model** | `behavior_version` | 行为语义 | 建模者 / IR 维护者 | 行为语义变更 |
| 4 | **Behavior Profile** | `profile_version` | 验证 / 建模要求 | Profile 维护者 | 要求集合变化导致结论变化 |
| 5 | **Backend** | `backend_version` | 转换实现 | Backend 作者 | 映射类型 / 语义损失 / 产物格式变化 |
| 6 | **Rule Set** | `rule_set_version` | 验证规则 | Validator 维护者 | 同一输入结论变化 |
| 7 | **Runtime Contract** | `contract_version` | 运行时消费契约 | Compiler 维护者 | Runtime 无法按旧方式消费 |
| 8 | **Evidence Schema** | `evidence_schema_version` | 证据结构 | Evidence 维护者 | 既有证据信封无法通过校验 |

## 3. 各版本对象演进规则

### 3.1 ABE Product — `product_version`

- 记录位置：`Cargo.toml` 的 `[workspace.package] version`；`abe.project.yaml` 的 `toolchain.abe_version`。
- 主版本：CLI 命令、退出码、JSON 输出结构或默认行为发生不兼容变化。
- 次版本：新增命令 / 新增可选输出字段 / 新增 Backend。
- 修订：缺陷修复且不改变输出语义。
- 约束：`product_version` **不**代表 IR 兼容性，也不代表 Contract 兼容性；不得用它替代 §2 其他字段。

### 3.2 Canonical IR Schema — `schema_version`

- 记录位置：`CanonicalIrPackage.schema_version`（`crates/abe-ir/src/package.rs`）、`schemas/canonical-ir/<version>/`、`abe.project.yaml` 的 `ir_schema_version`。
- 兼容（次版本）：新增**可选**字段；新增枚举值且消费方按「未知即忽略」处理；放宽约束。
- 破坏（主版本）：删除 / 重命名字段；字段类型或语义变化；收紧必填约束；`additionalProperties: false` 下新增必填字段。
- **门禁**：IR Schema 变更必须产出兼容性报告（ENG-001 §14）。CI 的 `ir-schema-compatibility`
  job **无条件执行**：用 `abe schema compatibility-report` 比对「base 提交里的同名 Schema」
  与「当前 Schema」（基线是可复现的 git 引用，不是本地临时副本），得到新增 / 删除 / 变更
  三类字段清单；随后 `abe schema check-compatibility-report` **解析并逐项比对**已提交报告
  `docs/specifications/ir-schema-compatibility-report.{json,md}`。破坏性变更、报告漏项 /
  过期项、结论不一致一律失败，不存在按 PR 标题 `[schema]` 绕过的路径。
  报告由工具生成（`abe schema compatibility-report --baseline-ref <ref> ...`），
  不得手工编辑；同一对 Schema 两次运行输出逐字节一致。
- **禁止**：为迁就某个 Backend 而修改 Canonical IR 语义；Backend 的私有 AST 不得进入 IR。

### 3.3 Behavior Model — `behavior_version`

- 记录位置：`CanonicalIrPackage.behavior_version`。
- 变更条件：状态机、动作、交互、约束等**行为语义**发生实质变化。仅格式化、仅补充 `requirements` 文本不构成版本变化。
- 兼容：新增可选行为（不改变既有路径语义）、补充注释与追溯链接。
- 破坏：删除或重命名行为元素、改变转换可达性、改变动作授权条件。
- 与 `schema_version` 的关系：结构不变而语义变化 ⇒ 只升 `behavior_version`；结构变化 ⇒ 两者分别按各自规则升版，**不得**用一个号代替另一个。
- 摘要绑定：`CanonicalIrPackage::digest()` 覆盖整个包（含 `schema_version` / `behavior_version` 字段，
  序列化失败时回退为 `package_id:behavior_version` 摘要）；版本号变化必然改变摘要。

### 3.4 Behavior Profile — `profile_version`

- 记录位置：`schemas/behavior-profile/v0.1/` 的 `profile_version`（必填）、`abe.project.yaml` 的 `behavior_profile.version`、`RuntimeContract.profile_version`。
- 变更条件：必需的建模视图集合、验证层级、必需保证检查项发生变化。
- **关键规则**：Profile 变化可能改变结论。同一条执行在 `BP-01 v0.1` 下判定为符合、在 `v0.2` 下可能变为部分符合——因此 Contract **必须**带 `profile_version`，Conformance 报告必须回显它。
- 兼容：新增可选检查项（默认关闭）。
- 破坏：新增默认开启的强制检查项、改变等级要求（例如把某证据要求从 `self_reported` 提到 `externally_confirmed`）。

### 3.5 Backend — `backend_version`

- 记录位置：`BackendDescriptor.backend_version`（`crates/abe-backend-*/src/generator.rs` 使用 `env!("CARGO_PKG_VERSION")`）、`supported_language_version`、`TransformationManifest` 中的 backend 版本、`abe.project.yaml` 的 `toolchain.backends`。
- 变更条件：映射实现、支持子集、语义损失声明、产物格式、解析器行为变化。
- **强制要求**：任何 Backend 变更必须同时更新 `supported_ir_features` / `unsupported_features` / `mapping_types` / `known_semantic_losses`；语义损失声明只增不减，除非附证据说明损失已被消除。
- 兼容（修订）：产物字节级稳定、语义损失不变。
- 破坏（主版本）：产物格式变化、新增语义损失、支持子集收窄。
- 门禁：Golden Test + Round-trip / Projection Test + 语义损失报告（ENG-001 §14「Backend 变更」行）。

### 3.6 Rule Set — `rule_set_version`

- 记录位置：`abe-transform` 的 `RuleSet.rule_set_version`、`TransformationManifest.rule_set_version`、`abe-compiler` 构造参数中的 `rule_set_version`、`abe-model` 工件上的 `rule_set_version`。
- 变更条件：任何会影响判定结果的语义规则、跨模型规则或映射规则变化。
- **关键规则**：同一输入在同一 `rule_set_version` 下必须得到同一结论。规则变化但版本未升 = 缺陷。
- 兼容（修订）：仅诊断文案、定位精度变化，不影响通过/失败。
- 破坏（主版本）：新增阻断规则、改变严重度、改变匹配语义。
- 复现：历史结论必须能用当时的 `rule_set_version` 重放；无法重放即视为不可审计。

### 3.7 Runtime Contract — `contract_version`

- 记录位置：`RuntimeContract.contract_version`（`crates/abe-contract/src/contract.rs`）、`RuntimeCompatibility.min_contract_version` / `max_contract_version`。
- 变更条件：允许状态 / 转换 / 动作、能力要求、证据要求、禁止行为、`runtime_compatibility` 语义变化。
- **兼容区间**：Runtime 必须声明自己接受的闭区间 `[min_contract_version, max_contract_version]`；区间外必须拒绝启动，不得「尽力执行」。
- **不得回退**：Contract 变更禁止能力声明回退和未声明字段（ENG-001 §14「Contract 变更」行）。
- 不兼容（主版本）：新增强制字段、收紧允许行为、变更证据要求等级。
- 溯源：`source_ir_id` + `source_ir_digest` + `profile_version` + `mapping_manifest_ref` 为必填，缺一不得发布。

### 3.8 Evidence Schema — `evidence_schema_version`

- 记录位置：`schemas/evidence/<version>/evidence.schema.json`；目标记录字段为 `evidence_schema_version`。
- 变更条件：证据信封结构、必填字段、枚举取值、载荷引用方式变化。
- 兼容（次版本）：新增可选字段；新增枚举值且消费方按未知值保留原文。
- 破坏（主版本）：删除 / 收紧必填字段、改变 `integrity_digest` 算法或口径、改变 `trust_level` 语义。
- 约束：`additionalProperties: false`，因此任何新增字段都是**结构变更**，必须升版并同步迁移。
- **当前差距**：`EvidenceEnvelope` 结构体与 `schemas/evidence/v0.1` 均**未**携带 `evidence_schema_version` 字段；版本只能从 Schema 目录路径推断。详见 §7 GAP-VER-03。

## 4. 执行期版本固定（Pin Set）

执行（Execution）启动时必须冻结以下六项，并写入 Assurance Bundle（ENG-001 §15 第一条）：

| 固定项 | 来源 | 缺失后果 |
| --- | --- | --- |
| IR Digest | `CanonicalIrPackage.digest` | 无法证明「用的是哪份 IR」 ⇒ 结论不可审计 |
| Contract Version | `RuntimeContract.contract_version` | 无法判断 Runtime 是否在兼容区间内 |
| Profile Version | `RuntimeContract.profile_version` | 无法判断判定标准版本 |
| Policy / Rule Set Version | `rule_set_version` | 无法复现判定 |
| Backend Version | `manifest.toolchain.backends` / `BackendDescriptor` | 无法复现模型产物 |
| Product Version | `toolchain.abe_version` | 无法复现工具行为 |

规则：

- **P-1** 缺任一固定项 ⇒ 不得标记为可发布 / release-ready（ENG-001 §3.1 第 5 条）。
- **P-2** 固定项一旦写入 Bundle，不得在执行后回填或覆盖。
- **P-3** 在同一执行内混用不同 Backend / Rule Set 版本必须显式记录，并视为跨版本比较。

## 5. 迁移报告要求

任何显式迁移都必须产出迁移报告，随迁移一同评审、一同入库。报告最少包含：

| 字段 | 说明 |
| --- | --- |
| `migration_id` | 唯一标识 |
| `from` / `to` | 每个受影响版本对象的旧值 → 新值（可多行） |
| `scope` | 受影响的项目 / 包 / 产物清单 |
| `rationale` | 为什么必须迁移，不迁移会怎样 |
| `diff_summary` | 结构性差异摘要（字段增删、枚举变化、规则变化） |
| `semantic_impact` | 语义影响：哪些既有结论可能改变，改变方向（变严 / 变松） |
| `replay_result` | 用旧版本重放与用新版本重放的结果对比 |
| `rollback` | 回滚路径与回滚后仍可读的版本组合 |
| `evidence_refs` | 支撑上述结论的证据（测试、Golden、diff、摘要） |

规则：

- **M-1（禁止静默）** 无报告的迁移视为破坏性变更，必须阻断（ENG-001 §14「IR Schema 变更」行）。
- **M-2（不得改历史）** 迁移只能产生**新**产物，不得原地覆盖旧产物或旧结论；旧版本必须仍可读。
- **M-3（结论重算）** 迁移后必须重算受影响的 Conformance / Verification 结论，并列出结论变化清单；只迁移数据不重算结论视为未完成。
- **M-4（可回滚）** 迁移报告必须写明回滚路径；无法回滚的迁移需显式标注并说明为何可接受。

## 6. 兼容性判定矩阵

| 变更 | patch | minor | major | 需要迁移报告 | 需要重算结论 |
| --- | --- | --- | --- | --- | --- |
| 修复缺陷、不改语义 | ✅ | | | 否 | 否 |
| 新增可选字段 / 可选检查 | | ✅ | | 否 | 否 |
| 新增默认开启的检查 / 收紧约束 | | | ✅ | 是 | 是 |
| 删除或重命名字段 | | | ✅ | 是 | 是 |
| 改变语义损失声明 | | | ✅（Backend） | 是 | 是 |
| 改变判定规则 | | | ✅（Rule Set） | 是 | 是 |
| 改变证据要求等级 | | | ✅（Profile / Contract） | 是 | 是 |

## 7. 当前实现状态与差距（实测）

以 `9085900` / `f6b2089` 基线实测：

| 版本对象 | 字段落地位置 | 状态 |
| --- | --- | --- |
| ABE Product | `Cargo.toml` workspace version；`toolchain.abe_version` | 已实现 |
| Canonical IR Schema | `CanonicalIrPackage.schema_version`；`schemas/canonical-ir/v0.1`；`ir_schema_version` | 已实现 |
| Behavior Model | `CanonicalIrPackage.behavior_version` | 已实现 |
| Behavior Profile | `schemas/behavior-profile/v0.1` 必填 `profile_version`；`RuntimeContract.profile_version` | 已实现 |
| Backend | `BackendDescriptor.backend_version`；`toolchain.backends` | 已实现（版本取自 crate 版本，非独立号） |
| Rule Set | `RuleSet.rule_set_version`；`TransformationManifest.rule_set_version`；compiler 参数 | 已实现（校验规则集自身未强制携带版本） |
| Runtime Contract | `contract_version`；`RuntimeCompatibility` 区间 | 已实现 |
| Evidence Schema | `schemas/evidence/v0.1` | **部分**：结构体与 Schema 均无 `evidence_schema_version` 字段 |

| ID | 差距 | 影响 | 建议处置 |
| --- | --- | --- | --- |
| GAP-VER-01 | `abe-validator` 的语义规则集未强制暴露 `rule_set_version` | 同一 IR 换版本后结论变化无法归因 | 规则集增加版本字段并在报告中回显 |
| GAP-VER-02 | Backend 版本取自 crate 版本，未与语义损失声明联动 | 语义损失变化可能不触发版本变化 | 建立「损失声明变更 ⇒ 必须升版」检查 |
| GAP-VER-03 | `EvidenceEnvelope` 缺 `evidence_schema_version` | 证据无法自证结构版本，只能靠目录推断 | 新增字段（破坏性，需升版 + 迁移报告） |
| GAP-VER-04 | 无迁移报告模板与自动检查 | M-1 无法自动阻断 | 提供模板并接入 CI |

差距只记录事实；修复属实现范围，另行开卡，本策略文档不做代码变更。

## 8. 门禁挂钩

| 门禁 | 触发条件 | 检查内容 | 位置 |
| --- | --- | --- | --- |
| IR Schema 兼容性报告 | 每次 push / PR（无条件） | 用工具重算基线（base 提交）→ 当前的字段差异，解析已提交报告并逐项比对；破坏性变更 / 漏项 / 过期项一律失败 | `.github/workflows/ci.yml` → `ir-schema-compatibility`（`abe schema compatibility-report` + `abe schema check-compatibility-report`） |
| Backend Golden / 往返 | Backend 变更 | 产物稳定 + 语义损失报告 | ENG-001 §14 |
| Contract 兼容性 | Contract 变更 | Runtime Compatibility Test；禁止能力回退 | ENG-001 §14 |
| 全量质量门禁 | 每次变更 | `cargo fmt --check`、`clippy -D warnings`、`cargo test` | `.github/workflows/ci.yml` → `quality` |

## 9. 变更记录

| 版本 | 日期 | 变更 | 依据 |
| --- | --- | --- | --- |
| 1.0 | 2026-11-28 | 初版：八个版本对象逐一成文、执行期 Pin Set、迁移报告要求、兼容矩阵、实现差距登记 | ENG-001 §15 / §14 / §7.1–§7.3 |
| 1.1 | 2026-11-29 | §3.2 与 §8 的 Schema 门禁改为实质性校验：CI 无条件执行、基线取 base 提交、解析已提交报告并逐项比对、破坏性变更必失败（ABE-GOV-02）；策略规则本身不变 | ENG-001 §14 / §15 |
