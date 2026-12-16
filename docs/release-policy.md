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

[Cargo.toml](../Cargo.toml) and [flake.nix](../flake.nix) track Myr's
`main` branch over HTTPS. The committed locks determine what you actually
test.

| File | What to check |
| --- | --- |
| [Cargo.lock](../Cargo.lock) | The commit after `#` in every Myr Git source. Cargo builds the apps against this revision. |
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

1. Record the working pair. Keep both locks and run the
   [synthetic terminal checks](testing.md) on all six apps. Try a temporary
   configuration and one interaction per app.
2. In a separate candidate, resolve Cargo and Nix to the same reviewed
   Myr commit. Regenerate both locks together. Verify the locked source
   hash against the fetched tree and compare toolchain files and Rust
   minimums. Compare full revisions even when the branch names match.
3. Check the candidate independently. Build all six apps with the locks
   intact and repeat the same configurations and interactions. Include
   [filter and focus](filter-focus.md) when input changes. Record both results
   in the review. See [CI checks](ci.md).
4. Before claiming anonymous installation, repeat from an empty environment
   over HTTPS with no user Git configuration, credentials or SSH agent,
   no cached Cargo dependencies and no preloaded Nix inputs. Review
   [dependency checks](dependencies.md), [notices](../THIRD_PARTY.md),
   paths and images. Keep local state out of the source.

## Test migration and rollback

Retain the last working source, locks, settings and documents. Test the
new pair with fictional data. Try an [external layout](../examples/README.md),
change a setting, and check it after restart. Exercise save and reopen.
[Todo](../apps/todo/README.md#your-task-file) and [Paint](../apps/paint/README.md)
have separate version 1 file formats. Try an unknown version in a
disposable copy and verify rejection without overwriting the file.

If the candidate fails, preserve any new work separately. Restore the old
apps commit and both locks together. Rebuild and repeat the same interaction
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
