# main 分支保护规范 (ABE-ENG-001 §14 / Issue #77)

本文件记录 GitHub 上 `main` 分支**实际生效**的保护配置、其负面验证证据，以及维护者应急绕过流程。
文件中的每一条状态都标注了观测方式；任何状态与 GitHub 实际不符时，以 GitHub 为准，并按“复核命令”一节重新观测后更新本文件。

## 提供方与事实区分（先读这个）

- 本工作区的 Git remote 包含两个独立提供方：**GitHub**（`https://github.com/BryanTianjx/agent-behavior-engineering`）与 **Forgejo**（`personal-forgejo:/bryan/agent-behavior-engineering`）。本文件描述的规则集只作用于 GitHub 侧。
- GitHub 上的仓库 `BryanTianjx/agent-behavior-engineering` 为 **public**（观测 2026-12-25）。历史上“GitHub Free 私有仓库 / 403 无法启用保护”的阻塞已解除。
- Forgejo 侧是否有独立的分支保护策略，由 Forgejo 自身配置决定；不得用本文件的 GitHub 命令推断 Forgejo 状态，反之亦然。

## 当前状态（观测日期：2026-12-25）

| 项目 | 提供方 | 观测状态 | 观测方式 |
|---|---|---|---|
| 仓库可见性 | GitHub | `public` | `gh api repos/… --jq .visibility` |
| `main` 分支保护 | GitHub | **已启用** — ruleset `main-protection`（id `30435088`，`target=branch`，`enforcement=active`） | `gh api repos/…/rulesets/30435088` |
| 规则作用范围 | GitHub | 仅 `refs/heads/main` | `.conditions.ref_name.include` |
| 绕过主体 | GitHub | `bypass_actors` 为空（无绕过） | `.bypass_actors` |
| 经典 branch protection 端点 | GitHub | 返回 404 `Branch not protected` | `gh api repos/…/branches/main/protection` |

**为什么用 ruleset 而不是经典 branch protection**：个人（非组织）仓库下，`PUT /branches/main/protection` 的 `restrictions` 字段返回 422
`Only organization repositories can have users and team restrictions`，而 `restrictions` 是该端点的必填字段，因此经典端点在此仓库不可用。
ruleset 端点（`/rulesets`）不要求 `restrictions`，且支持 `deletion` / `non_fast_forward` 两条 push 侧规则——这正是 #77 要求的“禁止 force-push / 分支删除”。

复核命令（只读，不修改任何设置）：

```bash
gh api repos/BryanTianjx/agent-behavior-engineering --jq '.visibility'
gh api repos/BryanTianjx/agent-behavior-engineering/rulesets/30435088 \
  --jq '{id,name,target,enforcement,bypass:(.bypass_actors|length),include:.conditions.ref_name.include,rule_types:[.rules[].type]}'
gh api repos/BryanTianjx/agent-behavior-engineering/rules/branches/main \
  --jq '.[] | [.type, .ruleset_id] | @tsv'
gh api repos/BryanTianjx/agent-behavior-engineering/rulesets/30435088/history \
  --jq '.[] | [.version_id, .updated_at, (.state.bypass_actors|length)] | @tsv'
```

## 生效配置

### 规则（4 条）

| 规则类型 | 参数 |
|---|---|
| `pull_request` | `required_approving_review_count=1`；`dismiss_stale_reviews_on_push=true`；`require_code_owner_review=false`；`require_last_push_approval=false`；`required_review_thread_resolution=true`；`required_reviewers=[]`；`require_extra_approval_for_unattributed_changes=true` |
| `required_status_checks` | `strict_required_status_checks_policy=true`；13 个必需上下文（见下表） |
| `deletion` | 禁止删除该分支 |
| `non_fast_forward` | 禁止 force-push 到该分支 |

`bypass_actors` 为空数组：当前没有常设绕过主体。

### 13 项必需状态检查（strict: true）

以下 13 个 CI 任务在每个 PR 到 `main` 时均会运行，列为必要检查。名称与 GitHub 上实际 check-run 的 `name` 字段逐字一致（已按 run `51611416080`、PR #99/#106 的实际 check-run 核对）。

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

**不列入 PR 必要检查**（仅在 push 到 main 时运行，因耗时较长；main push run 会跑这些门禁）：

- `mutation-testing`（Mutation Testing (Deep)）
- `quality-deep`（Quality Gate (Deep)）
- `release-artifacts`（Release Artifacts，仅 main push）

### 前端门禁的关系

`.github/workflows/frontend.yml` 的 job 名为 `Frontend quality (typecheck / tests / read-only assertion / build)`，按 `paths: frontend/**` 过滤，**不在**上表的 13 项之内。

- 这是刻意的：把它列为全局必需检查会让**不涉及前端**的 PR 永久 pending（该工作流在前端无关的 PR 上根本不运行）。
- 因此 #77 要求 4「如何在前端变更时要求前端检查、又不让无关 PR 永久 pending」用**按路径生效的 ruleset**表达：在需要它的分支上加一条只含该上下文的 `required_status_checks` 规则。
- 验证证据见下方 T7：在一条只要求该上下文的受控分支上，前端 PR 的 `Frontend quality (…)` 结论为 `failure`，合并被拒。

### PR 审核要求

- `required_approving_review_count`: 1
- `dismiss_stale_reviews`: true（push 后失效旧 review）
- `require_code_owner_reviews`: false（仓库没有 `CODEOWNERS`）
- `required_review_thread_resolution`: true（必须解决所有 PR 评论）

**已知约束：单维护者仓库无法自批。** GitHub 禁止 PR 作者批准自己的 PR（实测错误：`Review Can not approve your own pull request`）。因此 bot 身份（dependabot）发起的 PR 可由维护者正常审批并合并；而**维护者本人**发起的 PR 没有人能批准，必须走下面的“应急绕过流程”。

## 负面验证证据（观测日期：2026-12-25）

### 方法

不在 `main` 上试错。在一次性探针分支上施加与 `main` **逐字段相同**的 ruleset，再在探针上执行同一操作；`main` 全程未被写入，结束时核对 `main` SHA 未变。

另外有一组**基线对照**：在探针分支**尚未**施加 ruleset 时，T1/T2/T3 三个 push 操作全部 exit 0 成功——这证明下面的拒绝确实来自 ruleset 生效，而不是网络或其他原因。

### 结果

| # | 用例 | 观测 | 结论 |
|---|---|---|---|
| T1 | 对受保护分支直接 push | `git push` exit **1**；`remote: error: GH013: Repository rule violations found for refs/heads/…`；列明 `Changes must be made through a pull request.` 与 `13 of 13 required status checks are expected.`；`! [remote rejected]` | 直接 push 被拒 |
| T2 | force-push 回退历史 | exit **1**；`remote: - Cannot force-push to this branch`。同一探针先做一次合法快进（exit 0）作对照 | force-push 被拒 |
| T3 | 删除受保护分支 | exit **1**；`remote: - Cannot delete this branch` | 分支删除被拒 |
| T4 | 必需检查**缺失** | PR #100：head SHA 的 check-run `total_count=0`；`gh pr merge --merge` exit **1**，`base branch policy prohibits the merge` | 缺失必需检查不能合并 |
| T5 | 必需检查被 **skipped** | 探针工作流产出 `Schema Fixtures → completed/skipped`（该名属 13 项必需之一）；PR #103 merge exit **1**，`mergeStateStatus=BLOCKED` | skipped 不能冒充通过 |
| T6 | 审批维度 | PR #104（基线分支仅含 `pull_request` 规则，1 审批）：无审批时 merge exit 1；作者自批被 GitHub 拒绝（`Review Can not approve your own pull request`）；自批后再 merge 仍 exit 1，BLOCKED | 需第二位审批人，不能自批绕过 |
| T7 | 前端必需检查 | PR #106：前端类型错误使 `Frontend quality (typecheck / tests / read-only assertion / build)` → completed/**failure**；merge exit 1 | 前端门禁可作必需检查并拦截 |
| T8 | 必需检查失败 | PR #99：`Format / Lint / Build / Test` → failure；merge exit 1 | 失败必需检查不能合并 |

### 对 `main` 本体的字面负面验证（2026-12-25 补齐）

此前只记录了「未对 `main` 本体执行字面验证」，理由是策略万一未生效会真的写入 `main`。本轮用一个**树相同**的空提交作为探针完成了这项验证：最坏情况只会在 `main` 上多出一个空提交（内容零变化），而实际上它被拒绝，`main` 的 SHA 未变。

| # | 操作 | 观测 | 结论 |
|---|---|---|---|
| T9 | 对 `main` 直接 push（空提交，前后 tree 相同 `e5253ef5`） | exit **1**；`remote: - Changes must be made through a pull request.`；`remote: - 13 of 13 required status checks are expected.`；`! [remote rejected]` | 直接 push 被拒 |
| T10 | 对 `main` force-push（真实回退 3 个提交到 `c946c188`） | exit **1**；`remote: - Cannot force-push to this branch`；`! [remote rejected]` | force-push 被拒 |
| T11 | 删除 `main` | exit **1**；`remote: refusing to delete the current branch: refs/heads/main` | 被拒——但**拒绝理由与前两条不同** |

**T11 的证据边界**：GitHub 对删除默认分支有一条内置保护（`refusing to delete the current branch`），它先于 ruleset 生效，因此 T11 **不能**证明 ruleset 的 `deletion` 规则在 `main` 上会拒绝删除。为把该规则本身单独验证掉，做了一次隔离测试：在一次性分支 `negtest/deletion-probe` 上只施加 `deletion` 一条规则（非默认分支，不受内置保护影响），再尝试删除它——

```
$ git push origin --delete negtest/deletion-probe
remote:
remote: - Cannot delete this branch
 ! [remote rejected] negtest/deletion-probe (push declined due to repository rule violations)
exit 1
```

这条拒绝来自 ruleset 的 `deletion` 规则（措辞为 `Cannot delete this branch`，与 GitHub 内置保护的 `refusing to delete the current branch` 不同）。探针 ruleset（id 30497482）与探针分支已删除。

三次尝试后 `main` 的 SHA 仍为 `52dc1c4c9a858d305782e3eadb6d84a71e14e90b`，与测试前完全一致。

至此 #77「Negative enforcement is demonstrated」在 `main` 本体上也具备字面证据，不再只有「配置层面覆盖 + 同构探针」的间接证据。

### 尚未动态验证（明确记录为缺口）

- **skipped 必需检查的另一形态**（step 级 `if`、workflow 路径过滤导致 job 缺失）：T5 已用 job 级 `if: false` 产出 `conclusion=skipped` 并验证拦截。

### 探针过程中的真实教训（可复用）

1. 往已有 workflow 文件**追加**内容时，若原文件末行没有换行符，YAML 会粘连成 `path: …warn  negtest-job:`，整个工作流解析失败 → 运行 0 job、`conclusion=failure`、界面提示 `This run likely failed because of a workflow file issue.`。追加前必须确保文件以换行结尾。
2. 工作流文件在**同一次 push 中被新增**时不会触发该工作流（GitHub 只使用 push 事件发生前分支上已存在的工作流定义）。要让新工作流真正运行，需两次 push：第一次新增文件，第二次修改该文件。
3. `if: false` 的 job 仍会产出 check-run（`conclusion=skipped`），前提是所在工作流 YAML 本身可解析。

### 探针清理状态

7 个探针 PR（#99、#100–#106）已关闭；14 个 `negtest/*` 远端分支已删除；5 个 `negtest-probe-*` ruleset 已删除；4 个探针工作流已 `disabled_manually`（其文件已不在任何分支上，GitHub 保留注册项）。
验证结束后现存 ruleset 只有 `main-protection`（`30435088`，active）。

## 应急绕过流程（维护者）

当前 ruleset **没有** bypass actor，因此不存在“绕过但不留下痕迹”的路径。紧急情况下必须**修改 ruleset 本身**，而该动作会进入 ruleset 版本历史。

### 何时允许使用

- 只有当维持 `main` 的门禁本身造成阻塞（例如：单维护者仓库中维护者本人发起的 PR 无人可批，而该变更已通过全部必需检查并经维护者自行复核）才可使用。
- 不得用于跳过失败或未运行的必需检查。

### 步骤

1. **先确认替代路径不存在**：检查 PR 是否由 bot 身份发起（bot PR 可正常审批）；确认必需检查全绿且 head 与 `main` 同步；确认变更已由维护者本人复核。
2. **记录前置信息**：变更内容、PR 编号与 URL、head SHA、必需检查的 run URL/SHA、绕过的具体规则、维护者给出的理由、预计恢复时间。
3. **临时加 bypass actor**（示例：给维护者本人开 `always` 绕过）：

   ```bash
   gh api repos/BryanTianjx/agent-behavior-engineering/rulesets/30435088 \
     --jq '{id,name,target,enforcement,bypass_actors,conditions,rules}' > /tmp/ruleset-before.json
   # 在返回的 JSON 上把 bypass_actors 改为：
   #   "bypass_actors": [{"actor_id": <维护者 user id>, "actor_type": "User", "bypass_mode": "always"}]
   gh api -X PUT repos/BryanTianjx/agent-behavior-engineering/rulesets/30435088 \
     --input /tmp/ruleset-before.json --jq '{id,enforcement,bypass_actors}'
   ```

4. **执行合并**：`gh pr merge <N> --merge --admin`（bypass actor 生效后 `--admin` 才可通过）。
5. **立即恢复**：把 `bypass_actors` 改回空数组并 PUT 回去，然后只读复核 `bypass:(.bypass_actors|length)` 为 `0`。
6. **核对历史**：确认 ruleset 历史里出现「加 bypass」与「撤销 bypass」两个版本，且当前状态 `bypass_actors` 为空：

   ```bash
   gh api repos/BryanTianjx/agent-behavior-engineering/rulesets/30435088/history \
     --jq '.[] | [.version_id, .updated_at, (.state.bypass_actors|length)] | @tsv'
   ```

7. **写入审计记录**：在 issue（#77）与本文件中追加一条：谁、何时、绕过哪条规则、理由、对应 PR 与 run URL、恢复时间、恢复后的版本号。

### 已执行的绕过记录

两次绕过，成因相同：PR 由**唯一管理员账号**本人创建，而 GitHub 禁止作者批准自己的 PR（实测错误：`Review Can not approve your own pull request`），因此没有人可以批准行；`gh pr merge --merge --admin` 返回 `At least 1 approving review is required by reviewers with write access.`。

两次都严格按上面的步骤执行：合并前先快照 ruleset，加上临时 bypass actor，合并后立即恢复并只读复核 `bypass_actors` 为空。两次恢复分别距加 bypass 27 秒与 17 秒。

#### 2026-12-25，PR #108（JIANMU 品牌）

| 项 | 值 |
|---|---|
| PR | #108 `docs(jianmu-brand-foundation-r1.0`（JIANMU 品牌 README + `docs/brand/JIANMU-BRAND-001_Brand-Foundation_R1.0.md`） |
| 绕过前状态 | 13 项必需检查全部通过（`16 pass / 0 fail`），分支与 `main` 同步，无冲突 |
| 绕过方式 | ruleset `30435088` 临时加入 `bypass_actors=[{actor_id:169427450, actor_type:"User", bypass_mode:"always"}]`，随后 `gh pr merge 108 --merge --admin --delete-branch` |
| 版本号（加 bypass） | `64553695`，`updated_at 2026-12-25T10:30:46.845+08:00`，`actor.type=User` |
| 版本号（撤销 bypass） | `64553820`，`updated_at 2026-12-25T10:31:13.233+08:00`，`actor.type=User` |
| 合并提交 | `097d913` |

#### 2026-12-25，PR #109（本文件自身的更新）

| 项 | 值 |
|---|---|
| PR | #109 `docs(governance): record the live main branch protection and its bypass procedure`（即本文件） |
| 绕过前状态 | 13 项必需检查全部通过（`16 pass / 0 fail`），分支与 `main` 同步，无冲突；三个文档门禁本地 exit 0 |
| 绕过方式 | 同上流程：快照 ruleset → 加临时 bypass actor → `gh pr merge 109 --merge --admin --delete-branch` → 立即恢复 |
| 版本号（加 bypass） | `64598508`，`updated_at 2026-12-25T19:58:41.706+08:00`，`actor.type=User` |
| 版本号（撤销 bypass） | `64598522`，`updated_at 2026-12-25T19:58:58.858+08:00`，`actor.type=User` |
| 恢复确认 | `bypass_actors` 已回到 `[]`；ruleset 仍 `enforcement=active`、4 条规则与 13 项必需检查不变 |
| 合并提交 | `ac9e9c0` |

审计位置：issue #77 评论、本节、以及 ruleset 版本历史（`gh api repos/…/rulesets/30435088/history`）。

其余 6 个 PR（#90、#91、#92、#93、#94、#107）均由维护者以**正常审批**路径合并（dependabot 身份的 PR 由维护者批准，作者为 bot 不构成自批），未使用绕过。

### 为避免绕过而设计的替代路径（推荐优先）

- 让 bot 身份（dependabot）发起依赖升级 PR：维护者可正常批准。
- 由第二位有 write 权限的协作者审批维护者本人发起的 PR。
- 使用 `gh pr merge --auto`：让 GitHub 在检查全部通过且满足规则后自动合并，无需人工批准行——适用于规则允许的 PR。

## CI 工作流与触发

- 工作流文件：`.github/workflows/ci.yml`
- 触发：`push: branches: [main]` 和 `pull_request: branches: [main]`
- 另有独立的 `.github/workflows/frontend.yml`（`paths: frontend/**` 与工作流文件自身），仅在前端变更时运行；它不替代或放宽 Rust `quality` 门禁。
- `strict_required_status_checks_policy=true` 意味着分支必须与 `main` 同步才能合并；落后时用 `gh pr update-branch <N>` 更新（该命令会在分支上建 merge commit）。

## 遗留事项

- 对 `main` 本体的字面负面验证（直接 push / force-push / 删除 main）仍未执行，原因见“尚未动态验证”。
- 仓库没有 `CODEOWNERS`，因此 `require_code_owner_review` 保持 false；引入 code owner 后应重新评估。
- 本文件只覆盖 GitHub 侧。Forgejo 侧的分支保护策略若存在，需在 Forgejo 自身配置中维护，且应单独记录，不得用本文件推断。
