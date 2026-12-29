# Myr Todo

[All apps](../../README.md#choose-an-app) · [Source](src/main.rs)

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

![Batch-editing two tasks: status is shared, priority has mixed values, and project is empty.](docs/todo.png)

## Run

From the repository root, use [Rust or the Nix shell](../../README.md#run)
to launch the disposable demo.

```sh
cd apps/todo
cargo run --locked -- --demo --no-config
```

The demo contains six synthetic tasks. Edits stay in memory. To keep your own tasks,
omit `--demo`:

```sh
cargo run --locked
```

With `--no-config` alone, Todo still opens your task file.

## Try a batch edit

1. In the tasks pane, press `V`, `j`, and `e` to edit two tasks.
2. The editor shows the number of selected tasks. Shared values appear in their
   inputs; different values show **Mixed values — unchanged**.
3. Press `i` on status, choose with `j/k`, and press Enter.
4. Press `s` to save and close. Only the changed fields apply to both tasks.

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

| Input | Details pane |
| --- | --- |
| `/` or `?` | Search forward or backward in the selected task's details |
| Enter or Escape | Keep the search or cancel it. Escape after accepting clears the highlights. |
| `n` or `N` | Jump in the search direction or the opposite direction |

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
| `:navigationKeys` | Change the navigation profile |
| `:` | Open application commands |
| `:theme` | Open the theme picker |
| `:panes` | Open the pane chooser |
| `:q!` or `:forceQuit` | Discard the draft and quit. For a partial search, press Tab to complete the name first. |

| Input | General controls |
| --- | --- |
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

Use `:navigationKeys escapeEnter` to select a pane before entering it with
Enter or Space. Escape leaves the pane. Use `:navigationKeys hl` for parent
and open, or `:navigationKeys shiftHjkl` for the default. The choice is saved in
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
| Save, discard and cancel decisions | Confirmation widget and floating panes |
| When the editor and confirmation are available | `PaneControls` routes focus, clicks, Help and Commands |
| Details content | `TextView` handles scrolling, search, match navigation and copying. Each new selection starts with a fresh `ScrollState`. |

[Todo](src/main.rs) implements `ConfiguredApplication` for one screen.
A standalone `ScreenSession` keeps focus, bindings and layout together.
[Todo's entry point](src/main.rs) calls `terminal::run` to bind widgets and
watch for changes. Myr reuses Todo's screen setup and selector to check
each candidate. `on_quit` checks the draft and
calls `AppSession::finish` only when Todo can exit.

[The pane catalog](src/config.rs) uses `TableOptions::filter_sort_settings`
to expose just filtering and sorting. Todo picks the footer actions for
each mode. `ActionCatalog::hint_line` resolves their current keys and fits
whole hints into the available space. `PaneWidgets::action_availability`
blocks editing when the list has no selection. A marked task still counts
even if the filter hides it.

Todo updates `Focus::set_available` in `state` so even a resize keeps
the editor out of the pane chooser until a draft exists.
Myr's `UnsavedChanges<Intent>` holds the requested action while the prompt
is open. Todo validates and writes
the draft before continuing on Save. Cancel returns to the previous pane.
`Command::force_quit()` requires the complete name or alias.
The [editor](src/views.rs) handles
`:` locally so its form commands take precedence over the app palette.

See [app save policy](src/main.rs) and
[task storage](src/model.rs). The task model does not depend on Myr. A batch draft
uses `Field::mixed()` and `FormSession::prepare_submission(SubmissionMode::Changes)`.
New tasks use `SubmissionMode::All` to include unchanged defaults. Every save path
uses the same readiness check; task validation and atomic persistence stay in Todo.
Untouched batch fields are omitted, while explicit empty strings clear a value.

## Checks

```sh
cargo test --locked
```

Use the [batch edit demo](#try-a-batch-edit) to try the form without
changing your task file.
