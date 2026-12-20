# 07: Multi-layer copied-text check with source-blind fix entries

<!-- horch-ticket: 1 -->
**Persona:** primary `opus-domain`, fallback `codex-sol` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `python3 -m unittest discover -s tests/skills/app-recreate -p 'test_copied_text.py' && python3 -m unittest discover -s scripts/skill-intake/tests && python3 scripts/comments/comment_lint.py check && python3 scripts/deadcode/dead_lint.py check`
**Skills:** `tdd`, `codebase-design`
**Own:** `skills/skill-intake/scripts/intakelib/recreate/copied_text.py`, `skills/skill-intake/scripts/intakelib/recreate/cmd_copied_check.py`, `skills/app-recreate/schemas/unit-fixes.schema.json`, `tests/skills/app-recreate/test_copied_text.py`
**Do not touch:** `skills/skill-intake/scripts/intakelib/overlap.py`, `skills/app-recreate/scripts/recreate.py`, `scripts/skill-intake/tests/`

Spec: `docs/specs/recreate.md` (Implementation Decision 9: Multi-layer copied-text check; User Stories 45–46; Testing Decisions item 4).

## Goal

Build the 4-layer copied-text check (`recreate copied-check`) across 18 languages that catches verbatim copies, identifier-renamed copies, consecutive identical line runs, and copied structured data tables while emitting source-blind fix entries for clean writers.

## Requirements

- **Clean-room and supply-chain constraints**: This is a clean-room rewrite. Never read `/Users/mascott/projects/rea` or `/Users/mascott/projects/v1/multi-herdr/ai_docs/research/rea/`. Standard-library Python 3.11+ only, zero third-party tools, zero code comments (ADR 0004), zero use of the prohibited API key environment variable (ADR 0008), plain printable ASCII only under `skills/skill-intake/`. Keep `intakelib/overlap.py` untouched so `skill-intake` stays unchanged.
- **4 complementary measures (`copied_text.py`)**:
  1. **Multi-language n-gram overlap**: cover all 18 indexed languages (JavaScript, TypeScript, Python, Rust, Go, Java, Kotlin, Swift, C, C++, C#, Ruby, PHP, Scala, Lua, Shell, HTML, CSS), keeping 6-word prose windows (ADR 0191), 8-word code windows, and 12-token code windows.
  2. **Identifier-normalized token similarity**: replace non-keyword identifiers with canonical placeholders while keeping language keywords, punctuation, operators, and literal kinds; compute shingle Jaccard similarity per file pair (above a minimum token floor so small boilerplate files do not false-positive) and fail above threshold (default 30% code, 20% prose).
  3. **Consecutive identical line runs**: normalize leading/trailing whitespace, ignore blank, brace-only, and import lines, and fail on runs of consecutive identical non-trivial lines reaching the configured limit (default 5) matching an outside source file.
  4. **Data-value runs**: detect copied structured literal runs (arrays, tables, maps of domain constants) in JSON, YAML, TOML, and code data literals.
- **Configurable thresholds**: Accept a JSON config file or CLI overrides for all thresholds (code/prose normalized Jaccard limits, min token floor, consecutive line limit, data-value run limit) without editing code.
- **Source-blind fix output (`unit-fixes.schema.json`, `cmd_copied_check.py`)**: Emit clean-side fix entries naming ONLY clean-side relative file path, line range `[start, end]`, `check_kind` (`ngram-overlap`, `normalized-similarity`, `line-run`, `data-run`, or `security-rule`), and `rule_id` — NEVER source text, source file paths, or matched excerpts. Provide `recreate copied-check --task <T> --unit <U> [--config <file>]` printing structured JSON and writing `K/units/<U>/fixes.json` on failure.

## Steps

1. Write failing CLI tests in `tests/skills/app-recreate/test_copied_text.py` using hand-written fixtures across Python, JavaScript, Rust, and Go covering: verbatim copies, identifier-renamed copies, 5+ identical non-trivial line runs, copied JSON/code data tables, tiny boilerplate below floor (must pass), genuine clean-room rewrites (must pass), threshold override via config, and strict assertion that zero source text, source paths, or excerpts appear in `fixes.json`.
2. Add `skills/app-recreate/schemas/unit-fixes.schema.json`.
3. Implement `copied_text.py` and `cmd_copied_check.py`.
4. Run the Check command and confirm all tests, `skill-intake` regression suite, comment lint, and dead-code lint pass.

## Done when

The Check passes, all 4 copied-text layers catch their respective hand-written copy fixtures across Python/JS/Rust/Go while passing clean rewrites, thresholds are configurable, and emitted `fixes.json` files are strictly source-blind.
