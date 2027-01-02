# Myr apps changelog

## Unreleased

These notes cover the development line. See the [release policy](docs/release-policy.md)
to reproduce a build or update the locked Myr revision.

### Running the apps

- Use `:style` in any app to preview Myr's six interface styles. Set a
  style, background, color theme and navigation keys for all seven apps
  in [shared preferences](README.md#configuration).
- Paint keeps both tool choices visible on short screens. Myrsweeper fits
  the full Expert board in text mode at 80×24 with the new footer spacing.
- All seven apps support [checking an override and exporting a catalog](docs/catalogs.md)
  without entering the terminal. Re-export existing catalogs in format 7.
- [Todo](apps/todo/README.md) can share a task file between windows. Edits to
  different tasks merge on save. A conflict keeps the local draft open.

- The [Myrsweeper guide](apps/sweeper/README.md#optional-graphics) now
  distinguishes the default three-view build from the smaller feature sets.
- Try Monitor [without a checkout](README.md#run), follow a sample from its
  [worker to the dashboard](apps/monitor/docs/framework-feedback.md) or
  [edit two app layouts in Neovim](docs/catalogs.md).

- Follow the keystrokes in the [README tour](README.md) to rearrange Monitor,
  switch to Kitty graphics and set off a chain reaction in Myrsweeper.

- Monitor wakes the UI when a sample arrives. myread does the same
  for document reloads, still images and GIF frames. Playback keeps the
  image’s frame timing and waits without a retry timer when decoding stalls.

- Monitor returns to the pane that opened a drill-down, even across a
  resize. Files and myread keep the picker open if navigation fails.
  Todo and Paint restore draft and confirmation focus through Myr.

- Files shares unchanged directory listings between visits. Back and Forward
  keep each visit's filter, sort, selection, marks, scroll position and
  dotfile setting. Returning still checks the directory for changes.
- All seven apps use Myr's `TableModel` to build the display and search
  index together. Monitor keeps its index when only measurements change.

- Layouts can omit optional tools without leaving dead shortcuts.
  Todo and Paint report missing save dialogs and keep a working layout.
  myread checks which widgets each screen supports before you visit it.

- Myrsweeper and Particles use Myr's `WakeHandle` for voxel rendering and
  GIF export. Both apps keep their own animation and playback timing.
- Files and Paint use Myr's `LatestWorker` for previews. Moving quickly skips
  queued reads for earlier selections. The terminal wakes when a read finishes.
- Set `MYR_PERF=1` or `MYR_PERF=json` for a timing report on standard error
  after quitting any of the seven apps. Particles uses Myr's timing summary
  for the mean and p95 frame times in its performance pane.
- Each app now has its own Cargo workspace and lockfile. Monitor moved to
  [apps/monitor](apps/monitor). Replace root `cargo run -p myr-monitor` with
  `(cd apps/monitor && cargo run --locked)`, or keep using
  `just run myr-monitor` and `nix run .#myr-monitor` from the root.
- [Run a single app](README.md#run) with `nix run .#myrsweeper` or another
  package name. Each named package builds and tests independently.
- [Load the Nix shell with direnv](README.md#run), discover apps with
  `just list` and launch one with `just run myrsweeper`.
- [Todo](apps/todo/src/main.rs), Paint and Myrsweeper start their screens
  with `AppSession::start`. [Monitor](apps/monitor/src/main.rs) uses Myr's
  router for the dashboard, processes and details. Files and myread choose their
  first screen from the path or document they open.
- All apps use Myr's `ConfigArgs` for the default `ui.myr` location,
  `--config PATH` and `--no-config`. The watcher picks up a new override
  file even if it was absent at startup.

### Handling input with Myr

- All seven examples select stable widgets with `WidgetRef::retained` and
  temporary views with `WidgetRef::view`. Todo and Files now bind preview
  settings where they create the view.

- Todo, Paint and Files use Myr's action availability rules for both
  shortcuts and commands. Monitor keeps its unlisted navigation bindings
  active. Files and Paint change action descriptions with the focused pane.
- Todo and Paint update which panes can receive focus without constructing
  widget views. They use the same focus check as the pane chooser.
- All seven apps use `terminal::run` for startup and live reload.
  [Paint](apps/paint/src/main.rs) keeps shared draft forms configured even
  when a layout omits them. [Particles](apps/particles/src/main.rs) waits
  until GIF preview closes before applying layout changes.
- Files, Monitor and myread keep navigation, focus and retained visits
  together in Myr's `RoutedSession`. All three check destination widgets
  before changing history. Files and myread validate every retained visit
  before reloading settings.
- Todo and Paint use Myr's named form actions.
- Todo, Myrsweeper, Files, myread and Paint use Myr's
  `AppSession::standard_hints` for common shortcuts. [Files](apps/files/src/main.rs)
  and [Todo](apps/todo/src/main.rs) combine shared text search hints with
  their own actions using `hint_groups`. Todo now shows `? backward` in Details.
  Hints follow the active bindings.
- All apps use `ConfiguredApplication` and `PaneControls` for focus,
  commands, themes and quit handling. [Todo](apps/todo/src/main.rs) and
  [Paint](apps/paint/src/main.rs) guard unsaved edits.
- Apps use `myr::event` for keyboard, mouse and paste events.
  [Paint](apps/paint/src/main.rs) handles resizing
  separately. [Myrsweeper](apps/sweeper/src/main.rs) uses terminal focus
  reports to pause background animation and [reads the terminal's pixel
  dimensions](apps/sweeper/src/grid.rs) through `myr::terminal`.

### Drawing with Myr

- [Particles](apps/particles/README.md) simulates Physarum trails in 2D
  and colliding galaxies in 3D. Flyby continues through successive passes
  until you press `r` to restart. Each seed gives the two disks independent
  spin axes. Step through seeds one at a time or type any unsigned 64-bit
  seed in the Inspector. Compare full frames and tiled Kitty uploads
  in the Inspector or run a fixed number of frames. Use `j/k` to select a
  setting, `h/l` to change it, `e` to edit a batch and `p` for fullscreen.
  Focus the canvas and press `y` to copy the current frame as a PNG on
  local macOS. The canvas now extends to the bottom of its pane.
  The performance pane shows sends per second and the longest gap between
  sends. The run summary also reports simulation steps per second. Use
  `:marker` to [count visible updates in a recording](apps/particles/README.md#count-frames-in-a-recording).
- Particles adds [five interactive black hole scenes](apps/particles/README.md#black-hole-scenes).
  Launch stars, move gravitational lenses, aim light beams, feed an
  accretion disk or merge a binary. Press `a` to switch tools without
  restarting or use `--scene` and `--preset` to repeat a run.
- Particles adds [Supernova and Planet formation](apps/particles/README.md#stars-and-planets).
  Rotate an expanding stellar shell or click a dust lane to seed a planet.
  Press `G` to set [GIF duration, frame rate and resolution](apps/particles/README.md#export-a-gif)
  or `g` to preview from the current step. Press Enter after playback to
  save the canvas. Use `--export-gif` to repeat an export from a seed.
- Try [myread's Arcane edition](apps/read/README.md#read-the-arcane-edition)
  with `--arcane` in a Kitty-compatible terminal. Turn parchment pages and
  use `n` and `N` to move between glowing links. Press Space to play
  a selected GIF once on the page. Use `---` to set page breaks.
  Arcane can fit an illustration to its own page or leave room for
  the last lines of a passage.
- Save an open [Markdown document](apps/read/README.md#open-your-documents)
  to reload it in myread without losing your page.
- [Files](apps/files/README.md#syntax-highlighting) highlights source code
  in the active theme. Add local `.sublime-syntax` definitions to support
  more file types or override the built-in rules.
- [Files](apps/files/README.md#preview-behavior) previews PNG, JPEG, GIF
  and WebP images using Kitty graphics. Type `:graphics` to switch to the
  text summary. The demo starts on `sunset.png` in graphics mode or
  `README.md` in text mode.
- Files previews JPEGs up to 64 megapixels by reducing the resolution
  during decoding. The pane title keeps the original dimensions.
  Oversized files show which preview limit they exceeded.
- [myread](apps/read/README.md#view-images) displays local Markdown images
  inline and in table cells. Press Enter to fit a selected picture or
  GIF to the full pane. Esc returns to the same picture. Type `:graphics` to
  switch between pictures and text.
- Files and myread isolate image headers and thumbnails in a memory- and time-limited
  subprocess on macOS and 64-bit x86 and ARM Linux. If the sandbox cannot
  start, only the image preview is unavailable.
- Fixed intermittent failures when previewing or copying valid JPEGs on
  macOS. Files and myread now report memory allocation failures separately
  from damaged images.
- All apps register panes, Help and Commands with `PaneCatalog::with_utilities`.
  [Todo](apps/todo/src/config.rs) shows how to add table, text and form
  settings to a `PaneSpec`. [Monitor](apps/monitor/src/config.rs) defines custom settings
  for its charts and tables.
- All apps share Myr’s header, pane layout, footer and resize guidance.
  [myread](apps/read/src/main.rs) uses `draw_screen` for the whole screen.
  [Files](apps/files/src/main.rs) uses `prepare_screen` and `draw_widgets`
  to update its clickable path after Myr resolves focus.
- All apps use Myr’s rendering API for custom drawing and previews.
  [Monitor](apps/monitor/README.md#controls) now uses Kitty graphics for CPU,
  memory and network history in compatible terminals. Type `:graphics` to
  switch between shaded lines and text graphs without losing samples.
  [Myrsweeper](apps/sweeper/src/perf.rs) uses `Readout` for both the
  performance panel and its single-line version.

### myrsweeper graphics

- The [optional graphics builds](apps/sweeper/README.md#optional-graphics)
  add pixel tiles with `kitty` and a procedurally generated island with
  `voxel`. Press `v` on the board to switch views without restarting.
  The default build still uses text.
- Voxel Island adds animated streams and foliage, six cursor styles and
  two clue styles. Press `r` after a loss to replay the chain reaction.
  Explosions now redraw the blast area independently of the scenery.
- The title shows time, flags and safe cells in all three views. Use `=`
  to fit the board and `:perf` to compare frame timing and graphics traffic.

### Navigation and selection

- In [Monitor](apps/monitor/README.md#inspect-a-reading), press Enter on
  CPU or memory to rank processes, or use `Shift+P` for the process list.
  Enter on a process, volume or network interface shows its live history.
  Esc returns to your selection.
- [Files](apps/files/README.md#copy-paths-and-contents) copies absolute paths
  from the list and original text or images from Preview. Local macOS builds
  use Myr's optional native clipboard.

- Myr's `TextView` provides search in [Files previews](apps/files/README.md#search-a-text-preview)
  and [Todo details](apps/todo/README.md#controls). Type `/` or `?` to see matches
  as you type. Use `n` and `N` to jump between them and `F1` for help.
- Files shows the path relative to its starting directory above the
  columns. Click a folder in the path to open it. Filter and Sort move
  to the bottom border. Press `o` or run `:history` to restore a visit.
- In [myread](apps/read/README.md#read-and-follow-links), `h/l` turn pages,
  `n/N` cycle through links, images and summaries on the page. Enter opens
  the selection. Esc goes back one visit. Press `b` to open the library.
- Toggle a [myread section](apps/read/README.md#read-and-follow-links)
  with Enter, Space or a click on its summary. Esc returns from a link
  to the same entry in the expanded table of contents.
- [myread](apps/read/README.md#open-your-documents) fills the reading width
  with Markdown tables, repeats column headings across pages and stacks
  fields in narrow panes. Fenced code uses the same syntax colors as Files
  on a shaded background.
- Follow links to local source files in myread and press Esc to return to
  the link. For files without a text preview, press `y` to copy the path.
- In Files, `h` goes up and selects the directory you left. `l` enters
  directories only. `Enter` enters a directory or opens a regular file
  with its default app. Use `e` to edit in `$EDITOR`.
  Use `v` to focus Preview. `Esc` cancels, leaves a secondary pane or goes
  back through directory history.
- All apps now start in their primary pane. Shift+H/J/K/L moves
  between panes. Use `:navigationKeys escapeEnter` for the previous Todo
  and myread controls or `:navigationKeys hl` for the other apps' previous
  navigation. Existing user settings take precedence.
- Files uses `.` to toggle dotfiles. In Paint, press `P` then a direction
  to paint while moving. For example, `8Pl` paints eight cells to the right.
- Myr supplies `q`, Ctrl-C and `:q`. Ordinary quit still checks unsaved work.
- [Monitor](apps/monitor/README.md) accepts `:errors` as an alias for `:logs`.
  In [Paint](apps/paint/README.md), `:save` aliases `:w`. Use ordinary quit
  to review unsaved work. In Todo and Paint, `:q!` discards unsaved edits.
- In Monitor, Files and Todo, switching panes keeps a
  filter draft open. Return and press Enter to
  accept or Esc to restore the original query, cursor and marks that still
  exist. Copy includes hidden marks. Check the selection before a
  [bulk edit](apps/todo/README.md#try-a-batch-edit).

### Configuration and files

- Try [layout overrides](README.md#configuration) on a temporary copy. Use
  equal cells and repeated pane names for spans. Replace nested groups
  or track sizing with terminal-size variants.
- [Files](apps/files/README.md) keeps UTF-8 bookmarks as JSON strings.
  Other names need a reader that understands the native format on the
  same platform. Retain a copy before switching versions.
- A failed Todo save keeps the draft open. Paint checks for changes on disk
  before replacing a document. Save or copy your work before exiting.
  Neither app restores unsaved work after a forced quit.

### Building the apps

- Dependency checks cover every app and both shared libraries. Files and
  myread use a [pinned Syntect revision](docs/dependencies.md#shared-syntax-highlighting)
  with built-in Zsh support. Cargo fetches it from GitHub on the first build.
- CI checks the committed Myr pins and local Markdown links in the Rust job.
  [Update the Cargo and Nix locks](docs/release-policy.md#update-the-myr-dependency)
  when you want to try a new Myr revision.
- The optional [commit hook](docs/commits.md) now uses Bash and jq.
  Keep jq on your Git client's `PATH` if you use the hook.
- Cargo and Nix track Myr over HTTPS. Keep the committed locks when
  reproducing a build. The default Nix shell supplies Rust and Git.
  Use `nix develop .#checks` for [repository checks](docs/ci.md).
- Each app now owns its guide, screenshots and sample layouts. The terminal
  jobs build the apps on Linux and macOS. Try the [demos](README.md#choose-an-app)
  to explore keyboard, mouse and graphics behavior.
