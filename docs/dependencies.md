# Checking dependencies

Use `nix develop .#checks` for the maintenance tools. Run the local policy
check with Python 3.11 or newer before the advisory scan.

```sh
python3 -I -B tools/check_dependencies.py || exit 1
cargo deny --locked --all-features check advisories || exit 1
cargo tree --workspace --locked --all-features -i serde_json -e features
```

Check the lockfile and fresh dependency resolution. Files reads bookmark
state into typed data, Todo reads tasks and Paint reads a document including
a palette and pixels. Keep their direct JSON requirements at 1.0.157 or later
and exercise old and new files after any update.

Paint limits the input to 16 MiB before decoding. Files' preview limit applies
to previewed data only. Bookmark and task files are local state and can be
read in full. Use synthetic inputs in tests and keep private documents out of
reports. Retest preservation after malformed data, failed saves and reopen.

## Optional calendar dependency

The apps leave Myr's `period-picker` disabled. The framework's
[chrono maintenance exception](https://rustsec.org/advisories/RUSTSEC-2026-0543.html)
expires on 2027-02-01 UTC and never applies to this workspace. The local
check rejects that exception in `deny.toml` on either side of the deadline.
Run `python3 -B -m unittest discover -s tools -p test_dependencies.py` to test
both dates. Verify that neither `myr-period` nor `chrono` appears in the
apps' runtime dependencies.

```sh
tree=$(cargo tree --locked --workspace --no-default-features -e normal --prefix none --color never) || exit 1
if printf '%s\n' "$tree" | grep -E '^(myr-period|chrono) '; then exit 1; fi
```
