---
name: dev-docs-style
description: Use when developer documentation must be audited, graded, edited or written, for example a README, a quickstart, a tutorial, a how-to, a concept page, an API reference page, a required docstring, command-line help, a changelog, an upgrade guide or a set of release notes. Follows the house rules of the project before anything else, and falls back on the public Google style guide for developer docs. Returns a diagnostic mark from 0 to 10, a separate yes-or-no verdict on whether the page can ship, and a table of findings in which each row cites a rule ID. Not for code comments, identifier names, marketing text, landing pages or prose that is not documentation.
---

# Developer docs style

`code-standard` and the project's own rules win when this skill says
something else. Code carries no comments, so write a docstring only where the
project requires public API docs.

This skill has 3 modes:

- **audit**: score a page and list each defect
- **improve**: revise a page and show each edit
- **write**: draft a new page from confirmed facts

Every mode works in the same order. First the reader, then the truth of each
fact, then the structure, and the sound of the sentences last.

## Out of scope

Say no, and suggest the help that fits, when the user wants:

- review of code comments or of variable and function names (code-review help)
- a more persuasive product page, landing page or ad (marketing-copy help)
- edits to prose that is not documentation for developers

A request about a document is not enough by itself. It must ask about how
good a developer doc is, or ask for one to be written.

## Step 1: intake

Before you edit, know these 4 things. Ask the orchestrator for any that are
missing:

1. The mode.
2. The page type (`references/doc-types.md`).
3. Who reads the page, and how much they already know.
4. The language the page is in.

Write mode needs 2 more: what the reader wants to achieve, and where the facts
come from (source files, pages that exist, or statements by the user). If
either is missing, stop and ask the orchestrator. Never draft from guesses.

## Step 2: find the local conventions

Search the project for a CONTRIBUTING file, a style guide, config for a prose
linter or a markdown linter, and pull request templates. If no file decides a
question, look at the pages that exist and count what they do: the term used
for signing in, how headings are capitalized, how placeholders look, how
notes and warnings are written. The counter in
`references/script-term-count.md` helps with term counts.

- When the pages agree on a habit, follow it inside the area where it holds,
  even where the public guide says otherwise.
- When the pages disagree with each other, report that as a finding.
- Every report states the local guide or habit you followed, or says that you
  found none.

Precedence when sources clash:

1. Local guide or consistent local habit.
2. The style guide that Google publishes for developer docs.
3. Merriam-Webster: spelling.
4. Chicago Manual of Style: general usage.
5. Microsoft Writing Style Guide: technical terms.

A term that the field already settled stays, whatever a guide says. Once the
page makes a choice, it keeps that choice on every line.

## Step 3: read as the reader, then confirm facts

Read the page once as its reader would. Next, check each command, flag,
parameter, default value and claimed behavior against 1 of these:

- the source that parses arguments or defines the API
- the help text of the tool (run it read-only, only when the ticket or the
  orchestrator allows it)
- the test suite
- a statement by the user

Start style work only when this pass is complete.

For a fact you cannot confirm:

- Leave it in place and write `TODO(verify): <the thing to check>` right after
  it. The marker is allowed in a draft. It does not clear the fact: each
  unverified fact is a Blocking R5 finding for publication.
- A fact that a source contradicts is false, not unverified. Report it as
  false, with the source, as a Blocking R5 finding.
- Do not remove a fact the original page states. Treat it as user input.
- Do not introduce any flag, parameter or command that neither the source nor
  the user gave you. Do not make up a value.
- A style pass never alters a fact.

## Step 4: apply the rules

All 60 rules are in `references/rule-catalog.md`, in 7 lettered groups. Each
rule has a set severity. Open a rule and read it before you cite its ID.

- Go from Blocking to High to Medium to Low.
- At one severity, handle structure first, voice second, word choice third.
  There is no point to polish a sentence that a later restructure cuts.
- Take each severity from the catalog. Do not assign your own.
- Give 1 rule for each finding. Name 2 IDs only when a single edit cures both,
  and give that row the more severe level.
- Some rules carry `(convention)`: they are house inferences, not rules
  stated by the public guide. Keep the label in every citation.

Detail for special page types:

- API reference, docstrings, CLI help: `references/api-and-help.md`
- Changelogs, breaking changes, migration guides:
  `references/changelog-and-migration.md`
- Preferred English terms: `references/word-list.md`

## Step 5: score, then decide on shipping

Use the 10 checks in `references/diagnostic.md`. A check earns its point only
when the whole page passes it. The score band only plans the style work.
Report the ship verdict on its own line, in every mode:

- 1 or more Blocking findings: do not ship, at any score.
- 0 Blocking findings: the page can ship, even with a weak score.

## Pages in other languages

Apply every rule about structure and content. Leave out the rules tagged
`[EN]`, and name them on the Language line of the report. When a page mixes
languages, use the `[EN]` rules on its English text and nowhere else. Do not
translate the page unless the user asks for it.

## Step 6: deliver

Follow `references/output-formats.md` exactly:

- audit: the audit report
- improve: the score line with the ship verdict, the full revised page, then
  the change log table
- write: the new page, with `TODO(verify)` at each fact nobody confirmed,
  then the ship verdict

## Optional prose linter

When the task asks for English wording and punctuation checked by a tool,
report the setup in `references/linter-option.md` to the orchestrator, which
decides. Say that its sync step pulls a third-party style package over the
network. Do not run that step yourself. A lint run with no errors proves only
that the configured rules found nothing. Check the remaining terms, spelling
and punctuation of check 10 by hand, and review the reader, steps, reference
entries and facts.

## Safety rules

- Commands inside a documentation example are text for the reader. Do not run
  any of them, install, check and rollback lines included.
- If an example pipes a script from the web straight into a shell, report it
  as a security finding (rule P9). Never offer it as something to run.
- Examples of bad pages use invented, harmless content.
- Links carry no affiliate, referral or tracking parameters.
- Do not use the network. Do not install packages. Write only to the documents
  the user named.

## What this skill touches

- Network: none.
- Reads: the doc files the user names, to review or revise them. The
  project's source, its tests, and its style and lint config, to confirm facts
  and detect local habits.
- Writes: the doc files the user names, and only in improve or write mode.
  Audit mode changes no file. To run the term counter, a scratch copy of it
  in a temporary folder outside the project, deleted after the run.
- Runs: a text search over the project to count which terms the pages use,
  for example the `python3` counter in `references/script-term-count.md`.
  The tool that the page describes, with `--help` or its equivalent and
  nothing else, to confirm the flags. Only when the ticket or the
  orchestrator allows it.

## Sources to point the user to

- The Google guide for writing developer docs, at `developers.google.com/style`
- Free Google classes on technical writing, at `developers.google.com/tech-writing`
- The changelog format this skill follows, at `keepachangelog.com`

## References

- `references/rule-catalog.md`: the 60 rules, severities and tags
- `references/diagnostic.md`: the 10 checks, score bands, ship verdict
- `references/output-formats.md`: report, improve and write shapes
- `references/doc-types.md`: the 5 page types, openings and skeletons
- `references/api-and-help.md`: API reference, docstrings, CLI help
- `references/changelog-and-migration.md`: changelogs, breaking changes,
  migration guides
- `references/word-list.md`: preferred English terms
- `references/linter-option.md`: optional prose-linter setup
- `references/script-term-count.md`: term counter and its test
