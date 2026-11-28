#!/usr/bin/env bash
# 按 `tool.lock.json` 可复现地安装一个外部工具产物（ABE-ENG-001 §4、§11）。
#
# 用法：tools/scripts/install-tool.sh <tool-dir-name>
#   例：tools/scripts/install-tool.sh tla
#
# 安装位置：tools/<tool>/artifacts/<artifact-name>（不入版本控制，见 .gitignore）
#
# 退出码：
#   0  已下载并通过校验
#   2  缺少下载工具（curl/wget）或网络不可用
#   3  产物校验值尚未锁定（下载后只打印摘要，不视为已安装）
#   4  校验失败（下载内容与登记值不一致）
#   5  登记清单缺失 / 不可解析
#
# 设计原则：**没有校验值就不算安装成功**。ABE 不得把「装了个未知文件」
# 当作「锁定了版本的工具」。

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
    exit 5
    ;;
esac

if [[ -z "$checksum_value" ]]; then
  mv "$target.part" "$target"
  echo "WARN: no checksum is pinned for $artifact_name — the download is NOT trusted." >&2
  echo "      observed ${checksum_alg:-sha256}: $actual" >&2
  echo "      record it in tools/$tool/tool.lock.json and re-run verify-tool.sh" >&2
  exit 3
fi

if [[ "$actual" != "$checksum_value" ]]; then
  echo "FAIL: ${checksum_alg} mismatch for $artifact_name" >&2
  echo "      expected $checksum_value" >&2
  echo "      actual   $actual" >&2
  rm -f "$target.part"
  exit 4
fi

mv "$target.part" "$target"
echo "OK: $artifact_name verified (${checksum_alg} $actual)"
