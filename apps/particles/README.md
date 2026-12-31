# myr-particles

[All apps](../../README.md#choose-an-app) · [Source](src/main.rs)

Grow Physarum trails, collide galaxies or form planets in a terminal.
Vary particle count, image size and upload strategy to measure how quickly
Myr draws and flushes each frame. [Export a GIF](#export-a-gif) to share
a short animation without the terminal controls.

<details>
<summary>Contents</summary>

- [Run](#run)
- [Stars and planets](#stars-and-planets)
- [Export a GIF](#export-a-gif)
  - [From the current simulation](#from-the-current-simulation)
  - [From a seed](#from-a-seed)
- [Black hole scenes](#black-hole-scenes)
- [Controls](#controls)
- [Compare Kitty uploads](#compare-kitty-uploads)
- [Read the performance pane](#read-the-performance-pane)
- [Count frames in a recording](#count-frames-in-a-recording)
- [How the scenes work](#how-the-scenes-work)
  - [From simulation to display](#from-simulation-to-display)

</details>

![The Inspector shows the first flyby at step 290 with seed 42 selected and performance readings below.](docs/inspector.png)

Compare [the same step with seed 43](docs/galaxies.png) or try
[Physarum trails](docs/physarum.png). All nine scenes run in fullscreen
with `--no-perf`.

## Run

From the repository root, use [Rust or the Nix shell](../../README.md#run).
For the graphics comparison, run a release build in Rex or Kitty.

```sh
cd apps/particles
cargo run --release --locked -- --no-config
```

The Inspector starts with **Physarum 2D** and **Particles** selected.
Press `l` to raise the count to 40,000 and watch the timings change.
Drag through the trails, then press `v` to see the galaxies. Press `?`
for help and `q` to quit. From the repository root, you can also run
`nix run .#myr-particles -- --no-config --scene galaxies`.

Use `:graphics` to [switch between text and Kitty](../../README.md#text-and-kitty-graphics).
The [default layout](src/app.myr) puts controls and performance beside
the canvas. Below 69 columns or 22 rows, press `e` to edit settings over
the canvas. A compact meter fits in the header. Omit `--no-config` to
load [saved settings](../../README.md#configuration) for `myr-particles`.

In Controls, select **Scene** and press Enter. Under **Space**, choose
**Galaxy → Collide**, **Stars & planets** or **Black Hole**.
**Biology** contains Physarum. Use `j` and `k`
to move between scenes. Press `/` to search for a group or scene, then
Enter to apply the filter and Enter again to select.

## Stars and planets

```sh
cargo run --release --locked -- --no-config --scene planets
```

In **Planet formation**, watch the dust thin out along three circular
orbits. Click a clear stretch of dust between orbits to add a planet.
Press `m` for **Single seed** to start with just one. Right-drag to
tilt the disk or pause with Space and step with `.`.

Press `v` from **Binary holes** or start with `--scene supernova` to
watch a star shed a glowing shell. Drag to look through the filaments.
Press `r` to restart the explosion or `m` for **Bipolar**, where
material travels faster toward two opposite poles.

Both scenes use [illustrative scales and colors](#how-the-scenes-work).

## Export a GIF

### From the current simulation

Press `g` or run `:gif` from the canvas or Controls to preview a GIF.
It starts at the current step with your camera angle and any objects you
added. For a precise starting frame, pause with Space and step with `.`
first.

To configure the GIF, press `G` (Shift+G) or run `:gifSettings`.
Use `j/k` to move and `h/l` to adjust. You can also type or paste an
exact value and press Enter to finish the field.

| Field | Default | Options |
| --- | --- | --- |
| Duration | 5 seconds | 1–60 whole seconds |
| Frame rate | Live rate up to 15 fps | 1–100 fps. Rates above the simulation cap repeat frames. |
| Resolution | Auto | Cycle presets or enter a size such as `800x600` (160–1920 px wide, 1–1080 px high). |

In Normal mode, press `s` then Enter to **start preview**. The app remembers
these settings for `g` until you quit. Type `auto` to reset just the frame
rate or resolution. Press `r` in Normal mode to restore all defaults.
The live simulation waits while you configure or preview the GIF. It
keeps its own speed and resolution. Layout changes wait until you return.

**Auto** uses the canvas proportions and scales down as needed to fit
45 million total pixels and 16 MiB. A specific resolution preserves the
exact size even if the file exceeds those limits. The preview plays the
saved frames once, without the interface. Only Esc works during playback.

When **GIF ready** appears, press Space to replay or Enter to choose a
file. Edit the suggested path or use Ctrl+U to clear it and paste a new
one. Press Tab to focus **save GIF**, then Enter to save. If the file
exists, choose a different name. Esc leaves Insert mode, then backs out
to the preview. From there, Esc returns to the simulation in its previous
play state.

### From a seed

Run this command from the app folder with a new output path. It writes
a five-second, 800 × 450 animation without opening a terminal UI.

```sh
cargo run --release --locked -- --scene supernova --preset shell --seed 42 \
  --particles 80000 --width 800 --start-step 5 --stride 3 --frames 75 \
  --fps 15 --export-gif supernova.gif
```

The first frame doubles as a still. Here it shows step 5, followed by
steps 8, 11 and so on. The GIF contains only the canvas and plays once.
[myread](../read/README.md#view-images) holds the first frame until you press Space.
The exporter leaves existing files untouched.

Use these settings to reproduce four short clips. The default aspect
ratio is 16:9. Set `--height` for a different ratio.

| `--scene` | `--seed` | `--particles` | `--width` | `--start-step` | `--stride` | `--frames` | `--fps` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `galaxies` | 42 | 60000 | 800 | 154 | 3 | 72 | 15 |
| `lensing` | 13 | 12000 | 720 | 267 | 1 | 60 | 12 |
| `supernova` | 42 | 80000 | 800 | 5 | 3 | 75 | 15 |
| `planets` | 42 | 70000 | 800 | 32 | 3 | 75 | 15 |

Each row uses its scene's default preset. The [exporter](src/export.rs)
samples up to nine frames for a shared color table, then reruns the
simulation to write one frame at a time. GIF delays use hundredths of
a second, so individual delays can differ by one tick. The defaults are
60 frames at 12 fps, starting at step 0 with one step between frames.
Without `--export-gif`, `--frames` runs a terminal benchmark.

## Black hole scenes

Use **Single pass** to follow one star from approach to return. Press
`m` to switch to **Starfall** for a close-up with repeated launches.

```sh
cargo run --release --locked -- --no-config --scene tidal --preset single-pass
```

![Single pass at day 64. A thin arc joins the escaping gas to a cloud around the blue black hole marker.](docs/single-pass.png)

The blue dot marks the black hole. Press Space to pause, `.` to step
or `r` to restart. The clock slows to one simulated minute per step
near closest approach, then speeds back up to half a day per step.

Watch the first pass without launching another star. The gas counter
rises at step 47. The star passes just left of the dot at day 0
(step 80), then opens into a crescent below it. Around day 5 (step 147)
the crescent is clear of the hole. Between days 8 and 9 the faint
upper tip curls back while the bright part keeps moving away. Over
the next few weeks a red fan grows below the returning arc. The view
widens to keep both ends in sight.

To compare with the [NASA GALEX simulation](https://www.galex.caltech.edu/media/glx2012-02r_vid01.html),
line up day 0 with about day 12.3 in the video. Step 267 (day 63.5)
corresponds to about day 76 in the video. White marks the densest
gas in each stream and red marks thinner gas.
The [GALEX telescope images](https://www.galex.caltech.edu/media/glx2012-02r_img02.html)
show the flare at the center of a galaxy. They don't resolve the stream.

Click to launch another star or drag and release to aim. A longer drag
gives the star more speed. The header shows active gas particles against
the limit. At launch, `gas 0/20,000` means the star is intact. In
**Single pass** the first star can use all 20,000 particles. Additional
launches share that budget. **Starfall** reserves 2,500 for each star
at the default settings.

Press `v` to visit the scenes in the order below. Each scene starts
with its first preset. Press `m` to change presets and `a` to change
the left mouse button's **Tool** without restarting. You can also
select **Scene**, **Preset** or **Tool** in Controls and press Enter.

| Scene and example frame | Presets | Try it |
| --- | --- | --- |
| [Tidal disruption 2D](docs/tidal.png) · `tidal` | Starfall, Single pass | Switch to **Disturb** and drag through a star to break it up or through the stream to stir the gas. |
| [Lensing 3D](docs/lensing.png) · `lensing` | Alignment, Twin lenses | Click empty sky to add a lens, drag it and scroll to change its mass. Drag **Light source** behind a lens to turn arcs into a ring. Use **Remove lens** to clear one. |
| [Photon lab 2D](docs/photons.png) · `photons` | Sweep, Crossfire, Manual | Hold to fire and drag to aim. In **Manual**, drag with **Set emitter** twice to compare two steady beams. |
| [Accretion disk 3D](docs/disk.png) · `disk` | Hot disk, Mass transfer | Click to inject gas and drag to stir it. Use **Companion** to place a star that feeds the disk or **Disturb** to stir without adding gas. |
| [Binary holes 3D](docs/binary.png) · `binary` | Orbit, Inspiral | Click to add star clusters. Try **Disturb** between the holes, then press `b` or click with **Merge**. The particles keep orbiting the remnant. |

In **Binary holes**, change **Mass ratio** or **Separation** while the
pair orbits. After a merger, changing either field restores the pair
among the remaining particles. Press `r` for a fresh run.

![A companion star feeds a bright stream of gas into the tilted accretion disk.](docs/disk.png)

To start with this view, use `--scene disk --preset mass-transfer`.
The example frames come from fullscreen Kitty output at 480 × 270
with seed 42 and 20,000 particles.

## Controls

Changes in **Controls** take effect immediately. Press `e` for **Edit run**
to try several changes together while the simulation waits.

**Edit run** tints the scene violet. Press Esc, then `G` to compare.
**GIF settings** and floating **Controls** keep the scene's original colors.
The [default layout](src/app.myr) sets `floatingOverlay: '#24184880'` for the
app and `overlay: false` on those panes.

**Edit run** and **GIF settings** start in Normal mode. Use `j/k` to move,
`h/l` to adjust and `i` or Enter to edit. Typing replaces an underlined
number. Move the cursor first to edit part of it. Tab and Shift-Tab keep
the current mode. Esc leaves Insert mode or cancels a pending choice.

In Normal mode, press `s` then Enter to apply the run or start the preview.
You can also click the button or use `:w`. Press Esc to discard the draft.

| Input | Effect |
| --- | --- |
| `j`, `k` or Down, Up | Select a field in Controls. |
| `h`, `l` or Left, Right | Adjust the selected value. On **Seed**, move by one. |
| Enter in Controls | Edit **Seed** directly. Other fields open a list with `/` to filter. |
| `i` on **Seed** | Type or paste a number. Enter accepts it and Esc cancels. |
| `e` | Open **Edit run** on the selected field. |
| `H`, `L` | Move focus between the canvas and Controls with the default navigation keys. |
| Esc in Controls, `c` on the canvas | Return to the canvas or open the controls. |
| `y` or `:yank` on the canvas | Copy the current frame as a PNG in a local macOS session. |
| `g` or `:gif` | [Preview and save a GIF](#from-the-current-simulation) starting at the current step. |
| `G` or `:gifSettings` | Set GIF duration, frame rate and resolution before previewing. |
| `v` | Cycle through Physarum, galaxies, the five black hole scenes, supernova and planet formation. |
| `m` | Cycle presets for the current scene. |
| `a` | Cycle tools in scenes with more than one. |
| `b` | Start a binary merger while the pair is in orbit. |
| Space, `.` | Pause or resume, or advance one step and stay paused. |
| `r` | Replay the current seed and reset the camera. |
| `[`, `]` | Halve or double the particle or sample count and restart. |
| `-`, `=` | Halve or double the requested Kitty image width. |
| `t` | Switch between a single image and tiles of 16 × 8 terminal cells. |
| `f` | Cycle the frame cap through 15, 30, 60 and 120 Hz. |
| `p` or `:perf` | Switch between the Inspector and fullscreen without restarting. |
| `:marker` | Toggle a frame ID for [recording analysis](#count-frames-in-a-recording) in Kitty mode. |
| Left click or drag | Use the active tool. In Physarum, paint trails. In galaxies, orbit the camera. |
| Right drag, arrows or `h j k l` on the canvas | Rotate a 3D view. For left drag, select **Orbit camera**. |
| `i`, `o` or wheel on the canvas | Zoom a 3D view. In Lensing, the wheel changes the nearest lens's mass unless **Orbit camera** is active. |

Press `H` then `y` to copy while the simulation runs. For a particular
step, pause with Space and use `.` to advance before copying. The PNG
contains the last canvas frame sent to the terminal at its source
resolution, including any frame marker. Tiled uploads produce one image.
Text mode copies the underlying RGB pixels. Image copying requires Myr's
`native-clipboard` feature (enabled by default) and is unavailable over SSH.

**Seed** accepts integers from `0` to `18446744073709551615`, the same
range as `--seed`. In **Controls**, Enter applies the seed immediately.
In **Edit run**, Enter keeps the new seed in the draft.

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
- Try `--scene lensing --preset twin-lenses` to stress the renderer.
  Bending the background image happens during **Raster**. Compare that
  with **Step** in `--scene binary`, where each particle feels both holes.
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

[Supernova](src/space/supernova.rs) illustrates filaments like those in
[NASA's view of Cassiopeia A](https://science.nasa.gov/svs/supernova-remnant-cassiopeia-a-from-hubble/).
Particles travel outward at different speeds around a compact remnant.
The model prescribes the slowing expansion and skips the physics of
core collapse, shock heating and radiation. Colors distinguish layers.

[Planet formation](src/space/planets.rs) illustrates
[how dust collects around young stars](https://science.nasa.gov/exoplanets/how-do-planets-form/).
Inner grains orbit faster. A close pass or an estimated encounter over
many orbits transfers a grain to one growing planet. Each transfer
removes that grain from the disk. The planets are enlarged for visibility
and stay on circular paths. The model omits gas dynamics and gravitational
interactions between planets.

The black hole scenes use simplified models for interactive experiments.
Only **Single pass** gives a time in days. Both tidal presets keep up
to eight streams. A ninth launch replaces the oldest.

- [Starfall](src/space/tidal.rs) launches a star every 96 steps. Gas
  strips away from both sides as the star approaches. Drag slows bound
  particles near the hole. Dense streams and nearby gas appear brighter.
- [Single pass](src/space/fallback.rs) approximates the motion in
  the GALEX video. The star stretches toward the hole. At the tidal
  radius, its gas separates onto [Newtonian orbits](src/space/fallback/orbit.rs).
  Gas on the near side ends up more tightly bound and returns first.
  At first return, neighboring layers fan out together. Returning gas
  exchanges momentum on a [48 × 48 grid](src/space/fallback/gas.rs) near
  the hole. Where streams cross at different velocities, the gas spreads
  faster. The grid keeps the work per step linear in particle count.
  The [density view](src/raster/density.rs) uses a logarithmic color scale.
  The timing and spread are tuned to the video. The model omits the gas’s
  own gravity and approximates collisions. It cannot predict flare brightness.
- [Lensing](src/space/lensing.rs) projects a 3D star field, then maps
  each output pixel back through up to six lenses to sample the sky.
- [Photon lab](src/space/photons.rs) follows light rays in a plane
  around a nonrotating black hole. **Particles** limits the number of
  trail samples. Up to eight emitters can fire at once.
- [Disk and binary](src/space/flow.rs) use gravity and drag to evolve
  particles. The [disk renderer](src/raster/disk.rs) approximates light
  bending and Doppler brightness. The binary follows a prescribed orbit
  that shrinks over 215 steps when a merger starts.

### From simulation to display

The [renderer](src/raster.rs) draws each scene into a `Canvas` using
Myr's camera for 3D. The [pane](src/view.rs) places the images.
The [meter](src/perf.rs) combines simulation and raster timings with
Myr's completed `FrameStats`.

The [GIF worker](src/preview.rs) encodes a snapshot and uses `WakeHandle`
to report progress and completion. During preview the [app](src/main.rs)
uses `ready_for_config` to defer layout changes until playback closes.
