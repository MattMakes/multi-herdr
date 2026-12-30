- The skill `data-migrations` no longer leaves stale rows after a backfill. The
  last pass starts after the last old writer has stopped, it corrects each row
  that differs and not only the empty ones, and the check compares every row.
