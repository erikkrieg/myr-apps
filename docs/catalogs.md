# Check settings and edit two apps together

All seven apps can check an override against the compiled defaults and the
same Rust decoders they use at startup. Run either configuration flag on its
own, without `--demo` or `--config`. Neither reads your shared preferences.

```sh
cargo run --locked --manifest-path apps/monitor/Cargo.toml -- \
  --check-config apps/monitor/examples/monitor.myr
```

Export a catalog for completions, constraints and hover explanations. Use
`--check-config` for any extra validation your application performs in Rust.

## Edit Monitor and Files settings together

With [Myr's Neovim runtime and language server](https://github.com/erikkrieg/myr/blob/main/docs/neovim.md)
installed, give each buffer its own app's completions. From the repository
root, export both catalogs into a new directory. Each app writes its compiled
defaults and exits before reading personal settings, files or metrics.

```sh
catalogs=$(mktemp -d) &&
  cargo run --locked --manifest-path apps/monitor/Cargo.toml -- \
    --export-catalog "$catalogs/monitor.json" &&
  cargo run --locked --manifest-path apps/files/Cargo.toml -- \
    --export-catalog "$catalogs/files.json"
```

In the same shell, create a session-only setup and open both examples.
The paths use the repository root as Neovim's working directory.

```sh
cat > "$catalogs/setup.lua" <<'LUA'
local root = vim.fn.getcwd() .. '/apps/'
local dir = vim.env.MYR_CATALOGS
require('myr').setup({
  catalogs = {
    [root .. 'monitor/examples/monitor.myr'] = dir .. '/monitor.json',
    [root .. 'files/examples/files.myr'] = dir .. '/files.json',
  },
})
LUA
MYR_CATALOGS="$catalogs" nvim -c 'luafile $MYR_CATALOGS/setup.lua' \
  -O apps/monitor/examples/monitor.myr apps/files/examples/files.myr
```

In [Monitor](../apps/monitor/examples/monitor.myr), hover over `1000` for
the sampling interval and its allowed range. In [Files](../apps/files/examples/files.myr),
try completion inside `pane preview` and hover over `false` for **Wrap long lines**.

Unmapped buffers keep syntax checks. Neovim takes a snapshot of each catalog.
After replacing one, run `:lua require('myr').restart()` in the affected buffer.
