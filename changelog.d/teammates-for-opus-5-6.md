- `comment-remover` uses the 5-minute prompt cache in place of the 1-hour
  cache. Its cache writes cost less, and its sessions are too short to use the
  longer cache.
- `staff-engineer` and `researcher` no longer tell the worker to use subagents,
  which the fleet forbids.
- The description of `opus-creative` names Opus with no version number.
