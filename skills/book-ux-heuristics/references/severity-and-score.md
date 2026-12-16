# Severity and score

## Severity levels

| Level | Name | What people experience | When to fix |
|---|---|---|---|
| 0 | Not a problem | A matter of preference | No action |
| 1 | Cosmetic | A small irritation | When time allows |
| 2 | Minor | Delay or annoyance | Next planned fix |
| 3 | Major | Many people fail the task | Soon, high priority |
| 4 | Blocker | Nobody, or a whole affected group, can complete the task | Immediately |

Choose the level by weighing 3 factors:

- **Frequency:** how many people, and how often, meet it.
- **Impact:** how hard it is to get past it.
- **Persistence:** a one-time hurdle, or a cost paid on every visit.

A problem that is rare but makes completion impossible is still level 4, and
so is one that shuts out a group, such as screen reader or keyboard users.
A problem that is mild but hits every person on every visit can rise to 3.

Example: a "Submit claim" button that stays disabled for anyone who leaves an
optional field empty stops the task. Rate it 4, list it first, and keep the
score at 5 or lower.

## Computing the score

1. Start at 10.
2. Take the confirmed problems from every applicable pass: quick pass, self-
   evidence, full inspection, deceptive design, accessibility and
   localization. File each problem under 1 rule it breaks.
3. For each rule with a problem:
   - subtract 2 when its worst problem is level 3 or 4;
   - subtract 1 when its worst problem is level 1 or 2.
4. Floor the result at 0.
5. Apply the caps last:
   - any open level 4 problem: score at most 5;
   - any open level 3 problem: score at most 8;
   - any quick-pass question or essential access check unknown: at most 8.
6. State it as `N/10`, and read its band from the number. Never move a score
   to fit a band.

## Bands

| Score | Meaning |
|---|---|
| 9-10 | No level 3 or 4 problem, and at most 1 point lost |
| 6-8 | Usable, with problems or unchecked items to clear |
| 3-5 | A blocker, or many broken rules |
| 0-2 | Broken across most of what was assessed |

## Path to 10

For every problem at level 1 or above, write the change that removes it.
The list of those changes, ordered by level and then by effort, is the path to
10. A quick win is a change with small effort and a visible gain.
