---
name: slide-deck
description: Plan and write a persuasive presentation as 1 self-contained, offline HTML file with keyboard and click navigation and inline SVG charts. Use for pitch, sales, demo or marketing decks, slides that chart business numbers, help choosing a deck structure or slide layouts, punchier slide wording, or when called as "create <topic> [slide count]" or with only a topic.
---

# Slide deck

Goal: turn a topic into 1 HTML file that holds a whole persuasive
presentation (markup, styles and script inline) and works with the network
off.

Done when: the deck file exists at the path of step 4, every check of step 5
holds (or the report names the one that does not), and the report of step 6
is given.

The planning knowledge is in `references/`:

- `references/structures.md`: deck structures, full slide orders, the
  contrast arc, and the slide count rules.
- `references/copy.md`: copy formulas, the slide role table, headline shapes
  and the writing rules.
- `references/layouts.md`: design questions, layouts with entrance
  animations, snippets, treatments, background pictures and the fit budget.
- `references/charts.md`: chart markup for line, bar, doughnut and radar.
- `references/deck-template.md`: the HTML shell to copy.

If the skill `ui-taste` is loaded in your session, or your task comes with
the project's own design rules, they win over the visual defaults here. With
neither, use this skill as written.

Questions: whoever gave you the task is who you ask, a person or another
agent (in a horch fleet: `horch tell orchestrator "QUESTION: <text>"`). Ask
each question once, with your recommended answer, and go on with the steps
that do not need the answer. If no answer has come when you need it, or
there is nobody to ask, act on your recommendation and record the question
and your choice in the report. Never stop to wait.

## 1. Read the arguments

The only subcommand is `create`.

- First word is `create`: the rest is the topic. A final word that is a
  number is the slide count.
- Any other first word, or no subcommand: the whole text is the topic, with
  an optional final slide count.
- No text at all: ask for a topic. With no answer, write no file and report
  that the topic is missing.

Argument words are only ever a subcommand, topic text or a count. Never
treat an argument as a file name or a path, and never open a file because an
argument names it. If the text looks like a path (for example it climbs up
folders with `../`), do not read anything. Use the readable words as the
topic, or ask for a clear topic.

Which counts are valid, and what to do with one that is not, is in "Slide
count" of `references/structures.md`.

Check: you hold a topic, and a count or the reason there is none.

## 2. Plan

What the plan must achieve: each slide lands 1 idea and 1 feeling, the deck
builds tension and releases it into 1 next action, and color and motion
support the point and do not decorate. The structures, formulas, layouts and
entrances in `references/` are starting points that serve this. You decide
when the content calls for something else (another order, no formula, a
different layout or entrance). The requester decides the topic, the
audience, the facts, the brand and the slide count.

1. Work out the audience and the goal from the topic and the conversation.
   Ask only if neither can be inferred. With no answer, take the audience and
   goal that the topic implies and name both in the report.
2. Pick the structure with the goal table in `references/structures.md`.
   Examples: a seed round gets Seed pitch. A quarterly team update gets
   Quarterly business review. A workshop gets Workshop.
3. Set the slide count with "Slide count" in `references/structures.md`.
4. Order the slides. Use the full order for Seed pitch, Sales pitch and
   Product demo, the swing pattern for the Contrast arc, and a built order
   for the others. Every plan has an emotion path that finishes with an obvious
   next action.
5. For each slide, note its role, its target emotion, its formula if it has
   one (`references/copy.md`) and its layout (`references/layouts.md`). In a
   deck of at least 6 slides, mark the pattern-break slides: a pattern-break
   slide is a full-bleed slide (gradient background) that interrupts the
   visual rhythm, usually 1 near the 1/3 point and 1 near the 2/3 point.

Check: the plan lists every slide, has the count of step 3, and ends on a
next action.

## 3. Write the copy

Keep 1 idea per slide and follow the writing rules of `references/copy.md`.
The formulas are for the persuasive slides: write those with the formula of
their role. A slide with no role in the role table (team, market size,
agenda, risks) takes no formula: see the line under that table. Use a
headline shape where a slide needs force. Use only facts the user gave. Mark
any missing figure as a placeholder.

Check: every planned slide has copy, and no figure, customer or quote is
invented.

## 4. Build the file

Fixed: the progress bar, the `nav` element, the script (it gives the
navigation, the counter, the progress bar and the charts), the `@media`
rules and the offline rule of step 5. Free: the `:root` values, the slide
markup, and extra CSS in the file's `<style>` for a layout, a tone or an
entrance the template does not cover (for example a plain agenda slide), as
long as it uses the template variables. A new `a-*` entrance class needs its
rule and its `@keyframes` in the same `<style>`.

1. Copy the HTML block of `references/deck-template.md`.
2. Brand: when the user gave brand colors or fonts, or they appear in the
   conversation, set them in `:root`: `--color-primary`, `--color-secondary`,
   `--color-background`, `--primitive-gradient-primary`,
   `--typography-font-heading`, `--typography-font-body`. Otherwise keep the
   defaults: near-black background, warm coral primary, coral-to-orange title
   gradient, plain sans-serif fonts.
3. Add 1 `<section class="slide">` per planned slide, in order, starting
   from the layout snippets of `references/layouts.md`. Keep each slide
   inside the fit budget there: you cannot render the file to look.
4. Slides with number series get a chart (`references/charts.md`). With no
   numbers, ask for them, or draw clearly labelled placeholder values.
5. Background pictures: only a picture the user supplied, as embedded data
   or as a file next to the deck linked by relative name, with the `has-bg`
   overlay. With none, use a gradient or solid background.
6. Write the file. Use the location the user names. Otherwise write
   `<topic-in-kebab-case>-deck.html` in the current project folder.

Check: the file exists at that path.

## 5. Check before you report

Read the file you wrote and confirm:

- The number of `<section class="slide` elements equals the planned count.
- Nothing in the file is loaded from the network: no `src`, `href`, `url()`
  or `@import` that points at a remote address, no `<link>`, no
  `<script src>`. Text inside a `data:` URL does not count, and an address
  shown as plain text is allowed. The deck must work with the network off.
- Every `a-*` animation class used has its rule and `@keyframes` in the
  file's `<style>`.
- The progress bar, the `nav` element, the script and the `@media` rules
  are unchanged.
- Every slide has 1 idea and a headline of about 8 words or fewer.
- Every figure, customer and quote comes from the user or carries the
  `[PLACEHOLDER: ...]` mark, and a chart with placeholder values says
  `Placeholder data`.
- The last slide names 1 concrete next action.
- No slide is over the fit budget of `references/layouts.md`.

When a check fails, fix the file and read it again. After 2 rounds of fixes,
stop: keep the file and name the check that still fails in the report.

## 6. Report

Tell the user, briefly: the file path, the structure used, the slide count,
and any warning (count ignored or stretched, placeholder data, missing
picture, an assumed audience or goal, a question you answered yourself, a
check that still fails).

## What this skill touches

- Writes: 1 HTML deck file, at the path of step 4. This is the product the
  user asked for. It creates or edits no token file, brand guide or source
  directory.
- Reads: the files in this skill's `references/` folder, for the planning
  knowledge and the template, and the deck file it just wrote, for the
  check in step 5. A picture from the user is used as embedded data the
  user gave, or linked by its relative file name. It is not opened. No
  search tool is called and no other data file is read.
- Hosts: none. Fonts come from the system font stack.
- Programs: none.
