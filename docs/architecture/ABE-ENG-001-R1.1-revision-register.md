# ABE-ENG-001 R1.1 修订登记（Revision Register）

| 属性 | 内容 |
| --- | --- |
| 文档标识（Stable ID） | `ABE-ENG-001-R1.1-REG` |
| 文档路径 | `docs/architecture/ABE-ENG-001-R1.1-revision-register.md` |
| 文档类型 | 规范修订**登记**（Register）—— 不是规范正文，不是 R1.1 发布物 |
| 状态 | **登记完成（Registration Complete）**；R1.1 正文**未修订、未发布** |
| 触发决策 | [ABE-ADR-012](../adr/ABE-ADR-012-frontend-visualization-workspace.md)《前端 / 可视化工作台的引入决策》，`Accepted`，**签署日期 2026-11-29**（评审人 BryanTianjx，附评审人裁定条件） |
| 上位依据 | ABE-ENG-001 R1.0 §5 / §5.1 / §6 / §14 / §18；ABE-VIS-001 R1.0 §11.2；ABE-ADR-012 §2.1 / §2.5 / §3（决策 1、2、5、10）/ §6.5 |
| 基线文件（不可变） | `docs/specifications/ABE-ENG-001_Independent_Project_Architecture_Technology_Engineering_Spec_R1.0.pdf`，838 452 字节，sha256 `f35b7869b9b9bdbb7fbc69375380d14ee44999c68979e7f0a4771940498c8dae` |
| 关联 Kanban | 本卡 `t_a6417b9c`（ABE-GOV-03）；下游 `t_15f5ebc4`（ABE-VIS-02） |
| 登记日期 | 2026-11-29 |

---

## 1. 文档标识与引用方式

### 1.1 可被引用的稳定标识

本登记提供三个稳定标识，下游卡面与后续审计应**逐字引用**（任取其一或全部，不得改写）：

| # | 标识 | 值 |
| --- | --- | --- |
| 1 | 登记标识串 | `ABE-ENG-001-R1.1-REG` |
| 2 | 文件路径 | `docs/architecture/ABE-ENG-001-R1.1-revision-register.md` |
| 3 | 稳定章节标题 | **§5 修订项逐条登记**（四处条款逐条对照所在节）；**§7 完成判据**（「本卡完成即视为 R1.1 修订登记完成」的判据所在节） |

推荐引用写法：

> 按 ABE-ENG-001 R1.1 修订登记（`ABE-ENG-001-R1.1-REG`，
> `docs/architecture/ABE-ENG-001-R1.1-revision-register.md` §5）……

### 1.2 归口判断（§16 前提核对，实测）

本卡的原始指令要求「按 ENG-001 §16 的文档归口判断」放置本文档。**实测结论：§16 不承担该职责**：

- ABE-ENG-001 R1.0 §16 标题为「ADR 清单（首期必须决策）」，正文是 ADR-001…ADR-010 的**决策主题表**，
  只规定「需要哪些决策」，不规定文档放在哪个目录。
- 仓库目录与文档归口由 **§6「仓库目录」** 定义：`docs/architecture/`、`docs/specifications/`、
  `docs/adr/`、`docs/guides/`、`docs/decisions/` 均在 §6 基线内，§6 是这两处的唯一归口依据。
- §16 与本卡的实质关系是**编号依据**（ADR 编号与 §16 清单对齐，清单外顺延），不是文档放置依据；
  ADR-011 / ADR-012 属 §16 清单之外的顺延决策，编号约定记录在
  [`docs/adr/README.md`](../adr/README.md)「编号约定」。

据此，本文档落到 **`docs/architecture/`**，理由：

1. 它是一份**治理 / 追溯记录**（记录「哪条规范条款因何决策需要怎么改」），不是规范正文，
   因此不放入 `docs/specifications/`（该目录存放规范与设计基线本身）。
2. `docs/architecture/` 已是治理记录的既有归口：`evidence-policy.md`（证据策略）、
   `versioning-and-migration-policy.md`（版本兼容与迁移策略）、`dependency-direction.md`（依赖方向约束）
   都在此目录，且都被 `docs/adr/README.md`「治理文档」表与 `docs/guides/README.md` 索引登记。
3. 本文档与 `versioning-and-migration-policy.md` 同属「规范版本演进」类记录，放在同一目录便于交叉引用。

该判断已在上游卡面同步（见本卡完成记录），不影响任何验收判据的可判定性。

## 2. 生效边界（本登记做什么、不做什么）

**生效边界（强制口径）：R1.0 PDF 不改写，只登记。**

1. **`R1.0 PDF 不改写，只登记`** —— `docs/specifications/ABE-ENG-001_*.pdf` 保持原样，
   作为已冻结的历史基线；本登记**不追溯改写** R1.0 正文、不重新发布 R1.0、不覆盖其文件内容
   （sha256 `f35b7869b9b9bdbb7fbc69375380d14ee44999c68979e7f0a4771940498c8dae`，838 452 字节，登记前后一致，见 §4.4）。
2. **R1.1 只登记修订项与判据**：本登记记录「哪一条、修订前后各是什么、如何处置、依据是什么」，
   并给出可复跑判据；它**不产出** R1.1 正文、**不宣告** R1.1 生效。
3. **状态口径（禁止越界表述）**：

| 对象 | 状态 | 允许的表述 | 禁止的表述 |
| --- | --- | --- | --- |
| 本登记文档 | 登记完成 | 「R1.1 修订登记已完成」 | 「R1.1 已发布」 |
| ABE-ENG-001 正文 | 仍为 R1.0（未修订） | 「R1.0 为现行正文，R1.1 修订项已登记待并入」 | 「ENG-001 R1.1 已生效」 |
| 前端目录 / 前端 CI job | 未落地（属 ABE-VIS-02） | 「已获授权，实施在 VIS-02」 | 「前端已落地」 |

4. **期间以 ADR 为授权依据**：R1.1 正文并入前，前端边界的授权依据是 ABE-ADR-012（决策 10），
   不是本登记；本登记只解除「登记未完成」这一时序前置（见 §6）。
5. **不构成对 ADR 的回改**：本登记不回改 ABE-ADR-012 的任何内容。

## 3. 触发决策与依据

### 3.1 触发决策

| 项 | 值 |
| --- | --- |
| 决策编号 | **ABE-ADR-012** |
| 决策主题 | 前端 / 可视化工作台的引入决策 |
| 状态 | `Accepted`（附评审人裁定条件） |
| 签署日期 | **2026-11-29** |
| 评审人 | BryanTianjx（项目维护者） |
| 文件 | [`docs/adr/ABE-ADR-012-frontend-visualization-workspace.md`](../adr/ABE-ADR-012-frontend-visualization-workspace.md) |

### 3.2 触发条款（ABE-ADR-012 §6.5 裁定点 1 原文）

> **§6 / §18 的规范滞后时序 —— 裁定：接受「ADR 先行」。**
> 本 ADR 授权前端边界，同时登记 ABE-ENG-001 R1.1 修订待办
> （§6 目录布局、§18 首期交付清单），该登记须在 **ABE-VIS-02 实施开工前完成**。

补充：同一裁定体系下，ADR-012 §2.1 的冲突点表实际涉及四处基线条款（§6 目录、§5 crate 清单、
§14 CI 门禁、§18 交付清单）。本登记按本卡范围把四处**全部**落成可追溯记录（§5.1–§5.4），
而不是只登记 §6 / §18 两处 —— 否则 §14 的前端质量门禁接入方式无记录、§5 的「不新增 crate」结论无出处。

### 3.3 时序约束

| 约束 | 内容 | 本登记的状态 |
| --- | --- | --- |
| 硬性时序 | R1.1 修订登记**须在 ABE-VIS-02 实施开工前完成** | 本登记产出即视为该时序前置已解除（判据见 §7） |
| 授权窗口 | R1.1 并入前以 ADR-012 为授权依据；R1.1 并入后以修订后规范为准（ADR-012 决策 10） | 仍在授权窗口内 |

## 4. 基准事实（实测）

### 4.1 条款基线

| 事实 | 实测命令 / 落点 | 输出 |
| --- | --- | --- |
| §5 crate 清单封闭为 22 个 | `ls crates \| wc -l` | `22` |
| 机器可读常量同为 22 | `grep -n 'WORKSPACE_CRATE_COUNT' crates/abe-core/src/architecture.rs` | `20:pub const WORKSPACE_CRATE_COUNT: usize = 22;` |
| 无前端目录 | `ls -d frontend web ui apps` | `none exist` |
| CI 为 cargo-only（4 个 job，无前端 job、无 `paths` 过滤） | `grep -nE '^  [a-z-]+:\|paths:' .github/workflows/ci.yml` | `4: push:`（触发块，非 job）/ `15: quality:` / `47: schema-fixtures:` / `78: ir-schema-compatibility:` / `105: release-artifacts:`；**无任何 `paths:` 行** |
| 仓库无 Node 工具链 | `ls package.json` | `no package.json` |
| ADR 索引 12 条链接 | `grep -cE '^\| \[ABE-ADR-[0-9]{3}\]\(' docs/adr/README.md` | `12` |

### 4.2 四处基线冲突（与 ADR-012 §2.1 对齐）

| 位置 | R1.0 现状 | ADR-012 的处置 | 本登记项 |
| --- | --- | --- | --- |
| §5（crate 职责） | 22 个 crate 清单，未定义前端 crate | 前端**不作为 Cargo crate**，不新增 crate（仍为 22） | §5.1（澄清） |
| §6（仓库目录） | 未列 `frontend/` | 仅允许 `frontend/visualization-workspace/` 一个目录 | §5.2（新增） |
| §14（CI 与质量门禁） | 未含前端构建 / 检查 | 前端质量门禁独立于 Rust 门禁；接入方式须在此登记 | §5.3（新增） |
| §18（首期交付清单） | 不含 UI（GUI 列为「后续」） | Phase 2 交付含前端工作台 | §5.4（修订 + 澄清） |

### 4.3 文档归口

见 §1.2（§16 不承担文档归口职责；归口依据为 §6）。

### 4.4 基线不可变性证据

```text
$ sha256sum docs/specifications/ABE-ENG-001_Independent_Project_Architecture_Technology_Engineering_Spec_R1.0.pdf
f35b7869b9b9bdbb7fbc69375380d14ee44999c68979e7f0a4771940498c8dae  docs/specifications/ABE-ENG-001_Independent_Project_Architecture_Technology_Engineering_Spec_R1.0.pdf

$ stat -c '%s' docs/specifications/ABE-ENG-001_Independent_Project_Architecture_Technology_Engineering_Spec_R1.0.pdf
838452
```

本卡全程 `git status` 不含 `docs/specifications/`（见 §9 验证清单），上表 sha256 与字节数在登记前后一致。

### 4.5 质量门禁实测（纯文档变更，2026-11-29）

本卡只改文档，未触碰任何 Rust 源码；门禁用于证明「无回归」，实测如下（`CARGO_TARGET_DIR=/mnt/o/ABE/.targets/t_gov03_r11`）：

```text
$ cargo fmt --all --check                                  -> exit 0
$ cargo clippy --workspace --all-targets -- -D warnings     -> exit 0（无 warning）
$ cargo test --workspace --locked                           -> exit 0；81 个测试目标，495 passed / 0 failed
```

`495` 与基线 495 相等（文档卡不新增测试），满足「不少于基线」的判据。

> 执行说明：首次全量测试曾在 `abe-conformance` 单元测试二进制上以 exit 127 失败
> （`ld.so: elf_machine_rela_relative: Assertion ... failed`），原因为本卡上一个 attempt
> 被强制中断（exit 130）时遗留的半写二进制，非代码或本次改动的缺陷；
> `cargo clean -p abe-conformance` 后重跑即 26 passed，全量重跑 495 passed / 0 failed。

## 5. 修订项逐条登记

每条按「修订前（R1.0 原文）→ 修订后（R1.1 拟并入文本）→ 处置方式 → 理由 → 可复跑判据 → 对应 ADR 条款」记录。
取值只有三种：**新增**（R1.0 无此条目，R1.1 加条目）、**修订**（R1.0 有条目但内容需改）、
**澄清**（R1.0 内容不变，只需明确其适用范围，避免误读为需要改动）。

### 5.1 §5 Rust Workspace 与 Crate 职责 —— 处置方式：**澄清**

**修订前（R1.0 原文，摘录）**

> ## 5. Rust Workspace 与 Crate 职责
> `abe/ ├── Cargo.toml ├── crates/`
> 表头：`| Crate | 职责 | 禁止承担的职责 |`，表体为 abe-core、abe-domain、abe-ir … abe-api、abe-cli
> 共 22 行；`crates/` 目录树同样列出 22 个目录。
> §5.1 依赖方向：`abe-core ↑ abe-domain / abe-diagnostics ↑ abe-ir / abe-model / abe-contract / abe-evidence ↑ …`

R1.0 §5 的 22 crate 清单**不含任何前端 crate**，也没有「非 Cargo 资产」这一类别。

**修订后（R1.1 拟并入文本）**

> §5 的 crate 清单**保持 22 个不变**，不因引入前端而增删任何 crate。
> 前端**不是** Cargo crate：它不属于 `[workspace] members`，不产生 `crates/` 目录，
> 不参与 `cargo build / test`，不进入依赖树，也不改变 §5.1 的分层表与依赖方向。
> 前端在仓库中的形态是「非 Cargo 资产」：`frontend/` 下的 TypeScript 源码 + 静态构建产物，
> **只消费** Rust 侧产物（`abe visualize --json` 输出的只读图工件），**不被任何 crate 依赖**，是依赖图的叶子。
> 若将来确需 Rust 侧服务 crate，必须另立 ADR 并同步修改 `WORKSPACE_CRATE_COUNT`、`CRATE_LAYERS`
> 与架构测试（ABE-ADR-012 决策 2），**本登记不授权任何新 crate**。

**处置方式**：**澄清**（不改 §5 清单，不新增 crate，不新增条款编号；只把「前端不是 crate」写入正文以避免歧义）。

**理由**：ADR-012 决策 2 明确「前端不作为 Cargo crate」，且以 `WORKSPACE_CRATE_COUNT = 22` 与
`crates/abe-core/tests/architecture.rs` 的架构测试作为硬门禁。若按「新增前端 crate」的方向修订 §5，
会同时打破 §5 封闭清单、§5.1 分层表与架构测试，代价远大于收益。因此 §5 的正确修订不是「加一行 crate」，
而是「写明前端不在 crate 体系内」。

**可复跑判据**

```bash
ls crates | wc -l                                  # 期望 22
grep -rn "frontend" Cargo.toml                     # 期望无输出（前端不在 workspace members）
cargo test -p abe-core --test architecture         # 期望全绿（含 workspace_has_all_22_crates）
```

**对应 ADR 条款**：ADR-012 §2.1 冲突点 2、§2.5 汇总表「对 §5 crate 的影响：无」、§3 决策 2。

### 5.2 §6 仓库目录 —— 处置方式：**新增**

**修订前（R1.0 原文，摘录）**

> ## 6. 仓库目录
> `abe/ ├── Cargo.toml ├── rust-toolchain.toml ├── .cargo/config.toml ├── README.md ├── CONTRIBUTING.md
> ├── SECURITY.md ├── CHANGELOG.md ├── LICENSE ├── docs/`（含 `architecture/` `specifications/` `adr/`
> `guides/` `decisions/`）`├── schemas/ ├── crates/ ├── examples/ ├── fixtures/ ├── integrations/
> ├── tools/`（`antlr/ opengeode/ tla/ alloy/`）`└── scripts/`
> 条目约束：「规范文档、Schema、示例和测试 Fixture 均纳入版本控制；大型生成缓存不入库。」

R1.0 §6 的顶层目录清单**没有** `frontend/`，因此创建该目录在 R1.0 正文下无依据。

**修订后（R1.1 拟并入文本）**

> `abe/` 顶层目录在原清单基础上**增加一个** `frontend/`，且 `frontend/` 下**只允许一个子目录**：
>
> ```text
> frontend/
> └── visualization-workspace/     # Phase 2 起；TypeScript + React + Vite + React Flow + ELK.js
> ```
>
> 约束：
> 1. 不得创建 `web/` `ui/` `apps/` 等并行前端目录；
> 2. 不得创建 `frontend/` 下的第二个子目录（前端入口唯一，避免构建入口歧义）；
> 3. 前端源码不得放进 `crates/` `tools/` `integrations/` `examples/`；
> 4. `frontend/**/dist/` 与 `node_modules/` **不入库**（沿用 §6「大型生成缓存不入库」同口径）；
> 5. `frontend/` 不是 Cargo 资产，不列入 `[workspace] members`（见 §5 澄清）。

**处置方式**：**新增**（在 §6 顶层目录清单新增 `frontend/` 一项，并附上述 5 条约束；R1.0 其余目录与约束不变）。

**理由**：ADR-012 决策 1 是「允许且仅允许一个前端目录」，其判据为 `ls -d frontend/*` 恰好一个条目。
把「只有一个子目录」写进 §6 而不是仅写在 ADR 里，才能在 R1.1 生效后由规范正文承担约束；
ADR-012 是决策记录，不应成为长期唯一的目录约束来源。

**可复跑判据**

```bash
ls -d frontend/* | wc -l          # 期望 1（仅 frontend/visualization-workspace）
ls -d web ui apps 2>/dev/null     # 期望全部 No such file or directory
git ls-files frontend | grep -E 'dist/|node_modules/'   # 期望无输出
```

**对应 ADR 条款**：ADR-012 §2.1 冲突点 1、§2.5、§3 决策 1、§3 决策 10（「§6 增 `frontend/` 条目」）。

### 5.3 §14 CI、质量门禁与工程治理 —— 处置方式：**新增**

**修订前（R1.0 原文，摘录）**

> ## 14. CI、质量门禁与工程治理
> - 每次变更：cargo fmt、clippy、cargo test、Schema fixtures、依赖审计。
> - IR Schema 变更：生成兼容性报告，禁止静默破坏既有项目包。
> - Backend 变更：Golden Test、Round-trip/Projection Test、语义损失报告。
> - Verifier 变更：固定工具版本，记录模型输入摘要、资源限制、结果和反例。
> - Contract 变更：Runtime Compatibility Test、禁止能力声明回退和未声明字段。
> - Conformance 变更：事件乱序、重复、缺失、时间偏差和证据伪造负向测试。
> - 发布：生成 SBOM、二进制摘要、Schema 包、变更日志和 Assurance Bundle 样例。
> - 默认不自动 commit、push、merge 或 release；由维护者显式批准。

R1.0 §14 的全部条目都是 cargo 侧门禁，**没有**前端构建 / 检查条目，也没有「非 Rust 门禁」这一类别。

**修订后（R1.1 拟并入文本）**

> 在 §14 原清单基础上新增下述三条（原条目**逐条不变**）：
>
> - **前端变更（Phase 2 起）：前端质量门禁独立于 Rust 门禁。** 前端 job 按
>   `paths: frontend/**` 路径过滤触发，内容为 `npm ci` → `tsc --noEmit` → `vite build`
>   → 依赖审计（`npm audit --omit=dev` 或等价命令）；与 Rust job **并行**执行。
> - **门禁优先级：Rust 门禁不被替代、不被放宽。** 前端 job 通过**不构成** Rust 门禁通过的替代；
>   Rust 门禁（fmt / clippy / build / test / Schema fixtures / 依赖审计）仍是合入的必要条件。
>   前端缺失或构建失败时，CLI + 静态导出链路必须仍然可用，且是唯一权威的产物来源。
> - **前端发布物：** 静态站点归档 `abe-workspace-<version>.tar.gz` 作为 release 附件，
>   **不是** Cargo 产物，**不进入** `cargo install` 路径；发布 SBOM 须包含前端依赖条目。

**接入方式（本登记须落成的具体内容，ADR-012 §2.1 冲突点 5 要求）**

| 项 | 登记内容 |
| --- | --- |
| Job 名称 | `frontend-quality`（与既有 `quality`、`schema-fixtures`、`ir-schema-compatibility`、`release-artifacts` 并列） |
| 触发条件 | `paths: frontend/**`（仅前端路径变更时触发） |
| 运行环境 | Node LTS + 锁文件；离线可复现，不依赖运行时 CDN |
| 步骤 | `npm ci` → `tsc --noEmit` → `vite build` → `npm audit --omit=dev` |
| 与 Rust 门禁的关系 | 并行；不替代、不放宽；Rust 门禁仍为合入必要条件 |
| 产物 | `dist/` 不入库；release 附件 `abe-workspace-<version>.tar.gz` |
| 落地状态（实测，2026-11-29） | **未落地** —— 属 ABE-VIS-02（`t_15f5ebc4`）；当前 `ci.yml` 只有 4 个 job、无 `paths:` 过滤（§4.1） |

**处置方式**：**新增**（§14 新增上述 3 条正文 + 1 张接入方式表；原 8 条条目不变，不降低任何既有门禁）。

**理由**：ADR-012 决策 5 已冻结「独立 job + 路径过滤 + 不替代不放宽 Rust 门禁」，
但 §14 正文若不记录接入方式，R1.1 生效后前端门禁只能靠 ADR 追溯，而 ADR 不是门禁正文。
把 job 名、触发路径、步骤、与 Rust 门禁的优先级关系写进 §14，才能让「前端 job 是否合规」可判定。

**可复跑判据**

```bash
grep -nE '^  [a-z-]+:' .github/workflows/ci.yml     # 落地后期望包含 frontend-quality
grep -n 'paths:' .github/workflows/ci.yml           # 落地后期望包含 frontend/**
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings   # Rust 门禁仍为 0 退出
```

**对应 ADR 条款**：ADR-012 §2.1 冲突点 5、§2.5、§3 决策 5（构建与分发）、§3 决策 6（依赖审计与 SBOM）。

### 5.4 §18 首期交付清单 —— 处置方式：**修订 + 澄清**

**修订前（R1.0 原文，摘录）**

> ## 18. 首期交付清单
> `| 类型 | 交付物 | 是否首期必需 |`
> 文档 / 代码 / Backend / 验证 / 编译 / 参考集成 / 保证 / 形式化 各为「是」或「建议作为增强门禁」；
> 末行：`| 扩展 | Alloy、完整 Petri Net、UPPAAL、MCP Server、GUI | 后续 |`

R1.0 §18 的交付清单**不含任何 UI / 工作台条目**，GUI 只出现在「扩展 … 后续」一行。

**修订后（R1.1 拟并入文本）**

> §18 交付清单在原表基础上新增一行，并对「扩展 … GUI」行做适用范围澄清（**原「是」项一律不变**）：
>
> | 类型 | 交付物 | 是否首期必需 |
> | --- | --- | --- |
> | 前端 | 前端工作台（Phase 2）：`frontend/visualization-workspace/` 只读模型工作台（节点关系浏览、多模型导航、版本比较、追溯展示、诊断与验证结果展示）+ 只读 bundle 契约 `abe-workspace-bundle/v0.1` | **否（Phase 2）** |
>
> 澄清：「扩展 … GUI | 后续」一行**继续有效**，其「后续」指 R1.0 不交付 GUI；新增的「前端工作台」行
> 明确其交付时点为 Phase 2，**不进入 R1.0 交付承诺**。两行不冲突：一行说「R1.0 不含 GUI」，
> 一行说「Phase 2 含工作台」。

**处置方式**：**修订 + 澄清**（修订 = 新增「前端」一行；澄清 = 明确原「GUI | 后续」行在 R1.1 下仍成立、
两行不矛盾。原清单 9 行的「是 / 建议作为增强门禁 / 后续」判定**全部不变**）。

**理由**：ADR-012 §2.1 冲突点 6 的处置是「不进入 R1.0 交付，限定为 Phase 2」。
若只把工作台写成「后续」，则 VIS-02 交付后无规范依据；若直接把它标成「是」，则违反 R1.0 交付承诺。
唯一自洽的写法是新增一行并显式标注「否（Phase 2）」，同时保留原「GUI | 后续」行。

**可复跑判据**

```bash
# 登记文本内可核对（R1.1 正文并入后，改为对规范正文执行同样的 grep）
grep -n '^> | 前端 | 前端工作台（Phase 2）' docs/architecture/ABE-ENG-001-R1.1-revision-register.md
# R1.0 基线未改写（PDF 仍可作历史基线）
sha256sum docs/specifications/ABE-ENG-001_*.pdf    # 期望 f35b7869…8dae
```

**对应 ADR 条款**：ADR-012 §2.1 冲突点 6、§2.5、§3 决策 10（「§18 增『前端工作台（Phase 2）』一行」）、
§5 实施状态表「ENG-001 §6 / §18 的增量修订：待办（ENG-001 R1.1）」。

### 5.5 四处条款登记汇总

| 条款 | 处置方式 | R1.1 拟并入内容 | 是否改动 R1.0 PDF | 落地状态（实测） |
| --- | --- | --- | --- | --- |
| §5 crate 职责 | 澄清 | 「前端不是 Cargo crate，清单仍 22 个，依赖方向不变」 | 否 | 未并入（待 R1.1 正文修订） |
| §6 仓库目录 | 新增 | `frontend/`（仅 `visualization-workspace/` 一个子目录）+ 5 条约束 | 否 | 未并入；目录由 VIS-02 创建 |
| §14 CI 与门禁 | 新增 | 前端独立 job（`paths: frontend/**`）+ 不替代不放宽 Rust 门禁 + 发布物口径 | 否 | 未并入；job 由 VIS-02 落地 |
| §18 首期交付 | 修订 + 澄清 | 新增「前端工作台（Phase 2）→ 否」一行；原「扩展 … GUI → 后续」行保留并澄清 | 否 | 未并入 |

## 6. 与 ABE-ADR-012 §6.5 裁定记录的对应关系

| ADR-012 §6.5 裁定点 | 裁定内容 | 本登记的落点 | 判据 |
| --- | --- | --- | --- |
| 裁定点 1（前半） | 接受「ADR 先行」：ADR 授权前端边界，同时登记 ENG-001 R1.1 修订待办（§6 目录布局、§18 首期交付清单） | §5.2（§6）、§5.4（§18）；并顺带登记 §5、§14（ADR-012 §2.1 同属冲突项，见 §3.2） | 本文件存在且覆盖四条款 |
| 裁定点 1（后半） | 该登记**须在 ABE-VIS-02 实施开工前完成** | §7 完成判据 + §1.1 稳定标识（供 VIS-02 卡面引用） | `grep -n '2026-11-29'`、`grep -n 'ABE-ADR-012'`、§7 命令全绿 |
| 裁定点 2 | 接受「不采纳 Tauri」的 VIS-001 §5.1 偏差；桌面壳延后 | 本登记**不涉及**（不登记桌面壳，不做 §4 技术选型修订）；仅在 §5.3 前端发布物口径中保持「静态站点 + release 附件」，不含桌面封装 | §8 out of scope 第 4 条 |
| ADR-012 决策 10（授权窗口） | R1.1 发布前以 ADR 为授权依据；R1.1 发布后以修订后规范为准 | §2 生效边界第 4 条 | `grep -n '授权依据'` |

## 7. 完成判据（本卡完成即视为 R1.1 修订登记完成）

**判据声明**：本节全部条目可复跑且输出符合预期时，即视为「ABE-ENG-001 R1.1 修订登记完成」。
该状态等价于「ABE-VIS-02 的登记时序前置已解除」，但**不等价于**「R1.1 已发布」（见 §2 第 3 条口径表）。

| # | 判据 | 复跑命令 | 期望输出 |
| --- | --- | --- | --- |
| C1 | 登记文档存在 | `ls docs/architecture/ABE-ENG-001-R1.1-revision-register.md` | 路径回显成功 |
| C2 | 四处条款逐条覆盖 | `grep -cE '^### 5\.[1-4] §' docs/architecture/ABE-ENG-001-R1.1-revision-register.md` | `4` |
| C3 | 每条含「修订前 / 修订后 / 处置 / 理由」 | `for p in '^\*\*修订前' '^\*\*修订后（R1\.1' '^\*\*处置方式\*\*' '^\*\*理由'; do grep -cE "$p" docs/architecture/ABE-ENG-001-R1.1-revision-register.md; done` | `4` / `4` / `4` / `4` |
| C4 | 生效边界已声明 | `grep -n 'R1.0 PDF 不改写，只登记' docs/architecture/ABE-ENG-001-R1.1-revision-register.md` | 命中（§2） |
| C5 | 触发决策与签署日期 | `grep -n 'ABE-ADR-012' docs/architecture/ABE-ENG-001-R1.1-revision-register.md` 且 `grep -n '2026-11-29' docs/architecture/ABE-ENG-001-R1.1-revision-register.md` | 均命中 |
| C6 | 稳定标识（供 VIS-02 引用） | `grep -n 'ABE-ENG-001-R1.1-REG' docs/architecture/ABE-ENG-001-R1.1-revision-register.md` | 命中（§1.1） |
| C7 | 索引已登记 | `grep -n 'ABE-ENG-001-R1.1' docs/adr/README.md docs/guides/README.md` | 两个文件均命中 |
| C8 | R1.0 PDF 未被改写 | `sha256sum docs/specifications/ABE-ENG-001_*.pdf` | `f35b7869…8dae`（与 §4.4 一致） |
| C9 | 质量门禁全绿 | `cargo fmt --all --check`；`cargo clippy --workspace --all-targets -- -D warnings`；`cargo test --workspace --locked` | 退出码 0；测试用例数 ≥ 495（本卡实测见 §4.5：495 passed / 0 failed） |

## 8. 明确不做（out of scope）

1. **不改写 ABE-ENG-001 R1.0 的 PDF** —— PDF 是已冻结的历史基线，本卡不触碰 `docs/specifications/`。
2. **不实现前端** —— `frontend/visualization-workspace/`、前端 CI job、只读 bundle 契约的实现均属 ABE-VIS-02（`t_15f5ebc4`）。
3. **不新增 crate、不改依赖方向** —— 不修改 `WORKSPACE_CRATE_COUNT`、`CRATE_LAYERS`、`Cargo.toml` 的 members。
4. **不改 ADR-012** —— 不回改已签署的 ADR 任何内容；也不登记桌面壳（Tauri）相关修订。
5. **不宣告 R1.1 发布** —— 本登记不产生 R1.1 正文，不更新 R1.0 的版本号 / 状态行。

## 9. 后续待办与责任划分

| # | 待办 | 触发条件 | 建议承接 |
| --- | --- | --- | --- |
| T1 | 把 §5.1–§5.4 的「修订后」文本**并入 ENG-001 正文**并产出 R1.1 版本 | 维护者决定启动 R1.1 正文修订 | 维护者 + knowledge-engineer |
| T2 | 前端目录 `frontend/visualization-workspace/` 落地 | ADR-012 已 `Accepted`（已满足） | software-engineer（VIS-02） |
| T3 | `frontend-quality` CI job（`paths: frontend/**`）落地 | 同 T2 | software-engineer（VIS-02） |
| T4 | 只读 bundle 契约 `abe-workspace-bundle/v0.1` 落地 | 同 T2 | software-engineer（VIS-02） |
| T5 | R1.1 正文并入后，回填本登记的状态栏（登记完成 → 已并入） | T1 完成 | knowledge-engineer |

**边界说明**：T1 完成前，ENG-001 的现行正文仍为 R1.0；T2–T4 的合规依据是 ABE-ADR-012（决策 10 授权窗口），
不是本登记，也不是「R1.1 已生效」。

## 10. 变更记录

| 日期 | 版本 | 变更 | 执行者 |
| --- | --- | --- | --- |
| 2026-11-29 | 1.0 | 首次登记：四处条款（§5 / §6 / §14 / §18）逐条对照、完成判据、与 ADR-012 §6.5 对应关系；索引登记到 `docs/adr/README.md` 与 `docs/guides/README.md` | knowledge-engineer（ABE-GOV-03，`t_a6417b9c`） |
| 2026-11-29 | 1.1 | 补录质量门禁实测证据（新增 §4.5；C9 指向实测结果）；正文修订项、生效边界与完成判据口径未变 | knowledge-engineer（ABE-GOV-03，`t_a6417b9c`） |

## 附录 A — 与既有治理文档的关系

| 文档 | 关系 |
| --- | --- |
| [证据策略](evidence-policy.md) | 本登记的证据口径沿用它：来源分级、可复跑命令输出、缺证据不判定成功 |
| [版本兼容与迁移策略](versioning-and-migration-policy.md) | 本登记属「规范版本演进」记录；R1.1 正文并入时的破坏性判定与迁移要求以该策略为准 |
| [依赖方向约束](dependency-direction.md) | §5.1 澄清项的判据来源（前端不得被任何 crate 依赖） |
| [ABE-ADR-012](../adr/ABE-ADR-012-frontend-visualization-workspace.md) | 触发决策；本登记是其决策 10 的执行产物 |
| [ABE-VIS-001 R1.0 §11.2](../specifications/ABE-VIS-001_Visualization_Subsystem_Architecture_R1.0.md) | 「R1.0 不建立 `frontend/`，Phase 2 启动前需先补 ADR」的原始约束；本登记与 ADR-012 共同解除该约束的规范侧缺口 |
