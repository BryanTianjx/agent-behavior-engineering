ABE Release Assurance — Release Evidence Checklist (TD-022)
==========================================================
基线 commit: 465ccfb70e8677a1d096acbb857bda59dd52922a (HEAD)
生成时间: 2026-12-28
生成环境: WSL2 Ubuntu-26.04.1 LTS, Linux 6.18.58.1-microsoft-standard-WSL2

------------------------------------------------------------
发布证据三件套核对
------------------------------------------------------------

| # | 证据项 | 产物路径 | 状态 | 备注 |
|---|--------|----------|------|------|
| 1 | Artifact Digest 清单 | evidence/release-assurance/artifact-manifest.txt | 产出 | 4 项制品 sha256，两轮复算一致 |
| 2 | Toolchain 证据 | evidence/release-assurance/toolchain-locks.md | 产出 | alloy/tla lock 文件 + 摘要；install-tool.sh/verify-tool.sh 不存在 (缺口) |
| 3 | Policy Decision 表 | evidence/release-assurance/policy-decisions.md | 产出 | 1 条 ADR 例外 (非 PLAN 所述 83 条) |

三件套在同一份发布记录中可定位: 是 (本目录 manifest.json 统一索引)

------------------------------------------------------------
发布门禁负向传播实测 (TD-022 验收条件 2/3)
------------------------------------------------------------

实测 1: SBOM 门禁缺输入 fail-closed
  命令: python3 scripts/check_sbom_licenses.py --sbom-dir /tmp/nonexistent-sbom-dir
  输出: SBOM LICENSE GATE FAIL: SBOM directory does not exist: /tmp/nonexistent-sbom-dir
  退出码: 1 (非 0，fail-closed，不 skip)
  判定: 缺输入时门禁失败 (PASS)

实测 2: ADR 一致性检查策略篡改检出
  命令: python3 scripts/check_adr_consistency.py
  输出: 3 个 ::error:: (ABE-ADR-015 §5 缺少 commit 字段)
  退出码: 0 (未以非零退出，严格 fail-closed 未达标)
  判定: 能检出策略篡改/遗漏，但退出码非非 0 (PARTIAL)

实测 3: release-artifacts CI job 必需存在
  来源: .github/workflows/ci.yml 第 231 行 `release-artifacts:`，runs-on: ubuntu-latest
  判定: job 存在，未被改名/删除 (PASS)
  限制: job 未在本地完整执行 (需网络下载 cargo-cyclonedx 0.5.10)，未取得远端 CI run 证据 (runner_id > 0 / steps > 0)

------------------------------------------------------------
验收条件汇总
------------------------------------------------------------

| # | 验收条件 | 状态 | 证据 |
|---|----------|------|------|
| 1 | 发布门禁通过且证据三件套齐全 | PARTIAL | 三件套产出；release-artifacts job 存在但未本地完整执行 |
| 2 | 「必需 job 缺失 / 改名」被门禁检出 (负向实测) | NOT EXECUTED | release-artifacts job 存在，未做"删除/改名后门禁应失败"的负向实测 |
| 3 | 「上游失败被吞」被检出 (fail-closed 证据) | PARTIAL | SBOM 门禁缺输入 exit 1 (fail-closed)；ADR 检查退出码 0 (未严格 fail-closed) |
| 4 | 证据三件套在同一份发布记录中可定位 | PASS | evidence/release-assurance/manifest.json 统一索引 |

------------------------------------------------------------
限制 (不粉饰)
------------------------------------------------------------
- release-artifacts CI job 未在本地完整执行，无远端 run 证据 (runner_id > 0 / steps > 0 缺失)。
- 条件 2 负向传播实测 (job 缺失/改名后门禁应失败) 未执行。
- 条件 3 ADR 一致性检查退出码为 0，未严格 fail-closed。
- 复核方独立验证 (TD-023) 尚未执行。
