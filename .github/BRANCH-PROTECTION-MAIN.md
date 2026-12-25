# main 分支保护规范 (ABE-ENG-001 §14 / Issue #77)

本文件是 `.github/workflows/ci.yml` 中所有 PR 触发检查的配套规范。

## 提供方与事实区分（先读这个）

- 本工作区的 Git remote 是 **Forgejo**（`personal-forgejo:/bryan/agent-behavior-engineering`），**不是** GitHub。本卡只在本地 worktree 修改文档；不修改 GitHub、Forgejo 或任何仓库/分支设置。
- GitHub 上的仓库 `BryanTianjx/agent-behavior-engineering` 当前为 **public**，并且 `main` 截至 **2026-12-17** **未启用分支保护**（没有 required status checks、PR 审批、对话解决、强制推送/删除限制等规则）。
- 因此，本文件**不是**“保护已启用”的记录。任何 `gh api` 写入命令都只应在重新确认公开可见性、管理员权限与检查名称后执行；本轮未执行任何设置更改。
- 本地 Forgejo 侧的分支保护（如果有）与 GitHub 侧是两个不同提供方/配置；不得用本文件的 GitHub 命令推断 Forgejo 状态，反之亦然。

## 当前状态（观测日期：2026-12-17）

| 项目 | 提供方 | 观测状态 | 说明 |
|---|---|---|---|
| 仓库可见性 | GitHub (`BryanTianjx/agent-behavior-engineering`) | `public` | 旧“GitHub Free 私有仓库 / 403 无法启用保护”的说法不再成立 |
| `main` 分支保护 | GitHub | **未启用** | 未设置 required checks / PR reviews / conversation resolution / force-push 删除限制；本文件不声称已启用 |
| 本地 checkout remote | Forgejo (`personal-forgejo:/bryan/agent-behavior-engineering`) | 本地克隆 | 未修改任何 Forgejo 设置；本卡不操作外部仓库 |

复核命令（只读，不修改设置）：

```bash
gh api repos/BryanTianjx/agent-behavior-engineering --jq '.visibility'
gh api repos/BryanTianjx/agent-behavior-engineering/branches/main/protection
```

- 若保护已启用，通常返回 200 与规则对象；若未启用，通常返回 404。
- 本次执行环境无法访问 `api.github.com`（TLS 超时），所以上述状态以 Work Item `wi_f57323c2e0e9412a` 的观测为准；应用或更新前必须重新查询。

## 拟应用的保护规范（仅作参考，未执行）

仅在确认“public + 调用者有 admin + 以下检查在 PR 中实际运行且名字完全匹配”后，才可考虑执行以下命令；否则可能导致 PR 无法合并或应用失败。命令中的 13 个检查名与下表一致：

```bash
gh api -X PUT repos/BryanTianjx/agent-behavior-engineering/branches/main/protection \
  -f required_status_checks='{"strict":true,"contexts":["Format / Lint / Build / Test","Storage Path Safety (ubuntu-latest)","Storage Path Safety (windows-latest)","Schema Fixtures","IR Schema Compatibility","TLA+ Model Check (TLC)","Alloy Model Check (Analyzer)","License / SBOM Consistency","ADR Consistency Gate","Fuzz Testing (msc_parser)","Fuzz Testing (sdl_parser)","Fuzz Testing (bpmn_parser)","Fuzz Testing (ir_parser)"]}' \
  -f enforce_admins=false \
  -f required_pull_request_reviews='{"dismissal_restrictions":{},"dismiss_stale_reviews":true,"require_code_owner_reviews":false,"required_approving_review_count":1}' \
  -f required_conversation_resolution=true \
  -f restrictions='null' \
  -f allow_force_pushes=false \
  -f allow_deletions=false \
  -f required_linear_history=false
```

本轮**未运行**上述命令，也未启用任何保护。

## 所需状态检查 (strict: true)

以下 13 个 CI 任务在每个 PR 到 `main` 时均会运行，列为必要检查：

| 检查项 | 对应 CI job |
|---|---|
| Format / Lint / Build / Test | `quality` |
| Storage Path Safety (ubuntu-latest) | `path-safety` (linux) |
| Storage Path Safety (windows-latest) | `path-safety` (windows) |
| Schema Fixtures | `schema-fixtures` |
| IR Schema Compatibility | `ir-schema-compatibility` |
| TLA+ Model Check (TLC) | `formal-tla` |
| Alloy Model Check (Analyzer) | `formal-alloy` |
| License / SBOM Consistency | `license-sbom-consistency` |
| ADR Consistency Gate | `adr-consistency` |
| Fuzz Testing (msc_parser) | `fuzz-testing` matrix |
| Fuzz Testing (sdl_parser) | `fuzz-testing` matrix |
| Fuzz Testing (bpmn_parser) | `fuzz-testing` matrix |
| Fuzz Testing (ir_parser) | `fuzz-testing` matrix |

**不列入 PR 必要检查**（仅在 push 到 main 时运行，因耗时较长）：

- `mutation-testing`（Mutation Testing (Deep)）
- `quality-deep`（Quality Gate (Deep)）
- `release-artifacts`（Release Artifacts，仅 main push）

## PR 审核要求

- `required_approving_review_count`: 1
- `dismiss_stale_reviews`: true
- `require_code_owner_reviews`: false
- `dismissal_restrictions`: {}（无特殊限制）

## 其他保护设置

| 设置 | 值 | 说明 |
|---|---|---|
| required_conversation_resolution | true | 必须解决所有 PR 评论才能合并 |
| restrictions | null | 不限制谁可以推送（由 review 与状态检查把关） |
| allow_force_pushes | false | 禁止强制推送到 main |
| allow_deletions | false | 禁止删除 main 分支 |
| required_linear_history | false | 不强制线性历史 |
| enforce_admins | false | 管理员不豁免保护规则（但当前为 admin 操作） |

上表是**拟应用**的值，不表示当前 GitHub 已启用；当前状态见“当前状态”一节。

## CI 工作流与触发

- 工作流文件：`.github/workflows/ci.yml`
- 触发：`push: branches: [main]` 和 `pull_request: branches: [main]`
- 另有独立的 `.github/workflows/frontend.yml`（`paths: frontend/**` 与工作流文件自身），仅在前端变更时运行；它不替代或放宽 Rust `quality` 门禁。

## 仓库操作状态（本轮）

- 本轮仅更新本状态文档，修正提供方（Forgejo vs GitHub）、可见性（public）与 `main` 保护（未启用）的事实；未修改 GitHub/Forgejo 设置，未创建/推送/合并/PR/发布。
- 未声称已重新执行 GitHub 保护 API 写入；未声称本轮重新执行了全部本地测试或安全渗透测试（验证证据见实施卡与 QA 报告）。

## 下一步建议

- 如需启用 GitHub `main` 保护：先只读重查可见性/保护状态与 13 个检查的确切名字，再在具备 admin 时按“拟应用”节执行；执行后用只读 GET 验证并把结果更新到本文件（含观测日期）。
- 本地 Forgejo 侧如有独立保护策略，另行维护；本文件不覆盖 Forgejo 设置。