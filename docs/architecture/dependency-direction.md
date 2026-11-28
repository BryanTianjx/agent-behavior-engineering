# 依赖方向约束

依据 ABE-ENG-001 §5.1：

> 模块事件 / 接口使用稳定 DTO 或 Trait，不允许循环依赖。
> 依赖方向应通过 `cargo tree` 与架构测试约束。
> Domain / IR 不得依赖 API、Storage、具体 Backend 或第三方 CLI。
> 跨范式资产组织遵循稳定 DTO 或 Trait。

## 分层

依赖只能指向**同层或更低层**，绝不向上依赖。
同层依赖是合法的（ABE-ENG-001 §5.1 把 `abe-ir / abe-model / abe-contract / abe-evidence`
列为同一层 L2）。

| 层 | Crate | 允许依赖 |
| --- | --- | --- |
| L0 | `abe-core` | 无内部依赖（仅外部基础库） |
| L1 | `abe-domain`、`abe-diagnostics` | L0 |
| L2 | `abe-ir`、`abe-model`、`abe-contract`、`abe-evidence` | L0–L2 |
| L3 | `abe-schema`、`abe-validator`、`abe-transform` | L0–L3 |
| L4 | `abe-backend-msc` / `-sdl` / `-bpmn`、`abe-analysis-petri`、`abe-formal-tla` / `-alloy` | L0–L4 |
| L5 | `abe-compiler`、`abe-conformance`、`abe-project` | L0–L5 |
| L6 | `abe-storage` | L0–L6 |
| L7 | `abe-api`、`abe-cli` | L0–L7 |

## 验证方式

```bash
# 查看实际依赖树
cargo tree --workspace --prefix depth

# 单 crate 的直接依赖
cargo tree -p abe-ir --depth 1

# 领域层不得出现 API / Storage / Backend（注意排除 crate 自身那一行）
cargo tree -p abe-domain --depth 1 | grep -E 'abe-(api|storage|backend|formal|analysis)' && echo "VIOLATION" || echo "OK"
cargo tree -p abe-ir     --depth 1 | grep -E 'abe-(api|storage|backend|formal|analysis)' && echo "VIOLATION" || echo "OK"
```

**自动化约束**：上述规则由 `crates/abe-core/tests/architecture.rs` 强制执行，
覆盖「不得向上依赖」「无循环依赖」「领域层不得依赖高层」「crate 数量与职责声明」。
运行：

```bash
cargo test -p abe-core --test architecture
```

## 机器可读事实（门禁与视图同源）

分层表与「每个 crate 声明了哪些内部 path 依赖」这一事实只在**一处**用代码表达：
`abe_core::architecture`（`CRATE_LAYERS` + `ArchitectureFacts`）。

- 架构门禁测试 `crates/abe-core/tests/architecture.rs` 消费它做判定；
- 依赖视图 `abe visualize --view architecture,dependency` 消费它做投影
  （ABE-VIS-001 §9 Phase 1：「依赖视图复用 architecture 测试的机器可读依赖事实」）。

因此视图不可能与门禁结论漂移：新增 crate 若未登记分层，事实构造直接失败，
而不是让规则静默失效。事实摘要由 `ArchitectureFacts::digest()` 给出，
架构视图产物携带 `source_facts_digest` 以便回溯核对。

> 口径提醒：事实扫描包含 `[dev-dependencies]` 的内部 path 依赖，
> 与既有门禁口径一致；外部依赖与依赖种类（normal / dev / build）不在事实内。

## 插件边界

`abe-model` 定义两类插件契约：

- `ModelBackend` —— 产出**原生格式**的权威模型；
- `FormalVerifier` —— 产出形式化验证报告；
- `VisualizationBackend` —— 产出**派生视图**（ABE-ADR-011）。

三者都只依赖 `abe-ir` / `abe-core` / `abe-diagnostics`，
不反向依赖 Domain 语义，也不加载任意不可信动态代码
（ABE-ADR-005：不加载任意不可信动态代码）。
