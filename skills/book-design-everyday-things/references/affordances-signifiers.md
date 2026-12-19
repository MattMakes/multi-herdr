# Affordances and signifiers

Keep 2 questions apart:

- **Affordance**: which action the thing permits (press, drag, type, lift).
- **Signifier**: the visible hint about the place and manner of an action.

A design can permit an action and still give no cue for it. People then
never find the action. Most "I didn't know you could do that" reports are a
missing signifier, not a missing affordance.

## Kinds of affordance

| Kind | Meaning | Example |
|------|---------|---------|
| Real | The action exists and people can see it | a raised button that looks pressable |
| Perceived | People think they can act, whether or not they can | a shadowed card that invites a tap |
| Hidden | The action exists but nothing shows it | swipe to delete with no hint |
| False | The look promises an action that never happens | text styled like a link that goes nowhere |
| Anti-affordance | The design stops the action on purpose | a guard rail, a greyed-out field |

Flag every hidden and every false affordance.

## Kinds of signifier

| Kind | Meaning | Example |
|------|---------|---------|
| Deliberate | Placed by the designer | a label, an arrow, a "Push" plate |
| Accidental | A side effect people still read | a worn patch on a door, a path in grass |
| Social | Behavior of other people | a queue that shows where to stand |

## Warning signs to flag

- A control shown only as an icon, with no text label.
- Meaning carried only by color.
- No hover state or focus state on interactive elements.
- Flat text and flat buttons that look the same.
- An action reachable only by a gesture that nothing hints at.
- A door, handle or button whose shape suggests the wrong action.

## Fixes

1. Add a visible cue at the point of action: shape, edge, shadow, arrow.
2. Add a text label next to an icon.
3. Give each interactive element distinct hover, focus and pressed states.
4. Pair color with a second cue: a shape, an icon or a word.
5. Remove the look of interactivity from things that do nothing.
6. Expose hidden gestures with a visible control or a short hint on first
   use.

## Worksheet

| Element | Action allowed | Cue shown | Affordance kind | Signifier kind | Problem | Fix |
|---------|----------------|-----------|-----------------|----------------|---------|-----|
