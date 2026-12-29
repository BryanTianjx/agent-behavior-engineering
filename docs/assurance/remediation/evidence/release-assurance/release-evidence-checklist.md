ABE Release Assurance — Release Evidence Checklist (TD-022)
==========================================================
原始基线 commit: 465ccfb70e8677a1d096acbb857bda59dd52922a
生成时间: 2026-12-28
复校日期: 2026-12-29
生成环境: WSL2 Ubuntu-26.04.1 LTS, Linux 6.18.58.1-microsoft-standard-WSL2
复校范围: 验收条件 2（必需 job 缺失/改名的负向传播）与验收条件 3（退出码口径）

------------------------------------------------------------
发布证据三件套核对
------------------------------------------------------------

| # | 证据项 | 产物路径 | 状态 | 备注 |
|---|--------|----------|------|------|
| 1 | Artifact Digest 清单 | evidence/release-assurance/artifact-manifest.txt | 产出 | 4 项制品 sha256，两轮复算一致 |
| 2 | Toolchain 证据 | evidence/release-assurance/toolchain-locks.md | 产出 | alloy/tla lock 文件 + 摘要；install-tool.sh / verify-tool.sh **存在**，失败路径已实测（2026-12-29 更正） |
| 3 | Policy Decision 表 | evidence/release-assurance/policy-decisions.md | 产出 | 1 条 ADR 例外覆盖 83 条证据引用（非 PLAN 所述「83 条例外」） |

三件套在同一份发布记录中可定位: 是 (本目录 manifest.json 统一索引)

**2026-12-29 更正**：上一版第 2 项备注写「install-tool.sh/verify-tool.sh 不存在 (缺口)」。
复核确认两个脚本在基线 commit 中即存在，详见 `toolchain-locks.md` 的「更正声明」。
真正的问题不是「不存在」，而是**被提交为非可执行（100644）**，使 README 记录的调用方式
必然以退出码 126 失败；该执行位已在本轮修正。

------------------------------------------------------------
发布门禁负向传播实测 (TD-022 验收条件 2/3)
------------------------------------------------------------

实测 1: SBOM 门禁缺输入 fail-closed
  命令: python3 scripts/check_sbom_licenses.py --sbom-dir /tmp/nonexistent-sbom-dir
  输出: SBOM LICENSE GATE FAIL: SBOM directory does not exist: /tmp/nonexistent-sbom-dir
  退出码: 1 (非 0，fail-closed，不 skip)
  判定: 缺输入时门禁失败 (PASS)

实测 2: ADR 一致性检查策略篡改检出（2026-12-29 复测）
  命令: python3 scripts/check_adr_consistency.py（ADR-015 §5 的 commit 单元格被改回占位符时）
  输出: 3 个 ::error::（ABE-ADR-015 §5 缺少 commit 字段）+ 「3 个 ADR 一致性检查失败」
  退出码: **1**
  判定: fail-closed (PASS)。上一版记录的「退出码为 0，未严格 fail-closed」是把管道末端
        的退出码当成了脚本退出码，本轮直接测量脚本退出码后更正。

实测 3: 必需 job 缺失 / 改名被门禁检出（2026-12-29 新增，验收条件 2 的负向传播）
  步骤 1: 复制 .github/workflows/ci.yml 到 /tmp，把 job 名 `release-artifacts` 改为
          `release-artifacts-RENAMED`
  步骤 2: 以 CI 中使用的完整 required-job 清单运行
          python3 scripts/check_workflow_yaml.py /tmp/ci-tampered.yml --require-job ... (15 项)
  输出: /tmp/ci-tampered.yml: required job 'release-artifacts' is missing
        /tmp/ci-tampered.yml: job 'release-artifacts-RENAMED' is declared in the workflow but
        missing from the required-job manifest — the gate would silently omit this check
        WORKFLOW YAML GATE FAIL: 2 workflow problem(s) in /tmp/ci-tampered.yml
  退出码: **1**
  判定: 必需 job 被改名 / 删除时门禁必然失败 (PASS)。

实测 4: release-artifacts CI job 必需存在
  来源: .github/workflows/ci.yml `release-artifacts:` + gate-self-tests job 的
        `--require-job release-artifacts` 参数
  判定: job 存在，且被 required-job 清单锁定 (PASS)
  限制: 该 job 未在本地完整执行（需网络下载 cargo-cyclonedx 0.5.10），
        仍无远端 CI run 证据 (runner_id > 0 / steps > 0)

------------------------------------------------------------
验收条件汇总
------------------------------------------------------------

| # | 验收条件 | 状态 | 证据 |
|---|----------|------|------|
| 1 | 发布门禁通过且证据三件套齐全 | PARTIAL | 三件套产出且已更正错误陈述；release-artifacts job 存在但未本地完整执行 |
| 2 | 「必需 job 缺失 / 改名」被门禁检出 (负向实测) | PASS（2026-12-29 实测） | 改名 `release-artifacts` → 门禁 2 项问题、退出码 1 |
| 3 | 「上游失败被吞」被检出 (fail-closed 证据) | PASS（2026-12-29 更正） | SBOM 门禁缺输入 exit 1；ADR 一致性检查篡改时 exit 1 |
| 4 | 证据三件套在同一份发布记录中可定位 | PASS | evidence/release-assurance/manifest.json 统一索引，且四项制品摘要均已填实 |

------------------------------------------------------------
限制 (不粉饰)
------------------------------------------------------------

- release-artifacts CI job 未在本地完整执行，无远端 run 证据 (runner_id > 0 / steps > 0 缺失)。
- 验收条件 1 因此保持 PARTIAL：三件套与门禁敏感性都有本地证据，但发布门禁的**远端**
  执行结果仍未取得。
- 复核方独立验证 (TD-023) 尚未执行。
