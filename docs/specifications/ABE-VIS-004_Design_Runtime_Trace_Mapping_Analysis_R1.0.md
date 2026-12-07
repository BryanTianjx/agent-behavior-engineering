# ABE-VIS-004 — ABE Design Model 与 Runtime Trace 关联及符合性分析规范 R1.0

- 规范编号：ABE-VIS-004
- 标题：ABE Design Model 与 Runtime Trace 关联及符合性分析规范 R1.0
- 状态：设计基线（本文）
- 上位依据：ABE-VIS-001 §3.5、§7.1、§9 Phase 4；ABE-ADR-001 决策 1/2（Canonical IR 唯一权威）；ABE-ADR-011 决策 1/4/8/9；ABE-ENG-001 §7.2/§7.3
- 实现落点：`crates/abe-conformance/src/analysis.rs`（`DesignRuntimeComparison`、`AnalysisOutcome`）
- 关联 ADR：ABE-ADR-001（Canonical IR 权威性）、ABE-ADR-011（可视化为派生视图）

> 本规范对应 ABE-VIS-001 §9 Phase 4（Model-to-Runtime Mapping Engine 与 Comparison Engine）。代码已落地于 `analysis.rs`，本规范将其接口与行为正式化。

## 1. 范围与目的

本规范定义 ABE 设计模型（Canonical IR）与运行时轨迹（Execution Trace）的关联映射与行为符合性分析契约。核心输入与输出：

- **输入 1**：设计模型——Canonical IR（判据，ABE-ADR-001 决策 1）；
- **输入 2**：实际行为——运行时事件轨迹（按发生时序排序的 `ExecutionTimeline`）；
- **输入 3**：既有结论——Conformance Engine 的四态裁决（本模块**复用**，不重新裁决）；
- **输出**：五类分析结果（`AnalysisOutcome`），覆盖度报告（`CoverageReport`），语义损失声明。

本模块的硬约束（ABE-VIS-001 §7.1、§3.5）：

1. `Uncovered`（设计路径尚未被执行）是**覆盖度指标**，在 ABE 四态符合性（`CONFORMANT` / `NON_CONFORMANT` / `PARTIAL` / `INCONCLUSIVE`）中**无对应值**，不进入 `ConformanceReport.status`，由 `CoverageReport::uncovered` 独立承载。
2. 覆盖度分母为 **IR 模型元素总数**（状态 / 转换 / 动作），**不**为图节点数、Mermaid 行数或测试用例数。
3. `UNKNOWN` / 证据不足不得映射为“通过”：证据不足时产出 `AnalysisOutcome::Inconclusive`（对应 `INCONCLUSIVE` / `PARTIAL`），绝不产出 `Conformant`。

## 2. 规范引用

- ABE-VIS-001《可视化子系统总体设计方案 R1.0》
- ABE-ADR-001《Canonical IR 权威性》（Accepted）
- ABE-ADR-011《原生格式与派生可视化》（Accepted）
- ABE-ENG-001《独立项目架构技术工程规范 R1.0》§7.2（结论不被过度解读）、§7.3
- Conformance 四态规范（`abe_conformance::report::ConformanceStatus`）

## 3. 分析结果：`AnalysisOutcome`

R1.0 定义 5 类分析结果，前 4 类属于符合性，第 5 类（`Uncovered`）属于覆盖度，**两者不是同类指标**：

| 值 | 含义 | 指标类别 | 对应符合性四态 |
|-----|------|----------|----------------|
| `Conformant` | 实际行为符合模型 | 符合性 | `CONFORMANT` |
| `Uncovered` | 设计路径尚未被执行 | 覆盖度 | **无**（不进入四态） |
| `Unexpected` | 出现模型未定义的行为 | 符合性 | `NON_CONFORMANT` 的一种 |
| `Violated` | 行为约束被违反 | 符合性 | `NON_CONFORMANT` 的一种 |
| `Inconclusive` | 证据不足，无法裁决 | 符合性 | `INCONCLUSIVE` |

`AnalysisOutcome::conformance_status()` 将前 4 类映射到 Conformance 四态，`Uncovered` 单独由覆盖度报告承载。

规则集版本：`ANALYSIS_RULE_SET_VERSION = "0.1.0"`。

## 4. 覆盖度计算规则（§3.5 强制）

### 4.1 分母：IR 模型元素总数

覆盖度的分母是 **Canonical IR 中的模型元素总数**，按种类统计：

- 状态（states）
- 转换（transitions）
- 动作（actions）
- 参与方（actors）
- ...

**不**为图节点数、Mermaid 行数或测试用例数。

### 4.2 分子：运行时观测到的模型元素

分子为运行时事件流中观测到的模型元素（去重后）：

- 转换：通过显式 `transition:<id>` 引用且状态与事件一致；或无引用时，通过唯一 `(source, target)` 匹配；
- 状态：作为已执行转换的源或目标出现；
- 动作：通过已执行的工具调用 / 分发动作；
- 被拒绝的尝试属于“尝试”，而非“执行”，不计入已覆盖。

### 4.3 证据来源

覆盖度证据为：本次执行的运行时事件（时间线顺序）与 Canonical IR 的交叉核对。

## 5. 设计模型 ↔ 运行时轨迹映射

`DesignRuntimeComparison` 承载一次比较的完整结果：

```text
DesignRuntimeComparison {
    rule_set_version: String,           // ANALYSIS_RULE_SET_VERSION
    outcomes: BTreeMap<AnalysisOutcome, usize>, // 各结果类别的计数
    uncovered: Vec<UncoveredElement>,   // 未覆盖的 IR 元素（覆盖度指标，非符合性）
    conformance_status: ConformanceStatus, // 复用 Conformance Engine 四态裁决
    known_semantic_losses: Vec<String>,   // 无法比较的维度，明确声明，不静默丢弃
}
```

映射规则：

1. **IR 元素优先**：Canonical IR 是行为语义的唯一权威，运行时轨迹仅用于核对是否覆盖；
2. **不重新裁决**：四态符合性结论由 `ConformanceEngine` 产出，本模块仅复用，不放大或改写结论；
3. **语义损失声明**：无法比较的维度（如运行时并发、外部副作用）在 `known_semantic_losses` 中明确列出；
4. **Uncovered 不入符合性**：未覆盖的设计路径不影响符合性四态，仅体现在覆盖度报告中。

## 6. 语义损失声明

每次比较必须声明 `known_semantic_losses`，列出无法在设计模型与运行时轨迹之间比较的维度。示例：

- 运行时并发交错与 IR 的顺序声明无法一一对应；
- 外部系统副作用不在 IR 建模范围内；
- 工具调用的外部依赖状态不在 IR 中表达。

语义损失不得静默丢弃，渲染时必须打印损失清单。

## 7. CLI 集成

比较结果通过 `abe trace` / `abe assurance` / `abe conformance` CLI 产出，前端仅逐字渲染 Rust 产物中的判定字段，不自行计算（ABE-ADR-012 决策 7）。

## 8. 规范符合性要求

1. **Uncovered 不入符合性四态**：`Uncovered` 结果不得写入 `ConformanceReport.status`。
2. **分母为 IR 模型元素**：覆盖度分母必须为 IR 模型元素总数，不得为图节点数、Mermaid 行数或测试用例数。
3. **证据不足不映射为通过**：证据不足时必须产出 `Inconclusive`，绝不产出 `Conformant`。
4. **复用不重裁决**：四态符合性必须复用 `ConformanceEngine` 的裁决，不得独立重新裁决。
5. **语义损失必填**：`known_semantic_losses` 必须非空，明确声明无法比较的维度。
6. **不入保证链路**：分析结果为派生视图，不得进入 Contract / Evidence / Conformance 链路。

## 9. 实施状态

| 项 | 状态 | 落点 |
|-----|------|------|
| `AnalysisOutcome`（5 类结果） | 已实现 | `crates/abe-conformance/src/analysis.rs:56` |
| `DesignRuntimeComparison` | 已实现 | `crates/abe-conformance/src/analysis.rs` |
| 覆盖度分母 / 分子规则 | 已实现 | `analysis.rs:37-50` 常量定义 |
| 语义损失声明 | 已实现 | `analysis.rs` `known_semantic_losses` |
| Conformance 四态复用 | 已实现 | `analysis.rs` 复用 `report::ConformanceEngine` |

---\n本规范由 ABE-VIS-001 §12 第 4 份配套规范生成，对应 Phase 4 的 Model-to-Runtime Mapping Engine 与 Comparison Engine 接口正式化。