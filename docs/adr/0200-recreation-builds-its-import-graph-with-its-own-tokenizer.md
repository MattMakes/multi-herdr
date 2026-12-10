# Application recreation builds its import graph with its own tokenizer

The recreation tool uses no third-party parser library. It has its own
tokenizer for each language family, written with the Python standard
library. The tokenizer removes comments and separates string literals from
code. The tool then reads the import statements and builds a coarse graph of
file dependencies. A third-party parser would break the operator decision
D1 in `docs/specs/external-imports.md` and would add a supply-chain risk to
a tool that reads untrusted source.

## Consequences

- The graph is coarse. It is not an AST (syntax tree) or a data-flow graph.
- Import-like text in a string or a comment does not make an edge.
- The tool reports dependency cycles before GATE 1, the stop where the
  operator selects capabilities. It resolves each cycle in a deterministic
  way, so that the wave order always succeeds. `C/graph.json` lists each
  cycle and its removed edges under the root key `cycles`, which the GATE 1
  packet reads.
- A dependency that the capability list declares stays declared when
  `graph` runs again. The schedule in `depends_on` never replaces it.
- The parse work of 1 file has a limit in proportion to its token count, and
  a Rust use tree has a nesting limit. A file over a limit goes to
  `files.unread`. The other files are still analyzed.
- The tool reads a file only through a path beneath the quarantine, and it
  follows no symbolic link.
- A new language needs its own tokenizer rules and fixtures.
