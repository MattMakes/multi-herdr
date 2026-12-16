# Diagnosis detail

## 1. Goal and candidate actions

Open every analysis with the end user's aspiration, phrased the way that
person would say it. Examples: "stop overspending before payday", "cook
at home more on weeknights", "finish the job without paperwork later".
Metrics the company tracks (daily actives, sessions, seats) describe the
business outcome. They are never the aspiration.

Then list 3 to 5 behaviors that could move the person toward that
aspiration. Pick 1 key action and give the reason: it is close to the
aspiration, the product can make it easy, and it can repeat.

## 2. Action type

| Type | Example | What it can rely on |
|------|---------|---------------------|
| One-off | Buy a plan, import contacts once | A short spike of drive is enough |
| Repeated habit | Check the budget each morning | Must work when drive is low |
| Unwanted | Doom-scrolling a feed | Take away its cue, or add friction to that path |

What follows depends on the type. A repeated habit gets sections 4 to 8.
A one-off is judged by whether the person completes it: use sections 4 to
6, with no habit formula and no growth plan. An unwanted behavior gets a
removal design only: which cue to take away and which friction to add,
with no Starter Step, formula, growth or score.

## 3. Lens order

Triage in this order. Rate any lens you have evidence for, whatever the
others show, and mark the rest skipped or unknown:

1. **Cue.** Does anything remind the person at the moment the action
   makes sense? No cue means no action, whatever the drive.
2. **Ease.** Can the person do it with the time, money, effort, focus,
   social comfort and routine they have right now? Run the audit below.
3. **Drive.** Does the person want the result enough?

In practice the first two explain most drop-off. Teams often jump to
drive (rewards, copy, gamification) because it feels like the obvious
lever. Point this out when it happens.

Place the action against the Action Line: with the current drive and
ease, would a well-timed cue produce the action? If not, the cue is
wasted until ease or drive moves.

## 4. Friction audit (adapted Ability Chain)

These 6 factors are this skill's audit, adapted from Fogg's Ability Chain.
Rate each factor from 1 to 5. 1 = major friction. 5 = no friction.

| Factor | Question to ask |
|--------|-----------------|
| Duration | How many seconds or minutes does it take? |
| Cost | Does the person need to pay, or commit money? |
| Body work | What physical input is needed: taps, clicks, typing? |
| Thinking load | How many decisions or puzzles does the person meet? |
| Social fit | Would the person feel awkward, judged or exposed? |
| Familiarity | Does it break a routine the person already has? |

Output template:

| Factor | Rating | Why |
|--------|--------|-----|
| Duration | 3 | ... |
| Cost | 5 | ... |
| Body work | 2 | ... |
| Thinking load | 1 | **Bottleneck.** ... |
| Social fit | 4 | ... |
| Familiarity | 3 | ... |

The factor with the lowest rating is the bottleneck. A chain fails at
its weakest link, so fix the bottleneck before any other factor, even
when a different factor gets more complaints. On a tie, fix the factor
that is cheaper to change first and say so.

Worked example (recipe planner, new user builds a weekly meal plan):
thinking load rates 1 because the person faces 21 empty meal slots and
a large catalog. Fix: open with a prefilled sample week the person can
edit or accept in one tap.

## 5. Shrink the action

When the key action is too big, find the Starter Step: the smallest
version that still counts. Typical forms: fill 1 field, tap 1 item,
just open the view that shows status.

Check: someone who is tired and having a rough day still manages it in
about 30 seconds. If not, shrink again.

Supporting moves: presets, values filled in from what the product
already knows, templates, and pushing optional questions to a later
visit.

Worked example (budgeting app, 18 percent link a bank): the bank link
asks for trust and many decisions at once (thinking load, social fit).
Starter Step: type 1 expense by hand and see the month's total change.
Offer the bank link later, once the person has seen value.

## 6. Cues

Sort each existing cue into one kind:

- **Inner**: something the person already remembers or feels, with no
  help from the product.
- **Surroundings**: something visible where the person is, for example a
  badge, a widget, a sticker on the device.
- **Product message**: a push, email or text the product sends.

Good cues fire on a real event (a payment arrived), a state (the plan
for tomorrow is empty) or a threshold (80 percent of budget spent).
A routine reminder at a time the person chose stays while it is useful to
them. Flag these as noise: timer reminders the person did not ask for, and
generic "we miss you" or "come back" messages.

Before a product message goes out, ask three questions:

1. Does this person already have the drive and the ease to act now?
2. Would they be glad to get it at this moment?
3. Does it help their current task?

Any "no" removes the message. For people who are fading, send fewer
messages, not more.

Worked example (a "we miss you" push sent to inactive accounts on a
3-day timer): this cue has no event behind it and mainly serves a
reactivation metric. Replace it with a single message that fires when
something that matters to that person happens, and lower the volume
for people who do not respond.

## 7. Habit formula

Write one sentence:

> After I <existing routine>, I will <tiny action>, and then <my
> celebration>.

- The routine must be specific and already happen every time, for
  example "close a job ticket", "pour my first coffee".
- The action is the Starter Step.
- The celebration is the person's own: a word, a gesture, a moment of
  "done". Product feedback is separate and arrives in about 1 second: a
  check mark, a sound, a short animation, a visible total.

Reject anchors that are not routines: a clock time ("at 9 a.m."), a
mood ("when I feel motivated"), a vague period ("in the evening").

Worked example (technicians forget to log parts): "After I close a job
ticket, I will tap the 1 part I used, and then I say 'logged'." The app
also shows a green check and updates the van stock. A time-of-day anchor such as "at
the end of the day" is rejected because nothing fixed happens then.

## 8. Growth

- Let the action grow when the person chooses to do more. Do not push
  the next level on a schedule.
- As visits without a message increase, send fewer messages.
- Keep the Starter Step available for good. A person in a low week falls
  back to it instead of leaving.
- Do not make value depend on doing the complete version or on paying
  for an upgrade the person did not choose.

## 9. Drop-off timing map

A timing pattern gives a hypothesis, not a cause, even with cohort data.
First check that the events are logged correctly, and look for other causes
such as crashes, billing failures or a release.

| When people leave | Hypothesis to test |
|-------------------|--------------------|
| Weak activation | First action is too hard |
| After day 1 | Cue is missing or arrives at the wrong time |
| Around day 7 | Drive fades while the action is still hard |
| Around day 30 | No habit formed and no inner cue |
| A feature is rarely used | Friction on that feature |
| Alert fatigue, mute or unsubscribe | Messages reach people who cannot act |

The day markers are rules of thumb, not study results. Say so.

### No timing data

Without numbers on when people leave, state that any
time-based cause above is an assumption. Ask:

1. What share of new accounts finish the key action on day 1?
2. What share return on day 2, day 7 and day 30?
3. Where in the first-run flow do most people stop?
4. Which messages get opened, and which get muted?
5. Which features do retained users use that churned users never tried?
