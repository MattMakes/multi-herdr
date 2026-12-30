- While a usage limit blocks every pool of a teammate, automatic spawning no
  longer tries the launch again on each watchdog pass. It waits 30 s, then
  twice as long after each refusal, up to 1 h, and tries again soon after the
  pool resets. `horch ledger auto-spawn resume` ends the wait at once.
