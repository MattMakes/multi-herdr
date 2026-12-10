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
| `C` contaminated | quarantine, inventory, capability list, runs, analysis records | auditor, observer, analyst (each its brief list, [read access](process.md#role-read-access)), controller (not the quarantine) |
| `D` drafts | unit spec drafts | analyst, sanitizer |
| `K` clean | handed-off specs, contract, unit files | writer, reviewer |

Data moves one way: `C` to `D` to `K`. Only 2 commands write to `K` from
the other sides:

- `recreate handoff` moves a spec, after the sanitizer (fleet mode) or the
  operator in `O/draft-approvals.json` (plain mode) approved its bytes and the
  leakage scan passed.
- `recreate standin publish` moves the stand-in bundle. It needs GATE 1, a
  last `standin build` that ended `built` with the same declared secrets, a
  done sanitizer claim on unit `standin` that holds the digest of the draft,
  and a passed leakage scan. A build that finds a leak writes no draft to D.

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
- The observer can put a symbolic link in its run folder under `C/runs/`, which the analyst brief names. No
  check refuses it, and no live check shows that the Read tool resolves the link before its denies.
- No check finds who starts `intake-observer`. A teammate with an empty
  `spawn_only` list can start it.
- `standin test` refuses on a host with no usable OS sandbox, unless the
  caller passes `--no-sandbox`. With it, only the environment is scrubbed.
- The controller can read `A`, which holds the clean id secret. No intake
  role can read it.
- The `Read` deny does not cover the module files that `recreate unbundle`
  writes under `C/unbundle/`. They hold bundle text. The controller does not
  open them.

## Leakage scan

The scan refuses paths of `C` and `D`, source file paths, the name or revision
of the source, source identifiers, sampled token runs of the source, code
fences, diffs, decompiler terms and unredacted secrets. A name in
`public_contract` passes only the identifier rule, only as the whole name, and
only when the operator lists that exact name in `O/public-names.json`. The
scan never splits a public name into words, so a part of a public name gets
no exemption. The stand-in build exempts a public name only for an endpoint
that an `http-route` item in `public_contract` of a handed-off spec matches. The typed data of
`example_payloads` and `scenarios` gets the data rules, not the prose rules.
The wall of a web capture holds its script identifiers, token runs and source
map paths. An incomplete wall refuses the handoff. The operator decides that
a name is public. No component proves it.

## Sandboxed runner

`recreate observe-run --task C --plan C/runs/<name>.json --plan-sha256
<digest>` runs 1 command of the outside app. It runs a plan only when the
last observer of run `<name>` ended `done`, and the plan bytes have the
digest that the observer result holds. `--plan-sha256` is required with
`--plan`, and must be that digest: `next` shows it in the `observe-run`
entry. When the settled plan does not parse, `status` and `next` stop with
exit 2: spawn the observer of the run again. A direct run takes `-- <program> [args...]` with
`--timeout`, `--max-output-bytes`, `--loopback-port N` (repeat it) and
`--workdir`. `--secrets-file` redacts declared secrets from the tails, `argv`
and errors in `run.json`. `--probe` prints the mode that works on this host.
`run.json` also records `effects`; see [run effects](gap-observe-compare.md).

The sandbox (`sandbox-exec` on macOS, `bwrap` on Linux):

- denies the network; a loopback port permits `127.0.0.1` on that port only,
  on macOS only;
- permits reads of an allowlist only: the system folders, `C/quarantine`,
  and `cwd/` and `tmp/` of the run. It grants no install folder of the
  program, so the program must be in a system folder or in `C/quarantine`. A
  program that does not resolve before the launch is refused with exit 2;
- hides the state base and the credential folders of the operator;
- permits writes only in `C/runs/<run-id>/cwd/` and `tmp/`. The logs and
  `run.json` are outside the write area of the app;
- passes a scrubbed environment, with `HOME` and `TMPDIR` in the run folder;
- ends every process of the run at the end, at the time limit and at the
  output limit, also a process that left the process group.

On Linux a denial gives other errors than on macOS: an unlisted path or a path
in a hidden folder does not exist (`ENOENT`), a hidden file reads as empty, a
write outside `cwd/` and `tmp/` fails with
`EROFS`, `127.0.0.1` is the empty loopback of the run's own network namespace
(`ECONNREFUSED`), and an external address is `ENETUNREACH`. `bwrap` also sets
`PWD` to the start folder of the run.

Exit 0 when cleanup succeeded, 1 when cleanup failed or the sandbox did not
start the program (status `launch_error`), 2 caller mistake, 13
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

## GATE 2 sandbox

`recreate verify` runs the test commands of the internal app, not of the
outside app. They read only the system folders, the folders that the
operator approves in `O/toolchains.json`, a read-only copy of the clean files
and a temporary folder. They have no network, no `C` or `D`
and a temporary `HOME`. Their output stops at 64 MiB. With no OS sandbox
nothing runs, and the unit is `unverified`.

## Chrome

Chrome is the only third-party program permitted during web observation.
`recreate` drives it over a loopback debugger address only. Each worker gets
its own browser context (`disposeOnDetach: true`). The client refuses
`Browser.close` and a URL outside the origin allowlist. It blocks a page load
(`Document` request) outside the allowlist before Chrome sends it.
Subresources of other origins load. See
[web observation](web-observation.md).

`recreate` runs only an installed Google Chrome: a file whose resolved path is
`/Applications/Google Chrome.app/Contents/MacOS/Google Chrome`,
`/opt/google/chrome/google-chrome` or `/opt/google/chrome/chrome`. This
applies to `APP_RECREATE_CHROME` and to the default search. Before it reuses
the Chrome of `horch browser endpoint`, it checks with `ps` that the pid runs
one of these paths with 1 profile and with popup blocking on. Else it exits 1
with `chrome_refused`.

Known limits:

- The `ps` check reads `argv[0]`. A local process that fakes its `argv[0]`
  passes it.
- An explicit endpoint (`--endpoint`, `APP_RECREATE_CDP_ENDPOINT`) is not
  checked. It stays the choice of the operator and the test seam.

## Assets and licences

No image, font, audio, video, product copy, licence file or notice file
crosses to `K` or to the internal app. The inventory records them. The
operator decides about licences at GATE 1.
