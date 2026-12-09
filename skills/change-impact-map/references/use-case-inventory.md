# Use-case inventory

How to find every use case that reaches the area you will change. Read this file at procedure step 3.

Addition (not in the book). The book finds effects forward from the change points (WELC ch 11). It gives no procedure to list the entry points that reach an area. This file is that backward search.

A **use case** is 1 path from an entry point to the area. An **entry point** is a place where control enters the program from outside: a command, a route, a job, an event handler, a public function of a library, `main`, a test hook that production code also uses.

## 1. The backward search

**When to use it.** For each change point, before the effect analysis is final. The effect analysis needs every client, and a missed client is the most common error (WELC ch 11).

**Procedure.**

1. Start a list with each change point. Check: each change point is a row.
2. For each item on the list, find its direct callers. Use the strongest tool you have, in this order:
   1. The language server: "find references" and "call hierarchy, incoming calls".
   2. The compiler: rename the item to a new name in a scratch copy, build, and read each error. Each error is a caller. Revert the rename.
   3. A text search for the name, the name in a string, and the name split by a separator (`snake_case`, `camelCase`, `kebab-case`).
   Check: you ran at least tools 1 or 2, and tool 3. Each search and its count of hits is in "Searches run".
   - Use the visibility of the item to bound the search. A private item in Rust has callers in its module and child modules only. A TypeScript name that is not exported has callers in its file only. Write the bound in "Searches run".
   - A text search finds other items with the same name: a method of another type, a field, a word in a comment. Read each hit. Drop a hit that resolves to another item, and write the count of dropped hits.
3. Add each caller to the list. Mark it as an entry point when it is one.
4. Repeat step 2 for each new caller. Stop a branch at an entry point.
   - A shared utility can have many callers. When more than 10 callers reach the change point through 1 public function, stop the branch at that function. Write it as the boundary use case. Group its callers by how they use it: the arguments they pass and what they do with the result. Write 1 use case per group. Check: each group names 1 caller as an example and the count of callers in it.
5. Search the hidden callers of section 2 for each item on the list. Check: each kind in section 2 has a result or "none found" in "Searches run".
6. Search the contracts across processes of section 4 for each value the change can alter.
7. Write 1 use case per path in the map: the entry point, the chain of calls, and the change point it reaches. Group paths that differ only in a helper call.
8. For 1 path that is deep or unclear, hand off to `trace`. It documents 1 path from end to end. Copy only its result (the path and its effects) into the map.

**Why it is safe.** It reads. The rename probe in step 2 runs in a scratch copy and is reverted. Check: the working tree diff is empty after the probe.

**Limits.** No search proves that a dynamic caller does not exist. The list of searches in the map shows a reviewer what was covered. Each kind you could not search goes in "Open risks".

**Debt it leaves.** None.

## 2. Hidden callers

These callers do not show in a references search. Search for each kind that the language and the project use.

| Kind | What hides the call | How to search |
|---|---|---|
| Reflection | a name looked up at runtime | the name as a string, the type name as a string |
| Macros | code produced at build time | macro bodies that name the item, derive attributes, expanded code |
| Code generation | files written by a tool | generator templates, schema files, generated directories |
| String dispatch | a table from a name to a function | command tables, route tables, `match` or `switch` on a string |
| Dependency injection containers | a registration in config or at startup | registration calls, container config files |
| Plugin registries | a plugin loaded by name or path | registry files, manifest files, dynamic imports |
| Callbacks and events | a function passed as a value | the name used without a call, `on(`, `addEventListener`, `subscribe`, channel senders |
| Trait and interface dispatch | a call through a trait object or an interface | every impl of the trait, every type that matches the interface |
| Build scripts and tooling | a script that calls the code | build files, CI files, shell scripts, package scripts |
| Tests used as tools | a helper in test code that production code also loads | test support modules imported by non-test code |
| Serialized formats | another process, or an older version, reads the data | section 4 |

## 3. Search commands

Run each search from the repository root. Use `rg` (ripgrep) when it exists. Use `grep -rn` when it does not.

### Rust

```text
rg -n '\bparse_header\b'                       direct name
rg -n 'parse_header' -g '*.toml' -g '*.json'   name in config and data
rg -n 'impl\s+(<[^>]*>\s*)?Codec\s+for'        every impl of a trait
rg -n 'dyn\s+Codec|impl\s+Codec|:\s*Codec'     every use of the trait as a type or bound
rg -n 'macro_rules!|#\[derive'                 macros that can produce calls
rg -n 'build\.rs' --files                      build scripts
cargo tree -i <crate>                          which crates depend on a crate
```

In rust-analyzer, use "Find All References" and "Show Call Hierarchy" (incoming calls). The rename probe: rename the function, run `cargo check --all-targets`, and read the errors. `--all-targets` includes tests, benches and examples.

A `pub` item in a library crate can have callers outside the repository. Write that in "Open risks", or search each known consumer.

### TypeScript

```text
rg -n '\bparseHeader\b'                         direct name
rg -n "['\"]parseHeader['\"]"                   name in a string
rg -n "from\s+[\"'].*/header[\"']"              every import of the module
rg -n 'import\(.*header'                        dynamic imports
rg -n 'implements\s+Codec|extends\s+\w*Codec'   explicit implementations
rg -n 'parseHeader' -g '*.json' -g '*.yaml'     name in config and data
```

In the TypeScript language server, use "Find All References" and "Show Call Hierarchy". The rename probe: rename the function, run `tsc --noEmit`, and read the errors. A structural type has no `implements` clause, so search for the method names too. Code that uses `any` or a string key escapes the compiler. Search for the name as a string.

### Any language

- Search the name, the name in strings, and each case variant.
- Search the module or file name in import lines.
- Search config, data, docs that tools read, and build files.
- Read the module graph or the dependency graph of the build tool.

## 4. Contracts across processes

A change can break a reader that is not in the code base: another service, a script, a dashboard, an older version that reads a newer file. No code search finds it.

**Procedure.**

1. For each value the change can alter, ask: does the value leave the process? Check the channels files, databases, network, stdout, exit codes, logs and serialized formats in `effect-analysis.md`, section 5.
2. For each value that leaves, write the format: a JSON shape, a table schema, a wire message, a CLI output, a config key, an exit code.
3. Write each known reader. Search the repository for the field names and the file names. Read the docs for outside readers.
4. Ask: does an older or a newer version read the same data? A saved file, a queued message and a cache are read across versions. Check: the map says yes or no for each format.
5. Write what change to the format breaks a reader: a renamed field, a field order, a type, a new required field, an enum value, a text line that a script parses.
6. Put each format with an unknown reader in "Open risks".

**Why it is safe.** It reads.

**Limits.** An outside reader can be unknown to everyone in the project. The map can only list the readers it found and say so.

**Debt it leaves.** None. A format with no known reader is an open risk, not a debt.
