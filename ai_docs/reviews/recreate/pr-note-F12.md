## What changes

- The 5 shared intake personas select their playbook by the brief. A brief with a `Role file:` line selects the role file of `app-recreate`. A brief without one selects the role file of `skill-intake`.
- `app-recreator` denies Read on the web script bodies in `contaminated/*/runs/*/scripts/**`, and denies `horch tell intake-writer*` and `horch tell intake-reviewer*`. A clean role gets only its brief, which passes the leakage scan.
- The writer and reviewer playbooks of `app-recreate` describe the scaffold job with the paths of its briefs.
- The skill text describes `recreate standin publish`, the reserved unit ids `scaffold` and `standin`, the scan of a draft before its sanitizer, and the writer command for a `needs-fix` unit with an empty fix list.
- ADR 0205: application recreation writes to K from the other sides with exactly 2 commands, `handoff` and `standin publish`.
- Roster tests check the launched sandbox of each shared role, the whole persona body, and the identity of `app-recreator` and `intake-observer` in the count tests.

## Why

A code review of the application recreation work found that a recreation worker received the harvest playbook, that the scaffold job had no playbook text, and that the controller could read web script bodies and send free text to clean roles.

## Gotchas

- A Bash deny matches the start of a command. A `horch tell` with an option before the role name is not refused, and a Bash `cat` of a script body is not refused. `threat-model.md` states both limits.
