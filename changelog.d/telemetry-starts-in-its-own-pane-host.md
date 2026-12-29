- The telemetry collector of a fleet no longer starts in a pane of another
  fleet. With Herdr and Herdr Core both open, `horch telemetry ensure` typed
  its command into any workspace named `horch telemetry`, also one of a fleet
  with another state folder. It now uses a workspace of the other pane host
  only when a collector of the same state folder ran there.
