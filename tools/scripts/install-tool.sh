#!/usr/bin/env bash
# Reproducibly install an external tool artifact per `tool.lock.json` (ABE-ENG-001 §4, §11).
#
# Usage: tools/scripts/install-tool.sh <tool-dir-name>
#   e.g. tools/scripts/install-tool.sh tla
#
# Install location: tools/<tool>/artifacts/<artifact-name> (not committed; see .gitignore)
#
# Exit codes:
#   0  downloaded and verified
#   2  no download tool (curl/wget) or network unavailable
#   3  artifact checksum not yet pinned (only prints a digest after download;
#      the partial download is removed and any pre-existing target is moved
#      out of the install directory; the tool is not treated as installed)
#   4  verification failed (downloaded content does not match the registered
#      value; no artifact is left in the install directory)
#   5  manifest missing / unparseable, or unsupported checksum algorithm (no
#      artifact is left in the install directory)
#
# Design principle: **no checksum means not installed**. ABE must not treat "installed an unknown file"
# as "a tool with a pinned version".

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

# Parse the manifest once so malformed JSON maps to the documented exit 5
# instead of leaking a Python traceback/exit 1 through read_field below.
if ! python3 - "$lock" <<'PY'
import json, sys
with open(sys.argv[1], encoding="utf-8") as fh:
    json.load(fh)
PY
then
  echo "FAIL: tools/$tool/tool.lock.json is not valid JSON" >&2
  exit 5
fi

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
artifact_name="$(read_field artifact.name)"
artifact_url="$(read_field artifact.url)"
checksum_alg="$(read_field artifact.checksum.algorithm)"
checksum_value="$(read_field artifact.checksum.value)"

if [[ -z "$artifact_name" || -z "$artifact_url" ]]; then
  echo "FAIL: tools/$tool/tool.lock.json registers no downloadable artifact" >&2
  exit 5
fi

artifacts_dir="$tool_dir/artifacts"
mkdir -p "$artifacts_dir"
target="$artifacts_dir/$artifact_name"

# Move a previously installed artifact out of the install directory.  A checksum
# failure means the lock no longer pins what is at `$target`, so the install
# directory must be empty: a caller that ignores the exit code, or only checks
# for file existence, must never run an unverified or stale JAR.  The old file
# is moved (not deleted) to a temp directory outside `artifacts/` so it stays
# recoverable, but it is never on the install path.
quarantine_artifact() {
  local target="$1" reason="$2" quarantine_dir
  [[ -e "$target" ]] || return 0
  if quarantine_dir="$(mktemp -d "${TMPDIR:-/tmp}/abe-unverified.XXXXXX" 2>/dev/null)"; then
    if mv -- "$target" "$quarantine_dir/" 2>/dev/null; then
      echo "NOTICE: moved pre-existing $target to $quarantine_dir/ ($reason; untrusted, not on the install path)" >&2
      return 0
    fi
  fi
  echo "WARN: could not quarantine $target; removing it from the install path" >&2
  rm -f -- "$target"
}

echo "installing $tool_id@$version"
echo "  from: $artifact_url"
echo "  to:   tools/$tool/artifacts/$artifact_name"

if command -v curl >/dev/null 2>&1; then
  curl --fail --silent --show-error --location --output "$target.part" "$artifact_url" || {
    echo "FAIL: download failed (network access required)" >&2
    rm -f "$target.part"
    exit 2
  }
elif command -v wget >/dev/null 2>&1; then
  wget --quiet --output-document="$target.part" "$artifact_url" || {
    echo "FAIL: download failed (network access required)" >&2
    rm -f "$target.part"
    exit 2
  }
else
  echo "FAIL: neither curl nor wget is available" >&2
  exit 2
fi

case "${checksum_alg:-sha256}" in
  sha1)   actual="$(sha1sum   "$target.part" | awk '{print $1}')" ;;
  sha256) actual="$(sha256sum "$target.part" | awk '{print $1}')" ;;
  sha512) actual="$(sha512sum "$target.part" | awk '{print $1}')" ;;
  *)
    echo "FAIL: unsupported checksum algorithm '${checksum_alg}'" >&2
    rm -f "$target.part"
    quarantine_artifact "$target" "unsupported checksum algorithm"
    exit 5
    ;;
esac

if [[ -z "$checksum_value" ]]; then
  # Fail closed: an unpinned checksum must never place the downloaded bytes in
  # the install directory, and must not leave a pre-existing artifact there
  # either, even though the caller may ignore the exit code.
  rm -f "$target.part"
  quarantine_artifact "$target" "no checksum is pinned"
  echo "WARN: no checksum is pinned for $artifact_name — the download is NOT trusted." >&2
  echo "      observed ${checksum_alg:-sha256}: $actual" >&2
  echo "      removed the unverified download and any pre-existing target;" >&2
  echo "      tools/$tool/artifacts/ contains no installed artifact" >&2
  echo "      record it in tools/$tool/tool.lock.json and re-run install-tool.sh" >&2
  exit 3
fi

if [[ "$actual" != "$checksum_value" ]]; then
  echo "FAIL: ${checksum_alg} mismatch for $artifact_name" >&2
  echo "      expected $checksum_value" >&2
  echo "      actual   $actual" >&2
  rm -f "$target.part"
  quarantine_artifact "$target" "checksum mismatch"
  exit 4
fi

mv "$target.part" "$target"
echo "OK: $artifact_name verified (${checksum_alg} $actual)"
