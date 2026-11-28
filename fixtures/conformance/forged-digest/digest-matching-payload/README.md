# `forged-digest` 的「声明摘要覆盖字节」— 正向对照载荷

`forged-digest` 演示的是**信封声明之后载荷被改写**：

- `evidence.json` 中 `ev-tool-1` 声明的 `integrity_digest` 是
  `60f61323ff2343b5709bda57ab90b12eff5385062547f6791d0cd1ce12a2e55c`，
  它覆盖的字节是：

  ```
  {"action":"dispatch_read_tool","result":"tampered"}
  ```

  （含结尾换行；sha256 实测值见
  `crates/abe-conformance/tests/negative_trajectories.rs::matching_payload_produces_no_forgery_diagnostic`）

- 而 `payload/tool-result.json` 已被改成
  `{"action":"dispatch_read_tool","result":"ok"}` —— 这是本 fixture 的伪造点。

本目录只改变**载荷来源**，不改变任何信封或事件：把「声明摘要真正覆盖的字节」交给同一份
数据，校验器**不得**报 `ABE-CONF-016`。目录结构刻意与 `payload_ref` 的相对路径保持一致
（`payload/<name>.json`），因此可以直接当作 CLI 的载荷根目录：

```bash
abe conformance \
  --contract examples/tool-agent/generated/tool-agent.contract.json \
  --events   fixtures/conformance/forged-digest/events.json \
  --evidence fixtures/conformance/forged-digest/evidence.json \
  --payload-root fixtures/conformance/forged-digest/digest-matching-payload
```

期望：`CONFORMANT`，无 `ABE-CONF-016`（对照 `--payload-root fixtures/conformance/forged-digest`
时的 `NON_CONFORMANT` + `ABE-CONF-016`）。
