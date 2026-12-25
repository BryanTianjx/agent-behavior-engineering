# ABE-008 独立复核记录 R1.0 — Runtime 事件 Producer 来源绑定

| 属性 | 内容 |
| --- | --- |
| 文档标识 | `ABE-REV-017-ABE-008-IR` |
| 文档路径 | `docs/reviews/ABE-REV-017-ABE-008-PRODUCER-BINDING-INDEPENDENT-REVIEW_R1.0.md` |
| 文档类型 | 独立复核记录（Independent Review Record）—— 不是审计报告，不是实施报告 |
| 复核对象 | `63a3426`（实施提交，7 个文件）；复核时 HEAD = `9087151`（一行文档指针跟随，`git diff 63a3426..9087151 -- crates/` 为空，代码字节相同） |
| 被复核提交 sha | `63a3426`（tree `68c65e0d129e9064e440450b901d3aa1ed064693`） |
| 复核方 | `verifier`（**未参与**该条目的实现，满足登记表 §2「`IMPLEMENTED` 与 `VERIFIED` 的分界」） |
| 复核卡 | 无看板卡（看板 `kanban.db` 中该板任务表为空）；复核以独立子代理执行 |
| 复核日期 | 2026-12-24 |
| 复核范围 | **仅 Linux 执行范围**（WSL2 Ubuntu 26.04.1；无 Windows 原生工具链、无真实第三方 Runtime） |
| 结论 | **PASS（Linux 执行范围）；P0/P1/P2 = 0，P3 = 4（非阻塞）** |
| 登记条目 | `docs/architecture/assurance-gaps.md` §4.1 `ABE-008`（P1） |

---

## 1. 为什么是独立复核

登记表的实现者与复核者分离要求来自 `docs/architecture/assurance-gaps.md` §2：
`IMPLEMENTED` 只看代码在不在，`VERIFIED` 要求复核方**没有参与该条目的实现**。

- 实施方：本次整改由实现侧完成并提交（`63a3426`），并在实现侧自跑门禁与变异实验。
- 复核方：`verifier` 子代理，在独立目标目录与 `/tmp` 沙箱副本中执行，
  **未修改被审查仓库**（复核结束时 `git status --porcelain -uall` 为 0 行、`git diff` 为空、
  仓库 `target/` 未生成）。
- 复核方未采信实施方自报结论：所有关键项独立重跑，并**额外**做了实施方未做的两组变异
  （runtime 侧停止打标、判定逻辑守卫被删）与四类门禁篡改实验。
- 复核原始产物为复核方在子代理回合中输出的结构化报告；本文件是该报告的**原样归档**
  （数值、命令、输出摘录与结论均未改写），原件不另存他处。

## 2. 复核判定

### 2.1 逐条验收判据

| AC | 判定 | 关键证据 |
| --- | --- | --- |
| **AC-1** 两条写路径每条事件都带绑定 producer；无遗漏 | **PASS** | `collector.rs` 5 个构造点 `:128/:192/:251/:297/:340` → 全部 `producer: self.producer.clone()`（`:143/:207/:266/:314/:357`）；`runtime.rs` 3 个构造点 `:438/:709/:908` → 全部 stamped（`:456/:727/:926`）。diff 显示这 8 处**原本就是** `producer: None`，本次逐一替换，无其他逻辑改动。全仓 `RuntimeEvent {` 扫描：非测试构造点仅此 8 处。残留的 `producer: None` 硬编码仅在 `events.rs:133/:162/:190` 三个**便利构造函数**（全仓无生产调用点，仅 `events.rs` 自测用）→ 判定为可接受的「未断言」默认，见 **P3-1** |
| **AC-2** collector 不为外部来源背书 | **PASS** | `trace.rs:192-231` 的 `RuntimeEventCollector::collect` 对 drain 事件**逐字存储**（`self.collected.push(CollectedEvent { event, .. })`），全链路无改写 `producer` 的代码；`collector.rs` 的 `collect_from_source` 直接委托之。变异 **M2**（让 collector 改写 drain 进来的外来 producer）精确打掉 `drained_events_keep_their_own_producer`，其余 4 项仍过 |
| **AC-3** 端到端闭环来自真实采集路径，正例无手工构造事件 | **PASS** | `tests/producer_binding.rs:53-108` 正例**不含任何 `RuntimeEvent {` 字面量**（全文 2 处字面量在 `:158`/`:175`，属负例「外来事件」）；事件来自 `ToolCallCollector::new().with_producer(id("rt:adapter"))` → `collector.collected()`；`ProvenanceChain::from_execution(...)` → `Verified`（`:96-101`）；`ConformanceEngine::new().check(&contract, &events, &envelopes)` → `report.provenance_verdict == Some(ChainVerdict::Verified)`（`:107`）。报告层确由同一批事件派生：`report.rs:999-1006` 用 `from_execution(contract, events, &unique_evidence, "conformance:report")` |
| **AC-4** 不得把 `producer: None` 当已验证 | **PASS** | `provenance.rs:396-404`：节点 3/4 存在但未绑定 producer → `PartiallyVerified`；判定顺序为 矛盾 → 缺链 → 未验证 → 未绑定 producer → `Verified`。**`provenance.rs` 与 `events.rs` 未被本提交修改**（`git show --stat` 仅 7 个文件），即守卫是 AUD3-F14 既有逻辑、无被削弱风险。变异 **M4'** 删掉该守卫后 `collector_without_producer_leaves_the_chain_unbound` 立刻失败 → 守卫被断言绑定 |
| **AC-5** 新断言非空转（自做变异） | **PASS** | 见 §3 的 M1/M2/M3/M4'：每次变异**恰好打掉 1 个**（M4' 打掉 1 个新负例 + 4 个既有 lib 用例），无变异打掉全部或零个。全部变异在 `/tmp` 沙箱副本执行；结束 `git status --porcelain -uall` = **0 行**、`git diff` 空、`git diff HEAD` 空，仓库 `target/` 不存在 |
| **AC-6** 登记/门禁一致性 | **PASS** | ABE-008 行：状态 `IMPLEMENTED` / 归属 `待重新验证` → 符合 §7 规则 6（`已闭环` 仅限 `VERIFIED`）。用**自写解析器**独立重算：62 行、归属 `已闭环 4 / 待重新验证 52 / 待整改 0 / 外部能力阻塞 6`，与 §5「全表当前口径」逐归属一致；分族计数 `ABE-0xx 12 / ABE-AUD-002-Fxx 10 / AUD3-Fxx 14 / AUD4-Fxx 9 / AUD5-Fxx 12 / GAP-EV 5 = 62` 与 §5 散文一致；规则 6 违例 0 条。规则 7 存在于 `scripts/check_assurance_register.py`（`parse_live_distribution` + `check()` 内 rule-7 段），**4 种篡改均 exit 1**，未篡改副本 exit 0（见 §4）。3 条新负例存在且通过 |

### 2.2 被复核实现的关键事实（AC-1 的穷举）

```
crates/abe-conformance/src/collector.rs
  :51   producer: Option<StableId>,            # 结构体字段
  :67   producer: None,                        # new() 初始值（未绑定 = 诚实「未断言」）
  :83   pub fn with_producer(...)              # :89 pub fn set_producer(...)
  :143  :207  :266  :314  :357   producer: self.producer.clone(),   # 5 个发起点全覆盖

crates/abe-conformance/src/runtime.rs
  :173  producer: Option<StableId>,            # :226 new() 初始 None
  :311  pub fn with_producer(...)              # :317 pub fn set_producer(...)
  :456  :727  :926   producer: self.producer.clone(),   # 3 个 emit 点全覆盖
```

`git show 63a3426 -- crates/abe-conformance/src/{collector,runtime}.rs` 显示改动**只有**
「加字段 + 加两个 setter + 8 处 `producer: None` → `self.producer.clone()`」，无任何夹带逻辑改动。

## 3. 变异实验（AC-5，复核方在 `/tmp` 沙箱副本自做，非实施方数据）

沙箱基线：`/tmp/abe008-review/mutant`（`tar` 复制，排除 `.git`/`target`），5 个文件 sha256 与仓库**逐一相同**；
基线 `cargo test -p abe-conformance --locked --test producer_binding` → **5 passed / 0 failed**。

| 变异 | 做法 | 实测结果 |
| --- | --- | --- |
| **M1** collector 停止打 producer | `collector.rs` 5 处 → `producer: None` | 仅 `producer_bound_collector_closes_the_provenance_chain_from_real_collection` **FAILED**（`left: None / right: Some("rt:adapter")`，`producer_binding.rs:83`），其余 4 项 ok → `4 passed; 1 failed` |
| **M2** collector 改写 drain 进来的外来 producer | 在 `collect_from_source` 内包一层 `Restamp` 包装 `RuntimeEventSource`，无条件覆写 `event.producer` | 仅 `drained_events_keep_their_own_producer` **FAILED**（`left: Some("rt:adapter") / right: Some("rt:other")`，`producer_binding.rs:198`），其余 4 项 ok → `4 passed; 1 failed` |
| **M3**（复核方额外加）runtime 停止打 producer | `runtime.rs` 3 处 → `producer: None` | 仅 `reference_runtime_stamps_its_producer_on_emitted_events` **FAILED**（`left: None / right: Some("rt:reference-runtime")`，`:222`），其余 4 项 ok → `4 passed; 1 failed` |
| **M4/M4'** 判定逻辑忽略「未绑定 producer」 | 删除 `provenance.rs` 中 `link_at(3)/link_at(4)` 无 producer → `PartiallyVerified` 的守卫 | 新负例 `collector_without_producer_leaves_the_chain_unbound` **FAILED**（`:143`）；lib 目标另有 4 个既有用例 FAILED（`collector::tests::provenance_chain_threads_runtime_event_producer`、`provenance::tests::from_runtime_stages_unbound_runtime_event_is_not_verified`、`provenance::tests::unbound_producer_on_required_link_prevents_verified`、`report::tests::provenance_chain_without_producer_is_not_closed`）→ lib `131 passed; 4 failed` |

结论：新断言**非空转**，且每条断言只被它对应的缺陷触发（与实施方声称一致，并被多验证了 runtime 侧与判定逻辑侧）。

## 4. 门禁 fail-closed 实测（AC-6）

对**真实登记表副本**（`/tmp/abe008-review/tamper/`，仓库文件未动）做 4 种篡改，
`python3 scripts/check_assurance_register.py --register <副本>`：

| 篡改 | 退出码 | 门禁输出 |
| --- | --- | --- |
| T1 分布数字错（`待整改 0`→`1`） | **1** | `§5 全表当前口径 states 待整改=1 but the main table counts 0` |
| T2 漏一个归属项（删 `外部能力阻塞 6`） | **1** | `§5 全表当前口径 is missing 归属 '外部能力阻塞' (the main table counts 6)` |
| T3 整段分布缺失 | **1** | `§5's labelled current aggregate states no 归属分布 — the per-attribution split of the 62 rows must be stated explicitly so it can be checked` |
| T4 改一行归属但不同步分布（ABE-009 `外部能力阻塞`→`待整改`） | **1** | 两条：`states 外部能力阻塞=6 but the main table counts 5` + `states 待整改=0 but the main table counts 1` |
| 对照：未篡改副本 | **0** | `ASSURANCE REGISTER GATE PASS: 62 rows, …` |

3 条新负例单独跑均通过，且断言的是「非零退出 + 具体报错文案」，非空转：
`test_wrong_distribution_in_labelled_aggregate_is_rejected` /
`test_distribution_missing_a_term_is_rejected` /
`test_missing_distribution_in_labelled_aggregate_is_rejected` → `Ran 3 tests … OK`；
该文件整体 `Ran 21 tests … OK`。

## 5. Findings（按严重度）

**P0 = 0 / P1 = 0 / P2 = 0**

- **P3-1｜`events.rs` 三个便利构造函数无 producer 入参**（`crates/abe-conformance/src/events.rs:133`、`:162`、`:190`：
  `RuntimeEvent::transition` / `tool_call` / `rejection` 仍硬编码 `producer: None`）
  - **影响**：外部适配器若用这三个构造函数构造事件，**无法在一次调用中声明来源**
    （只能因 `producer` 字段为 `pub` 而改用结构体字面量或事后赋值）。
  - **判定**：**不构成 ABE-008 的真实缺口**——全仓扫描确认这三个构造函数**在本仓内无任何生产调用点**
    （仅 `events.rs` 自身单测使用），且 `None` 正是「未断言」的诚实默认，
    消费端按 `provenance.rs:396-404` 必视为未验证。
  - **最小修复（可选，非阻塞）**：给三者各加 `with_producer` 或可选 `producer` 参数，
    与 `ToolCallCollector`/`ReferenceRuntime` 的 API 对称。
- **P3-2｜登记行锚点偏移**：`docs/architecture/assurance-gaps.md:108` 的 ABE-008 行写
  「复合键 `(execution_id, tool_call_id)` 仍在（`collector.rs:42`）」，但 `collector.rs:42` 实为
  `collector: RuntimeEventCollector,`；该复合键的说明在 `:43-45`、声明在 `:46`
  （`pending: HashMap<(StableId, StableId), ToolCallState>`）。
  - **影响**：登记表的证据锚点精度问题（本行其余锚点 `:51/:83/:89/:143/:207/:266/:314/:357`、
    `runtime.rs:173/:311/:317/:456/:727/:926`、`producer_binding.rs:54/:113/:155` 逐条核对**全部正确**）。
  - **最小修复**：把 `collector.rs:42` 改为 `collector.rs:46`。
- **P3-3｜日期口径不一致**：ABE-008 行写「Producer 来源绑定已完成（2026-12-23，R1.22）」、
  §8 R1.22 行日期亦为 `2026-12-23`，但提交 `63a3426` 的落库时间是 2026-12-24，
  CHANGELOG 亦记「2026-12-24 复跑确认」。
  - **影响**：仅登记叙述的日期口径；不影响任何判据。
  - **最小修复**：注明「实施起于 12-23，入库与复核 12-24」。
- **P3-4｜语义边界观察项（非本次引入、非缺陷）**：链路 `Verified` 对节点 3/4 的要求是
  「producer 字符串**存在**」，其值由发起方**自述**，消费端并不对 producer 的取值做独立核验
  （无签名/凭据校验）。这是 AUD3-F14 既定设计（本次未改动 `provenance.rs`），
  AC-4 只要求「`None` ≠ 已验证」，已满足；但升格时**不宜把本条表述为「来源已被独立验证」**，
  只能表述为「来源已被绑定/断言」。

**明确未发现缺陷的领域（显式声明）**：来源打标在两条写路径上完整且对称（8/8）；drain 路径无代签；
判定守卫未被本次改动触碰且被 5 条断言绑定；登记表计数与逐归属分布经独立重算与门禁双向校验均一致；
门禁对 4 类篡改全部 fail-closed。

## 6. 复核方执行的命令与真实结果

```
export CARGO_TARGET_DIR=$HOME/abe-qa-build/abe-008-independent-review
cargo fmt --all --check                                        → exit 0（无输出）
cargo clippy --workspace --all-targets --locked -- -D warnings → exit 0（无 warning）
cargo test --workspace --locked                                → exit 0；95 个 test target，passed=853 failed=0 ignored=0
cargo test -p abe-conformance --locked                         → exit 0；12 个 target，passed=233 failed=0
cargo test -p abe-conformance --locked --test producer_binding → exit 0；5 passed / 0 failed
python3 scripts/check_assurance_register.py                    → exit 0；"ASSURANCE REGISTER GATE PASS: 62 rows, …"
python3 -m unittest discover -s scripts/tests                  → "Ran 81 tests … OK"（exit 0）
python3 scripts/check_doc_consistency.py                       → exit 0；"DOC-CONSISTENCY PASS"
git show 63a3426 --stat / git show 63a3426                      → 已逐段读 diff（7 文件；events.rs / provenance.rs 未被修改）
变异 M1/M2/M3/M4'（沙箱 /tmp/abe008-review/mutant）              → 见 §3，每组「恰好打掉 1 条」
门禁篡改 T1..T4 + 对照                                          → 1/1/1/1/0，见 §4
git status --porcelain -uall → 0 行；git diff 空；git diff HEAD 空；HEAD 仍 9087151
```

复核环境：WSL2 Ubuntu 26.04.1 / cargo 1.98.1 / rustc 1.98.1 / Python 3.14.4；
`CARGO_TARGET_DIR=$HOME/abe-qa-build/abe-008-independent-review`
（另用 `…/abe-008-mutation` 做沙箱变异），仓库 `target/` 未被创建、未被写入。

与实施方在 commit message / CHANGELOG 中的声明**逐项一致**：853 / 233 / 5 / 62 rows / 81 OK /
fmt 干净 / clippy 干净 / 变异各打掉一条。**声明与实测无出入**。

## 7. 明确的范围限制（未验证项）

- **Windows 行为完全未验证**：本机为 WSL2 Ubuntu，仅跑 Linux 目标；未执行 Windows 原生
  cargo/clippy/test、未验证 `abe-storage` 的 junction/reparse 负向在 Windows 的行为。
  **Linux PASS 不得读作 Windows 结论。**
- **真实第三方 Runtime 集成未验证**：无 codex / hermes / claude 等第三方 Runtime 采集链路；
  `ToolCallCollector` 的 drain 路径仅以合成的外部事件验证「不被代签」，未验证任何真实适配器。
  这与登记行自述一致——真实第三方 Runtime 采集属 **AUD3-F13 / AUD5-F11（外部能力阻塞）**，
  不在 ABE-008 范围。
- **CI 未验证**：未触发 GitHub Actions（`assurance-register` job 等），只在本地跑等价脚本。
- **未审计范围外的历史**：仅核对本提交 diff 与 `docs/architecture/assurance-gaps.md` 的一致性；
  未复核 `docs/audits/` 原始审计源字节，也未评估审计结论本身是否成立。
- **未做密码学/性能视角评估**：producer 是自述字符串，未评估其抗抵赖性（P3-4）。

## 8. 升格结论

**可以升格为 `VERIFIED` / `已闭环`**——前提是升格动作本身完成下列 3 项
（否则门禁规则 6/7 会立即变红）：

1. **补复核证据锚点（§7 规则 1 + 门禁规则 3）**：ABE-008 行「证据锚点」列须指向本次独立复核产物路径
   （`docs/reviews/` 下新文件 + `docs/reviews/README.md` 登记）与被复核 commit sha（`63a3426`；
   HEAD `9087151` 仅文档指针，代码同）。
2. **同步 §5「全表当前口径」分布**：ABE-008 由 `待重新验证` 改 `已闭环` 后，全表分布必须从
   `4 / 52 / 0 / 6` 改为 **`5 / 51 / 0 / 6`**（合计仍 62）；同时须在 §8 增一行变更记录。
   ⚠️ `parse_live_distribution` 取 §5 中**第一个**含「全表当前口径」标签的段落，
   不得把新口径写成排在旧段之前的历史段落，否则门禁会拿旧值比对而 FAIL（fail-closed，方向正确）。
3. **保留边界声明**：升格仅覆盖「本仓内两条 runtime 写路径的 producer 绑定」；Windows 未验证、
   真实第三方 Runtime 采集仍属 AUD3-F13 / AUD5-F11（外部能力阻塞），不得并入本条闭环。

**同时建议顺手修掉 P3-2（锚点 `collector.rs:42` → `:46`）与 P3-3（日期口径）**；
P3-1（`events.rs` 构造函数的 producer 入参）属可选 API 对称性改进，可另开条目，**不阻塞本次升格**。
