- The mail courier no longer counts a failed send as sent. When the relay or
  the pane does not take a line for the orchestrator, the next digest names it,
  and a digest that failed is tried again after 5 minutes.
- The courier keeps the mail of a worker when it cannot read the role registry.
  Before, it acknowledged the mail, and the worker never got it.
- An old or quoted `Please run /login` text on the orchestrator screen no longer
  stops the mail. Only a login error in the newest message does.
- The courier types 1 mail at most 6 times into a worker pane. Then the
  orchestrator gets 1 NOTE, and the mail stays unread for `horch inbox`.
- 1 damaged mail file no longer stops the courier of a workspace. horch moves
  the file to `damaged/` beside `pending/` and tells the orchestrator its path.
