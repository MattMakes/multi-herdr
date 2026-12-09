## What changes

- A new bundled skill, `app-recreate`, rebuilds an outside application as an internal application by clean-room rewrite. It shares the intake library with `skill-intake`. The skill harvest of `skill-intake` is unchanged.
- A new offered teammate, `app-recreator`, directs the pipeline. A new contaminated-side role teammate, `intake-observer`, plans runs of the outside app and drafts 1 scenario for each capability. The 5 existing intake role teammates also work for the new skill.
- The tool `recreate` has these stages:
  - Acquisition of a local folder, a git URL or an archive into a read-only quarantine, with an inventory, a licence report, an asset manifest and fingerprints for the copied-text check. A file that cannot be fingerprinted is an omission in the record, and coverage is then not complete.
  - A capability list. A capability is a feature or an entry point, not a folder. Support code, tooling and docs get the default decision `later`. `recreate curate` lets an analyst merge, split, rename and drop capabilities before GATE 1.
  - A coarse import graph for several languages from an own tokenizer, with deterministic cycle breaks and dependency waves.
  - A security triage for application code and GATE 1, where the operator accepts the licences, marks each capability `build`, `later` or `never`, and names the target language and the destination. The approval binds the digests of the packet and of the graph.
  - A sandboxed runner for the outside app with deterministic redaction of secrets. The operator starts it with the digest of the plan that was approved.
  - An own client for the Chrome DevTools protocol: 1 Chrome instance, 1 isolated tab for each worker. Web observation records navigation, DOM, console, storage, HTTP and WebSocket traffic and script bodies, decodes source maps and stores their original sources, and imports a HAR file or a bundle folder.
  - A stand-in backend that replays recorded traffic on a loopback port with the network off. Each replay step is `checked`, `excluded` or `missing`; a missing step stops a pass.
  - Behavior-only unit specs with a leakage scanner and a one-way handoff to the clean side. Parallel roles for each unit, with `recreate status` and `recreate next`.
  - A reserved unit `scaffold` in wave 0 owns the shared clean files of the internal app.
  - GATE 2 for each unit: capability tests that report 1 result for each behavior and scenario, a copied-text check in several layers, a bounded fix loop, and isolation of a failed unit. Units that depend on a failed unit become `blocked`. One predicate decides if a unit has a current pass; role admission and export call it.
  - An export of the passed units to a standalone git repository. A later export adds to that repository and keeps the earlier capabilities and the files a person added. The export checks GATE 1, the incidents and the passes again under the task lock before it publishes, and stops when a person changed, deleted or staged a file that it writes or removes.
  - `recreate compare` reports the capabilities that are only outside, only inside, or in both.
- Trust model. The work folders are the contaminated side, the drafts side and the clean side. A gate trusts only a record in the authority root, which no judged role can write, and the approvals of the operator in the operator root: the GATE 1 decision, approved public names, approved toolchain folders, and in plain mode the digest of each draft. Exactly 2 commands write to the clean side: `handoff` and `standin publish`. Each check fails closed.
- A unit ID outside the contaminated side is a clean ID. No name of a source folder crosses to the clean side.
- A parallel runner, `scripts/skill-intake/run_recreate_tests.py`, runs each test file of the skill in its own process. `scripts/script-tests.sh` calls it. The suite of about 1,400 tests runs in about 3 minutes, in place of 21. Each child process gets an environment with no credential names.
- `docs/specs/external-imports.md` gains the rules for application code. `GLOSSARY.md` gains the terms. Decision records 0205 to 0209 and 1 earlier record are new.

## Why

- The aim is to grow an internal application from an outside project with no dependency on that project and no supply-chain risk. No third-party program runs, except Chrome on the operator's machine. Each tool the pipeline needs is built here.
- Similarity is measured by capability, not by exact output. The internal app can use other names, another layout and another language.
- The operator chooses what to build. The pipeline stops at GATE 1 before any rebuild.
- The first version of this change passed its tests and had many defects that the tests did not cover. 3 full reviews by a second model family, 3 fix rounds and 2 narrow verifications followed. The trust model above is the result of the first 2 rounds: a gate must not trust a file that a judged role can write.

## Gotchas

Review state:

- First review: 238 findings. Second review: 59 high, 76 medium, 17 low. Third review: 42 high, 60 medium, 8 low. The narrow verification of the third fix round: 27 of the high findings fixed, 15 partly fixed, 3 new high; each of the 5 reports said "merge after the named items are corrected". Those 18 items are corrected. VERDICT_LINE
- Each finding has 1 row in a status table that is kept outside the tree. A row is `fixed` with the name of its test, `not a defect` with a reason that a reviewer accepted, or `known limit`. No row is `open`.
- The full gate is GATE_LINE

Never run on a real application:

- No test runs the full pipeline on a real outside application. A trial ran acquisition, the capability list, the graph, the triage and the comparison on 1 real repository of about 10,000 files, before most corrections landed. All later proof is on fixtures. The first real run on an outside repository can find defects that no fixture shows. Run it before the skill is offered to other people.
- No test takes a failing upstream unit through a real GATE 2, the report and the export in 1 run. The parts have tests.
- No host with `bwrap` ran the tests. The Linux sandbox paths are checked by their arguments only.

Operator steps that the design needs:

- The observation of the outside app is an operator step. A sandbox cannot start inside another sandbox on macOS. `recreate next` prints the exact `observe-run` command with the plan digest, and the operator runs it.
- In plain mode (1 agent, no fleet), the operator approves the digest of each draft in `draft-approvals.json` in the task folder of the operator root before `handoff`. `recreate status` prints the digests. In fleet mode the sanitizer role approves.
- A toolchain in the home folder (pyenv, nvm, rustup) is not readable in the GATE 2 sandbox until the operator approves its folder in `toolchains.json`.
- A name of the outside app that must appear on the clean side, such as a public API field, needs an entry in `public-names.json`.
- `standin publish` after a build with a secrets file needs the same `--secrets-file`; `next` marks that step as operator input.

Known limits that need a change in horch, outside this change:

- 2 clean roles that run at the same time on 1 side have no writer identity for a file, and a role can write a side of another task. The roles are checked after the fact by snapshots. Per-task and per-role write roots in `horch spawn` remove this.
- The sandbox of the writer and reviewer teammates gives no local port. In a fleet pane, `recreate standin test` needs `--no-sandbox`, so a web unit cannot get a passing review inside the pane.
- The controller cannot run `observe-run` itself.

Known limits of the first version:

- A plain English word that is also a source folder name or a capability ID passes the leakage scanner in prose. The wall blocks code-shaped names.
- The security triage reads shell text with an own parser. For application code, a whole-environment read with an undecided flow to the network is a `high` finding that the operator must acknowledge at GATE 1; a proven flow aborts. 1 known case gives the acknowledgement and not the abort: a network command inside a double-quoted substitution that holds a second substitution.
- The tokenizer of the import graph is coarse. Some valid JavaScript, Python and Ruby forms give a missing or an extra edge. The effect is a less exact graph and wave order, not a break of the wall.
- A capability ID can change between 2 revisions when a new folder collides. `recreate compare` pairs by clean ID inside 1 lineage and asks for `--map` across 2 apps; an application lineage ID is not in the GATE 1 decision yet.
- An interruption of `recreate handoff` after a spec write removes the earlier version of that unit from the package. The retry gives a correct package, `recreate status` names the unit under `handoff_lost`, and `next` offers its handoff again.
- After a new scenario record, `next` offers no stand-in rebuild while a bundle is published. The controller runs `standin build` by hand; the command refuses while a role runs.
- A unit incident before handoff stops the contract step for each unit, and `next` shows no action.
- `acquire --ref <raw commit ID>` of a SHA-256 git remote with no commit on HEAD fails. A ref name works.
- A git transfer can exceed the total size cap by the bytes of 1 sample interval of 0.2 s. A reused PID can get a kill signal in a window of microseconds on macOS.
- Fingerprints over 256 MiB refuse a new capture. The fingerprint file was 80 MB for 145 MB of input in the trial; its effect on the run time of the copied-text check is not measured.
- Script bodies of a web capture are stored byte-exact and not redacted. They never leave the contaminated side.
- Not in this change: a terminal program without source, native or managed binaries, Electron apps, a full module graph.

Changes to project limits and checks that a reviewer of this change must see:

- The skill folder `app-recreate` is exempt from the bundled size budget through a `budget_exempt` entry in `skills/copied.json`: it ships the JSON schemas of each record and the reference text for 7 roles. `SKILL.md` itself stays inside its own budget.
- The recreate code, its tests and `scripts/skill-intake/` each have a `.static-analysisrc.json` that relaxes 1 complexity metric, `scopeDepthRatio` (warn 2.75, error 3.25). No other metric is changed. The file in `scripts/skill-intake/` also applies to the other scripts of that folder.
- The test helper gives each child `recreate` process a warmed bytecode folder in a temporary place. Nothing is written into the tree.
- 1 defect of the Chrome client was found by the parallel runner and corrected: the reply to a close frame of the peer now waits up to 1 s for the write lock.

Follow-up work that this change shows is necessary in horch:

- The land step runs the check again when the rebase changed nothing, and it starts that check before it takes the land lock. The check time limit of a queued task cannot change. The watchdog reads a wait only in 1 exact form.
