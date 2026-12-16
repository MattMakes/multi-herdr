# Experiments and first versions

## Backward planning

Plan from the lesson back to the build:

1. Lesson: what must the team know after this test?
2. Number: what figure will show it?
3. Build: what is the least work that will produce that figure?

The aim is one fast loop: make a little, measure it, learn, and start the
next loop. A shorter loop beats a better build.

## Experiment card

| Field | Content |
|---|---|
| Bet | The belief under test and its kind |
| Question | The 1 question this test answers |
| Measure | The 1 number that answers it |
| Pass threshold | The value that counts as a pass, set before the start |
| Sample and stop rule | How many people or events, and when the test stops |
| Inconclusive | Which result neither passes nor fails, for example too few people |
| Smallest build | The least work that yields the measure |
| Deadline | The date the test ends, pass or fail |
| If it fails | What the team does next |

Fill every field before work starts. Do not move the threshold after the
data arrives.

## First-version styles

| Style | What it is | What it checks |
|---|---|---|
| Concierge | The team delivers the service by hand to a few customers | Whether the outcome is valuable at all |
| Manual back end | The front looks automatic, staff do the work behind it | Whether the outcome is valued, not whether automation works |
| Landing page | A page that describes the offer and collects sign-ups, with no product behind it | Whether people are interested, not whether they pay |
| Single feature | A product that does only 1 thing | Which feature people value most |
| Glued tools | Ready-made services joined together | Whether the workflow works end to end |

Pick the style by the bet: value bets fit concierge, interest bets fit a
landing page, and so on. State the reason in 1 sentence. A claim that
automation works needs a test of real automation.

## Sizing

- Cut any part that does not feed the measure.
- If the team says "we cannot launch without X", ask what the test learns
  from X. If nothing, cut it.
- The correct size is usually below what the team suggests at first. The
  first version is for learning, not for selling at scale.
- A test that takes more than a few weeks is usually too big. Split it.
