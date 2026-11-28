# OpenGEODE — 尚未接入（无版本声明）

`crates/abe-backend-sdl` 在 R1.0 是**纯 Rust 的 SDL 子集** Adapter：
`execution_mode = "in_process"`，不调用任何外部进程，也不解析 OpenGEODE 的
内部 AST（ABE-ENG-001 §4、§5：不把工具内部 AST 泄漏到 Domain 层）。

因此本目录当前**没有** `tool.lock.json`，`BackendDescriptor` 也不再声明一个
未经登记的 `external_tool_version`（此前是字面量 `"pinned"`，属于虚假元数据）。

## 接入前置条件（未来工作）

在真正调用 OpenGEODE 之前，必须先完成：

1. 新增 `tools/opengeode/tool.lock.json`，字段遵循 `abe.toolpin/v1`
   （见 `tools/tla/tool.lock.json` 作为范例），记录**可核验的**版本号、
   产物下载地址与校验值；
2. `tools/scripts/install-tool.sh opengeode` + `verify-tool.sh opengeode` 可复现安装；
3. `abe-backend-sdl` 改为 `execution_mode = "restricted_subprocess"`，
   并按 ABE-ENG-001 §11 施加超时 / 内存 / 网络限制；
4. 在 `BackendDescriptor.external_tool_version` 中返回登记值（而非字面量）。

在这些条件满足前，SDL Backend 的能力声明必须保持为「无外部工具」。
