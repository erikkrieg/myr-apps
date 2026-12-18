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
for pull requests to `main`, pushes to `main` and manual checks. Use a clean,
trusted checkout with Git and Nix flakes. From the repository root, run one
suite at a time. Inside the development shell, use just the final
`bash tools/ci.sh …` part.

```sh
nix develop --no-update-lock-file --no-write-lock-file --command bash tools/ci.sh rust
nix develop --no-update-lock-file --no-write-lock-file --command bash tools/ci.sh terminal
nix develop --no-update-lock-file --no-write-lock-file --command bash tools/ci.sh advisories
nix develop --no-update-lock-file --no-write-lock-file --command bash tools/ci.sh pair
```

| Suite | What it exercises |
| --- | --- |
| `rust` | Rust 1.90 formatting, strict Clippy, all-feature workspace tests with simulated Kitty support, Python tests, Markdown links and standalone Rust snippets, then each of the six packages built individually. |
| `terminal` | All six apps with temporary data and configuration, documentation views, [filter drafts](filter-focus.md), [terminal journeys](testing.md) and the [Kitty tile and voxel builds](../apps/sweeper/README.md#optional-graphics). |
| `advisories` | The [exception deadline](dependencies.md) and a live RustSec database check with the locked dependency graph. |
| `pair` | Independent source verification, locked workspace tests, exported catalogs and navigation with each app. |
| `stable` | Locked workspace tests with current stable Rust, independently of the pinned shell. |

For the stable check, use a clean environment with rustup and Python 3.
Use a separate Cargo target directory when changing compilers.

```sh
rustup toolchain install stable --profile minimal --no-self-update
rustup run stable bash tools/ci.sh stable
```

The terminal suite runs on Ubuntu and Apple silicon macOS. The other jobs run on Ubuntu.
A job definition alone does not establish [platform support](release-policy.md).

## Compare the committed and proposed pairs

The `pair` job checks the committed locks. It clones public Myr history,
verifies the locked commit, timestamp, revision count and Nix source hash
against the tracked bytes, and compares the toolchain and compiler minimums.
It builds `myr-config` from that same commit to read the app catalogs. Both
jobs need anonymous HTTPS access to the framework. Do not supply private
credentials to a pull request.

The independent `proposed` job starts with the committed app tree and refreshes
both locks in a new directory. CI stages just the proposed locks in the
copy and checks that the tests leave both its index and its files intact.
Run these steps outside the development shell.

```sh
set -eu
candidate="$(mktemp -d)/apps"
nix develop --no-update-lock-file --no-write-lock-file --command \
  python3 -B tools/propose_pair.py "$candidate"
git -C "$candidate" diff -- Cargo.lock flake.lock
(
  cd "$candidate"
  nix develop --no-update-lock-file --no-write-lock-file --command bash tools/ci.sh pair
)
```

Review both diffs, including transitive changes. To adopt the tested pair,
apply the two locks together to a clean branch and run the remaining suites.
Keep the original pair available for [rollback](release-policy.md).

## Investigate a failure

Start with the failing suite, test name, compiler and executable digest.
See the [terminal guide](testing.md) to rerun one view. A changed terminal
image needs human inspection. Generate [screenshots](assets/README.md)
only on request and outside the checkout. Finish with a clean
`git status --porcelain`. CI uses disposable runners, two build jobs and
two Rust test threads. Jobs time out and superseded runs are canceled.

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
