#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

export CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
export GIT_TERMINAL_PROMPT=0

apps=(apps/*/Cargo.toml)
workspaces=("${apps[@]}" crates/Cargo.toml)

rustc -vV
cargo -V

case "${1:-}" in
  rust)
    nix eval --offline --file tools/check-locks.nix
    rumdl check --no-config --no-cache --enable MD051,MD052,MD057 .
    for manifest in "${workspaces[@]}"; do
      cargo fmt --manifest-path "$manifest" --all --check
      cargo clippy --manifest-path "$manifest" --workspace --locked --all-targets --all-features -- -D warnings
      # Exercise graphical sessions even when the runner has no terminal.
      env -u NO_COLOR -u STY -u TMUX TERM=xterm-256color MYR_KITTY=1 \
        cargo test --manifest-path "$manifest" --workspace --locked --all-features --no-fail-fast
    done
    ;;
  terminal)
    for manifest in "${apps[@]}"; do
      cargo build --manifest-path "$manifest" --locked --bins
      cargo build --manifest-path "$manifest" --locked --bins --all-features
    done
    if [[ "$(uname -s)" == Darwin ]]; then
      /usr/sbin/sysctl hw.ncpu hw.memsize hw.pagesize || true
      cargo test --manifest-path crates/Cargo.toml --locked -p myr-app-picture --lib --no-run
      for variant in baseline small one nano compact prime baseline; do
        echo "PROFILE $variant"
        result=0
        PICTURE_TEST="$variant" cargo test --manifest-path crates/Cargo.toml --locked -p myr-app-picture --lib sandbox::process_tests:: -- --nocapture || result=$?
        echo "PROFILE status $result"
      done
      exit "$result"
    fi
    ;;
  stable)
    for manifest in "${workspaces[@]}"; do
      cargo test --manifest-path "$manifest" --locked --workspace --all-features --no-fail-fast
    done
    ;;
  advisories)
    for manifest in "${workspaces[@]}"; do
      cargo deny --manifest-path "$manifest" --config deny.toml --locked --all-features check advisories
    done
    ;;
  *)
    echo "Usage: bash tools/ci.sh {rust|terminal|stable|advisories}" >&2
    exit 2
    ;;
esac
