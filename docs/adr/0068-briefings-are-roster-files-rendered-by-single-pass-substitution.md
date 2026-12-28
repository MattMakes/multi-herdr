# Briefings are roster files rendered by single-pass substitution

The text of a briefing that the fleet sends to an agent comes from a
markdown file in the roster under `teammates/`. The roster module reads the
file and `crates/horch-core/src/prompts.rs` substitutes literal
`{placeholder}` spans, in a single pass, so that substituted text is never
scanned again. Rust does not paraphrase, summarise or assemble sentences: a
prompt that appears in a pane is what the `.md` file says, with the `{name}`
spans replaced. To change what an agent is told, edit the file.

## Consequences

- The composition that is left in Rust is selection: which of the closing
  paragraphs of `_base/fleet-worker.md` applies (fresh task, resume or
  idle). Each is verbatim from the file.
- `prompts.rs` does hold a few short constants today (the merge steps of the
  orchestrator briefing and the broker block). They are exceptions to this
  record. New briefing text goes in a roster file.
- A value that contains `{...}` is emitted as it is, so a task description
  that mentions `{role}` cannot rewrite the briefing around it.
- An unknown placeholder is an error, never a silently empty string. A
  worker briefed with a hole in it misbehaves in a pane that nobody watches.
- A context message is rendered as 1 line: each line break in a value
  becomes a space, because a newline typed into a pane submits the input
  early.
