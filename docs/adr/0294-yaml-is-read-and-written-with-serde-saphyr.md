# YAML is read and written with serde-saphyr

`serde_yaml` is unmaintained, and it parses third-party `SKILL.md` files with a
machine translation of libyaml that is unmaintained too. horch reads and writes
YAML with `serde-saphyr`, which is safe Rust. An own parser was refused: YAML
is too large to get right for untrusted input. `serde_yaml_ng` was refused
because it uses the same libyaml code.

## Consequences

- `crates/horch-marketplace/src/yaml.rs` is the 1 reader, so every caller gets
  the same limits for depth and aliases
- The reader keeps the `serde_yaml` rules for booleans, numbers, empty values
  and equal keys, so that an existing file reads as before
