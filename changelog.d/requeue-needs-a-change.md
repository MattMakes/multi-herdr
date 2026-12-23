- `horch ledger requeue` refuses a task that is held after failed attempts
  while its ticket and its persona are those of the last attempt. The refusal
  names each choice with its command. Refresh a changed ticket or move the
  task to its fallback persona first, or repeat it as it is with
  `horch ledger requeue T-<n> --same "<why>"`.
