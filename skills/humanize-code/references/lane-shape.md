# Lane S: shape

Question: are 2 functions 1 function? Does 1 function have 2 jobs? Does a flag select a behavior?

`HC` is `python3 -I <skill folder>/scripts/humanize_code.py`. `measurements.md` tells what each id measures.

## Commands

```
HC scan --scope <dir>... [--top N] [--json]
HC sweep1 --file <target> --scope <dir>... --out $WORK/sweep1.json
HC sweep2 --sweep1 $WORK/sweep1.json --repo <git root> --out $WORK/sweep2.json [--max-commits N]
HC guard --before $WORK/before.rs --after <target> --scope <dir>... --out $WORK/guard.json
HC verify_tests_unchanged --repo <git root> --base <commit>
```

- `scan` ranks the files of the scope by candidate count. It shows the line count and its rank beside each count. It counts `unify` pairs inside each file only. It lists the first 20 files, or `--top N`. When it cuts the list, a `note:` line says so, and `listed` in the JSON gives the files listed and the files ranked.
- `sweep1` reads the working tree only. It measures M1 to M8 and writes candidates of 6 types: `unify`, `split`, `flag`, `entangled`, `pass_through` and `per-type-copy`. It lists the M3 signature buckets of the scope. A pair in `similar_pairs` that is close but no `unify` candidate has the reason in `no_candidate`. The report prints such pairs of the band `same`: read them as a question too.
- `sweep2` adds git history (H1 to H3, H6), effect relations (H4, H5) and a purity note (H7). It adds `hidden_partner` candidates, 1 for each pair. It counts the callers of a `pass_through` candidate in the whole workspace (each Rust file that git lists in `--repo`), with the test callers apart. It gives each candidate 1 reading, a tier and a size row. It writes the envelope `{"lane": "S", "candidates": [...]}` with ids `S-001` and on, in report order. Run it before you edit: it stops when a function of `sweep1.json` is gone.
- `guard` compares the before and after versions of the target file. It exits 1 when a row is worse and prints 1 `worse:` line for each such row.
- `verify_tests_unchanged` exits 1 and prints `changed test: <path>` for each test file that changed or was deleted since `--base`, and for each changed line inside `#[cfg(test)]` or `#[test]`. A new test file passes. A change that only adds whole `#[test]` functions passes, also in an existing test module or test file. Every other change to test code is refused: a changed, moved or deleted line, a renamed test, a new helper, `use` or `mod` line. Put a new helper in a new test file, or flag the case for the human.
- Every command exits 2 on a usage or input error, with 1 line on stderr. The copy of the target must end in `.rs`, because the scripts choose the language by the suffix.

## Report header

The header gives the commits read, the files that `--max-commits` cut, and the commits skipped because they changed more than 30 source files. When the target file has fewer than 20 commits or 1 author, it says "History evidence weak". Then history readings rank as static evidence. Write this in the decision log.

## Judge

- `young-twin` is the most common reading of `unify`. Its low priority is normal. Judge it by M2 only, and prefer to leave it.
- `battery-duck`: the pair looks the same and changes for different reasons. Keep the 2 apart, or extract only the pure core and keep the different effect at the edge. An effect difference is a reason to look, not a verdict.
- `diverged-twin`: 1 copy changed alone and the 2 drifted apart. Flag it for the human as a possible missed fix in the other copy.
- `two-jobs` needs 2 or more parts that each have 3 or more exclusive commits. `two-shapes` is weak: split only when you can name each part at once. An M4 split without history is a nomination. The best published static detectors reach 19% to 28% precision.
- `hidden-duplicate`: look for 1 piece of knowledge in 2 shapes. Co-change finds hidden coupling. It does not draw module boundaries. Do not move code between files only because of H6.
- `hidden-duplicate` with support 0 has only the reimplementation signal: the 2 functions call the same functions of the scope. It is static evidence, never history.
- `forwarder`: keep a function that reads a private field. It is an accessor, not a middle man. Callers `unknown` means that code calls a method of this name on a receiver whose type the tool does not know. Search for the name before you remove the function.
- `entangled`: read the helpers with their caller. Inline only the helpers that you cannot understand alone.
- `per-type-copy`: the same trait method in 2 or more impl blocks, with holes that are only type names. Use a generic impl, a blanket impl or `macro_rules!`, or leave it and record the link.

Outcome hints for `unify`, from the clone patterns of Kapser and Godfrey:

- Data holes only (parameterized code): merge into 1 function with data parameters.
- The same call sequence of an API protocol: write 1 local wrapper for the protocol. Do not merge the 2 callers.
- Boilerplate with holes that are only type names: use a generic or a macro, or leave it and record the link.

A run of similar sibling functions or match arms is regular structure. Regular code reads faster than its line count says. "Leave" is a good outcome when the merge needs a flag or a callback (M2 structural holes).

Read each count beside the SIZE row of the candidate: its line count and its rank in the file. Never use an absolute threshold as a verdict.

## Verify

1. Run `sweep1` again to a new output file. Each candidate that you edited is gone, or its reading changed when you run `sweep2` and `report` again. The change must be the effect of the refactoring that you named. Match candidates by type and function, not by id. A history reading stays until a commit holds the edit.
2. Run `guard`. For each worse row, keep the change and write why, or undo it.
3. Run `verify_tests_unchanged` with the commit before your edit as `--base`.

## Guard rows

Each row is `metric, scope, before, after, direction, worse`. `scope` is `file`, `diff` or the qualified name of a function. Function rows show only the metrics that changed. A `callers` row is left out when 1 of its 2 counts is `unknown`. A row is worse when:

- a shared function (`pub`, or 2 or more calls of its name) gained a parameter or a bool parameter;
- the count of private single-caller helpers went up by more than the count of functions removed;
- the count of `pass_through` functions went up;
- the count of `pub` functions went up;
- the maximum nesting depth of any function went up;
- a function body became empty, `todo!()`, `unimplemented!()` or `Default::default()`.

The `diff` rows `hunks` and `mean_gap_lines` are reported, never worse. A large, scattered diff is a reason to check the edit again.
