# Independent Myr applications

- Consume Myr through its Git dependency; do not use workspace internals or path patches.
- Keep sampling and domain data in the app. Use Myr for panes, focus, modal input and configuration.
- Layouts use equal cells, spans and terminal-size conditions. No tracks, gaps or nested groups.
- Keep metrics read-only. Use synthetic data for committed screenshots and tests.
- Use one pinned Nix shell and serial Cargo commands with two jobs. Never copy build targets.
- Review and commit coherent changes. Record framework friction as observations, not approved features.
