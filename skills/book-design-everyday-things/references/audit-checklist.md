# Principle audit checklist

Mark each line yes, no or unknown. Every "no" becomes a problem with its
principle and a fix.

## Discoverability and signifiers

- [ ] The main actions are visible without hunting.
- [ ] Each interactive element looks interactive, and nothing else does.
- [ ] Icons carry text labels, or their meaning is beyond doubt.
- [ ] Meaning never depends on color alone.
- [ ] Hover, focus and pressed states exist.

## Mapping

- [ ] Controls are laid out like the things they control.
- [ ] Each control is near its target or labeled with it.
- [ ] Motion direction matches effect direction.

## Constraints

- [ ] Invalid values cannot be entered.
- [ ] Unavailable actions are disabled with a reason.
- [ ] No needless limits (blocked paste, extra required fields, forced
  order of independent steps).

## Feedback

- [ ] Every action shows a result within its response-time band.
- [ ] Failures are shown where people look.
- [ ] Long tasks show progress and announce their end.

## Conceptual model

- [ ] The current state is visible.
- [ ] Metaphors match real behavior.
- [ ] People can predict the result of an action before they take it.

## Errors

- [ ] Similar controls with different effects are apart and look different.
- [ ] Messages say what failed and how to fix it, without blame.
- [ ] Entered data survives an error.
- [ ] Undo, soft delete or autosave exist where data can be lost.
- [ ] Each hazard of a critical action has a safeguard that handles it.
- [ ] Each hazard that cannot be reversed has prevention that stops the
  wrong action, not only a warning, feedback or generic recovery.

## Complexity

- [ ] Rarely used features stay out of the main path.
- [ ] Each added feature has a clear place in the conceptual model.
