- A code-sweep reviewer whose teammate file denies `Write`, such as
  `rust-reviewer` or `architect-reviewer`, can deliver its findings.
  `horch ledger done --findings "Critical <n>, Important <n>, Minor <n>"`
  reads them from stdin, checks the form and the counts, and writes the
  findings file. The review ticket shows the command. A reviewer that writes
  the file itself works as before.
