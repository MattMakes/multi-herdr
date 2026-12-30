- An experiment loop of `wf-research` no longer lands product code. When the loop
  ends, `metric-search-loop` saves the kept change as `experiments/best.patch`
  and puts the project files back. A separate ticket with a review lands it.
- A research task whose experiment made copies, caches or a virtual environment
  can now finish: `experiments/.gitignore` keeps them out of git.
- `experiment-runner` always asks for a yes to the expected cost before it starts
  a paid resource, also when the approved plan names it.
- `isolated-experiment-runs` now gives every container command of a reproduction
  and of an experiment loop.
- `session-lookup` also searches the sessions that ran in `.worktrees/`, and it
  reports how many files it left out when nothing matches.
