- `wf-remove-technical-debt` keeps each error report that a phase adds
  harmless: it never fails, stops the command or changes its result or its exit
  status, and its code never writes, flushes or retries the output of the
  program. The final review runs at most 3 rounds, not 2. It notes an input that
  no caller can send, and a difference that needs a failed output or error
  stream, instead of holding the run open for them.
