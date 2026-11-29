#!/usr/bin/env node
/**
 * 生成只读工作台 bundle（ABE-ADR-012 决策 3、9）。
 *
 * 数据流：Canonical IR（Rust）→ `abe workspace bundle` → public/workspace-bundle.json。
 * 本脚本**只调用读接口**：不写回 IR、不生成模型。
 *
 * 用法：
 *   node scripts/build-bundle.mjs            # 使用自动探测到的 abe 二进制
 *   ABE_BIN=/path/to/abe node scripts/build-bundle.mjs
 */

import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const workspaceDir = resolve(here, '..');
const repoRoot = resolve(workspaceDir, '..', '..');

/** 演示用模型集合：三个既有示例 + 一个同包第二版本（版本比较的输入）。 */
const MODELS = [
  'examples/tool-agent/canonical-ir.json',
  'examples/durable-toolcall/canonical-ir.json',
  'examples/research-agent/canonical-ir.json',
  'frontend/visualization-workspace/fixtures/tool-agent-v2.canonical-ir.json',
];

function findAbeBinary() {
  const candidates = [
    process.env.ABE_BIN,
    process.env.CARGO_TARGET_DIR ? join(process.env.CARGO_TARGET_DIR, 'debug', 'abe') : undefined,
    join(repoRoot, 'target', 'debug', 'abe'),
  ].filter(Boolean);

  for (const candidate of candidates) {
    if (candidate && existsSync(candidate)) return candidate;
  }
  console.error(
    '找不到 abe 二进制。请先在仓库根目录执行 `cargo build -p abe-cli`，或用 ABE_BIN 指定路径。',
  );
  process.exit(1);
}

const abe = findAbeBinary();
const out = join(workspaceDir, 'public', 'workspace-bundle.json');
mkdirSync(dirname(out), { recursive: true });

const args = ['workspace', 'bundle'];
for (const model of MODELS) {
  const absolute = join(repoRoot, model);
  if (!existsSync(absolute)) {
    console.error(`缺少模型文件：${model}`);
    process.exit(1);
  }
  args.push('--model', absolute);
}
args.push('--out', out);

console.log(`$ ${abe} ${args.join(' ')}`);
const result = spawnSync(abe, args, { cwd: repoRoot, stdio: 'inherit' });
if (result.status !== 0) {
  console.error('bundle 生成失败；工作台不会伪造数据。');
  process.exit(result.status ?? 1);
}
console.log(`bundle 已写入 ${out}`);
