# Issue #45 复核记录 — 质量门禁 fail-closed（AUD3-F02）

复核对象：`main @ 7cef15e4`  
复核范围：Issue #45 列出的三个质量门禁缺口（工具安装失败、不存在的 fuzz 目标、失败的属性断言）及工作流 fail-closed 绑定  
复核方：default Profile（实施侧，非独立复核；独立复核见下方「独立复核前置」）

## 1. 验收条款与复核结果

Issue #45（AUD3-F02）要求三类 failure injection 必须被检测并使对应 job 失败，且工作流不得吞掉非零退出码。复核结果如下：

| 验收条款 | 验证方式 | 实测结果 | 状态 |
|---|---|---|---|
| 工具安装失败（case A）→ job 失败 | `cargo install cargo-fuzz --version not-a-version`，exit 1 | PASS（exit 1） | 满足 |
| 不存在的 fuzz 目标（case B）→ job 失败 | `cargo +nightly fuzz build definitely_not_a_fuzz_target`，exit 1 | PASS（exit 1） | 满足 |
| 失败的属性断言（case C）→ job 失败 | `cargo test -p abe-core --test __negtest_injected_failing_property`，exit 101 | PASS（exit 101） | 满足 |
| 无 `|| true` 等吞错包装（fuzz-testing / mutation-testing / quality-deep） | `test_workflow_failure_propagation.py::test_no_step_in_gated_jobs_swallows_failures` | PASS（0 违例） | 满足 |
| `if: always()` 仅用于诊断/artifact 步骤 | `test_workflow_failure_propagation.py::test_if_always_only_on_diagnostic_steps` | PASS（0 违例） | 满足 |
| fuzz job 可报告 NOT RUN 并披露 gate scope | `test_workflow_failure_propagation.py::test_fuzz_gate_reports_its_scope` | PASS | 满足 |
| mutation gate 调用 `scripts/mutation_gate.py` 并保留 `--min-score` | `test_workflow_failure_propagation.py::test_mutation_gate_step_is_not_wrapped` | PASS | 满足 |
| 三种 injection 均被深度门禁负向套件检测 | `test_deep_gate_negative.py`（4 个测试） | 4 passed / 0 failed | 满足 |

## 2. 复核命令与真实输出（2026-12-29 实时执行）

```bash
# 工作流静态断言（fail-closed 绑定）
python3 scripts/tests/test_workflow_failure_propagation.py
# → PASS ×5，EXIT=0

# 三种 failure injection（针对真实工具）
python3 scripts/tests/test_deep_gate_negative.py --require-all
# → case A: exit 1（forced cargo-fuzz install failure）
#    case B: exit 1（nonexistent fuzz target）
#    case C: exit 101（injected failing property assertion）
#    PASS ×4，EXIT=0
```

全部通过，工作流源码已绑定到非零退出码，三类负向用例均能被真实工具检测。

## 3. 证据归档

| 证据 | 路径 |
|---|---|
| 深度门禁负向测试（实施侧） | `scripts/tests/test_deep_gate_negative.py` |
| 工作流 fail-closed 静态断言 | `scripts/tests/test_workflow_failure_propagation.py` |
| Failure-injection 共享 helper | `scripts/deep_gate_injection.py` |
| 修复证据 R1.0（实施侧，绑定 `52dc1c4`） | `docs/audits/ABE-AUD-003-F02-REMEDIATION-EVIDENCE_R1.0.md` |
| 独立复核 R1.0（绑定 `126ed2e`） | `docs/reviews/ABE-AUD-003-F02-DEEP-GATE-INJECTION-INDEPENDENT-REVIEW_R1.0.md` |
| CI 工作流 | `.github/workflows/ci.yml` |

## 4. 独立复核前置（未满足，不可自行关闭 Issue）

本复核为**实施侧自测**，不是独立复核。Issue #45 的「关闭」需要：
1. 独立复核方（未参与 T1–T4 实现）确认上述证据；
2. 维护者在 GitHub 上执行 Issue #45 关闭操作（本 Profile 不得自行 close GitHub Issue）。

## 5. 结论

Issue #45 的所有验收条款在实施侧均已满足，证据齐全。建议独立复核方确认后，由维护者关闭 Issue #45，并将关闭裁定记录归档至此文档旁。

复核日期：2026-12-29  
被复核 commit：`7cef15e4`  
记录人：default Profile（实施侧）
