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
  way, so that the wave order always succeeds.
- A new language needs its own tokenizer rules and fixtures.
