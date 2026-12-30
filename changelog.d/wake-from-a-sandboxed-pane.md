- A message to the orchestrator that a worker cannot deliver itself now arrives
  within 1 minute. Before, such a message could wait until the orchestrator ran
  `horch inbox`, and a run with no other live worker could stop there.
