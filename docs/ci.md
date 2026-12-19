# Run the project checks

Run the same [checks](../tools/ci.sh) as [GitHub Actions](../.github/workflows/checks.yml)
from the repository root. Choose one suite at a time. For a visual change,
also try the affected app with demo data from its [guide](../README.md#choose-an-app).

## Build all six apps

With Rust and Git, run `bash tools/ci.sh terminal`. This builds the binaries
with default features and again with all graphics features. CI runs this
on Ubuntu and Apple silicon macOS. The other suites run on Ubuntu.

## Check a change

Use the checks shell for the pinned Rust toolchain and maintenance tools.

```sh
nix develop .#checks --no-update-lock-file --no-write-lock-file
```

Inside the shell, choose the command for your change.

| Command | What it checks |
| --- | --- |
| `bash tools/ci.sh rust` | Matching Myr revisions, local Markdown links, formatting, Clippy and the all-feature workspace tests. |
| `bash tools/ci.sh advisories` | The locked dependency graph against the current RustSec database using [cargo-deny](dependencies.md). |
| `bash tools/check-title.sh title 'fix(todo): preserve the draft'` | The [squash title](commits.md) proposed for a pull request. |

To check just the committed Myr revisions without fetching anything, run
`nix eval --offline --file tools/check-locks.nix`. It prints the shared
commit or fails if the pins disagree. CI uses the committed locks. Follow
[Update the Myr dependency](release-policy.md#update-the-myr-dependency)
when you want to try a newer revision.

## Check current stable Rust

Outside the pinned shell, use rustup with a separate target directory.

```sh
rustup toolchain install stable --profile minimal --no-self-update
CARGO_TARGET_DIR="$PWD/target/stable" rustup run stable bash tools/ci.sh stable
```

This runs the locked workspace tests with all features. See the
[release policy](release-policy.md) for the supported configurations.

CI runs on pull requests to `main`, pushes to `main` and manual requests.
The jobs use read-only repository access and check that the working tree
stays clean. Keep secrets, personal data and generated reports out of the
checkout.
