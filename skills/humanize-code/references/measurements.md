# Measurements

Each measurement has an id. The report and the decision log cite these ids. The numbers in this file are the defaults of `scripts/config.py`. Every output prints the values it used under `config`.

## Function records

The Rust adapter reads each function and method of a file: its qualified name, lines, visibility (`pub` or `private`), parameters, return type, tokens, the delimiter tree of the body (`()`, `[]`, `{}` groups) and the top-level statements of the body. It is a tokenizer, not a full grammar.

A function inside `#[cfg(test)]` or with `#[test]` is a test. A test is measured, but it is never a candidate and never counts as a caller.

## Sweep 1: shape (the working tree only)

- **M1 pair similarity.** Each token becomes `ID` (an identifier), `LIT` (a literal) or itself (a keyword or punctuation). Similarity is the `difflib` ratio of the 2 token sequences. Sweep 1 compares each function of the target file with each function in scope. It skips a function under 40 tokens and a pair whose size ratio is under 0.5. Bands: `same` at 0.9 and over, `gap` from 0.7, `related` from 0.5.
- **M2 unification cost.** The 2 delimiter trees are walked together. Equal parts stay. Each difference is 1 hole. `data_holes`: 1 literal or 1 identifier on each side. `structural_holes`: an expression, a statement or a group. `template_ratio`: the tokens the 2 functions share, over the larger function. Data holes only: 1 function with data parameters. Structural holes: the merged function needs a callback or a flag.
- **M3 signature bucket.** The parameter types, sorted, with names removed and generics renamed, plus the return type. Equal buckets are a tie-break, not a candidate.
- **M4 statement components.** 2 top-level statements are linked when they use the same local name. A parameter that every statement uses does not link. Each connected group is 1 component, with its statements, line spans and names.
- **M5 flag parameters.** A `bool` parameter that the body uses only in an `if`, `match` or `while` condition. M5 lists each call site in scope that passes a literal `true` or `false`.
- **M6 effect set.** Direct effects from token patterns: `fs`, `net`, `process`, `env`, `time`, `random`, `stdio`, `panic` (`unwrap`, `expect`, `panic!`, `unreachable!`; not indexing), `fallible` (`?` or a `Result` return), `async`, `unsafe`, `lock` and `mutates_param` (a `&mut` parameter or `&mut self`).
- **M7 fan-in.** The callers in scope, by name only. `single_caller_private`: private with exactly 1 caller. `pass_through`: the body is 1 call that forwards the parameters. `private_helpers`: the single-caller private functions of 1 caller.
- **M8 size.** Lines, parameter count, bool parameter count, maximum brace nesting depth, statement count.

### Candidate types

| type | made from | meaning |
|---|---|---|
| `unify` | M1 band `same` or `gap`, and M2 template ratio 0.5 or over | 2 functions may be 1 function |
| `split` | M4: 2 or more components of 3 or more statements each | 1 function may have 2 jobs |
| `flag` | M5 | 1 function selects a behavior by a flag |
| `entangled` | M7: a `pub` function with 3 or more private single-caller helpers | the reader must read the helpers together |
| `pass_through` | M7 | a function that only forwards |

`scan` counts the same types for each file of the scope. It counts `unify` pairs inside each file only.

## Sweep 2: evidence (git history and effects)

- **H1 function history.** The commits of each file, oldest first, at most `--max-commits` (400). A function changed in a commit when the hash of its normalised body changed. Names match across versions. A lost name matches a new function with M1 0.8 or over in the same commit (a rename). Merge commits are skipped. `first_seen` is empty when the function is older than the history read.
- **H2 pair co-change** (`unify`). `shared`: commits that changed both. `only_a`, `only_b`. `confidence_a` is `shared` over the changes of a. `age_commits`: file commits since both exist.
- **H3 commit communities** (`split`). Each commit that changed the function is mapped to the M4 components by the local names of the changed statements. A commit that maps to 1 component only is exclusive to it. Confirmed: 2 or more components each have 2 or more exclusive commits. `other_files`: the files those commits also touched.
- **H4 effect relation** (`unify`). `equal`, `subset`, `overlap` or `disjoint`, with the 2 M6 sets.
- **H5 callee overlap** (`unify`). The Jaccard index of the called names of the 2 bodies.
- **H6 hidden partner.** For each function of the target file: up to 3 functions in scope that changed in the same commits 3 times or more, with M1 under 0.5. A clone detector does not find these.
- **H7 purity note.** `pure` when the M6 sets hold nothing or only `fallible`. A pure pair can get a differential test. Version 1 runs no code.

## Readings

Sweep 2 gives each candidate 1 reading. The tier sets the report order: `history`, then `static`, then `low`.

| reading | candidate | rule | tier | proposed outcome |
|---|---|---|---|---|
| `same-duck` | `unify` | H4 `equal`, H5 0.5 or over, `shared` 2 or over | history | extract fully |
| `battery-duck` | `unify` | H4 not `equal` or H5 under 0.5, and `only_a + only_b` over `shared` | history | leave separate, or extract the common core and keep the effect at the edge |
| `young-twin` | `unify` | every other `unify` | low | low priority; judge by M2 only |
| `two-jobs` | `split` | H3 confirmed | history | split |
| `two-shapes` | `split` | H3 not confirmed | low | weak; split only when the names of the parts are obvious |
| `flag-switch` | `flag` | 1 or more literal call sites | static | split by behavior, or keep and record why |
| `flag-variable` | `flag` | no literal call site | low | keep unless the callers pick the value from a constant |
| `hidden-duplicate` | `hidden_partner` | H6 | history | look for 1 piece of knowledge in 2 shapes |
| `entangled` | `entangled` | M7 | static | inline helpers that have no name worth reading |
| `forwarder` | `pass_through` | M7 | static | remove, unless it carries a convention and has 2 or more callers |

`young-twin` is the default of `unify`. It also holds a pair with H4 not `equal` and more shared commits than separate ones. Read H2 for such a pair before you call it young.

## How to read a report

The header gives the scope, the commits read, the files that `--max-commits` cut, and the count of candidates.

**Shape families** come first. A family is 3 or more functions that `unify` pairs link. A `young-twin` pair inside a family has no section of its own. Judge the family as 1 question: is it 1 piece of knowledge, or 1 shape that several jobs share?

Each numbered section is 1 candidate:

- The heading: the number, the reading, the type, and the function names.
- `Where`: the path and the start line of the function in the target file.
- `Proposed outcome`: the default of the reading.
- 1 line for each evidence id, in sorted order (H before M).

Read a `unify` section in this order: M1 and M2 (how alike, and how hard to merge), H4 and H5 (the same effects and calls?), H2 (do they change together?). Read a `split` section: M4 (the parts), then H3 (does history change the parts apart?). The section ends with no verdict. You give the verdict.

The report ends with the reading rules and the limits.

## Guard rows

`guard` compares the before and after versions of the target file. Each row is `metric, scope, before, after, direction`. `scope` is `file` or the qualified name of a function. `direction` is `same`, `changed` or `worse`. Function rows show only the metrics that changed.

A row is `worse` when:

- a shared function (`pub`, or 2 or more callers) gained a parameter or a bool parameter;
- the count of private single-caller helpers went up by more than the count of functions removed;
- the count of `pass_through` functions went up;
- the count of `pub` functions went up;
- the maximum nesting depth of any function went up.

A worse row is a question. Keep the change and say why in the decision log, or undo it.
