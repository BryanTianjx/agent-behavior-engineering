# TD-017 · Symlink Swap 竞态执行统计

**基线**：`a808e9caa16bd91263b484af10e6f89a95f4f92a`
**执行环境**：Windows 11 原生（25H2, build 26200.10251）
**执行命令**：
`cargo test -p abe-storage --test windows_reparse_boundaries -- --nocapture`
**结果**：`test result: ok. 10 passed; 0 failed; 0 ignored`
**原始输出**：`ABE-TD-016-017-reparse-windows.out`

---

## 1. 竞态用例清单

| 用例 | 场景 | 期望 | 本次实测 |
|------|------|------|---------|
| `td017_symlink_swap_race_write_never_escapes` | 文件符号链接被换入目标路径，写操作并发执行 | 外部文件字节不变 | **SKIP**（os error 1314，需 Developer Mode） |
| `td017_write_through_an_existing_symlink_is_refused` | 符号链接已存在时执行 write | 不得跟随外部链接，外部字节不变 | **SKIP**（同上） |
| `td017_remove_through_an_existing_symlink_spares_the_outside_file` | 符号链接已存在时执行 remove | 外部文件保持原值 | **SKIP**（同上） |
| `td017_rename_through_an_existing_symlink_spares_the_outside_file` | 符号链接已存在时执行 rename | 外部文件保持原值 | **SKIP**（同上） |
| `td017_project_directory_swap_race_never_escapes` | 项目目录被换成符号链接 | 不得越界读写 | **SKIP**（同上） |
| `td017_reparse_point_swap_race_write_never_escapes` | **junction** 被换入目标路径，写操作并发执行 | 外部文件字节不变 | **PASS** |

---

## 2. 实际执行的竞态用例

### 2.1 `td017_reparse_point_swap_race_write_never_escapes`

这是本次**唯一真实执行**的竞态用例。选用 junction（`mklink /J`）而非
符号链接的原因：`mklink /J` 不需要任何特权，且 junction **在 Windows 侧
可解析**——因此它开启的逃逸是真实的，负向断言不会是空转。

**执行机制**

- 一个线程反复在目标路径上交替放置「普通目录」与「指向外部目录的 junction」
- 主线程并发执行 200 次受限 store 写操作（`write_artifact`）
- 每次写入后检查外部目录是否出现载荷文件

**正向对照（关键）**

用例先证明**未受约束**的写入确实会逃逸：

```rust
// positive control: an unconfined write through the junction must succeed,
// otherwise the negative assertion below would be vacuous
let unconfined = std::fs::write(control_link.join("control.txt"), PAYLOAD);
assert!(unconfined.is_ok());
assert!(outside.join("control.txt").exists());
assert_eq!(read(outside/"control.txt"), PAYLOAD);
```

若没有这段对照，负向断言可能在「链接根本没生效」的情况下假通过。

**重复执行统计（4 次独立运行，均为 exit 0）**

| 运行 | iterations | accepted | refused | swaps | escaped | 结果 |
|------|-----------|----------|---------|-------|---------|------|
| run-1（归档 `reparse-windows.out`） | 200 | 200 | 0 | 11 | **false** | ok |
| run-2（归档 `reparse-windows-run2.out`） | 200 | 200 | 0 | 7 | **false** | ok |
| run-3（mutation M1） | 200 | 200 | 0 | — | **false** | ok |
| run-4（mutation M2 组合） | 200 | 200 | 0 | 3 | **false** | ok |

- `escaped == false` 在**所有**运行中成立
- 外部文件字节始终为 `TOP-SECRET-BYTES`，不等于 `PAYLOAD`
- 外部目录始终未出现 `escaped.txt`

### 2.2 重复性说明

计划 AC-3 要求「竞态用例可重复执行（≥100 次或使用可控同步点）」。
本用例每次运行执行 200 次写操作（≥100），并在 4 次独立运行中稳定复现
零逃逸。

**但必须登记的局限**：`swaps` 计数为 3–11，即**真实交换次数远低于写操作次数**。
原因：`mklink /J` 是进程启动，耗时约 50–200 ms，而写操作是微秒级。
因此大多数写操作发生在目标路径为「普通目录」的时段，竞态窗口被命中的
概率有限。

这意味着：

> 本用例证明了「在 3–11 次真实 junction 换入期间零逃逸」，
> 但**没有**证明「在数千次换入期间零逃逸」。

若要提高交换密度，需把 junction 创建改为**单进程内循环**（如同
one-way junction 走 WSL 的做法），但 junction 的创建必须经 `mklink /J`
进程，无法在单进程内完成。

---

## 3. Mutation 敏感性

| Mutation | 目标层 | 竞态用例结果 |
|----------|--------|-------------|
| `ABE_MUTATE_FOLLOW_SYMLINKS` | 目录 no-follow（根路径） | 仍通过（`accepted=200, refused=0`） |
| `ABE_MUTATE_FOLLOW_SYMLINKS_FILE` | 文件 no-follow | 仍通过 |
| `ABE_MUTATE_DISABLE_REPARSE_CHECK` | reparse 属性检查 | 仍通过 |
| `ABE_MUTATE_DISABLE_SYMLINK_REFUSAL` | 词法遍历层 | 仍通过 |
| 组合（四层全关） | 全部 | 仍通过（`accepted=200, refused=0`） |

**如实登记**：竞态用例对所有 mutation **均不敏感**。

组合 mutation 下写入仍被接受且零逃逸，说明当前实现的零逃逸由
**cap-primitives 的 reparse 拒绝 + 平台级约束**保证，而非本模块的词法层。
因此：

> 本用例当前的证据支撑「零逃逸」这一**事实**，
> 但**不支撑**「若某层防御被削弱则写入会逃逸」这一**因果结论**。

计划 AC-3 要求的「mutation 敏感性」：
- 对 **one-way junction 存储根用例**：**已达成** —— 关闭根路径的 no-follow
  防御或组合关闭四层，该用例**必须失败**（exit 101）。详见 `reparse-matrix.md` §4。
- 对 **路径分量用例与本竞态用例**：**未达成** —— 它们断言安全属性
  （被拒绝 + 外部字节不变），该属性在 mutation 下依然成立，因为拒绝
  **迁移到了另一层**而不是消失。

---

## 4. 结论

| 项 | 结论 |
|---|------|
| TD-017 是否可裁为 TESTED | **否**（部分覆盖） |
| 已覆盖 | Junction 换入竞态：200 次写操作 × 4 次运行，零逃逸，含正向对照 |
| 未覆盖 | 符号链接换入竞态（5 个用例，权限阻塞，**显式 SKIP**） |
| 已登记缺口 | 竞态用例对 M1 / M2 mutation 不敏感；真实交换次数偏低（3–11 次） |
| G4 Storage Safety | **不得裁定** |
