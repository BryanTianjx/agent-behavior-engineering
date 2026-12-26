#!/usr/bin/env bash
# ABE WSL2 environment bootstrap and verification.
# Uses repository toolchain/lock manifests as the single source of truth.
# Does not modify Git state, source files, CI configuration, or global shell profiles.

set -Eeuo pipefail
IFS=$'\n\t'

SCRIPT_VERSION="1.0.0"
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd -P)"
RUST_TOOLCHAIN_FILE="$REPO_ROOT/rust-toolchain.toml"
TOOL_INSTALLER="$REPO_ROOT/tools/scripts/install-tool.sh"
TOOL_VERIFIER="$REPO_ROOT/tools/scripts/verify-tool.sh"

MODE="install" # install | check
SKIP_APT=0
SKIP_RUST=0
SKIP_FORMAL=0
ALLOW_NON_WSL=0
RUN_CARGO_CHECK=0

PASS_COUNT=0
WARN_COUNT=0
FAIL_COUNT=0

log()  { printf '[INFO] %s\n' "$*"; }
ok()   { PASS_COUNT=$((PASS_COUNT + 1)); printf '[PASS] %s\n' "$*"; }
warn() { WARN_COUNT=$((WARN_COUNT + 1)); printf '[WARN] %s\n' "$*" >&2; }
fail() { FAIL_COUNT=$((FAIL_COUNT + 1)); printf '[FAIL] %s\n' "$*" >&2; }
die()  { printf '[FATAL] %s\n' "$*" >&2; exit 2; }

usage() {
  cat <<USAGE
ABE WSL2 Bootstrap v${SCRIPT_VERSION}

Usage: $(basename "$0") [options]

Options:
  --check-only       Verify the environment; do not install or change packages.
  --skip-apt         Do not install Ubuntu APT packages.
  --skip-rust        Do not install/update the repository Rust toolchain.
  --skip-formal      Do not attempt TLA+ installation or formal-tool checks.
  --cargo-check      Also run cargo metadata and cargo check --workspace --locked.
  --allow-non-wsl    Permit execution outside WSL2 (for controlled testing only).
  -h, --help         Show this help.

Default mode installs missing system packages, the exact Rust toolchain declared
by rust-toolchain.toml, and TLA+ through the repository's checksum-verifying
installer. Alloy remains blocked while its lock manifest has no checksum.

The script never installs OpenGEODE: it is not currently integrated as an
external runtime dependency in this repository.
USAGE
}

while (($#)); do
  case "$1" in
    --check-only) MODE="check"; shift ;;
    --skip-apt) SKIP_APT=1; shift ;;
    --skip-rust) SKIP_RUST=1; shift ;;
    --skip-formal) SKIP_FORMAL=1; shift ;;
    --cargo-check) RUN_CARGO_CHECK=1; shift ;;
    --allow-non-wsl) ALLOW_NON_WSL=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) die "Unknown option: $1 (use --help)" ;;
  esac
done

require_repo_files() {
  [[ -f "$RUST_TOOLCHAIN_FILE" ]] || die "Missing rust-toolchain.toml at repository root"
  [[ -x "$TOOL_INSTALLER" || -f "$TOOL_INSTALLER" ]] || die "Missing tools/scripts/install-tool.sh"
  [[ -x "$TOOL_VERIFIER" || -f "$TOOL_VERIFIER" ]] || die "Missing tools/scripts/verify-tool.sh"
  [[ -f "$REPO_ROOT/tools/tla/tool.lock.json" ]] || die "Missing TLA+ tool.lock.json"
  [[ -f "$REPO_ROOT/tools/alloy/tool.lock.json" ]] || die "Missing Alloy tool.lock.json"
  if ((RUN_CARGO_CHECK)); then
    [[ -f "$REPO_ROOT/tools/scripts/abe-gate.sh" ]] || die "Missing tools/scripts/abe-gate.sh required for isolated Cargo checks"
  fi
}

check_wsl() {
  local kernel release
  kernel="$(uname -r 2>/dev/null || true)"
  release="$(cat /proc/sys/kernel/osrelease 2>/dev/null || true)"
  if [[ "$kernel $release" =~ [Mm]icrosoft|WSL ]]; then
    ok "WSL kernel detected: ${kernel}"
  elif ((ALLOW_NON_WSL)); then
    warn "Not running under WSL2; accepted because --allow-non-wsl was supplied"
  else
    fail "WSL2 kernel not detected (uname -r: ${kernel:-unknown}); use Ubuntu under WSL2"
  fi
}

check_linux_filesystem() {
  local fs_type repo_path
  repo_path="$(realpath "$REPO_ROOT")"
  if command -v findmnt >/dev/null 2>&1; then
    fs_type="$(findmnt -T "$repo_path" -n -o FSTYPE 2>/dev/null || true)"
  else
    fs_type="unknown"
  fi
  case "$fs_type" in
    ext2|ext3|ext4|xfs|btrfs)
      ok "Repository is on a Linux filesystem (${fs_type}): ${repo_path}" ;;
    9p|9p2000.L|drvfs|fuseblk|cifs|smb3)
      fail "Repository is on a Windows/network-mounted filesystem (${fs_type}): ${repo_path}; move it under ~/src" ;;
    *)
      warn "Could not positively identify a supported local Linux filesystem (type: ${fs_type:-unknown}; path: ${repo_path})" ;;
  esac
}

apt_packages=(
  build-essential pkg-config libssl-dev cmake ninja-build
  git curl wget ca-certificates gnupg unzip zip
  python3 python3-venv python3-pip
  openjdk-17-jre-headless graphviz
)

install_apt_dependencies() {
  ((SKIP_APT)) && { warn "APT installation skipped by option"; return; }
  if [[ "$MODE" == "check" ]]; then
    local missing=() p
    for p in "${apt_packages[@]}"; do
      dpkg-query -W -f='${Status}' "$p" 2>/dev/null | grep -q 'install ok installed' || missing+=("$p")
    done
    if (("${#missing[@]}" == 0)); then ok "APT engineering dependencies are installed";
    else fail "Missing APT packages: ${missing[*]} (run without --check-only)"; fi
    return
  fi
  command -v apt-get >/dev/null 2>&1 || { fail "apt-get is unavailable; expected Ubuntu/Debian"; return; }
  if [[ "$EUID" -eq 0 ]]; then
    apt-get update
    DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends "${apt_packages[@]}"
  elif command -v sudo >/dev/null 2>&1; then
    sudo apt-get update
    sudo env DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends "${apt_packages[@]}"
  else
    fail "APT dependencies are missing and sudo is unavailable"
    return
  fi
  ok "APT engineering dependencies installed"
}

read_rust_toolchain() {
  python3 - "$RUST_TOOLCHAIN_FILE" <<'PY'
import sys
try:
    import tomllib
except ModuleNotFoundError:
    print("ERROR: Python 3.11+ (tomllib) is required to read rust-toolchain.toml", file=sys.stderr)
    raise SystemExit(2)
with open(sys.argv[1], "rb") as f:
    data = tomllib.load(f)
t = data.get("toolchain", {})
channel = t.get("channel")
components = t.get("components", [])
profile = t.get("profile", "minimal")
if not isinstance(channel, str) or not channel.strip():
    raise SystemExit("ERROR: [toolchain].channel is missing")
if not isinstance(components, list) or not all(isinstance(x, str) for x in components):
    raise SystemExit("ERROR: [toolchain].components must be a string array")
print(channel)
print(",".join(components))
print(profile)
PY
}

install_rust_toolchain() {
  ((SKIP_RUST)) && { warn "Rust installation skipped by option"; return; }
  local parsed channel components profile
  if ! command -v python3 >/dev/null 2>&1; then fail "python3 is required to parse rust-toolchain.toml"; return; fi
  if ! parsed="$(read_rust_toolchain)"; then fail "Could not parse rust-toolchain.toml"; return; fi
  channel="$(sed -n '1p' <<<"$parsed")"
  components="$(sed -n '2p' <<<"$parsed")"
  profile="$(sed -n '3p' <<<"$parsed")"
  [[ -n "$channel" ]] || { fail "Rust toolchain channel is empty"; return; }

  if [[ "$MODE" == "install" ]] && ! command -v rustup >/dev/null 2>&1; then
    command -v curl >/dev/null 2>&1 || { fail "curl is required to install rustup"; return; }
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs -o /tmp/abe-rustup-init.sh || { fail "Could not download rustup installer"; return; }
    sh /tmp/abe-rustup-init.sh -y --profile "$profile" --default-toolchain none || { fail "rustup installation failed"; return; }
    rm -f /tmp/abe-rustup-init.sh
  fi
  export PATH="$HOME/.cargo/bin:$PATH"
  if ! command -v rustup >/dev/null 2>&1; then fail "rustup is missing (install mode required)"; return; fi

  if [[ "$MODE" == "install" ]]; then
    local -a args=(toolchain install "$channel" --profile "$profile")
    local component
    IFS=',' read -r -a component_list <<< "$components"
    for component in "${component_list[@]}"; do
      [[ -n "$component" ]] && args+=(--component "$component")
    done
    rustup "${args[@]}" || { fail "Could not install Rust toolchain ${channel}"; return; }
  fi

  # rustup displays the canonical host-qualified name (e.g. 1.98.1-x86_64-unknown-linux-gnu),
  # while rust-toolchain.toml normally declares the channel alias (e.g. 1.98.1).
  if rustup toolchain list | awk -v channel="$channel" '$1 == channel || index($1, channel "-") == 1 { found=1 } END { exit !found }'; then
    ok "Rust toolchain ${channel} is installed"
  else
    fail "Rust toolchain ${channel} is not installed"
    return
  fi

  local component
  IFS=',' read -r -a component_list <<< "$components"
  for component in "${component_list[@]}"; do
    [[ -n "$component" ]] || continue
    if [[ "$MODE" == "install" ]]; then
      rustup component add "$component" --toolchain "$channel" || { fail "Could not install Rust component ${component}"; continue; }
    fi
    if rustup component list --toolchain "$channel" --installed | grep -q "^${component}-"; then
      ok "Rust component ${component} is installed"
    else
      fail "Rust component ${component} is missing"
    fi
  done

  rustc +"${channel}" --version || fail "rustc cannot execute for ${channel}"
  cargo +"${channel}" --version || fail "cargo cannot execute for ${channel}"
}

check_java_graphviz() {
  if command -v java >/dev/null 2>&1; then
    local java_major
    java_major="$(java -version 2>&1 | awk -F '[".]' '/version/ { if ($2 == "1") print $3; else print $2; exit }')"
    if [[ "$java_major" =~ ^[0-9]+$ ]] && ((java_major >= 11)); then
      ok "Java ${java_major} available ($(command -v java))"
    else
      fail "Java 11+ is required; detected '${java_major:-unknown}'"
    fi
  else
    fail "Java runtime is missing"
  fi
  if command -v dot >/dev/null 2>&1; then
    dot -V 2>&1
    local tmp
    tmp="$(mktemp --suffix=.png)"
    if printf 'digraph ABE { A -> B; }\n' | dot -Tpng -o "$tmp" && [[ -s "$tmp" ]]; then
      ok "Graphviz can render a test graph ($(command -v dot))"
    else
      fail "Graphviz dot rendering smoke test failed"
    fi
    rm -f "$tmp"
  else
    fail "Graphviz 'dot' executable is missing"
  fi
}

check_formal_tools() {
  ((SKIP_FORMAL)) && { warn "Formal-tool checks skipped by option"; return; }
  if [[ "$MODE" == "install" ]]; then
    if ! bash "$TOOL_VERIFIER" tla >/dev/null 2>&1; then
      bash "$TOOL_INSTALLER" tla || { fail "TLA+ installation failed (see installer output)"; return; }
    fi
  fi
  bash "$TOOL_VERIFIER" tla || fail "TLA+ verification failed"

  # Alloy's manifest intentionally has a null checksum. Never install or run an
  # unverified JAR; surface the state explicitly instead of weakening the gate.
  local alloy_checksum
  alloy_checksum="$(python3 - "$REPO_ROOT/tools/alloy/tool.lock.json" <<'PY'
import json, sys
with open(sys.argv[1], encoding="utf-8") as f:
    d = json.load(f)
print(d.get("artifact", {}).get("checksum", {}).get("value") or "")
PY
)"
  if [[ -z "$alloy_checksum" ]]; then
    warn "Alloy $(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["version"])' "$REPO_ROOT/tools/alloy/tool.lock.json") is NOT installable as a verified tool: tool.lock.json has no checksum. No checksum bypass was attempted. Alloy-dependent verification remains UNKNOWN."
  else
    if [[ "$MODE" == "install" ]]; then
      bash "$TOOL_INSTALLER" alloy || fail "Alloy installer failed; inspect its checksum/provenance gate"
    fi
    bash "$TOOL_VERIFIER" alloy || fail "Alloy verification failed"
  fi
}

check_python_and_project() {
  if command -v python3 >/dev/null 2>&1; then
    python3 --version
    ok "Python 3 is available"
  else
    fail "python3 is missing"
  fi
  if command -v git >/dev/null 2>&1; then
    git -C "$REPO_ROOT" rev-parse --show-toplevel >/dev/null && ok "Git repository is readable"
  else
    fail "git is missing"
  fi
  if [[ -f "$REPO_ROOT/Cargo.toml" && -f "$REPO_ROOT/Cargo.lock" ]]; then
    ok "Cargo workspace manifest and lockfile are present"
  else
    fail "Cargo.toml or Cargo.lock is missing"
  fi
  if [[ -n "${CARGO_TARGET_DIR:-}" ]]; then
    local target_abs repo_abs target_fs
    repo_abs="$(realpath "$REPO_ROOT")"
    mkdir -p "$CARGO_TARGET_DIR" 2>/dev/null || true
    target_abs="$(realpath -m "$CARGO_TARGET_DIR")"
    case "$target_abs/" in
      "$repo_abs/"*) fail "CARGO_TARGET_DIR is inside this checkout: ${target_abs}; use tools/scripts/abe-gate.sh for isolated build output" ;;
      *)
        target_fs="$(findmnt -T "$target_abs" -n -o FSTYPE 2>/dev/null || echo unknown)"
        case "$target_fs" in 9p|drvfs|cifs|smb3) fail "CARGO_TARGET_DIR is on a mounted filesystem (${target_fs})" ;; *) ok "CARGO_TARGET_DIR is outside the checkout (${target_abs}; ${target_fs})" ;; esac
        ;;
    esac
  else
    warn "CARGO_TARGET_DIR is unset. Use tools/scripts/abe-gate.sh to allocate a dedicated per-task/worktree target directory; do not share target/ across worktrees."
  fi

  if ((RUN_CARGO_CHECK)); then
    export PATH="$HOME/.cargo/bin:$PATH"
    local channel
    channel="$(sed -n 's/^channel = "\([^"]*\)"/\1/p' "$RUST_TOOLCHAIN_FILE" | head -n1)"
    if [[ -n "$channel" ]] && command -v cargo >/dev/null 2>&1; then
      (cd "$REPO_ROOT" && cargo "+$channel" metadata --locked --no-deps --format-version 1 >/dev/null) && ok "cargo metadata --locked" || fail "cargo metadata failed"
      # Route compilation through the existing per-checkout/worktree target isolation gate.
      (cd "$REPO_ROOT" && tools/scripts/abe-gate.sh -- cargo check --workspace --locked) && ok "isolated cargo check --workspace --locked" || fail "isolated cargo check failed"
    else
      fail "Cannot run Cargo checks: pinned toolchain/cargo unavailable"
    fi
  fi
}

main() {
  require_repo_files
  log "ABE WSL2 Bootstrap v${SCRIPT_VERSION}"
  log "Repository: ${REPO_ROOT}"
  log "Mode: ${MODE}"
  check_wsl
  check_linux_filesystem
  install_apt_dependencies
  install_rust_toolchain
  check_java_graphviz
  check_formal_tools
  check_python_and_project

  printf '\nSummary: PASS=%d WARN=%d FAIL=%d\n' "$PASS_COUNT" "$WARN_COUNT" "$FAIL_COUNT"
  if ((FAIL_COUNT > 0)); then
    printf 'RESULT: FAIL (one or more required environment checks failed)\n' >&2
    exit 1
  fi
  if ((WARN_COUNT > 0)); then
    printf 'RESULT: PASS WITH WARNINGS (see Alloy checksum and optional environment notes above)\n'
  else
    printf 'RESULT: PASS\n'
  fi
}

main "$@"
