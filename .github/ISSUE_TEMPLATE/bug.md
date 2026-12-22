---
name: Bug report
about: Reproduce a problem in one of the six apps
---

**Possible vulnerability?** Stop here and follow SECURITY.md privately.
Use fictional data only. Omit private settings, paths, logs and recordings.

## What happened?

Describe what you expected and what you saw instead.

## Smallest reproduction

Name the app and give a command using its sample data or a temporary
fictional file. Include the starting pane and mode, then the exact keys,
clicks or resize. Use `--demo` for Monitor and Todo. With `--no-config`
alone, Todo still opens your task file.

## Environment

Fill in the relevant lines and remove the rest.

- [ ] Apps revision and Myr revision from the app's `Cargo.lock`
- [ ] OS and architecture, Rust version, build method
- [ ] Terminal, columns × rows and multiplexer if relevant
- [ ] Navigation profile and whether it happens with default UI settings
