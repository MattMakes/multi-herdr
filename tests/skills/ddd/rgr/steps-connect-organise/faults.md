# Seeded faults

Each fault changes 1 condition or 1 constant in a function under test. The run is `node --test tests/skills/ddd/rgr/steps-connect-organise/*.test.mjs`. After each run, `git checkout -- <file>` restored the file. Every fault failed at least 1 test.

Two faults passed on the first try. L1 passed because the flow had 11 messages, not 10. L3 passed because the sync chain had 4 hops, not 3. The case `connect-flow-steps` now sits exactly on both boundaries, and both faults fail.

| Id | Function | File | Change | Failing tests |
|---|---|---|---|---|
| L1 | lint | render.mjs | `nMsgs > 9` to `nMsgs > 10` | connect render --check reports every flow and step fault; connect render --check with --write-md writes the file and returns the lint code |
| L2 | lint | render.mjs | `sync && via === "message-bus"` to `!sync && via === "message-bus"` | all 5 tests of `connect-render-lint.test.mjs`; --write-md with --check; --quiet; flag prefix |
| L3 | lint | render.mjs | `best.length >= 3` to `best.length >= 4` | connect render --check reports every flow and step fault; --write-md with --check |
| L4 | lint | render.mjs | skip `partnership` to skip `conformist` | connect render --check reports integration, policy, party and concern faults |
| L5 | lint | render.mjs | `standard: [4, 7]` to `standard: [3, 7]` | connect render --check reports every flow and step fault; --write-md with --check |
| L6 | lint | render.mjs | payload `> 8` to `> 9` | connect render --check reports every message catalogue fault; --quiet; flag prefix |
| C1 | check | check.mjs | `carrying.length <= 5` to `<= 4` | organise check reports every deployable, traffic and team warning |
| C2 | check | check.mjs | rationale `< 25` to `< 20` | organise check passes the mealkit fixture with 1 warning |
| C3 | check | check.mjs | `ownedDeps.length > 2` to `> 4` | organise check reports every deployable, traffic and team warning |
| C4 | check | check.mjs | `owned(ownT, c).length !== 1` to `> 1` | organise check reports every ownership, count and scale error |
| C5 | check | check.mjs | `nSa < 3` to `nSa < 2` | organise check reports every deployable, traffic and team warning |
| C6 | check | check.mjs | `return errors.length ? 1 : 0` to `return 0` | organise check reports every ownership, count and scale error; organise check reports every deployable, traffic and team warning |
| M1 | renderMd | render.mjs | `L.splice(2, …)` to `L.splice(3, …)` | connect render prints the mealkit message flows; connect render prints every optional section, alias and arrow; --write-md |
| M2 | renderMd | render.mjs | `" (blocking)"` to `" (blocker)"` | connect render prints every optional section, alias and arrow |
| M3 | renderMd | render.mjs | empty catalogue notes `"-"` to `""` | connect render prints the mealkit message flows; every optional section; --write-md; --write-md with --check |
| M4 | renderMd | render.mjs | negate the `saga_candidate` condition of a coupling concern | connect render prints the mealkit message flows; every optional section; --write-md; --write-md with --check |
| R1 | renderMermaid | render.mjs | `actor` keyword for `"actor"` to `"external"` | mealkit flows; every optional section; --write-mermaid; --write-md; --write-md with --check |
| R2 | renderMermaid | render.mjs | `opt` indent of 4 spaces to 3 | every optional section; --write-mermaid |
| R3 | renderMermaid | render.mjs | `" (external)"` to `" (ext)"` | mealkit flows; every optional section; --write-mermaid; --write-md; --write-md with --check |
| R4 | renderMermaid | render.mjs | `Note over` on `note` to on `when` | every optional section; --write-mermaid |
| N1 | main | render.mjs | `rc = r.errors.length ? 1 : 0` to `rc = 0` | 3 lint fault tests; --write-md with --check; --quiet; flag prefix |
| N2 | main | render.mjs | print the Markdown also with `--check` | all 5 tests of `connect-render-lint.test.mjs`; --quiet; flag prefix |
| N3 | main | render.mjs | write `md + "\n"` to message-flows.md | --write-md; --write-md with --check |
| N4 | main | render.mjs | missing connect.json returns 1, not 2 | connect render returns 2 when connect.json is missing; connect render treats an argument after -- as the directory |
| N5 | main | render.mjs | connect.json indent 2 to 1 | connect render --write-mermaid rewrites connect.json and keeps every other key |

## Re-run on the refactored code

After the 5 refactor commits, the same 25 faults were seeded again at the new code. Each changes the same condition or constant. Every fault failed at least 1 test, and no test changed.

| Id | Change in the refactored code |
|---|---|
| L1 | `c.messages > 9` to `c.messages > 10` |
| L2 | `c.sync && c.via === "message-bus"` to `!c.sync && c.via === "message-bus"` |
| L3 | `c.best.length >= 3` to `c.best.length >= 4` |
| L4 | `!c.pat.has("partnership")` to `!c.pat.has("conformist")` |
| L5 | `standard: [4, 7]` to `standard: [3, 7]` |
| L6 | payload `> 8` to `> 9` |
| C1 | `n <= 5 ? "few-services"` to `n <= 4` |
| C2 | rationale `< 25` to `< 20` |
| C3 | `operated(p) > 2` to `> 4` |
| C4 | `owned(p.x.ownT, p.c).length !== 1` to `> 1` |
| C5 | `ofType(x, "stream-aligned").length < 3` to `< 2` |
| C6 | `return L.errors.length ? 1 : 0` to `return 0` |
| M1 | the plain-words block before the title, not after it |
| M2 | `" (blocking)"` to `" (blocker)"` |
| M3 | empty notes `"-"` to `""` |
| M4 | concern extra key `saga_candidate` to `saga` |
| R1 | the `actor` keyword for externals, not actors |
| R2 | indent inside `opt` 4 spaces to 3 |
| R3 | `" (external)"` to `" (ext)"` |
| R4 | the note line keyed on `when`, not `note` |
| N1 | `s.rc = reportLint(s.world)` to `reportLint(s.world)` |
| N2 | print the Markdown also with `--check` |
| N3 | write `md + "\n"` to message-flows.md |
| N4 | missing connect.json returns 1, not 2 |
| N5 | connect.json indent 2 to 1 |
