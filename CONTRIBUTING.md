# Contributing to Myr apps

Pick one workflow from the [apps](README.md#choose-an-app) and make it easy to
reproduce. For questions, see [Support](SUPPORT.md). Follow the
[code of conduct](CODE_OF_CONDUCT.md) and keep
[security reports private](SECURITY.md).

## Choose the right repository

Keep sampling, files, data models, save decisions and app defaults here.
[Myr](https://github.com/erikkrieg/myr) owns reusable widgets, input, panes,
`.myr`, the CLI, language server and Neovim runtime. For example, preserving
marks across a filter belongs in the table. Deciding whether a bulk edit
may change the marked tasks belongs in Todo.

Use `myr::render`, `myr::chart` and `myr::graphics` for drawing in every
sample. Use `render::Surface` for in-memory previews.

Keep navigation consistent across examples. Use lowercase `h/l` to move
through the content, such as directories in [Files](apps/files/README.md)
or pages in [myread](apps/read/README.md). Use `n/N` for the next and previous
match or link, Enter to activate it and Shift+H/J/K/L to switch panes.
Esc cancels local input or closes a dialog before going back through visits.

If an app needs a framework change, describe the limitation with a small
fictional example. Review the reusable behavior in Myr first. Link related
public changes in the body of the app proposal. Use the public API through
the Git dependency. Avoid path overrides and imports from a sibling checkout.
Test the [Cargo and Nix locks together](docs/release-policy.md#update-the-myr-dependency)
when adopting a new revision.

## Run from the checkout

Enter `nix develop` at the repository root or use `direnv allow` with
[direnv](https://direnv.net/) and Nix flakes enabled. The shell provides
Rust and `just`. Run one Cargo command at a time with at most two jobs.

```sh
just list
just run myr-monitor --demo --no-config
just run myread README.md
```

## Check a change

1. In the development shell, lint the affected app, for example
   `(cd apps/todo && cargo clippy --locked --all-targets --all-features -- -D warnings)`.
2. Test the affected workspace, for example `(cd apps/todo && cargo test --locked)`.
   If the change is visual, try the demo from the [app guide](README.md#choose-an-app).
   See [project checks](docs/ci.md) for the full repository.
3. Use synthetic files and demo readings. For a save change, check failure
   and reopen as well as success. Leave live sampling, personal paths,
   documents, logs and recordings out of the submission.
4. Keep the manifest, lockfile, source, guide, sample layouts and screenshots
   together under `apps/<directory>/`. For a new app, add a `[workspace]`
   section, register its package name and directory in [the app list](tools/apps.json)
   for Nix and Just, and link the guide from the [index](README.md#choose-an-app).
5. Update the [changelog](CHANGELOG.md). Use a
   [squash title](docs/commits.md) such as `fix(todo): keep the draft after a failed save`.
   Describe impact, checks and gaps, compatibility, migration and rollback.
   Reference public issues in the body. Omit private identifiers throughout.

## Review and handoff

The repository owner decides app scope, resolves disagreements about where
changes belong and owns [release decisions](docs/release-policy.md). If
you step away, leave the last working step, remaining checks and open
questions on the change. The owner can invite a successor or close inactive
work. Credit prior contributions and recheck the current pins when resuming.
Silence does not transfer ownership or grant approval.

## Contributions and licensing

By submitting a contribution for inclusion, you offer it under both the
[MIT License](LICENSE-MIT) and [Apache License 2.0](LICENSE-APACHE),
so recipients can choose either. You keep your copyright. Submit only material
you have the right to share. Identify any third-party material, its source
and its license in your pull request and keep its attribution intact.
See [third-party notices](THIRD_PARTY.md).
