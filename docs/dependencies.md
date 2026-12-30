# Checking dependencies

Enter `nix develop .#checks` and run the advisory scan against the
committed lockfiles. It needs network access to refresh the advisory database.
Inspect individual dependency paths from the app's workspace.

```sh
bash tools/ci.sh advisories
(cd apps/files && cargo tree --locked --all-features -i serde_json -e features)
```

Check each affected lockfile and fresh dependency resolution. Files reads bookmark
state into typed data, Todo reads tasks and Paint reads a document including
a palette and pixels. Keep their direct JSON requirements at 1.0.157 or later
and exercise old and new files after any update.

Paint limits the input to 16 MiB before decoding. Files' preview limit applies
to previewed data only. Bookmark and task files are local state and can be
read in full. Use synthetic inputs in tests and keep private documents out of
reports. Retest preservation after malformed data, failed saves and reopen.

## Shared syntax highlighting

Files and myread use [the same highlighter](../crates/syntax).
The [shared workspace](../crates/Cargo.toml) pins an upstream Syntect commit
that replaces [bincode](https://rustsec.org/advisories/RUSTSEC-2025-0141.html)
and [yaml-rust](https://rustsec.org/advisories/RUSTSEC-2024-0320.html).
Use a published release once it includes both replacements. Update the
lockfiles in `crates`, `apps/files` and `apps/read` together and run
`cargo test --locked --manifest-path crates/Cargo.toml -p myr-app-syntax`.

## Optional calendar dependency

The apps leave Myr's `period-picker` disabled. Keep the apps'
[advisory policy](../deny.toml) independent of the framework's exceptions.
After a dependency update, check that neither `myr-period` nor `chrono`
appears in the apps' runtime dependencies.

```sh
for manifest in apps/*/Cargo.toml; do
  tree=$(cargo tree --manifest-path "$manifest" --locked --no-default-features \
    -e normal --prefix none --color never) || exit 1
  if printf '%s\n' "$tree" | grep -E '^(myr-period|chrono) '; then exit 1; fi
done
```
