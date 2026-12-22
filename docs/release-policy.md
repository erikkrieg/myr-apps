# Myr apps releases and compatibility

Identify an app build by **two full revisions** — the apps source and the
Myr framework it resolves. The packages use `0.1.0` for development. The
initial release scope is source only, with no registry packages or demo
binary archives.

<details>
<summary>Table of contents</summary>

- [Choose a revision](#choose-a-revision)
- [Compatibility](#compatibility)
- [Update the Myr dependency](#update-the-myr-dependency)
- [Test migration and rollback](#test-migration-and-rollback)
- [Release decisions](#release-decisions)

</details>

## Choose a revision

Each [app](../apps) and the [shared libraries](../crates/Cargo.toml) track
Myr's `main` branch over HTTPS, as does [flake.nix](../flake.nix). Each
workspace resolves its own dependencies and pins the same Myr revision.

| File | What to check |
| --- | --- |
| `apps/*/Cargo.lock` and [crates/Cargo.lock](../crates/Cargo.lock) | The commit after `#` in every Myr Git source, for example in [Monitor](../apps/monitor/Cargo.lock). |
| [flake.lock](../flake.lock) | The `myr` input's locked `rev` and `narHash`. The development shell uses this input. |
| [rust-toolchain.toml](../rust-toolchain.toml) | The pinned compiler. Check it against the shell and every package's minimum. |

To reproduce a build, use the full apps commit and its original locks.
Run Cargo with `--locked`. If a signed release tag is available, verify its
target before using it. Resolving `main` again can select different code.
If an older pin is unavailable, preserve its locks and choose a retrievable
pair explicitly. Avoid global Git URL rewrites.

## Compatibility

- Initial testing covers Apple silicon macOS only (`aarch64-darwin` in Nix,
  `aarch64-apple-darwin` in Rust). The minimum is Rust 1.90. Other flake
  definitions do not establish support.
- Before 1.0, treat incompatible CLI, key, `.myr` or document changes as
  minor releases. Preserve existing behavior and accepted inputs in patches.
  Explain migrations in the [changelog](../CHANGELOG.md). Fixes target the
  current line. No backport schedule is promised.
- Use the [Myr](https://github.com/erikkrieg/myr) tools and Neovim runtime
  matching the locked framework revision. The server installs separately.
  Neovim's LSP setup and health checks require 0.11 or later. If using
  catalogs, re-export format 6 with the matching app. Optional Myr
  configuration recovery uses version 2 metadata. Neither format applies
  to task files or paintings.

## Update the Myr dependency

Start on a clean branch and keep the previous commit for rollback.
Try the affected [demo](../README.md#choose-an-app) before updating.
From the repository root in `nix develop .#checks`, refresh the Myr input
and use that exact revision for Cargo.

```sh
nix flake update myr --refresh
revision=$(jq -er '.nodes.myr.locked.rev' flake.lock)
for manifest in apps/*/Cargo.toml crates/Cargo.toml; do
  cargo update --manifest-path "$manifest" -p myr --precise "$revision" || exit 1
done
nix eval --offline --file tools/check-locks.nix
git diff -- apps/*/Cargo.lock crates/Cargo.lock flake.lock
```

Review the diffs, including transitive changes. Compare the printed revision
with the Myr commit you intended to adopt and check the compiler minimums.
Re-enter the checks shell with the new locks. Run the [project checks](ci.md)
and try the same demo before committing the locks together.

Before claiming anonymous installation, repeat from an empty environment
over HTTPS with no user Git configuration, credentials or SSH agent,
no cached Cargo dependencies and no preloaded Nix inputs. Review
[dependency checks](dependencies.md), [notices](../THIRD_PARTY.md),
paths and images. Keep local state out of the source.

## Test migration and rollback

Retain the last working source, locks, settings and documents. Test the
new pair with fictional data. Try an [external layout](../apps/files/README.md#try-a-layout),
change a setting, and check it after restart. Exercise save and reopen.
[Todo](../apps/todo/README.md#your-task-file) and [Paint](../apps/paint/README.md)
have separate version 1 file formats. Try an unknown version in a
disposable copy and verify rejection without overwriting the file.

If the candidate fails, preserve any new work separately. Restore the old
apps commit and its lockfiles together. Rebuild and repeat the same interaction
with the original compatible copies. Never edit a version number to force
a load. Unsaved Todo and Paint edits can be lost on exit.

## Release decisions

Only the repository owner can authorize a release. Review and testing
alone grant no permission to share it. Obtain separate owner approval for
each tag, upload, external communication, repository setting or visibility
change. Record the exact revision, files and destination for each decision.

Before any visibility change, review hosted content, permissions, required
checks and app access. Verify the [private reporting path](../SECURITY.md)
as an outside contributor.

Follow the [signed tag and independent verification rules](commits.md#release-tags).
Hold the release if the signer, commit or digests cannot be verified. Never move a published tag.
