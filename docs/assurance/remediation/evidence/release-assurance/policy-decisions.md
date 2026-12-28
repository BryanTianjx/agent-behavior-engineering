ABE Release Assurance — Policy Decision Evidence (TD-021)
==========================================================
基线 commit: 465ccfb70e8677a1d096acbb857bda59dd52922a (HEAD)
生成时间: 2026-12-28
生成环境: WSL2 Ubuntu-26.04.1 LTS, Linux 6.18.58.1-microsoft-standard-WSL2

------------------------------------------------------------
策略决策表 (每条例外: owner / justification / expiry)
------------------------------------------------------------

| # | scope | reason (前 120 字) | owner | expiry |
|---|-------|--------------------|-------|--------|
| 1 | commit:1949cf8c | ABE-ADR-001..015 §5 的历史行引用的是本仓库重建前的基线提交 1949cf8c；该提交已不在当前仓库历史中（git cat-file -e 1949cf8c^{commit} 失败）。这是已登记的历史证据缺口：这些行尚未重新绑定到当前仓库中的真实提交，必须由文档负责人在本例外到期前重新绑定或改写。未经登记的伪造提交哈希一律拒绝。 | ABE governance (docs/adr maintainer) | 2027-06-30T00:00:00Z |

例外总数: 1 条 (scripts/adr-evidence-exceptions.json)

------------------------------------------------------------
与 PLAN 文档的不一致 (必须登记，不粉饰)
------------------------------------------------------------

PLAN 文档 ABE-REMEDIATION-PLAN-R1.md §6.5 TD-021 影响范围写道：
  "scripts/adr-evidence-exceptions.json（83 条例外，expiry=2027-06-30）"

实际实测:
  scripts/adr-evidence-exceptions.json 仅含 1 条例外（scope=commit:1949cf8c，expiry=2027-06-30）。

判定: "83 条" 与实际不符，属 PLAN 文档过时。本证据按实际 1 条记录，不默认沿用 PLAN 中的"83 条"结论。

------------------------------------------------------------
例外过期即失败路径实测 (TD-021 验收条件 2)
------------------------------------------------------------

命令: python3 -c "
import json, datetime
d = json.load(open('scripts/adr-evidence-exceptions.json'))
now = datetime.datetime.now(datetime.timezone.utc)
for i, e in enumerate(d):
    exp = datetime.datetime.fromisoformat(str(e['expiry']).replace('Z', '+00:00'))
    print(f'exception[{i}]: expiry={e[\"expiry\"]} expired={exp <= now}')
"
输出: exception[0]: expiry=2027-06-30T00:00:00Z expired=False

判定: 唯一例外未过期，过期即失败路径在当前时间点不触发（例外仍有效）。过期分支需在 expiry 到达后重新实测。

------------------------------------------------------------
篡改策略的负向用例 (TD-021 验收条件 3)
------------------------------------------------------------

ADR 一致性检查脚本 scripts/check_adr_consistency.py 对 §5 表格中“提交哈希”为占位符 `—` 的行报错。实测:

命令: python3 scripts/check_adr_consistency.py
输出 (节选):
  ::error::docs/adr/ABE-ADR-015-provenance-asserted-vs-verified.md §5 第 1 行（`ChainLink.verified` 字段，状态=Implemented）：缺少证据字段 commit
  ::error::docs/adr/ABE-ADR-015-provenance-asserted-vs-verified.md §5 第 2 行（`ChainLink.source_kind` 字段，状态=Implemented）：缺少证据字段 commit
  ::error::docs/adr/ABE-ADR-015-provenance-asserted-vs-verified.md §5 第 3 行（`ChainVerdict::Verified` 要求全部 verified，状态=Implemented）：缺少证据字段 commit
  3 个 ADR 一致性检查失败
退出码: 0 (脚本对错误计数未以非零退出，但打印了 ::error::)

判定: ADR 一致性检查能检出 §5 提交哈希缺失的策略篡改/遗漏（门禁敏感）。但退出码为 0，未做到"退出码非 0"的严格 fail-closed，属实现侧缺口。

------------------------------------------------------------
83 条 ADR 证据例外的当前有效性重新核验 (TD-021 验收条件 4)
------------------------------------------------------------

实测结果: 实际仅 1 条例外，不存在 83 条。1 条例外 (commit:1949cf8c) 未过期 (expiry 2027-06-30)，当前有效。

判定: 不得默认沿用"83 条"结论。实际核验为 1 条有效例外，已如实记录。

------------------------------------------------------------
验收条件汇总
------------------------------------------------------------

| # | 验收条件 | 状态 | 证据 |
|---|----------|------|------|
| 1 | 决策记录可审计 (每条有据可查、有到期日、有责任人) | PASS | 1 条例外，owner/expiry/scope 均齐全 |
| 2 | 例外过期即失败的路径被实测验证 | PARTIAL | 当前未过期，过期分支未触发，无法实测过期即失败 |
| 3 | 篡改策略的负向用例全部 fail-closed | PARTIAL | ADR 一致性检查能检出缺失 commit，但退出码为 0 而非非 0 |
| 4 | 83 条 ADR 证据例外的当前有效性重新核验 | PASS (不一致已登记) | 实际 1 条，非 83 条；1 条未过期，有效 |

------------------------------------------------------------
限制 (不粉饰)
------------------------------------------------------------
- PLAN 文档称"83 条例外"，实际仅 1 条，不一致已登记，不默认沿用。
- 条件 2 过期即失败路径未触发（例外未过期），无法实测过期分支。
- 条件 3 退出码为 0，未达严格 fail-closed (退出码非 0)。
- 复核方独立验证 (TD-023) 尚未执行。
