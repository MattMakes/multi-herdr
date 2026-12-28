- `horch browser run-exclusive`: on a busy machine, a waiting command no longer
  runs before an earlier one because it counted 2 short free times of the lock
  as 1 long one.
