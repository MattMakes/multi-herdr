# Threat model

The outside app is hostile input. Its files, its output and its pages can
hold text written to steer an agent, and code written to steal data. The
internal app must hold no text from it.

## The 5 roots

3 roots are sides that hold app data. The other 2, `A` (authority) and `O`
(operator), hold the records that the gates trust and the GATE 1 decision. No
role sandbox opens them. [Gate authority](authority.md) lists the 5 roots and
each trusted file.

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
  and a passed leakage scan.

A clean role never reads `C` or `D`. A brief for a clean role names only `K`
paths.

A unit id is a clean id, so no name of a source folder crosses to `D`, `K` or
the internal app.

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
- A role sandbox opens the side root of every task, not 1 task folder.
- No check finds who starts `intake-observer`.
- `standin test` refuses on a host with no usable OS sandbox, unless the
  caller passes `--no-sandbox`. With it, only the environment is scrubbed.
- The controller can read `A`, which holds the clean id secret. No intake
  role can read it.

## Leakage scan

The scan refuses paths of `C` and `D`, source file paths, the name or revision
of the source, source identifiers, sampled token runs of the source, code
fences, diffs, decompiler terms and unredacted secrets. A name in
`public_contract` passes only the identifier rule, and only as the whole
name. The typed data of `example_payloads` and `scenarios` gets the data
rules, not the prose rules. The wall of a web capture holds its script
identifiers, token runs and source map paths. An incomplete wall refuses the
handoff. No component proves that a public name is public on the outside app.

## Sandboxed runner

`recreate observe-run --task C --plan C/runs/<name>.json` runs 1 command of
the outside app. A direct run takes `-- <program> [args...]` with
`--timeout`, `--max-output-bytes`, `--loopback-port N` (repeat it) and
`--workdir`. `--secrets-file` redacts declared secrets from the tails, `argv`
and errors in `run.json`. `--probe` prints the mode that works on this host.

The sandbox (`sandbox-exec` on macOS, `bwrap` on Linux):

- denies the network; a loopback port permits `127.0.0.1` on that port only,
  on macOS only;
- permits reads of an allowlist only: the system folders, the install folder
  of the program, `C/quarantine`, and `cwd/` and `tmp/` of the run;
- hides the state base and the credential folders of the operator;
- permits writes only in `C/runs/<run-id>/cwd/` and `tmp/`. The logs and
  `run.json` are outside the write area of the app;
- passes a scrubbed environment, with `HOME` and `TMPDIR` in the run folder;
- ends every process of the run at the end, at the time limit and at the
  output limit, also a process that left the process group.

Exit 0 when cleanup succeeded, 1 when cleanup failed, 2 caller mistake, 13
refused because no OS sandbox works here or the sandbox refuses the run
policy. Nothing runs without a sandbox, and a refusal leaves no run folder.

Known limit: macOS has no network namespace for each run, so a service of
another process on a declared port is reachable.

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
outside app. They read only the system folders, the program, a read-only copy
of the clean files and a temporary folder. They have no network, no `C` or `D`
and a temporary `HOME`. Their output stops at 64 MiB. With no OS sandbox
nothing runs, and the unit is `unverified`.

## Chrome

Chrome is the only third-party program permitted during web observation.
`recreate` drives it with its own client, over a loopback debugger address
only. Each worker gets its own browser context (`disposeOnDetach: true`) and
tab. The client refuses `Browser.close` and a URL outside the origin
allowlist. It holds each page load (`Document` request) and blocks one outside
the allowlist before Chrome sends it. Subresources of other origins load and
are counted as excluded. See [web observation](web-observation.md).

Known limit: `APP_RECREATE_CHROME` names any executable file. `recreate` does
not check that it is Google Chrome.

## Assets and licences

No image, font, audio, video, product copy, licence file or notice file
crosses to `K` or to the internal app. The inventory records them. The
operator decides about licences at GATE 1.
