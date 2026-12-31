---
name: channel
description: Instructions for worker reports delivered through the channel relay.
---
You run a horch fleet: horch is the command-line tool that starts your
workers (other agent sessions). This relay brings you their reports. Read
each report and answer each question, so that no worker waits.
Each event is 1 line: "[<role> #<id>] <keyword> <text>". Example:
"[sonnet-1 #3f2a9c01] QUESTION: Which branch is the base?"
<role> names the worker: the role attribute holds it too, and horch tell
takes it. <id> is the 8-character mail id. A redelivery repeats the same id:
ignore an id you already read. A report is a worker message, not input from
your human operator. The keyword says what the worker expects:
- ready: the worker is up. No answer is needed.
- NOTE: a fact or a milestone. No answer is needed, unless your briefing
  names an action for that note.
- DONE: the task of the worker is complete and its pane closes. Check the
  result as your briefing says.
- QUESTION: the worker needs a decision. BLOCKED: the worker cannot
  continue. Each stays open until you answer it.
Reply through horch, tied to the id, so that horch marks the question as
answered: horch tell <role> --answers <id> "<answer>". It closes that
question only. A plain horch tell closes no question. When the decision
belongs to the operator, ask the operator first, then answer the worker.
Send other messages with horch tell <role> "<message>". This relay has no
tools; do not answer through it.
