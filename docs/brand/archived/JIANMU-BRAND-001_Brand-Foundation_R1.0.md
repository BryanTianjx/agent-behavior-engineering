# JIANMU（建木）品牌基础规范 R1.0（已归档）

> **归档声明**：JIANMU/建木 品牌已于 2026-12-27 放弃。因检索到 `广州建木科技有限公司` 在软件开发/AI 基础软件领域已持有「建木科技」商标，且 gitee 上已存在同名 DevOps 开源项目，与 ABE 业务领域高度重叠，存在商标冲突风险。本文档仅保留历史记录，不再作为发布前品牌治理依据。后续品牌命名需重新进行全球商标冲突检索后另行决定。

| 属性 | 内容 |
|---|---|
| 文档编号 / 版本 | JIANMU-BRAND-001 / R1.0 |
| 文档类型 | 产品品牌基础规范 |
| 品牌中文名 | 建木 |
| 品牌英文名 | JIANMU |
| 技术项目标识 | ABE — Agent Behavior Engineering |
| 品牌主标语 | Behavior by Design. |
| 中文传播语 | 让智能行为有章可循，让 Agent 执行可信可证。 |
| 技术定位语 | Agent Behavior Engineering & Assurance |
| 状态 | Approved for brand foundation; legal and namespace clearance pending |
| 适用范围 | 项目品牌表达、仓库文档、产品介绍、视觉设计及后续品牌迁移 |

> **效力边界**：本文确认 JIANMU（建木）作为 ABE 项目的产品品牌方向及基础表达，不改变现有技术架构、代码、协议、API、Crate、CLI、仓库标识、发布状态或审计结论。商标、域名、组织名及软件包命名可用性尚未完成法律与平台检索，不得据本文宣称已注册或可独占使用。

---

## 1. 品牌决策

### 1.1 品牌架构

- **产品品牌（Product Brand）**：JIANMU（建木）。
- **技术项目名称（Technical Project）**：ABE — Agent Behavior Engineering。
- **完整技术描述**：Agent Behavior Engineering & Assurance Platform。
- **GitHub 仓库**：`BryanTianjx/agent-behavior-engineering`，暂时保持不变。
- **CLI / Rust Workspace**：继续使用 `abe`、`abe-*`，不因品牌确定而批量重命名。

对外首次出现建议写作：

**JIANMU（建木） — Agent Behavior Engineering & Assurance**

后续技术文档可继续使用 ABE 作为简称、模块前缀和历史工程标识。

### 1.2 品牌定位

JIANMU 是面向 Agent 系统的行为工程与可信保证平台。它帮助工程团队定义行为规范、建立可验证模型、编译运行时契约、检查执行符合性，并形成可追溯的证据。

JIANMU 不是 Agent Runtime、Agent Orchestrator 或 LLM 推理平台；它不负责模型推理、Agent Loop、任务规划调度，也不替代外部 Runtime 对动作和副作用进行实际强制控制。

### 1.3 品牌承诺

让 Agent 行为从隐式、分散、难以审查的逻辑，转化为可表达、可验证、可约束、可观察、可审计的工程对象。

品牌表达不得超出现有实现和审计证据。对未完成的能力必须使用 planned、in progress、preview 或 not yet verified 等准确状态，不得将目标架构写成已交付能力。

---

## 2. 名称来源与品牌故事

### 2.1 典籍依据

「建木」见于《山海经》相关篇章及《淮南子·墬形训》。《淮南子·墬形训》记载：

> 建木在都广，众帝所自上下。

古典叙事中的建木是连接天地、上下往来的神木。品牌借用的是其**连接、通达、结构枢纽**的文化意象，而非将神话描述作为现实事实或植物学结论。

### 2.2 与 Agent Behavior Engineering 的映射

建木的连接意象可以映射为 JIANMU 的工程链路：

`Behavior Model → Validation → Contract → Runtime Integration → Evidence → Conformance`

它连接行为规范与运行时事实、模型与契约、执行事件与保证结论，但不取代链路中各组件的职责边界。

### 2.3 品牌故事（对外简版）

建木，见于中国古典典籍，是连接天地、沟通上下的神木意象。

JIANMU 以此为名，致力于连接 Agent 行为设计与真实执行：让行为能够被明确描述，让约束能够被验证和落实，让执行过程留下可追溯的证据。

**Behavior by Design.**

---

## 3. 产品定位与能力表达

### 3.1 核心定位

**Agent Behavior Engineering & Assurance Platform**

中文解释：面向 Agent 系统的行为工程与可信保证平台。

### 3.2 核心工程链路

| 阶段 | 工程职责 | 对外动词 |
|---|---|---|
| Specification / Modeling | 定义 Canonical Behavior IR 与行为模型 | Specify / Model |
| Validation / Verification | 检查结构、语义、跨模型一致性及形式化性质 | Validate / Verify |
| Compilation | 生成 Runtime Contract 与映射信息 | Compile |
| Runtime Integration | 通过 Adapter / Collector 接入外部 Runtime | Integrate |
| Evidence | 接收、校验、关联执行事件与证据 | Observe / Evidence |
| Conformance / Assurance | 在明确范围和信任假设下分析行为符合性 | Assure |

核心叙事：

**Specify. Verify. Enforce. Observe. Assure.**

其中 Enforce 指外部 Runtime 在真实动作派发路径实施约束；JIANMU 负责定义契约、提供集成机制并验证提交的执行事实，不得暗示 JIANMU 自身就是 Runtime Enforcement Engine。

### 3.3 目标用户

- Agent 平台与 Runtime 工程团队；
- 企业 Agent 系统架构师和安全工程团队；
- Agent 解决方案集成商；
- 需要行为规范、执行约束、符合性验证和审计证据的工程组织。

---

## 4. 品牌语言规范

### 4.1 推荐表达

- 行为规范（Behavior Specification）
- 行为模型（Behavior Model）
- 行为契约（Runtime Contract）
- 执行符合性（Execution Conformance）
- 可信证据（Trustworthy Evidence）
- 可追溯性（Provenance）
- Runtime-independent
- Evidence-driven Assurance

### 4.2 避免的表达

- 「JIANMU 是 Agent Runtime / Agent OS」；
- 「JIANMU 自动保证所有 Agent 安全」；
- 「形式化验证通过即代表真实运行时安全」；
- 「Conformance 通过即代表业务目标完成」；
- 在没有真实 Runtime 证据时宣称已实现端到端 Runtime Enforcement 或 Provenance；
- 将计划中的能力描述为当前已交付功能。

品牌内容必须遵守仓库现行架构规范、ADR、工程审计和发布门禁。冲突时以正式技术规范、已签署 ADR 和审计证据为准。

---

## 5. 视觉识别方向

### 5.1 核心概念

建议采用「连接结构 / 垂直轴线 / 多层节点 / 有序路径」作为视觉母题，表现建木连接上下、贯通不同层次的意象。

### 5.2 标志建议

- 主标志：JIANMU 英文字标。
- 中文辅助标识：建木。
- 图形方向：抽象树状结构、轴线、节点与层级关系；可采用几何化、架构化表达。
- 不建议：直接绘制写实神树、复杂山海经插画、传统旅游纪念品风格或过度玄幻的视觉效果。
- 应保证图形在 CLI、文档页眉、GitHub 社交预览和产品 UI 小尺寸下仍可识别。

### 5.3 视觉属性

| 维度 | 建议 |
|---|---|
| 气质 | 理性、克制、可靠、结构化 |
| 图形 | 连接、层级、节点、路径 |
| 字体 | 清晰的现代无衬线字体；中文与拉丁字母协调 |
| 色彩 | 深色中性色为基础，可选低饱和青绿或青铜色作为辅助 |
| 动效 | 节点连接、路径建立、状态确认；避免装饰性粒子特效 |

以上是设计方向，不是已完成的 Logo、字体或配色资产。正式视觉系统应另行形成设计规范和可交付素材。

---

## 6. 与 LIMU（櫔木）的品牌关系

JIANMU 与 LIMU 是两个独立产品品牌，不设定为同一产品的子模块，也不共享技术实现前提。

| 品牌 | 领域 | 核心问题 |
|---|---|---|
| LIMU（櫔木） | Agent Memory Engineering | Agent 的记忆如何可靠保存、管理、检索和使用 |
| JIANMU（建木） | Agent Behavior Engineering & Assurance | Agent 的行为如何规范、约束、验证和审计 |

两者可在未来形成 Agent Engineering Assurance 方向的联合解决方案。集成应通过明确、稳定的接口或协议实现，不得形成不必要的仓库、Runtime 或 Provider 耦合。

---

## 7. 技术标识与迁移约束

品牌确定不等于技术重命名授权。除非另行评审并批准，以下标识保持不变：

- GitHub 仓库名：`agent-behavior-engineering`；
- Rust Workspace / Crate：现有 `abe-*`；
- CLI 命令：`abe`；
- API 路径、Schema、环境变量、配置键和序列化字段；
- ADR、Audit、Issue、PR、Commit、Release 等历史标识；
- 文档编号中的 `ABE-*`；
- 现有包名、制品名和兼容性承诺。

后续如需更名，应先完成引用盘点、兼容策略、迁移顺序、升级与回滚方案、文档和 CI 影响分析，再通过独立 ADR / 迁移计划执行。不得通过全仓库无差别字符串替换完成品牌迁移。

---

## 8. 法律与命名风险

以下项目均为待核查事项：

1. 中国及目标市场的「建木」「JIANMU」文字、图形及近似商标；
2. 软件、SaaS、开发工具及相关服务类别的商标覆盖；
3. `jianmu` 相关域名和社交账号；
4. GitHub 组织、仓库和包名冲突；
5. PyPI、crates.io、npm、Docker Hub 等软件分发命名冲突；
6. 既有商业主体、产品及开源项目的名称近似风险；
7. 品牌文字、字体、图形和典籍引用的使用权边界。

本文件不构成法律意见，也不表示已完成商标注册、域名购买或平台名称保留。对外正式商业发布前应完成专业检索和必要的法律审查。

---

## 9. 品牌落地阶段

| 阶段 | 工作内容 | 退出条件 |
|---|---|---|
| B0 — Brand Foundation | 确认名称、定位、品牌语言和技术边界 | 本文获确认 |
| B1 — Repository Presentation | README、文档首页和仓库介绍采用双层品牌表达 | 不破坏技术标识，文档审查通过 |
| B2 — Visual Identity | Logo、色彩、字体、图标和社交预览 | 形成可复用视觉资产 |
| B3 — Namespace Clearance | 商标、域名、GitHub、包管理器检索 | 风险评估与命名决策记录完成 |
| B4 — Controlled Migration | 依据盘点结果逐步更新网站、文档、示例和对外材料 | 兼容性、链接和 CI 检查通过 |

本次 R1.0 只定义品牌基础，并进行有限的仓库呈现更新；不代表 B2–B4 已完成。

---

## 10. 变更记录

| 版本 | 日期 | 变更 |
|---|---|---|
| R1.0 | 2026-12-17 | 首版：确认 JIANMU（建木）产品品牌、典籍来源、定位、品牌语言、视觉方向、与 LIMU 的关系及技术迁移边界 |
