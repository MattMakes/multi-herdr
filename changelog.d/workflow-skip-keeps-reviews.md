- `horch workflow plan --skip` loses no question. When it leaves out each fix
  phase of a review, the operator is asked if the review accepts the work.
  The gate of a skipped last phase is asked before the closing steps.
- `horch workflow plan` refuses a repository check with a comment, a backtick
  or an open quote, and a `--scope` outside the project. It stops when git
  cannot say which reports are old. `horch workflow check` refuses a comment
  in a check, and a line break or a `|` in a title or a gate.
- `horch workflow plan --out` never replaces or removes a file that a person
  wrote or changed, also with `--force`, and names each ticket that it
  removes. It cannot replace the files that an older horch planned: move them
  away first.
- `horch workflow plan --out --json` has the defaults, the dropped questions
  and the questions before the closing steps. `MAP.md` records `--skip` and
  `--include`, and `plan --next` reads them.
- An indented `- [ ]` line in a review report is an open finding.
- `horch workflow plan --dir` warns about hooks that a claim does not run.
