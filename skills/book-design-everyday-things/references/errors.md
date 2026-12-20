# Errors

Treat every error people make as a fault in the design. Ask what made the
wrong action easy, or the right one hard.

## Classify the error

**Slip**: the goal was right, the execution went wrong.

| Slip type | What happened | Example |
|-----------|---------------|---------|
| Action slip | A similar or nearby control was used instead | pressing the button beside the intended one |
| Memory-lapse slip | A step was forgotten mid-task | leaving the card in the machine |
| Mode slip | The action fit a different mode than the active one | typing while caps lock is on |
| Capture slip | A frequent routine took over a rarer one | driving to work on a day off |

**Mistake**: the goal or plan itself was wrong.

| Mistake type | What happened | Example |
|--------------|---------------|---------|
| Rule-based | A sound rule was applied to the wrong case, or a bad rule was used | applying last year's tax rule |
| Knowledge-based | The situation was new and the person's understanding was wrong | wrong diagnosis of a fault |
| Memory-lapse | Forgetting changed the goal or plan | forgetting what a setting was for |

## Match the fix to the type

| Type | Prevention | Recovery |
|------|------------|----------|
| Action slip | Space apart and restyle controls with different effects, make destructive ones look different | Undo, soft delete |
| Memory-lapse slip | Forcing functions (the card must come out before cash), reminders, show what is left | Resume where the person stopped |
| Mode slip | Fewer modes, a clear mode indicator at the point of action | Easy return to the earlier state |
| Capture slip | Make the rare path look different at the fork | Confirm only where the paths split |
| Rule-based mistake | Show the facts that decide which rule applies | Explain the result so the person sees the wrong rule |
| Knowledge-based mistake | A clear conceptual model, previews of the outcome | Undo, simulation, safe exploration |
| Memory-lapse mistake | Keep context and intent visible | History, saved state |

## Error messages

Each message must:

1. Say in plain words what failed.
2. Say how to fix it.
3. Not blame or scold the person.
4. Keep everything the person entered.
5. Offer another path forward (retry, alternative, help).

## Destructive actions

- Use a confirmation dialog only when an action cannot be reversed, has high
  stakes, or is unusual for this person. Routine confirmations get clicked
  through without reading.
- Prefer undo, soft delete (trash, archive) and autosave to confirmations.
- For a critical action, list each hazard and the safeguard that handles it.
  A hazard that cannot be reversed needs prevention that stops the wrong
  action. A warning, feedback or generic recovery does not count for it.

## Worksheet

| Error seen | Slip or mistake | Subtype | Design cause | Prevention | Recovery |
|------------|-----------------|---------|--------------|------------|----------|
