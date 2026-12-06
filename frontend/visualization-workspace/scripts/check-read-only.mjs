#!/usr/bin/env node
/**
 * Read-only assertions (ABE-VIS-02 Criterion 3; ABE-ADR-012 Decision 3, 7; ABE-ADR-011 Decision 1).
 *
 * This is an **executable** check, not just prose: run `npm run check:read-only` in CI;
 * any unmet condition causes a non-zero exit.
 *
 * Checks:
 *  1. No write requests in frontend source (src/**\/*.ts,tsx): no `method: POST/PUT/PATCH/DELETE`,
 *     no side-channel writes via XMLHttpRequest / WebSocket / sendBeacon, etc.;
 *  2. No IR write models (`CanonicalIrPackage`, etc.) in frontend source; only read-side views are allowed;
 *  3. No local persistence write-back in the frontend (localStorage / sessionStorage / indexedDB);
 *  4. If a bundle has been generated: the contract version must match, `read_only.writes_back_to_ir` must be false,
 *     and every view node carries a `node_id` (Decision 8 / 9);
 *  5. The README restates ADR-011 Decision 1 and VIS-001 §3.2 (the documentation requirement of Criterion 3).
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

/** Strip block and line comments so that "explanatory text" is not treated as offending code. */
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

// ---- 1/2/3: source-level write channels and IR write models ----

const forbiddingPatterns = [
  {
    name: 'HTTP write method',
    pattern: /\bmethod\s*:\s*['"`]\s*(post|put|patch|delete)\s*['"`]/i,
  },
  { name: 'XMLHttpRequest', pattern: /\bnew\s+XMLHttpRequest\b/ },
  { name: 'WebSocket', pattern: /\bnew\s+WebSocket\b/ },
  { name: 'sendBeacon', pattern: /\bsendBeacon\s*\(/ },
  { name: 'IR write model CanonicalIrPackage', pattern: /\bCanonicalIrPackage\b/ },
  { name: 'IR write model IrPackage', pattern: /\bIrPackage\b/ },
  { name: 'Local persistence localStorage', pattern: /\blocalStorage\b/ },
  { name: 'Local persistence sessionStorage', pattern: /\bsessionStorage\b/ },
  { name: 'Local persistence indexedDB', pattern: /\bindexedDB\b/ },
  { name: 'File write writeFile', pattern: /\bwriteFile(?:Sync)?\s*\(/ },
];

const sourceFiles = walk(srcDir);
if (sourceFiles.length < 6) {
  failures.push(`Only ${sourceFiles.length} source files were scanned; scan scope is abnormal (refusing to silently pass)`);
}

let fetchCalls = 0;
for (const file of sourceFiles) {
  const code = stripComments(readFileSync(file, 'utf8'));
  const where = relative(workspaceDir, file);
  for (const { name, pattern } of forbiddingPatterns) {
    if (pattern.test(code)) failures.push(`${where}: matched forbidden item "${name}"`);
  }
  for (const match of code.matchAll(/\bfetch\s*\(/g)) {
    fetchCalls += 1;
    notes.push(`${where}: fetch #${fetchCalls} (must be a GET with no method)`);
  }
  // The only network data fetch must be "reading the static bundle": fetch must not carry a method option
  const fetchOptionBlocks = [...code.matchAll(/\bfetch\s*\([^)]*\)/g)].map((m) => m[0]);
  for (const block of fetchOptionBlocks) {
    if (/\bmethod\s*:/i.test(block)) {
      failures.push(`${where}: fetch carries a method option; a read-only workbench must not issue write requests`);
    }
  }
}

if (fetchCalls === 0) {
  notes.push('No fetch in source: the data-fetch path requires manual confirmation (not treated as pass/fail)');
}

// ---- 4: contract checks for a generated bundle ----

if (existsSync(publicBundle)) {
  const bundle = JSON.parse(readFileSync(publicBundle, 'utf8'));
  if (bundle.bundle_schema_version !== 'abe-workspace-bundle/v0.1') {
    failures.push(
      `bundle.bundle_schema_version = ${JSON.stringify(bundle.bundle_schema_version)}, expected abe-workspace-bundle/v0.1`,
    );
  }
  if (!bundle.read_only || bundle.read_only.writes_back_to_ir !== false) {
    failures.push('bundle.read_only.writes_back_to_ir must be false');
  }
  if (!Array.isArray(bundle.models) || bundle.models.length === 0) {
    failures.push('bundle contains no models');
  } else {
    let nodes = 0;
    for (const model of bundle.models) {
      for (const view of model.views) {
        for (const node of view.artifact.nodes) {
          nodes += 1;
          if (typeof node.node_id !== 'string' || node.node_id.length === 0) {
            failures.push(`${model.model_id}/${view.view}: node missing node_id`);
          }
        }
      }
    }
    notes.push(`bundle: ${bundle.models.length} models / ${nodes} nodes, contract and anchor checks passed`);
  }
} else {
  notes.push('public/workspace-bundle.json does not exist (npm run data was not run), skipping bundle contract checks');
}

// ---- 5: documentation restatement ----

if (!existsSync(readmePath)) {
  failures.push('README.md is missing: read-only constraints must be restated in documentation (Criterion 3)');
} else {
  const readme = readFileSync(readmePath, 'utf8');
  const requiredRestatements = [
    {
      label: 'ABE-ADR-011 Decision 1',
      needles: ['ABE-ADR-011 Decision 1', 'ABE-ADR-011 决策 1'],
    },
    {
      label: 'ABE-VIS-001 §3.2',
      needles: ['ABE-VIS-001 §3.2'],
    },
    {
      label: 'abe-workspace-bundle/v0.1',
      needles: ['abe-workspace-bundle/v0.1'],
    },
  ];
  for (const { label, needles } of requiredRestatements) {
    if (!needles.some((needle) => readme.includes(needle))) {
      failures.push(`README.md does not restate \`${label}\``);
    }
  }
}

// ---- Results ----

for (const note of notes) console.log(`  · ${note}`);
if (failures.length > 0) {
  console.error('\nRead-only assertions failed:');
  for (const failure of failures) console.error(`  ✗ ${failure}`);
  process.exit(1);
}
console.log(
  `\nRead-only assertions passed: ${sourceFiles.length} source files with no write channels, no IR write models, no local persistence,` +
    `bundle contract and documentation restatement are complete.`,
);
