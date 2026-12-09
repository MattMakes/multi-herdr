# Review of pull request 516: index of findings

## R01
- R01-F1 — high, verified — Git acquisition can start host-configured checkout filters
- R01-F2 — high, verified — Git limits take effect after the clone and checkout
- R01-F3 — high, verified — Archive limits do not cover archive metadata
- R01-F4 — high, verified — Partial fingerprints are accepted as a complete leakage reference
- R01-F5 — high, verified — GATE 1 can approve a stale capability list
- R01-F6 — high, verified — The outside capability list cannot detect behavior changes
- R01-F7 — high, verified — Compound licence declarations can present as permissive
- R01-F8 — medium, verified — Fingerprint accumulation uses memory proportional to the whole tree
- R01-F9 — medium, inferred — State creation follows existing side-directory links
- R01-F10 — medium, verified — A build selection can reserve the only ID that can repair it
- R01-F11 — medium, verified — A real `entry-points` feature can disappear from the list
- R01-F12 — medium, verified — Unrelated paths can change or merge capability IDs
- R01-F13 — medium, verified — Declared Python and Cargo entry files lose their placement
- R01-F14 — medium, verified — A test filename suppresses the coverage warning
- R01-F15 — medium, verified — A split loses asset and coverage metadata
- R01-F16 — medium, inferred — Parallel curations can silently lose changes
- R01-F17 — medium, verified — Role precedence excludes packaged licence and dependency metadata
- R01-F18 — medium, verified — Failed package parsing can look like a complete inventory
- R01-F19 — medium, verified — A failed artifact write can leave a writable quarantine
- R01-F20 — medium, verified — Git symlink placeholders look like regular source files
- R01-F21 — medium, inferred — Growth during local acquisition can exceed the aggregate cap
- R01-F22 — medium, verified — The test harness snapshots the prohibited key if it is set
- R01-F23 — low, verified — The capabilities summary labels every decision pending
- R01-F24 — low, verified — Curation accepts fields it does not apply
- R01-F25 — low, verified — Truncated image headers can record zero dimensions
- R01-F26 — low, verified — The tar and zip paths discard declared empty directories

## R02
- R02-F1 — high — inferred
- R02-F2 — high — verified
- R02-F3 — high — inferred
- R02-F4 — high — inferred
- R02-F5 — high — verified
- R02-F6 — high — verified
- R02-F7 — medium — verified
- R02-F8 — medium — inferred
- R02-F9 — medium — inferred
- R02-F10 — medium — inferred
- R02-F11 — medium — verified
- R02-F12 — medium — verified
- R02-F13 — medium — verified
- R02-F14 — medium — verified
- R02-F15 — medium — verified
- R02-F16 — medium — verified
- R02-F17 — medium — verified
- R02-F18 — medium — verified
- R02-F19 — medium — verified
- R02-F20 — medium — verified
- R02-F21 — low — verified
- R02-F22 — low — inferred
- R02-F23 — low — verified
- R02-F24 — low — verified

## R03
- R03-F1 · high · verified · `skills/skill-intake/scripts/intakelib/recreate/gate1.py:235`
- R03-F2 · high · verified · `skills/skill-intake/scripts/intakelib/recreate/gate1.py:221`
- R03-F3 · high · verified · `skills/skill-intake/scripts/intakelib/recreate/gate1.py:250`
- R03-F4 · high · verified · `skills/skill-intake/scripts/intakelib/recreate/gate1.py:214`
- R03-F5 · medium · verified · `skills/skill-intake/scripts/intakelib/recreate/gate1.py:109`
- R03-F6 · medium · verified · `skills/skill-intake/scripts/intakelib/recreate/gate1.py:194`
- R03-F7 · medium · verified · `skills/skill-intake/scripts/intakelib/recreate/app_triage.py:206`
- R03-F8 · medium · verified · `skills/skill-intake/scripts/intakelib/recreate/app_triage.py:606`
- R03-F9 · medium · verified · `skills/skill-intake/scripts/intakelib/recreate/app_audit.py:30`
- R03-F10 · medium · verified · `skills/skill-intake/scripts/intakelib/recreate/app_audit.py:97`
- R03-F11 · medium · verified · `skills/skill-intake/scripts/intakelib/recreate/gate1.py:47`
- R03-F12 · low · verified · `skills/skill-intake/scripts/intakelib/recreate/app_triage.py:638`
- R03-F13 · low · verified · `skills/app-recreate/schemas/gate1-decision.schema.json:12`

## R04

## R05

## R06
- R06-F1 · high · verified · Response capture can retain an excluded redirect
- R06-F2 · high · verified · The top-level origin check runs after navigation
- R06-F3 · high · verified · Truncation can leave sensitive text in redacted artifacts
- R06-F4 · high · verified · Live observations retain unbounded data
- R06-F5 · high · verified · Bundle import has no aggregate map budget
- R06-F6 · high · verified · Observation failures can become passing steps
- R06-F7 · high · verified · Offline replay drops the original scenario conditions
- R06-F8 · medium · verified · POST redirect bodies attach to the wrong request
- R06-F9 · medium · verified · Final event drain runs after body and script collection
- R06-F10 · medium · verified · Run records omit request failures and unavailable bodies
- R06-F11 · medium · inferred · Live source maps depend on incidental page requests
- R06-F12 · medium · verified · Accepted IPv6 origins never receive storage seeds
- R06-F13 · medium · verified · Malformed JSON fields can escape typed error handling
- R06-F14 · medium · verified · File checks and reads resolve paths independently
- R06-F15 · medium · verified · Source-map limits apply after large allocations
- R06-F16 · medium · verified · Root-relative map sources inherit the wrong prefix
- R06-F17 · medium · verified · HAR redirect chains conflate concurrent requests
- R06-F18 · medium · verified · Coverage misses main-frame same-document routes
- R06-F19 · medium · verified · Anonymous loaded JavaScript disappears from provenance
- R06-F20 · medium · verified · A capture can show two origins' data in one logical page timeline
- R06-F21 · medium · verified · Long captures undercount omissions
- R06-F22 · medium · verified · Replay-relevant scenario controls accept invalid combinations and reject empty input
- R06-F23 · low · verified · Malformed timeout values reach the browser backend
- R06-F24 · low · verified · The scenario and screenshot schemas accept contradictory states

## R07
- R07-F1 — high, verified. The capture supplies its own trusted names
- R07-F2 — high, verified. Captured source files enter the clean bundle as HTTP bodies
- R07-F3 — high, verified. Embedded credentials skip structured checks
- R07-F4 — high, verified. A replay with no usable exchanges reports success
- R07-F5 — medium, verified. An item-only scenario starts with an empty store
- R07-F6 — medium, verified. The stateful list ignores recorded query semantics
- R07-F7 — medium, verified. One operation response replaces distinct HTTP outcomes
- R07-F8 — medium, verified. Confirmation accepts unrelated or inconclusive reads
- R07-F9 — medium, verified. A change in list shape can abort bundle creation
- R07-F10 — medium, verified. Build can publish bundles Gate 2 refuses to read
- R07-F11 — medium, verified. The standalone test command relies on its caller for isolation
- R07-F12 — medium, verified. Redirect coverage and replay lose protocol behavior
- R07-F13 — medium, verified. Schema-valid bundles can lack the routes needed at runtime
- R07-F14 — medium, verified. Rebuilds can leave a stale clean bundle
- R07-F15 — low, verified. Replay ignores response MIME and treats JSON booleans as numbers
- R07-F16 — low, verified. A scenario reset can import responses from another scenario
- R07-F17 — low, verified. The control namespace shadows recorded application routes

## R08
- R08-F1 — critical, verified — Quarantine can write rejected bytes to the clean side
- R08-F2 — high, verified — Draft contents serve as their own sanitizer approval
- R08-F3 — high, verified — Handoff and contract accept stale or incomplete GATE 1 approval
- R08-F4 — high, verified — A draft can exempt private identifiers and source names from its own scan
- R08-F5 — high, verified — Redaction markers can exempt values that still contain credentials
- R08-F6 — high, verified — The source-path check omits normal inventory paths and fails open when inventory is unavailable
- R08-F7 — high, verified — Package integrity trusts metadata writable by clean roles
- R08-F8 — medium, verified — Handoff reports a context rejection after publishing the unit
- R08-F9 — medium, verified — A draft can finish handoff with an unreadable published spec
- R08-F10 — medium, verified — JSON parser errors escape per-file rejection and interrupt the batch
- R08-F11 — medium, verified — Draft metadata can contradict the approved unit graph
- R08-F12 — medium, verified — Duplicate behavior and scenario IDs collapse reviewer coverage
- R08-F13 — medium, verified — A recorded contract stays current after its inputs change
- R08-F14 — medium, verified — The shared contract can contradict the operator's language and dependency policy
- R08-F15 — medium, verified — Generic JSON scanning ignores caller-controlled property names
- R08-F16 — medium, verified — Structural checks run only on the original text

## R09
- R09-F1 · high · verified · Workers can modify controller evidence
- R09-F2 · high · verified · Overlapping roles hide cross-unit writes
- R09-F3 · high · verified · A fresh role can settle with an old report
- R09-F4 · high · verified · Verification stays current across input changes
- R09-F5 · high · verified · A prerequisite can change during dependent work
- R09-F6 · high · verified · Incidents stop suggestions while commands remain open
- R09-F7 · high · verified · GATE 1 can approve an obsolete audit
- R09-F8 · medium · verified · Supported repository sizes exceed the snapshot read limit
- R09-F9 · medium · verified · Terminal state differs between status and the final report
- R09-F10 · medium · verified · Observer actions use older attempts or suppress replacements
- R09-F11 · medium · verified · Output path validation misses the first segment
- R09-F12 · medium · verified · Regular-file and root checks race with parallel changes
- R09-F13 · medium · verified · A missing DONE leaves a permanent active claim
- R09-F14 · medium · verified · Status reads an audit log outside the audit reader's budget
- R09-F15 · low · verified · A valid state path with spaces breaks brief generation

## R10
- R10-F1 — high, verified by trace — Verification can read the original local outside app
- R10-F2 — high, verified by trace — GATE 2 runs commands after failed integrity or security checks
- R10-F3 — high, verified by trace — Passing commands do not prove the required scenarios ran
- R10-F4 — high, verified by trace — The gate can certify bytes that the test did not run
- R10-F5 — high, verified by trace — Skipped outside sources can produce a passing copied-text verdict
- R10-F6 — high, verified by trace — A scaffold finding can consume the fix rounds of unrelated units
- R10-F7 — high, verified by trace — Linux cannot verify a web unit through its stand-in
- R10-F8 — medium, verified by trace — Standalone copied-check can pass without checking the expected files
- R10-F9 — medium, verified by trace — Standalone copied-check can erase or replace a required GATE 2 fix list
- R10-F10 — medium, verified by trace — Repeating verify spends fixes even when the writer did nothing
- R10-F11 — medium, verified by trace — Output and reference processing have no aggregate resource budget
- R10-F12 — medium, verified by trace — An exception can abort every remaining unit
- R10-F13 — medium, verified by trace — Data-run comparisons lose numeric signs in code and JSON
- R10-F14 — medium, verified by trace — The final report drops verification-stage coverage unknowns
- R10-F15 — medium, verified by trace — Concurrent report writes can fail or publish mismatched reports
- R10-F16 — medium, verified by trace — A valid verification record can exceed its own read limit
- R10-F17 — medium, verified by trace — Verification assumes an identity mapping that handoff does not enforce
- R10-F18 — low, verified by trace — The fix schema accepts an ambiguous line range and an immediate traversal segment

## R11

## R12
- R12-F1 · critical · verified · `teammates/intake-observer.md:66`
- R12-F2 · high · verified · `teammates/intake-writer.md:56`
- R12-F3 · high · verified · `skills/app-recreate/references/process.md:178`
- R12-F4 · high · verified · `skills/app-recreate/references/web-observation.md:79`
- R12-F5 · high · verified · `skills/app-recreate/references/process.md:77`
- R12-F6 · high · verified · `skills/app-recreate/references/web-observation.md:30`
- R12-F7 · high · verified · `skills/app-recreate/references/web-observation.md:6`
- R12-F16 · high · verified · `skills/app-recreate/roles/analyst.md:38`
- R12-F8 · medium · verified · `skills/app-recreate/references/web-observation.md:76`
- R12-F9 · medium · verified · `teammates/app-recreator.md:34`
- R12-F10 · medium · verified · `teammates/intake-observer.md:7`
- R12-F11 · medium · verified · `skills/app-recreate/roles/reviewer.md:17`
- R12-F12 · medium · verified · `teammates/intake-writer.md:71`
- R12-F13 · medium · verified · `skills/app-recreate/references/web-observation.md:25`
- R12-F14 · medium · verified · `skills/app-recreate/roles/analyst.md:28`
- R12-F15 · low · verified · `skills/app-recreate/SKILL.md:119`

## R13
- R13-F1 [Blocker] Contaminated roles can write every record that GATE 1, GATE 2 and export trust
- R13-F2 [Blocker] Clean roles can change the evidence that GATE 2 and the contract step compare with
- R13-F3 [Blocker] The web path crosses the wall around the scanner, the sanitizer and the handoff
- R13-F4 [Should fix] `next` and the report decide unit outcomes from different records
- R13-F5 [Should fix] 3 modules read the unit dependency graph from 3 sources
- R13-F6 [Should fix] No check builds or tests the tree that export delivers
- R13-F7 [Should fix] A scaffold defect costs a fix iteration of every capability unit
- R13-F8 [Should fix] `copied-check` and `verify` write the same fix list from different references
- R13-F9 [Should fix] The GATE 1 packet never shows a dependency cycle
- R13-F10 [Should fix] The compare selection has no reader
- R13-F11 [Should fix] `handoff` has its own, weaker GATE 1 check
- R13-F12 [Should fix] `gate1` accepts a decision on a packet older than the audit log
- R13-F13 [Should fix] The operator process reads log paths that the outside app can replace
- R13-F14 [Should fix] `next` does not reach every step
- R13-F15 [Consider] Capability ids are source folder names, and they cross to K and to the internal app
- R13-F16 [Consider] The controller reads web source and can send free text to clean roles
- R13-F17 [Consider] A dependent unit starts when its upstream unit is reviewed, not passed

