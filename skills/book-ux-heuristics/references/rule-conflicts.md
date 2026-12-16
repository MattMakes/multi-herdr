# Resolving conflicts between usability rules

Some rules pull in opposite directions: error prevention against efficiency,
minimalism against recognition, consistency against fitness for a special
case, flexibility against simplicity.

## Steps

1. **Name both rules** and explain the clash: why 1 design cannot fully honour each.
2. **Weigh the situation:**
   - beginners or practised users;
   - low or high stakes;
   - frequency of the action;
   - reversibility;
   - price of a mistake.
3. **Search for a design that satisfies both** before you choose:
   - progressive disclosure (simple first, detail on request);
   - undo instead of a confirmation dialog;
   - controls shown only where and when they matter;
   - a warning instead of a hard block.
4. **Choose a winner for this situation**, and explain how the losing
   concern is still protected. Typical outcomes:
   - irreversible action on important data: error prevention beats speed;
   - frequent, cheap, reversible action: speed beats error prevention.
5. **Propose a test** with real users to confirm the choice.

## Default

Prefer undo to a confirmation dialog. Keep a confirmation only when the action
cannot be reversed, or when a mistake is costly.

Example: a to-do list confirms every checkbox tick with a prompt. Ticks
happen constantly and are trivial to revert, so speed wins. Drop the prompt
and show a brief undo toast.

## Decision record (optional)

```
Conflict:    <rule A> vs <rule B>, and the reason they clash
Context:     users, stakes, frequency, reversibility, cost of error
Decision:    which rule wins here
Mitigation:  how the losing concern is still protected
Measure:     how success will be checked (metric, test, threshold)
```
