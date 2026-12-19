#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

export CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 PYTHONDONTWRITEBYTECODE=1
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
export GIT_TERMINAL_PROMPT=0
unset PYTHONOPTIMIZE

rustc -vV
cargo -V

case "${1:-}" in
  rust)
    python3 -I -B tools/check_dependencies.py
    python3 -B -m unittest discover -s tools -p 'test_*.py'
    cargo fmt --all --check
    cargo clippy --workspace --locked --all-targets --all-features -- -D warnings
    # Exercise graphical sessions even when the runner has no terminal.
    env -u NO_COLOR -u STY -u TMUX TERM=xterm-256color MYR_KITTY=1 \
      cargo test --workspace --locked --all-features --no-fail-fast
    python3 -I -B tools/check_docs.py --rust
    ;;
  terminal)
    cargo build --locked --workspace --bins
    cargo build --locked --workspace --bins --all-features
    ;;
  pair)
    revision=$(python3 -I -B tools/check_pair.py --print-revision)
    work=$(mktemp -d)
    trap 'rm -rf -- "$work"' EXIT
    git clone --single-branch --branch main --no-tags --no-checkout \
      https://github.com/erikkrieg/myr.git "$work/myr"
    git -C "$work/myr" checkout --quiet --detach "$revision"
    python3 -I -B tools/check_pair.py --source "$work/myr"
    cargo check --locked --workspace --all-features
    ;;
  stable)
    cargo test --locked --workspace --all-features --no-fail-fast
    ;;
  advisories)
    python3 -I -B tools/check_dependencies.py
    cargo deny --locked --all-features check advisories
    ;;
  *)
    echo "Usage: bash tools/ci.sh {rust|terminal|pair|stable|advisories}" >&2
    exit 2
    ;;
esac
