#!/usr/bin/env bash
set -euo pipefail

check() {
  jq -n --arg subject "$1" --arg commit "$2" '
    $subject
    | if $commit != "" then sub(" \\(#[1-9][0-9]*\\)$"; "") else . end
    | if test("[\\p{Cc}\\p{Cf}\\p{Zl}\\p{Zp}\\p{Cs}]") then
        "Use one visible line."
      elif test("\\b(?!(UTF|ISO|RFC|ANSI|ECMA|SHA|CVE|CWE|RUSTSEC)-)[A-Z][A-Z0-9]+-[0-9]+\\b") then
        "Omit private identifiers and put issue references in the body."
      elif length > 72 then
        "Keep the title within 72 characters."
      elif test("^(feat|fix|perf|refactor|docs|test|build|ci|chore|revert|style)(\\([a-z][a-z0-9]*(-[a-z0-9]+)*\\))?!?: \\S(.*\\S)?$") | not then
        "Use type(scope): summary or type: summary. See docs/commits.md."
      else empty end
    | error(if $commit == "" then . else "\($commit)  \(.)" end)
  '
}

case "${1:-}" in
  title) check "$2" "" ;;
  commit-msg) check "$(head -n 1 "$2")" main ;;
  audit)
    if [[ $(git rev-parse --is-shallow-repository) != false ]]; then
      echo "Fetch the complete history before auditing titles." >&2
      exit 1
    fi
    base=${2-origin/main}
    tip=$(git rev-parse --verify --end-of-options "${3-HEAD}^{commit}")
    # GitHub sends an all-zero base when the push creates the branch.
    if [[ $base == 0000000000000000000000000000000000000000 ]]; then
      range=$tip
    else
      base=$(git rev-parse --verify --end-of-options "$base^{commit}")
      range="$base..$tip"
    fi
    # %s folds whitespace, so read the first line of the original message.
    git log -z --format='%h%x00%B' "$range" -- |
      while IFS= read -r -d '' id && IFS= read -r -d '' message; do
        check "${message%%$'\n'*}" "$id"
      done
    ;;
  *) echo "Usage: bash tools/check-title.sh {title TEXT|commit-msg FILE|audit [BASE [TIP]]}" >&2; exit 2 ;;
esac
