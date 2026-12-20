# Strategy

## Should this code be refactored?

Advise against it when any of these holds:

- The code works, hides behind a clean interface, and no one needs to change
  it.
- Rewriting from scratch would be simpler than reshaping.
- The code has no test coverage, and writing tests for it costs too much.
- The code is due to be deleted.
- The code is a prototype meant to be thrown away.

Advise for it when the user plans to modify the code soon, or when its shape
is slowing down work that is happening now.

Example: a parser that has been stable for a long time, sits behind a tidy
interface, and is due for replacement next month. Advise leaving it alone: nobody needs to modify it, and it will be
gone soon.

## Large changes to widely used code

When a change touches a component or interface with many users, recommend
one of these approaches. The user carries them out in their own release
process. This
skill never deploys code and never changes a production environment.

| Approach | Steps |
| --- | --- |
| Branch by abstraction | Wrap the existing component in an abstraction layer. Point callers at it. Build the new version behind it. Switch over. Delete the old version. |
| Parallel change (expand, migrate, contract) | Add the new interface beside the old one. Move callers across in batches. Remove the old interface once no caller uses it. |
| Strangler | Send traffic from the legacy system to new parts a slice at a time, until the legacy system handles nothing. |
| Mikado method | Attempt the change. Write down each thing that blocks it. Undo the attempt. Clear the blockers starting from the leaves, then try again. |
| Feature toggle | Guard the new code path with a switch, and turn it on for more users over time. |

Example: a method with 120 call sites spread over many modules needs a new
name. Use parallel change: introduce the new name alongside the existing
one, migrate callers in batches, and drop the old name once nothing calls
it.

## Will refactoring make it slower?

1. Make the structure clear first.
2. Measure with a profiler.
3. Optimize only the hot path the measurement points to.

Some refactorings add a small cost: a computed query that runs more than
once, extra function calls, dynamic dispatch, or more objects allocated. In
practice that cost rarely matters. Treat it as real only when a measurement
shows it.
