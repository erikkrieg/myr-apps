#!/usr/bin/env bash
set -euo pipefail

checker="$(cd "$(dirname "$0")" && pwd)/check-title.sh"
repo=$(mktemp -d)
trap 'rm -rf "$repo"' EXIT
git init --quiet --bare "$repo"
cd "$repo"
tree=$(git mktree </dev/null)

commit() {
  git -c user.name=Test -c user.email=test@example.invalid commit-tree "$tree" "$@"
}

expect_failure() {
  local id output
  id=$(git rev-parse --short "$3")
  if output=$(bash "$checker" audit "$1" "$2" 2>&1) || [[ $output != *"$id"* ]]; then
    echo "Expected $1..$2 to fail on $id, got $output" >&2
    exit 1
  fi
}

old=$(commit -m 'Old invalid title')
good=$(commit -p "$old" -m 'fix: first change')
bad=$(commit -p "$old" -m 'WIP')
tip=$(commit -p "$bad" -m 'fix: last change')
merge=$(commit -p "$good" -p "$tip" -m 'feat: merge changes')

git update-ref refs/remotes/origin/main "$old"
git update-ref HEAD "$good"
bash "$checker" audit
bash "$checker" audit "$bad" "$tip"

expect_failure "$old" "$tip" "$bad"
expect_failure "$good" "$merge" "$bad"
expect_failure 0000000000000000000000000000000000000000 "$good" "$old"
