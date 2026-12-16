# Architecture level: components, cohesion and coupling

A component is a unit you build and ship on its own: a package, a library,
a module, a jar.

## Cohesion: what goes in one component

Check three ideas, each on its own:

- **Release together.** Everything in the component makes sense to version
  and release as one unit.
- **Change together.** Classes that a single motive edits, all moving at the
  same pace, sit in one component.
- **Use together.** A consumer is not made to depend on classes it never
  uses.

Early in a project, "change together" matters most. As the system settles,
"use together" gains weight.

## Coupling: how components depend on each other

- The component graph has no cycles.
- To cut a cycle, either invert one edge with an extracted interface, or
  move the shared classes into a new component, with an interface for any
  call that goes back. Both old components then point at the new one.
  Confirm that the old import edge is gone.
- Point each dependency at a component no less stable than the one that
  holds it.
- A stable component should be mostly abstract. A volatile component should
  be mostly concrete.

Example: `orders` calls `stock`, and `stock` calls `orders` again to look
up reserved quantities. Fix 1: one side owns a reservation interface, and
the other side implements it. Fix 2: move the reservation types and a
reservation lookup interface into a new component. `orders` implements the
interface, and main injects that implementation into `stock`. Then confirm
that `stock` no longer imports `orders`.

## Metrics

Inputs for one component:

- `Ca`: incoming count, the classes elsewhere that import this component.
- `Ce`: outgoing count, the classes elsewhere that this component imports.
- `Nc`: number of classes in it.
- `Na`: number of abstract classes plus interfaces in it.

Formulas:

- Instability `I = Ce / (Ca + Ce)`. 0 is fully stable, 1 is fully volatile.
- Abstractness `A = Na / Nc`. It lies between 0 and 1.
- Distance `D = |A + I - 1|`. 0 means the component sits on the main line.

Read the result:

- Near `I = 0`, `A = 0`: the zone of pain. Stable and concrete, so hard to
  change. Suggest extracting abstractions or splitting the component.
- Near `I = 1`, `A = 1`: the zone of uselessness. Abstract, but nobody
  depends on it.
- Small `D`: close to the main line, a healthy balance.

Missing or undefined input:

- If any of the four counts is missing, name the missing count and do not
  compute.
- If `Ca + Ce = 0`, the component is isolated and `I` is undefined. Say so.
  Do not divide by zero and do not print a number for `I`.
- If `Nc = 0`, `A` is undefined. Say so. Do not divide by zero.
- Give no number for `D` when `I` or `A` is undefined.
- A negative count, or `Na` above `Nc`, is invalid. Name it and ask for
  corrected counts. Do not compute.

This skill does not warn when a component's instability falls outside a
typical range for its ring. Ring ranges are not part of this skill.

### Worked numbers

Reporting: `Ca = 4`, `Ce = 12`, `Nc = 25`, `Na = 5`.
`I = 12 / 16 = 0.75`. `A = 5 / 25 = 0.2`. `D = |0.2 + 0.75 - 1| = 0.05`.
Close to the main line.

String utilities: `Ca = 30`, `Ce = 0`, `Nc = 8`, `Na = 0`.
`I = 0 / 30 = 0`. `A = 0 / 8 = 0`. `D = |0 + 0 - 1| = 1`.
Stable, fully concrete, in the zone of pain. Suggest extracting
abstractions or splitting the component.

Isolated: `Ca = 0`, `Ce = 0`. `I` is undefined. Report that, and give no
number.
