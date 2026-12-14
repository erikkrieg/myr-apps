# Checking dependencies

Run `cargo deny --locked --all-features check advisories` and
`cargo tree --workspace --locked --all-features -i serde_json -e features`.
Check the lockfile and fresh dependency resolution. Files reads bookmark
state into typed data, Todo reads tasks and Paint reads a document including
a palette and pixels. Keep their direct JSON requirements at 1.0.157 or later
and exercise old and new files after any update.

Paint limits the input to 16 MiB before decoding. Files' preview limit applies
to previewed data only. Bookmark and task files are local state and can be
read in full. Use synthetic inputs in tests and keep private documents out of
reports. Retest preservation after malformed data, failed saves and reopen.
