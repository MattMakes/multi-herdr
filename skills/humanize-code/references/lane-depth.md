# Lane A: depth

Question: is this module deep? Is its interface small for what it hides?

## Command

```
LA analyze --file <rust file> --scope <dir>... --repo <git root> --out $WORK/a.json
```

- `LA` is `python3 -I <skill folder>/lanes/depth/depth_lane.py`.
- `--scope` takes 1 or more folders. The target file is always in the population.
- Output paths are relative to the git root of `--repo`. The only subprocess is `git`.
- Exit 0: the output is written. Exit 2: a usage error, a file that is not Rust, a missing scope folder, or `--repo` outside git. Each error is 1 line on stderr.
- Output: `{"lane": "A", "file", "scope", "numbers": {"A1".."A7"}, "candidates", "thresholds", "notes"}`. Ids are `A-001` and on.

## Numbers

The numbers are a panel. They are never 1 score. No validated depth metric exists.

- **A1 interface size.** The `pub` items (functions, struct, enum, trait, type, union, const, static), the parameters of `pub` functions (no `self`), and the `pub` fields plus enum variants.
- **A2 body size.** The non-test tokens that are not function signatures. `depth_ratio` is A2 over the tokens of the `pub` signatures. Visibility words are not counted, so an item that becomes private does not lower A2. It shows `depth_rank` (1 is the lowest) of `files_ranked`, and the line count. Never read the ratio alone: it grows with module size.
- **A3 forwarders.** The share of `pub` functions whose body is 1 forwarding call (M7 `pass_through`).
- **A4 outside use.** The share of `pub` items whose name another file uses outside test code. It reads the whole workspace: each Rust file that git lists in `--repo`. `unused` lists the others, each with `test_files`: the files whose test code uses the item.
- **A5 bounce.** For each `pub` function: the scope files that hold its callees, to depth 2, and its `rank` (1 is the highest) among the `pub` functions of the scope. It follows `self.f()`, `Type::f()`, `module::f()` and `f()`. `not_followed` lists the names of the method calls that it did not follow.
- **A6 cluster.** Scope files that call this file or are called by it, with support 3 or over and confidence 0.3 or over. Commits over 30 files are skipped. At most 400 commits are read.
- **A7 category.** From the M6 effects of the non-test functions: `in-process`, `local-substitutable` (`fs`, `env` and `time` only), or `external`. Read `depth-categories.md` and correct it by reading.

## Candidates

| type | made from |
|---|---|
| `shallow` | A3 0.5 or over, or `depth_rank` in the lowest fifth of the scope (rounded up). 1 for each file. |
| `unused-surface` | 1 for each `pub` item with no outside use. The reading says when only test code uses it. |
| `bouncing` | a `pub` function with A5 over 0 and a `rank` in the highest fifth of the scope. |
| `cluster` | A6 has 1 or more files. 1 for each file. |

## Judge

1. Read the cluster. Name the concept in 1 sentence. If you cannot, the outcome is "leave".
2. Design the interface 2 times. First the smallest interface (1 to 3 entry points). Then the interface that makes the most common caller trivial. Write both in the decision log, with what each hides. Choose 1 and say why.
3. Edit to deepen: make a `pub` item private, merge a forwarder into its caller, move a helper next to its only user, or hide a type behind a function. Keep a forwarder that reads a private field: it is an accessor, and its caller cannot read the field. Replace tests of the old parts with tests at the new boundary only when the same behavior stays covered.
4. An outcome that needs a new crate, a new dependency or a change in more than 5 files is not done in this run. Write a proposal with `depth-rfc-template.md`. The outcome is "flag for the human".

A "make it private" outcome is wrong when the item is used from a repository outside `--repo`, or by code that a macro or a build script makes. An item that only test code uses in another file cannot become private: leave it, or test the behavior through the interface that callers use.

## Verify

Run `LA analyze` again to `$WORK/a-after.json`. Compare it with `a.json`. Match candidates by type, function and item, not by id:

- The count of A1 `pub` items does not go up.
- No A5 count goes up.
- `HC verify_tests_unchanged` exits 0.

A row that got worse is a question. Keep the change and write why, or undo it.

## Limits

- Rust only. Direct effects only.
- A5 does not follow `x.f()`, because the type of `x` is not known. A5 can be too low. Read `not_followed`.
- A4 and A6 are by name only. A use counts for every item of that name, so an unused item with a common name can be missed.
- Items inside `impl` blocks, other than functions, are not counted.
