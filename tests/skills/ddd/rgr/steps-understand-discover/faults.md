# Seeded faults

Each fault changes 1 condition or 1 constant in a copy of `skills/ddd-orchestrate` and `tests/skills/ddd` in a scratch folder. The test file of that function then runs on the copy. The project files do not change, so no restore is needed.
Result: 31 of 31 faults make at least 1 test fail.

Equivalent mutant: `x.length >= 3` to `x.length >= 2` in `parseArgs` of `ddd-understand/lint.mjs` cannot fail a test. The only 2-character prefix of `--json` is `--`, and an earlier branch handles `--`. S4 replaces it.

| Fault | File | Change | Failing tests | First failing test |
|---|---|---|---|---|
| S1 | `ddd-understand/lint.mjs` | `main`, `--json` branch: `return ok ? 0 : 1;` → `return 0;` | 1 | understand lint --json exits 1 with ok false on an error |
| S2 | `ddd-understand/lint.mjs` | `main`: `(ok ? "OK" : "FAIL")` → `(ok ? "OK" : "FAILED")` | 1 | understand lint prints errors first and exits 1 with RESULT FAIL |
| S3 | `ddd-understand/lint.mjs` | `main`, missing `understand.json`: `return 2;` → `return 1;` | 2 | understand lint exits 2 when understand.json is missing |
| S4 | `ddd-understand/lint.mjs` | `parseArgs`: `if (positional++ > 0)` → `if (positional++ > 1)` | 1 | understand lint rejects a second folder with exit 2 |
| S5 | `ddd-understand/lint.mjs` | `checkMarkdown`: `missing.length > 12 ?` → `missing.length > 11 ?` | 1 | understand lint lists exactly 12 missing ids without an ellipsis |
| S6 | `ddd-understand/lint.mjs` | `checkMarkdown`: `#{1,${level}}` → `#{1,${level + 1}}` | 1 | understand lint keeps a deeper heading inside the notes section |
| S7 | `ddd-understand/lint.mjs` | `checkMarkdown`: `else if (items > notes.length)` → `else if (items >= notes.length)` | 2 | understand lint does not count placeholder note items |
| S8 | `ddd-understand/lint.mjs` | `checkMarkdown`: `if (!h2.includes(h.toLowerCase()))` → `if (!h2.includes(h))` | 17 | understand lint accepts a numbered H2 in any case |
| S9 | `ddd-understand/lint.mjs` | `checkVpLinks`: `if (vps.length) {` → `if (!vps.length) {` | 2 | understand lint skips missing links when there is no value proposition |
| S10 | `ddd-understand/lint.mjs` | `checkVpLinks`: `.includes("strategize"))` → `.includes("define"))` | 2 | understand lint drops the contested note when a strategize note names the capability |
| S11 | `ddd-understand/lint.mjs` | `vpKey`: `.replace(ASSUMED_SUFFIX, "")).toLowerCase();` → `.replace(ASSUMED_SUFFIX, ""));` | 1 | understand lint matches a value proposition without case and the assumed suffix |
| S12 | `ddd-understand/lint.mjs` | `checkVpLinks`: `if (!Array.isArray(beats) \|\| !beats.length) rep.note` → `if (!Array.isArray(beats)) rep.note` | 1 | understand lint notes a link that beats nothing |
| S13 | `ddd-understand/lint.mjs` | `checkMethod`: `people.slice(0, 1)` → `people.slice(0, 2)` | 2 | understand lint checks an organisation like a person |
| S14 | `ddd-understand/lint.mjs` | `checkMethod`: `[...pyStr(desc)].length > 120` → `[...pyStr(desc)].length >= 120` | 1 | understand lint accepts a technical must deliverable of 120 characters |
| S15 | `ddd-understand/lint.mjs` | `checkMethod`: `Number(loD) < 1 \|\|` → `Number(loD) < 0 \|\|` | 1 | understand lint fails when deployables_min is below 1 |
| S16 | `ddd-understand/lint.mjs` | `checkMethod`: `["person", "organisation"].includes` → `["person"].includes` | 1 | understand lint checks an organisation like a person |
| S17 | `ddd-discover/glossary.mjs` | `main` body: `ln.trim() && !seenTerm` → `ln.trim()` | 2 | glossary drops prose after the first shared term without a note |
| S18 | `ddd-discover/glossary.mjs` | `main` body: `ctx === null \|\| ctx === "" ? entries` → `ctx === null ? entries` | 1 | glossary seeds an entry with an empty context |
| S19 | `ddd-discover/glossary.mjs` | `main` body: `if (a.dry_run) {` → `if (!a.dry_run) {` | 19 | glossary adds a full stop before the avoid list only when needed |
| S20 | `ddd-discover/glossary.mjs` | `main` body: `toLowerCase() === "shared"` → `toLowerCase() === "Shared"` | 7 | glossary drops prose after the first shared term without a note |
| S21 | `ddd-discover/glossary.mjs` | `main` body: `body.push("", ...kept)` → `body.push(...kept)` | 1 | glossary keeps a hand term at the end and reports it |
| S22 | `ddd-discover/glossary.mjs` | `fmt`: `".!?".includes(` → `".?".includes(` | 1 | glossary adds a full stop before the avoid list only when needed |
| S23 | `ddd-discover/glossary.mjs` | `main` body: `sections.unshift(shared);` → `sections.push(shared);` | 1 | glossary puts a new Shared section first |
| S24 | `ddd-discover/_args.mjs` | `parseArgs`: `matches.length === 1` → `matches.length >= 1` | 1 | parseArgs rejects an ambiguous prefix |
| S25 | `ddd-discover/_args.mjs` | `parseArgs`: `argv[i] !== "--"` → `argv[i] === "--"` | 2 | parseArgs rejects an option followed by another option |
| S26 | `ddd-discover/_args.mjs` | `runCommand`, usage error: `return 2;` → `return 1;` | 1 | runCommand prints the usage and exits 2 on a usage error |
| S27 | `ddd-discover/_args.mjs` | `readJson`: `[Errno 21]` → `[Errno 20]` | 1 | readJson reports a folder in the Python errno form |
| S28 | `ddd-discover/_args.mjs` | `manifestTitle`: `return get(m, "project");` → `return get(m, "title");` | 1 | manifestTitle falls back to the manifest project |
| S29 | `ddd-discover/_args.mjs` | `parseArgs`: `!/^-\d/.test(a)` → `!/^-\D/.test(a)` | 18 | parseArgs expands a unique prefix of a long option |
| S30 | `ddd-discover/_args.mjs` | `parseArgs`: `if (p < positional.length) throw` → `if (p < positional.length - 1) throw` | 1 | parseArgs rejects 1 extra positional |
| S31 | `ddd-discover/_args.mjs` | `parseArgs`: `(o.default ?? null)` → `null` | 8 | parseArgs fills the defaults and the positional |

## After the refactor

The refactor of step 5 moved the code of 17 faults. Each of those faults now changes the same condition or constant at its new place. All 31 faults ran again on commit 76fc28f7d.
Result: 31 of 31 faults make at least 1 test fail. No test changed.

| Fault | File | Change | Failing tests | First failing test |
|---|---|---|---|---|
| S1 | `ddd-understand/lint.mjs` | `return ok ? 0 : 1; } function runChecks` → `return asJson ? 0 : ok ? 0 : 1; } function runChecks` | 1 | understand lint --json exits 1 with ok false on an error |
| S2 | `ddd-understand/lint.mjs` | `(ok ? "OK" : "FAIL")` → `(ok ? "OK" : "FAILED")` | 1 | understand lint prints errors first and exits 1 with RESULT FAIL |
| S3 | `ddd-understand/lint.mjs` | `: fail(`error: ${jp} not found\n`)` → `: (fail(`error: ${jp} not found\n`), 1)` | 2 | understand lint exits 2 when understand.json is missing |
| S4 | `ddd-understand/lint.mjs` | `if (positional++ > 0)` → `if (positional++ > 1)` | 1 | understand lint rejects a second folder with exit 2 |
| S5 | `ddd-understand/lint.mjs` | `missing.length > 12 ?` → `missing.length > 11 ?` | 1 | understand lint lists exactly 12 missing ids without an ellipsis |
| S6 | `ddd-understand/lint.mjs` | `#{1,${m[1].length}}` → `#{1,${m[1].length + 1}}` | 1 | understand lint keeps a deeper heading inside the notes section |
| S7 | `ddd-understand/lint.mjs` | `: listed.items > notes.length` → `: listed.items >= notes.length` | 2 | understand lint does not count placeholder note items |
| S8 | `ddd-understand/lint.mjs` | `(h) => !h2.includes(h.toLowerCase())` → `(h) => !h2.includes(h)` | 17 | understand lint accepts a numbered H2 in any case |
| S9 | `ddd-understand/lint.mjs` | `vps.length ? [VP_LINKS_MISSING] : []` → `!vps.length ? [VP_LINKS_MISSING] : []` | 2 | understand lint skips missing links when there is no value proposition |
| S10 | `ddd-understand/lint.mjs` | `.includes("strategize");` → `.includes("define");` | 2 | understand lint drops the contested note when a strategize note names the capability |
| S11 | `ddd-understand/lint.mjs` | `replace(ASSUMED_SUFFIX, "")).toLowerCase();` → `replace(ASSUMED_SUFFIX, ""));` | 1 | understand lint matches a value proposition without case and the assumed suffix |
| S12 | `ddd-understand/lint.mjs` | `const none = list.length ?` → `const none = list.length \|\| Array.isArray(beats) ?` | 1 | understand lint notes a link that beats nothing |
| S13 | `ddd-understand/lint.mjs` | `people.slice(0, 1)` → `people.slice(0, 2)` | 2 | understand lint checks an organisation like a person |
| S14 | `ddd-understand/lint.mjs` | `[...pyStr(desc)].length > 120` → `[...pyStr(desc)].length >= 120` | 1 | understand lint accepts a technical must deliverable of 120 characters |
| S15 | `ddd-understand/lint.mjs` | `Number(loD) < 1 \|\|` → `Number(loD) < 0 \|\|` | 1 | understand lint fails when deployables_min is below 1 |
| S16 | `ddd-understand/lint.mjs` | `["person", "organisation"].includes` → `["person"].includes` | 1 | understand lint checks an organisation like a person |
| S17 | `ddd-discover/glossary.mjs` | `return lines.slice(0, firstTerm === -1 ? lines.length : firstTerm).filter(isFilled).map(rstrip);` → `return lines.filter((ln) => isFilled(ln) && !isTermLine(ln)).map(rstrip);` | 2 | glossary drops prose after the first shared term without a note |
| S18 | `ddd-discover/glossary.mjs` | `get(g, "context") === null \|\| get(g, "context") === ""` → `get(g, "context") === null` | 1 | glossary seeds an entry with an empty context |
| S19 | `ddd-discover/glossary.mjs` | `const code = dryRun ? printText` → `const code = !dryRun ? printText` | 19 | glossary adds a full stop before the avoid list only when needed |
| S20 | `ddd-discover/glossary.mjs` | `toLowerCase() === "shared"` → `toLowerCase() === "Shared"` | 7 | glossary drops prose after the first shared term without a note |
| S21 | `ddd-discover/glossary.mjs` | `...(kept.length ? ["", ...kept] : [])` → `...kept` | 1 | glossary keeps a hand term at the end and reports it |
| S22 | `ddd-discover/glossary.mjs` | `".!?".includes(` → `".?".includes(` | 1 | glossary adds a full stop before the avoid list only when needed |
| S23 | `ddd-discover/glossary.mjs` | `sections.unshift(created);` → `sections.push(created);` | 1 | glossary puts a new Shared section first |
| S24 | `ddd-discover/_args.mjs` | `expect(matches.length < 2,` → `expect(matches.length < 99,` | 1 | parseArgs rejects an ambiguous prefix |
| S25 | `ddd-discover/_args.mjs` | `!(looksLikeOption(next) && next !== "--")` → `!(looksLikeOption(next) && next === "--")` | 2 | parseArgs rejects an option followed by another option |
| S26 | `ddd-discover/_args.mjs` | `return 2; } throw e;` → `return 1; } throw e;` | 1 | runCommand prints the usage and exits 2 on a usage error |
| S27 | `ddd-discover/_args.mjs` | `[Errno 21]` → `[Errno 20]` | 1 | readJson reports a folder in the Python errno form |
| S28 | `ddd-discover/_args.mjs` | `return get(m, "project");` → `return get(m, "title");` | 1 | manifestTitle falls back to the manifest project |
| S29 | `ddd-discover/_args.mjs` | `!/^-\d/.test(a)` → `!/^-\D/.test(a)` | 18 | parseArgs expands a unique prefix of a long option |
| S30 | `ddd-discover/_args.mjs` | `expect(values.length <= specs.length,` → `expect(values.length <= specs.length + 1,` | 1 | parseArgs rejects 1 extra positional |
| S31 | `ddd-discover/_args.mjs` | `(o.default ?? null));` → `null);` | 8 | parseArgs fills the defaults and the positional |
