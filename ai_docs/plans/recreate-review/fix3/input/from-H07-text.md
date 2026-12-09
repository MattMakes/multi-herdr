# From H07 (stand-in) for H12: skill text

1. `standin test` no longer accepts a caller Seatbelt as isolation (W07-F3). In a fleet pane it needs `--no-sandbox` with `SKILL_INTAKE_NO_SANDBOX=1`, or a run outside the pane. Say this in the reviewer and writer role text and in the stand-in reference. This is part of the known horch-core limit "local port for the writer and reviewer sandbox": put it in the Known limits section of 00-status.md.
2. A non-browser step without an exchange is now `missing`, not `excluded`.
3. A sanitizer may change wire data only. A change of units, capture losses, checks or steps makes `standin publish` refuse.
