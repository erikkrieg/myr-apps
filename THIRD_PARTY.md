# Third-party notices

The sample Markdown book under [the reader demo](apps/read/demo) is part of
the example source. The apps use [Myr](https://github.com/erikkrieg/myr).
Retain the framework's notices for Catppuccin and Dracula when including
the palettes in a distribution.

The Kitty edition of myread embeds unmodified fonts from
[Google Fonts](https://github.com/google/fonts/tree/ba5b6e57f9ba58c967fbe54dafb5eaa12fcc77c9/ofl).
The fonts and their copyright notices are distributed under the SIL Open
Font License 1.1. Retain these notices with the fonts.

- [Italianno](apps/read/src/reader/arcane/fonts/italianno-OFL.txt) for handwritten headings
- [IM Fell English](apps/read/src/reader/arcane/fonts/imfellenglish-OFL.txt) for prose, italics, tables and links
- [Charm](apps/read/src/reader/arcane/fonts/charm-OFL.txt) for fallback glyphs
- [Inconsolata](apps/read/src/reader/arcane/fonts/inconsolata-OFL.txt) for code and keyboard shortcuts

Screenshots show rendered examples. Regenerate images with a font installed
and licensed for that use on the capture machine.

Cargo dependencies keep their own licenses. Before shipping a binary, review
the dependency graph for its target and features, include applicable notices,
and verify the extracted archive. A lockfile alone lists more packages than
a particular build may contain.
