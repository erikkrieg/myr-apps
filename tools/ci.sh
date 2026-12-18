#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

export CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 PYTHONDONTWRITEBYTECODE=1
export MYR_TEST_PYTHON="$(command -v python3)"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
export GIT_TERMINAL_PROMPT=0
unset PYTHONOPTIMIZE
bin="$CARGO_TARGET_DIR/debug"

rustc -vV
cargo -V
python3 -V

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
    for package in myr-monitor myr-files myr-paint myr-todo myread myrsweeper; do
      cargo build --locked -p "$package" --bin "$package"
    done
    ;;
  terminal)
    cargo build --locked --workspace --bins
    python3 -B tools/capture_docs.py --binary-dir "$bin"
    python3 -B tools/filter_focus_check.py --binary-dir "$bin"
    python3 -B tools/check_terminal.py --binary-dir "$bin"
    cargo build --locked -p myrsweeper --features kitty
    python3 -B tools/sweeper_graphics_check.py --binary-dir "$bin"
    cargo build --locked -p myrsweeper --features voxel
    python3 -B tools/sweeper_voxel_check.py --binary-dir "$bin"
    ;;
  pair)
    revision=$(python3 -I -B tools/check_pair.py --print-revision)
    work=$(mktemp -d)
    trap 'rm -rf -- "$work"' EXIT
    git clone --single-branch --branch codex/kitty-graphics --no-tags --no-checkout \
      https://github.com/erikkrieg/myr.git "$work/myr"
    git -C "$work/myr" checkout --quiet --detach "$revision"
    python3 -I -B tools/check_pair.py --source "$work/myr"
    cargo build --locked --manifest-path "$work/myr/Cargo.toml" -p myr-language \
      --bin myr-config --target-dir "$work/target"
    cargo test --locked --workspace --no-fail-fast
    cargo build --locked --workspace --bins
    python3 -B tools/check_catalogs.py --binary-dir "$bin" --myr-config "$work/target/debug/myr-config"
    for driver in navigation read todo; do
      python3 -B "tools/${driver}_terminal_check.py" --binary-dir "$bin"
    done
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
