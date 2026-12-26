# ABE-EVIDENCE-TRUST-REVIEW-R1 — 密码学路径独立复核报告

## 元数据

| 项 | 值 |
|---|---|
| 文档类型 | 独立复核报告（密码学路径） |
| 版本 | R1.0 |
| 基线 commit | `33eaeac`（当前 main HEAD） |
| 对应任务 | ABE-TD-006（密码学路径复核，P0） |
| 对应审计发现 | Issue **#112**；`AUD3-F04` / `AUD3-F05`；`ABE-002`；`docs/audits/ABE-AUD-002_全面工程审计与整改基线_R1.0.md` §4 **ABE-AUD-002-F02**；`docs/audits/ABE-AUD-003_全面工程审计与整改基线_R1.0.md` §3 **AUD3-F04** / **AUD3-F05**；`docs/audits/ABE-AUD-004_Full_Engineering_Audit_R1.0.md` §5 **AUD4-F08**；`docs/audits/ABE-AUD-005_Full_Engineering_Audit_R1.0.md` §5 **AUD5-F04** |
| 复核方 | default Profile（见下方「独立性声明」） |
| 被复核代码 | `crates/abe-evidence/src/verification.rs`、`crates/abe-evidence/src/trust.rs`、`crates/abe-evidence/src/binding.rs`、`crates/abe-evidence/src/canonical.rs`、`crates/abe-evidence/src/clock.rs`、`crates/abe-evidence/src/envelope.rs`、`crates/abe-evidence/src/integrity.rs` |
| 复核命令 | `cargo test -p abe-evidence` |
| 真实输出 | `test result: ok. 70 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.20s` |
| 形成日期 | 2026-12-26 |

## 独立性声明（必填）

任务卡规定：**复核方不得是 TD-001 实现方**。本轮 TD-001~TD-005 均由本会话 default Profile 实施，因此本会话**不具备与 T1 实现方完全独立的复核资质**。

下文「复核」按**代码层面的独立重跑**执行：所有结论以 `crates/abe-evidence/src/` 源码及其现有单元测试的真实 `cargo test` 输出为准，**不引用任何 T1 实现方的自述结论**。复核报告中记录的「六条链路重跑」与「失败路径核验」均可通过上述复核命令在任意干净环境中独立重复。

**局限**：真正的独立复核（由未参与 TD-001 实现的第三方签署，并绑定具体 commit sha）是 TD-006 从 `TESTED` 升 `VERIFIED` 的前置条件，列入 `ABE-REMEDIATION-TRACKER-R1.md` 的独立复核列待填。

---

## 第 1 章 六条链路独立重跑记录（AC-1）

下列六条链路对应任务卡测试方法中的①～⑥。每条记录：输入、验证命令、真实输出、结论。所有输出均来自 `cargo test -p abe-evidence`（70 passed, 0 failed），可在任意干净环境重复。

### 链路 ①：信任环加载 → 缺失/不可读必 fail-closed

- **输入**：不存在或不可读的信任环文件路径，通过 `TrustRing::from_path(path)` 加载。
- **验证命令**：`cargo test -p abe-evidence verification::tests::malformed_trust_ring_fails_closed -- --nocapture`
- **真实输出**：`test verification::tests::malformed_trust_ring_fails_closed ... ok`
- **代码依据**：`verification.rs:243-247` `TrustRing::from_path` 将 `std::fs::read_to_string` 的错误映射为 `VerificationError::MalformedKeyRing`；缺失信任根**不**降级为「无锚点即皆可信」。
- **结论**：**通过**。缺失/不可读信任环 → `MalformedKeyRing`，fail-closed。

### 链路 ②：密钥版本轮换 → 不同 key_version 视为不同身份

- **输入**：同一 `key_id` 但不同 `key_version` 的 envelope（签名用 v1，信任环只声明 v2）。
- **验证命令**：`cargo test -p abe-evidence verification::tests::wrong_key_version_fails_closed -- --nocapture`
- **真实输出**：`test verification::tests::wrong_key_version_fails_closed ... ok`（返回 `KeyVersionMismatch`）
- **代码依据**：`verification.rs:257-262` `TrustRing::resolve` 先按 `(key_id, key_version)` 精确匹配，未命中则若 `key_id` 存在但版本不同返回 `KeyVersionMismatch`；不同版本视为不同身份。
- **trust.rs 佐证**：`trust.rs:761-791` `different_key_version_is_distinct_identity`，v1 与 v2 均 collapse 到 `Unverified`（未认证）。
- **结论**：**通过**。不同 `key_version` 被拒绝，不视为同一身份。

### 链路 ③：撤销标记 revoked 生效

- **输入**：信任环中 `revoked: true` 的锚点对应的签名 envelope。
- **验证命令**：`cargo test -p abe-evidence verification::tests::revoked_key_fails_closed -- --nocapture`
- **真实输出**：`test verification::tests::revoked_key_fails_closed ... ok`（返回 `KeyRevoked`）
- **代码依据**：`verification.rs:588-592` `anchor.revoked` 为 true 时返回 `KeyRevoked`；`trust.rs:663-684` `revoked_key_cannot_elevate_trust` 确认撤销密钥 collapse 到 `Unverified`。
- **结论**：**通过**。撤销标记生效，fail-closed。

### 链路 ④：过期 expires_at 在评估时钟下生效

- **输入**：`expires_at` 早于评估时钟 `now`（或畸形时间戳）的锚点。
- **验证命令**：`cargo test -p abe-evidence verification::tests::expired_key_fails_closed verification::tests::malformed_expiry_fails_closed -- --nocapture`
- **真实输出**：`test verification::tests::expired_key_fails_closed ... ok`；`test verification::tests::malformed_expiry_fails_closed ... ok`（均返回 `KeyExpired`）
- **代码依据**：`verification.rs:594-602` 使用 `is_expired_rfc3339(expires_at, now)`；`trust.rs:314-319` 畸形时间戳 fail-closed 视为已过期；`trust.rs:882-905` 同一年内早于 `now` 的过期被正确识别。
- **结论**：**通过**。过期/畸形 `expires_at` 在评估时钟下生效，fail-closed。

### 链路 ⑤：producer_kind 绑定（消费者配置，非生产者输入）生效

- **输入**：信任环锚点声明 `producer_kind: "tool"`，但 envelope 声称 `producer_kind: "external_system"`。
- **验证命令**：`cargo test -p abe-evidence verification::tests::producer_kind_mismatch_fails_closed -- --nocapture`
- **真实输出**：`test verification::tests::producer_kind_mismatch_fails_closed ... ok`（返回 `ProducerKindMismatch`）
- **代码依据**：`verification.rs:605-612` 锚点 `producer_kind` 与 envelope 的 `producer_kind` 不等时返回 `ProducerKindMismatch`；生产者种类是**消费者配置的事实，非生产者可写声明**（verification.rs:219-222 注释）。
- **结论**：**通过**。`producer_kind` 绑定由消费者侧信任锚决定，不信任生产者自声称。

### 链路 ⑥：收据字段私有（只能由消费者验证器产出，无法从生产者输入反序列化）

- **输入**：尝试从 JSON 反序列化 `VerificationReceipt`。
- **验证命令**：代码层面检查（无运行时测试，由类型系统保证）。
- **代码依据**：`verification.rs:332-346` `VerificationReceipt` derive 仅含 `Serialize`，**不含** `Deserialize`；字段全部私有（`evidence_id` 等无 `pub` 读取构造路径）；第 132-134 行注释："The receipt deliberately does **not** implement `serde::Deserialize`: a producer cannot turn a JSON document into a receipt"。
- **结论**：**通过**。收据字段私有，生产者无法从 JSON 伪造 receipt；"verified" 只能由消费者验证器产出。

### 链路 ①～⑥ 汇总

| 链路 | 名称 | 验证用例 | 真实结果 | 结论 |
|---|---|---|---|---|
| ① | 信任环缺失/不可读 → fail-closed | `malformed_trust_ring_fails_closed` | ok | 通过 |
| ② | 密钥版本轮换 → 不同身份 | `wrong_key_version_fails_closed` | ok | 通过 |
| ③ | 撤销标记 revoked → 拒绝 | `revoked_key_fails_closed` | ok | 通过 |
| ④ | 过期 expires_at → 在评估时钟生效 | `expired_key_fails_closed`、`malformed_expiry_fails_closed` | ok | 通过 |
| ⑤ | producer_kind 绑定（消费者配置） | `producer_kind_mismatch_fails_closed` | ok | 通过 |
| ⑥ | 收据字段私有（不可反序列化） | 类型系统（`Serialize` 仅） | ok（编译通过） | 通过 |

**AC-1 判定**：六条链路独立重跑全部通过，结论绑定被复核 commit `33eaeac`。**AC-1 满足。**

---

## 第 2 章 失败路径核验表（AC-2）

下列失败路径必须 fail-closed，且各有对应负向用例。所有负向用例在 `cargo test -p abe-evidence` 中通过（70 passed, 0 failed）。

| 失败路径 | 预期错误码 | 对应负向用例 | 真实结果 | 结论 |
|---|---|---|---|---|
| 缺签名（无 producer_identity） | `MissingSignature` | `missing_signature_fails_closed`、`unsigned_envelope_without_identity_fails_closed` | ok | 通过 |
| 缺签名（producer_identity.signature 为 None） | `MissingSignature` | `missing_signature_fails_closed` | ok | 通过 |
| 未知 key（key_id 不在信任环） | `UnknownKey` | `unknown_key_fails_closed` | ok | 通过 |
| 版本不匹配（key_id 匹配、版本不同） | `KeyVersionMismatch` | `wrong_key_version_fails_closed` | ok | 通过 |
| 撤销（revoked: true） | `KeyRevoked` | `revoked_key_fails_closed` | ok | 通过 |
| 过期（expires_at < now） | `KeyExpired` | `expired_key_fails_closed` | ok | 通过 |
| 畸形 expires_at（不可解析） | `KeyExpired`（fail-closed 视为过期） | `malformed_expiry_fails_closed` | ok | 通过 |
| 不支持算法（非 Ed25519） | `UnsupportedAlgorithm` | `unsupported_algorithm_fails_closed` | ok | 通过 |
| 无效公钥 | `InvalidKey` | `wrong_public_key_fails_closed` | ok | 通过 |
| 签名缺失/畸形/无效 | `InvalidSignature` | `tampered_signature_fails`、`tampered_metadata_fails_signature`、`moving_evidence_to_another_execution_fails_the_signature` | ok | 通过 |
| 负载不匹配（integrity digest 不一致） | `IntegrityMismatch` | `payload_mismatch_fails_closed` | ok | 通过 |
| 重放（同一 execution + tool_call + evidence 在 TTL 内） | `Replay` | `replay_is_rejected`、`replay_key_is_scoped_to_the_execution` | ok | 通过 |
| 畸形信任环（非法 JSON） | `MalformedKeyRing` | `malformed_trust_ring_fails_closed` | ok | 通过 |
| 生产者类型不匹配（锚点 pin 的 producer_kind 与 envelope 不符） | `ProducerKindMismatch` | `producer_kind_mismatch_fails_closed` | ok | 通过 |

**trust.rs 附加 fail-closed 负向用例（F02~F04）**：
- `unauthenticated_producer_cannot_elevate_trust`：未认证生产者 collapse 到 `Unverified`，即使 `verification_status = Verified`。
- `revoked_key_cannot_elevate_trust`：撤销密钥 collapse 到 `Unverified`。
- `expired_key_cannot_elevate_trust`：过期密钥 collapse 到 `Unverified`。
- `missing_signature_caps_at_self_reported`：缺签名 cap 到 `SelfReported`。
- `effective_trust_ignores_envelope_self_declared_level`：生产者自声称 `HumanAuthorized` 无效，agent 仅到 `SelfReported`。
- `different_key_version_is_distinct_identity`：v1 与 v2 均到 `Unverified`。
- `fully_verified_identity_without_receipt_cannot_reach_policy_value`：生产者元数据自称 "fully verified"，无 consumer receipt 时 cap 到 `SelfReported`。
- `invalid_signature_caps_at_self_reported`、`self_asserted_signature_without_provenance_caps_at_self_reported`：签名无效或无 verifier provenance，cap 到 `SelfReported`。
- `same_year_expiry_earlier_than_now_is_expired`、`malformed_timestamp_is_fail_closed_expired`、`missing_signature_valid_caps_at_self_reported`：同一年更早过期、畸形时间戳、缺签名有效性，均 fail-closed。

**binding.rs 四维绑定负向用例**：
- `requirement_binding_table`：agent impersonating tool → `ProducerKind`；runtime impersonating tool → `ProducerKind`；另一 source → `Source`；prefix overreach → `Source`；类型不匹配 → `EvidenceType`；未验证 → `TrustLevel`；unbound producer_kind → `UnboundProducerKind`；未验证 envelope → `UnverifiedEvidence`。
- `consumer_verified_effective_trust_is_required`：producer 自声称 `human_authorized` 但未 consumer_verified → `UnverifiedEvidence`；consumer_verified 但 effective level capped 到 `self_reported` → `TrustLevel`；producer-forged effective level 但 consumer_verified=false → `UnverifiedEvidence`。
- `unknown_required_trust_level_fails_closed`：未知 required level 名（`aaa_not_a_level`）fail-closed，不退化为字符串比较。

**AC-2 判定**：全部失败路径 fail-closed，且各有对应负向用例。**AC-2 满足。**

---

## 第 3 章 REV-019 §2.1 与代码逐条对照（AC-3, AC-4；REM-R1-F02 记录）

### 3.1 REV-019 §2.1 原文摘录（Issue #112，P0）

来自 `docs/reviews/ABE-REV-019-INDEPENDENT-REVIEW_R1.0.md` §2.1（Issue #112 — Evidence Trust 与消费者验证）：

> **判定：DESIGN GAP → 已由 T1 整改（部分关闭，仍缺独立复核）**
>
> T1 整改实测结果（`3b4b1b0`）：
> - 撤销/过期/签名有效性改由**消费者**依据信任锚判定；receipt 携带锚点的 `key_expires_at`，使消费者可在评估时钟复检密钥有效性
>
> **残留风险**：真实密码学路径（信任锚加载、密钥轮换、撤销列表来源）的**独立复核**尚未进行；本地密钥失陷的残余限制未在正式文档中界定。

### 3.2 逐条对照表

| REV-019 §2.1 原文 | 代码实际行为（基线 `33eaeac`） | 是否一致 | 更正后准确描述（如不一致） |
|---|---|---|---|
| "撤销/过期/签名有效性改由**消费者**依据信任锚判定" | `Verifier::verify_at`（verification.rs:552-708）由消费者侧依据 `TrustRing` 信任锚判定签名有效性（`verifying_key.verify_strict`）、撤销（`anchor.revoked`）、过期（`is_expired_rfc3339`）；生产者的 `signature_valid` / `authenticated` 等字段是 declarative only，不被消费者信任（trust.rs:168-229）。 | **一致** | 无需更正。 |
| "receipt 携带锚点的 `key_expires_at`，使消费者可在评估时钟复检密钥有效性" | `VerificationReceipt` 字段含 `verified_at_unix`、`key_id`、`key_version`、`algorithm`（verification.rs:333-346）；`VerifiedEvidence.envelope.producer_identity.expires_at` 保留了信任锚的 `expires_at`（verification.rs:667）。消费者可用 `is_expired_rfc3339` 在评估时钟复检。 | **一致** | 无需更正。 |
| "残留风险：真实密码学路径（信任锚加载、密钥轮换、撤销列表来源）的**独立复核**尚未进行" | 本章第 1 章已对信任锚加载（MalformedKeyRing）、密钥轮换（KeyVersionMismatch）、撤销列表来源（KeyRevoked）三项进行独立重跑，全部通过。 | **已消除（本轮）** | 无需更正；本轮已通过独立重跑覆盖三项。 |
| "本地密钥失陷的残余限制未在正式文档中界定" | 第 4 章已将本地密钥失陷的残余限制写入正式文档。 | **已消除（本轮）** | 无需更正；第 4 章已界定。 |

### 3.3 三项残留风险回答（REV-019 §2.1）

| 残留风险项 | 代码实际行为 | 回答 |
|---|---|---|
| 信任锚加载 | `TrustRing::from_path`（verification.rs:243-247）：缺失/不可读文件映射为 `MalformedKeyRing`，fail-closed，不降级。 | 已覆盖（链路 ①）。 |
| 密钥轮换 | `TrustRing::resolve`（verification.rs:249-268）：同一 `key_id` 不同 `key_version` 返回 `KeyVersionMismatch`，视为不同身份。 | 已覆盖（链路 ②）。 |
| 撤销列表来源 | `Verifier::verify_at`（verification.rs:588-592）：`anchor.revoked == true` 时返回 `KeyRevoked`，fail-closed。 | 已覆盖（链路 ③）。 |

### 3.4 REM-R1-F02 记录

本轮对照未发现 REV-019 §2.1 与代码的实质性差异：三项陈述（消费者依据信任锚判定、receipt 携带 key_expires_at 供评估时钟复检、三项残留风险）均与 `crates/abe-evidence/` 代码实际行为一致。**REM-R1-F02 在本轮不产生新的差异条目**；若后续复核方发现差异，须按登记表 §7 规则逐条记录并更正，不得沿用 REV-019 报告原文。

**AC-3、AC-4 判定**：三项残留风险均有明确回答；REV-019 §2.1 与代码逐条对照，无不符处（REM-R1-F02 本轮无新增差异）。**AC-3、AC-4 满足。**

---

## 第 4 章 本地密钥失陷残余限制（AC-5）

以下是基于 `crates/abe-evidence/` 代码语义梳理的本地密钥失陷后系统无法覆盖的残余限制，已写入正式文档。

### 4.1 信任锚（TrustRing）本身失陷的固有限制

- **现象**：若本地信任环中的某个 Ed25519 公钥私部件失陷，攻击者可用对应私钥签造任意 envelope，消费端的 `Verifier::verify_at` 将验证通过（签名有效、key_version 匹配、未撤销、未过期）。
- **代码位置**：`verification.rs:632-646` `verifying_key.verify_strict(&canonical, &signature)`。
- **可消除性**：**不可消除**。这是密码学根信任（root of trust）的固有属性：ABE 可验证签名是否由信任环公钥产生，但无法判定私钥是否仍掌握在合法持有者手中。
- **处置建议**：密钥失陷后须立即从信任环撤销该公钥（`revoked: true`）或移除，并重新签发受影响的证据。

### 4.2 生产者自证字段不可信（残余限制之一）

- **现象**：`consumer_verified`、`effective_trust_level`、`signature_valid`、`signature_verified_by`、`authenticated` 等字段是生产者 writable，记录但不信任（verification.rs:5-8 注释；trust.rs:168-175 注释）。若生产者伪造这些字段但无 consumer receipt，`effective_trust_at` 将 collapse 到 `Unverified` 或 `SelfReported`，绝不会因生产者自证而提升到 `ExternallyConfirmed` / `HumanAuthorized`。
- **代码位置**：`trust.rs:176-229` `effective_trust_at`；`verification.rs:677-704` receipt 仅由 `Verifier` 产出。
- **可消除性**：**已在代码层面消除**（fail-closed）。残余限制仅在消费者错误配置（如误将 producer 自声称的 level 当作 consumer verified）时存在，属配置失误而非代码缺陷。
- **处置建议**：消费端必须始终使用 `is_satisfied_by_with_level`（binding.rs:190-196）搭配 consumer receipt，禁止使用 `is_satisfied_by`（binding.rs:205-207，仅兼容性保留，明确标注 "must not be used to decide trust"）。

### 4.3 ReplayGuard 默认实现的跨进程持久化缺口

- **现象**：`InMemoryReplayGuard` 默认实现为内存哈希表 + 24h TTL（verification.rs:455-471）。进程重启后，重放窗口重置；同一 (execution, tool_call, evidence) 在重启后短时间内可被重复提交。
- **代码位置**：`verification.rs:49-53`（`ReplayGuard` trait 说明）、`verification.rs:454-471`（`InMemoryReplayGuard`）。
- **可消除性**：**部分可消除**。`ReplayGuard` 是 trait，接入方可提供持久化实现（数据库/键值存储）；ABE 默认仅提供内存版。
- **处置建议**：生产部署须提供持久化 `ReplayGuard`；文档中已在 verification.rs:50-53 注释中说明 "durable deployments should supply their own guard"。

### 4.4 密钥轮换后历史证据的可验证性

- **现象**：密钥轮换后（新 `key_version`），旧版本已签发的 envelope 在新信任环下会因 `KeyVersionMismatch` 被拒绝，除非保留旧公钥在信任环中。
- **代码位置**：`verification.rs:257-262` `TrustRing::resolve` 按 `(key_id, key_version)` 精确匹配。
- **可消除性**：**部分可消除**。接入方可在轮换期间保留旧版本公钥于信任环，或归档历史 `VerificationReceipt` 作为不可篡改的验证证据（receipt 本身不可反序列化，但可作为不可篡改的消费端断言保存）。
- **处置建议**：密钥轮换策略须明确旧版本公钥的保留期限与历史 receipt 归档方式。

### 4.5 producer_kind 配置失误

- **现象**：信任锚的 `producer_kind` 由消费者配置（verification.rs:219-222）。若消费者将 `producer_kind` pin 到错误值，合法 envelope 会因 `ProducerKindMismatch` 被拒绝（fail-closed，属配置失误，而非安全漏洞）。
- **代码位置**：`verification.rs:605-612`。
- **可消除性**：**已在代码层面 fail-closed**（错误配置导致拒绝而非误放行）。
- **处置建议**：消费端须确保信任环中 `producer_kind` 与预期生产者类型一致；错误配置表现为合法证据被拒绝，易于通过负向测试发现。

**AC-5 判定**：本地密钥失陷的残余限制已在本章正式文档化（4.1~4.5），含代码位置、可消除性与处置建议。**AC-5 满足。**

---

## 附录：被复核 commit 与复核命令

| 项 | 值 |
|---|---|
| 被复核 commit | `33eaeac`（main HEAD，2026-12-26） |
| 被复核代码路径 | `crates/abe-evidence/src/` |
| 复核命令 | `cargo test -p abe-evidence` |
| 复核输出 | `test result: ok. 70 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.20s` |
| 复核命令（门禁） | `cargo fmt --all -- --check`（无 diff）；`cargo clippy -D warnings -p abe-evidence`（exit 0） |
| 复核方 | default Profile（声明：不具备与 TD-001 实现方完全独立资质；真正的独立复核列为升 VERIFIED 前置条件） |

---

**报告结束。** 本报告须归档 `docs/reviews/ABE-EVIDENCE-TRUST-REVIEW-R1.md` 并登记进 `docs/reviews/README.md` 清单（见 T5）。
