# Functions and classes

## One job, one level

- A function does 1 job, and all its lines sit at 1 level of abstraction.
- Extract a piece when it has 1 job that you can name, and the name tells the
  reader more than the code does. Never extract to reach a line count. Never
  add a function that only passes a call on. The limits of the project's
  analyzer are the only numeric limits.
- A class has 1 responsibility: 1 reason to change. A class that formats,
  stores and sends data has 3 reasons, and splits into 3 classes.

## Parameters

- Each parameter is a decision that the caller must make. Ask whether the
  function can work the value out itself.
- Parameters that always travel together belong in 1 parameter object
  (`ShipmentRequest`, `SearchOptions`).
- A boolean or mode argument that picks between 2 behaviors means 2
  functions. `render(page, true)` becomes `renderForPrint(page)` and
  `renderForScreen(page)`.
- Do not change an argument so that the caller sees the change. Return the new
  value instead.

## Side effects

- A function either changes state or answers a question, not both.
  `setAndCheckFlag()` becomes `setFlag()` and `isFlagSet()`.
- Flag a function whose name hides an effect. `checkPassword()` that also
  starts a session should say so in its name, or move the session start out.

## Early exits

Guard clauses at the top of a function are fine:

```python
def shipping_cost(order):
    if order.is_digital:
        return 0
    if len(order.items) == 0:
        raise ValueError("cannot price shipping for an empty order")
    return sum(item.weight_kg for item in order.items) * RATE_PER_KG
```

## Newspaper order

A file tells its story from the top. Put the public or highest-level function
first, and each helper below the function that calls it. A reader can stop
early and still know what the code does.

- Declare a variable near the line that first uses it.
- A blank line separates 2 ideas. No blank lines inside 1 tight idea.
- The project's formatter decides the layout. Do not argue with it by hand.
