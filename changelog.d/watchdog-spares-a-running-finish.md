- The watchdog no longer stops a worker while its `horch ledger finish` runs,
  also after the worker records other progress. When a finish writes nothing
  to its logs for 60 minutes, horch tells the orchestrator and stops nobody.
