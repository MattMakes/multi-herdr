# Seeded faults

Each fault changes 1 condition, 1 constant or 1 text in a copy of `skills/ddd-orchestrate` and `tests/skills/ddd` in a scratch folder. The test file of that script then runs on the copy, and the runner writes the original file back. The project files do not change.
Commits: `8a2806992`, and again on `8eaef1222` with the same counts. Result: 78 of 78 faults make at least 1 test fail. `git status` shows no change under `skills/`.

Equivalent mutant: `actor !== null && !inSet(knownWho, actor)` to `actor !== null && !externals.has(actor) && !inSet(knownWho, actor)` in the event actor check of `lint.mjs` cannot fail a test, because `knownWho` already holds every external system. F8 replaces it.

| Fault | File | Change | Failing tests | First failing test |
|---|---|---|---|---|
| F1 | `lint.mjs` | `return 0; } const notes` → `return 1; } const notes` | 1 | discover lint reports a missing file on stderr and still exits 0 |
| F2 | `lint.mjs` | `/^[a-z0-9]+(-[a-z0-9]+)*\n?$/` → `/^[a-zA-Z0-9_]+(-[a-z0-9]+)*\n?$/` | 1 | discover lint notes an id that is not a kebab-case slug |
| F3 | `lint.mjs` | `` \\d+\\n?$` `` → `` \\d+$` `` | 1 | discover lint accepts a short code with a trailing newline |
| F4 | `lint.mjs` | `w.length >= 2) last` → `w.length >= 1) last` | 1 | discover lint does not read a lone particle as a past tense verb |
| F5 | `lint.mjs` | `w.slice(1, -1)` → `w.slice(2, -1)` | 1 | discover lint reads a particle, an irregular verb and a marked-as word as past tense |
| F6 | `lint.mjs` | `TECHNICAL.has(x.toLowerCase())` → `TECHNICAL.has(x)` | 1 | discover lint notes a technical word in an event name |
| F7 | `lint.mjs` | `if (externals.has(get(e, "actor"))) {` → `if (knownWho.has(get(e, "actor"))) {` | 1 | discover lint notes an event with no command whose actor is not external |
| F8 | `lint.mjs` | `` if (actor !== null && !inSet(knownWho, actor)) { note(`events[ `` → `` if (actor !== null && !actors.has(actor)) { note(`events[ `` | 57 | discover lint prints the notes of the mealkit board and a summary, and exits 0 |
| F9 | `lint.mjs` | `!listOr(get(d, "pivotal_events")).includes(eid)` → `listOr(get(d, "pivotal_events")).includes(eid)` | 57 | discover lint prints the notes of the mealkit board and a summary, and exits 0 |
| F10 | `lint.mjs` | `piv.length > 9` → `piv.length > 10` | 1 | discover lint notes more than 9 pivotal events |
| F11 | `lint.mjs` | `piv.includes(first)` → `piv.includes(last)` | 2 | discover lint notes a phase whose sequence starts below the earlier phase |
| F12 | `lint.mjs` | `n > 1` → `n > 2` | 1 | discover lint notes duplicate sequence numbers |
| F13 | `lint.mjs` | `lo < prevMax` → `lo < prevMax - 2` | 1 | discover lint notes a phase whose sequence starts below the earlier phase |
| F14 | `lint.mjs` | `b - s[i] === 1` → `b - s[i] === 10` | 1 | discover lint notes consecutive sequences |
| F15 | `lint.mjs` | `endsWith("ing")` → `endsWith("ings")` | 1 | discover lint notes a command name that is not imperative |
| F16 | `lint.mjs` | `actor === null && !policyTargets.has(cid)` → `actor === null` | 57 | discover lint prints the notes of the mealkit board and a summary, and exits 0 |
| F17 | `lint.mjs` | `name.startsWith("when ")` → `name.startsWith("when, ")` | 1 | discover lint accepts a policy name that starts with when |
| F18 | `lint.mjs` | `!cmdById.has(get(r, "informs"))` → `!evById.has(get(r, "informs"))` | 57 | discover lint prints the notes of the mealkit board and a summary, and exits 0 |
| F19 | `lint.mjs` | `[...t].length < 15` → `[...t].length < 14` | 1 | discover lint notes a hotspot text of 14 characters and accepts 15 |
| F20 | `lint.mjs` | `"fix ",` → `"fixed ",` | 1 | discover lint notes a hotspot that reads like a solution |
| F21 | `lint.mjs` | `get(n, "from") !== "balance"` → `get(n, "from") === "balance"` | 2 | discover lint notes a downstream note for an earlier step |
| F22 | `lint.mjs` | `"process", "risk", "decision"` → `"process", "decision"` | 11 | discover lint notes a downstream note id that is not a short code |
| F23 | `lint.mjs` | `shared >= 2` → `shared >= 1` | 1 | discover lint does not pair a note that shares 1 content word |
| F24 | `lint.mjs` | `` )}\\b`).test(nt) `` → `` )}`).test(nt) `` | 1 | discover lint notes a conflict hotspot that no downstream note covers |
| F25 | `lint.mjs` | `if (qn.has(q)) return true` → `if (qn.has(q + "x")) return true` | 1 | discover lint pairs a conflict hotspot with a note that quotes the same term |
| F26 | `lint.mjs` | `scenarios.length < lo` → `scenarios.length <= lo` | 54 | discover lint prints the notes of the mealkit board and a summary, and exits 0 |
| F27 | `lint.mjs` | `truthy(depthFlag) ? depthFlag : get(d, "depth", "standard")` → `get(d, "depth", "standard")` | 1 | discover lint takes the depth flag over the depth of the document |
| F28 | `lint.mjs` | `events.length > hi` → `events.length > hi + 1` | 1 | discover lint notes more events than the depth band |
| F29 | `lint.mjs` | `&& !truthy(get(s, "loops"))` → (removed) | 1 | discover lint accepts scenario events out of order when the scenario loops |
| F30 | `lint.mjs` | `listOr(get(s, "events")).length < 2` → `listOr(get(s, "events")).length < 1` | 1 | discover lint notes a scenario with fewer than 2 events |
| F31 | `lint.mjs` | `!(ctx === null \|\| ctx === "")` → `ctx === undefined` | 1 | discover lint notes a glossary term with a context |
| F32 | `lint.mjs` | `seen.has(term.toLowerCase())` → `seen.has(term)` | 1 | discover lint notes a duplicate glossary term in any case |
| F33 | `lint.mjs` | `replace(/s+$/, "")` → `replace(/z+$/, "")` | 1 | discover lint finds a plural glossary term by its stem |
| F34 | `lint.mjs` | `!truthy(get(g, "avoid"))` → `get(g, "avoid") === null` | 1 | discover lint notes a glossary term with no avoid words |
| F35 | `lint.mjs` | `glossary.length < 5` → `glossary.length < 2` | 56 | discover lint prints the notes of the mealkit board and a summary, and exits 0 |
| F36 | `lint.mjs` | `if (!hotspots.length)` → `if (hotspots.length > 1)` | 1 | discover lint counts 0 notes for an empty object |
| F37 | `lint.mjs` | `if (!ps.length) {` → `if (ps.length === 1) {` | 57 | discover lint prints the notes of the mealkit board and a summary, and exits 0 |
| F38 | `lint.mjs` | `!truthy(get(e, "data"))` → `get(e, "data") === null` | 1 | discover lint notes an event with no data |
| F39 | `lint.mjs` | `if (eventNames.has(pyStr(get(c, "name", "")).trim().toLowerCase()))` → `if (eventNames.has(pyStr(get(c, "name", "")).toLowerCase()))` | 1 | discover lint notes a command that shares a name with an event |
| F40 | `lint.mjs` | `!truthy(get(c, "produces"))` → `get(c, "produces") === null` | 56 | discover lint prints the notes of the mealkit board and a summary, and exits 0 |
| F41 | `lint.mjs` | `usedBy !== null && !inSet(knownWho, usedBy)` → `usedBy !== null && inSet(knownWho, usedBy)` | 57 | discover lint prints the notes of the mealkit board and a summary, and exits 0 |
| F42 | `lint.mjs` | `!evById.has(near)` → `!cmdById.has(near)` | 56 | discover lint prints the notes of the mealkit board and a summary, and exits 0 |
| F43 | `lint.mjs` | `for (const coll of ["actors", "external_systems", "phases"` → `for (const coll of ["external_systems", "phases"` | 1 | discover lint notes an id that is not a kebab-case slug |
| F44 | `render.mjs` | `if (a.stdout) { process.stdout.write(text); return 0; }` → `if (a.stdout) { process.stdout.write(text); return 1; }` | 2 | discover render prints the mealkit event storm on stdout |
| F45 | `render.mjs` | `return 2; } const dddDir` → `return 1; } const dddDir` | 1 | discover render exits 2 when discover.json is not an object |
| F46 | `render.mjs` | `` ${error}\n`); return 2; } `` → `` ${error}\n`); return 1; } `` | 1 | discover render exits 2 when discover.json is missing |
| F47 | `render.mjs` | `` ${e.message}\n`); return 2; `` → `` ${e.message}\n`); return 0; `` | 1 | discover render exits 2 when the output cannot be written |
| F48 | `render.mjs` | `"event-storm.md")` → `"event_storm.md")` | 1 | discover render writes event-storm.md next to discover.json |
| F49 | `render.mjs` | `(text.match(/\n/g) \|\| []).length` → `text.split("\n").length` | 2 | discover render writes event-storm.md next to discover.json |
| F50 | `render.mjs` | `const SPLIT_THRESHOLD = 40;` → `const SPLIT_THRESHOLD = 41;` | 1 | discover render splits 41 events into 1 diagram per phase with split auto |
| F51 | `render.mjs` | `splitMode === "auto" &&` → `splitMode !== "always" &&` | 1 | discover render keeps 1 board for 41 events with split never |
| F52 | `render.mjs` | `return sortedBy([...this.events.values()].filter((e) => get(e, "phase") === pid), (e) => this.ekey(e));` → `return [...this.events.values()].filter((e) => get(e, "phase") === pid);` | 1 | discover render orders events by phase and sequence, not by array order |
| F53 | `render.mjs` | `name += " (pivotal)"` → `name += " (pivot)"` | 10 | discover render prints the mealkit event storm on stdout |
| F54 | `render.mjs` | `` trig = `external: `` → `` trig = `extern: `` | 1 | discover render shows the external system of an event with no command |
| F55 | `render.mjs` | `trig = "(no command)"` → `trig = "(none)"` | 1 | discover render marks an event with no command and no external actor |
| F56 | `render.mjs` | `cmd ? this.who.get(get(cmd, "actor")) : null` → `null` | 1 | discover render takes the actor of the command when the event has none |
| F57 | `render.mjs` | `=== "automatic" ? "" : " (manual)"` → `=== "manual" ? "" : " (manual)"` | 6 | discover render prints the mealkit event storm on stdout |
| F58 | `render.mjs` | `.replace(/\\|/g, "\\\|")` → `.replace(/\\|/g, "/")` | 1 | discover render escapes a pipe and a newline in a table cell |
| F59 | `render.mjs` | `!this.phaseOrder.has(get(e, "phase"))` → `this.phaseOrder.has(get(e, "phase"))` | 7 | discover render prints the mealkit event storm on stdout |
| F60 | `render.mjs` | `"(no events in this phase yet)"` → `"(no events yet)"` | 1 | discover render marks a phase with no events |
| F61 | `render.mjs` | `: cell(get(c, "actor")))` → `: "(unknown)")` | 1 | discover render shows the raw id of an undeclared command actor |
| F62 | `render.mjs` | `(truthy(ub) ? ub : "")` → `""` | 1 | discover render shows the raw id of an undeclared read model user |
| F63 | `render.mjs` | `slice(0, limit - 1)` → `slice(0, limit)` | 1 | discover render cuts a hotspot label after 59 characters |
| F64 | `render.mjs` | `: "later")` → `: "next")` | 1 | discover render stubs a policy target of no phase as later in split mode |
| F65 | `render.mjs` | `for (const t of [...wantedCmds].sort(cmpStr)) {` → `for (const t of [].sort(cmpStr)) {` | 1 | discover render declares a policy target with no event after the phases |
| F66 | `render.mjs` | `if (value) block.push` → `block.push` | 1 | discover render shows only the filled plain words |
| F67 | `render.mjs` | `out.splice(2, 0,` → `out.splice(3, 0,` | 6 | discover render prints the mealkit event storm on stdout |
| F68 | `render.mjs` | `isDict(x) \|\| Array.isArray(x) ? pyDumps(x) : x` → `isDict(x) ? JSON.stringify(x) : x` | 1 | discover render lists deprecated items as JSON or text |
| F69 | `render.mjs` | `[10 ** 9, 0, i]` → `[-1, 0, i]` | 1 | discover render counts a pivotal id that is not an event last in the summary |
| F70 | `render.mjs` | `if (has(DEPTH_BANDS, depth)) {` → `if (depth !== "deep") {` | 1 | discover render leaves out the depth band for an unknown depth |
| F71 | `render.mjs` | `" _(loops)_"` → `" (loops)"` | 1 | discover render marks a looping scenario and keeps an unknown event id |
| F72 | `render.mjs` | `if (this.aggregates.length) {` → `if (true) {` | 2 | discover render renders an empty object with the fallback title and the empty markers |
| F73 | `render.mjs` | `${truthy(get(q, "blocking")) ? " (blocking)" : ""}` → (removed) | 1 | discover render marks a blocking open question without an owner |
| F74 | `render.mjs` | `get(n, "kind", "other")` → `get(n, "kind", "")` | 1 | discover render lists the notes for downstream |
| F75 | `render.mjs` | `[["${label(this.who.get(e.actor))}"]]:::external` → `["${label(this.who.get(e.actor))}"]:::external` | 1 | discover render shows the external system of an event with no command |
| F76 | `render.mjs` | `manifestTitle(dddDir, a.title)` → `manifestTitle(dddDir, null)` | 1 | discover render takes the title flag over the manifest title |
| F77 | `render.mjs` | `` name += ` [${cell(get(h, "id"))}]` `` → `` name += ` (${cell(get(h, "id"))})` `` | 5 | discover render prints the mealkit event storm on stdout |
| F78 | `render.mjs` | `path.dirname(path.dirname(path.resolve(a.discover_json)))` → `path.dirname(path.resolve(a.discover_json))` | 5 | discover render prints the mealkit event storm on stdout |
