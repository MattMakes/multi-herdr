# Application recreation builds its import graph with its own tokenizer

The recreation tool uses no third-party parser library. It has its own
tokenizer for each language family, written with the Python standard
library. The tokenizer removes comments and separates string literals from
code. The tool then reads the import statements and builds a coarse graph of
file dependencies. A third-party parser would break
[ADR 0255](0255-no-third-party-program-runs-in-the-fleet-and-a-needed-tool-is-built-here.md)
and would add a supply-chain risk to a tool that reads untrusted source.

## Consequences

- The graph is coarse. It is not an AST (syntax tree) or a data-flow graph.
- Import-like text in a string or a comment does not make an edge.
- The tool reports dependency cycles before GATE 1, the stop where the
  operator selects capabilities. It resolves each cycle in a deterministic
  way, so that the wave order always succeeds, and the GATE 1 packet shows
  each cycle and its removed edges.
- The parse work of 1 file has a limit. A file over the limit is listed
  as unread, and the other files are still analyzed.
- The tool reads a file only through a path beneath the quarantine, and it
  follows no symbolic link.
- A new language needs its own tokenizer rules and fixtures.
