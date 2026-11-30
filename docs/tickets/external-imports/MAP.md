# Map: external imports

Spec: `docs/specs/external-imports.md`

| # | Title | Blocked by | Wave |
|---|---|---|---|
| 01 | [Spec gate with operator notes](01-spec-gate.md) |  | 1 |
| 02 | [Spec for the horch review tool](02-review-tool-spec.md) |  | 1 |
| 03 | [Behavior-only spec of the Astryx design-system method](03-astryx-method-spec.md) |  | 1 |
| 04 | [Seeded palettes, derived roles and a theme record in design-system](04-design-system-method.md) | 03 | 2 |
| 05 | [Clean-room import of the modern web guides](05-import-web-guides.md) |  | 1 |
| 06 | [Align the fleet web skills with the imported guides](06-align-web-skills.md) | 04, 05 | 3 |
| 19 | [Rebase the run branch on the new main](19-rebase-on-main.md) |  | 4 |
| 20 | [Build the operator review tool `horch review`](20-review-tool-build.md) | 19 | 5 |
| 21 | [Broker core: hardened git runner and pure request handler](21-broker-core.md) | 19 | 5 |
| 22 | [Broker socket server, pane lifecycle and launch settings](22-broker-server.md) | 21 | 6 |
| 23 | [Broker client mode in the CLI, `horch ledger commit` and the worker prompt](23-broker-cli.md) | 20, 22 | 7 |
| 24 | [Broker for agy panes, spooled message access, live check and document](24-broker-agy-live.md) | 23 | 8 |
| 25 | [Adversarial review of the sandbox broker](25-broker-adversarial-review.md) | 24 | 9 |
| 26 | [Behavior-only spec of the web platform guides, part A (ui-behaviors)](26-web-guides-spec-a.md) | 19 | 5 |
| 27 | [Behavior-only spec of the web platform guides, part B (components-forms)](27-web-guides-spec-b.md) | 19 | 5 |
| 28 | [Behavior-only spec of the web platform guides, part C (css-html)](28-web-guides-spec-c.md) | 19 | 5 |
| 29 | [Behavior-only spec of the web platform guides, part D (perf-security)](29-web-guides-spec-d.md) | 19 | 5 |
| 30 | [New skill web-platform-guides: SKILL.md, catalog entries and persona mapping](30-web-guides-skeleton.md) | 19 | 5 |
| 31 | [Write the web platform guides, part A (ui-behaviors)](31-web-guides-build-a.md) | 26, 30 | 6 |
| 32 | [Write the web platform guides, part B (components-forms)](32-web-guides-build-b.md) | 27, 30 | 6 |
| 33 | [Write the web platform guides, part C (css-html)](33-web-guides-build-c.md) | 28, 30 | 6 |
| 34 | [Write the web platform guides, part D (perf-security)](34-web-guides-build-d.md) | 29, 30 | 6 |
| 35 | [Index and whole-skill check of web-platform-guides](35-web-guides-index.md) | 31, 32, 33, 34 | 7 |
| 36 | [Align the fleet web skills with the web platform guides](36-align-web-skills.md) | 35 | 8 |
| 37 | [Changelog lines and PR summary for the review tool, the broker and the web guides](37-changelog-pr-summary-2.md) | 20, 25, 36, 51 | 12 |
| 38 | [Whole-run gate on fleet/external-imports after the 3 builds](38-run-gate-2.md) | 37 | 13 |
| 42 | [complexity-sweep blames unchanged functions when a task changes 2 or more crates](42-complexity-sweep-cross-crate.md) |  | 4 |
| 50 | [Broker review fixes: git configuration, time bounds, claim check under the land lock](50-broker-review-fixes.md) | 25 | 10 |
| 51 | [A pane with a broker writes only its own worktree root; review results in the document](51-broker-own-worktree-root.md) | 50 | 11 |
| 54 | [Root-cause 3 tests that fail under load](54-flaky-tests.md) |  | 4 |

Tickets 05 and 06 are cancelled. Tickets 26 to 36 replace them.

## Waves

- Wave 1: 01, 02, 03, 05
- Wave 2: 04
- Wave 3: 06
- Wave 4: 19, 42, 54
- Wave 5: 20, 21, 26, 27, 28, 29, 30
- Wave 6: 22, 31, 32, 33, 34
- Wave 7: 23, 35
- Wave 8: 24, 36
- Wave 9: 25
- Wave 10: 50
- Wave 11: 51
- Wave 12: 37
- Wave 13: 38

## Critical path

19 -> 21 -> 22 -> 23 -> 24 -> 25 -> 50 -> 51 -> 37 -> 38

## Open questions

None.
