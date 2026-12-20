# Reversible decisions

## Before you lock in a database, framework or vendor

Ask 2 questions:

1. How long is this choice expected to stay right?
2. How many files would depend on it directly?

Then pick the level of insulation by the cost of a later switch:

| Switching cost | Recommendation |
| --- | --- |
| Low | Use it directly. |
| Medium | Wrap it in a thin adapter. |
| High | Put a storage or service interface in front of it. |
| Wrapping would cost more than a later migration | Accept the coupling on purpose. |

Do not build an abstraction without evidence that it is needed.

## Costly to reverse and the evidence is unclear

Postpone the choice. Gather data first: try each option in a thin slice or a brief experiment. Once the evidence is clear, commit, and put an abstraction layer around the choice.

## Configuration or code?

- A value that changes more often than you release: put it in configuration.
- A value that changes only as often as you release: keep it in code.

Risks of configuration to name to the user:

- It becomes complex in its own right.
- It makes debugging harder.
- A bad value can cause an outage.
- The number of combinations to test grows fast.
