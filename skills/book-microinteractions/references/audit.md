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
| C6 | Fades for experts | Teaching guidance, if any, shrinks with repeat use. None, or only stable labels, is a yes. |
| C7 | Modes under control | There is no unneeded alternate state, or the active one is plainly visible. |
| C8 | Usable cold | A person seeing it for the first time can finish it without help. |

An **unknown** check: ask the requester for the fact you lack, and do not count it
as a pass.

## Blockers

Check each that applies, beside C1 to C8:

- the whole moment works by keyboard, with visible focus;
- the control exposes its name, role and state to assistive technology;
- no state is shown by color alone;
- every hard limit in `SKILL.md` holds.

A failed blocker caps the score at 4. An unknown one caps it at 8.

## Scoring

1. Count the passes, P (0 to 8).
2. Compute P / 8 × 10.
3. Round to a whole number. A value that ends in exactly .5 goes up.
4. Apply the blocker caps.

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
Blockers: <failed or unknown ones>, or none
Failed:
- C<k> <check name>: <what is wrong> -> Fix: <one concrete change with numbers or labels>
```

Give exactly 1 fix per failed check. Then add the four-part breakdown when
the user wants more than the score.

## Worked examples

**Sign-up button labelled "OK" that does not react for about 2 s, then shows a
green banner, with no busy or disabled look.**

- C1 passes: the button is visible.
- C2 fails: no busy, disabled or done state. Fix: while the request runs,
  show the spinner and disable the button so a second click does nothing.
- C3 passes: a button that submits is familiar.
- C4 fails: nothing changes for about 2 s. Fix: show a pressed state at once,
  then a spinner inside the button.
- C5 fails: a page-wide banner for a small action. Fix: change the button to
  "Subscribed ✓" for about 2 s instead.
- C6 passes: there is no guidance to shrink.
- C7 passes: there is no alternate mode.
- C8 fails: "OK" does not say what happens. Fix: label the button with its
  result, "Subscribe".
- Keyboard and assistive technology support were not described: unknown
  blockers, cap 8.
- 4 of 8 pass: 4 / 8 × 10 = 5. The cap does not lower it. Score 5.

**Score arithmetic.** 5 of 8 pass: 5 / 8 × 10 = 6.25 → 6.
Band: works but feels generic.

**Mail list where a 2-finger swipe is the only way to archive.**

- C1 fails. Fix: add a visible Archive button or menu item. Keep the swipe as
  a shortcut, reveal part of the swipe action as a hint, coach it once, and
  offer undo after each archive.
- With no keyboard path, a blocker fails: the score is 4 or lower.
