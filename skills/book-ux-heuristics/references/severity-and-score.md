# Severity and score

## Severity levels

| Level | Name | What people experience | When to fix |
|---|---|---|---|
| 0 | Not a problem | A matter of preference | No action |
| 1 | Cosmetic | A small irritation | When time allows |
| 2 | Minor | Delay or annoyance | Next planned fix |
| 3 | Major | Many people fail the task | Soon, high priority |
| 4 | Blocker | Nobody can complete the task | Immediately |

Choose the level by weighing 3 factors:

- **Frequency:** how many people, and how often, meet it.
- **Impact:** how hard it is to get past it.
- **Persistence:** a one-time hurdle, or a cost paid on every visit.

A problem that is rare but makes completion impossible is still level 4.
A problem that is mild but hits every person on every visit can rise to 3.

Example: a "Submit claim" button that stays disabled for anyone who leaves an
optional field empty stops the task. Rate it 4, list it first, and keep the
score at 5 or lower.

## Computing the score

1. Start at 10.
2. For each quick-diagnostic question answered "no":
   - subtract about 2 when its worst linked problem is level 3 or 4;
   - subtract about 1 when its worst linked problem is level 1 or 2.
3. Apply the caps:
   - any open level 4 problem: score at most 5;
   - any open level 3 problem: score at most 8.
4. Check the result against the bands below, and move it into the band that
   fits the evidence.
5. Round to a whole number. State it as `N/10`.

## Bands

| Score | Fits when |
|---|---|
| 9-10 | Zero level 3 or 4 problems; 1 failed question at most |
| 6-8 | A few level 3 problems, or a handful of failed questions |
| 3-5 | A single level 4 problem, or a long list of failed questions |
| 0-2 | People cannot do the core tasks |

## Path to 10

For every problem at level 1 or above, write the change that removes it.
The list of those changes, ordered by level and then by effort, is the path to
10. A quick win is a change with small effort and a visible gain.
