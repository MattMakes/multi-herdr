- A task that reported an error with `--blocks-me` and went back to the queue
  starts again at once. Only its landing waits for the fix, and a cancelled fix
  no longer keeps it in the queue or sends a note that it waits.
