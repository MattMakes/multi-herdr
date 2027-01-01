# A running background program keeps a quiet worker for 6 hours

A program that the harness of a worker started in its own process group after
the claim keeps a quiet worker for 6 h after its last progress, and not longer.

A worker that waits for its own long program writes nothing. The watchdog read
the agent process, the pane, the transcript and the timer on the screen, but
never the programs below the agent. It reaped a worker 30 min after its last
output, and the reap ended a live test of 2.5 h.

The watchdog now lists the processes below the agent in each check. A check in
which nothing else moved is `no_progress` with 0 rounds while such a program
runs. The first one gives the orchestrator 1 wake with the name, the PID and
the age of each program, the end of the 6 h, and the time of the reap. After
the limit the normal rounds of [ADR 0269](0269-the-watchdog-and-the-spawns-have-time-limits.md)
start, and their notes name the program too.

The limit is 6 h because of the recorded waits: of 7037 progress lines with
`waiting:`, the next entry of the worker came after 2 h or more for 108, after
4 h or more for 55, after 6 h or more for 35 and after 8 h or more for 34.

Rejected:

- Each child process counts: MCP servers and `caffeinate` live as long as the
  agent. They stay in its process group or start before the claim.
- Only a program that uses processor time counts: a real script that waited for
  another task used 0.12 s in 18 min, and the idle git file monitor of Claude
  Code used 0.29 s in 31 min. The time does not separate work from a hang.
- No limit: a program that hangs would hold its task for ever.

## Consequences

- A worker that hangs beside a program that hangs is reaped after 6.5 h and not
  after 30 min. The orchestrator hears about it at the first quiet check and
  can reap it by hand.
- A worker that needs more than 6 h records `waiting: <what>`, which holds for
  24 h.
- Claude Code starts `git fsmonitor--daemon run` in its own group after the
  claim. It is the 1 program that the watchdog knows by its command and leaves
  out. A new helper of a harness that behaves like it holds each quiet worker
  for 6 h until it is added in `taskledger/background.rs`.
- The name of a program is its file name and its first argument that is no
  option. The whole command can hold a secret, and the note goes to the ledger
  and to the orchestrator.
- While herdr shows `working`, the checks of the herdr fallback come first,
  because they count as progress. The 6 h start after them.
- When `ps` fails, no program is known in that check. 1 such check adds 1
  round, and the next good one sets it to 0.
