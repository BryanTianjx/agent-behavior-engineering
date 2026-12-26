# 快速上手

> **环境基线：** 本项目主要开发和本地部署环境为 WSL2 Ubuntu。请先阅读 [WSL2 开发与本地部署指南](wsl2-development-and-deployment.md)，并在 WSL2 Linux shell 中执行本指南命令。不要在 Windows mounted filesystem（如 `/mnt/c`）中放置日常源码 checkout。

## 0. 前置

- Rust 工具链由 `rust-toolchain.toml` 锁定（1.98.1，含 rustfmt / clippy）。
- 无需外部建模工具即可完成建模、验证与契约生成。
  形式化验证需要额外安装 TLC / Alloy Analyzer（见 §5）。

## 1. 构建

```bash
cargo build --workspace
cargo test --workspace
```

## 2. 准备一个项目

```bash
cargo run -p abe-cli -- init \
  --project-id my-agent \
  --name "My Agent" \
  --output ./workspace
```

生成 `workspace/my-agent/abe.project.yaml`，声明项目版本、IR Schema 版本、
行为画像、产物路径、工具链版本与保证策略。

## 3. 编写 Canonical IR

Canonical IR 是**唯一权威行为语义来源**。参考
[`examples/tool-agent/canonical-ir.json`](../../examples/tool-agent/canonical-ir.json)。

关键约定：

- 所有对象有稳定且全局唯一的 `element_id`；跨模型引用不依赖显示名称。
- 核心语义字段**强类型化**；`extensions` 只用于命名空间隔离的非核心扩展，
  **不得**用于绕过必需字段或验证规则。
- 行为动作必须声明执行者、前置条件、效果、capability 要求、风险等级、
  超时、重试分类与证据要求。
- 状态转换必须声明 `source_state` / `target_state` / `trigger` / `guard`。

## 4. 验证与生成模型

```bash
# 结构（Schema）+ 语义（引用完整性、规则集）校验
abe validate --ir models/canonical-ir.json --json

# 生成三种原生模型视图
abe model generate --ir models/canonical-ir.json --backend msc
abe model generate --ir models/canonical-ir.json --backend sdl
abe model generate --ir models/canonical-ir.json --backend bpmn

# 派生可视化视图（不是权威产物）
abe visualize --ir models/canonical-ir.json

# 全部 IR 派生视图 + 导出 SVG / PNG / PDF
abe visualize --ir models/canonical-ir.json \
  --view sequence,state,flowchart,activity,workflow \
  --format mermaid,svg,png,pdf

# 架构 / 依赖视图：复用架构门禁的机器可读依赖事实（ABE-VIS-001 §9 Phase 1）
abe visualize --view architecture,dependency --architecture-root .

# 节点级追溯：每个节点的 node_id 与 ir_element_ref
abe visualize --ir models/canonical-ir.json --view state --json
```

产物 `generated/diagrams/<project>.<view>.{mmd,svg,png,pdf}` 均为**派生视图**：

- Mermaid 文本是可读视图，SVG / PNG / PDF 是同一节点的图形化输出；
- 每个节点带稳定 `node_id`，IR 派生节点带 `ir_element_ref`，可在 Canonical IR 中解析；
- 视图与产物都声明 `is_derived_view` 与 `known_semantic_losses`，**不得**进入
  Runtime Contract / Evidence / Conformance 链路（ABE-ADR-011 决策 4）。

## 5. 形式化验证（可选）

```bash
abe verify --ir models/canonical-ir.json --verifier tla --property P1 --timeout 60
```

外部工具不可用时命令返回失败并报告 `UNKNOWN` ——
**这不等于通过**（ABE-ENG-001 §8.3）。

## 6. 编译 Runtime Contract

```bash
abe compile --ir models/canonical-ir.json --target-runtime reference
```

门禁规则：

- 只有验证通过的 IR 才能产出可发布契约；
- 缺少验证报告时门禁 **fail-closed** 拒绝发布；
- 每个 Action / Transition 必须能追溯到 IR `element_id`；
- Contract **不得**包含密钥或 Capability Token。

## 7. 符合性检查

```bash
abe conformance \
  --contract generated/my-agent.contract.json \
  --events   traces/events.json \
  --evidence traces/evidence.json
```

结果四态：`CONFORMANT` / `NON_CONFORMANT` / `PARTIAL` / `INCONCLUSIVE`。

`PARTIAL` 表示可观测性或证据不足，**不等于**符合；
最终业务完成判定由接入方的 Completion Authority 负责。

### 证据完整性（`integrity_digest`）

只比对证据信封无法发现「载荷被改写」，因为摘要必须重算。默认情况下
（不带载荷）报告只做信封层检查，并在 `assurance_note` 中明确写出：

> `the integrity_digest of N evidence item(s) was NOT re-verified (no payload repository supplied)`

要得到完整性闭环结论，给出载荷根目录（`payload_ref` 相对该目录解析）：

```bash
abe conformance \
  --contract generated/my-agent.contract.json \
  --events   traces/events.json \
  --evidence traces/evidence.json \
  --payload-root traces/payload
```

载荷摘要与声明不符 → `ABE-CONF-016`（error）**且构成违规** → `NON_CONFORMANT`；
载荷不可得（缺失、越界引用、读取失败）→ `ABE-CONF-016`（error）但**无违规** → `PARTIAL`：
证据不完整，不得判为符合。
只接受根目录内的相对引用：绝对路径、`..` 段以及指向根外的软链接都按「载荷不可得」处理。

此外，`abe-conformance` 会从同一批 contract / events / evidence 推导 8 阶段 provenance 链
（IR → Contract → Runtime Binding → ToolCall → Runtime Event → Evidence Envelope →
Consumer Verification → Conformance Result），并把链结论随报告返回
（`provenance_verdict`）。链出现**矛盾**（例如证据与运行事件冲突）时，
报告最多只给 `PARTIAL`——不得以矛盾报告为 `CONFORMANT`；这类情况附诊断 `ABE-CONF-025`。
链仅**不完整**（缺 tool_call 绑定、producer 未绑定）时也会附 `ABE-CONF-025` 诊断与备注，
但不因此把既有执行（producer 字段上轮才引入、多数为 None）全部降级——
`CONFORMANT` 与 `PARTIAL` 的边界仍由 ADR-009 决策 2 的其他条件决定。

REST 入口 `POST /v1/conformance/checks` 语义相同，但载荷随请求内联传入
（不按客户端给出的路径读服务器文件，以免暴露任意文件读取）：

```json
{
  "contract": { },
  "events": [ ],
  "evidence": [ ],
  "payloads": { "payload/tool-result.json": "{\"action\":\"dispatch_read_tool\",\"result\":\"ok\"}\n" }
}
```

省略 `payloads` 时报告披露摘要未重算；`payloads` 为空对象、非对象或值为非字符串时返回 400。

## 8. 常见错误码

| 前缀 | 含义 |
| --- | --- |
| `ABE-PARSE-*` | 输入无法按声明语法解析 |
| `ABE-SCHEMA-*` | 字段、类型、枚举或版本不合法 |
| `ABE-SEM-*` | 引用、状态、动作或约束语义不合法 |
| `ABE-MAP-*` | Backend 不支持特性或转换存在损失 |
| `ABE-CROSS-*` | 多个模型视图互相矛盾 |
| `ABE-FORMAL-*` | 反例、未知、超时或工具失败 |
| `ABE-COMP-*` | 无法生成兼容 Runtime Contract |
| `ABE-EVID-*` | 证据缺失、来源不明、完整性校验失败 |
| `ABE-CONF-*` | 执行轨迹偏离契约或无法判定 |
| `ABE-INT-*` | Adapter、外部工具或 API 交互失败 |
