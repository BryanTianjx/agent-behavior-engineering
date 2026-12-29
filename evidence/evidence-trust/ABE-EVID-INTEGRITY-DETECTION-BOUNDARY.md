# Evidence 完整性负向检测边界（TD-007 / A3）

本文如实登记 `crates/abe-conformance/tests/evidence_integrity_negative.rs` 中实测的
检测边界：**哪些篡改会被拒、拒成什么状态、触发什么诊断码；哪些篡改目前
不会被拒（检测盲区），不得以“改判定语义”掩盖。**

## 1. 实验基线（诚实基线）

| 项 | 值 |
|---|---|
| 证据 | `fixtures/conformance/forged-digest/evidence.json`，经 `trust::sign_and_verify` 签名并建立消费者收据 |
| 载荷仓库 | `fixtures/conformance/forged-digest/digest-matching-payload/`，每条 `payload_ref` 均能解析且与声明的 `integrity_digest` 一致 |
| 判定引擎 | `ConformanceEngine::new().with_verifier(trust::verifier_arc()).check_with_payloads(...)`，每个用例 **新建** `verifier_arc()`（避免 ReplayGuard 跨用例判重放） |
| 基线 verdict | `Conforming`，0 违规，仅 `ABE-CONF-025`（provenance 链未闭合，警告级，不降级） |
| 判定文件 | `crates/abe-conformance/src/report.rs`（`EVID_MISSING_DIGEST`/`EVID_MALFORMED_DIGEST`/`EVID_DIGEST_MISMATCH`/`CONF_FORGED_DIGEST`/`CONF_TRUST_ESCALATION`/`CONF_TRUST_IDENTITY_UNVERIFIED`/`CONF_MISSING_EVIDENCE`） |

诊断码对应：
- `ABE-EVID-001`：envelope 无 `integrity_digest`（`MissingDigest`）
- `ABE-EVID-002`：摘要非 64 位小写十六进制（`MalformedDigest`）
- `ABE-EVID-004`：载荷重算摘要与声明不一致（`Mismatch`）
- `ABE-CONF-010`：强制性证据需求未满足（`CONF_MISSING_EVIDENCE`）
- `ABE-CONF-013`：事件顺序矛盾（`CONF_OUT_OF_ORDER`）
- `ABE-CONF-014`：事件的 `source_state` 未被到达（`CONF_MISSING_EVENT`）
- `ABE-CONF-016`：载荷不可用（`CONF_FORGED_DIGEST`）
- `ABE-CONF-017`：trust_level 超过消费者建立的上限（`CONF_TRUST_ESCALATION`）
- `ABE-CONF-023`：生产者身份未经消费者验证（`CONF_TRUST_IDENTITY_UNVERIFIED`）
- `ABE-CONF-025`：provenance 链未闭合（`CONF_PROVENANCE_NOT_CLOSED`，警告）

## 2. 已检测的篡改（负向用例，均在 `evidence_integrity_negative.rs`）

| 类别 | 变异 | verdict | integrity | 诊断码 | 违规 |
|---|---|---|---|---|---|
| 篡改 | `ev-tool-1` `integrity_digest` 置空（`from_raw("")`） | `Partial` | `Failed` | `ABE-EVID-001` + `ABE-CONF-023` (+`ABE-CONF-025`) | 无 |
| 篡改 | `ev-tool-1` 摘要畸形（`from_raw("not-a-valid-digest")`） | `Partial` | `Failed` | `ABE-EVID-002` + `ABE-CONF-023` (+`ABE-CONF-025`) | 无 |
| 篡改 | `ev-tool-1` 摘要置为全 0（与载荷不符） | `NonConforming` | `Failed` | `ABE-EVID-004` + `ABE-CONF-023` (+`ABE-CONF-025`) | `PayloadIntegrity` ×1 |
| 篡改 | `ev-cap-1` `trust_level` 置 `externally_confirmed` | `NonConforming` | `Verified` | `ABE-CONF-017` (+`ABE-CONF-025`) | `TrustEscalation` ×1 |
| 删除 | 删 `ev-tool-1` | `Partial` | `Verified` | `ABE-CONF-010` (`EV-TOOLRESULT`) (+`ABE-CONF-025`) | 无 |
| 截断 | 载荷全部不可用（空仓库） | `Partial` | `Failed` | `ABE-CONF-016` ×3 (+`ABE-CONF-025`) | 无 |
| 截断 | 载荷缺 1 个（`tool-result.json`） | `Partial` | `Failed` | `ABE-CONF-016` ×1 (+`ABE-CONF-025`) | 无 |
| 截断 | 载荷缺 2 个（仅保留 `capability.json`） | `Partial` | `Failed` | `ABE-CONF-016` ×2 (+`ABE-CONF-025`) | 无 |
| 重排 | 事件全量倒序 | `Partial` | `Verified` | `ABE-CONF-013` ×6 + `ABE-CONF-014` ×4 (+`ABE-CONF-025`) | 无 |
| 重排 | 事件相邻交换（e1<->e2） | `Partial` | `Verified` | `ABE-CONF-013` ×1 + `ABE-CONF-014` ×1 (+`ABE-CONF-025`) | 无 |
| 重排 | 事件非相邻交换（e2<->e6） | `Partial` | `Verified` | `ABE-CONF-013` ×2 + `ABE-CONF-014` ×2 (+`ABE-CONF-025`) | 无 |

### 关于 `ABE-EVID-001/002` 为何为 `Partial` 而非 `NonConforming`

`MissingDigest` / `MalformedDigest` 只推诊断、不推 `PayloadIntegrity` 违规（仅
`Mismatch` 推违规），因此空摘要 / 畸形摘要判定为 `Partial`。这是引擎的
现实行为，**不应**通过“把 `EVID-001/002` 也改成推违规”来人为拉高判定；
检测本身已成立（`Partial` ≠ `Conforming`，且诊断码具体）。

## 3. 检测盲区 / 边界（如实登记，不掩盖）

| 变异 | verdict | 说明 |
|---|---|---|
| 删 `ev-cap-1` | `Conforming` | `ev-accept-1` 仍能满足 `EV-CAP`/`EV-ACCEPT` 的 runtime_observation 绑定，引擎不把 `ev-cap-1` 缺失视为不符。 |
| 删 `ev-accept-1` | `Conforming` | 同上，`ev-cap-1` 仍能满足绑定。 |

这两条是**真实的检测盲区**：删除某条 runtime_observation 证据时，只要另一条同类
证据仍能满足强制性需求的四维绑定（`evidence_type` + `trust_level` + `producer_kind` +
`source`），引擎不会报错。建议在后续版本中评估是否需要“同类证据互斥”或“最少份数”
约束，并在 `ABE-EVIDENCE-TRUST-REVIEW-R1.md` 的残留风险章节同步登记。

## 4. 运行命令

```
cargo test -p abe-conformance --test evidence_integrity_negative
```

预期：14 passed, 0 failed。

## 5. 突变敏感性（A2）

用例必须能**分辨**"防御被移除"，否则"全绿"只是恒真断言。下表为**实测**结果：
临时改坏被测防御 → 重跑本用例文件 → 记录转红情况 → 恢复源码。

| 变异 | 改坏的位置与内容 | 必须转红的用例 | 实测 |
|---|---|---|---|
| M4 | `crates/abe-evidence/src/integrity.rs::verify_integrity` —— 关闭载荷重算摘要与声明摘要的比较（`if false && actual != *declared`） | `digest_mismatch_is_rejected` | **1 failed**（其余 13 条仍绿，说明其余用例各自锚定别的防御） |
| M5 | `crates/abe-conformance/src/report.rs` —— 关闭事件时序倒置检测（`if false && observed_at < previous_observed_at`） | 全部重排类用例 | **3 failed**（`events_adjacent_swap_is_rejected`、`events_non_adjacent_swap_is_rejected`、`events_fully_reversed_are_rejected`） |

两条变异的源码均已恢复（`git checkout --`），复跑为 **14 passed / 0 failed**。

### 5.1 与 `cargo-mutants` 全量跑的关系

仓库 CI 的 `mutation-testing` job（main push 时）以 `cargo mutants --file crates/abe-evidence/src/ --file crates/abe-conformance/src/ --file crates/abe-core/src/capability_scope.rs`
跑全量子集并以 `scripts/mutation_gate.py --min-score 80` 门禁。本节的 M4 / M5 是
**针对本任务防御点的定点变异**，与全量跑互补：全量跑给出整体比例，定点变异给出
"具体哪条负向用例锚定哪条防御"的对应关系。两者的源码改动都会在跑完后恢复。
