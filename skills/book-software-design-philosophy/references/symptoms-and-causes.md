# Symptoms and causes

When the requester says that changing the code is painful, name 1 symptom first,
then the cause behind it.

## Symptoms

- **Change amplification.** A single small idea forces edits across many
  files. Example: renaming a currency code needs changes in 9 modules.
- **Cognitive load.** Before a safe edit, a developer has to hold too many
  facts in mind: call order, hidden flags, global state.
- **Unknown unknowns.** It is not clear which code to change, or which facts
  matter for the change. Treat this as the worst of the three, because nothing
  warns the developer before a mistake ships.

## Causes

- **Dependencies.** One part cannot be understood or changed alone, because
  it relies on another part.
- **Obscurity.** An important fact is not visible where a reader needs it:
  a vague name, an undocumented unit, a magic value.

## Kinds of dependency

Classify each dependency you name, from easiest to hardest to manage:

1. **Checked by tools.** The compiler, the type checker or a linter fails when
   the two sides disagree. Example: a changed function signature.
2. **Agreement on meaning or format.** Both sides assume the same encoding,
   unit or field order, and nothing checks it.
3. **Order of execution.** Code works only when `init()` runs before
   `load()`, or when one job finishes before another starts.
4. **Invisible.** No name, type or comment shows the link at all.

Advise fewer dependencies, and move the remaining ones toward kind 1. Turn an
agreement into a shared type or constant. Turn an order rule into an API that
cannot be called in the wrong order.

## Where to spend cleanup effort

Estimate total complexity as a weighted sum. For each part, multiply how hard
it is to work in by the share of developer time that goes into it.

| Part | Difficulty (1 to 5) | Share of developer time | Weight |
|------|---------------------|----------------|--------|
| Legacy tax engine | 5 | 2% | 0.10 |
| Order checkout | 3 | 40% | 1.20 |

The checkout code is only medium in difficulty, but people touch it every
week, so it dominates. Recommend effort there first. When the time shares are
not known, use the share of commits that touch each part as a proxy, and label
the weights as based on commit counts.
