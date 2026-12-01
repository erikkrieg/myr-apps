# A small library of journeys

Welcome to **myread**. This is a book you can explore with your keyboard: turn a page, enter its links, and follow a trail into another document.

Visit the [field guide](field-guide.md) or step into the [observatory](observatory.md). You can also jump ahead to [reading notes](#reading-notes).

## Find your rhythm

While the page is not entered, **h** turns back and **l** turns forward. The terminal determines how much fits on a page. Resize it and your place stays with the text.

Press **Enter** to focus links. Use h/l to move through them in reading order, or j/k to move between lines. Enter follows the highlighted link. Escape returns to page turning.

> A page turn is not a new screen. A link is a new visit. Back brings you to the place you left.

Use **Ctrl-o** for Back and **Ctrl-f** for Forward. Escape at screen level returns to the library. The contents pane opens with **c** or `:contents`.

## Reading notes

The reader understands paragraphs, headings, lists, emphasis, code, and local Markdown links. Links are underlined; only the focused link receives the selection highlight.

- [Walk the field guide](field-guide.md#on-the-ridge)
- [Visit the observatory](observatory.md#night-watch)
- [Return to the beginning](#a-small-library-of-journeys)

The documents are synthetic examples. Open a directory or a Markdown file on the command line to read your own material.

## A little room to breathe

A long document becomes a sequence of pages. It is not necessary to scroll a paragraph one line at a time. At the end of a page, leave link focus with Escape and turn forward with l.

A wider terminal gives each paragraph more room. A shorter terminal produces more pages. The page numbers may change, but the reader keeps a position in the document rather than treating a page number as permanent.

```rust
// A location belongs to a document, not a terminal size.
let reading_place = document.position();
```

Try `:theme` to preview a different palette. The reader uses Myr accents for headings, links and code. Theme changes leave the reading position alone.
