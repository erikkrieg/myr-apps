# Edit Monitor and Files settings together

From a checkout with access to [Myr](https://github.com/erikkrieg/myr),
export the compiled defaults once per app. Choose a directory you control
and new output names. These commands exit before loading saved settings,
sampling metrics or browsing files.

```sh
cargo run --locked --manifest-path apps/monitor/Cargo.toml -- --export-catalog /work/catalogs/monitor.json
cargo run --locked --manifest-path apps/files/Cargo.toml -- --export-catalog /work/catalogs/files.json
```

With `myr-lsp` on PATH and the [Neovim runtime](https://github.com/erikkrieg/myr/tree/main/editors/neovim)
installed, put this map in your own Neovim setup. Replace the paths with
the absolute paths to your files.

```lua
require('myr').setup({
  catalogs = {
    ['/work/myr-apps/apps/monitor/examples/monitor.myr'] = '/work/catalogs/monitor.json',
    ['/work/myr-apps/apps/files/examples/files.myr'] = '/work/catalogs/files.json',
  },
})
```

In [Monitor](../apps/monitor/examples/monitor.myr), hover over the value of `intervalMs`.
In [Files](../apps/files/examples/files.myr), try completion inside `pane preview` and
hover over `false` for `wrap`. Other buffers keep syntax checks. The editor
never starts either app. After changing compiled defaults, export to a new
file, replace the old snapshot and run `:lua require('myr').restart()` in
the affected buffer.
