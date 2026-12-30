- `horch ledger set-check` works again after the `horch ledger finish` that ran
  the check, recheck or land step was killed. It resets that step. Before, it
  told you to wait for a finish that was gone.
- `horch ledger steps` shows `interrupted` for a running step whose
  `horch ledger finish` is gone.
