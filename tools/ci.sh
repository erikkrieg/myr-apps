#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

export CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
export GIT_TERMINAL_PROMPT=0

rustc -vV
cargo -V

case "${1:-}" in
  rust)
    nix eval --offline --file tools/check-locks.nix
    rumdl check --no-config --no-cache --enable MD051,MD052,MD057 .
    cargo fmt --all --check
    cargo clippy --workspace --locked --all-targets --all-features -- -D warnings
    # Exercise graphical sessions even when the runner has no terminal.
    env -u NO_COLOR -u STY -u TMUX TERM=xterm-256color MYR_KITTY=1 \
      cargo test --workspace --locked --all-features --no-fail-fast
    ;;
  terminal)
    cargo build --locked --workspace --bins
    cargo build --locked --workspace --bins --all-features
    if [[ "$(uname -s)" == Darwin ]]; then
      cargo test --locked -p myr-files --bin myr-files preview::sandbox::process_tests::
    fi
    ;;
  stable)
    cargo test --locked --workspace --all-features --no-fail-fast
    ;;
  advisories)
    cargo deny --locked --all-features check advisories
    ;;
  *)
    echo "Usage: bash tools/ci.sh {rust|terminal|stable|advisories}" >&2
    exit 2
    ;;
esac
