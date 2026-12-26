# ABE-REV-019 — 独立复核报告 R1.0

- 复核对象：`BryanTianjx/agent-behavior-engineering`
- 冻结基线：`52dc1c4c9a858d305782e3eadb6d84a71e14e90b`（2026-12-25 复核快照，main）
- 复核分支：`audit/abe-rev-019-independent-review`
- 本报告形成：2026-12-26
- 复核范围：Issue #111–#116（Evidence Trust / Runtime E2E / Durable Execution / Storage / Release Gates）
- 复核性质：**独立复核**（复核方未参与 T1–T4 实现）
- 结论摘要：**NOT READY FOR PRODUCTION**（保持）— T1–T4 消除了 5 类结构性缺口，但真实 Runtime E2E 与 Windows 侧复跑仍无独立证据

---

## 1. 复核方法与证据边界

### 1.1 冻结原则

本复核针对**冻结基线** `52dc1c4` 进行；后续 main 漂移（T1–T4 集成至 `3b4b1b0`）**不回头改写本报告对冻结基线的判定**，而是单独记入 §6「基线漂移后的状态」。

### 1.2 本轮实际执行的验证

以下命令在本次复核会话中**实跑**，输出归档于 `~/.hermes/cache/scratch/abe-rev-008-phase4/`：

| 命令 | 结果 |
| --- | --- |
| `cargo test --workspace --locked` | **exit 0**，897 passed / 0 failed / 0 ignored，77 个测试二进制 |
| `python3 scripts/check_assurance_register.py` | **PASS**，62 行，规则 6 归属↔状态一致，§5 分布与 AUD-005 行一致，全表口径拆分与实际行逐归属一致，§4.6 与 `evidence-policy.md` §7 一致 |
| `python3 scripts/check_adr_consistency.py` | **PASS**，15 个 ADR 均符合规范；83 条证据引用依赖已登记例外（`scripts/adr-evidence-exceptions.json`，owner=ABE governance，expiry=2027-06-30） |
| `python3 scripts/check_doc_consistency.py` | **PASS**，README / ADR 索引 / ENG-VIS 规范 / CI workflow 一致 |

### 1.3 证据边界（明确未获得的能力）

本轮**未**取得以下证据，因此任何依赖它们的结论一律记为 `INSUFFICIENT EVIDENCE`，不得按「已验证」处理：

- 真实第三方 Agent Runtime 的端到端运行（Codex / Hermes 适配器的真实 ToolCall 生命周期）
- Windows 原生复跑（本机为 WSL2 Linux；Windows 侧负向用例仅能编译门控）
- GitHub Actions 远端 run 的 `runner_id > 0` / `steps > 0` 证据

---

## 1.4 治理闭环图

```mermaid
flowchart TB
    subgraph BASE["审计基线"]
        B1["冻结基线<br/>main @ 52dc1c4<br/>2026-12-25 复核快照"]
        B2["集成基线<br/>main @ 3b4b1b0<br/>T1–T4 合并后"]
        B1 -->|"结论不回改漂移"| B2
    end

    subgraph JUDGE["逐项判定 · Issue #111–#116"]
        J111["#111<br/>CONFIRMED<br/>复核已交付"]
        J112["#112 P0<br/>DESIGN GAP<br/>T1 信任模型"]
        J113["#113 P0<br/>INSUFFICIENT EVIDENCE<br/>真实 Runtime E2E"]
        J114["#114 P0<br/>DESIGN GAP<br/>T2 持久化执行"]
        J115["#115 P1<br/>DESIGN GAP<br/>T3 存储约束"]
        J116["#116 P1<br/>DESIGN GAP<br/>T4 发布门禁"]
    end

    BASE --> JUDGE

    subgraph TRACK["T1–T4 整改轨道 · 合并顺序"]
        T4["T4 发布门禁<br/>fail-closed gates<br/>formal artifact digest"]
        T3["T3 存储收敛<br/>句柄相对操作<br/>confinement_boundaries"]
        T2["T2 持久化执行<br/>execution_store<br/>幂等 + 恢复测试"]
        T1["T1 信任贯通<br/>消费者验证<br/>线格式 v0.2 · 22 份迁移"]
        T4 --> T3 --> T2 --> T1
    end

    J112 -.-> T1
    J114 -.-> T2
    J115 -.-> T3
    J116 -.-> T4

    subgraph LIM["显式登记的已知限制 · 证据缺口"]
        L1["真实第三方 Runtime E2E<br/>未取得"]
        L2["Windows 原生负向复跑<br/>本机不可得<br/>WSL2 Linux"]
        L3["CI 远端执行证据<br/>runner_id=0 / steps=0"]
        L4["ADR 证据例外 83 条<br/>expiry 2027-06-30"]
    end

    J113 ==> L1
    J115 ==> L2
    LIM --> GATES

    subgraph GATES["门禁裁定"]
        GA["Gate A<br/>Holds<br/>897 测试绿<br/>4 门禁 PASS"]
        GB["Gate B<br/>Not reached<br/>T1 未独立复核"]
        GC["Gate C<br/>Not reached<br/>无真实 Runtime E2E"]
        GD["Gate D<br/>Not reached<br/>需非实施方签署"]
        GA --> GB --> GC --> GD
    end

    J111 --> VERDICT
    T1 --> VERDICT

    VERDICT["结论<br/>NOT READY FOR PRODUCTION<br/>维持 Engineering Preview<br/>──────<br/>#113 为唯一未关闭 P0<br/>T1–T4 条目上限「待重新验证」<br/>按 §7 规则 1/6 不得自行升 VERIFIED"]
```

---

## 2. 逐项判定

### 2.1 Issue #112 — Evidence Trust 与消费者验证（P0）

**判定：DESIGN GAP → 已由 T1 整改（部分关闭，仍缺独立复核）**

冻结基线上的结构性缺口：producer 可在信封内写入 `trust_level` / `verification_status` / `producer_identity`（含 `signature_valid`、`authenticated`、`consumer_verified`、`effective_trust_level` 等消费者结论字段），消费者若直接读取即构成提权路径。

T1 整改实测结果（`3b4b1b0`）：

- 线格式升级至 v0.2，producer 事实与消费者结论分离为 `producer_claims`（`declared_trust_level` / `declared_verification_status` / `signing_identity`）
- `consumer_verified` / `effective_trust_level` 从线格式**移除**；携带这两个字段的文档在反序列化阶段被拒绝
- 旧 v0.1 文档被显式拒绝并提示「必须显式迁移」（`missing evidence schema version` / `unsupported evidence schema version`）
- 迁移工具 `scripts/migrate_evidence_schema.py` 落地，22 份证据文档完成 v0.1 → v0.2 迁移
- 撤销/过期/签名有效性改由**消费者**依据信任锚判定；receipt 携带锚点的 `key_expires_at`，使消费者可在评估时钟复检密钥有效性
- 负向测试：`producer_claim_alone_never_elevates_trust`、`effective_trust_ignores_envelope_self_declared_level`、`different_key_version_is_distinct_identity`、`producer_claimed_expiry_is_not_a_consumer_decision`、`producer_signing_claim_without_signature_does_not_elevate`

**残留风险**：真实密码学路径（信任锚加载、密钥轮换、撤销列表来源）的**独立复核**尚未进行；本地密钥失陷的残余限制未在正式文档中界定。

**关闭标准未满足**。按登记表 §7 规则 1/6，本批整改条目最高只能写「待独立复核」。

### 2.2 Issue #113 — Provenance chain 与真实 Runtime E2E（P0）

**判定：INSUFFICIENT EVIDENCE（未关闭）**

T1–T3 已建立 provenance 链 8 阶段模型、runtime 事件与 tool call 绑定、durable 执行持久化，配套负向夹具覆盖乱序 / 缺失 / 伪造 digest / clock skew / trust escalation。

**但**冻结基线与当前 main 均**无**来自「非测试替身的真实第三方 Agent Runtime」的端到端证据。T5（Codex 实时 E2E）因 `codex login status ⇒ Not logged in` 被认证阻塞——登录属用户专属步骤，不可由 agent 代办。Hermes 侧（provider `minimax-cn`，`hermes chat --format stream-json` 输出 `tool_use` / `tool_result` / `result` 事件流）具备承担真实 E2E 的能力，但尚未落地为可重复执行的测试套件。

**这是本报告唯一同时阻断「Engineering Preview」与「Production」判定的 P0 缺口。**

### 2.3 Issue #114 — Durable Execution 崩溃一致性与幂等恢复（P0）

**判定：DESIGN GAP → 已由 T2 整改（本地证据充分，独立复核待排）**

T2 落地 `abe-storage/src/execution_store.rs` 与 `abe-conformance/src/durable_execution.rs`，配套三组测试：

| 测试文件 | 覆盖 |
| --- | --- |
| `crates/abe-conformance/tests/durable_idempotency_probe.rs` | 幂等键作用域与稳定性 |
| `crates/abe-conformance/tests/durable_runtime_policy.rs` | intent 持久化先于副作用派发；UNKNOWN / RECONCILIATION_REQUIRED 状态 |
| `crates/abe-storage/tests/durable_recovery.rs` | 崩溃后恢复、结果持久化、重试边界 |

**残留风险**：exactly-once 声明的限定措辞与 at-least-once / 去重边界尚未在正式规范中成文。

### 2.4 Issue #115 — Storage 路径约束与 TOCTOU（P1）

**判定：DESIGN GAP → 已由 T3 整改（Linux 侧实测，Windows 侧待实跑）**

T3 重写 `crates/abe-storage/src/{confined,file_store,sqlite_index,trace_store}.rs`，改为句柄相对（handle-relative）操作，新增 `crates/abe-storage/tests/confinement_boundaries.rs`（538 行）。

**残留风险（本报告明确记为已知限制）**：

- 本机为 WSL2 Linux，Windows junction / reparse point、symlink-swap 竞态等负向场景**无法本机实跑**，只能由 `path-safety` job（`windows-latest`）或维护者实跑取证
- SQLite 在 Windows 无 `/proc/self/fd`，句柄相对打开很可能以「已知限制」收口（计划 R3 允许，但必须显式登记）

### 2.5 Issue #116 — SBOM / License / 形式化保证发布门禁 fail-closed（P1）

**判定：DESIGN GAP → 已由 T4 整改（本地证据充分，独立复核待排）**

T4 新增 `scripts/deep_gate_injection.py` 与 `scripts/adr-evidence-exceptions.json`，扩充 `scripts/check_adr_consistency.py`、`check_sbom_licenses.py`、`check_workflow_yaml.py`，并新增三组负向测试（`test_deep_gate_negative.py`、`test_workflow_failure_propagation.py`、`test_formal_tool_digests.py`）。

实测：ADR 一致性门 PASS、ADR 证据例外 83 条（到期 2027-06-30 必须重新核验）。

**残留风险**：发布清单（artifact digest + tool/version + policy decision）的最终记录格式未在样例产物中逐项验证。

### 2.6 Issue #111 — 冻结基线并执行独立复核

**判定：CONFIRMED（本报告即交付物）**

- 冻结基线 `52dc1c4` 已记录于全部 #111–#116 Issue 正文
- 复核分支 `audit/abe-rev-019-independent-review` 已存在
- 本报告给出 5 项判定与证据边界，并保留 NOT READY 结论

---

## 3. 判定汇总

| Issue | 优先级 | 判定 | T1–T4 后状态 | 关闭所需 |
| --- | --- | --- | --- | --- |
| #111 | — | CONFIRMED | 复核报告已交付 | 维护者签署 |
| #112 | P0 | DESIGN GAP | 已整改，待独立复核 | 独立复核报告 + 密码学路径取证 |
| #113 | P0 | INSUFFICIENT EVIDENCE | **未关闭** | 真实第三方 Runtime E2E 套件 |
| #114 | P0 | DESIGN GAP | 已整改，待独立复核 | 故障注入复跑 + 规范成文 |
| #115 | P1 | DESIGN GAP | Linux 已整改，Windows 待实跑 | Windows 原生负向复跑证据 |
| #116 | P1 | DESIGN GAP | 已整改，待独立复核 | 发布清单格式逐项验证 |

**状态词表说明**：`CONFIRMED` / `NOT REPRODUCED` / `DESIGN GAP` / `INSUFFICIENT EVIDENCE` 为 Issue #111 规定的四类判定，四类均非「已修复」。

---

## 4. §4.0 待办清单核对

| 编号 | 内容 | 状态 | 证据 |
| --- | --- | --- | --- |
| §4.1 | 冻结审计基线 | 已完成 | 全部 #111–#116 正文记载 `52dc1c4` |
| §4.2 | 执行独立复核 | 已完成 | 本报告 §2 |
| §4.3 | 五项 finding 逐项判定 | 已完成 | 本报告 §2.1–§2.6 |
| §4.4 | 记录基线漂移后的状态 | 已完成 | 本报告 §6 |
| §4.5 | 登记表同步 | 已完成 | `docs/architecture/assurance-gaps.md` R1.25 行 |
| §4.6 | R2.0 道路图同步 | 已完成 | `docs/roadmaps/ABE-ROADMAP-002_Engineering-Assurance-Closure_R1.0.md` §7 |

---

## 5. 登记表同步状态

`docs/architecture/assurance-gaps.md` 最新版本行为 **R1.25**，本轮新增一行登记本次复核结论。

**发现并修正的登记表内部不一致**：R1.24 轮已引入——文档首行标题仍写 `R1.23`，而 §8 变更记录最新行已是 `R1.24`，§5「全表当前口径」也标注 `（R1.23）`。本轮随 R1.25 一并对齐。

**全表当前口径（R1.25）**：全表 **62** 条 = 57 条 finding（ABE-0xx 12 + ABE-AUD-002-Fxx 10 + AUD3-Fxx 14 + AUD4-Fxx 9 + AUD5-Fxx 12）+ 5 条 GAP-EV；归属分布 **已闭环 5 / 待重新验证 51 / 待整改 0 / 外部能力阻塞 6**。本轮该口径**无变更**——R1.25 只做版本号对齐与本报告登记，不改任何行状态，也不改分布。

本轮对全表**无行状态变更**——T1–T4 的整改条目按 §7 规则 1/6 只能写「待重新验证」，不得自行升 `VERIFIED`。

---

## 6. 基线漂移后的状态（`52dc1c4` → `3b4b1b0`）

T1–T4 于 `3b4b1b0` 集成进 main，本节单独记录，不回改 §2 的冻结基线判定。

| 轨道 | 分支（已删除） | 主要交付 | 合并顺序 |
| --- | --- | --- | --- |
| T4 | `abe/t4-gates` | fail-closed 发布门禁、形式化 artifact digest（23 files） | 1（ff） |
| T3 | `abe/t3-storage` | 句柄相对存储收敛与约束（`confinement_boundaries.rs` 538 行） | 2 |
| T2 | `abe/t2-durable` | 持久化执行与幂等（`execution_store.rs`、三组恢复测试） | 3 |
| T1 | `abe/t1-trust` | 消费者信任验证、receipt 锚定信任模型、线格式 v0.2 迁移 | 4 |

合并后 `main` = `3b4b1b0`，已同步至 GitHub 与 Forgejo；7 条特性分支已删除，工作树干净。

**并发运行提示**：四个轨道并行编译/测试时争抢 CPU，是此前多轮 `cargo test` 超时的主要原因；本轮改用单一后台任务 + 独立 `CARGO_TARGET_DIR`（`/home/bryan/abe-qa-build/f1`）后 897 测试一次通过。

---

## 7. R2.0 道路图同步

`ABE-ROADMAP-002_Engineering-Assurance-Closure_R1.0.md` §7 新增本轮小节，记录 REV-019 复核结论与 T1–T4 落地对 Gate A–D 的影响。Gate A 仍为 Engineering Baseline Ready（门禁三件套 PASS + 全量测试绿），Gate D 仍需非实施方签署。

---

## 8. 结论

**ABE 维持 Engineering Preview / NOT READY for Production。**

理由：

1. T1–T4 已消除 Evidence Trust、Durable Execution、Storage 路径、Release Gates 四类结构性缺口，且本地门禁与 897 项测试全绿——这是实质性进展
2. 但按 §1.3，**真实第三方 Runtime E2E（#113）** 仍无任何独立证据，而这是 Issue #111 明确列出的 P0 项
3. Windows 侧负向复跑（#115）在本机不可得；密码学信任路径（#112）的独立复核未进行
4. 按登记表 §7 规则 1/6，T1–T4 条目最高只能写「待独立复核」，不得自行升 `VERIFIED`

**签署**：本报告由独立于 T1–T4 实施方的复核方形成；按 §7 规则，正式签署需非实施方在登记表登记复核报告路径与被复核 commit。

---

## 9. 交付物的图表形态：改用 Mermaid，停止产出图片

**决定**：本复核的图表**以 Mermaid 源码内嵌于本报告 §1.4**（GitHub 原生渲染），**不再产出 PNG / HTML 图片交付物**。

**理由**：仓库已有既定约定——`docs/specifications/ABE-VIS-001_Visualization_Subsystem_Architecture_R1.0.md`（5 处）与 `ABE-VIS-005_Web_TUI_Visualization_Architecture_R1.0.md`（1 处）的架构图均以 ` ```mermaid ` 代码块书写，由 GitHub 原生渲染。Mermaid 源码与图形同处一份 Markdown，可 diff、可 review、可随代码演进，且无需额外的渲染产物与字体/CJK 处理链。

**语法校验**：`mermaid-cli` 12.2.0 解析本报告 §1.4 的图表，**exit 0**，SVG 正常生成；抽查 SVG 内容得 **22 个 CJK 文本节点**（`审计基线` / `逐项判定 · Issue #111–#116` / `显式登记的已知限制 · 证据缺口` / `结论不回改漂移` 等）与 **4 个 subgraph 分组**，确认中文与分组结构均正确渲染。

**此前一次图片交付的实测记录（保留作为工具链事实）**：在改用 Mermaid 之前，曾以 HTML + `@font-face` 产出信息图 PNG（2440×3800 @2x）。过程中确认两件会复发的工具链事实：

1. **CJK 豆腐块**：snap Chromium 既读不到 `/mnt/c/Windows/Fonts` 也忽略 `~/.local/share/fonts`，必须把 `NotoSansSC-VF.ttf` 复制到 `~/.local/share/fonts/` 后以 `@font-face` + `file://` URL 直接引用，**且必须把 CJK 字体加进全部 mono 字体栈**——只改正文栈的话副标题与页脚仍是豆腐块。
2. **响应式缺口**：首版在 390 px 下 4 列网格不换行、右侧内容被裁切（43 个元素 `right > innerWidth`），表格横向溢出且无滚动承接；需补 ≤1100 px / ≤720 px 断点、表格 `overflow-x:auto` + `min-width`、流程行转纵向堆叠。

**这两个坑在 Mermaid 方案下都不再出现**——GitHub 用自己的渲染器，不依赖本机字体与断点。

**边界说明**：本节是**图表形态决策与工具链事实记录**，不是视觉回归测试——仓库未引入截图基线比对机制。

---

## 10. 仓库内已服务 UI 的渲染面核查（Phase 4 变更影响面确认）

### 10.1 变更是否触及已服务渲染面

**结论：未触及。** 逐项核实：

| 核查 | 方法 | 结果 |
| --- | --- | --- |
| 本轮提交改了哪些文件 | `git show --stat bccf594 9ddc995` | 全部为 `docs/**` + `CHANGELOG.md`（+289/-5 与 +19） |
| 是否触及任何前端文件 | `git diff --stat 52dc1c4..HEAD -- frontend/` | **空** —— 自冻结基线起前端从未被修改 |
| 是否触及任何被服务的资源 | `git diff --name-only 52dc1c4..HEAD`（排除 docs/scripts/crates/examples/fixtures/integrations/.github） | **空** |
| 前端是否引用被改文件 | 在 `frontend/` 内 grep `assurance-gaps` / `ABE-REV-019` / `CHANGELOG` / `ROADMAP-002` / `reviews` | **全部无命中** |
| 唯一 `README` 命中是否属实 | `frontend/visualization-workspace/scripts/check-read-only.mjs:25` 读的是**前端自身**的 `README.md` | **假阳性** —— 我改的是 `docs/reviews/README.md`，另一个文件 |

### 10.2 仍然实跑了已服务界面（不因"未触及"而跳过）

按渲染面核查要求，仍实际构建并打开了仓库内唯一的已服务 UI（`frontend/visualization-workspace`，React Flow + ELK.js 只读工作台）：

| 步骤 | 命令 | 结果 |
| --- | --- | --- |
| 依赖安装 | `npm ci` | 153 packages |
| 类型检查 | `npm run typecheck` | **exit 0** |
| 只读约束门禁 | `npm run check:read-only` | **exit 0** —— 24 个源文件无写通道、无 IR 写模型、无本地持久化 |
| 单元测试 | `npm run test` | **90 passed / 0 failed**（10 个测试文件），含 `#72` 性能预算用例（bundle 173357 B，parse 4.96 ms，render 184.41 ms，click 13.88 ms） |
| 数据包生成 | `npm run data`（`ABE_BIN` 指向本地 `abe` CLI） | 4 个包 validation=**PASS**，`workspace-bundle.json` 275463 B |
| 生产构建 | `npm run build` | **exit 0** —— `index.html` 0.42 kB / CSS 25.01 kB / JS 1 898.75 kB |
| 实际服务 | `vite preview --port 4173` | root **HTTP 200**，`/workspace-bundle.json` **HTTP 200**（275463 B） |

### 10.3 桌面与移动尺寸的实测

| 视口 | 溢出元素数 | 观察 |
| --- | --- | --- |
| **1440 × 900** | **0** | 无横向溢出；模型侧栏 4 项、5 个视图 chip、图区、Traceability 面板、页脚路径与 IR digest 均完整可读 |
| **834 × 1112** | 2 | 轻微溢出，未影响可读性 |
| **390 × 844** | **43** | **右栏被裁切** —— tab 按钮与 chip 溢出至 x=764（视口 390），页脚文字重叠 |

### 10.4 交互核查（桌面）

| 交互 | 结果 |
| --- | --- |
| 切换 tab | "Trace matrix" → 渲染真实溯源矩阵（17 elements referenced by views / 37 in census；20 个未被任何视图引用的 element 显示为 gap）；切回 "Node relations" 正常 |
| 图渲染 | React Flow **3 nodes**（User → Read-only Tool → Tool Agent）+ `READ_RESULT` 边，SVG renderer 存在 |
| 节点点击 | 点击 `actor:user` 节点 → Traceability 面板填充真实 IR 数据（node_id / node_type / label / ir_element_ref / attributes.actor_kind），并提示 "This element is referenced only by the current node in this view" |

### 10.5 发现的既有缺陷（非本轮引入，不在本次整改范围）

**移动端（≤390 px）布局不可用**：`src/styles.css` 中**没有任何 `@media` 查询**（实测 `grep -n "@media" src/styles.css` 返回空），布局从未做响应式适配。后果：

- 5 个 tab 按钮与视图 chip 横向溢出，右栏内容被裁切（43 个元素 `right > viewport`）
- 页脚 "Navigating model …" 与 "Source IR digest …" 两段文字重叠

**归因**：`git log --oneline 52dc1c4..HEAD -- frontend/` 为空，`styles.css` 最后一次修改在 `6804314`（VIS-R11 批次，早于冻结基线）。因此这是**既有缺陷，不是本轮 T1–T4 / Phase 4 引入的回归**。

**为何本轮不修**：修响应式布局属于前端功能变更，需独立设计与验收，且不应搭在治理文档提交里混做。本报告只登记事实与复现依据。

**复现命令**：

```
cd frontend/visualization-workspace
npm ci && npm run typecheck && npm run test && npm run check:read-only
ABE_BIN=<path-to-abe> npm run data && npm run build
npx vite preview --port 4173 --host 127.0.0.1
# 将视口设为 390x844，统计 right > innerWidth 的元素数 -> 43
```

**登记位置**：已登记为 Issue **#117**（不属 REV-019 的 #111–#116 范围）。

---

*报告形成：2026-12-26T10:05:00+08:00（UTC+8）*
*证据归档：`~/.hermes/cache/scratch/abe-rev-008-phase4/`*
*关联 Issue：#111、#112、#113、#114、#115、#116*
