- The telemetry server no longer keeps 1 CPU core busy when nothing changes.
  It read every session record, searched for each missing transcript and built
  the snapshot again on every tick. Now it reads only what changed.
- A late change of an ended session shows in telemetry after 30 s at most. A
  session that runs still shows its changes at the next tick.
- The telemetry server no longer reads a whole transcript again each time it
  grows. The skill data of its page comes from the new lines only, so large
  sessions that are busy cost much less CPU. With no page open, the server
  updates that skill data each 30 s.
