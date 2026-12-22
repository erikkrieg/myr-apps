# myr-particles

Run a 2D Physarum colony or a 3D galaxy encounter in a terminal. Vary
particle count, image size and upload strategy independently, then check
how quickly Myr can draw and flush each frame.

<details>
<summary>Contents</summary>

- [Run](#run)
- [Controls](#controls)
- [Compare Kitty uploads](#compare-kitty-uploads)
- [Read the performance pane](#read-the-performance-pane)
- [Count frames in a recording](#count-frames-in-a-recording)
- [How the scenes work](#how-the-scenes-work)

</details>

![The Inspector shows the first flyby at step 290 with seed 42 selected and performance readings below.](docs/inspector.png)

Compare [the same step with seed 43](docs/galaxies.png) or try
[Physarum trails](docs/physarum.png). Both scenes run in fullscreen
with `--no-perf`.

## Run

From this folder, use a release build in Rex or Kitty.

```sh
cargo run --release --locked -- --no-config
```

The Inspector starts with **Physarum 2D** and **Particles** selected.
Press `l` to raise the count to 40,000 and watch the timings change.
Drag through the trails, then press `v` to see the galaxies. Press `?`
for help and `q` to quit. From the repository root, you can also run
`nix run .#myr-particles -- --no-config --scene galaxies`.

If the header says **Text**, the app is shading terminal cells. Use
`:graphics` to switch when Kitty graphics are available. For another
compatible terminal, try `MYR_KITTY=1` before the command. Set
`MYR_KITTY=0` to test the text fallback.

The [built-in layout](src/app.myr) puts the controls and performance
pane beside the canvas. Below 69 columns or 22 rows, press `e` to open
the settings over the canvas. A compact meter fits in the header.
Omit `--no-config` to load `~/.config/myr-particles/ui.myr` or use
`--config PATH`. If set, `$XDG_CONFIG_HOME` replaces `~/.config`.

## Controls

| Input | Effect |
| --- | --- |
| `j`, `k` or Down, Up | Select a field in Controls. |
| `h`, `l` or Left, Right | Adjust the selected value. On **Seed**, move by one. |
| Enter in Controls | Edit **Seed** directly. Other fields open a list with `/` to filter. |
| `i` on **Seed** | Type or paste a number. Enter accepts it and Esc cancels. |
| `e` | Edit several fields together. Enter applies the draft and Esc discards it. |
| `H`, `L` | Move focus between the canvas and Controls with the default navigation keys. |
| Esc in Controls, `c` on the canvas | Return to the canvas or open the controls. |
| `y` or `:yank` on the canvas | Copy the current frame as a PNG in a local macOS session. |
| `v` | Switch between Physarum and galaxies. |
| `m` | Cycle Veins, Bloom, Foam and Currents, or switch Flyby and Head-on. |
| Space, `.` | Pause or resume, or advance one step and stay paused. |
| `r` | Replay the current seed and reset the camera. |
| `[`, `]` | Halve or double the number of agents or stars and restart. |
| `-`, `=` | Halve or double the requested Kitty image width. |
| `t` | Switch between a single image and tiles of 16 × 8 terminal cells. |
| `f` | Cycle the frame cap through 15, 30, 60 and 120 Hz. |
| `p` or `:perf` | Switch between the Inspector and fullscreen without restarting. |
| `:marker` | Toggle a frame ID for [recording analysis](#count-frames-in-a-recording) in Kitty mode. |
| Left drag | Seed a trail in Physarum or orbit the galaxies. |
| Arrows or `h j k l` on the canvas | Rotate the galaxy view. |
| Wheel or `i`, `o` on the canvas | Zoom the galaxy view in or out. |

Press `H` then `y` to copy while the simulation runs. For a particular
step, pause with Space and use `.` to advance before copying. The PNG
contains the last canvas frame sent to the terminal at its source
resolution, including any frame marker. Tiled uploads produce one image.
Text mode copies the underlying RGB pixels. Image copying requires Myr's
`native-clipboard` feature (enabled by default) and is unavailable over SSH.

Select **Seed** and type or paste any integer from `0` to
`18446744073709551615`, the same range as `--seed`. In **Edit Run**,
Enter sets the seed in the draft. Press Enter again to apply the draft.

Changing the scene, preset, particle count or seed restarts the simulation.
Changing just the seed preserves the camera angle and zoom for comparison.
Width, target rate and upload strategy leave the current scene and camera
intact. Width and upload controls appear when Kitty graphics are active.

Animation pauses during seed entry and while a dialog is open. It also
pauses when the pane is too small or the terminal reports a loss of focus.
Each animated frame advances one simulation step, so a slow renderer also
slows the action.

## Compare Kitty uploads

Keep the same terminal size and focus throughout both runs. From this
folder, run these commands one at a time.

```sh
cargo run --release --locked -- --no-config --scene physarum --seed 42 \
  --particles 20000 --width 640 --fps 60 --frames 300 --no-perf
cargo run --release --locked -- --no-config --scene physarum --seed 42 \
  --particles 20000 --width 640 --fps 60 --frames 300 --no-perf --tiles
```

Each run returns to the shell with its settings and a summary of 300
animated frames. The first static draw is excluded. Both runs use
fullscreen to give the canvas identical dimensions. Leave the controls
alone during a run so the summary covers one workload.

- Change `--width` to `1280` to increase raster and output work while
  keeping the physics identical. The height follows the pane's aspect
  ratio. Images scale down to fit 1080 pixels in height.
- Change `--particles` to `100000` to increase simulation work. In the
  galaxy scene this also increases the number of stars to project.
- Repeat with `--scene galaxies` to see whether skipping unchanged tiles
  saves traffic. Keep the terminal size fixed. The same 16 × 8 cells
  cover fewer pixels in a wider terminal.

The default build tries zlib compression on images with at least 32 KiB
of RGB data. A 64 × 62 pixel tile is about 12 KiB, so Myr sends it
uncompressed. For a mostly dark sky, one compressed image can be much
smaller than the changed tiles together. To isolate compression cost,
add `--no-default-features --features kitty` before the standalone `--`
in both commands.

Run `cargo run --release --locked -- --help` for defaults and limits.

## Read the performance pane

The panel refreshes about four times per second. It counts frames
completed in the last second and measures their full intervals, so a
long stall still counts when the next frame arrives. Compare the cap in
the header with the output rate and the longest gap between updates.
With enough rows the pane plots frame time and Kitty traffic.

| Reading | Meaning |
| --- | --- |
| sent/s | Animated frames flushed with Kitty traffic per second. In text mode, this counts animated redraws. |
| Max gap | Longest gap between sends in the sample, including time since the last send. |
| Kitty | Graphics bytes per second in MiB, including placements and deletions. Text and synchronization commands are excluded. |
| Per frame | Mean graphics traffic in KiB per animated frame. |
| Step | Mean time advancing the simulation. |
| Raster | Mean time drawing the scene and preparing its images or text. |
| Draw + flush (Frame) | Mean time from the start of Myr's draw through the output flush, including raster work. |
| p95 frame | 95th percentile of draw-to-flush time. A `!` marks values over the frame budget, about 16.7 ms at 60 Hz. |
| Last input | Time from handling input to flushing the frame that reflects it. |

Myr can write one frame while the next simulation step runs. These times
overlap. The run summary counts completed steps separately so an unchanged
image can advance the simulation without increasing the Kitty send rate.

The terminal can combine, delay or drop frames after a flush. Its visible
frame rate is unknown to the app. If motion stalls while `sent/s` stays
high, try `t` for full images, `-` for a smaller image or `f` for a lower
cap. Compare MiB/s and the maximum gap before and after each change.

## Count frames in a recording

When `sent/s` stays high during a stall, measure how often the image changes
in a recording. The [macOS reader](tools/visible-fps.swift) uses AVFoundation
and Swift from the Xcode Command Line Tools. It reads a local video file.
It has no screen capture or upload step.

1. Type `:marker` and press Enter in a running Kitty scene, or launch with
   `--frame-marker`. A pink rectangle in the top left of the **image**
   carries a number that advances with each simulation step.
2. Record one continuous run at native size. Include the whole marker and
   keep the app focused. A small crop around the marker is enough. Try a
   30 Hz cap with a 60 fps recording first.
3. Run the reader from `apps/particles` with the path to your recording.

   ```sh
   swift -O tools/visible-fps.swift /path/to/recording.mov
   ```

The reader counts distinct frame IDs over the marked interval using video
timestamps. A repeated ID extends the time the last image was held. Check
the longest interval and how many samples decoded successfully. If IDs
are missing, the terminal, the recorder or both may have skipped updates.
A 60 fps recording cannot verify 120 visible frames per second.

With tiles, the marker tracks its own tile. Other tiles can update on a
different schedule. The marker also changes the bytes sent, so disable
it with `:marker` before measuring normal traffic.

## How the scenes work

[Physarum](src/physarum.rs) agents sense three directions, steer toward
trails and avoid overcrowded paths. Their deposits spread and fade on a
wrapping 448 × 252 grid. The renderer samples that grid at the chosen
output resolution.

[Colliding galaxies](src/galaxies.rs) uses two massive cores and tilted
disks of tracer stars. The seed sets each disk's spin axis independently.
To compare starting angles, pause with Space, press `r` and select **Seed**.
Switch between `42` and `43` with `l` and `h`. The blue disk goes from
nearly face-on to nearly edge-on.

Each star feels both cores' gravity. Stars exert no gravity on one
another, keeping each step linear in star count.
In **Flyby**, the stars keep evolving through successive passes. Press
`r` to restart from the same seed. **Head-on** repeats after 560 steps.

The [renderer](src/raster.rs) projects the stars with Myr's 3D camera
and draws both scenes into a `Canvas`. The [pane](src/view.rs) places
the images, and the [meter](src/perf.rs) pairs simulation and raster
timings with Myr's completed `FrameStats`.
