# Get help with Myr apps

Start with the [sample commands](README.md) to isolate a problem from your
own settings and documents. These guides explain each app's controls.

| App | Where to look |
| --- | --- |
| [Monitor](apps/monitor/README.md) | Demo readings, layouts and sampling |
| [Files](apps/files/README.md) | Previews, bookmarks and opening files |
| [Todo](apps/todo/README.md) | Selection, bulk edits and saving |
| [myread](apps/read/README.md) | Links, navigation and reading history |
| [Paint](apps/paint/README.md) | Editing, save conflicts and exports |
| [myrsweeper](apps/sweeper/README.md) | Controls and repeatable boards |

**Use fictional data.** `--no-config` skips UI settings. Todo still opens its
task file unless you use `--demo` or specify a separate file. Monitor needs
`--demo` to avoid live sampling. Use a temporary documents directory for Paint.
For layout questions, try the [example layouts](README.md#configuration).

## Where to ask

Start here for an app's behavior, files, defaults or compatibility with the
[locked Myr revision](docs/release-policy.md). Start in
[Myr](https://github.com/erikkrieg/myr) for a reusable widget, language,
CLI, server or Neovim problem. If unsure, report it once in the repository
where you can reproduce it.

If Issues is available, search for the symptom first. For a non-sensitive
question or bug, include the app, both revisions, sample command, terminal
size, navigation profile and steps. Use the [bug template](.github/ISSUE_TEMPLATE/bug.md)
for expected and actual results or the [proposal template](.github/ISSUE_TEMPLATE/proposal.md)
for a new workflow.

For suspected vulnerabilities, use [private reporting](SECURITY.md).
For conduct concerns, see the [code of conduct](CODE_OF_CONDUCT.md).
