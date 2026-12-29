#!/usr/bin/env bash
# Verify that a registered external tool is installed and ready per `tool.lock.json` (ABE-ENG-001 §4, §11).
#
# Usage: tools/scripts/verify-tool.sh <tool-dir-name>
#   e.g. tools/scripts/verify-tool.sh tla
#
# Exit codes (fail-closed; does not conflate reasons into a single 0/1):
#   0  verified against the registered version
#   2  launcher not on PATH (or requirements not met)
#   3  artifact missing, or artifact checksum not yet pinned (reproducible install cannot be proven)
#   4  artifact checksum does not match the registered value
#   5  manifest missing / unparseable
#
# This script **does not** download or install anything; see install-tool.sh for installation.

set -euo pipefail

if [[ $# -ne 1 ]]; then
  echo "usage: $0 <tool-dir-name>" >&2
  exit 5
fi

tool="$1"
repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
tool_dir="$repo_root/tools/$tool"
lock="$tool_dir/tool.lock.json"

if [[ ! -f "$lock" ]]; then
  echo "FAIL: no lock manifest at tools/$tool/tool.lock.json" >&2
  exit 5
fi

# Read fields from the manifest (no jq dependency; uses the python3 standard library).
read_field() {
  python3 - "$lock" "$1" <<'PY'
import json, sys
path, expr = sys.argv[1], sys.argv[2]
with open(path, encoding="utf-8") as fh:
    data = json.load(fh)
value = data
for key in expr.split("."):
    if not isinstance(value, dict) or key not in value:
        print("")
        raise SystemExit(0)
    value = value[key]
print("" if value is None else value)
PY
}

tool_id="$(read_field tool_id)"
version="$(read_field version)"
launcher="$(read_field launcher)"
artifact_name="$(read_field artifact.name)"
checksum_alg="$(read_field artifact.checksum.algorithm)"
checksum_value="$(read_field artifact.checksum.value)"

if [[ -z "$tool_id" || -z "$version" || -z "$launcher" ]]; then
  echo "FAIL: tools/$tool/tool.lock.json is missing tool_id / version / launcher" >&2
  exit 5
fi

case "${version,,}" in
  ""|pinned|latest|todo|tbd|unknown|unregistered|n/a)
    echo "FAIL: $tool_id records placeholder version '$version' instead of a pinned version" >&2
    exit 5
    ;;
esac

echo "tool:     $tool_id"
echo "version:  $version (pinned in tools/$tool/tool.lock.json)"
echo "launcher: $launcher"

if ! command -v "$launcher" >/dev/null 2>&1; then
  echo "FAIL: launcher '$launcher' is not on PATH — $tool_id is unavailable on this machine;" >&2
  echo "      ABE must report UNKNOWN for any verification that needs it (never a pass)." >&2
  exit 2
fi
echo "launcher: found at $(command -v "$launcher")"

if [[ -z "$artifact_name" ]]; then
  echo "OK: $tool_id@$version launcher present (no artifact registered)"
  exit 0
fi

artifact="$tool_dir/artifacts/$artifact_name"
if [[ ! -f "$artifact" ]]; then
  echo "FAIL: artifact not installed at tools/$tool/artifacts/$artifact_name" >&2
  echo "      run tools/scripts/install-tool.sh $tool (requires network access)" >&2
  exit 3
fi

if [[ -z "$checksum_value" ]]; then
  echo "FAIL: no checksum is pinned for $artifact_name, so reproducibility cannot be proven" >&2
  echo "      observed $(printf '%s' "$artifact_name") digest:" >&2
  case "${checksum_alg:-sha256}" in
    sha1) sha1sum "$artifact" >&2 ;;
    *)    sha256sum "$artifact" >&2 ;;
  esac
  echo "      record it in tools/$tool/tool.lock.json before treating the tool as installed" >&2
  exit 3
fi

actual=""
case "$checksum_alg" in
  sha1)   actual="$(sha1sum   "$artifact" | awk '{print $1}')" ;;
  sha256) actual="$(sha256sum "$artifact" | awk '{print $1}')" ;;
  sha512) actual="$(sha512sum "$artifact" | awk '{print $1}')" ;;
  *)
    echo "FAIL: unsupported checksum algorithm '$checksum_alg'" >&2
    exit 5
    ;;
esac

if [[ "$actual" != "$checksum_value" ]]; then
  echo "FAIL: $artifact_name $checksum_alg mismatch" >&2
  echo "      expected $checksum_value" >&2
  echo "      actual   $actual" >&2
  exit 4
fi

echo "artifact: $artifact_name verified ($checksum_alg $actual)"
echo "OK: $tool_id@$version is installed and matches the pinned manifest"
