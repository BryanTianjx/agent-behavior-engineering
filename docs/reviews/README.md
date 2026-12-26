# 独立复核记录集（Independent Review Records）

本目录存放**独立复核**产物——复核方在未参与实现的前提下，对整改提交进行独立验证的记录。
它是治理证据的一部分：登记表 `docs/architecture/assurance-gaps.md` §2 把 `IMPLEMENTED` 与
`VERIFIED` 的分界放在「复核方未参与实现 + 结论绑定具体 commit」上，而本目录的文件就是那条证据链。

## 规则

1. **复核方必须未参与实现**。由实施方自行撰写、实施方提供日志、实施方口径的文档不得归入本目录。
2. **结论必须绑定具体 commit / tree**。记录中必须写明被复核提交 sha（必要时附 tree sha），
   并给出可复核的验证命令。
3. **范围限制必须与结论同处**。例如「Linux 复核通过」不能被引用为「Windows 隔离已验证」。
   范围未覆盖的部分必须写明，否则该结论不得用于提升登记表状态。
4. **原始产物缺失必须登记**。若原始报告只存在于临时工作区、随清理消失，应在仓内留下交接归档，
   并明确写明「原件缺失」及归档来源，不得伪装成原始报告。
5. **P0/P1/P2 分级**。P0/P1/P2 为阻塞或需处理项，P3 为非阻塞观察。P3 不影响验收结论，
   但必须列出，避免以「PASS」掩盖已知缺口。
6. **文件命名**：`<主题>-INDEPENDENT-REVIEW-<轮次>_R<版>.md`。同一主题复核多轮时保留各轮，
   R2/R3 记录在此前轮结论之上的复核，不覆盖不删除。

## 清单

| 文档 | 复核对象（commit / tree） | 结论 | 范围限制 |
| --- | --- | --- | --- |
| [ABE-REV-012-F03 独立复核 R1.0](ABE-REV-012-F03-INDEPENDENT-REVIEW_R1.0.md) | `6ab501c` / `ec7420eb1a091a86aec0216c96d5e8115ec3d674` | PASS（Linux 范围），P0/P1/P2 = 0，P3 = 2 | Windows 负向（junction/其他 reparse）未执行 |
| [AUD5-F02 / AUD5-F09 独立复核 R1.0](ABE-AUD-005-F02-F09-INDEPENDENT-REVIEW_R1.0.md) | `823ba42` | PASS（F02），F09 FAIL（首轮，已由 R2 复核通过） | — |
| [AUD5-F09 独立复核 R2 R1.0](ABE-AUD-005-F09-INDEPENDENT-REVIEW-R2_R1.0.md) | `d60b6a9` | PASS（0 P0/P1/P2），P3 = 2（非阻塞） | 官方下载 E2E 1 项跳过（curl TLS 35）；`d60b6a9` 与 `2190c0d` tree 相同 |
| [ABE-REV-017 ABE-008 Producer 来源绑定独立复核 R1.0](ABE-REV-017-ABE-008-PRODUCER-BINDING-INDEPENDENT-REVIEW_R1.0.md) | `63a3426` / tree `68c65e0d129e9064e440450b901d3aa1ed064693` | PASS（Linux 范围），P0/P1/P2 = 0，P3 = 4（非阻塞） | Windows 行为未验证；真实第三方 Runtime 采集未验证（属 AUD3-F13 / AUD5-F11 外部能力阻塞）；producer 为发起方自述，未做密码学核验（P3-4） |
| [ABE-REV-016 Windows Storage / API 路径可移植性独立复核 R1.0](ABE-REV-016-WIN-STORAGE-INDEPENDENT-REVIEW_R1.0.md) | `ce985b0` / `4b9fdcc` / `a340db1` / `4e50264`（tree `36cb4a431dc17affdd5b90b191fd3212bafca2b9`） | AC-1 PASS / AC-2 PASS / AC-3 PASS（附 P3-1 说明）；P0/P1 = 0，P2 = 2（非阻塞），P3 = 5 | 1) Windows 写/删/改名侧负向未逐项执行（仅读侧 junction）；2) 仅覆盖 junction（`/J`），`/D` 符号链接、one-way/reparse point、cloud-placeholder 未覆盖——不暗示所有 reparse tag 已覆盖；3) 18 项 installer 的独立 E2E 复核未做（仅本地重跑 18 项 OK 佐证计数，需网络）；4) Windows clippy 门失败（P2-1）不在三条 AC 判据内 |


| [ABE-REV-019 Independent Review R1.0](ABE-REV-019-INDEPENDENT-REVIEW_R1.0.md) | `52dc1c4`（冻结基线）/ `3b4b1b0`（T1–T4 集成后基线漂移状态） | NOT READY / Engineering Preview 维持；#111 CONFIRMED、#112/#114/#115/#116 DESIGN GAP（T1–T4 已整改，待独立复核）、#113 INSUFFICIENT EVIDENCE（唯一未关闭 P0） | 1) 无真实第三方 Agent Runtime 的端到端证据（Codex 认证阻塞，登录属用户专属步骤）；2) Windows 侧负向（junction / reparse point / symlink-swap 竞态）本机（WSL2 Linux）不可实跑；3) T1–T4 整改条目未获独立复核，按登记表 §7 规则 1/6 不得自行升 `VERIFIED`；4) GitHub Actions 远端 run 的 `runner_id > 0` / `steps > 0` 证据未取得 |

|| [ABE-AUD-003-F02 Deep-Gate Independent Review R1.0](ABE-AUD-003-F02-DEEP-GATE-INJECTION-INDEPENDENT-REVIEW_R1.0.md) | `52dc1c4` / `e5253ef` | PASS（Linux 范围），P0/P1/P2 = 0，P3 = 5（非阻塞） | 1) 注入验证在本地完成，未在 GitHub Actions CI 中运行；2) 仓库中无 proptest/quickcheck 等 property-test 框架；3) 注入仅在 main 分支 push 时运行，PR 事件将被跳过；4) `test_deep_gate_negative.py` 未编入任何 CI 作业；5) 尚无 GitHub Actions 运行直接执行注入失败行为的记录 |
|| [ABE-EVIDENCE-TRUST-REVIEW-R1](ABE-EVIDENCE-TRUST-REVIEW-R1.md) | `33eaeac`（main HEAD） | PASS（代码层独立重跑：`cargo test -p abe-evidence` → 70 passed / 0 failed；六条链路全部通过；失败路径全部 fail-closed 并各有负向用例；REM-R1-F02 无不符处；本地密钥失陷残余限制已界定） | 复核方 default Profile 已实施 TD-001~TD-005，不具备与 T1 实现方完全独立资质（真正的独立复核方签署列为升 `VERIFIED` 前置条件）；三项残留风险（信任锚加载、密钥轮换、撤销列表来源）已重跑覆盖 |

## 归档说明

- `ABE-AUD-005-F03-QA-REPORT.md`（F03 首轮原始报告）原先生成在复核方临时工作区
  `/home/bryan/abe-qa-build/qa-f03/`；该临时目录已被清理，原件未随交付物入库。
  `ABE-REV-012-F03-INDEPENDENT-REVIEW_R1.0.md` 是看板卡 `t_b15fc085` 上复核方结构化交接的**原样归档**
 （含全部复核结论、实测数字、P3 条目），与原件一致；原件缺失这一事实已在文档中登记。
- F02/F09 首轮、F09 R2 两份报告从 `~/abe-handoffs/` 复制，sha256 与原件一致（见上表与各文件页脚）。
