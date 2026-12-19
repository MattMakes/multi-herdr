# Duplication and coupling

## Are 2 look-alike blocks the same knowledge?

Ask 1 question: when one block changes, must the other always change in the same way?

- Yes: both blocks express one fact. Recommend a single shared source that both use.
- No, they can evolve apart: the likeness is an accident of today. Recommend leaving them separate. Merging them would tie 2 unrelated reasons for change together.

### Example

One validator covers tax regions and another covers delivery regions. Today both accept codes of 2 letters. Finance owns the tax rules and logistics owns the delivery rules. The rules have different owners and different reasons to change, so the match is coincidence. Keep both validators separate.

## Kinds of duplication

Put the duplication in 1 of 4 kinds and give the matching remedy.

| Kind | How it arises | Remedy |
| --- | --- | --- |
| Imposed | A tool, language or platform seems to demand 2 copies (for example a schema plus a class). | Write 1 definition and generate the rest from it. |
| Unnoticed | The author did not see that the data already existed (for example a stored total next to its parts). | Compute the value from its source each time, and do not store it. |
| Hurried | A copy was made on purpose to save time. | Make the shared path the easiest path to use. |
| Cross-team | Different people or teams wrote the same thing apart. | Make shared code easy to discover. |

## How coupled is a design?

Measure with 2 checks:

1. Pick a plausible requirement change. Count the modules it forces you to edit. More than 1 or 2 is a warning (an unsourced starting value).
2. Ask whether a person unfamiliar with the codebase could modify one component and leave the others intact.

Remedies:

- Arrange the code in layers.
- Hand dependencies in explicitly. Do not reach out for them.
- Share no mutable global state.
- Prefer composition to inheritance.
- Let each module expose only what its callers need.
