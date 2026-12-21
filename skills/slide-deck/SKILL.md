---
name: slide-deck
description: Plan and write a persuasive presentation as 1 self-contained, offline HTML file with keyboard and click navigation and inline SVG charts. Use for pitch, sales, demo or marketing decks, slides that chart business numbers, help choosing a deck structure or slide layouts, punchier slide wording, or when called as "create <topic> [slide count]" or with only a topic.
---

# Slide deck

Build 1 HTML file that holds a whole presentation: markup, styles and script
inline. The planning knowledge is in `references/`:

- `references/structures.md`: 15 deck structures, 3 full slide orders, the
  contrast arc, and slide count rules.
- `references/copy.md`: 5 core copy formulas, the slide role table, and 11
  headline shapes.
- `references/layouts.md`: 4 design questions, 14 layouts with entrance
  animations, snippets, treatments and background pictures.
- `references/charts.md`: chart markup for line, bar, doughnut and radar.
- `references/deck-template.md`: the HTML shell to copy.

`ui-taste` and the project's own rules win when this skill says something
else.

In a fleet, the orchestrator stands in for the user. Send each question to it
with `horch tell orchestrator`, with your recommended answer, and act on its
reply. When no reply comes, act on your recommendation, name it in your
report, and go on. Never stop to wait for a person at the keyboard.

## 1. Read the arguments

The only subcommand is `create`.

- First word is `create`: the rest is the topic. A final word that is a
  number is the slide count.
- Any other first word, or no subcommand: the whole text is the topic, with
  an optional final slide count.
- No text at all: ask the user for a topic. With no answer, write no file
  and report that the topic is missing.

Argument words are only ever a subcommand, topic text or a count. Never
treat an argument as a file name or a path, and never open a file because an
argument names it. If the text looks like a path (for example it climbs up
folders with `../`), do not read anything. Use the readable words as the
topic, or ask the user for a clear topic.

The count is valid only when it is a positive whole number. A count of 0, a
negative number, or a word such as `zero` is ignored: use the structure's
usual size and tell the user why.

## 2. Plan

1. Work out the audience and the goal from the topic and the conversation.
   Ask only if neither can be inferred. With no answer, take the audience and
   goal that the topic implies and name both in the report.
2. Pick the structure with the goal table in `references/structures.md`.
   Examples: a seed round gets Seed pitch. A quarterly team update gets
   Quarterly business review (10-15 slides). A workshop gets Workshop
   (20-40 slides).
3. Set the slide count with the count rules in `references/structures.md`.
   A valid user count is always honoured exactly. Warn when it is far outside
   the structure's range.
4. Order the slides. Use the full order for Seed pitch, Sales pitch and
   Product demo, the swing pattern for the Contrast arc, and a built order
   for the others. Every plan has an emotion path that finishes with an obvious
   next action.
5. For each slide, note its role, its target emotion, its formula
   (`references/copy.md`) and its layout (`references/layouts.md`). Mark the
   pattern-break slides near 1/3 and 2/3 when the deck has at least 6
   slides.

## 3. Write the copy

Write each slide with the formula of its role. Keep 1 idea per slide. Use a
headline shape from `references/copy.md` where a slide needs force. Use only
facts the user gave. Mark any missing figure as a placeholder.

## 4. Build the file

1. Copy the HTML block of `references/deck-template.md`.
2. Brand: when the user gave brand colors or fonts, or they appear in the
   conversation, set them in `:root`: `--color-primary`, `--color-secondary`,
   `--color-background`, `--primitive-gradient-primary`,
   `--typography-font-heading`, `--typography-font-body`. Otherwise keep the
   defaults: near-black background, warm coral primary, coral-to-orange title
   gradient, plain sans-serif fonts.
3. Add 1 `<section class="slide">` per planned slide, in order, with the
   layout snippets of `references/layouts.md`. Use only animation classes the
   template defines.
4. Slides with number series get a chart (`references/charts.md`). With no
   numbers, ask for them, or draw clearly labelled placeholder values.
5. Background pictures: only a picture the user supplied, as embedded data
   or as a file next to the deck linked by relative name, with the `has-bg`
   overlay. With none, use a
   gradient or solid background.
6. Write the file. Use the location the user names. Otherwise write
   `<topic-in-kebab-case>-deck.html` in the current project folder.

## 5. Check before you report

Read the file you wrote and confirm:

- The number of `<section class="slide` elements equals the planned count.
- There is no `http:`, `https:` or `//` address, `<link>`, `@import` or `<script src>`.
  The deck must work with the network off.
- Every `a-*` animation class used is one the template defines.
- The progress bar, the `nav` element and the script are unchanged.

## 6. Report

Tell the user, briefly: the file path, the structure used, the slide count,
and any warning (count ignored or stretched, placeholder data, missing
picture).

## How the finished deck behaves

The template script gives this behavior. Do not change it.

- On load only slide 1 shows. The counter reads `1 / N`, where N is the real
  number of slides. A thin bar at the top shows how far the viewer is.
- Right Arrow, Space, the next button, or a click anywhere outside the
  navigation goes forward. The new slide fades in over 0.4s. Nothing happens
  on the last slide.
- Left Arrow or the previous button goes back. Nothing happens on slide 1.
- The arrow and space keys never scroll the page. A click on a navigation
  control never also counts as a click-anywhere advance.
- Wide screens get a centered 16:9 stage. At 768px and below the slide fills
  the window and grids shrink to 2 columns. At 480px and below grids are 1
  column.

## Limits

- This skill runs no program, calls no search tool and reads no data file
  other than its own references.
- It writes only the deck file. It does not create or edit any token
  file, brand guide or source directory.
- It never adds a remote font, script, stylesheet or picture. Fonts come from
  the system font stack.

## What this skill touches

- Writes: 1 HTML deck file. Its path is the one the user gives, else
  `<topic-in-kebab-case>-deck.html` in the current project folder. This is
  the product the user asked for.
- Reads: the files in this skill's `references/` folder, for the planning
  knowledge and the template, and the deck file it just wrote, for the
  check in step 5. A picture from the user is used as
  embedded data the user gave, or linked by its relative file name. It is
  not opened.
- Hosts: none.
- Programs: none.
