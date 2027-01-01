# Architecture decision records

Each file records 1 decision: what was decided, why, and what follows from
it. Code in this repository carries no comments
([0004](0004-no-comments-in-code.md)), so a decision that the code cannot
state by itself is recorded here.

To add one, take the next free number, name the file
`NNNN-the-decision-in-kebab-case.md`, follow the form of the existing
records (a title that states the decision, 1 or 2 paragraphs, then
`## Consequences`), and add a line to the list below.

## Foundations

- [0001](0001-machine-wide-sqlite-task-ledger.md) One machine-wide SQLite task ledger at ~/.horch
- [0002](0002-stop-workers-only-by-recorded-pid.md) Stop workers only by their recorded PID and start time
- [0003](0003-two-pane-hosts-behind-one-handle.md) Two pane hosts behind one `PaneHost` handle
- [0004](0004-no-comments-in-code.md) No comments in code, and the lint baseline never rises
- [0198](0198-dead-code-the-compiler-cannot-see-fails-a-text-check.md) Dead code the compiler cannot see fails a text check
- [0221](0221-operator-holds-and-workflow-gates-use-held-reason-prefixes.md) Operator holds and workflow gates use held_reason prefixes, not new task statuses
- [0222](0222-a-run-with-no-remote-never-pushes.md) A run with no remote never pushes
- [0223](0223-compaction-handoffs-live-under-the-state-root.md) Compaction handoffs live under the state root
- [0229](0229-horch-review-serves-a-local-review-page.md) horch review serves a local review page
- [0205](0205-a-skill-keeps-its-logic-graph-in-graph-and-a-teammate-keeps-its-link-conditions-in-front-matter.md) A skill keeps its logic graph in graph/ and a teammate keeps its link conditions in front matter
- [0263](0263-step-maps-are-delivered-and-measured-before-any-finish-gate-exists.md) Step maps are delivered and measured before any finish gate exists
- [0224](0224-skill-bundles-close-over-explicit-gating-edges.md) Skill bundles close over explicit gating edges only
- [0225](0225-skills-and-teammates-use-a-closed-category-axis.md) Skills and teammates use a closed category axis
- [0227](0227-workflows-live-as-yaml-and-guides-in-workflows.md) Workflows live as YAML and guides in workflows/
- [0292](0292-a-named-workflow-is-a-graph-file-of-the-operator.md) A named workflow is a graph file of the operator
- [0311](0311-a-copy-of-a-workflow-names-the-phases-of-its-original.md) A copy of a workflow names the phases of its original
- [0282](0282-every-skill-change-has-an-evaluation-record.md) Every skill change has an evaluation record
- [0226](0226-code-standard-is-the-fleet-authority-for-code-rules-and-a-book-skill-loses-every-conflict.md) code-standard is the fleet authority for code rules, and a book skill loses every conflict
- [0211](0211-search-ranks-with-bm25-in-memory-and-commits-no-index.md) Search ranks with BM25 in memory and commits no index
- [0212](0212-teammate-search-proposes-from-roster-facts-and-never-reads-quota.md) Teammate search proposes from roster facts and never reads quota
- [0215](0215-a-built-in-skill-or-teammate-must-be-findable-with-no-list-of-exceptions.md) A built-in skill or teammate must be findable, with no list of exceptions
- [0217](0217-units-of-the-skill-graph-are-shaped-by-mutation-testing.md) Units of the skill graph are shaped by mutation testing
- [0242](0242-claude-reads-language-rules-from-a-mirror-in-the-project-and-every-other-harness-gets-them-as-text.md) Claude reads language rules from a mirror in the project, and every other harness gets them as text
- [0243](0243-a-language-rule-keeps-its-evidence-and-a-retro-archives-it-to-test-that-it-is-still-needed.md) A language rule keeps its evidence, and a retro archives it to test that it is still needed
- [0266](0266-no-third-party-program-runs-in-the-fleet-and-a-needed-tool-is-built-here.md) No third-party program runs in the fleet, and a needed tool is built here
- [0293](0293-a-small-need-is-built-here-and-the-lockfile-holds-only-crates-that-a-release-builds.md) A small need is built here, and the lockfile holds only crates that a release builds
- [0294](0294-yaml-is-read-and-written-with-serde-saphyr.md) YAML is read and written with serde-saphyr
- [0295](0295-ui-prop-tester-runs-a-specification-in-the-node-js-of-the-operator.md) ui-prop-tester runs a specification in the Node.js of the operator
- [0296](0296-horch-fetches-over-https-with-the-curl-of-the-operating-system.md) horch fetches over HTTPS with the curl of the operating system

## Across subsystems

- [0014](0014-values-reach-a-herdr-pane-explicitly-not-through-inherited-environment.md) Values reach a herdr pane explicitly, never through the environment
- [0008](0008-no-child-process-receives-anthropic-api-key.md) No child process horch starts receives ANTHROPIC_API_KEY
- [0006](0006-code-and-comment-sweeps-run-as-ledger-review-tasks.md) Code and comment sweeps run as ledger review tasks
- [0010](0010-pi-compaction-summaries-come-from-a-horch-extension.md) pi compaction summaries come from a horch extension
- [0013](0013-unix-socket-paths-stay-under-the-macos-104-byte-limit.md) Unix socket paths stay under the macOS 104-byte limit
- [0005](0005-chrome-starts-with-mac-app-code-sign-clone-disabled.md) Chrome starts with MacAppCodeSignClone disabled
- [0011](0011-tests-run-every-new-executable-once-before-timing-it.md) Tests run every new executable once before timing it
- [0256](0256-horch-runs-1-shared-chrome-headless-shell-per-fleet-and-never-the-operators-chrome.md) horch runs 1 shared chrome-headless-shell per fleet, and never the operator's Chrome
- [0289](0289-the-line-for-the-exclusive-browser-lock-gives-an-order-and-never-the-lock.md) The line for the exclusive browser lock gives an order and never the lock
- [0290](0290-programs-that-horch-installs-live-in-the-data-root.md) Programs that horch installs live in the data root
- [0308](0308-a-browser-mcp-server-keeps-no-tab-and-no-context-after-its-connection-ends.md) A browser MCP server keeps no tab and no context after its connection ends
- [0271](0271-each-git-call-uses-the-strict-options.md) Each git call uses the strict options

## Application recreation

- [0261](0261-application-recreation-is-a-second-bundled-skill.md) Application recreation is a second bundled skill on the intake library
- [0199](0199-application-recreation-measures-similarity-by-capability.md) Application recreation measures similarity by capability, not exact output
- [0262](0262-only-2-commands-write-to-the-clean-side-k-and-no-source-name-crosses-the-wall.md) Only 2 commands write to the clean side K, and no source name crosses the wall
- [0206](0206-recreation-gates-trust-only-records-outside-the-judged-roles.md) Recreation gates trust only records that the judged roles cannot write
- [0204](0204-the-copied-text-gate-combines-four-measures.md) The copied-text gate combines 4 measures
- [0203](0203-a-failed-gate-2-unit-stops-only-itself-and-its-dependents.md) A failed GATE 2 unit stops only itself and blocks its dependents
- [0200](0200-recreation-builds-its-import-graph-with-its-own-tokenizer.md) Application recreation builds its import graph with its own tokenizer
- [0201](0201-application-recreation-drives-the-installed-google-chrome-with-its-own-cdp-client.md) Application recreation drives the installed Google Chrome with its own CDP client
- [0208](0208-a-web-app-with-no-source-is-acquired-by-its-origin.md) A web app with no source is acquired by its origin

## Harness: Claude Code

- [0015](0015-claude-command-line-is-built-in-a-fixed-flag-order.md) The claude command line is built in a fixed flag order
- [0016](0016-claude-panes-get-one-settings-overlay-that-sheds-ambient-state.md) Claude panes get 1 settings overlay that sheds the operator's ambient state
- [0022](0022-sandboxed-claude-panes-force-sandbox-keys-horch-sets.md) Sandboxed Claude panes force the sandbox keys horch sets
- [0275](0275-a-sandboxed-claude-pane-writes-the-ledger-through-its-parent.md) A sandboxed Claude pane writes the ledger through its parent

## Harness: Codex

- [0023](0023-codex-fleet-launches-override-config-with-c-pairs.md) Codex fleet launches override config with -c pairs
- [0024](0024-codex-panes-get-a-private-codex-home.md) Codex panes get a private CODEX_HOME that holds only their rules
- [0025](0025-codex-write-panes-run-in-the-fleet-write-permissions-profile.md) Codex write panes run in the fleet_write permissions profile
- [0270](0270-the-ledger-folder-is-outside-the-write-roots-of-a-codex-pane.md) The ledger folder is outside the write roots of a Codex pane
- [0283](0283-project-hook-files-require-vetting.md) Project hook files require vetting
- [0196](0196-codex-teammates-name-a-model-family.md) Codex teammates name a model family

## Harness: launch and the other agent CLIs

- [0036](0036-one-builder-per-agent-derives-every-launch-from-the-teammate-file.md) One builder per agent derives every launch from the teammate file
- [0018](0018-harness-capabilities-record-what-each-cli-accepts.md) Harness capabilities record what each CLI accepts
- [0035](0035-horch-writes-the-missing-harness-trust-entry-before-launch.md) horch writes the missing harness trust entry before launch
- [0284](0284-one-hook-runner-with-thin-harness-adapters.md) One hook runner with thin harness adapters
- [0040](0040-worker-session-ids-are-minted-by-horch-or-recovered-after-launch.md) Worker session ids are minted by horch or recovered after launch
- [0031](0031-antigravity-launches-stay-on-the-operator-google-login.md) Antigravity workers stay on the operator's Google login without skills
- [0034](0034-each-prime-launch-gets-its-own-agent-dir-and-daemon-and-horch-stops-only-that-daemon.md) Each Prime launch gets its own agent dir and daemon, and horch stops only that daemon
- [0029](0029-agent-cli-updates-run-under-a-host-lock-and-are-never-killed.md) Agent CLI updates run under a host lock and are never killed
- [0030](0030-agent-cli-updates-wait-out-a-7-day-release-cooldown.md) Agent CLI updates wait out a 7 day release cooldown

## Execution records and the worker lifecycle

- [0042](0042-a-spawn-that-fails-leaves-no-live-record-and-a-worker-that-fails-always-leaves-word.md) A spawn that fails leaves no live record, and a worker that fails or exits early always leaves word
- [0043](0043-horch-done-records-the-work-before-it-closes-its-own-pane.md) horch done records the work before it closes its own pane
- [0049](0049-workers-reach-horch-by-bare-name-on-path.md) Workers reach horch by bare name on PATH
- [0047](0047-session-records-are-keyed-by-record-id-in-the-task-ledger-and-judged-per-workspace.md) Session records are keyed by record id in the task ledger and judged per workspace
- [0048](0048-session-records-stay-byte-compatible-with-older-horch-versions.md) Session records stay byte-compatible with older horch versions
- [0273](0273-a-record-about-a-pane-is-checked-before-horch-uses-it.md) A record about a pane is checked before horch uses it

## Messaging, roster and process identity

- [0050](0050-a-process-is-named-by-its-pid-and-start-time.md) A process is named by its pid and start time, checked where it is stopped
- [0051](0051-a-worker-cannot-forge-the-role-its-messages-carry.md) A worker cannot forge the role its messages carry
- [0056](0056-mail-is-enqueued-durably-in-order-and-at-most-once.md) Mail files are enqueued in order and at most once per key, without a lock
- [0057](0057-messaging-state-lives-in-private-per-workspace-dirs.md) Messaging state lives in private per-workspace dirs under the state root
- [0058](0058-relay-channel-socket-io-is-bounded-by-one-deadline.md) Relay channel socket I/O is bounded by 1 deadline per request
- [0059](0059-roster-check-refuses-settings-an-agent-cannot-honour.md) Roster check refuses teammate settings an agent cannot honour
- [0054](0054-every-teammate-states-its-own-effort.md) Every teammate states its own effort
- [0055](0055-fleet-panes-cannot-start-subagents.md) Fleet panes cannot start subagents of their own
- [0060](0060-top-model-tiers-are-reserved-for-the-orchestrator-and-named-seats.md) Top model tiers are reserved for the orchestrator and named seats
- [0197](0197-a-teammate-that-exists-and-a-teammate-that-is-offered-are-two-facts.md) A teammate that exists and a teammate that is offered are 2 facts

## Routing and runtime

- [0067](0067-usage-limits-are-read-only-through-each-harness-client.md) Usage limits are read only through each harness's own client
- [0061](0061-a-broken-harness-binary-is-judged-by-harness-not-by-pool.md) A broken harness binary is judged by harness, not by pool
- [0220](0220-an-agy-model-id-is-checked-against-agy-models-before-the-launch.md) An agy model id is checked against `agy models` before the launch
- [0062](0062-a-herdr-hidden-from-stat-runs-by-its-absolute-path.md) A herdr hidden from stat runs by its absolute path
- [0064](0064-child-processes-get-a-scrubbed-environment.md) Child processes get a scrubbed environment
- [0251](0251-a-detached-child-starts-a-new-session-and-a-thread-reaps-it-when-no-caller-waits.md) A detached child starts a new session, and a thread reaps it when no caller waits
- [0066](0066-the-task-ledger-path-is-independent-of-the-state-root.md) The task ledger path is independent of the state root

## Skills, sweeps, compaction and files

- [0072](0072-durable-and-bounded-file-io-goes-through-fsx.md) Durable and bounded file I/O goes through fsx
- [0070](0070-cross-process-locks-are-directories-published-with-their-owner.md) Cross-process locks are directories published with their owner
- [0073](0073-horch-reads-the-time-from-one-pinnable-clock.md) horch reads the time from 1 pinnable clock
- [0074](0074-identifiers-are-typed-values-with-fixed-formats.md) Identifiers are typed values with fixed formats
- [0075](0075-long-lived-processes-record-the-binary-they-run.md) Long-lived processes record the binary they run
- [0079](0079-the-sweep-removes-state-only-when-its-owner-is-provably-gone.md) The sweep removes state only when its owner is provably gone
- [0068](0068-briefings-are-roster-files-rendered-by-single-pass-substitution.md) Briefings are roster files rendered by single-pass substitution
- [0078](0078-teammate-skills-resolve-from-a-validated-digest-pinned-catalog.md) Teammate skills resolve from a validated, digest-pinned catalog
- [0069](0069-compaction-runs-as-one-file-claimed-job-per-role.md) Compaction runs as 1 file-claimed job per role
- [0077](0077-run-cost-is-read-from-harness-transcripts-by-session-id.md) Run cost is read from harness transcripts by session id
- [0195](0195-code-and-comment-sweeps-adapt-to-project-languages.md) Code and comment sweeps adapt to project languages

## Task ledger

- [0091](0091-ledger-read-then-writes-run-in-immediate-transactions.md) Every ledger read-then-write runs in a BEGIN IMMEDIATE transaction
- [0092](0092-ledger-schema-migrates-forward-from-a-frozen-version-1-and-takes-its-status-words-from-the-model-enums.md) The ledger schema migrates forward in place from a frozen version 1, and its status words come from the model enums
- [0274](0274-the-ledger-can-go-1-schema-back.md) The ledger can go back to the previous released schema
- [0288](0288-git-runs-outside-the-write-transaction-of-the-ledger.md) Git runs outside the write transaction of the ledger
- [0090](0090-ledger-paths-are-matched-in-canonical-form.md) Ledger paths are stored and matched in canonical form
- [0080](0080-a-ledger-change-commits-before-its-signal-or-its-wake-is-sent.md) A ledger change commits before its signal or its wake is sent
- [0089](0089-ledger-git-calls-never-force.md) The ledger's git calls never force and never lose work
- [0291](0291-a-process-that-is-older-than-the-worktree-does-not-keep-it.md) A process that is older than the worktree does not keep it
- [0088](0088-finish-keeps-a-passed-step-while-its-tree-stands-and-lands-by-fast-forward-under-a-lock.md) The finish pipeline keeps a passed step while its judged tree stands, and lands by fast-forward under a lock
- [0310](0310-a-finish-runs-the-check-1-time-for-each-state-of-the-code.md) A finish runs the check 1 time for each state of the code
- [0086](0086-complexity-sweep-sends-each-language-to-a-tool-that-parses-it.md) The complexity sweep sends each language to a tool that parses it
- [0235](0235-no-commit-tasks-with-check-none-finish-as-done-with-recorded-outputs.md) No-commit tasks with `--check none` finish as `done` with recorded outputs
- [0234](0234-a-run-has-1-pull-request-and-horch-merges-it-only-when-the-operator-opted-in.md) A run has 1 pull request, and horch merges it only when the operator opted in
- [0240](0240-disjoint-tasks-share-a-worktree-with-isolated-index-commits-and-group-close.md) Disjoint tasks share a worktree with isolated index commits and 1 group close
- [0238](0238-contention-rules-live-in-1-module-and-god-file-evidence-never-refuses-a-map.md) Contention rules live in 1 module, and god-file evidence never refuses a map
- [0233](0233-horch-spawns-workers-for-startable-tasks-under-capacity-limits.md) horch spawns workers for startable tasks under capacity limits
- [0248](0248-a-task-changes-its-persona-after-2-failed-attempts-and-a-requeue-after-them-needs-a-change.md) A task changes its persona after 2 failed attempts, and a requeue after them needs a change
- [0312](0312-a-ticket-says-what-its-teammates-run-on.md) A ticket says what its teammates run on
- [0302](0302-a-ticket-says-that-the-orchestrator-or-a-team-does-it.md) A ticket says that the orchestrator or a team does it
- [0305](0305-a-workflow-file-holds-the-model-choice-orchestrator-steps-and-teams.md) A workflow file holds the model choice, orchestrator steps and teams
- [0083](0083-a-watchdog-is-replaced-only-when-its-binary-changed-and-reads-the-on-screen-timer.md) A watchdog is replaced only when its binary changed, and it reads the agent's on-screen timer to see a long turn
- [0269](0269-the-watchdog-and-the-spawns-have-time-limits.md) The watchdog and the spawns have time limits, and a limit that is reached is reported
- [0303](0303-a-running-background-program-keeps-a-quiet-worker-for-6-hours.md) A running background program keeps a quiet worker for 6 hours
- [0281](0281-a-safeguard-stop-is-held-for-the-operator.md) A safeguard stop is held for the operator
- [0279](0279-a-worker-hands-an-error-to-a-debugger-through-the-ledger.md) A worker hands an error to a debugger through the ledger
- [0285](0285-operator-gate-with-default-answer-and-timeout.md) Operator gate with default answer and timeout
- [0286](0286-fan-out-phases-expand-with-add-map-into.md) Fan-out phases expand with add-map --into
- [0287](0287-artifact-review-loops-advance-in-completion-transaction.md) Artifact review loops advance in the completion transaction
- [0309](0309-the-claim-tells-a-worker-of-a-phase-not-to-wait-between-2-gates.md) The claim tells a worker of a phase not to wait between 2 gates
- [0236](0236-a-ledger-copy-starts-no-watchdog-and-spawns-no-worker.md) A ledger copy starts no watchdog and spawns no worker
- [0230](0230-a-run-changes-hands-only-when-its-orchestrator-is-provably-gone.md) A run changes hands only when its orchestrator is provably gone
- [0232](0232-inter-agent-messages-and-artifacts-are-durable-task-ledger-records.md) Inter-agent messages and artifacts are durable task-ledger records

## Telemetry and version control

- [0101](0101-one-collector-runs-behind-a-directory-lock.md) One collector runs behind a directory lock
- [0105](0105-the-collector-reads-only-changed-inputs-and-a-re-read-is-always-safe.md) The collector reads only changed inputs, and a re-read is always safe
- [0107](0107-token-classes-are-priced-without-double-counting-or-guessing.md) Token classes are priced without double counting or guessing
- [0103](0103-snapshot-costs-match-the-store-to-the-last-bit.md) Snapshot costs match the store to the last bit
- [0098](0098-current-context-is-read-from-the-transcript-tail.md) Current context is read from the transcript tail
- [0207](0207-the-telemetry-server-serves-each-connection-on-its-own-thread.md) The telemetry server serves each connection on its own thread
- [0280](0280-a-page-gets-its-write-token-only-from-a-link-that-works-1-time.md) A page gets its write token only from a link that works 1 time
- [0210](0210-the-collector-focuses-a-pane-only-when-the-operator-clicks-jump.md) The collector focuses a pane only when the operator clicks Jump
- [0264](0264-the-run-board-is-read-only-and-serves-only-run-referenced-files.md) The run board is read-only and serves only files that the run names
- [0265](0265-missing-run-board-signals-pass-through-one-fact-adapter-shared-by-cli-and-http.md) A missing run-board signal passes through 1 fact function that the CLI and HTTP share
- [0099](0099-a-git-command-of-horch-refuses-option-like-refs-starts-no-maintenance-and-is-bounded-on-a-remote.md) A git command of horch refuses option-like refs, starts no maintenance and is bounded on a remote
- [0100](0100-landing-is-serialized-under-the-repository-registry-lock.md) Worktree-claim landing is serialized under the claim registry lock

## Workspace and pane layout

- [0245](0245-workers-never-share-the-orchestrators-tab.md) Workers never share the orchestrator's tab
- [0119](0119-horch-tile-rebuilds-each-worker-tab-from-live-panes-and-restores-the-operators-view.md) `horch tile` rebuilds each worker tab from live panes and restores the operator's view
- [0116](0116-worker-columns-are-equalised-to-absolute-targets-1-resize-at-a-time.md) Worker columns are equalised to absolute targets, 1 resize at a time
- [0246](0246-worker-tabs-keep-an-even-grid-in-the-herdr-app.md) Worker tabs keep an even grid in the Herdr app
- [0111](0111-herdr-focus-moves-only-by-neighbour-steps.md) herdr focus moves only by neighbour steps
- [0117](0117-text-reaches-a-running-agent-only-through-herdr-agent-prompt.md) Text reaches a running agent only through `herdr agent prompt`
- [0110](0110-herdr-and-hc-calls-run-in-a-contained-process-tree.md) herdr and hc calls run in a contained process tree
- [0109](0109-hc-calls-strip-terminal-identity-and-never-start-a-core.md) hc calls strip terminal identity and never start a core
- [0114](0114-pane-command-lines-drop-forbidden-env-before-they-run.md) Pane command lines drop `FORBIDDEN_ENV` before they run

## Core tests

- [0122](0122-architecture-rules-are-enforced-by-tests.md) Architecture rules are enforced by tests
- [0127](0127-test-goldens-and-oracles-are-frozen-captures-of-old-output.md) Test goldens and oracles are frozen captures of the old output
- [0123](0123-briefing-changes-carry-the-incident-that-caused-them.md) Briefing changes carry the incident that caused them
- [0121](0121-an-execution-record-never-loses-a-recorded-end.md) An execution record never loses a recorded end
- [0124](0124-built-in-teammates-launch-with-fixed-safety-defaults.md) Built-in teammates launch with fixed safety defaults
- [0125](0125-context-readers-treat-harness-data-as-untrusted.md) Context readers treat harness data as untrusted
- [0128](0128-the-telemetry-collector-reads-a-cold-corpus-in-batches.md) The telemetry collector reads a cold corpus in batches

## End-to-end tests

- [0135](0135-tests-run-sealed-from-the-host-and-the-e2e-harness-links-its-fakes.md) Tests run sealed from the host, and the e2e harness links its fakes
- [0130](0130-e2e-teardown-ends-every-process-the-harness-started.md) E2e teardown ends every process its harness started
- [0131](0131-fake-herdr-runs-each-call-detached-under-a-state-lock.md) fake-herdr runs each call detached under a dead-holder-only state lock
- [0129](0129-a-worker-reports-its-startup-error-through-a-file.md) A worker reports its startup error through a file
- [0132](0132-horch-done-finishes-inside-the-agents-120-s-command-timeout.md) horch done finishes inside the agent's 120 s command timeout
- [0133](0133-orchestrator-mail-goes-through-the-channel-relay-while-it-is-live.md) Orchestrator mail goes through the channel relay while it is live

## The horch commands

- [0157](0157-the-horch-binary-reads-its-environment-only-in-bootstrap.md) The horch binary reads its environment only in bootstrap
- [0140](0140-bulk-output-exits-quietly-on-a-closed-pipe.md) Bulk output exits quietly on a closed pipe
- [0156](0156-teammates-are-files-in-a-roster-directory.md) Teammates are files in a roster directory
- [0149](0149-horch-fleet-starts-1-orchestrator-pane-alone.md) horch fleet starts 1 orchestrator pane alone
- [0152](0152-horch-spawn-validates-before-it-touches-herdr.md) horch spawn validates before it touches herdr
- [0153](0153-horch-worker-runs-the-agent-cli-as-a-child-process.md) horch worker runs the agent CLI as a child process
- [0272](0272-a-new-pane-gets-a-command-that-its-terminal-keeps.md) A new pane gets a command that its terminal keeps
- [0145](0145-a-pane-is-what-herdr-and-its-registration-say-never-what-a-variable-says.md) A pane is what herdr and its registration say, never what a variable says
- [0142](0142-a-codex-pane-leaves-its-sandbox-by-an-exact-execpolicy-prefix-and-changes-mode-through-its-tui.md) A Codex pane leaves its sandbox by an exact execpolicy prefix and changes mode through its TUI
- [0154](0154-messages-are-typed-into-panes-and-a-push-is-never-a-receipt.md) Messages are typed into panes and a push is never a receipt
- [0161](0161-undelivered-lines-wait-as-durable-mail-for-a-courier.md) Undelivered lines wait as durable mail for a courier
- [0143](0143-courier-redelivery-is-bounded-and-never-floods-the-orchestrator.md) Courier redelivery is bounded and never floods the orchestrator
- [0144](0144-work-that-must-outlive-the-agents-command-runs-as-a-detached-process.md) Work that must outlive the agent's command runs as a detached process
- [0160](0160-the-telemetry-collector-holds-its-lock-for-its-whole-life.md) The telemetry collector holds its lock for its whole life
- [0147](0147-horch-cost-is-informational-and-never-prices-unknowns-as-zero.md) horch cost is informational and never prices unknowns as zero
- [0148](0148-horch-doctor-reports-host-problems-that-would-stall-a-pane.md) horch doctor reports host problems that would stall a pane
- [0150](0150-horch-install-places-a-real-binary-by-rename.md) horch install places a real binary by rename
- [0219](0219-a-release-archive-carries-the-complexity-analyser-as-1-nested-archive.md) A release archive carries the complexity analyser as 1 nested archive
- [0155](0155-npm-registry-documents-are-read-gzipped-under-a-byte-cap.md) npm registry documents are read gzipped under a byte cap
- [0137](0137-a-failed-skill-install-never-echoes-its-source-spec.md) A failed skill install never echoes its source spec
- [0158](0158-the-horch-integration-tests-run-the-real-binary-in-isolation.md) The horch integration tests run the real binary in isolation

## Installer, docs sync, marketplace and CI

- [0165](0165-herdr-install-is-a-rust-port-that-keeps-the-manifests-and-the-windows-layout-of-the-official-installer.md) herdr-install is a Rust port that keeps the manifests and the Windows layout of the official installer
- [0163](0163-herdr-docs-sync-lists-pages-from-the-sitemap-prunes-only-from-a-complete-run-and-simplifies-the-markup-first.md) herdr-docs-sync lists pages from the sitemap, prunes only from a complete run and simplifies the markup first
- [0255](0255-herdr-docs-sync-mirrors-herdr-core-and-herdr-app-from-the-latest-release-tag-on-github.md) herdr-docs-sync mirrors herdr-core and herdr-app from the latest release tag on GitHub
- [0162](0162-git-children-select-their-repository-only-by-the-c-directory.md) Git children select their repository only by the -C directory
- [0167](0167-marketplace-store-changes-only-under-a-guard-directory-lock.md) The marketplace store changes only under a guard directory lock
- [0168](0168-marketplace-treats-skill-sources-and-lock-entries-as-untrusted-input.md) The marketplace treats skill sources and lock entries as untrusted input
- [0258](0258-the-dev-build-settings-are-the-ones-that-measured-fastest.md) The dev build settings are the ones that measured fastest

## Scripts and bundled skills

- [0183](0183-repository-scripts-pin-the-environment-that-git-and-horch-read.md) Repository scripts pin the environment that git and horch read
- [0184](0184-scripts-run-unchanged-on-macos-and-gnu-hosts.md) Scripts run unchanged on macOS and GNU hosts
- [0244](0244-a-slow-script-suite-runs-only-when-its-files-change.md) A slow script suite runs only when its files change
- [0304](0304-a-test-runs-only-when-something-that-it-checks-has-changed.md) A test runs only when something that it checks has changed
- [0239](0239-release-notes-use-changelog-fragments-joined-at-release.md) Release notes use changelog fragments that are joined at release
- [0254](0254-a-release-starts-only-after-ci-passes-on-the-tip-of-main.md) A release starts only after CI passes on the tip of main
- [0267](0267-a-release-waits-out-a-missing-macos-runner.md) A release waits out a missing macOS runner
- [0177](0177-harness-live-checks-send-only-dummy-prompts-on-the-operators-logins.md) Harness live checks send only dummy prompts on the operator's logins
- [0171](0171-live-checks-read-each-tools-result-where-the-tool-records-it.md) Live checks read each tool's result where the tool records it
- [0190](0190-the-linux-live-check-tests-a-committed-snapshot-as-a-normal-user.md) The Linux live check tests a committed snapshot as a normal user
- [0191](0191-the-overlap-check-reads-prose-with-a-6-word-window.md) The overlap check reads prose with a 6-word window
- [0169](0169-bundled-skill-scripts-write-no-bytecode-and-import-only-their-own-code.md) Bundled skill scripts write no bytecode and import only their own code
- [0185](0185-skill-intake-data-flows-one-way-from-c-to-d-to-k.md) skill-intake data flows one way from C to D to K
- [0187](0187-skill-intake-trusts-neither-its-source-files-nor-its-inherited-environment.md) skill-intake trusts neither its source files nor its inherited environment
- [0173](0173-godot-csharp-checks-run-only-on-the-dotnet-engine.md) Godot C# checks run only on the .NET engine
- [0193](0193-video-frames-and-audio-are-computed-from-exact-time.md) Video frames and audio are computed from exact time
- [0194](0194-video-scripts-drive-headless-chrome-with-bounded-starts-and-stops.md) Video scripts drive headless Chrome with bounded starts and stops
- [0176](0176-hark-keeps-its-layers-one-way-and-its-results-reproducible.md) hark keeps its layers one-way and its results reproducible
- [0180](0180-progression-scripts-measure-the-game-by-its-own-code-and-players.md) Progression scripts measure the game by its own code and players
- [0192](0192-the-tuning-bench-never-changes-the-running-game.md) The tuning bench never changes the running game
- [0257](0257-hark-is-a-clean-room-work-and-maintainers-never-open-the-upstream-source.md) hark is a clean-room work and maintainers never open the upstream source

## DDD runs

- [0259](0259-khononovs-balance-rule-decides-coupling-conflicts-and-step-thresholds-stay-smells.md) Khononov's balance rule decides coupling conflicts, and the step thresholds stay smells
- [0202](0202-ddd-steps-08-to-10-fan-out-per-bounded-context.md) DDD steps 08 to 10 fan out per bounded context
- [0260](0260-named-bundle-exemptions-ship-the-ddd-tooling-without-weakening-skill-guardrails.md) Named bundle exemptions ship the DDD tooling without weakening skill guardrails
- [0297](0297-an-older-horch-keeps-its-ledger-and-a-fleet-runs-from-the-folder-of-its-build.md) An older horch keeps its ledger, and a fleet runs from the folder of its build
- [0298](0298-hook-logs-and-journal-summaries-are-bounded-local-stores-separate-from-the-tel-11-token-and-quota-files.md) Hook logs and journal summaries are bounded local stores separate from the TEL-11 token and quota files
- [0299](0299-live-work-detail-comes-from-harness-hooks-never-from-native-otel-export.md) Live work detail comes from harness hooks, never from native OTel export
- [0300](0300-pi-workers-load-the-horch-compaction-and-journal-extensions.md) pi workers load the horch compaction and journal extensions
- [0301](0301-ended-operator-sessions-get-a-background-model-written-summary.md) Ended operator sessions get a background model-written summary

## Orchestrator sessions

- [0306](0306-orchestrator-liveness-is-always-checked-live.md) Orchestrator liveness is always checked live
- [0307](0307-no-force-flag-for-running-orchestrator.md) No force flag for a running orchestrator; focus its existing pane instead
