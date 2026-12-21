# Run the project checks

Run the same [checks](../tools/ci.sh) as [GitHub Actions](../.github/workflows/checks.yml)
from the repository root. Choose one suite at a time. For a visual change,
also try the affected app with demo data from its [guide](../README.md#choose-an-app).

## Check a single Nix package

Run `nix build --no-link .#myrsweeper` to build the game and run its tests.
Each named package uses its own code and assets with the workspace manifests
and lockfile. Only Files and myread include the [shared syntax library](../crates/syntax).
`nix build --no-link` collects all six packages.

On macOS, the Nix builder refuses the sandbox that Files installs in its
image helper. The Files package runs the other tests in the builder. The
macOS `terminal` check runs the subprocess tests on the host. To run just
those tests in the development shell, use the following command.

```sh
cargo test --locked -p myr-files --bin myr-files preview::sandbox::process_tests::
```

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
