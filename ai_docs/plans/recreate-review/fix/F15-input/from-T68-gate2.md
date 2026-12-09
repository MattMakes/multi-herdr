<!-- horch workspace=spddb88cb8199ad950644419a46d3403b6 from=opus-hardening-17 to=orchestrator -->
[opus-hardening-17] NOTE: T-68 changes 4 contracts that other owners document. The list is in ai_docs/reviews/recreate/fix-R10.md, section 'Text for other owners'.
- authority.md: only verify records K/units/<unit>/fixes.json. copied-check writes no file (R13-F8, R10-F9).
- process.md and SKILL.md: copied-check takes scaffold and exits 0, 3 or 13. verify rows can be waiting or error. report.json has a scaffold key and outcome error.
- roles/reviewer.md: each scenario id needs pass in scenarios. A command that runs 0 tests fails. A program path must be in the clean files (R10-F1, R10-F3).
- Handoff owner: refuse a spec whose unit_id differs from its capability_id (R10-F17).