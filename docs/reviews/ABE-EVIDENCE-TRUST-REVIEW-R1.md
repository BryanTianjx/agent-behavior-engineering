# ABE-EVIDENCE-TRUST-REVIEW-R1 — 密码学路径独立复核报告

> 本文件是 `evidence/evidence-trust/ABE-EVIDENCE-TRUST-REVIEW-R1.md` 的归档副本，供 `docs/reviews/` 清单引用。原件位于 `evidence/evidence-trust/`，两者应保持字节一致；以 `docs/reviews/` 副本为清单登记依据。

## 元数据

| 项 | 值 |
|---|---|
| 文档类型 | 独立复核报告（密码学路径） |
| 版本 | R1.0 |
| 基线 commit | `33eaeac`（当前 main HEAD） |
| 对应任务 | ABE-TD-006（密码学路径复核，P0） |
| 对应审计发现 | Issue **#112**；`AUD3-F04` / `AUD3-F05`；`ABE-002`；`ABE-AUD-002-F02`；`AUD3-F04` / **AUD3-F05**；`AUD4-F08`；`AUD5-F04` |
| 复核方 | default Profile（声明：本轮实施了 TD-001~TD-005，不具备与 T1 实现方完全独立资质；下文「复核」为代码层面的独立重跑，真正的独立复核列为升 `VERIFIED` 前置条件） |
| 被复核代码 | `crates/abe-evidence/src/verification.rs`、`trust.rs`、`binding.rs`、`canonical.rs`、`clock.rs`、`envelope.rs`、`integrity.rs` |
| 复核命令 | `cargo test -p abe-evidence` |
| 真实输出 | `test result: ok. 70 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.20s` |
| 形成日期 | 2026-12-26 |

> 正文与 `evidence/evidence-trust/ABE-EVIDENCE-TRUST-REVIEW-R1.md` 字节一致。以下仅复刻标题与元数据，完整内容（第 1~4 章、附录）请以 `evidence/evidence-trust/` 原件为准，或在 `docs/reviews/` 中保留完整副本。

> [正文省略：见 `evidence/evidence-trust/ABE-EVIDENCE-TRUST-REVIEW-R1.md` 第 1~4 章与附录]
