- A Claude worker that said `COMPACT-READY` and ended its turn is compacted at
  once, also when a background command of it still runs. Before, the job waited
  30 minutes and failed. The background command goes on.
- When a compaction fails, the worker gets 1 message to go on with its task, in
  addition to the `BLOCKED:` line to the orchestrator.
