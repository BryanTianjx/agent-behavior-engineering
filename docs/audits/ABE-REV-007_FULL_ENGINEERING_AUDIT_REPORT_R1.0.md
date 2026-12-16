# ABE-REV-007 — 全面工程审计报告 R1.0

- 审计对象：`BryanTianjx/agent-behavior-engineering`（private）
- 审计基线：`cda1e9b57716feab5b32832822a04b9086982cfd`（2026-12-16 12:29:50 UTC，main）
- 本报告形成：2026-12-16
- 审计范围：GitHub 元数据/CI 状态、源码静态复核、本地针对 REV-017 的构建/测试（不代表完整动态测试）
- 审计结论：**NOT READY FOR PRODUCTION**
- 本轮状态区分：源码已修复（Fixed in Code） / 测试增加（Tests Added） / 测试实际通过（Tests Passed） / CI 实际执行并通过（CI Verified） / 独立复核（Independently Reviewed） / 接受风险（Accepted Risk） / Issue 关闭（Issue Closed）
- 重要边界：本地 `cargo test --workspace` 绿只证明本地测试通过；CI run `49796894458` 因账户计费/消费上限全部 job `not started`（2–3 秒），不是代码失败，因此本报告无 `CI Verified` 证据。

## 1. 仓库/CI 状态

| 项目 | 状态 |
| --- | --- |
| 默认分支 | `main` |
| 最新 HEAD | `cda1e9b`（上一轮），本轮修复后 `6d9a893`（REV-017，未推送） |
| main 保护 | `main.protected=false`，未启用（#77） |
| 开放 Issue | 3（#45/#75/#77） |
| 开放 PR | 0 |
| 最新 CI | run `49810957279`（8c94634）`completed / failure`：14 个 job success，3 个 failure（Alloy, Mutation Deep, TLA+）；此前 `49796894458` 全部 not started（账户计费） |
| 本轮动态测试 | 未执行并发攻击/真实 Hermes 运行/完整 E2E；仅执行本地构建与单元/集成测试 |

## 2. 发现与状态

| 编号 | 优先级 | 问题 | 当前状态 | 证据/位置 | 关闭标准 |
| --- | --- | --- | --- | --- | --- |
| REV-014 | P0 | CI 无有效执行证据（首次实际执行 14 成功/3 失败，run completed failure） | 未解决（CI 已执行但非全绿） | run `49810957279`（8c94634）：14 success / 3 failure（Alloy, Mutation Deep, TLA+）；run `49796894458` 曾全部 not started | 17/17 job 真实 steps/logs/artifacts 且通过（或明确 NOT_STARTED/NOT_SUPPORTED 语义）；run URL/SHA 保留 |
| REV-015 | P0 | main 无强制保护 | 未解决（GitHub Free/Pro 限制） | `main.protected=false`；`.github/BRANCH-PROTECTION-MAIN.md` 仅文档 | GitHub 实际 ruleset/protection 已应用，required checks 运行，#77 关闭；或替代治理机制 |
| REV-016 | P1 | 缺少真实密码学 Producer 验证闭环 | 未解决（REV-001 的字段门禁已修复，但非密码学验证） | `abe-evidence/src/trust.rs` `effective_trust_at` 只检查 metadata；无签名验证器/公钥/Key Resolver；Cargo 无 crypto 依赖 | Trust Anchor/Key Resolver/Verifier/Revocation/Expiry/Canonicalization/Receipt + 伪造/过期/吊销/错误密钥/重放负向测试；`VerifiedEvidence` 内部类型 |
| REV-017 | P1 | 未知 trust_level 字典序回退 | **Fixed in Code + Tests Passed**（`6d9a893`） | `abe-evidence/src/binding.rs` gap() 未知 level 直接 `BindingGap::TrustLevel`；新增 `unknown_required_trust_level_fails_closed` | API/CLI/Conformance/IR 统一 fail-closed；直接 Binding 负向测试绿；CI/独立复核后关闭 |
| REV-018 | P1 | Storage 读取 TOCTOU（`File::open` 绝对路径） | 未解决（#55 关闭但残余缺口） | `abe-storage/src/confined.rs` `open_file_no_follow`：read_link + File::open(full_path) | 目录句柄相对打开/no-follow/逐级验证；Linux/Windows 并发替换测试；不以测试辅助路径绕过生产路径 |
| REV-019 | P1 | 非 Loopback 无 Token 仍无认证 | 未解决 | `abe-api/src/routes.rs` middleware 无 token 放行；`abe-cli` 允许 `--bind 0.0.0.0` | Loopback 允许本地无认证；非 Loopback 无/无效 token 拒绝启动；IPv4/IPv6/wildcard 测试；token 不日志 |
| REV-020 | P1 | TLA+/Alloy 未编码 IR 性质（`properties_encoded=false`） | 未解决 | `abe-formal-tla/alloy/src/projector.rs` | Property IR（Safety/Liveness/Invariant/Deadlock/Authorization/Temporal）；NOT_SUPPORTED/Gap；反例/正向/IR+Model+工具版本绑定 |
| REV-021 | P1 | Hermes 真实 Adapter 缺失（README 称无实现，`enforced_features=[]`） | 未完成 | `integrations/hermes/README.md` | Before/After Hook、ID 关联、Policy 拦截、Allow/Deny、Collector/Evidence/Verification/Conformance；绕过/失效/丢失/重复负向；执行前拒绝证明 |
| REV-022 | P1 | Assurance 报告新鲜度/输入绑定不足 | 部分完成 | `abe-conformance/src/assurance_view.rs` | IR/Model/Contract/Evidence digest、timestamp、tool/rule 版本、verification status、freshness（CURRENT/STALE/UNVERIFIED/UNKNOWN/FAILED）；历史 VERIFIED 不得用于新输入 |
| REV-023 | P2 | Durable 仅内存语义，无持久化恢复 | 未实现（语义模型已有） | `abe-conformance/durable_execution.rs` | 明确产品边界（Runtime 外置）；若实现持久化，须恢复/fencing/幂等/重放测试；不扩张为 Agent Runtime |
| REV-024 | P2 | TUI 设计阶段；Bundle v0.1 来源/兼容契约待强 | 部分完成 | 前端/Product；Bundle v0.1 | TUI 实现（冻结 CLI/Web 数据接口后）；Bundle 版本/Producer/Source IR/Artifact/Runtime/Rule/Compatibility |
| REV-025 | P1 | Issue 关闭状态与验收证据不一致 | 新发现（治理） | #47/#55/#56/#57/#50/#51/#52/#54 的关闭描述与残余代码/文档 | 重新复核；#47/#55/#56/#57 恢复追踪或补新任务；统一状态机；Issue Closed 仅在证据齐备后 |

## 3. 上一轮 P0 复核

- **ABE-REV-001 Evidence Binding**：`b2cb810` 已进入 main。`gap()` 要求 `consumer_verified == true` 且 `effective_trust_level` 存在，并比较 Consumer 有效级别；API/CLI 入口清空客户端/文件自证字段；新增未验证/伪造 effective/降级/客户端自证负向测试。本地 `cargo test --workspace` 全绿、clippy `-D warnings`、fmt 通过。独立复核：静态复核 + 本地测试通过，**但未取得 CI 绿/第三方独立复核**；`Effective_trust_at` 仍非真实密码学（REV-016）。
- **ABE-REV-002 CI**：首次实际执行 `49810957279` 已 `completed / failure`：14 个 job success，3 个 failure（Alloy, Mutation Deep, TLA+）；此前 `49796894458` 全部 not started（计费）。REV-014 未解决（CI 已执行但非全绿）。
- **ABE-REV-003 Branch Protection**：未解决；`main.protected=false`。

## 4. REV-017 修复（本轮实际落地）

问题：`gap()` 对 `TrustLevel::parse(self.trust_level)` 失败时仍用 `effective.as_str() < self.trust_level` 字典序比较，例如 required `"aaa"`、effective `"runtime_observed"` 可能被错误判定为满足。

修复（`6d9a893`）：
```rust
None => return Some(BindingGap::TrustLevel),
```
新增回归测试：required `"aaa_not_a_level"` + verified effective `runtime_observed` → `Some(BindingGap::TrustLevel)`。该测试在修复前会因字典序通过而失败（修复前行为即本报告所述 bypass）；修复后绿。API/CLI/Conformance/IR 均经同一 `gap()` 语义，未引入另一套比较。

## 5. 整改路线（沿用审计建议，按优先级）

1. **Phase 0 — CI/Governance（P0，最高）**
   - 解除 GitHub Actions 支付/消费上限或改 public/自托管 runner；恢复 17 个 job 实际执行；记录 run/SHA/steps/artifacts。
   - #45（Fuzz/Mutation/Deep 门禁）、#75（协调/CI 证据）、#77（分支保护；Pro/公开限制）。
   - 未启动的 job 不计 PASS；本地绿不写 CI PASS。
2. **Phase 1 — Evidence Trust（P1）**
   - 独立复核 `b2cb810`（已做静态+本地测试；待 CI/第三方）。
   - REV-017 已固定；继续 REV-016：Trust Anchor/Key Resolver/Signature Verifier/Revocation/Expiry/Canonicalization/Receipt/VerifiedEvidence + 伪造/过期/吊销/重放/错误密钥测试。
3. **Phase 2 — Storage/API 安全（P1）**
   - REV-018：目录句柄相对打开/no-follow/逐级验证；Linux/Windows 竞态；#55 关闭依据复核。
   - REV-019：非 Loopback 无/无效 token 拒绝启动；Loopback 例外；IPv4/IPv6/wildcard；token 不日志。
4. **Phase 3 — Formal Verification（P1）**
   - REV-020：Property IR/类型/映射/NOT_SUPPORTED/Gap/反例/IR+Model+工具版本；未编码不得 VERIFIED。
5. **Phase 4 — Runtime Integration（P1）**
   - REV-021：Hermes Before/After Hook、Policy 拦截、Collector/Evidence/Verification/Conformance、绕过/失效/丢失/重复负向；证明执行前拒绝。
6. **Phase 5 — Product/Governance（P2/P1）**
   - REV-022 freshness；REV-023 Durable 边界；REV-024 TUI/Bundle；REV-025 Issue 状态统一与 #47/#55/#56/#57/#50/#51/#52/#54 复核/恢复追踪。

## 6. 当前工程评价

| 维度 | 评价 |
| --- | --- |
| Architecture | 良好 |
| Canonical IR | 良好 |
| Compiler/Backend | 基础成熟 |
| Model Traceability | 进展明显 |
| Visualization | 基础成熟 |
| Evidence Binding | 代码已修复（REV-001/017），待 CI/独立复核 |
| Evidence Trust | 不通过（REV-016 真实密码学缺失） |
| Storage Security | 不通过（REV-018 TOCTOU） |
| API Security | 需要整改（REV-019） |
| Formal Verification | 部分完成（REV-020） |
| Runtime Integration | 未完成（REV-021） |
| CI/Governance | 不通过（REV-014/015） |
| Production Readiness | **NOT READY** |

战略判断：ABE 价值在 IR→Contract→Runtime Enforcement→Events→Evidence→Consumer Verification→Conformance→Independent Assurance 的可验证闭环；IR/Compiler/Modeling/Visualization 基础较好，但 Behavior/Execution/Evidence 三个闭环未全部完成，不建议定位为生产级 Agent Assurance 平台。

## 7. 下一步

1. 查看 `49810957279`（completed failure：14 success/3 failure）中 Alloy/Mutation Deep/TLA+ 的日志与 artifacts，根因是 REV-020（形式化性质/模型/artifact 缺口）还是 Mutation Deep/CI 问题；若需修复，进入 Phase 0/3 后 re-run。解除账户计费/运行限制（如仍受限）并 re-run `49796894458` 作为兜底；取得全绿/明确 NOT_STARTED 证据后复核 `6d9a893` 与 `b2cb810`，再关 #45/#75 证据部分（#77 需 Pro/公开）。
2. Phase 1：REV-016 真实签名验证/Trust Anchor/VerifiedEvidence/Revocation/重放测试；REV-018/019 句柄级打开与非 Loopback 强认证。
3. Phase 3/4/5：Property IR、Hermes Adapter、freshness/Durable/Bundle/TUI、Issue 统一状态。
4. 本报告作为整改输入；#45/#75/#77 复用，不重复创建。`6d9a893`（REV-017）与本报告已推送（HEAD `cbe2d7b`）；CI `49810957279` 已 `completed / failure`（14 success/3 failure）。任何进一步 push/merge/release 需维护者批准。

## 8. Not checked

- 真实并发竞态攻击/文件替换（REV-018 未实际复现）。
- 真实 Hermes Runtime Hook/ToolCall 端到端（REV-021 未实现/未运行）。
- TLA+/Alloy 性质编码与反例（REV-020 未实现）。
- 完整 CI 17 job 执行（账户计费）。
- 第三方独立安全审计/渗透测试。
- TUI/Web 交互 E2E、Bundle 兼容实测。
- 生产级 Durable 恢复/故障注入（REV-023 未实现）。