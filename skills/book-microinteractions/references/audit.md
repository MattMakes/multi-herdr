# Audit: 8 checks and a 0-10 score

## The checks

Answer each with yes, no or unknown.

| # | Check | Yes when |
|---|---|---|
| C1 | Findable start | The control that begins the moment can be seen and located. |
| C2 | Current state shown | The control displays which state it is in now (on/off, busy, done). |
| C3 | Simple, familiar rules | The logic is easy to predict and follows the conventions of the platform. |
| C4 | Fast feedback | Something visible changes within roughly 100 ms of the input (an unsourced threshold). |
| C5 | Proportional feedback | The strength of the response fits how much the event matters. |
| C6 | Fades for experts | Guidance shrinks as a person uses the moment more often. |
| C7 | Modes under control | There is no unneeded alternate state, or the active one is plainly visible. |
| C8 | Usable cold | A person seeing it for the first time can finish it without help. |

An **unknown** check: ask the requester for the fact you lack, and do not count it
as a pass.

## Scoring

1. Count the passes, P (0 to 8).
2. Compute P / 8 × 10.
3. Round to a whole number. A value that ends in exactly .5 goes up.

| Passes | Raw | Score |
|---|---|---|
| 8 | 10.0 | 10 |
| 7 | 8.75 | 9 |
| 6 | 7.5 | 8 |
| 5 | 6.25 | 6 |
| 4 | 5.0 | 5 |
| 3 | 3.75 | 4 |
| 2 | 2.5 | 3 |
| 1 | 1.25 | 1 |
| 0 | 0.0 | 0 |

## Bands

| Score | Passes | Meaning |
|---|---|---|
| 9-10 | 7-8 | Strong. Polish only. |
| 8 | 6 | Solid, with clear gaps to close. |
| 5-6 | 4-5 | It works, but it feels generic. |
| 4 | 3 | Weak. Several basics are missing. |
| 0-3 | 0-2 | Basic trust is at risk. Fix this first. |

## Report shape

```
Score: <n>/10 (<band>)
Passes: <list of check ids>
Unknown: <check ids and the question for each>, or none
Failed:
- C<k> <check name>: <what is wrong> -> Fix: <one concrete change with numbers or labels>
```

Give exactly 1 fix per failed check. Then add the four-part breakdown when
the user wants more than the score.

## Worked examples

**Sign-up button labelled "OK" that does not react for about 2 s, then shows a
green banner, with no busy or disabled look.**

- C4 fails: nothing changes for about 2 s. Fix: show a pressed state at once,
  then a spinner inside the button.
- C2 fails: no busy, disabled or done state. Fix: while the request runs,
  show the spinner and disable the button so a second click does nothing.
- C1 and C3 pass. C8 fails or is unknown: "OK" does not say what happens.
  Fix: label the button with its result, "Subscribe".
- C5 is weak: a page-wide banner for a small action. Fix: change the button
  to "Subscribed ✓" for about 2 s instead.
- With at most 6 passes the score is 8 or lower.

**Score arithmetic.** 5 of 8 pass: 5 / 8 × 10 = 6.25 → 6.
Band: works but feels generic.

**Mail list where a 2-finger swipe is the only way to archive.**

- C1 fails. Fix: add a visible Archive button or menu item. Keep the swipe as
  a shortcut, reveal part of the swipe action as a hint, coach it once, and
  offer undo after each archive.
