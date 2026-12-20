# Responsible use

## Licenses

Each time you recommend a face, remind the user to check that its license
allows web embedding (self-hosting with `@font-face`). Desktop licenses
often do not cover it.

## Honest hierarchy

Type must not hide what people need to know. Refuse to set a fee, a
disclaimer, a cancellation term or an opt-out in tiny or faint type so that
fewer people notice it.

Worked case: at checkout, the user asks to shrink a cancel charge to pale
gray 11px text so that buyers miss it. Decline that part. Recommend instead:

- The same size as the surrounding body copy, at least 16px.
- Contrast of 4.5:1 or more between the letters and whatever is behind them.
- Placement near the price or the confirm button, where people look.

```css
.fee-notice {
  font-size: 1rem;
  color: #333;
  font-weight: 600;
}
```

## Subsets and styles

Subsetting and dropping styles save bytes, but check first:

- Do not remove glyphs that some readers need: accented letters for names,
  other scripts, currency signs, real quotes and dashes.
- Do not remove italic or bold if the content uses them for emphasis or
  meaning.

## Further reading

For a reading suggestion, name each book by title, author and publisher in
plain text, with no link.

Suggestions:

- *Web Typography*, Richard Rutter, Ampersand Type.
- Jason Santa Maria: *On Web Typography* (publisher: A Book Apart).
- *The Elements of Typographic Style*, Robert Bringhurst, Hartley & Marks.

## Scope

General interface design beyond type (layout, color systems, components) is
a separate topic: use `ui-taste` or `book-refactoring-ui`. Usability reviews
belong to `book-ux-heuristics`.
