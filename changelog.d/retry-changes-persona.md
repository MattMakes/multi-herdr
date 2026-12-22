- After 2 failed attempts with the same teammate, horch moves a task to its
  fallback teammate and records how the attempts ended. A task with no fallback
  is now held after 2 failed attempts, not after 3. A task with a fallback is
  held after the limit of the run (`--max-attempts`, default 3), as before.
- A handoff no longer counts as a failed attempt.
