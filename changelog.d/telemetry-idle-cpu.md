- The telemetry server no longer keeps 1 CPU core busy when nothing changes.
  It read every session record, searched for each missing transcript and built
  the snapshot again on every tick. Now it reads only what changed.
- A late change of an ended session shows in telemetry after 30 s at most. A
  session that runs still shows its changes at the next tick.
