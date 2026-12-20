# 05: Sandboxed outside-app runner, nested macOS sandbox check, and deterministic secret redaction

<!-- horch-ticket: 1 -->
**Persona:** primary `opus-hardening`, fallback `opus` · **Parallel:** yes
**Kind:** security
**Review:** full
**Check:** `python3 -m unittest discover -s tests/skills/app-recreate -p 'test_runner_redact.py' && python3 -m unittest discover -s scripts/skill-intake/tests && python3 scripts/comments/comment_lint.py check && python3 scripts/deadcode/dead_lint.py check`
**Skills:** `tdd`, `security-review`, `skill-intake`
**Own:** `skills/skill-intake/scripts/intakelib/recreate/runner.py`, `skills/skill-intake/scripts/intakelib/recreate/redact.py`, `skills/skill-intake/scripts/intakelib/recreate/cmd_observe_run.py`, `skills/skill-intake/scripts/intakelib/recreate/cmd_redact.py`, `skills/app-recreate/schemas/observation-run.schema.json`, `tests/skills/app-recreate/test_runner_redact.py`
**Do not touch:** `skills/skill-intake/scripts/intakelib/sandbox.py`, `skills/app-recreate/scripts/recreate.py`, `scripts/skill-intake/tests/`, `teammates/`

Spec: `docs/specs/recreate.md` (Implementation Decision 5; User Stories 13–18; Testing Decisions item 7).

## Goal

Build the sandboxed outside-app observation runner (with parallel per-worker run directories, OS sandbox enforcement, process-group teardown, and controller-brokered fallback), empirically verify nested macOS Seatbelt (`sandbox-exec`) behavior inside a sandboxed environment, and build the deterministic secret redaction engine.

## Requirements

- **Clean-room and supply-chain constraints**: This is a clean-room rewrite. Never read `/Users/mascott/projects/rea` or `/Users/mascott/projects/v1/multi-herdr/ai_docs/research/rea/`. Standard-library Python 3.11+ only with OS-native `sandbox-exec` (macOS) or `bwrap` (Linux), zero third-party libraries or container runtimes, zero code comments (ADR 0004), zero use of the prohibited API key environment variable (ADR 0008), plain printable ASCII only under `skills/skill-intake/`.
- **Empirical nested macOS sandbox check**: In this ticket (the first ticket touching the runner), test on macOS whether `sandbox-exec` permits invoking a nested `sandbox-exec` child process inside an outer Seatbelt profile matching a Claude-sandboxed pane. Record the probe helper `probe_nested_sandbox()` and its observed behavior in `runner.py` (and test it in `test_runner_redact.py`), implementing both direct execution (`mode: "direct"`) and the controller-brokered declarative observation plan execution path (`mode: "brokered"`, taking an observation plan JSON from `C/runs/` and executing the sandboxed command without reading `C/quarantine/` directly) so Ticket 11 (`intake-observer` / `app-recreator` personas) and Ticket 12 (`observer` briefs) know the exact proven mode.
- **Sandboxed observation runner (`runner.py`, `cmd_observe_run.py`)**:
  - Distinct observation profile (`sandbox-exec` on macOS, `bwrap` on Linux) leaving `intakelib/sandbox.py` untouched.
  - Allocate 1 unique run directory per invocation under `C/runs/<run-id>/` (`cwd/`, `tmp/`, `stdout.log`, `stderr.log`, `run.json`) so multiple parallel workers never collide.
  - Deny reads of `D`, `K`, sibling tasks, and host credential directories (`~/.ssh`, `~/.aws`, `~/.gnupg`, `~/.config/gh`, `~/.docker`, `~/.kube`, `~/.netrc`, `~/.npmrc`, `~/.pypirc`, `~/.claude`, `~/.codex`, `~/Library/Keychains`). Deny writes outside the worker's own `C/runs/<run-id>/` and `/dev/null`.
  - Scrub the launch environment (passing only minimal runtime variables plus `APP_RECREATE_RUN_ID`; never passing `*_API_KEY` or fleet variables).
  - Deny external network access by default, permitting loopback (`127.0.0.1`) only when `--allow-loopback` is explicitly set.
  - Launch without a shell in a detached process group/session (`start_new_session=True`, ADR 0065), enforce wall-clock timeout and output-byte budgets, and terminate the entire process group (`SIGTERM`, bounded grace wait, then `SIGKILL`) on exit, timeout, or error. Record exit status, bounded output, and cleanup status separately in `run.json` (`observation-run.schema.json`).
  - Refuse execution with typed exit code `13` when no OS sandbox is available (or when `APP_RECREATE_NO_SANDBOX=1` / `SKILL_INTAKE_NO_SANDBOX=1` is set) — never fall back to unsandboxed execution.
- **Deterministic secret redaction engine (`redact.py`, `cmd_redact.py`)**:
  - Redact observation outputs (stdout, stderr, HTTP headers/bodies, URLs, DOM snapshots, storage snapshots, JSON artifacts) deterministically.
  - Match credential headers (`Authorization`, `Proxy-Authorization`, `Cookie`, `Set-Cookie`) case-insensitively, strip URL userinfo credentials while preserving the remaining URL spelling, redact common token patterns, and replace declared secret values across plain, URI-encoded, JSON-escaped, hex, UTF-16, and base64 spellings.
  - Merge overlapping match spans deterministically and suppress output if post-redaction concatenation would reconstruct a declared secret.
  - Provide `recreate redact` CLI command for redacting JSON/text observation artifacts on `C`.

## Steps

1. Run a macOS nested `sandbox-exec` probe test case (skipping gracefully on non-macOS) to establish whether Seatbelt permits nested sandboxing inside an outer Seatbelt profile, and document the finding in `runner.py`'s `probe_nested_sandbox()` contract and `DONE` summary.
2. Write failing CLI tests in `tests/skills/app-recreate/test_runner_redact.py` covering: 2 parallel fixture workers in separate `C/runs/` directories without collision, timeout triggering full process-group teardown (including spawned grandchild), refusal with exit code 13 when sandbox is disabled, denial of reads to `D`/`K`/credential dir and writes outside run dir, controller-brokered observation plan execution, and deterministic secret redaction across plain, URI, JSON, hex, UTF-16, base64, credential headers, URL userinfo, overlapping spans, and reconstruction suppression.
3. Add `skills/app-recreate/schemas/observation-run.schema.json`.
4. Implement `runner.py`, `redact.py`, `cmd_observe_run.py`, and `cmd_redact.py`.
5. Run the Check command and confirm zero comments, zero dead code, plain ASCII, and full `skill-intake` regression pass.

## Done when

The Check passes, nested macOS Seatbelt behavior is empirically verified and documented, parallel sandboxed runs stay isolated with clean process-group teardown, disabled sandbox refuses with exit 13, and all secret encodings are redacted deterministically.
