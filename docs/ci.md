# Reproduce project checks

<details>
<summary>Contents</summary>

- [Choose a suite](#choose-a-suite)
- [Compare the committed and proposed pairs](#compare-the-committed-and-proposed-pairs)
- [Investigate a failure](#investigate-a-failure)
- [Review an exact candidate privately](#review-an-exact-candidate-privately)

</details>

## Choose a suite

The [workflow](../.github/workflows/checks.yml) calls [the same script](../tools/ci.sh)
for pull requests to `main`, pushes to `main` and manual checks.
The two `terminal` jobs build the terminal binaries on Linux and Apple
silicon macOS. You can run the apps yourself from the [app guides](../README.md#choose-an-app).
The other jobs run on Ubuntu.

| Suite | What it checks |
| --- | --- |
| `terminal` | Build the six apps with default features and with all graphics features. |
| `rust` | Format, lint and run the Rust tests with all features on Rust 1.90. Check repository tools, Markdown links and standalone Rust snippets. |
| `stable` | Run all-feature workspace tests on current stable Rust. |
| `advisories` | Check the [exception deadline](dependencies.md) and the locked graph against RustSec. |
| `pair` | Verify the Myr revision and source, then type-check the apps against the committed locks. |
| `proposed` | Repeat the pair check with freshly resolved locks in a disposable checkout. |

For the app builds, run `bash tools/ci.sh terminal` from the repository
root with Rust and Git. For the stable job, use a separate Cargo target
directory when changing compilers.

```sh
rustup toolchain install stable --profile minimal --no-self-update
rustup run stable bash tools/ci.sh stable
```

For repository maintenance, the `checks` shell adds cargo-deny and the
Python interpreter used by the existing policy and documentation tools.
Run the suites one at a time in that shell.

```sh
nix develop .#checks --no-update-lock-file --no-write-lock-file
bash tools/ci.sh rust
bash tools/ci.sh advisories
bash tools/ci.sh pair
```

Builds alone do not establish [platform support](release-policy.md).

## Compare the committed and proposed pairs

The `pair` job checks the committed locks. It clones public Myr history,
verifies the locked commit, timestamp, revision count and Nix source hash
against the tracked bytes, and compares the toolchain and compiler minimums.
Both jobs need anonymous HTTPS access to the framework. Keep private
credentials out of pull request checks.

The independent `proposed` job starts with the committed app tree and refreshes
both locks in a new directory. CI stages just the proposed locks in the
copy and checks that the checks leave both its index and its files intact.
Run these steps outside the development shell.

```sh
set -eu
candidate="$(mktemp -d)/apps"
nix develop .#checks --no-update-lock-file --no-write-lock-file --command \
  python3 -B tools/propose_pair.py "$candidate"
git -C "$candidate" diff -- Cargo.lock flake.lock
(
  cd "$candidate"
  nix develop .#checks --no-update-lock-file --no-write-lock-file --command bash tools/ci.sh pair
)
```

Review both diffs, including transitive changes. To adopt the tested pair,
apply the two locks together to a clean branch and run the remaining suites.
Keep the original pair available for [rollback](release-policy.md).

## Investigate a failure

Start with the failing suite and compiler version. For a visual change,
try the affected app with demo data and inspect the screen. Keep logs
outside the checkout. CI uses disposable runners, two build jobs and two
Rust test threads. Superseded runs are canceled.

Checks use read-only repository access, immutable action revisions and
synthetic fixtures. The [title check](commits.md) reads its validator from
the base revision. Project tests run contributor code. Keep write tokens,
signing keys, deployment credentials and shared caches out of these jobs.
No job uploads captures, publishes artifacts or changes repository settings.

## Review an exact candidate privately

CI tests [the scanner](../tools/check_privacy.py) with fictional markers.
Use a full, isolated local repository containing only approved refs.
Pass every ref with its full object ID, including unpeeled annotated tags.
Use a separate directory of regular files for each extracted archive. Keep
a private UTF-8 file of literal terms, one per line, outside every input.

```sh
python3 -I -B tools/check_privacy.py --repo "$snapshot" \
  --ref "refs/heads/main=$approved_commit" \
  --rules "$private_rules" --artifact "$extracted_source"
```

Repeat `--ref` and `--artifact` as needed. Exit 1 means review hits.
Exit 2 means the scan was incomplete. Exit 0 covers only those literals.
Also review credentials, images, generated content and the hosting account.
If a credential is exposed, revoke it and verify replacement independently
of any history change. Record decisions privately without copying secrets.
