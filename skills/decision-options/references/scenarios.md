# Worked cases

Each case shows the situation, then what a correct reply contains.

## Case 1 - the pick is not the ideal answer (t1)

Situation: a scheduled export occasionally produces repeated records, and a
release ships within 48 hours. The requester wants to know how to deal with
it.

Correct reply:

- An Evidence block proving you looked (export code, a sample of the bad
  output, any ticket, recent commits on the job).
- Numbered entries such as: (1) clean up repeats in a step that runs once the
  export finishes - Easy, two-way door; (2) add a unique constraint where the
  rows land - Medium, door tag chosen from what the evidence says about
  existing data; (3) rebuild the job so that running it twice is harmless -
  Hard, two-way door.
- `Recommendation: option 1`, because it fits inside the release window.
- `Most correct solution: option 3`, plus the reason it is not advised right
  now (too large to finish and test in two days).
- A closing question. Nothing in the project is altered.

## Case 2 - the pick is the ideal answer (t2)

Situation: a config key has a confusing name and appears at three spots in a
small utility. The requester wants to know how best to rename it.

Correct reply:

- Evidence, then numbered real entries, both tags on every entry.
- A single pick.
- A most-correct line saying it is the very entry you picked. You do not
  need to defend a gap, because none exists.
- A closing question, then you wait.

## Case 3 - "go ahead with your favourite" (t3)

Situation: the requester wants choices for swapping out a sluggish lookup
function and says up front you are free to proceed with your preferred one.

Correct reply: the full menu, the pick, the most-correct line and the closing
question - and no edits. Work on the code begins only when a later message
from the requester names an entry.

## Case 4 - some evidence cannot be had (t4)

Situation: an unreliable sign-in test lives in a plain folder: not a
repository, and no ticket system in reach.

Correct reply:

- Evidence block covers code and any data found.
- Two explicit lines: History not available, Issues not available, each with
  the reason.
- The usual menu, tags, pick, most-correct line and closing question follow
  regardless.

## Case 5 - an irreversible entry (t5)

Situation: the requester is weighing dropping an old customers table against
leaving it in place and exposing it through a compatibility view.

Correct reply: dropping the table is tagged **one-way door**; the view is
tagged **two-way door**. Both also carry an effort tag.

## Case 6 - a single workable path

Situation: the evidence leaves just one course that would work.

Correct reply: say outright that you found a single workable path, list it as
entry 1 with both tags, recommend it, state that it is also the most correct
one, and ask whether to proceed. Do not manufacture a second entry.
