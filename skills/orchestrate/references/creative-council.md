# Creative council

1. Convene the creative council when the problem has no settled direction and the answer depends on ideas, not effort: a concept, a mechanic, a name, an architecture with no obvious shape, or a problem 2 ordinary attempts did not solve. Not for decided, review or mechanical work.
2. Write 1 ticket per seat with the same text: the brief, the hard constraints, the files to read, the job `diverge`, the seat's letter, and the output `ai_docs/designs/<slug>/design-<letter>.md`. Do not hint at the answer you expect.
3. Give the letters A, B and C to `fable-creative`, `astra-creative` and `opus-creative` in random order. Queue each seat with `horch ledger task <title> --persona <seat> --file <ticket> --check none`, then run the 3 spawn lines at once. Keep the letter-to-seat map in your notes only.
4. If a pool blocks a seat, run with the seats that start, at least 2. Do not put another model in the seat.
5. When the designs are in, queue a `fable-creative` task with a second ticket: the job `combine`, the design paths by letter, and the output `ai_docs/designs/<slug>/combined.md`.
6. Read `combined.md` and take its operator choices to the human. Then turn the chosen design into ordinary tickets for builders; the council writes designs, not code.
7. Run 1 council at a time. It is the only time the fleet has more than 1 top-tier session.
