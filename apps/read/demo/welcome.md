# A small library of journeys

Welcome to **myread**. Turn a page, follow a link and find your way back without losing your place.

Visit the [field guide](field-guide.md) or step into the [observatory](observatory.md). You can also jump ahead to [reading notes](#reading-notes).

## Find your rhythm

Press **l** to turn the page and **h** to go back one page. Resize the terminal and your place stays with the text.

Press **n** for the next link and **N** for the previous one. Try selecting the observatory above. Press **Enter** to follow the link, then **Esc** to come back.

> Esc retraces your visits. You can turn as many pages as you like between visits.

Use **Ctrl-f** to go forward again. Press **b** for the library, **c** for contents or **?** to see the current controls.

## Reading notes

The reader understands paragraphs, headings, lists, emphasis, code, and local Markdown links. Links are underlined; only the focused link receives the selection highlight.

- [Walk the field guide](field-guide.md#on-the-ridge)
- [Visit the observatory](observatory.md#night-watch)
- [Return to the beginning](#a-small-library-of-journeys)

The documents are synthetic examples. Open a directory or a Markdown file on the command line to read your own material.

## A little room to breathe

A long document becomes a sequence of pages. Press **l** to read on. The first link on the new page is ready to follow.

A wider terminal gives each paragraph more room. A shorter terminal produces more pages. The reader remembers your position in the document as the page numbers change.

```rust
let reading_place = document.position();
```

Try `:theme` to preview a different palette. The reader uses Myr accents for headings, links and code. Theme changes leave the reading position alone.
