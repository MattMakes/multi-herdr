# Diagnostic: steps, lenses, score and verdict

## Counting steps to first value

Start the count at the real entry point, the one a customer actually uses. Stop it when the customer holds the thing the product promises (a saved note, a sent message, a printed photo), not when the screen to make it opens. Each of these adds 1, and one event counts once only:

- a wait (spinner, loading screen, verification email)
- a choice the customer must make
- a field the customer must fill
- any other tap or click, including one that only opens a screen or view

A screen that opens because of a counted tap, choice or field adds nothing more.

Report the count as a number. More than 3 fails diagnostic question 2.

## The 5 lenses, in order

1. **Simplicity**
   - How many steps does the main task take?
   - Does each screen ask the customer for 1 thing only?
   - Which settings should just be defaults?
   - What needs a tooltip, a tour or a help page to be understood? Each one is a defect.
2. **Focus**
   - Does every feature serve the purpose sentence? List the ones that do not. They go on the cut list.
3. **Behavior**
   - What does the customer see when something breaks, when a list is empty, when there is no connection, and when the server is slow?
   - Does it still feel good on the 50th use of the day, not only the first?
4. **Whole journey**
   - Marketing, sign-up, billing, support, cancellation and export of the customer's data. Each is part of the product. Use `journey.md` for a full audit.
5. **Hidden surfaces**
   - Error pages, settings screens, system emails and receipts.
   - Read the copy out loud. Copy that sounds wrong spoken is wrong.

## The 7 questions

Answer each with pass or fail.

| # | Question |
|---|----------|
| Q1 | Can the purpose be said in 1 sentence with 1 goal? |
| Q2 | Does a new customer reach first value in 3 steps or fewer? |
| Q3 | Did the reviewer use it with no guide and no help? |
| Q4 | Can someone show it running live, on the hardware that customers actually own? |
| Q5 | Does every element serve the purpose, with nothing left on the cut list? |
| Q6 | Are the failure and empty states as good as the best screen? |
| Q7 | Does it still work well on the 50th use of the day? |

## Score table

| Passes | Score |
|--------|-------|
| 7 | 10 |
| 6 | 9 |
| 5 | 7 |
| 4 | 6 |
| 3 | 4 |
| 2 | 3 |
| 1 | 2 |
| 0 | 0 |

For 2 or fewer passes the score is at most 3. The rows for 1 and 0 passes are this skill's default. Use a lower number when the work is worse than the count shows, and say why.

## Verdict

| Score | Verdict | What it means |
|-------|---------|---------------|
| 9-10 | PASS | The design is finished. Small notes may remain. |
| 5-8 | HOLD | Cuts and fixes are required before it ships. |
| 0-4 | HOLD | Go back to prototyping. |

Each of these makes the verdict HOLD, whatever the score:

- Q1 or Q4 failed. A purpose and a live demo are mandatory evidence.
- A dark pattern: a buried cancel path, a guilt screen, or a cancel that needs a support call.
- A step marked **not checked**, such as a purchase or a cancellation with no test path.
- In a whole-journey review, a journey score under 9.

There are only 2 verdict values. Always list the questions that failed, by number and text, and each blocker above that applies.

Without a reviewable artifact there is no verdict and no score. Give provisional notes only, headed "No verdict: no reviewable artifact", and say what artifact the verdict needs.
