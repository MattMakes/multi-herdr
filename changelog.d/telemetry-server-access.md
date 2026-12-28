- The telemetry page and the review page open for writing only through the link
  that `horch telemetry open` or `horch review` opens. The link works 1 time.
  A page that you reload, or open in another way, only reads and names the
  command that opens it for writing. `horch review --no-open` prints the link.
- Sandboxed Claude workers and the checks of Codex workers cannot read the write
  token of the telemetry page, and no other site can show either page in a frame.
