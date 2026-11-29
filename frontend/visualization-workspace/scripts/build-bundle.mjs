#!/usr/bin/env node
/**
 * Generate the read-only workbench bundle (ABE-ADR-012 Decision 3, 9).
 *
 * Data flow: Canonical IR (Rust) → `abe workspace bundle` → public/workspace-bundle.json.
 * This script **only calls read interfaces**: it does not write back to the IR or generate models.
 *
 * Usage:
 *   node scripts/build-bundle.mjs            # use the auto-detected abe binary
 *   ABE_BIN=/path/to/abe node scripts/build-bundle.mjs
 */

import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const workspaceDir = resolve(here, '..');
const repoRoot = resolve(workspaceDir, '..', '..');

/** Demo model set: three existing examples plus a second version of one package (input for version comparison). */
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
    'Cannot find the abe binary. First run `cargo build -p abe-cli` at the repository root, or specify the path with ABE_BIN.',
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
    console.error(`Missing model file: ${model}`);
    process.exit(1);
  }
  args.push('--model', absolute);
}
args.push('--out', out);

console.log(`$ ${abe} ${args.join(' ')}`);
const result = spawnSync(abe, args, { cwd: repoRoot, stdio: 'inherit' });
if (result.status !== 0) {
  console.error('Bundle generation failed; the workbench does not fabricate data.');
  process.exit(result.status ?? 1);
}
console.log(`Bundle written to ${out}`);
