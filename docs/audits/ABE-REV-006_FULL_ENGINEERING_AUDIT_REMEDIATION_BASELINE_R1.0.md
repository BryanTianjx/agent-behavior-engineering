# ABE-REV-006 — 全面工程审计与整改基线 R1.0

- 审计对象：`BryanTianjx/agent-behavior-engineering`（private）
- 审计基线：`d0745b992a81420614282fd70299f7c36f24504f`（2026-12-15 推送的 main）
- 本基线形成：2026-12-15
- 审计性质：基于 GitHub 状态与源码的**静态工程 Review**；未完成本地全量动态测试、并发攻击、真实 Hermes Hook、正常 Runner 下的完整 CI 验收。
- CI 现状：run `49543819420`（d0745b9）全部 job 因账户支付失败/消费上限未解除而 `not started`（2–3 秒），不是代码失败；最后绿色 run 为 2026-12-11 `1560804aee`。因此本基线不把任何 CI 状态当作 PASS。
- 当前整改提交：`b2cb810`（ABE-REV-001，未推送；账户计费未解，不能触发可用 CI）。

## 1. 状态词（严格区分）

| 状态 | 含义 |
| --- | --- |
| Fixed in Code | 代码已改，但可能缺测试/CI/复核 |
| Tests Added | 已加正向/负向测试 |
| Tests Passed | 本地对应测试已实跑通过（不含 CI） |
| Independently Reviewed | 独立复核/QA 已确认（本基线未取得） |
| Issue Closed | 仅在上述证据齐备且 CI 绿/复核完成后关闭 |

本地全绿不等于 CI 绿；`cargo test --workspace` 绿只证明本地测试通过。

## 2. 发现与状态

| 编号 | 优先级 | 问题 | 主要模块 | 当前状态 | 关联任务 | 下一阶段 |
| --- | --- | --- | --- | --- | --- | --- |
| ABE-REV-001 | P0 | Evidence Binding 比较 Producer 自报 `trust_level`，未使用 Consumer 验证后的 `effective_trust_level` | abe-evidence/binding.rs, abe-conformance/assurance_view.rs | Fixed in Code (`b2cb810`) + Tests Passed（workspace 绿）；独立复核/CI 待 | #45（CI 门禁）、#75（协调） | Phase 1 |
| ABE-REV-002 | P0 | CI 无法形成有效执行证据（账户计费导致 not started） | CI / 账户 | 外部阻塞，未修复 | #45, #75 | Phase 0 |
| ABE-REV-003 | P0 | main 无强制分支保护（GitHub Free 私有库，rulesets 403） | 仓库治理 | 外部阻塞（需 Pro/公开/自托管） | #77 | Phase 0 |
| ABE-REV-004 | P1 | 缺少真实密码学 Producer 验证闭环（Trust Anchor/Key Resolver/Signature Verifier/Revocation/Receipt） | abe-evidence/trust.rs | 部分：`effective_trust_at` 检查字段但无独立签名验证实现；未修复 | #75（后续） | Phase 1 |
| ABE-REV-005 | P1 | Storage 读取未落实目录句柄级隔离（`open_file_no_follow` 最终 `File::open` 绝对路径，存在 TOCTOU） | abe-storage/confined.rs | 源码缺口仍在；#55 曾以本地测试关闭，需复核/补句柄级修复 | #55（历史） | Phase 2 |
| ABE-REV-006 | P1 | API 非 Loopback 监听在无 Token 时允许无认证 | abe-api/routes.rs, abe-cli/main.rs | 未修复 | #75（后续） | Phase 2 |
| ABE-REV-007 | P1 | TLA+/Alloy 仍将 `properties_encoded=false`，IR 性质未编码 | abe-formal-tla/alloy/projector.rs | 未修复 | #75（后续） | Phase 3 |
| ABE-REV-008 | P1 | 真实第三方 Runtime Hook 端到端接入未完成 | integrations/*, runtime adapter | 未完成 | #75（后续） | Phase 4 |
| ABE-REV-009 | P1 | Assurance 报告新鲜度/输入 digest/工具版本未强制展示 | abe-conformance/assurance_view.rs, UI | 部分（known_semantic_losses 已承认）；未修复 | #75（后续） | Phase 2/5 |
| ABE-REV-010 | P2 | Durable Execution 仅内存状态，无持久化恢复 | abe-conformance/durable_execution.rs | 未实现 | — | Phase 5 |
| ABE-REV-011 | P2 | Bundle Contract 版本/来源/兼容策略治理待加强 | frontend bundle | 部分（v0.1 校验）；未正式治理 | #71/#72 相关 | Phase 5 |
| ABE-REV-012 | P2 | TUI 仍处设计阶段 | product | 未实现 | — | Phase 5 |
| ABE-REV-013 | P2 | 审计报告/规范版本统一治理 | docs/audits, docs/specifications | 本基线是首个统一登记；R1.1 正文/ADR 状态待治理 | #75（协调） | Phase 0/5 |

### 2.1 本轮已落地（ABE-REV-001）

`b2cb810` 变更：

- `crates/abe-evidence/src/binding.rs`：`EvidenceRequirementBinding::gap` 要求 `consumer_verified == true` 且存在 `effective_trust_level`，比较的是 Consumer 有效信任；新增 `BindingGap::UnverifiedEvidence`（dimension `verification`）。
- `crates/abe-conformance/src/runtime.rs`：正向测试把 Reference Runtime 证据标为 Consumer 验证并增加“未验证不满足”负向断言。
- `crates/abe-conformance/tests/behavior_analysis.rs`：新增 `unverified_evidence_does_not_satisfy_requirements`；正向测试显式 `verify_consumer_evidence`。
- `crates/abe-conformance/tests/integration_examples.rs`、`negative_trajectories.rs`、`poc_conformance.rs`：正向示例/POC 显式标记 Consumer 验证，保持 CONFORMANT 语义。
- `crates/abe-api/src/routes.rs`：接口入口清空客户端/文件证据的 `consumer_verified`/`effective_trust_level`，防止客户端自证；新增“客户端验证标志不被信任”测试，并把匹配 payload 测试改为“无伪造但未验证则 PARTIAL + verification 缺口”。
- `crates/abe-cli/src/main.rs`：`abe conformance` 同样清空证据的自验证字段；`crates/abe-cli/tests/conformance_payloads.rs`、`example_packs.rs` 更新为 producer-only 证据得到 PARTIAL + 验证缺口的预期。
- 验证：`cargo test --workspace` 全部通过；`cargo clippy --workspace --all-targets -- -D warnings` 通过；`cargo fmt --all --check` 通过。

剩余：独立复核、CI 绿（账户计费）、推送/合并审批；`b2cb810` 目前仅本地。

### 2.2 历史问题的证据状态（不重复创建 Issue）

- #47/#48/#49/#50/#51/#54/#55/#56/#57：已基于本地全绿关闭，评论标注 CI 待补；本次审计中 #55 仍暴露句柄级 TOCTOU 缺口，应作为 ABE-REV-005 的 residual risk 跟踪，不否定已加的负向测试。
- #65/#67/#69/#71/#72：已关闭（契约/矩阵/五维覆盖/基准），#72 的浏览器级真实时序仍仅为 jsdom 证据；如需把“浏览器渲染基准”升级为真实浏览器证据，另起复核。
- #45/#75：保持开放（CI 证据/独立复核/协调）。
- #77：保持开放（GitHub Free/Pro 限制）。

## 3. 整改路线（沿用审计建议）

### Phase 0 — 恢复工程验证能力（最高优先）

- 解除账户支付/消费上限限制（或改 public/自托管 runner），重新执行 main 全部 CI。
- 修复/验证 #45 的 Fuzz/Mutation 深门禁；#77 应用分支保护（需 Pro/公开）。
- 明确 PR Fast Gate 与 Main Deep Gate；未启动的 job 不计 PASS。
- 验收：必要检查实际运行、结果可复现、main 绿；run URL/SHA 记录。

### Phase 1 — Evidence Trust Assurance（ABE-REV-001/004）

- 001 已在 `b2cb810` 落地代码/测试；完成独立复核、CI 绿、推送/合并。
- 004：Trust Anchor Registry、Key Resolver、Signature Verifier（真实密码学）、Revocation/Expiry、Verification Receipt；签名覆盖 Evidence ID/Producer/Execution/Correlation/ToolCall/Type/Source/Timestamp/Payload Digest。
- 验收：伪造高信任等级、伪造 `consumer_verified`/`effective_trust_level`、过期/吊销/错误密钥版本均不能获得高信任结论；负向测试可红可绿。

### Phase 2 — Runtime & Storage Security（005/006/008/009）

- Storage：目录句柄相对打开、拒绝 symlink/reparse、Linux/Windows 竞态测试；#55 残余缺口补上。
- API：非 Loopback 必须强制认证/拒绝启动；Token 不日志；负向测试；HTTPS/反向代理边界。
- Runtime：Hermes 首个完整 Hook/拦截/事件/证据/Conformance 端到端；故障注入。
- Assurance：freshness/input digest/tool version/verification status/evidence integrity/missing evidence 展示。

### Phase 3 — Formal Verification（007）

- Property IR、属性类型（Safety/Liveness/Invariant/Deadlock/Authorization）、TLA+/Alloy 映射、`NOT_SUPPORTED`、Assurance Gap、已知反例回归。
- 验收：注入已知反例证明工具发现违规；未编码属性不能显示 VERIFIED。

### Phase 4 — Runtime Integration（008）

- Hermes Adapter 真实 ToolCall 拦截、事件采集、Evidence、Consumer Verification、Conformance、故障注入；证明真实拦截点而非事后日志。

### Phase 5 — Product Engineering（010/011/012/013）

- Durable 持久化/恢复/fencing/幂等跨重启；Bundle 正式版本/来源/兼容策略；TUI 实现（冻结 CLI/Web 数据接口后）；审计/规范版本与 ADR 状态治理。

## 4. 验证门（每个发现）

1. 复现/根因（当前 main SHA）。
2. 最小完整修复；代码位置更新。
3. 正向 + 负向测试（生产路径）。
4. 相关 CI 实际运行（未启动不算 PASS）。
5. 运行 URL/commit SHA/测试 artifacts。
6. 文档/ADR/审计基线更新；残余风险。
7. 独立复核；`Issue Closed` 仅在此之后。

本地证据与 CI 证据分开记录；本地绿不写 CI PASS。

## 5. 下一步（按审计建议）

1. 账户计费解决后推送 `b2cb810` 并 rerun；取得绿色 run 后复核 001，关闭 #45/#75 的 CI 证据部分（#77 仍需 Pro/公开）。
2. 独立复核 `b2cb810`（evidence binding/CLI/API 清空/负向测试）。
3. 启动 ABE-REV-004 真实签名验证（Phase 1），再进入 Phase 2 Storage 句柄级与 API 认证。
4. 本基线作为统一输入；#45/#75/#77 复用，不新增重复 Issue。任何 commit/push/merge/release 需维护者显式批准。