# ABE-RUNTIME-INTEGRATION-E2E-REPORT R1.0

**实施侧报告 · 尚未独立复核**

- 阶段：ABE Assurance Remediation & Closure Phase
- 对应任务：ABE-TD-001 / ABE-TD-002 / ABE-TD-004
- 上位依据：Issue #113（REV-019 判定 `INSUFFICIENT EVIDENCE`，唯一未关闭 P0）
- 基线 commit：`790022045a7a4330e2965c537dc136fd714e4d5a`（本轮改动**尚未提交**，见 §6）
- 形成日期：2026-12-26
- 证据清单：`manifest.json`

> ⚠️ **本报告是实施侧报告，不是独立复核。**
> 按登记表 §7 规则 1 与规则 6，本报告**不能**把任何登记表行升为 `VERIFIED`。
> 独立复核（`ABE-REV-020`）已发起，尚未返回裁定；**在它返回前，不得声称 #113 已关闭**。

---

## 1. 问题与结果

REV-019 §2.2 记录的缺口：

> 冻结基线与当前 main 均**无**来自「非测试替身的真实第三方 Agent Runtime」的端到端证据。

本轮的结果：**该缺口的**技术**部分已闭合**——ABE 现在能够驱动真实的第三方 Agent Runtime，
把它的真实事件流转成 ABE 运行时事件与证据信封，并由消费者侧独立重算摘要、闭合 provenance 链。

未闭合的部分：Codex 适配器仍被认证阻塞（用户专属步骤）；真实 Runtime 的**崩溃/重启**场景尚未实跑；
适配器的**架构落点**仍是待维护者裁定项（见 §5）。

## 2. 做了什么

| 产物 | 位置 | 作用 |
| --- | --- | --- |
| Hermes Runtime 适配器 | `crates/abe-cli/src/runtime_hermes.rs` | 解析真实 `hermes chat --format stream-json` 事件流 → `RuntimeEvent` + `EvidenceEnvelope` |
| 采集工具 | `crates/abe-cli/src/bin/abe-hermes-capture.rs` | 驱动真实 `hermes` 进程并把**原始**流落盘 |
| 真实 runtime E2E | `crates/abe-cli/tests/hermes_real_runtime.rs` | 5 个用例：夹具路径 + live 路径 + 负向 |
| 真实会话夹具 | `fixtures/runtime/hermes/stream-2026-12-26-001.jsonl` | CI 可见的真实捕获（2 次工具调用） |
| 原始捕获 | `evidence/runtime-integration/raw-stream/*.jsonl` | 两次独立采集的原始字节 |

### 2.1 事件映射

| Hermes 事件 | ABE 事件 | 说明 |
| --- | --- | --- |
| `tool_use` | `RuntimeEventKind::ToolCall`（begin） | `tool_call_id` 原样保留；`action_id = hermes:<tool>` |
| `tool_result`（成功） | `RuntimeEventKind::ToolCall`（completion） | 与 begin 配对 |
| `tool_result`（`is_error`） | `RuntimeEventKind::ToolCall`（failure） | 失败也是证据，不丢弃 |
| `result` | `RuntimeEventKind::ExecutionCompleted` | 经 collector 的 drain 通道写入，保留自带 producer |
| `text` | — | 汇总为 agent 自述载荷 |

证据：每次工具结果 → `tool_result` 证据；会话完成 → `runtime_observation` 证据；
最终答复 → `agent_self_report` 证据。`source_ref` 遵循 `integrations/hermes/README.md` §4 的 URI 约定，
`payload_ref` 另指载荷字节位置（两者是不同定位符，消费者经后者重算摘要）。

## 3. 实测证据

| # | 命令 | 结果 |
| --- | --- | --- |
| 1 | `hermes chat --format stream-json -q '<两次 shell 工具调用>'` | exit 0；事件流 `system` → `tool_use` → `tool_result` → `tool_use` → `tool_result` → `text` → `result`；真实 `session_id=local-5374ba89…ddf`；真实 `tool_call_id=call-cb7ccc49…c01` / `call-f30c1f1c…979` |
| 2 | `cargo test -p abe-cli --test hermes_real_runtime` | **5 passed / 0 failed** |
| 3 | `ABE_HERMES_LIVE=1 cargo test -p abe-cli --test hermes_real_runtime live_hermes -- --nocapture` | **1 passed in 17.05s**（真实进程，exit 0，未超时、未截断） |
| 4 | `cargo run -q -p abe-cli --bin abe-hermes-capture -- --prompt … --out …` | exit 0，采集 1019 字节（第 2 次独立会话） |
| 5 | `cargo test --workspace --locked --no-fail-fast`（Linux） | **909 passed / 0 failed / 0 ignored**（101 个 test result 块；基线 897） |

### 3.1 关键断言

- **provenance 链闭合**：真实事件 → `ProvenanceChain::from_execution_with_receipts` → `ChainVerdict::Verified`，
  `missing_positions()` 为空；报告的 `provenance_verdict` 同步为 `Verified`。
- **消费者重算摘要**：`evidence_integrity_status = Verified`（此前因 `payload_ref` 为空而无法重算，
  已修正——见 §5 的实现记录）。
- **多工具调用**：真实会话含 2 次工具调用，复合键 `(execution_id, tool_call_id)` 唯一，
  每次调用各贡献 begin + completion 两个事件。
- **负向**：未绑定 producer 时链**不得**闭合（`an_unbound_stream_does_not_close_the_chain`）；
  无收据时 `from_execution` 只能得到 `PartiallyVerified`。
- **无 Mock**：测试路径中没有任何手工构造的 `RuntimeEvent` 或 `EvidenceEnvelope`——
  事件全部来自真实捕获，证据全部由适配器围绕真实载荷生成。

## 4. 范围限制（与结论同处，不得省略）

1. **live 用例受环境变量门控**（`ABE_HERMES_LIVE=1`）。CI runner 没有 Hermes 运行时与其凭据，
   因此 CI 跑的是**录制夹具**路径。**跳过的 live 运行不是通过。**
   在原生 Windows 的全量运行中，live 用例同样自报 `SKIPPED` 并返回成功——那**不是**一次真实执行。
2. **Codex 未覆盖**：`codex login status` → `Not logged in`，认证属用户专属步骤，agent 不可代办。
3. **签名归属**：证据由**适配器**的密钥签名，`producer` 是载荷来源（`hermes-terminal-tool` /
   `hermes-agent` / `hermes-runtime`）。签名证明的是「适配器观察到了这个载荷」，
   **不证明** Hermes 自身的身份。消费者侧有效信任等级来自收据，不来自生产者自述的 `trust_level`。
4. **符合性结论不是 `CONFORMANT`**：Hermes 没有契约状态机、其事件也不带 IR 引用，
   因此 `behavior_element_refs` 一律为空（适配器**不得**编造）。这使符合性报告只能落在
   `PARTIAL`（可观测性不足），而 provenance 链仍可闭合为 `Verified`——两者是不同的问题。
5. **时钟来源**：collector 在自己写出的事件上盖 `clock_source = "system"`，
   而时间戳实际来自 Hermes 的时钟；亚秒精度被丢弃（仓库自身的 RFC 3339 工具是秒级精度）。
   事件先后由 `seq` 承载，不依赖时间戳。
6. **崩溃/重启未实跑**（TD-003 未实施）：适配器能处理失败调用与未完成会话（已有单测），
   但没有在真实进程崩溃/重启场景下取证。
7. **架构落点未裁定**（REM-R1-F05）：ABE-ENG-001 §5 冻结 22 个 crate，且其中**没有**第三方 Runtime
   适配器实现的槽位。适配器因此落在 `abe-cli`（L7），**未改动**任何冻结常量。
   提升为独立 L4 crate 需要 ADR + ABE-ENG-001 R1.1 修订，属维护者裁定。

## 5. 实现过程中修正的实现缺陷（不是复核结论）

| # | 缺陷 | 修正 |
| --- | --- | --- |
| 1 | 证据信封的 `payload_ref` 未设置（构造函数的第 8 个参数是 `source_ref`，`payload_ref` 默认为空） | 显式设置 `payload_ref`（`payload://hermes/...`），消费者才能重算摘要；此前 `evidence_integrity_status` 停在 `Unknown` |
| 2 | 事件 id 切片 `[11..]` 落在 `exec:hermes-` 的分隔符上 | 修正为 `[12..]` |
| 3 | 计划 §11 与 §10.1 写的 `cargo fmt -a` **不是合法命令** | 改为 `cargo fmt --all`（实测报 `unexpected argument '-a' found`） |

## 6. 复核状态与后续

- **独立复核**：`ABE-REV-020` 已于 2026-12-26 发起（复核方未参与实现）。**尚未返回裁定。**
- **绑定对象**：本轮改动**尚未提交**，因此复核绑定的是「基线 `7900220` + 工作区内容清单」；
  提交后须由复核报告补记被复核 commit sha（登记表 §7 规则 1 要求 sha）。
- **本报告不申请任何登记表行升级。** 升级申请须由独立复核结论驱动，并在登记轮次中执行。