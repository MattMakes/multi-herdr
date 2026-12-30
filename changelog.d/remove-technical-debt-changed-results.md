- `wf-remove-technical-debt` lists under `## Changed results` each result that a
  repair changes, and your yes at the first gate approves that list. Each phase
  that changes code compares deep, huge, malformed and empty inputs, the time and
  the memory with the start commit. Between the gates no worker asks you about a
  changed result: it keeps the old one, or gives the debt row the state `later`
  with the reason. In the final review, only you accept a difference that is not
  in the list.
