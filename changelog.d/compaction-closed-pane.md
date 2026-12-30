- A compaction ends at once when the pane of the worker closes. horch no
  longer waits up to 30 minutes and then reports the compaction as failed. A
  backend that does not answer for a moment is not a closed pane.
