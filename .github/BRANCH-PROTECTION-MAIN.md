# main 分支保护规范 (ABE-ENG-001 §14 / Issue #77)

本文件是 `.github/workflows/ci.yml` 中所有 PR 触发检查的配套规范。

## 当前状态

本仓库 `BryanTianjx/agent-behavior-engineering` 为 **GitHub Free 计划下的私有仓库**。
通过 `gh api` 调用分支保护接口返回 `HTTP 403: Upgrade to GitHub Pro or make this repository public to enable this feature.`，因此**当前无法通过 API 启用分支保护**。

本规范仅在本地落版，待计划限制解除（升级 GitHub Pro 或将仓库设为公开）后，再通过以下 `gh api` 命令应用到 `main` 分支：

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

## CI 工作流与触发

- 工作流文件：`.github/workflows/ci.yml`
- 触发：`push: branches: [main]` 和 `pull_request: branches: [main]`

## 仓库操作状态（本轮）

- 审计报告和索引：已写入独立分支
- README 增加审计索引入口：已完成
- 新增 #76–#80：已完成
- 更新既有 Issue 的审计证据：已完成
- main：未修改，未创建 PR，未合并，未发布
- 未自动关闭任何 Issue
- 未声称本轮重新执行了本地全量测试或安全渗透测试

## 下一步建议

将 #52（Mutation Gate，已完成）与 #77（main 分支保护，受限于 GitHub Free 计划）作为第一批 P0 任务。#52 已通过本地验证并推送；#77 待计划限制解除后按上述 `gh api` 命令一次性应用。
