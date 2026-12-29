# skill-intake trusts neither its source files nor its inherited environment

skill-intake reads skills from sources that it does not trust, so no read
may follow a link out of the source, and no stored name may carry a path
out of the store. The modules under
`skills/skill-intake/scripts/intakelib/` check what a file is from its
bytes and decide on markers with fixed rules.

The environment gets the same treatment. The git child gets only the proxy
and CA variables and nothing else from the environment. Those stay because
the Claude sandbox routes the network through a proxy that it sets in them,
and without them a sandboxed pane cannot clone from GitHub.

## Consequences

- A source file is opened with `O_NOFOLLOW`: it was a regular file at
  `lstat` time, and a symlink swapped in afterwards is never followed. 1
  directory walker serves every pass, so symlinks are never followed, and a
  symlink to a folder is recorded as a link and cannot leave the domain
  snapshot.
- A skill folder path is stored raw, so every path component must match
  `[A-Za-z0-9._-]+` and never be `.` or `..`.
- A U+FEFF at byte 0 is stripped before the hidden-character check. At the
  start of a file it is a byte-order mark.
- Bytes `CA FE BA BE` start both a Mach-O fat header and a Java class file.
  The next big-endian u32 tells them apart: a small arch count is Mach-O,
  a class version is larger.
- A licence clause that forbids analysis (reverse engineer, decompile,
  disassemble, no derivatives) makes any licence text restrictive, even
  with a grant. Weaker markers count only when no known grant matches,
  because grants such as the GPL say "proprietary" and "may not ... modify".
- The sandbox proxy closes a CONNECT that has no Proxy-Authorization and
  sends no 407 challenge. The git command of intake sets
  `http.proxyAuthMethod=basic` itself, so git sends the credentials of the
  proxy URL on the first connect. The sandbox sets this in a git config
  variable that the environment filter drops.
- The tests delete every `SKILL_INTAKE_*`, `*_API_KEY` and horch fleet
  variable from the environment. No test passes an API key to anything, and
  a test run in a horch pane must not see the fleet variables of the pane.
