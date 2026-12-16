# Capture the sample app images

Use the six prebuilt executables from the [terminal checks](../testing.md).
Run from the repository root in the development shell. The driver prints
the executable paths and SHA-256 hashes. It uses real PTYs with disposable
homes and checks visible text and controls with pyte.

| Image | Terminal size | Synthetic view |
| --- | --- | --- |
| `monitor.png` | 140 × 42 | Paused demo with separate Down and Up traces |
| `files.png` | 120 × 30 | Demo README, preview and metadata through Read-only |
| `paint.png` | 140 × 36 | Demo landscape, tools and palette |
| `paint-color.png` | 140 × 36 | New color with a hex value and RGB preview |
| `paint-open.png` | 120 × 36 | The saved demo drawing in a disposable Sketchbook |
| `read.png` | 110 × 32 | First page with the field guide link focused |
| `sweeper.png` | 90 × 27 | Seed 42, two flags and the first reveal |
| `todo.png` | 80 × 24 | Two fictional tasks with shared status and mixed priorities |

## Check without images

```sh
bin="${CARGO_TARGET_DIR:-target}/debug"
python3 -B tools/capture_docs.py --binary-dir "$bin"
```

This run needs no fonts or Pillow. Monitor always uses `--demo`. Files
disables wrapping in Details so the hidden path length cannot change the
scrollbar. Paint Open uses the app's own shortened folder label.

To repeat one app, add `--only` with its executable name, such as `--only myr-paint`.
The driver checks all six executable paths before starting.

## Render for review

For repeatable images, set `MYR_CAPTURE_FONT_DIR` to a directory containing
the four DejaVu Sans Mono 2.37 files below. With the variable unset, local
previews use Menlo or Pillow's default font.

- `DejaVuSansMono.ttf`
- `DejaVuSansMono-Bold.ttf`
- `DejaVuSansMono-Oblique.ttf`
- `DejaVuSansMono-BoldOblique.ttf`

```sh
export MYR_CAPTURE_FONT_DIR=/path/to/dejavu/ttf
images=$(mktemp -d) &&
  python3 -B tools/capture_docs.py --binary-dir "$bin" --capture "$images"
```

Choose a new or empty directory outside the checkout. Pillow renders the
decoded cells at 2×. Compare each PNG with its `.txt` file at reading size.
Check focus, labels, controls and borders. Verify that Files and Paint Open
show no machine-specific paths. Copy only reviewed PNGs here, keeping
decoded text and logs outside the repository. If a view needs adjustment,
change the input sequence or app and recapture. Leave the pixels unedited.
