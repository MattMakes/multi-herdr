# Lane A: depth (notes for ticket 16)

## Command

- `python3 -I lanes/depth/depth_lane.py analyze --file <rust file> --scope <dir>... --repo <git root> --out <a.json>`
- `--scope` takes 1 or more folders and can repeat. The target file is always in the population. `--repo` names the git work tree; output paths are relative to its root.
- Exit 0: report written. Exit 2: usage error, a file without a language adapter, a missing scope folder, or `--repo` outside git. 1 line on stderr.
- Output: `{"lane": "A", "file", "scope", "numbers": {"A1".."A7"}, "candidates", "thresholds", "notes"}`, keys sorted, ids `A-001` on. The only subprocess is `git`.

## Numbers (a panel, never 1 score)

- A1 interface size: `pub` items (functions, struct, enum, trait, type, union, const, static), `pub` function parameters (no `self`), `pub` fields plus enum variants.
- A2 body size: non-test tokens minus function signatures; `depth_ratio` = A2 over `pub` signature tokens, with `depth_rank` (1 = lowest) of `files_ranked` and `lines`.
- A3 forwarders: share of `pub` functions whose body is 1 forwarding call (M7 `pass_through`).
- A4 outside use: share of `pub` items whose name another scope file uses outside test code; `unused` lists the rest.
- A5 bounce: per `pub` function, the scope files that hold its callees to depth 2, with `rank` (1 = highest) among all `pub` functions in scope.
- A6 cluster: scope files with `shared` 3 or more and `confidence` (shared over this file's kept commits) 0.3 or more that call it or are called by it. Commits over 30 files are skipped; at most 400 commits are read.
- A7 category from the M6 effects of non-test functions: `in-process`, `local-substitutable` (`fs`, `env`, `time` only), else `external`.

## Candidates

- `shallow`: A3 at 0.5 or over, or `depth_rank` in the lowest fifth of scope (rounded up). 1 per file.
- `unused-surface`: 1 per `pub` item with no outside use.
- `bouncing`: a `pub` function with A5 over 0 and `rank` in the highest fifth of scope.
- `cluster`: A6 has 1 or more files. 1 per file.

## Judgement (design-v2 section 4)

1. Read the cluster. Name the concept in 1 sentence. If you cannot, the outcome is "leave".
2. Design the interface 2 times: the smallest (1 to 3 entry points) and the one that makes the most common caller trivial. Log both and what each hides. Choose 1 and say why.
3. Deepen: reduce `pub` surface, merge a forwarder into its caller, move a helper next to its only user, hide a type behind a function. Never delete a test to pass.
4. A new crate, a new dependency or more than 5 files changed: write `depth-rfc-template.md` and flag for the human. `depth-categories.md` corrects A7 by reading.

Guard: `pub` item count does not go up; A5 does not go up; no test deleted.

## Limits

- Name-only resolution: a call or use counts for every item of that name in scope. Common method names (`new`, `get`) make A5 large on real code.
- Rust only. Direct effects only. Items inside `impl` blocks other than functions are not counted. No validated depth metric exists.
