# Seeded faults

All 53 mutations caused their named characterization test to fail. Each run applied one mutation to the original source, selected just the named test with `node --test --test-name-pattern`, and restored the source with `git checkout -- <file>` before the next run. The new tests pass with every mutation removed.

| File | Failing test name or prefix | Original → mutated |
|---|---|---|
| check.mjs | check accepts the rendered | `const ok = !rep.errors.length && !(a.strict && rep.warnings.length);` → `const ok = false;` |
| check.mjs | check rejects missing cross-party | `if (!byId.has(mid)) rep.err` → `if (byId.has(mid)) rep.err` |
| check.mjs | check rejects a negative example that validates | `if (!probs.length) {` → `if (probs.length) {` |
| check.mjs | check rejects a negative example without a reason | `typeof get(c, "why") === "string" && strip(c.why) && has(c, "payload")` → `typeof get(c, "why") === "string" && has(c, "payload")` |
| check.mjs | check detects a change to plain words | `else if (m[1] !== entriesHash(get(doc, "entries", []), get(doc, "plain_words"))) {` → `else if (false) {` |
| check.mjs | check treats an orphan example | `if (!byId.has(stem)) rep.warn` → `if (byId.has(stem)) rep.warn` |
| check.mjs | check fails on a warning | `!(a.strict && rep.warnings.length)` → `!(false && rep.warnings.length)` |
| check.mjs | check reports a missing primary schema | `if (!sp \|\| !exists(sp)) rep.err` → `if (!sp) rep.err` |
| check.mjs | check reports a companion example | `if (!exists(csp) && !exists(cep)) continue;` → `if (!exists(csp) \|\| !exists(cep)) continue;` |
| check.mjs | check exits 1 when contracts JSON is absent | `rep.err("10-contracts/contracts.json missing — run ddd contracts prefill first");` → `rep.warn("10-contracts/contracts.json missing — run ddd contracts prefill first");` |
| check.mjs | check exits 2 when connect is absent | `if (!has(A, "connect")) throw new IoError` → `if (has(A, "connect")) throw new IoError` |
| lib.mjs | parseArgs resolves an abbreviated | `if (m.length === 1) name = m[0];` → `if (m.length === 0) name = m[0];` |
| lib.mjs | parseArgs reads a separated | `if (a === "--") { onlyPositional = true; continue; }` → `if (a === "--") { onlyPositional = false; continue; }` |
| lib.mjs | parseArgs returns immediately | `res.help = true; return res;` → `res.help = true; continue;` |
| lib.mjs | parseArgs rejects ambiguous | `else if (m.length > 1) throw new UsageError` → `else if (m.length > 2) throw new UsageError` |
| lib.mjs | parseArgs rejects unknown | `unrecognized arguments: ${a}` → `unrecognized arguments: ${name}` |
| lib.mjs | parseArgs rejects values for flags | `if (inline !== undefined) throw new UsageError` → `if (inline === undefined) throw new UsageError` |
| lib.mjs | parseArgs rejects a missing option | `argv[i + 1].startsWith("-")` → `argv[i + 1].startsWith("+")` |
| lib.mjs | parseArgs rejects an invalid choice | `if (o.choices && !o.choices.includes(value))` → `if (o.choices && o.choices.includes(value))` |
| lib.mjs | parseArgs rejects extra positional | `if (positional.length > 1) throw new UsageError` → `if (positional.length > 3) throw new UsageError` |
| lib.mjs | crossParty adds a synchronous | `e.delivery = "sync";` → `e.delivery = "at-least-once";` |
| lib.mjs | crossParty places a shared | `if (truthy(unit)) {` → `if (!truthy(unit)) {` |
| lib.mjs | crossParty omits response | `frm === to \|\| !(software(frm) \|\| software(to))` → `!(software(frm) \|\| software(to))` |
| lib.mjs | crossParty keeps a shared | `!truthy(p) \|\| actors.has(p) \|\| externals.has(p)` → `!truthy(p) \|\| externals.has(p)` |
| lib.mjs | render help prints usage | `if (a.help) {` → `if (!a.help) {` |
| lib.mjs | render rejects an unknown option | `if (e instanceof UsageError) {` → `if (!(e instanceof UsageError)) {` |
| prefill.mjs | isFilled treats a TODO-only | `v.length > 0 && v.some(isFilled)` → `v.length > 0` |
| prefill.mjs | mergeEntry preserves filled prose | `if (k === "provenance") old[k] = v;` → `if (k === "provenance") continue;` |
| prefill.mjs | prefill drafts the exact fresh | `entityStatus: "Draft",` → `entityStatus: "Approved",` |
| prefill.mjs | prefill preserves a filled example | `if (!exists(epath)) {` → `if (exists(epath)) {` |
| prefill.mjs | prefill adds a schema property | `const added = props.filter(([n]) => !have.has(n));` → `const added = props.filter(([n]) => have.has(n));` |
| prefill.mjs | prefill skips schema updates | `isDict(sch) && !a.no_schema_refresh` → `isDict(sch)` |
| prefill.mjs | prefill requires define | `const missing = ["connect", "define"].filter` → `const missing = ["connect"].filter` |
| prefill.mjs | prefill refuses to overwrite malformed | `throw new IoError('error: invalid JSON in ${cpath}: ${e.message}');` → `doc = null;` |
| render.mjs | render reproduces the mealkit | `L.splice(2, 0, ...plainWordsBlock(doc));` → `L.splice(3, 0, ...plainWordsBlock(doc));` |
| render.mjs | render requires contracts JSON | `if (!exists(cpath)) throw new IoError` → `if (exists(cpath)) throw new IoError` |
| render.mjs | render reports malformed | `throw new IoError('error: invalid JSON in ${cpath}: ${e.message}');` → `doc = {};` |
| render.mjs | render puts entries with unknown | `const home = ctxSet.has(dom) ? dom : null;` → `const home = dom;` |
| check.mjs | malformed contracts JSON | `rep.err(`invalid JSON in ${cpath}` → `rep.warn(`invalid JSON in ${cpath}` |
| lib.mjs | malformed connect JSON | `throw new IoError(`error: invalid JSON in ${p}: ${e.message}`);` → `throw new IoError(`error: invalid JSON in ${p}: ${e.message}`, 1);` |
| check.mjs | missing generated markdown | `rep.err("10-contracts/contracts.md missing` → `rep.warn("10-contracts/contracts.md missing` |
| check.mjs | missing generated marker | `if (!m) rep.err(` → `if (!m) rep.warn(` |
| check.mjs | malformed example JSON | `rep.err(`[${eid}] ${label}example ${edisp} is not valid JSON` → `rep.warn(`[${eid}] ${label}example ${edisp} is not valid JSON` |
| check.mjs | example with the wrong type | `rep.err(`[${eid}] ${label}example does not validate` → `rep.warn(`[${eid}] ${label}example does not validate` |
| check.mjs | missing primary example | `if (!ep \|\| !exists(ep)) rep.err` → `if (!ep \|\| !exists(ep)) rep.warn` |
| check.mjs | malformed schema JSON | `rep.err(`[${eid}] ${label}schema ${sdisp} is not valid JSON` → `rep.warn(`[${eid}] ${label}schema ${sdisp} is not valid JSON` |
| check.mjs | non-object root | `rep.err(`[${eid}] ${label}schema ${sdisp} is not an object` → `rep.warn(`[${eid}] ${label}schema ${sdisp} is not an object` |
| check.mjs | malformed negative example JSON | `rep.err(`[${eid}] ${label}negative examples ${idisp} are not valid JSON` → `rep.warn(`[${eid}] ${label}negative examples ${idisp} are not valid JSON` |
| check.mjs | conditional schema with no negative example | `if (hasConditional(sch) && !nNeg) {` → `if (hasConditional(sch) && nNeg) {` |
| check.mjs | companion schema with no example | `if (!exists(cep)) rep.err` → `if (!exists(cep)) rep.warn` |
| prefill.mjs | separates a query response | `const isQuery = get(entry, "kind") === "query";` → `const isQuery = get(entry, "kind") !== "query";` |
| prefill.mjs | writes the response companion | `cprops.map(([n]) => [n, "TODO"])` → `cprops.map(([n]) => [n, "SKIP"])` |
| prefill.mjs | preserves an existing malformed schema | `const sch = loadJsonOrNull(spath);` → `const sch = or(loadJsonOrNull(spath), {});` |
