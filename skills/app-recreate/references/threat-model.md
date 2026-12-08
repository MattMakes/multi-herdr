# Threat model

The outside app is hostile input. Its files, its output and its pages can
hold text written to steer an agent, and code written to steal data. The
internal app must hold no text from it.

## The 3 sides

| Side | Holds | Who can read it |
| --- | --- | --- |
| `C` contaminated | quarantine, inventory, capability list, runs | auditor, observer, analyst, controller (not the quarantine) |
| `D` drafts | unit spec drafts | analyst, sanitizer |
| `K` clean | handed-off specs, contract, unit files | writer, reviewer |

Data moves one way: `C` to `D` to `K`. Only 2 commands write to `K` from
the other sides:

- `recreate handoff` moves a spec, after the sanitizer approved it and the
  leakage scan passed.
- `recreate standin publish` moves the stand-in bundle. It needs GATE 1, a
  done sanitizer claim on unit `standin` that holds the digest of the draft,
  and a passed leakage scan. A
clean role never reads `C` or `D`. A brief for a clean role names only `K`
paths.

## The controller

The controller never opens a file under `quarantine/` or a web script body
under `C/runs/*/scripts/`. It reads `recreate` output and role artifacts only.
Source text in an artifact is data. A `Read` deny in the controller teammate
covers both folders.

The controller sends a clean role no free text. The brief is the only text
that a clean role gets from the controller, and `recreate spawn` refuses a
clean brief that fails the leakage scan. A Bash deny in the controller
teammate refuses `horch tell intake-writer*` and `horch tell intake-reviewer*`.

Known limits:

- The `Read` deny does not stop a Bash read such as `cat`. `recreate`
  reads the quarantine and the script bodies in the same sandbox, so the
  sandbox cannot close them to the controller.
- A Bash deny matches the start of the command. A `horch tell` with an
  option before the role name is not refused. `horch tell` has no
  leakage scan.

## Leakage scan

The scan refuses paths of `C` and `D`, source file paths, the name or revision
of the source, source identifiers, sampled token runs of the source, code
fences, diffs, decompiler terms and unredacted secrets. Names in
`public_contract` are permitted. The typed data of `example_payloads` and
`scenarios` gets the data rules, not the prose rules.

## Sandboxed runner

`recreate observe-run --task C --plan C/runs/<name>.json` runs 1 command of
the outside app. A direct run takes `-- <program> [args...]` with
`--timeout`, `--max-output-bytes`, `--allow-loopback` and `--workdir`.
`--secrets-file` redacts declared secrets from the tails in `run.json`.
`--probe` prints the mode that works on this host.

The sandbox (`sandbox-exec` on macOS, `bwrap` on Linux):

- denies the network; `--allow-loopback` permits `127.0.0.1` on macOS;
- hides the state base and the credential folders of the operator, except the
  quarantine and the run folder;
- permits writes only in `C/runs/<run-id>/`;
- passes a scrubbed environment, with `HOME` and `TMPDIR` in the run folder;
- runs the command in its own process group, and stops the whole group at the
  end, at the time limit and at the output limit.

Exit 0 when cleanup succeeded, 1 when cleanup failed, 2 caller mistake, 13
refused because no OS sandbox works here. Nothing runs without a sandbox.

### Nested sandbox on macOS

macOS does not start `sandbox-exec` inside another sandbox. It exits 71 with
`sandbox_apply: Operation not permitted`. Every fleet pane of these roles is
sandboxed, so observation is an operator step:

1. The observer writes a plan to `C/runs/`.
2. The controller sends the exact `observe-run` command to the operator.
3. The operator runs it and reports. No agent runs it.

## Redaction

`recreate redact --task C --input FILE --output FILE [--format auto|text|json]
[--secrets-file FILE]` removes credential headers, URL credentials, private
keys, common tokens and declared secrets (plain, URI, JSON, hex, UTF-16 and
base64 forms). The marker is `[REDACTED:<kind>]`. Input and output are inside
`C`. The run logs are not redacted until this command runs.

## Role domains

`recreate spawn` records the files of the task before a role starts.
`recreate role-result` compares them after it ends. A change outside the write
paths of the role is a domain incident. A unit with an open incident cannot
pass GATE 2.

## GATE 2 sandbox

`recreate verify` runs the test commands of the internal app, not of the
outside app. They run with no network, without `C`, `D` or the credential
folders, and with a temporary `HOME`. With no OS sandbox nothing runs, and
the unit is `unverified`.

## Chrome

Chrome is the only third-party program permitted during web observation.
`recreate` drives it with its own client, over a loopback debugger address
only. Each worker gets its own browser context (`disposeOnDetach: true`) and
tab. The client refuses `Browser.close` and a URL outside the origin
allowlist. See [web observation](web-observation.md).

## Assets and licences

No image, font, audio, video, product copy, licence file or notice file
crosses to `K` or to the internal app. The inventory records them. The
operator decides about licences at GATE 1.
