- horch no longer reports a complete compaction as failed when the worker
  works again before horch sees it idle. horch types nothing into the busy
  turn. At the next stop, horch restores the mode of the pane and tells the
  worker to read its handoff file.
