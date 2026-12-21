# Measurements of lane S

Each measurement has an id. The report and the decision log cite these ids. The numbers in this file are the defaults of `scripts/config.py`. Every output prints the values it used under `config`. `sources.md` gives the source of each number, or marks it `unsourced`.

## Function records

The Rust adapter reads each function and method of a file: its qualified name, lines, visibility, parameters, return type, the trait of its `impl` block, tokens, the delimiter tree of the body and the top-level statements. It is a tokenizer, not a full grammar.

A function inside `#[cfg(test)]` or with `#[test]` is a test. A test is measured. It is never a candidate, never counts as a caller, and is not in the M1 comparison population.

## Sweep 1: shape (the working tree only)

- **M1 pair similarity.** Each token becomes `ID`, `LIT` or itself. Similarity is the `difflib` ratio of the 2 token sequences. It skips a function under 40 tokens and a pair whose size ratio is under 0.5. Bands: `same` at 0.9 and over, `gap` from 0.7, `related` from 0.5. The bands come from BigCloneBench categories and are not calibrated for this ratio. `alpha_equal` comes first: the 2 bodies hash equal after local names are renamed by first use and free names are kept.
- **M2 unification cost.** The 2 delimiter trees are walked together. Each difference is 1 hole. `data_holes`: 1 literal or 1 identifier on each side. `structural_holes`: an expression, a statement or a group. `template_ratio`: the shared tokens over the larger function. Wrangler uses 0.8 by default. The split into data and structural holes is not validated.
- **M3 signature bucket.** The parameter types, with tuple parameters flattened into their fields, sorted, names removed and generics renamed, plus the return type. A filter and a tie-break, not a candidate. Read the buckets of the scope before you write a new helper: a short list of existing signatures doubled self-reuse in 1 benchmark.
- **M4 statement components.** 2 top-level statements link when they use the same local name. Each connected group is 1 component. M4 generates candidates. It is not a cohesion score.
- **M5 flag parameters.** A `bool` parameter that the body uses only in a condition, with each call site in scope that passes a literal. Fowler: split when the caller must pick the behavior; keep the flag when the function can derive it. Metz adds a flag or a callback as the first step of a wrong merge. The literal-call-site test matches Ruff FBT003. Clippy `fn_params_excessive_bools` counts declarations, with a default maximum of 3.
- **M6 effect set.** Direct effects from token patterns: `fs`, `net`, `process`, `env`, `time`, `random`, `stdio`, `panic`, `fallible`, `async`, `unsafe`, `lock` and `mutates_param`. A call to a function with an effect does not add that effect.
- **M7 fan-in.** The callers in scope. `self.f()`, `Type::f()`, `module::f()` and `f()` reach a function. `x.f()` reaches none, because the type of `x` is not known: `callers` of each method `f` is then `unknown`. `name_matches` counts the callers by name only. `sweep2` counts the callers of a `pass_through` candidate in the whole workspace, with `test_callers` apart. `single_caller_private`, `pass_through` (the body is 1 call that forwards the parameters) and `private_helpers`. These counts, and the exemption for 2 or more callers, are inference. No study tests them.
- **M8 size.** Lines, parameters, bool parameters, maximum nesting depth, statements.

### Candidate types

| type | made from | meaning |
|---|---|---|
| `unify` | M1 band `same` or `gap`, and M2 template ratio 0.5 or over | 2 functions may be 1 function |
| `split` | M4: 2 or more components of 3 or more statements each | 1 function may have 2 jobs |
| `flag` | M5 | 1 function selects a behavior by a flag |
| `entangled` | M7: a `pub` function with 3 or more private single-caller helpers (inference) | the reader must read the helpers together |
| `pass_through` | M7 | a function that only forwards |
| `per-type-copy` | the same trait method in 2 or more impl blocks, with M2 holes that are only type names | 1 generic or macro may replace the copies |

## Sweep 2: evidence (git history and effects)

- **H1 function history.** The commits of each file, at most `--max-commits` (400). A function changed when the hash of its body changed. A lost name matches a new function with M1 0.8 or over in the same commit. Merge commits are skipped. `git log --follow` follows 1 path only: a function that moved from another file loses its earlier history.
- **H2 pair co-change** (`unify`). `shared`, `only_a`, `only_b`, `confidence_a` and `confidence_b`. `diverged` lists commits that changed 1 copy alone after both existed and lowered M1.
- **H3 commit communities** (`split`). Each commit is mapped to the M4 components by the local names of the changed statements. Confirmed: 2 or more components each have 3 or more exclusive commits. HIST validated this rule at class level only, on 14 Divergent Change instances in 8 Java projects. The rule for blocks of 1 function is not validated.
- **H4 effect relation** (`unify`). `equal`, `subset`, `overlap` or `disjoint`, which side has more effects, and the effect kinds that differ.
- **H5 callee overlap** (`unify`). The Jaccard index of the called names, and a reimplementation signal: 1 function calls 80% or more of the 3 or more scope functions that the other calls, and does not call the other. Only a resolved call counts (M7), so a shared `push` or `insert` is no signal.
- **H6 hidden partner.** Up to 3 functions in scope with support (commits that changed both) 3 or over, confidence 0.3 or over in 1 direction, and M1 under 0.5. A reimplementation (H5) also counts, as static evidence. Each pair is 1 candidate. Test files are not partners.
- **H7 purity note.** `pure` means that the M6 patterns found no direct effect. It does not prove purity. A property test can run both functions on generated input and shrink a failure. It finds a counterexample or finds none. It never proves equivalence.
- **Sameness ladder** (`unify`). The highest rung that the pair reached: signature bucket, alpha hash, effects equal, testable as pure. No rung means "equivalent".
- **SIZE.** The line count of the candidate and its rank by lines among the functions of the file.

H2 and H6 skip a commit that changes more than 30 source files (code-maat, Zimmermann). A limit of about 8 is an open question.

## Readings

| reading | candidate | rule | tier | proposed outcome |
|---|---|---|---|---|
| `same-duck` | `unify` | H4 `equal`, H5 0.5 or over, `shared` 2 or over | history | extract fully |
| `battery-duck` | `unify` | H4 not `equal` or H5 under 0.5, and `only_a + only_b` over `shared` | history | leave separate, or extract the core and keep the effect at the edge |
| `diverged-twin` | `unify` | H2 `diverged` not empty | history | flag for the human |
| `young-twin` | `unify` | every other `unify` | low | judge by M2 only |
| `two-jobs` | `split` | H3 confirmed | history | split |
| `two-shapes` | `split` | H3 not confirmed | low | split only when the names of the parts are obvious |
| `flag-switch` | `flag` | 1 or more literal call sites | static | split by behavior, or keep and record why |
| `flag-variable` | `flag` | no literal call site | low | keep unless the callers pick the value from a constant |
| `hidden-duplicate` | `hidden_partner` | H6 | history when support and confidence reach their limits, static when only the reimplementation signal holds | look for 1 piece of knowledge in 2 shapes |
| `entangled` | `entangled` | M7 | static | read the helpers with their caller; inline those you cannot understand alone |
| `forwarder` | `pass_through` | M7 | static | remove, unless it reads a private field, or carries a convention and has 2 or more callers |
| `per-type-copy` | `per-type-copy` | type-name holes only | static | a generic impl, a blanket impl or `macro_rules!`, or leave and record the link |

The tier sets the report order: `history`, then `static`, then `low`. Weak history ranks `history` readings as `static`. These readings are heuristics. No study validates them as a combined score.

## How to read a report

Shape families come first: 3 or more functions that `unify` pairs link. Judge a family as 1 question: is it 1 piece of knowledge, or 1 shape that several jobs share?

Read a `unify` section in this order: M1 and M2, then H4 and H5, then H2. Read a `split` section: M4, then H3. The section ends with no verdict. You give the verdict.

## Limits of the evidence

- The agent numbers come from Java benchmarks, single-file programs and 1 model.
- H1 accuracy is not measured on Rust. The closest result, CodeShovel on Java, found 90% complete histories.
- The effect-relation evidence comes from Java class overrides. In Java the effect sets of overrides differ in most pairs (Maddox 2018). No study measures it for Rust.
- 33% to 71% of sampled clones were rated beneficial. 64% to 69% of clone genealogies could not be removed with standard refactorings.
- No validated depth metric exists. The ratio of cargo-coupling uses unsourced constants and inputs it does not read. The nearest validated measure is the share of internal code.
- Optional cross-checks for Rust: jscpd v5 (`--similarity`) and similarity-rs (beta). PMD CPD finds only exact Rust copies. The skill needs no install.
