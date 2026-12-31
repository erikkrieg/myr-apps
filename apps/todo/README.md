# Myr Todo

[All apps](../../README.md#choose-an-app) · [Source](src/main.rs)

Create tasks, mark a selection, and edit shared fields in one floating form.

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

![Two tasks share high priority. Status and project have mixed values.](docs/todo.png)

## Run

From the repository root, use [Rust or the Nix shell](../../README.md#run)
to launch the disposable demo.

```sh
cd apps/todo
cargo run --locked -- --demo --no-config
```

The demo contains six synthetic tasks. Press `o`, type a title and press Tab.
Use `j/k` to preview a status, then Tab to accept it and continue. Press
Escape, `s`, Enter to save the task. Demo edits stay in memory.

To keep your own tasks, run without `--demo`.

```sh
cargo run --locked
```

With `--no-config` alone, Todo still opens your task file.

## Try a batch edit

1. In the tasks pane, press `V`, `j`, and `e` to edit two tasks.
2. Check the shared priority. Status and project show **Mixed values — unchanged**.
3. Press `i` on status, choose **doing** with `j/k`, and press Enter.
4. Press `s` to focus **save changes**, then Enter to save and close.
   Both tasks now have the same status and keep their original projects.

Batch editing exposes **status, priority, and project**. Titles and notes are edited
one task at a time. Space marks individual rows; marks hidden by a filter still
count as targets. The header shows how many marks are hidden.

## Controls

Todo starts in **PANE · NORMAL** with the task list active. Click a pane to
focus it. Input modes such as **PANE · INSERT** keep text editing local.

| Input | Pane navigation |
| --- | --- |
| Shift+H/J/K/L | Move focus left, down, up or right |
| Escape | Cancel the current interaction. A changed draft opens a confirmation. |
| `t` / `d` | Focus Tasks or Details in Normal mode outside the editor |

| Input | Tasks pane |
| --- | --- |
| `o`, `n` or `:new` | Create a task in Insert mode on the title |
| Enter | Review the current task in Normal mode |
| `e` or `:edit` | Resume an open draft or edit the marked tasks, visual range or current task in Normal mode |
| Space | Toggle a mark |
| `V` | Start a range |
| `/` | Filter tasks |
| `s` | Choose the sort order |

| Input | Details pane |
| --- | --- |
| `/` or `?` | Search forward or backward in the selected task's details |
| Enter or Escape | Keep the search or cancel it. Escape after accepting clears the highlights. |
| `n` or `N` | Jump in the search direction or the opposite direction |

| Input | Task form |
| --- | --- |
| Tab / Shift-Tab | Move forward or back, keeping your mode even through Save. An open list accepts its highlighted choice. |
| `j/k` | In Normal mode, move between fields. In an open list, preview a choice. **Leave unchanged** preserves mixed values. |
| `i` or Enter | Start editing the focused field |
| Enter while editing | Finish in place or accept the highlighted choice. In notes, add a line. |
| `:` | Open the command palette in Normal mode |
| `:clear` | Clear the current field |
| `:resetField` | Restore the value the field had when the form opened |
| `s` | Focus **save changes** in Normal mode |
| Enter on Save, click Save or `:wq` | Save and close |
| `:w` | Save and keep the form open |
| `e` or `:edit` | Edit the same draft as JSON in `$EDITOR` |
| Escape | Return to Normal, keeping text and cancelling a pending choice. Press again to close, with a prompt for unsaved edits. |

| Input | Outside forms |
| --- | --- |
| `:navigationKeys` | Change the navigation profile |
| `:` | Open application commands |
| `:theme` | Open the theme picker |
| `:panes` | Open the pane chooser |
| `:q!` or `:forceQuit` | Discard the draft and quit. For a partial search, press Tab to complete the name first. |

| Input | General controls |
| --- | --- |
| Ctrl-g or `:graphics` | Switch text and Kitty buttons in a compatible terminal. Ctrl-g works while typing. |
| `?` | Show contextual help. In Details use `F1` instead. |
| `q` or `Ctrl-c` | Quit from any pane with a prompt for unsaved drafts |
| `y` or `:yank` | In Normal or Visual mode, copy selected rows or the focused row. Other panes copy their content. |

A filter stays open when you click Details. Click Tasks or press `t` to
return, then Enter to accept the query or Esc to restore the previous query
and selection. While typing a filter, `:panes` would edit the query.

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

Two Todo windows can use the same task file. Each checks for changes every
half second and keeps the selected task in view. While you select a range,
refresh waits so the set of tasks under your selection stays put.

- Save different tasks in either window. Todo rereads the file and keeps both
  edits. New tasks receive distinct IDs.
- If the same task changes, a clean editor follows the change. An active edit
  or dirty draft stays open. If you try to save a conflicting draft, copy your
  changes, reopen the task and apply them to the latest version.

Leave the sibling lock file in place. Todo locks briefly at startup and when
saving. If another window holds the lock too long, retry the save. Todo checks
the previous file again before atomically replacing it with a synced temporary
file. Another program can bypass the lock and race that last check. Avoid
editing the JSON directly while Todo is saving.

If saving fails, the editor keeps the draft. Before quitting, copy the changed fields and target IDs or titles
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

Try these [UI settings](../../README.md#configuration) in `myr-todo/ui.myr`
or a file supplied with `--config PATH`.

```myr
app { theme: 'catppuccin-latte', navigationKeys: 'escapeEnter' }
screen tasks { backToParent: false }
pane editor { editor: { enabled: true, open: 'editor', mode: 'auto' } }
pane tasks { sorting: true, filtering: true }
```

With this [navigation profile](../../README.md#try-myr-interactions),
Enter or Space enters a pane and Esc leaves it. Live navigation changes
wait for an active text field or floating editor to finish.

`open: 'editor'` goes directly to JSON when a task form opens. Set
`editor.enabled: false` to disable editor integration. `:editPaneConfig` edits the
focused pane's effective settings. Reloading settings preserves task drafts,
selection and filters. The details pane is omitted on narrow terminals and remains
available through `d` or `:panes`.

## Framework integration

Follow the [batch edit](#try-a-batch-edit) through three files.

1. [The task table](src/views.rs) projects tasks into a `TableModel`.
   `FormSession::open_new()` starts a new draft in Insert mode.
   `open()` starts existing tasks in Normal mode.
   Todo captures the selected IDs when it opens the draft, including
   marks hidden by the filter. `Field::mixed()` represents a field the
   tasks disagree on.
2. [The save handler](src/main.rs) calls `prepare_submission` with
   `SubmissionMode::Changes` for edits. Unchanged fields are omitted,
   while an explicit empty string can clear a value. New tasks use
   `SubmissionMode::All` to include defaults.
3. [The task store](src/model.rs) validates and saves the patch. If a
   close or quit triggered the save, Todo resumes the action from
   `UnsavedChanges<Intent>` only on success. Cancel returns to the draft.

[Screen setup](src/config.rs) supplies the actions and bindings.
`AppSession::start` registers that setup once. Todo marks the editor and
confirmation as temporary panes and updates their availability in `state`
so the pane chooser only offers them when needed.

## Checks

```sh
cargo test --locked
cargo test --locked --no-default-features
```

Use the [batch edit demo](#try-a-batch-edit) to try the form without
changing your task file.
