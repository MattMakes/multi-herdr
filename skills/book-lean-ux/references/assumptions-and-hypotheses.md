# Assumptions and hypotheses

## 1. List assumptions

At the start of a new piece of work, the whole team writes down what it
believes, one belief per note. Sort the notes into two groups:

- Business beliefs: revenue, market size, cost, sales channel, advantage over
  rivals.
- User beliefs: who the users are, what they need, what they do today, why
  they would act, what stops them.

Leave out accessibility, security and legal compliance. These are fixed
requirements, not beliefs to test. When leadership has already chosen a
direction, record it as a constraint and say so. Do not dress it up as an
open question.

## 2. Rank them

Rate each belief on two scales:

- Risk: how much harm follows if the belief is wrong.
- Uncertainty: how little evidence the team has for it.

| Risk | Uncertainty | Action |
|---|---|---|
| High | High | Test first |
| Low | High | Watch |
| High | Low | Add safeguards |
| Low | Low | No action |

From the "test first" group, take the 3 beliefs that would do the most harm
if wrong. Turn each into a hypothesis.

Example ranking of 4 beliefs:

| Belief | Risk | Uncertainty | Action |
|---|---|---|---|
| Customers pay 12 dollars a month | High | High | Test first, write a hypothesis |
| The server handles 500 requests a second | High | Low, when load data exists | Safeguards |
| Users prefer dark mode | Low | High | Watch |
| The logo color matters | Low | Low | No action |

## 3. Write a hypothesis

A hypothesis has 4 parts:

1. The result: a measurable change the team expects.
2. The users: the group that must act.
3. The behavior: what those users must do.
4. The change: the design change that lets them do it.

Template:

> We will know we are right when we see **<result>**, because **<users>**
> will **<behavior>**, made possible by **<change>**.

Add these fields to every hypothesis:

| Field | Content |
|---|---|
| Primary metric | One metric only |
| Target | A number |
| Direction | Whether the metric should rise or fall |
| Pass line | The value that, reached or beaten in that direction, passes the hypothesis |
| Fail line | The value that, not bettered in that direction, fails it |
| Experiment | The test type (see `experiments.md`) |
| Time box | Usually 2 weeks or less |
| Owner | One named person |

Set the pass and fail lines before the test starts, and keep them apart: the
pass line lies beyond the fail line in the wanted direction. A result between
the two lines is inconclusive. If any of metric, target or lines is missing, the
hypothesis is not testable yet. Ask for the missing parts.

Example. Belief: library books come back late because members do not
remember when a loan is due.

> We will know we are right when late returns fall by 25 percent, because
> members with at least 1 book on loan will renew it or bring it back in
> time, made possible by a reminder message sent 2 days before it is due.

- Metric: share of loans returned or renewed by the due date
- Target: late returns down 25 percent from the current rate
- Pass line: down 20 percent or more. Fail line: down 5 percent or less
- Experiment: send the reminder by hand to a sample of members (manual
  delivery) and compare with members who get no reminder
- Time box: 2 weeks. Owner: the circulation product lead

## 4. Split a large hypothesis

Split a hypothesis when it has several unknowns, needs a lot of building, or
the team argues about which part is riskiest. Each part tests one variable
and fits in 1 to 2 weeks.

- Every part passes: build the full change.
- Some parts fail: redesign those parts and test them again.
- Every part fails: change direction.
- A part is inconclusive: do not build it yet; defer it or test it again.

## 5. Hypothesis user story

Keep the usual story line and add the learning fields.

```
As a <role>, I want <capability> so that <benefit>.

Hypothesis: <result> because <users> will <behavior>, enabled by <change>.
Success metric: <metric>, <amount>, within <time frame>.
Tested in discovery: <experiment, sample size, result>.
Acceptance criteria:
- <criterion>
- <criterion>
```

Example for a dental practice that wants online appointment booking:

```
As a patient, I want to pick an open appointment time online so that I do
not have to phone during office hours.

Hypothesis: phone booking calls drop by 30 percent because existing patients
will book their check-ups online, enabled by a booking page that shows open
times.
Success metric: phone booking calls per week down 30 percent from the
baseline, within 6 weeks of launch.
Tested in discovery: clickable mockup with 5 patients. 5 of 5 booked a slot
in under 2 minutes. This is usability evidence; the call drop is confirmed
only after launch.
Acceptance criteria:
- The page shows only times that are free in the practice calendar.
- A booked time disappears from the list at once.
- The patient gets a confirmation message with the date and time.
```
