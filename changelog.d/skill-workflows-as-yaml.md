- The 10 workflows that were built into the skills now live in
  `workflows/<id>/`, each with a guide. `horch workflow show <id>` and
  `horch workflow check` read them.
- `horch workflow plan` of these 10 workflows now needs an answer for each
  intake question: `--answer <question>=<text>`. `horch workflow show <id>`
  lists the questions. The phases, their order, their briefs and their gates
  are the same as before.
- The last review phase of each of these workflows now checks that its report
  ends with a `Verdict:` line, and each phase that edits only its own files
  now has the checks of the repository in its `Check` line.
