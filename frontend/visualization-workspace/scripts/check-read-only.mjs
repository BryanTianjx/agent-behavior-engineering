#!/usr/bin/env node
/**
 * 只读断言（ABE-VIS-02 判据 3；ABE-ADR-012 决策 3、7；ABE-ADR-011 决策 1）。
 *
 * 这是**可执行**的检查，而不是散文：在 CI 中运行 `npm run check:read-only`，
 * 任一条不满足即以非 0 退出。
 *
 * 检查项：
 *  1. 前端源码（src/**\/*.ts,tsx）中不存在写请求：无 `method: POST/PUT/PATCH/DELETE`、
 *     无 XMLHttpRequest / WebSocket / sendBeacon 等旁路写通道；
 *  2. 前端源码不出现 IR 写入模型（`CanonicalIrPackage` 等），只允许读取侧视图；
 *  3. 前端不存在本地持久化回灌（localStorage / sessionStorage / indexedDB）；
 *  4. 若已生成 bundle：契约版本必须匹配，`read_only.writes_back_to_ir` 必须为 false，
 *     且每个视图节点都带 `node_id`（决策 8 / 9）；
 *  5. README 中复述了 ADR-011 决策 1 与 VIS-001 §3.2（判据 3 的文档要求）。
 */

import { readFileSync, readdirSync, statSync, existsSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const workspaceDir = resolve(here, '..');
const srcDir = join(workspaceDir, 'src');
const readmePath = join(workspaceDir, 'README.md');
const publicBundle = join(workspaceDir, 'public', 'workspace-bundle.json');

const failures = [];
const notes = [];

/** 去掉块注释与行注释，避免「解释性文字」被当成违规代码。 */
function stripComments(source) {
  return source.replace(/\/\*[\s\S]*?\*\//g, '').replace(/(^|[^:])\/\/[^\n]*/g, '$1');
}

function walk(dir) {
  const out = [];
  for (const entry of readdirSync(dir)) {
    const full = join(dir, entry);
    const stat = statSync(full);
    if (stat.isDirectory()) out.push(...walk(full));
    else if (/\.(ts|tsx)$/.test(entry) && !/\.test\.ts$/.test(entry)) out.push(full);
  }
  return out;
}

// ---- 1/2/3：源码层写通道与 IR 写入模型 ----

const forbiddingPatterns = [
  {
    name: 'HTTP 写方法',
    pattern: /\bmethod\s*:\s*['"`]\s*(post|put|patch|delete)\s*['"`]/i,
  },
  { name: 'XMLHttpRequest', pattern: /\bnew\s+XMLHttpRequest\b/ },
  { name: 'WebSocket', pattern: /\bnew\s+WebSocket\b/ },
  { name: 'sendBeacon', pattern: /\bsendBeacon\s*\(/ },
  { name: 'IR 写入模型 CanonicalIrPackage', pattern: /\bCanonicalIrPackage\b/ },
  { name: 'IR 写入模型 IrPackage', pattern: /\bIrPackage\b/ },
  { name: '本地持久化 localStorage', pattern: /\blocalStorage\b/ },
  { name: '本地持久化 sessionStorage', pattern: /\bsessionStorage\b/ },
  { name: '本地持久化 indexedDB', pattern: /\bindexedDB\b/ },
  { name: '文件写入 writeFile', pattern: /\bwriteFile(?:Sync)?\s*\(/ },
];

const sourceFiles = walk(srcDir);
if (sourceFiles.length < 6) {
  failures.push(`只扫描到 ${sourceFiles.length} 个源码文件，扫描范围异常（拒绝静默通过）`);
}

let fetchCalls = 0;
for (const file of sourceFiles) {
  const code = stripComments(readFileSync(file, 'utf8'));
  const where = relative(workspaceDir, file);
  for (const { name, pattern } of forbiddingPatterns) {
    if (pattern.test(code)) failures.push(`${where}: 命中禁止项「${name}」`);
  }
  for (const match of code.matchAll(/\bfetch\s*\(/g)) {
    fetchCalls += 1;
    notes.push(`${where}: fetch #${fetchCalls}（必须是无 method 的 GET）`);
  }
  // 唯一的网络数据获取必须是「读取静态 bundle」：fetch 不得携带 method 选项
  const fetchOptionBlocks = [...code.matchAll(/\bfetch\s*\([^)]*\)/g)].map((m) => m[0]);
  for (const block of fetchOptionBlocks) {
    if (/\bmethod\s*:/i.test(block)) {
      failures.push(`${where}: fetch 携带 method 选项，只读工作台不得发写请求`);
    }
  }
}

if (fetchCalls === 0) {
  notes.push('源码中未出现 fetch：数据获取路径需人工确认（不视为通过/失败）');
}

// ---- 4：已生成 bundle 的契约检查 ----

if (existsSync(publicBundle)) {
  const bundle = JSON.parse(readFileSync(publicBundle, 'utf8'));
  if (bundle.bundle_schema_version !== 'abe-workspace-bundle/v0.1') {
    failures.push(
      `bundle.bundle_schema_version = ${JSON.stringify(bundle.bundle_schema_version)}，应为 abe-workspace-bundle/v0.1`,
    );
  }
  if (!bundle.read_only || bundle.read_only.writes_back_to_ir !== false) {
    failures.push('bundle.read_only.writes_back_to_ir 必须为 false');
  }
  if (!Array.isArray(bundle.models) || bundle.models.length === 0) {
    failures.push('bundle 不含模型');
  } else {
    let nodes = 0;
    for (const model of bundle.models) {
      for (const view of model.views) {
        for (const node of view.artifact.nodes) {
          nodes += 1;
          if (typeof node.node_id !== 'string' || node.node_id.length === 0) {
            failures.push(`${model.model_id}/${view.view}: 节点缺少 node_id`);
          }
        }
      }
    }
    notes.push(`bundle: ${bundle.models.length} 模型 / ${nodes} 节点，契约与锚点检查通过`);
  }
} else {
  notes.push('public/workspace-bundle.json 不存在（未运行 npm run data），跳过 bundle 契约检查');
}

// ---- 5：文档复述 ----

if (!existsSync(readmePath)) {
  failures.push('缺少 README.md：只读约束必须在文档中复述（判据 3）');
} else {
  const readme = readFileSync(readmePath, 'utf8');
  for (const needle of ['ABE-ADR-011 决策 1', 'ABE-VIS-001 §3.2', 'abe-workspace-bundle/v0.1']) {
    if (!readme.includes(needle)) failures.push(`README.md 未复述 \`${needle}\``);
  }
}

// ---- 结果 ----

for (const note of notes) console.log(`  · ${note}`);
if (failures.length > 0) {
  console.error('\n只读断言失败：');
  for (const failure of failures) console.error(`  ✗ ${failure}`);
  process.exit(1);
}
console.log(
  `\n只读断言通过：${sourceFiles.length} 个源码文件无写通道、无 IR 写入模型、无本地持久化，` +
    `bundle 契约与文档复述齐备。`,
);
