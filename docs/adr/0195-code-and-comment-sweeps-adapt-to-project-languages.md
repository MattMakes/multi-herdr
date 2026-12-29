# Code and comment sweeps adapt to project languages

`code-sweep` gives the first review slot of round 1 to a domain reviewer
when the diff touches a Godot, Rust or Swift stack, and keeps every other
slot on the cross-vendor generic reviewer
(`taskledger/finish/codesweep.rs`). A generic reviewer misses engine and
language bugs: node lifecycle, main thread rules, `unsafe` soundness and
ownership. A domain reviewer on every slot loses the second vendor, which
catches the blind spots of the author's own model. 1 domain slot plus
cross-vendor slots keeps both.

`comment-sweep` never sends Godot structured data files (scenes, resources,
import and project files) to `comment-remover`. The Godot editor writes and
rewrites these files. A `;` line in them is data or editor state, and a
hand edit can break the scene or the import cache.

## Consequences

- The domain slot is the correctness lens, with the generic reviewer as its
  fallback. When the domain reviewer is down, the slot stays on the generic
  reviewer. Rounds 2 and 3 do not change: they use the cheaper generic
  reviewers.
- Triage reads Godot and C# signals too, so a public API, a dependency file
  or a scene picks its lens.
- The pruning pass keeps Rust `// SAFETY:` comments, because
  `clippy::undocumented_unsafe_blocks` requires them. It keeps Rust `///`
  and `//!` doc comments and GDScript `##` doc comments, because they state
  a public contract and the Godot editor shows `##` as help text.
- `scripts/comments/comment_lint.py` scans `.cs` files, so the comment ban
  of the repository covers C# too.
