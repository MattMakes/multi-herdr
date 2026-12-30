- `horch workflow check --tools` and `horch workflow plan` look for the program
  `ui-prop-tester` when a phase uses that skill. The message has the install
  command. `plan` does not look for it when the phase is off.
- The release check of a workflow reads the reports of its reviews, and lists
  each finding that is still open as a risk.
