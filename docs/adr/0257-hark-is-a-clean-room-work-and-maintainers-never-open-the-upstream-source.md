# hark is a clean-room work and maintainers never open the upstream source

The bundled skills `hark` and `sound-sourcing` reimplement the behaviour of an
upstream project. They were written from behaviour specs by implementers who
never saw the upstream source, so that horch ships them as its own text and
not as a copy. They stay that way: nobody who changes `skills/hark/` or
`skills/sound-sourcing/` opens the upstream source, and a similarity
measurement prints only numbers and our own line ranges.

A file is accepted by measurement against the upstream file it resembles most.
A code file passes when its token similarity is under 30 % and it shares no run
of 5 or more identical consecutive non-trivial lines. Unrelated code of this
repository scores at most 24 % with the same tool, so 30 % separates related
code from unrelated code. JSON data assets (seeds, banks, kits, vocabulary,
templates) are accepted as facts, because parameter values are not expression.
Prose is judged by copied lines, not by token similarity, because the public
interface names and the vocabulary of the domain raise the token score of text
that copies no sentence.

## Consequences

- A fix or a feature in the engine is written from the behaviour that hark
  shows and from its tests, never by reading how the upstream project does it.
- Public names stay as they are: the CLI commands, the flags, the JSON field
  names and the public function signatures. A rewrite that lowers similarity
  renames non-public identifiers and changes structure, and leaves behaviour
  and rendered output bit-identical.
- The JSON data assets are not regenerated or reworded to lower a similarity
  score.
- The behaviour specs and the similarity report were build documents and are
  deleted. The engine code, its tests and `skills/hark/engine/README.md` are
  the reference.
- A new file that ports more upstream behaviour meets the same acceptance rule
  before it merges.
