# 03: Multi-language coarse tokenizer, import graph, cycle detection, and dependency waves

<!-- horch-ticket: 1 -->
**Persona:** primary `opus-domain`, fallback `codex-sol` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `python3 -m unittest discover -s tests/skills/app-recreate -p 'test_import_graph.py' && python3 -m unittest discover -s scripts/skill-intake/tests -p 'test_repo_rules.py' && python3 scripts/comments/comment_lint.py check && python3 scripts/deadcode/dead_lint.py check`
**Skills:** `tdd`, `codebase-design`
**Own:** `skills/skill-intake/scripts/intakelib/recreate/tokenizer.py`, `skills/skill-intake/scripts/intakelib/recreate/graph.py`, `skills/skill-intake/scripts/intakelib/recreate/cmd_graph.py`, `skills/app-recreate/schemas/import-graph.schema.json`, `tests/skills/app-recreate/test_import_graph.py`
**Do not touch:** `skills/app-recreate/scripts/recreate.py`, `skills/skill-intake/scripts/intakelib/index.py`, `skills/skill-intake/scripts/intakelib/recreate/state.py`, `skills/skill-intake/scripts/intakelib/recreate/acquire_app.py`, `scripts/skill-intake/tests/`

Spec: `docs/specs/recreate.md` (Implementation Decision 3: Coarse multi-language tokenizer and import graph; User Stories 10–12; Testing Decisions item 5).

## Goal

Build a standard-library multi-language lexical tokenizer and coarse import-graph analyzer (`recreate graph`) that discovers file and capability dependencies without third-party parsers, ignores fake imports inside comments and string literals, detects and deterministically resolves cycles, and outputs topological dependency waves.

## Requirements

- **Clean-room and supply-chain constraints**: This is a clean-room rewrite. Never read `/Users/mascott/projects/rea` or `/Users/mascott/projects/v1/multi-herdr/ai_docs/research/rea/`. Standard-library Python 3.11+ only (zero third-party parser libraries), zero code comments (ADR 0004), zero use of the prohibited API key environment variable (ADR 0008), plain printable ASCII only under `skills/skill-intake/`.
- **Coarse lexical tokenizer (`tokenizer.py`)**: Strip comments and distinguish string literals from executable code before scanning import/include/use/require/mod statements across all 15 language families: JavaScript, TypeScript, Python, Rust, Go, Java, Kotlin, Swift, C, C++, C#, Ruby, PHP, Lua, and Shell. Never match import-like text inside line comments, block comments, docstrings, or string literals.
- **Import graph & cycle resolution (`graph.py`)**: Resolve local and relative imports to quarantined files in the acquired inventory to build a file dependency graph, then project file edges onto capabilities from `C/capabilities.json` to build the unit dependency graph. Detect all strongly connected components (cycles of length >= 2 or self-cycles), report them explicitly in `C/graph.json`, resolve cycles deterministically (grouping tightly coupled cycle files or introducing a deterministic shared-contract break edge recorded in the graph), and compute wave numbers via topological sort so every acyclic ordering is deterministic.
- **CLI & schema (`cmd_graph.py`, `import-graph.schema.json`)**: Add `recreate graph --task <T>` reading the acquired inventory and capability list, writing schema-validated `C/graph.json`, updating capability `depends_on` / wave metadata, printing deterministic JSON to stdout and a summary (files, edges, cycles, wave count) to stderr.

## Steps

1. Write failing CLI tests in `tests/skills/app-recreate/test_import_graph.py` using hand-written multi-language fixtures (Python, JavaScript/TypeScript, Rust, Go, C/C++, Java, Ruby, Shell) covering: real local/relative imports, fake imports inside comments and string literals, multi-wave DAG ordering, and cyclic imports with deterministic resolution and explicit cycle reporting.
2. Add `skills/app-recreate/schemas/import-graph.schema.json`.
3. Implement `tokenizer.py`, `graph.py`, and `cmd_graph.py` under `skills/skill-intake/scripts/intakelib/recreate/`.
4. Run the Check command and confirm all tests, plain-ASCII rules, comment lint, and dead-code lint pass.

## Done when

The Check passes, fake imports in strings and comments produce zero edges, multi-language fixtures yield exact dependency waves, and cyclic fixtures report their cycles explicitly while still producing a valid deterministic wave order.
