# ABE-AUD-004 全面工程审计与整改基线 R1.0

| 属性 | 值 |
|---|---|
| 审计编号 / 版本 | ABE-AUD-004 / R1.0 |
| 日期 | 2026-12-07 |
| 仓库 | BryanTianjx/agent-behavior-engineering |
| 审计基线 | main @ `4e8f8fae0bd4087176eadca7ba2cc94f5d88d918` |
| 状态 | Completed — Findings Open |
| 总体判定 | **Not Ready：当前 main 必需 CI 未通过，P0/P1 整改未闭环** |
| 方法 | GitHub 源码/文档静态审阅 + GitHub Actions 运行记录核验 |

## 1. 执行摘要

本轮以 2026-12-07 当前 main commit `4e8f8fae0bd4087176eadca7ba2cc94f5d88d918` 为事实基线，审查架构治理、Canonical IR、Rust crate 边界、Runtime / Contract / Conformance、Evidence / Trust、Storage、Visualization、测试和 CI、工程治理闭环。

**审计结论：Not Ready。** 最新 main push CI run [#105 / 47764217354](https://github.com/BryanTianjx/agent-behavior-engineering/actions/runs/47764217354) 整体失败。16 个 job 中 8 个失败、8 个成功。失败项包括 Rust 格式门禁、Windows Storage 全量回归、Mutation 工具安装、ADR 一致性门禁、四个 Fuzz target 构建。主质量 job 在 rustfmt 失败后跳过 Clippy、Build、Test、Dependency Audit，因此不能声称当前 main 的完整质量验证通过。

本轮没有将既有 ABE-AUD-003 / ABE-VIS-001 开放任务简单复制为新 Issues。新增 #74 记录本轮新发现的 Rust 格式回归，新增 #75 作为跨审计周期协调 Issue，并将现存问题的最新证据补充到 #46、#50、#51、#52、#54、#55。

## 2. 审计范围与限制

### 2.1 范围
1. 架构治理：README、Cargo workspace、依赖方向、ADR-001 至 ADR-013、工程规范与版本策略。
2. Canonical IR / Model：IR package、transition、backend、validator、compiler。
3. Runtime / Contract / Conformance：执行契约、执行结果语义、事件、时间戳、验证入口。
4. Evidence / Trust：Envelope、完整性摘要、Producer Identity、TrustPolicy、证据消费。
5. Storage：项目根隔离、symlink、原子写入、SQLite、跨平台测试。
6. Visualization：独立前端、只读边界、Bundle、ABE-VIS-001 R1.1 backlog。
7. 工程质量：Rust / Frontend CI、Fuzz、Mutation、SBOM、ADR gate、平台矩阵。
8. 整改治理：既有 #44–#57 与 #60–#73 的状态复核和去重。

### 2.2 限制
- 本轮未在本地重新执行 cargo / frontend 全量测试；动态结论仅引用已有 GitHub Actions run 与 job logs。
- 未运行的 workflow 不得记为 PASS；被跳过的步骤不构成验收证据。
- 对密码学真实性、操作系统竞态、真实第三方 Runtime hook 等静态审阅不能证明的事项，列为“需验证风险”，不将其表述为已证实漏洞。
- 本报告不是第三方渗透测试或发布安全认证。

## 3. 架构基线观察

### 3.1 结构
仓库包含 22 个 Rust workspace crates、独立 `frontend/visualization-workspace/`、Rust CI 与 Frontend CI workflow、13 项 ADR。Cargo workspace crate 数量与 README 声明一致；workspace 设置 `unsafe_code = "forbid"`，Storage 使用 `cap-std` 作为 capability-based 文件访问基础。

### 3.2 正向观察
- Canonical IR 被定义为行为语义唯一权威来源；MSC / SDL / BPMN 是派生建模视图。
- Runtime Contract 独立表达状态、动作、能力要求、动作约束与 Evidence Binding。
- Evidence Policy 区分证据强度、来源可信度、完整性和业务完成判定。
- Visualization 前端独立于 Cargo workspace，Frontend CI 有只读断言。
- 依赖方向文档和架构测试尝试复用 `abe-core::architecture` 的机器可读依赖事实。
- Storage 已采用目录句柄相对访问和原子写入设计。

这些是架构结构方面的正向观察，不抵消后续 CI 失败和实现风险。

### 3.3 基线治理差异
ABE-ENG-001 R1.1 与 ABE-VIS-001 R1.1 已在独立分支 `docs/abe-vis-accepted-eng-baseline` 完成 Accepted 文档修订，但该分支尚未纳入本次 main 基线。Accepted R1.1 可作为已签署的架构决策依据，但不能误写为已进入 main；应通过独立 PR 审核纳入主线，本审计不自动合并。

## 4. CI 证据

### 4.1 最新 main push
- Run: [#105 / 47764217354](https://github.com/BryanTianjx/agent-behavior-engineering/actions/runs/47764217354)
- Commit: `4e8f8fae0bd4087176eadca7ba2cc94f5d88d918`
- 结论：`failure`

### 4.2 Job 结果

| Job | 结果 | 说明 |
|---|---|---|
| Format / Lint / Build / Test | **FAIL** | `cargo fmt --all --check` 失败；Clippy、Build、Test、Dependency Audit 跳过 |
| Storage Path Safety (Windows) | **FAIL** | path-security 11/11 通过；完整 Storage suite 5 pass / 1 fail |
| Mutation Testing (Deep) | **FAIL** | crates.io 不存在 `cargo-mutants =0.18.0` |
| ADR Consistency Gate | **FAIL** | ADR-011 §5 Implemented 行缺少 `code_path`，24 条错误 |
| Fuzz (msc_parser) | **FAIL** | cargo-fuzz 拒绝 `--locked` 参数 |
| Fuzz (sdl_parser) | **FAIL** | 同上 |
| Fuzz (bpmn_parser) | **FAIL** | 同上 |
| Fuzz (ir_parser) | **FAIL** | 同上 |
| TLA+ Model Check | PASS | 本次 job 成功 |
| Alloy Model Check | PASS | 本次 job 成功 |
| Quality Gate (Deep) | PASS | 不替代主质量 job |
| License / SBOM Consistency | PASS | 不等同于完整依赖审计 |
| IR Schema Compatibility | PASS | 本次 job 成功 |
| Schema Fixtures | PASS | 本次 job 成功 |
| Release Artifacts | PASS | 不代表发布授权 |
| Storage Path Safety (Linux) | PASS | Linux path-security 与 Storage suite 成功 |

### 4.3 结论
1. 主质量 job 在格式检查失败后没有执行 Clippy、Build、Test、Dependency Audit。
2. Deep Quality PASS 不能覆盖被跳过的主质量步骤。
3. 四个 Fuzz job 在 build 阶段失败，没有 fuzz campaign 证据。
4. Mutation job 在工具安装阶段失败，没有 mutation score / surviving-mutant 证据。
5. 本次变更未触发 Frontend workflow，本轮没有新的 Frontend CI 结论。

## 5. 发现清单

### AUD4-F01 — P0：Rust 格式门禁在 main 失败
- 分类：Confirmed CI regression
- 位置：`.github/workflows/ci.yml` 的 `quality / Check formatting`。
- 证据：[run #105 job 146445551953](https://github.com/BryanTianjx/agent-behavior-engineering/actions/runs/47764217354)。
- 现象：`cargo fmt --all --check` 在 BPMN / MSC / SDL fuzz regression tests、`abe-conformance` collector / provenance / runtime、`abe-evidence/src/trust.rs`、`abe-ir/src/package.rs` 和 `abe-storage` 等文件报告格式差异。
- 影响：同一 job 后续 Clippy、Build、Test、Dependency Audit 全部跳过，main 必需质量门禁未通过。
- 整改：执行格式化并审阅纯格式 diff；随后完整运行主质量 job，确认后续步骤实际执行。
- Issue：[#74](https://github.com/BryanTianjx/agent-behavior-engineering/issues/74)。

### AUD4-F02 — P0：ADR Consistency Gate 与 ADR-011 当前状态表不一致
- 分类：Confirmed CI failure / governance evidence gap
- 位置：`scripts/check_adr_consistency.py`；`docs/adr/ABE-ADR-011-native-formats-and-derived-visualization.md` §5。
- 证据：[run #105 job 146445552094](https://github.com/BryanTianjx/agent-behavior-engineering/actions/runs/47764217354)。
- 现象：门禁报告 24 条错误，集中在 ADR-011 §5 标记为 Implemented 的条目缺少 `code_path`。
- 静态观察：脚本中 `status_is_valid = True` 使生命周期状态合法性检查失去实际约束能力。
- 影响：ADR 状态不能形成“状态 → 代码位置 → 测试 → CI / 验证证据”的审计闭环。
- 整改：统一证据 schema；Implemented 要求存在的代码定位；Tested / Verified / Released 分别要求测试、验证和发布证据；修正状态枚举与路径解析并添加负向测试。
- Issue：[#46](https://github.com/BryanTianjx/agent-behavior-engineering/issues/46)，既有 Issue，本轮已补充当前 CI 证据。

### AUD4-F03 — P1：Fuzz 命令参数不兼容
- 分类：Confirmed CI configuration defect
- 位置：`.github/workflows/ci.yml` Fuzz Testing matrix。
- 证据：[run #105 jobs 146445552107 / 552151 / 552161 / 552179](https://github.com/BryanTianjx/agent-behavior-engineering/actions/runs/47764217354)。
- 现象：cargo-fuzz 0.11.1 的 `cargo fuzz build` 拒绝 `--locked` 参数，四个 target 均在 build 阶段失败。
- 影响：未进入 fuzz 执行阶段，无 fuzz 时长、执行次数或 crash corpus 证据。
- 整改：按 cargo-fuzz CLI 契约修正参数；固定并记录工具链；证明四个 target 均 build + run。
- Issue：[#51](https://github.com/BryanTianjx/agent-behavior-engineering/issues/51)，既有 Issue，本轮已补充证据。

### AUD4-F04 — P1：Mutation job 使用不可安装版本
- 分类：Confirmed CI toolchain pin defect
- 位置：`.github/workflows/ci.yml` Mutation Testing job。
- 证据：[run #105 job 146445552049](https://github.com/BryanTianjx/agent-behavior-engineering/actions/runs/47764217354)。
- 现象：`cargo install cargo-mutants --version 0.18.0 --locked` 返回 crates.io 中不存在 `cargo-mutants =0.18.0`。
- 影响：Mutation 未执行，未产生可用于门禁的报告。
- 整改：使用已发布且可验证版本；固定版本；执行 Mutation 并强制解析 JSON 报告、阈值和例外登记；安装失败/报告缺失必须失败。
- Issue：[#52](https://github.com/BryanTianjx/agent-behavior-engineering/issues/52)，既有 Issue，本轮已补充证据。

### AUD4-F05 — P1：Windows Storage 全量回归未通过
- 分类：Confirmed cross-platform regression
- 位置：`crates/abe-storage/src/confined.rs` 与 Storage tests；CI Windows matrix。
- 证据：[run #105 job 146445552030](https://github.com/BryanTianjx/agent-behavior-engineering/actions/runs/47764217354)。
- 现象：Windows path-security suite 11/11 通过；完整 Storage suite 5 pass / 1 fail，失败项 `confined::tests::logical_identity_is_preserved_on_unix`。
- 影响：Windows 全量 Storage 回归仍为红色。
- 整改：检查平台专属测试断言、logical ID 到 physical directory name 的编码映射及反向解析；补充 Windows/Linux 等价性和映射碰撞负向测试。
- Issue：[#54](https://github.com/BryanTianjx/agent-behavior-engineering/issues/54)，既有 Issue，本轮已补充证据。

### AUD4-F06 — P1：Storage symlink race 仍需 adversarial proof
- 分类：Security risk requiring validation，不是已证实漏洞。
- 位置：`crates/abe-storage/src/confined.rs` 的 symlink component 检查及后续读取。
- 观察：存在 `symlink_metadata` 组件检查，之后再经目录句柄读取。需要证明检查与打开之间无法被并发替换路径组件而越界。
- 整改：评估 cap-std / OS handle-relative no-follow 语义；审查 Linux 与 Windows reparse-point；加入并发替换 final file / directory component 的重复竞态测试。
- Issue：[#55](https://github.com/BryanTianjx/agent-behavior-engineering/issues/55)，既有 Issue，本轮已补充证据。

### AUD4-F07 — P1：Runtime 仍有 Epoch 时间戳哨兵
- 分类：Confirmed implementation gap
- 位置：`crates/abe-conformance/src/runtime.rs` 的 reconciliation、contract verification / binding evidence 路径。
- 观察：主要 Runtime 构造路径已使用 `SystemClock`，但多个数据结构仍直接写入 `1970-01-01T00:00:00Z`。
- 影响：观察时间、验证时间和持久化时间可能被错误表达为真实时间。
- 整改：统一注入 Clock；区分 `observed_at` / `persisted_at`；不可用时间显式表达；增加生产路径哨兵扫描和时钟回拨测试。
- Issue：[#50](https://github.com/BryanTianjx/agent-behavior-engineering/issues/50)，既有 Issue，本轮已补充证据。

### AUD4-F08 — P1：Evidence 签名与身份验证仍需证明真实 verifier 链路
- 分类：Trust-boundary risk requiring verification，不是已证实密码学绕过。
- 位置：`crates/abe-evidence/src/trust.rs` 的 `ProducerIdentity` / `TrustPolicy::effective_trust_at`。
- 观察：策略检查 `authenticated`、`revoked`、`signature_valid` 和 `signature_verified_by`。这些字段可序列化；注释要求由 consumer 设置，但必须证明实际 consumer verifier 在信任提升前完成 key resolution、签名算法与覆盖范围校验、撤销/过期检查，且不可信输入不能伪造这些字段。
- 整改：明确签名验证接口、可信 Key Resolver、签名覆盖字段、key rotation/revocation、注入时钟和 consumer verification receipt；加入真实正负密码学测试向量。
- Issue：[#47](https://github.com/BryanTianjx/agent-behavior-engineering/issues/47)，既有 Issue，继续保留。

### AUD4-F09 — P1：真实 Runtime 采集和端到端证据链仍需独立验收
- 分类：Integration / assurance completeness risk。
- 追踪：[#56](https://github.com/BryanTianjx/agent-behavior-engineering/issues/56)、[#57](https://github.com/BryanTianjx/agent-behavior-engineering/issues/57)。
- 要求：证明真实 Runtime ToolCall request/response、execution ID、tool_call_id、runtime_event_id、Capability/Policy 决策、可信时间和 Evidence Envelope 可一一关联；缺失、重放、伪造、乱序或跨 execution 混用必须 fail closed。
- 验收限制：Generic Adapter / Reference Runtime 内部测试不能证明 Hermes、Codex 等第三方 Runtime 已有真实 hook/collector。未实现适配器必须标记 unsupported / unverified。

## 6. 既有 Issue 状态复核

### 6.1 ABE-AUD-003 #44–#57

| Issue | 本轮状态观察 | 处置 |
|---|---|---|
| #44 CI YAML | 当前 main workflow 能解析并启动多个 job；原始根级孤立 `|` 本轮未复现 | 保留历史；重新核验后再决定关闭 |
| #45 质量门禁 fail-closed | 当前 fuzz/mutation job 对失败确实返回失败；仍需复核所有报告和深度测试路径 | 保留 |
| #46 ADR lifecycle/evidence | 当前 ADR gate 失败；状态校验实现也需修正 | 本轮补充证据 |
| #47 签名/key expiry | TrustPolicy 有验证标志与 provenance 检查，但真实 verifier/key resolver 仍需证明 | 保留 |
| #48 Verified loading anchor | `ReferenceRuntime::new_verified` 已要求至少一个 expected digest；仍需核验 loader/API 全部入口 | 不据此关闭 |
| #49 Runtime outcomes | 当前代码出现 `NotStarted`、`FailedNoEffect`、`Indeterminate` 等区分 | 以负向测试和恢复语义决定关闭 |
| #50 Clock/timestamp | Epoch 时间戳仍残留 | 本轮补充证据 |
| #51 Fuzz | 四个 fuzz job 在参数阶段失败 | 本轮补充证据 |
| #52 Mutation | 工具版本安装失败，Mutation 未执行 | 本轮补充证据 |
| #53 SBOM | 本轮 License/SBOM job PASS；仍需验证缺失 SBOM / 无效 license 的负向门禁 | 保留 |
| #54 Windows Storage | Windows 全量 suite 失败 | 本轮补充证据 |
| #55 Symlink race | 仍需竞态证明 | 本轮补充证据 |
| #56 Runtime collectors | 真实第三方 Runtime hook / collector 需独立验收 | 保留 |
| #57 Evidence chain | 真实来源链需端到端验收 | 保留 |

Issue open 不代表所有相关代码均未实现；代码中出现相关结构也不代表满足验收。关闭必须有负向测试、CI 和独立审查证据。

### 6.2 ABE-VIS-001 R1.1 #60–#73
本轮未重复创建 Visualization Issues。#60–#73 继续作为独立 Visualization backlog，按原依赖图推进。Visualization 完成不能替代本报告的 P0 主线 CI 修复。

## 7. 整改优先级

### Phase 0 — 恢复主线门禁（P0）
1. #74：修复 Rust 格式差异，重新运行主质量 job。
2. #46：修复 ADR-011 §5 证据字段与 lifecycle checker。
3. 重新触发 CI，确保 Clippy、Build、Test、Dependency Audit 实际执行，ADR gate 通过。

### Phase 1 — 测试基础设施（P1）
1. #51：修正 cargo-fuzz 参数，确保四个 target build + run。
2. #52：更换有效 cargo-mutants 版本，执行 mutation report gate。
3. #54：修复 Windows Storage regression，Linux/Windows 全量 suite 均通过。
4. #45：复核所有失败处理，确保工具失败、目标缺失、报告缺失不能被吞掉。

### Phase 2 — 安全与可信语义（P1）
1. #50：清除生产路径 Epoch 时间戳，统一 Clock 注入。
2. #47：真实签名验证、Key Resolver、撤销/过期与签名覆盖范围。
3. #55：Storage symlink race / reparse point adversarial proof。
4. #56 / #57：至少一个真实 Runtime 完成采集和可信证据链验收。

### Phase 3 — 架构与产品深化
1. 推进 ABE-VIS-001 #60–#73。
2. 将 Accepted ABE-ENG-001 R1.1 / ABE-VIS-001 R1.1 通过独立 PR 纳入 main。
3. 建立审计发现到 ADR、代码、测试、CI run、release evidence 的双向追溯。

## 8. 全局关闭门禁

每个 AUD-004 任务关闭必须满足：
- [ ] 明确复现或不复现的 commit SHA。
- [ ] 代码定位和测试定位到文件/模块/测试名称。
- [ ] 正向测试及对应负向测试。
- [ ] 证明失败不会被吞掉、降级成 PASS 或错误提升信任。
- [ ] 对应 CI job 实际运行，附 run URL、commit SHA、job 结果和日志。
- [ ] 跨平台矩阵及跳过项明确。
- [ ] ADR / 规范 / README 实现状态和残余风险已更新。
- [ ] 非实现者独立审查。
- [ ] 未经明确授权不得自动 merge、release 或关闭不满足证据条件的 Issue。

## 9. 产物与治理状态

- 审计报告：`docs/audits/ABE-AUD-004_Full_Engineering_Audit_R1.0.md`
- 新 Issue：[#74 Rust formatting gate](https://github.com/BryanTianjx/agent-behavior-engineering/issues/74)
- 协调 Issue：[#75 AUD-004 remediation tracking](https://github.com/BryanTianjx/agent-behavior-engineering/issues/75)
- 已向 #46、#50、#51、#52、#54、#55 补充本轮核验结果。
- 基线为 main commit `4e8f8fae0bd4087176eadca7ba2cc94f5d88d918`。
- 报告写入独立分支 `audit-abe-aud-004-r1`；main 未修改。
- 未创建 PR、未合并、未发布；未自动关闭任何 Issue。
- 本报告未声称本轮本地执行了全量 Rust / Frontend 测试。

**最终判定：Not Ready。优先恢复 P0 主线质量门禁，再完成 P1 可信执行与跨平台整改。**
