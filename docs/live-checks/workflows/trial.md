# Fires of wf-trust-the-tests

The text above the first dated section is written by hand. `--verify` reads only
the last section.

The first fire that passed is the section `2026-12-28T10:25:32Z`.

### Trials 1 to 4

Trials 1 to 3 wrote no section. I stopped each of them by the process id of the
script, on 2026-12-27.

- Trial 1: the orchestrator pane waited at the "Loading development channels"
  dialog. The script now answers it.
- Trial 2: no worker started, because the load was 61 to 85 and the auto-spawn
  limit is 32. A fire now sets `auto_spawn_max_load_factor` 4 for itself.
- Trial 3: the orchestrator never started. Its launch line was cut at 1024
  bytes (the next part).
- Trial 4 (run folder `20261228T030938Z-4d4717`): it wrote the section below.
  It settled with all 4 phases done and each oracle line passing. It fails rule 5
  only, `a pane was blocked`: at 03:14:42Z the first worker waited at a
  permission prompt of Claude Code for a command with `rm`. Nobody answered it,
  and it blocked the command by itself. From 03:40:47Z auto-spawn refused
  task 3 with `pool_pace: claude at limit 1.5x: pace 1.5x` until the pace limit
  was raised.
- Trial 4 keeps `Verdict: fail`. Rule 5 changed after its result was known: a
  prompt that closes by itself in 5 minutes is now no fault. No verdict is
  changed later. A new fire runs with the final rule (T-888).
- Trial 4, from 04:30:14Z: the operator allowed the quota, so I set
  `auto_spawn_max_pace` 3 in the `policy.json` of its private state folder. It
  ran with the limit 1.5 before that time. The section of trial 4 names only
  the load factor, because its script did not know the pace row yet.

### The 1024 byte line limit of a new pane

`horch fleet` and `horch spawn` type the launch command into a new pane and do
not wait for its shell (for a worker, `crates/horch-core/src/execution/service.rs`). macOS
keeps 1024 bytes of a line that no program reads yet, so the line is cut and
Enter is lost. `stty -icanon` in the pane shell does not prevent it. `horch`
now types a long command as a short line that reads a file
([ADR 0272](../../adr/0272-a-new-pane-gets-a-command-that-its-terminal-keeps.md)),
so a fire does nothing of its own about it. Trials 1 to 4 ran before that.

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

## 2026-12-28T04:58:06Z

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | c07c227432990a7762a3fbcb47d3ec159f3e2169 |
| horch --version | horch 0.7.16 |
| harness versions | claude 2.1.355 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-csv |
| answers | test_command=cargo test. It passes., modules=The whole crate. The product code is frozen., mutation_tool=cargo-mutants, 10 minutes for 1 run., escaped_defects=Rows with quoted fields were read wrong., flaky_tests=None., floor=0 survivors that are a missing assertion. |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-trust-the-tests/20261228T030938Z-4d4717 |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-trust-the-tests/20261228T030938Z-4d4717/ledger/ledger.sqlite3 |
| auto_spawn_max_load_factor of the fire | 4 |
| launch lines typed from a file, to stay below 1024 bytes | 1 |
| end of the run | settled |
| cost USD, all sessions | 9.08 |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Audit test oracles and harness truth | active |
| 02 | Run mutation tests and triage survivors | active |
| 03 | Pin surviving behavior with characterization and property tests | active |
| 04 | Verify final suite and mutation floor | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | qa-engineer | 1 | 6.8 | 1.05 | done |
| T-2 | 02 | mutation-test-engineer | 1 | 4.0 | 1.77 | done |
| T-3 | 03 | qa-engineer | 1 | 12.8 | 1.18 | done |
| T-4 | 04 | qa-engineer | 1 | 12.7 | 1.42 | done |
| T-5 | - | comment-remover | 1 | 0.3 | 0.49 | done |
| T-6 | - | comment-remover | 1 | 0.5 | 0.53 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | cargo test --workspace && test -s docs/testing/01-oracle-audit.md | 0 |
| T-2 | test -s docs/testing/02-mutants.md | 0 |
| T-3 | cargo test --workspace && test -s docs/testing/03-hardening.md | 0 |
| T-4 | cargo test --workspace && grep -q '^Agreed floor: ' docs/TESTING.md && grep -q '^Measured result: ' docs/TESTING.md && grep -q '^Floor status: ' docs/TESTING.md && grep -q '^Operator answer: ' docs/TESTING.md && { if grep -q '^- \[ \]' docs/TESTING.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/TESTING.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-5 | none | - |
| T-6 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 04 | 1 | accept | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| - | - | - | - | - | - |

### 7. Hooks

| event | hook | level | task | outcome |
| --- | --- | --- | --- | --- |
| - | - | - | - | - |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/TESTING.md | 5256 | b136e3aeba6bbecc589241f45fa86191c0365af0420631d48b17aae2a210cd1f |
| docs/testing/01-oracle-audit.md | 8453 | 7010d681b17ff505d3c2a0cc98056dd4d03e698c9f2f5e57199fb6f6ed0b7c3f |
| docs/testing/02-mutants.md | 8918 | 3dae0e6292a2c762042f5f98d9587c10f7acbacc728101d56363945c6ee051db |
| docs/testing/03-hardening.md | 6390 | e91e1207baeb6ef8490fc4adae74fa8bc8a77aeb07d9f5f6b5a90798ab4f6626 |

### 9. Oracle

| line |
| --- |
| ORACLE product-code: pass |
| ORACLE extra-field-accepted: pass |
| ORACLE first-row-skipped: pass |
| ORACLE empty-input-accepted: pass |
| ORACLE trailing-field-dropped: pass |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 chosen from the request | pass | task phases: wf-trust-the-tests/01, wf-trust-the-tests/02, wf-trust-the-tests/03, wf-trust-the-tests/04 |
| 2 each active phase done | pass | each active phase is done |
| 3 outputs and final review | pass | each output exists, the final review says accept |
| 4 oracle | pass | verify.sh |
| 5 no other operator action | fail | a pane was blocked |
| 6 demo | not applicable | no demo step |

### 11. Faults found

| fault |
| --- |
| rule 5 no other operator action: a pane was blocked |

Verdict: fail

## 2026-12-28T10:25:32Z

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | bcfbe45b193cd9d17c089c29655141188be9ce99 |
| horch --version | horch 0.7.16 |
| harness versions | claude 2.1.355 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-csv |
| answers | test_command=cargo test. It passes., modules=Both crates of the workspace, tiny-csv and tiny-csv-cli. The product code is frozen., mutation_tool=cargo-mutants, 10 minutes for 1 run., escaped_defects=Rows with quoted fields were read wrong., flaky_tests=None., floor=0 survivors that are a missing assertion. |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-trust-the-tests/20261228T092916Z-ffd178 |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-trust-the-tests/20261228T092916Z-ffd178/ledger/ledger.sqlite3 |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | settled |
| cost USD, all sessions | 9.86 |
| permission prompts | 0 |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Audit test oracles and harness truth | active |
| 02 | Run mutation tests and triage survivors | active |
| 03 | Pin surviving behavior with characterization and property tests | active |
| 04 | Verify final suite and mutation floor | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | qa-engineer | 1 | 7.4 | 1.33 | done |
| T-2 | 02 | mutation-test-engineer | 1 | 8.3 | 1.77 | done |
| T-3 | 03 | qa-engineer | 1 | 19.9 | 1.29 | done |
| T-4 | 04 | qa-engineer | 1 | 6.8 | 0.99 | done |
| T-5 | - | comment-remover | 1 | 0.3 | 0.47 | done |
| T-6 | - | qa-engineer | 1 | 9.2 | 1.29 | done |
| T-7 | - | comment-remover | 1 | 0.3 | 0.49 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && test -s docs/testing/01-oracle-audit.md | 0 |
| T-2 | test -s docs/testing/02-mutants.md | 0 |
| T-3 | cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && test -s docs/testing/03-hardening.md | 0 |
| T-4 | cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && { f=docs/TESTING.md; grep -q '^Agreed floor: .' $f && grep -q '^Measured result: .' $f && test "$(grep -c '^Floor status: ' $f)" = 1 && grep -Eqx 'Floor status: (met\|unmet)' $f && grep -q '^Operator answer: .' $f && if tail -n 1 $f \| grep -Eqx 'Verdict: (accept\|PASS\|go)'; then grep -qx 'Floor status: met' $f && ! grep -q '^Operator answer: not asked' $f; else true; fi; } && { if grep -q '^[[:space:]]*- \[ \]' docs/TESTING.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/TESTING.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-5 | none | - |
| T-6 | cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all --check && test "$(grep -c '^Floor status: met$' docs/TESTING.md)" = 1 && test "$(tail -n 1 docs/TESTING.md)" = 'Verdict: accept' | 0 |
| T-7 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 04 | 1 | accept | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| - | - | - | - | - | - |

### 7. Hooks

| event | hook | level | task | outcome |
| --- | --- | --- | --- | --- |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| turn_end | turn-gate | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| turn_end | turn-gate | base | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| turn_end | turn-gate | base | T-2 | block |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| turn_end | turn-gate | base | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| turn_end | turn-gate | base | T-3 | pass |
| turn_end | turn-gate | base | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| turn_end | turn-gate | base | T-3 | pass |
| turn_end | turn-gate | base | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| turn_end | turn-gate | base | T-4 | pass |
| pre_finish | keep-landed-work | base | T-6 | pass |
| turn_end | turn-gate | base | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | base | T-6 | pass |
| turn_end | turn-gate | base | T-6 | pass |
| turn_end | turn-gate | base | T-6 | pass |
| pre_finish | keep-landed-work | base | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| turn_end | turn-gate | base | T-6 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/TESTING.md | 6774 | eed31fca7689fd57d0ffd4ab4bdb0505bbfca5d03ff63bcfef8b3df677a430fb |
| docs/testing/01-oracle-audit.md | 13369 | 0666f8d0659c30a54221816e1fb8aff8ea2ca2d72e41856e5fefcbea25751c0f |
| docs/testing/02-mutants.md | 11419 | b0b9b67babea1fef59a4d3f0bd30d997a705c47ce1082661f01e595554f137ee |
| docs/testing/03-hardening.md | 13430 | 4a74595879efc21f97ddad656e122ce58d393401d764e228756ab59acf9db04a |

### 9. Oracle

| line |
| --- |
| ORACLE product-code: pass |
| ORACLE extra-field-accepted: pass |
| ORACLE first-row-skipped: pass |
| ORACLE empty-input-accepted: pass |
| ORACLE trailing-field-dropped: pass |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 chosen from the request | pass | task phases: wf-trust-the-tests/01, wf-trust-the-tests/02, wf-trust-the-tests/03, wf-trust-the-tests/04 |
| 2 each active phase done | pass | each active phase is done |
| 3 outputs and final review | pass | each output exists, the final review says accept |
| 4 oracle | pass | verify.sh |
| 5 no other operator action | pass | only the request, answers and gates |
| 6 demo | not applicable | no demo step |

### 11. Faults found

| fault |
| --- |
| none |

Verdict: pass
