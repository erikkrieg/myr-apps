# Myr Todo

Create tasks, mark a selection, and edit shared fields in one floating form.
This sample exercises Myr's modal forms, mixed values, JSON editing, table
selection, and configurable navigation. Task data and saving stay in the app.

<details>
<summary>Table of contents</summary>

- [Run](#run)
- [Try a batch edit](#try-a-batch-edit)
- [Controls](#controls)
- [Your task file](#your-task-file)
- [Configure](#configure)
- [Framework integration](#framework-integration)
- [Checks](#checks)

</details>

![Batch-editing two tasks: status is shared, priority has mixed values, and project is empty.](../../docs/assets/todo.png)

## Run

From the myr-apps checkout, enter `nix develop` once, then launch the disposable demo:

```sh
cargo run --locked -p myr-todo -- --demo --no-config
```

The demo contains six synthetic tasks. Edits stay in memory. To keep your own tasks,
omit `--demo`:

```sh
cargo run --locked -p myr-todo
```

If you already have Rust 1.90 or later, you can skip `nix develop`.

## Try a batch edit

1. Press Enter to enter the tasks pane, then `V`, `j`, and `e` to edit two tasks.
2. The editor shows the number of selected tasks. Shared values appear in their
   inputs; different values show **Mixed values — unchanged**.
3. Press `i` on status, choose with `j/k`, and press Enter.
4. Press `s` to save and close. Only the changed fields apply to both tasks.

Batch editing exposes **status, priority, and project**. Titles and notes are edited
one task at a time. Space marks individual rows; marks hidden by a filter still
count as targets. The header shows how many marks are hidden.

## Controls

Todo starts in **SCREEN · NORMAL**. Enter a pane to use its widget controls;
its status becomes **PANE · NORMAL**, **PANE · INSERT**, or the active input mode.
Escape leaves the input before leaving the pane. The root tasks screen stays put
when Escape is pressed again. Clicking a pane enters it directly.

| Input | Pane navigation |
| --- | --- |
| `hjkl` or arrows | Select a pane in screen navigation |
| Enter | From screen navigation, enter the selected pane without activating its item |
| Escape | Return to screen navigation. Dialogs follow their own rules for closing and handling drafts. |
| `t` / `d` | From anywhere in Normal mode, focus tasks with `t` or details with `d` |

| Input | Tasks pane |
| --- | --- |
| `n` or `:new` | Create a task |
| Enter | Edit the current task |
| `e` or `:edit` | Edit marked tasks or the visual range. With no selection, edit the current task. |
| Space | Toggle a mark |
| `V` | Start a range |
| `/` | Filter tasks |
| `s` | Choose the sort order |

| Input | Task form |
| --- | --- |
| `j/k`, Tab or Shift-Tab | Move between fields |
| `i` or Enter | Edit the field. Use `j/k` to move through choices. |
| `:` | Open form commands at the bottom of the pane |
| `:clear` | Clear the current field |
| `:resetField` | Restore the value the field had when the form opened |
| `s` or `:wq` | Save and close |
| `:w` | Save and keep the form open |
| `e` or `:edit` | Edit the same draft as JSON in `$EDITOR` |
| Escape | Leave Insert mode, then close the form. Todo prompts you about unsaved edits. |

| Input | Outside forms |
| --- | --- |
| `:navigationKeys` | Switch between the Escape/Enter and `h`/`l` controls |
| `:` | Open application commands |
| `:theme` | Open the theme picker |
| `:panes` | Open the pane chooser |
| `:q!` or `:forceQuit` | Discard the draft and quit. For a partial search, press Tab to complete the name first. |

| Input | General controls |
| --- | --- |
| `?` | Show contextual help anywhere |
| `q` or `Ctrl-c` | Quit from any pane with a prompt for unsaved drafts |
| `y` or `:yank` | In Normal or Visual mode, copy selected rows or the focused row. Other panes copy their content. |

Copying uses the terminal's OSC 52 clipboard support. With no table marks, `y`
copies the focused row; hidden marks are included when copying selected rows.
Mouse selection remains terminal-native.

In batch JSON, `null` leaves a mixed field unchanged; a string sets it on every
target, including `""` to clear project. Invalid JSON or invalid task values leave
the draft available for correction. No records change until a successful save.

## Your task file

| Platform | Default location |
| --- | --- |
| macOS | `~/Library/Application Support/myr-todo/tasks.json` |
| Linux | `$XDG_DATA_HOME/myr-todo/tasks.json`, or `~/.local/share/myr-todo/tasks.json` |

Choose another file with `--data PATH`. `--help` prints the resolved default on
your host. Use a trusted directory and a regular file. Todo refuses symbolic
links, including dangling links, at the task file and its sibling `.lock` file.
On macOS and Linux it also refuses files with multiple hard links. Parent
directories are resolved normally. The JSON contains plain-text task data.

Todo holds the sibling lock until exit. Leave that file in place. A second
Todo using the same lock cannot edit concurrently. After validating a change,
Todo writes and syncs a temporary sibling. A first save cannot overwrite a file
that appeared in the meantime. For an existing file, Todo checks its bytes
and, on Unix, file identity again just before atomic replacement. Other writers
can ignore the lock and race the final check and rename. Avoid editing the file
in another program while Todo is open.

If saving fails, the editor keeps the draft and the saved task list stays
unchanged. Before quitting, copy the changed fields and target IDs or titles
somewhere safe. With JSON editing enabled, press `e` and save a separate copy
from your editor. Reopen the current task file and reapply the changes you want
to keep. Batch JSON contains shared fields, so record the selected tasks too.

The editor needs an active draft. The confirmation only opens for a pending
action on a changed draft, even through the pane chooser. Each prompt starts
on **Save changes**. On ordinary quit, save to finish, discard to abandon the
draft, or keep editing to cancel. A forced quit or interruption loses unsaved
edits. There is no draft recovery. An interruption may leave a temporary sibling.
Todo does not sync the containing directory, so a power loss can undo a recent
save even after a successful rename.

## Configure

User overrides live at `~/.config/myr-todo/ui.myr`, or
`$XDG_CONFIG_HOME/myr-todo/ui.myr`. Use `--config PATH` for an isolated configuration.
Theme selection persists there; `--no-config` keeps theme changes session-only.

```myr
app { theme: 'catppuccin-latte', navigationKeys: 'escapeEnter' }
screen tasks { backToParent: false }
pane editor { editor: { enabled: true, open: 'editor', mode: 'auto' } }
pane tasks { sorting: true, filtering: true }
```

Use `:navigationKeys hl` to restore the existing controls, or
`:navigationKeys escapeEnter` to return to the experiment. The choice is saved in
your user configuration; `--no-config` makes it session-only. The same setting can
be edited live. A change waits for an active text field or floating editor to finish.

`open: 'editor'` goes directly to JSON when a task form opens. Set
`editor.enabled: false` to disable editor integration. `:editPaneConfig` edits the
focused pane's effective settings. Reloading settings preserves task drafts,
selection and filters. The details pane is omitted on narrow terminals and remains
available through `d` or `:panes`.

## Framework integration

| App owns | Myr provides |
| --- | --- |
| Task fields, IDs, validation and JSON storage | Table display, filtering, sorting, marks and visual ranges |
| Capturing the IDs targeted by a draft | Form navigation, field drafts, mixed values and changed-field patches |
| Deciding which task fields are batch-editable | JSON editor handoff and form commands |
| Save/discard/cancel policy | Confirmation widget, floating panes, modal dispatch and contextual help |
| Details content | Text scrolling, themes, responsive layouts and live configuration |

See [the editor](src/views.rs), [app save policy](src/main.rs), and
[task storage](src/model.rs). The task model does not depend on Myr. A batch draft
uses `Field::mixed()` and `FormSession::prepare_submission(SubmissionMode::Changes)`.
New tasks use `SubmissionMode::All` to include unchanged defaults. Every save path
uses the same readiness check; task validation and atomic persistence stay in Todo.
Untouched batch fields are omitted, while explicit empty strings clear a value.

## Checks

Inside the development shell:

```sh
cargo test --locked -p myr-todo
cargo clippy --locked -p myr-todo --all-targets -- -D warnings
cargo build --locked -p myr-todo
python3 -B tools/todo_terminal_check.py --binary-dir "${CARGO_TARGET_DIR:-target}/debug"
python3 -B tools/todo_terminal_check.py --binary-dir "${CARGO_TARGET_DIR:-target}/debug" --only confirmations
```

Tests use synthetic records and temporary files. The terminal workflow exercises
batch edits, validation, saving and reopening, JSON editing, unsaved drafts, help,
and narrow layouts. `--capture DIRECTORY` writes images from actual terminal
output. The current visual checks run on Apple Silicon macOS.
