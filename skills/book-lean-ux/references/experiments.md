# Experiments

## Choose the cheapest test

Match the question to the cheapest test that can answer it. The list goes
from lowest cost and confidence to highest. Move up a level only when the
level below cannot give enough confidence.

| # | Test | Answers | Do not use it when |
|---|---|---|---|
| 1 | Paper sketches of the screens | Does the flow and the concept make sense? | You need to see real task timing or real demand |
| 2 | Clickable mockup | Can people finish the task? | The question is about value or willingness to pay |
| 3 | Manual service (people do by hand what the product would do) | Do people get real value from the service? | You need to know whether automation works at scale |
| 4 | Front end that looks automated, while a hidden person does the work behind it | Does an automated feature deliver value before you build the automation? | The task needs instant replies a person cannot give, or you cannot tell users it is a test |
| 5 | One promotional page that has a sign-up button | Does anyone want this? | You already have demand data, or you cannot tell visitors the product is not ready |
| 6 | Split test of live variants | Which of two built designs performs better at scale? | Traffic is below about 1000 users per variant, or the variants are not built yet |

If the planned test is more polished than its question needs, suggest the
cheaper level that answers the same question.

## Sample size

| Test | Participants |
|---|---|
| Qualitative usability test | About 5 |
| Survey or preference test | 20 or more |
| Split test | 1000 or more users per variant |

These counts, and the 1000 users of row 6 above, are unsourced rules of thumb.

When traffic cannot reach 1000 users per variant within the time box, advise
against the split test. Suggest instead a prototype test with 5 users, or a
first-click test.

Example: a shop gets 300 visitors per week and wants to compare 2 layouts
of its checkout button in a split test. That is too little traffic for a
reliable result. Put both layouts in front of 5 users on a prototype, or
run a first-click test on them.

## Set criteria first

Write the pass line, the fail line and the duration before the test starts.
If the team picks criteria after it sees the data, the result is not
evidence. Say so, and ask for fixed criteria next time.

## Ethics

- A demand page or a fake feature says plainly that the product is a test or
  not yet available, and lets people opt out.
- Every research participant gives informed consent and can stop at any
  time.

## Recommendation format

```
Question: <what the team needs to learn>
Test: <type> (level <n>)
Why not cheaper: <reason, or "this is the cheapest level">
Sample: <number>
Pass line: <value>. Fail line: <value>
Duration: <time>
Disclosure and consent: <how participants are told>
Follow-up: <next step after the result>
```

Example. Question: is there demand for a service that reminds people to
water their plants? Nothing is built yet.

```
Test: one promotional page that has a sign-up button (level 5)
Sample: 400 visitors from a small ad campaign
Pass line: 5 percent sign up. Fail line: 2 percent or less
Duration: 2 weeks
Disclosure: the thank-you screen says the service is not live yet and
offers to delete the email address
Follow-up: interview 5 of the people who signed up about how they care
for plants today
```
