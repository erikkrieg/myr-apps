# Prepare a change for main

Squash each pull request into one coherent change on `main`. Use its title
as the subject, for example `fix(table): copy the focused row`. Temporary commits
such as `WIP` or `fixup!` are fine on topic branches. Every commit that
reaches `main` must pass, including parents introduced by a merge.

## Write the title

- Use `type: summary` or `type(scope): summary` with one space after the
  colon. Start the summary with an imperative verb.
- Choose `feat`, `fix`, `perf`, `refactor`, `docs`, `test`, `build`, `ci`,
  `chore`, `revert` or `style`. Reserve `style` for formatting.
- Start an optional scope with a lowercase ASCII letter. Use lowercase ASCII
  letters, digits and single hyphens between words.
- Mark a breaking change with `!` before the colon, as in
  `feat(input)!: replace the key map`. Explain how to migrate in the body.
- Keep the entire title to 72 Unicode code points on one visible line.
  Omit surrounding whitespace, control characters and invisible formatting.
  Only a landed subject may exclude a final PR number of the form `(#N)`
  and its preceding space from this limit.

The checker rejects `Add a shortcut` (missing type), `fix(UI): align rows`
(uppercase scope) and `Merge branch 'topic'` (generated merge title).

## Check and land

Use `nix develop .#checks` or a local installation of Bash, Git and jq to
check a proposed title or audit the commits you would add to `main`.
Run `git fetch origin main` first to update your local view of `origin/main`.

```sh
bash tools/check-title.sh title 'fix(table): copy the focused row'
bash tools/check-title.sh audit
```

The audit checks `origin/main..HEAD` in a complete clone. To replay a push,
run `bash tools/check-title.sh audit BASE TIP` with the old and new tips of
`main`. This includes commits introduced by a merge and skips commits that
were already on `main`.

The optional [commit-msg hook](../.githooks/commit-msg) checks local commits
on `main` and requires jq on your Git client's `PATH`.
Check `git config --show-origin --get core.hooksPath` and inspect
`.git/hooks` before enabling it. If no other hook policy is in use, opt in with
`git config --local core.hooksPath .githooks`. Use
`git config --local --unset core.hooksPath` to remove that local choice.
Hooks can be bypassed. Select squash merging only, require the proposed-title
check on `main`, and set the default squash subject to the pull request title.

Describe user impact, tests, migration and rollback in the PR. Put relevant
public issue links in the body. Keep private identifiers out of titles,
messages and examples. Ticket-shaped references such as an uppercase project
key followed by a hyphen and a number are rejected in titles. Use the body
for public issue links. Review the final squash title, attribution and trailers
before merging. The [workflow](../.github/workflows/titles.yml) has read-only
access. On pull requests, it uses the base revision's checker to validate
the proposed title. On pushes, it audits the new commits on `main`.

## Release tags

Tag a tested commit on `main` with a signed, annotated `vX.Y.Z` tag. Keep the
signing key outside the repository. Run `git verify-tag` against an
independently trusted key. Recheck the target commit and artifact digests
in a separate checkout. Invite a second reviewer when available. Never move a published tag. Withdraw a bad
release and publish a corrected version with a new tag.
