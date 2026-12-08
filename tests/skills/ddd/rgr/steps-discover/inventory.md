# Use cases: the discover lint and render scripts

Area: `skills/ddd-orchestrate/scripts/steps/ddd-discover/lint.mjs` and `skills/ddd-orchestrate/scripts/steps/ddd-discover/render.mjs`.
The argument parser and the readers of `_args.mjs` are covered in `tests/skills/ddd/rgr/steps-understand-discover/`.
Line numbers refer to the files at commit `56adaa7f7`.

Critical means: a wrong result gives a wrong design artifact, or a wrong verdict of the grammar review that the `ddd-discover` skill tells the author to act on.
`ddd discover lint` always exits 0, but it is the only check of these grammar rules, and the `ddd-discover` skill pairs each conflict hotspot with a downstream note through it.

## `ddd discover lint <discover.json> [--depth light|standard|deep]`

| # | Use case | Inputs | Output | Deciding code | Critical | Tests |
|---|---|---|---|---|---|---|
| L1 | Print the notes and the summary, exit 0 | `discover.json` | 1 `note: <where>: <msg>` line per note, then `lint: <n> notes (...)` | `main` 297 | yes | prints the notes of the mealkit board |
| L2 | Read error | a missing file | message on stderr, exit 0 | `main` 299 | yes | reports a missing file |
| L3 | Usage error | an unknown `--depth` | exit 2 | `SPEC` 292 | no | rejects an unknown depth |
| L4 | Id format | ids of 8 collections; short codes of 5 collections | kebab-case note; `expected a short code like H1` | `lint` 110, 115 | yes: downstream steps use the ids verbatim | 4 tests |
| L5 | Event grammar | `events[].name` | past tense, particle, irregular verb, marked-as word, technical word | `lint` 121, `words` 55 | yes | 4 tests |
| L6 | Event trigger and actor | `triggered_by`, `actor` | time-based note; undeclared actor note with the clock hint | `lint` 133, 140 | yes | 4 tests |
| L7 | Pivotal consistency | `events[].pivotal`, `pivotal_events[]` | missing from list; listed but not true; first or last event; more than 9 | `lint` 145, 150, 155, 163 | yes: decompose cuts boundaries at pivotal events | 5 tests |
| L8 | Event data | `events[].data` | no data note | `lint` 148 | no | 1 test |
| L9 | Sequence order | `events[].sequence`, `phases[]` | duplicate numbers; phase below the earlier phase; empty phase; consecutive numbers | `lint` 165 to 186 | yes: the timeline order is the chain | 4 tests |
| L10 | Command grammar | `commands[]` | not imperative; same name as an event; produces nothing; no actor and no policy; undeclared actor | `lint` 188 to 205 | yes | 4 tests and the mealkit board |
| L11 | Policy grammar | `policies[]` | name not `Whenever`/`When `; empty `then` | `lint` 207 | no | 3 tests |
| L12 | Read model links | `read_models[]` | informs no command; undeclared user | `lint` 215 | no | 2 tests |
| L13 | Hotspot text | `hotspots[]` | near no event; reads like a solution; shorter than 15 characters; none recorded | `lint` 223 to 230 | yes | 4 tests |
| L14 | Downstream notes | `notes_for_downstream[]` | empty text; `for` not later steps (a note from balance may name an earlier step); unknown kind | `lint` 232 to 243 | yes: only these notes reach decompose | 5 tests |
| L15 | Conflict hotspot pairing | `hotspots[kind=conflict]`, `notes_for_downstream[]` | note when no downstream note names the id, quotes the same term or shares 2 content words | `lint` 244, `noteCovers` 75, `quoted` 67, `contentWords` 59 | yes: an unpaired conflict never reaches decompose | 5 tests |
| L16 | Scenarios | `scenarios[]`, depth | too few for the depth; out of timeline order unless `loops`; fewer than 2 events | `lint` 251 to 263 | no | 4 tests |
| L17 | Glossary hygiene | `glossary[]` | context not null; duplicate term in any case; term not on the board (plural stem); no avoid words; fewer than 5 terms | `lint` 265 to 279 | yes: `ddd discover glossary` seeds `glossary.md` from these terms | 5 tests and the mealkit board |
| L18 | Depth bands | `depth`, `--depth` | too few or too many events; the flag wins; an unknown depth uses 10-150 and 1-6 | `lint` 93, 281 | no | 3 tests and the mealkit board |

## `ddd discover render <discover.json> [-o <md>] [--split auto|always|never] [--title <t>] [--stdout]`

| # | Use case | Inputs | Output | Deciding code | Critical | Tests |
|---|---|---|---|---|---|---|
| R1 | Write `event-storm.md` | `discover.json`, `<ddd-dir>/manifest.json` | `event-storm.md` next to `discover.json`; `wrote <abs path> (<n> lines)`; exit 0 | `main` 395 to 416 | yes: it is the human view of the board | writes next to discover.json |
| R2 | Write to `-o` or stdout | `-o`, `--stdout` | the file at `-o`, or the text on stdout | `main` 407, 408 | yes | 2 tests |
| R3 | Errors | missing file, not an object, unwritable output | message on stderr, exit 2 | `main` 403, 404, 411 | yes | 3 tests |
| R4 | Title | `--title`, manifest `title`, no manifest | `# Event storm - <title>`; fallback `project` | `main` 406, `manifestTitle` | no | 2 tests |
| R5 | Timeline per phase | `phases[]`, `events[]`, commands, policies, read models, hotspots | 1 table per phase sorted by phase order and sequence; pivotal and hotspot marks; external or `(no command)` trigger; actor fallback to the command actor; manual policy; empty phase; unphased events | `Board.render` 280 to 301, `phaseTable` 217, `hotspotLines` 244, `ekey` 102 | yes | 7 tests and the mealkit board |
| R6 | Mermaid board | `--split`, event count | 1 board up to 40 events with `auto`, else 1 diagram per phase; stubs for a policy target in another phase or in no phase; a policy target with no event declared after the phases; external system node; label cut at 60 | `Board.diagram` 119, `render` 258, `label` 37 | yes | 7 tests |
| R7 | Summary | all collections, depth | counts, depth band, pivotal list with ids that are not events last | `render` 267 to 278 | yes | 3 tests and the mealkit board |
| R8 | Collection sections | actors, external systems, commands, policies, read models, aggregates, pivotal events, hotspots, scenarios, glossary, assumptions, open questions, notes for downstream, deprecated | 1 table or list per collection; `(none)` markers; aggregates only when present | `render` 308 to 359 | yes | 9 tests and the empty-object snapshot |
| R9 | Plain words | `plain_words` | the filled fields after the title; nothing when it is not an object | `plainWordsBlock` 55, `render` 361 | no | 2 tests |
| R10 | Cell escaping | text with `\|` and a newline | `\|` and a space | `cell` 33 | yes: a raw pipe breaks the table | 1 test |

Check: each export of the 2 files is in a row. `lint.mjs` and `render.mjs` export only `main` and `default` (L1, R1).

## Bugs found

None. The tests pin today's behaviour, and no test needs a fix in the scripts.

Observation, not confirmed as a bug: `label` in `render.mjs` line 41 cuts a label to `limit - 1` characters and adds `...`, so a cut label has `limit + 2` characters. The upstream goldens have no cut label to compare with. Test: `discover render cuts a hotspot label after 59 characters`.
