# Fires of wf-trust-the-tests

The text above the first dated section is written by hand. `--verify` reads only
the last section.

**No fire has passed yet.** The first passing fire is the work of T-888.

### Trials 1 to 4

Trials 1 to 3 wrote no section. I stopped each of them by the process id of the
script, on 2026-12-27.

- Trial 1: the orchestrator pane waited at the "Loading development channels"
  dialog. The script now answers it.
- Trial 2: no worker started, because the load was 61 to 85 and the auto-spawn
  limit is 32. A fire now sets `auto_spawn_max_load_factor` 4 for itself.
- Trial 3: the orchestrator never started. Its launch line was cut at 1024
  bytes (the next part).
- Trial 4 (run folder `20261228T030938Z-4d4717`): tasks 1 and 2 were done and
  landed. At 03:40:47Z auto-spawn refused task 3 with
  `pool_pace: claude at limit 1.5x: pace 1.5x`. If its section says
  `Verdict: fail` with the outcome `time limit`, the cause is this hold. The
  script of trial 4 had no `held by quota` result.
- Trial 4, from 04:30:14Z: the operator allowed the quota, so I set
  `auto_spawn_max_pace` 3 in the `policy.json` of its private state folder. It
  ran with the limit 1.5 before that time. The section of trial 4 names only
  the load factor, because its script did not know the pace row yet.

### The 1024 byte line limit of a new pane

`horch fleet` and `horch spawn` type the launch command into a new pane and do
not wait for its shell (for a worker, `crates/horch-core/src/execution/service.rs`). macOS
keeps 1024 bytes of a line that no program reads yet, so the line is cut and
Enter is lost. `stty -icanon` in the pane shell does not prevent it. The fire
types a long command as `. <file>`. Ticket 127 is for `horch`.

These commands reproduce it on a real herdr. They use a private session and an
empty environment, so they cannot reach the server of a fleet.

```bash
d=$(mktemp -d "${TMPDIR:-/tmp}/pane-line.XXXXXX")
session="pane-line-$$"
h() { env -i HOME="$HOME" PATH="$PATH" TERM=xterm-256color HERDR_SESSION="$session" HERDR_CONFIG_PATH="$d/config.toml" herdr "$@"; }
new_pane() { h workspace create --cwd "$d" --no-focus | python3 -I -c 'import json,sys; print(json.load(sys.stdin)["result"]["root_pane"]["pane_id"])'; }
printf '#!/bin/sh\nsleep 3\nexec /bin/zsh "$@"\n' > "$d/shell" && chmod +x "$d/shell"
printf '[terminal]\ndefault_shell = "%s"\nshell_mode = "non_login"\n' "$d/shell" > "$d/config.toml"
h server >/dev/null 2>&1 &
server=$!
sleep 5
long=$(printf 'x%.0s' $(seq 2000))

h pane run "$(new_pane)" "printf %s $long | wc -c > $d/typed.txt" >/dev/null
sleep 30
echo "typed: $(cat "$d/typed.txt" 2>/dev/null || echo 'no output, the line was cut and Enter was lost')"

printf '%s\n' "printf %s $long | wc -c > $d/sourced.txt" > "$d/line"
h pane run "$(new_pane)" ". '$d/line'" >/dev/null
sleep 30
echo "sourced: $(cat "$d/sourced.txt" 2>/dev/null || echo 'no output')"

h server stop >/dev/null
kill "$server" 2>/dev/null
wait "$server" 2>/dev/null
h session delete "$session" >/dev/null
rm -rf "$d"
```

Result on 2026-12-27, herdr 0.8.0 on Darwin 25.5.0:

```text
typed: no output, the line was cut and Enter was lost
sourced:     2000
```
