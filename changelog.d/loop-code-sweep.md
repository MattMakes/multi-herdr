- The code sweep fails a review report that horch cannot read. Before, a
  finding in another format was lost and the step passed. The review ticket
  now states the form of the report.
- An open Critical finding stays open in each later round of the code sweep
  until a reviewer writes `- F<n> fixed` or the orchestrator waives it.
- A code-sweep round whose review is open, lost or unreadable leaves its
  change to the next round. Before, that change was never reviewed.
- A code-sweep round after a rebase no longer reviews the changes of other
  tasks.
- A new wording no longer settles an answer that a code-sweep reviewer
  rejected, before the reviewers of the next round rule on it.
- `horch ledger finish --rereview` reviews a round again at most 2 times.
  Then the orchestrator gets a QUESTION that names the lost reports.
