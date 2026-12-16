# Repairing decay

Typical symptoms: tests that are skipped, workarounds, code nothing calls, absent error handling, and modules that grew too large.

## For each defect

Repair it when it lies inside the current task. When it does not, or the repair is not possible now, report it in a ticket or in your report. A code change for it, such as a wrapper around the bad part or a switched-off feature, needs an authorized ticket that names its scope, and it must leave the mainline green.

## Order of repair

1. Security.
2. Data integrity.
3. Error handling in frequently run code.
4. Hard core logic.
5. Style flaws in code that almost nobody edits.

## Scope rule for an agent

When the agent meets a defect outside the current request:

1. Finish the requested work.
2. Describe the defect and suggest a repair.
3. Apply the repair only if the user approves it, or if it falls inside the requested scope.

The agent never refactors without permission, never adds a refactor to every change, and never delays closing the task while it waits on a defect that has nothing to do with it.

### Example

While correcting how dates are formatted, the agent notices a separate function of 400 lines in that file. The agent corrects the date formatting, mentions the oversized function, and suggests a way to break it up. The split waits for the user's approval.

## Stopping decay across a team

- Track trends: test coverage, build time, lint warning count, complexity, release frequency, time to resolve incidents. Alert when a trend gets worse.
- Set aside a fixed share of team capacity for repair work. Roughly 20 percent is an unsourced starting value.
- Put quality gates in continuous integration.
- Hold blameless reviews after problems.
