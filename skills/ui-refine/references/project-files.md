# Project files: `init`, `document` and their formats

Two files at the project root carry project knowledge between agents:

- `PRODUCT.md`: product truth. Who it is for, what it does, what it must never claim.
- `DESIGN.md`: the visual system. Tokens and how they are used.

Keep them apart. A color, font or look decision never goes in `PRODUCT.md`.

## `init` (alias `teach`): write `PRODUCT.md`

### When `PRODUCT.md` does not exist

1. Scan the repository first: docs, page copy, brand assets, user roles, routes, and signs of the target platform (web build files, Xcode projects, Gradle files).
2. Interview the user in up to 3 rounds. Ask a few focused questions per round, at most 3. Ask about:
   - the users and their situation;
   - the purpose of the product;
   - how it is positioned against the alternatives;
   - constraints (legal, technical, time);
   - evidence on hand (numbers, quotes, awards) that copy may cite.
3. Ask nothing about color, fonts or visual style.
4. Do not create the file before at least 1 round of real answers. With no answer, follow **Headless run** below.
5. Write confirmed facts only. Put each undecided item in an **Open decisions** list, clearly marked.

### If `PRODUCT.md` is already present

Find out from the user which parts are stale or absent, and edit those parts alone. With no answer, judge staleness from the repository and mark each changed fact `(inferred)`. Replace the whole file only after the user agrees.

In both cases, `init` leaves `DESIGN.md` alone. It never creates that file.

### Headless run

If nobody can answer, infer facts from the explicit brief. Mark each one `(inferred)` inside the file. Say in your first reply that the file holds inferred facts.

### `PRODUCT.md` format

Plain Markdown. Use the sections below in this order. Leave out a section that has no content.

| Section | Content |
|---|---|
| Platform | Exactly one of `ios`, `android`, `adaptive`, `web`, with nothing else on the line |
| Stack | For a new project only: the chosen framework and tools |
| Users | Who they are and their situation |
| Purpose | What the product does for them |
| Positioning | How it differs from the alternatives |
| Operating context | Where, when and on what devices it is used |
| Capabilities and constraints | What it can do and the limits it must respect |
| Brand commitments | Promises and wording rules the brand keeps |
| Evidence | Facts and proof copy may cite |
| Principles | Product decisions that guide trade-offs |
| Accessibility | The target level and any special needs |

## `document`: write `DESIGN.md` from the code

### When `DESIGN.md` exists

Show the current file. Ask the user to pick **refresh** (update values from code), **overwrite** (write a new file) or **merge** (add what is missing, keep the rest). With no answer, pick **merge**: it keeps every existing line.

### Steps

1. Collect real tokens. Check these sources, highest priority first:
   1. CSS custom properties
   2. the theme config of a utility CSS framework
   3. CSS-in-JS theme objects
   4. design token files
   5. the core components
   6. the global stylesheet
   7. computed styles from a browser, if the harness has a browser tool
2. Draft the frontmatter with only these groups: `colors`, `typography`, `rounded`, `spacing`, `components`.
3. Never invent a token or a component that is absent from the code.
4. Use no more than 2 question rounds to get the words the code cannot give: a named guiding metaphor, the mood, names for the colors, and the approach to depth.
5. Write the body under the fixed headings below.

### `DESIGN.md` format

Optional YAML frontmatter of tokens, followed by no more than 8 sections, always ordered like this:

1. Overview
2. Colors
3. Typography
4. Layout
5. Elevation & Depth
6. Shapes
7. Components
8. Do's and Don'ts

The frontmatter sets the rule. Body text explains it. Keep any section with another name that is already in the file.

Frontmatter groups:

| Key | Holds |
|---|---|
| `colors` | Named color tokens. Slugs describe the role, for example `ink-muted`, `surface-raised`. |
| `typography` | Named text styles. |
| `rounded` | Corner radius tokens. |
| `spacing` | Spacing tokens. |
| `components` | Component tokens (below). |

Keys of one text style in `typography`:

| Key | Meaning |
|---|---|
| `fontFamily` | Typeface name or stack |
| `fontSize` | Glyph size, as a length |
| `fontWeight` | Stroke weight, as a number |
| `lineHeight` | Baseline-to-baseline distance |
| `letterSpacing` | Extra space between letters, often in `em` |
| `fontFeature` | OpenType features, for example tabular figures |
| `fontVariation` | Axis values of a variable font |

A component in `components` may set only these keys: `backgroundColor` (fill), `textColor` (text and icon ink), `typography` (the name of a style), `rounded`, `padding`, `size`, `height` and `width`. A value can point to a primitive token with a braced path such as `{colors.ink-muted}`. For a state such as hover, add a second component key next to the base one, named with the state at the end: `button-primary` and `button-primary-hover`.

Example:

```yaml
---
colors:
  surface-base: "#faf8f5"
  ink-strong: "#1c1a17"
  accent-ember: "#c8512b"
typography:
  body:
    fontFamily: "Source Serif 4, Georgia, serif"
    fontSize: 1.0625rem
    fontWeight: 400
    lineHeight: 1.6
rounded:
  soft: 6px
spacing:
  step-3: 0.75rem
components:
  button-primary:
    backgroundColor: "{colors.accent-ember}"
    textColor: "{colors.surface-base}"
    rounded: "{rounded.soft}"
  button-primary-hover:
    backgroundColor: "{colors.ink-strong}"
---
```

## Maintenance

Check that both files still follow the formats above. Do nothing else for upkeep.
