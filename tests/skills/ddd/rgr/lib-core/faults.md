# Seeded faults

Each fault changes 1 condition or 1 constant in an area file. The run applies the fault, runs every `tests/skills/ddd/rgr/lib-core/*.test.mjs` file, and restores the file with `git checkout -- <file>`.

Result: 164 faults, 164 detected. 158 tests, each fails under at least 1 fault.

Files: B `bin/ddd.mjs`, M `lib/manifest.mjs`, W `lib/workspace.mjs`, J `lib/jsonschema.mjs`, all under `skills/ddd-orchestrate/scripts/`.

## Faults

| Fault | Function | File | Original | Seeded | Failing tests | First failing test |
|---|---|---|---|---|---|---|
| S1 | `main` | B | `` if (argv.length === 0) { `` | `` if (argv.length === 1) { `` | 8 | ddd --help prints the usage on stdout and exits 0 |
| S2 | `main` | B | `` if (argv[0] === "--help" \|\| argv[0] === "-h") { out(usageText()) `` | `` if (argv[0] === "--help") { out(usageText()) `` | 1 | ddd -h prints the usage on stdout and exits 0 |
| S3 | `main` | B | `` unknown command '${argv.slice(0, 2) `` | `` unknown command '${argv.slice(0, 1) `` | 3 | ddd names the first 2 words of an unknown command and exits 2 |
| S4 | `main` | B | `` is not implemented yet\n`); return 2; `` | `` is not implemented yet\n`); return 3; `` | 1 | ddd reports a command whose module file is missing and exits 2 |
| S5 | `main` | B | `` typeof code === "number" ? code : `` | `` typeof code === "number" ? 0 : `` | 2 | ddd passes the exit code of a dispatched module through |
| S6 | `main` | B | `` argv.slice(cmd.words.length) `` | `` argv.slice(cmd.words.length - 1) `` | 59 | ddd passes only the arguments after the command words to a module |
| S7 | `main` | B | `` error: ${e.message}\n`); return 2; `` | `` error: ${e.message}\n`); return 4; `` | 17 | init --bogus --help is a usage error: unrecognized arguments: --bogus |
| S8 | `main` | B | `` return e.exitCode; `` | `` return 3; `` | 3 | init with an unreadable understand file exits 1 |
| S9 | `findCommand` | B | `` c.words.every((w, i) => argv[i] === w) `` | `` c.words.some((w, i) => argv[i] === w) `` | 3 | ddd passes the exit code of a dispatched module through |
| S10 | `findCommand` | B | `` c.words.every((w, i) => argv[i] === w) `` | `` c.words.every((w, i) => w.startsWith(argv[i])) `` | 1 | ddd rejects a prefix of a command word |
| S11 | `parseArgs` | B | `` a.startsWith("-") && a.length > 1 `` | `` a.startsWith("-") && a.length > 2 `` | 2 | init -h prints the init usage and writes nothing |
| S12 | `parseArgs` | B | `` !/^-\d/.test(a) `` | `` !/^-\d\d/.test(a) `` | 2 | init takes a negative number as an option value |
| S13 | `parseArgs` | B | `` if (!onlyPositional && a === "--") `` | `` if (!onlyPositional && a === "---") `` | 3 | init --project shop -- --title is a usage error: unrecognized arguments: --title |
| S14 | `parseArgs` | B | `` a.slice(a.indexOf("=") + 1) `` | `` a.slice(a.lastIndexOf("=") + 1) `` | 1 | init keeps an inline value that holds an equals sign |
| S15 | `parseArgs` | B | `` if (name === "-h" \|\| name === "--help") return { help: true }; `` | `` if (name === "--help") return { help: true }; `` | 1 | init -h prints the init usage and writes nothing |
| S16 | `parseArgs` | B | `` names.filter((n) => n.startsWith(name)) `` | `` names.filter((n) => n === name) `` | 2 | init --deployables 2 is a usage error: ambiguous option: --deployables could match --deployables-min, --deployables-max |
| S17 | `parseArgs` | B | `` else if (matches.length > 1) `` | `` else if (matches.length > 2) `` | 1 | init --deployables 2 is a usage error: ambiguous option: --deployables could match --deployables-min, --deployables-max |
| S18 | `parseArgs` | B | `` const vals = inline !== undefined ? [inline] : []; `` | `` const vals = []; `` | 1 | mark --artifacts takes 1 inline value |
| S19 | `parseArgs` | B | `` if (i >= argv.length \|\| (isOpt `` | `` if (i > argv.length \|\| (isOpt `` | 1 | init --project is a usage error: argument --project: expected one argument |
| S20 | `parseArgs` | B | `` (isOpt(argv[i]) && argv[i] !== "--")) throw `` | `` (argv[i] === "--")) throw `` | 2 | init --project --title x is a usage error: argument --project: expected one argument |
| S21 | `parseArgs` | B | `` if (o.action === "append") res[o.dest].push(value); `` | `` if (o.action === "appendx") res[o.dest].push(value); `` | 2 | init sets every flag on a new manifest |
| S22 | `parseArgs` | B | `` if (p >= positional.length) { `` | `` if (p > positional.length) { `` | 2 | mark  is a usage error: the following arguments are required: step |
| S23 | `parseArgs` | B | `` if (spec_.choices && !spec_.choices.includes(v)) { `` | `` if (spec_.choices && v === "") { `` | 2 | mark finish done is a usage error: argument step: invalid choice: 'finish' (choose from 'understand', 'discover', 'decompose', 'strategize', 'connect', 'organise', 'balance', 'define', 'code', 'contracts') |
| S24 | `parseArgs` | B | `` if (p < positional.length) throw `` | `` if (p < positional.length - 1) throw `` | 3 | init --project shop -- --title is a usage error: unrecognized arguments: --title |
| S25 | `parseArgs` | B | `` positional.slice(p).join(" ")}` `` | `` positional.slice(p).join(",")}` `` | 1 | mark understand done more words is a usage error: unrecognized arguments: more words |
| S26 | `convert` | B | `` if (!/^\s*[+-]?\d+\s*$/.test(v)) `` | `` if (!/^\s*[-]?\d+\s*$/.test(v)) `` | 1 | init accepts an inline value with a sign and spaces |
| S27 | `convert` | B | `` if (o.choices && !o.choices.includes(v)) { `` | `` if (o.choices && v === "") { `` | 1 | init --project shop --mode fast is a usage error: argument --mode: invalid choice: 'fast' (choose from 'interactive', 'auto') |
| S28 | `convert` | B | `` return parseInt(v, 10); `` | `` return v; `` | 6 | init accepts an inline value with a sign and spaces |
| S29 | `MARK_SPEC` | B | `` "--dir": { dest: "dir", default: "ddd" }, "--mode": { dest: "mode", choices: ["interactive", "auto"] }, "--artifacts" `` | `` "--dir": { dest: "dir", default: "dd" }, "--mode": { dest: "mode", choices: ["interactive", "auto"] }, "--artifacts" `` | 20 | mark --artifacts stops at a double dash |
| S30 | `runStamp` | B | `` if (argv[0] === "-h" \|\| argv[0] === "--help") `` | `` if (argv[0] === "-h") `` | 1 | stamp --help prints the stamp usage |
| S31 | `runStamp` | B | `` ${e.message}\n`); return 1; `` | `` ${e.message}\n`); return 0; `` | 1 | stamp stops at the first unreadable file and exits 1 |
| S32 | `runMark` | B | `` out(`usage: ddd mark ${findCommand(["mark"]) `` | `` out(`usage: ddd mark ${findCommand(["init"]) `` | 1 | mark --help prints the mark usage |
| S33 | `runInit` | B | `` out(`usage: ddd init ${findCommand(["init"]) `` | `` out(`usage: ddd init ${findCommand(["mark"]) `` | 1 | init -h prints the init usage and writes nothing |
| S34 | `runInit` | B | `` const r = initWorkspace(a); out(r.stdout.join("\n") `` | `` const r = initWorkspace(a); out(r.stdout.join(" ") `` | 3 | init fills the missing keys of a sparse manifest |
| S35 | `runMark` | B | `` const r = markStep(a.dir, a.step, a.status, a); out(r.stdout.join("\n") + "\n") `` | `` const r = markStep(a.dir, a.step, a.status, a); out(r.stdout.join("\n") + "") `` | 10 | mark --open-questions overrides the count in the step file |
| S36 | `initWorkspace` | M | `` if (!opts.project) throw `` | `` if (opts.project === "") throw `` | 1 | init without --project on a new manifest exits 1 and writes no manifest |
| S37 | `initWorkspace` | M | `` if (opts.title) m.title = opts.title; `` | `` if (false) m.title = opts.title; `` | 1 | init --title replaces the title of an existing manifest |
| S38 | `relToCwd` | M | `` path.relative(process.cwd(), dir) \|\| "." `` | `` path.relative(dir, process.cwd()) \|\| "." `` | 5 | init creates a manifest with the defaults |
| S39 | `initWorkspace` | M | `` deployables_max: 3, `` | `` deployables_max: 4, `` | 5 | init creates a manifest with the defaults |
| S40 | `initWorkspace` | M | `` ["deployables_min", "deployables_max", "teams", "notes"].includes(k) `` | `` true `` | 1 | init takes the scale target and the title from an understand file |
| S41 | `initWorkspace` | M | `` (!m.title \|\| m.title === m.project) && name `` | `` (!m.title \|\| true) && name `` | 1 | init keeps a custom title over the understand system name |
| S42 | `initWorkspace` | M | `` error: cannot read ${opts.fromUnderstand} `` | `` error: cannot open ${opts.fromUnderstand} `` | 1 | init with an unreadable understand file exits 1 |
| S43 | `initWorkspace` | M | `` if (opts.mode) m.mode = opts.mode; `` | `` if (false) m.mode = opts.mode; `` | 2 | init sets every flag on a new manifest |
| S44 | `initWorkspace` | M | `` if (opts.depth) m.depth = opts.depth; `` | `` if (!opts.depth) m.depth = opts.depth; `` | 9 | init accepts an inline choice |
| S45 | `initWorkspace` | M | `` st.deployables_min = opts.deployablesMin; `` | `` st.deployables_max = opts.deployablesMin; `` | 2 | init sets every flag on a new manifest |
| S46 | `initWorkspace` | M | `` st.deployables_max = opts.deployablesMax; `` | `` st.deployables_max = opts.deployablesMin; `` | 1 | init sets every flag on a new manifest |
| S47 | `initWorkspace` | M | `` opts.teams !== null) st.teams `` | `` opts.teams > 3) st.teams `` | 3 | init accepts an inline value with a sign and spaces |
| S48 | `initWorkspace` | M | `` st.notes = opts.notes; `` | `` st.notes = opts.title; `` | 2 | init keeps an inline value that holds an equals sign |
| S49 | `initWorkspace` | M | `` if (!sources.includes(s)) sources.push(s); `` | `` sources.push(s); `` | 2 | init sets every flag on a new manifest |
| S50 | `initWorkspace` | M | `` setdefault(setdefault(m, "steps", {}), s, { status: "pending" }); `` | `` setdefault(setdefault(m, "steps", {}), s, { status: "draft" }); `` | 1 | init fills the missing keys of a sparse manifest |
| S51 | `initWorkspace` | M | `` if (!fs.existsSync(glossary)) { `` | `` if (true) { `` | 1 | init keeps an existing glossary |
| S52 | `initWorkspace` | M | `` (created ? "created " : "updated ") `` | `` (created ? "created " : "created ") `` | 1 | init prints updated for an existing manifest |
| S53 | `initWorkspace` | M | `` scale_target=${pyDumps(m.scale_target)} `` | `` scale_target=${JSON.stringify(m.scale_target)} `` | 2 | init prints the created file and the settings |
| S54 | `markStep` | M | `` throw new ExitError(`error: ${file} not found `` | `` throw new ExitError(`error: ${file} missing `` | 1 | mark without a manifest exits 1 |
| S55 | `markStep` | M | `` if (opts.mode) entry.mode = opts.mode; `` | `` if (false) entry.mode = opts.mode; `` | 1 | mark records the mode, note and explicit artifacts |
| S56 | `markStep` | M | `` if (opts.artifacts !== undefined && opts.artifacts !== null) entry.artifacts = opts.artifacts; `` | `` if (false) entry.artifacts = opts.artifacts; `` | 5 | mark --artifacts stops at a double dash |
| S57 | `markStep` | M | `` entry.open_questions = opts.openQuestions; `` | `` entry.open_questions = 0; `` | 2 | mark --open-questions overrides the count in the step file |
| S58 | `markStep` | M | `` (isDict(oq) ? Object.keys(oq).length : 0) `` | `` (isDict(oq) ? Object.keys(oq).length : 1) `` | 2 | mark counts 0 open questions for a step file that is not an object |
| S59 | `markStep` | M | `` (isDict(oq) ? Object.keys(oq).length : 0) `` | `` (isDict(oq) ? 1 : 0) `` | 1 | mark counts the keys of an open questions object |
| S60 | `markStep` | M | `` Array.isArray(oq) ? oq.length : `` | `` Array.isArray(oq) ? 0 : `` | 5 | mark done records the status, open questions and artifacts |
| S61 | `markStep` | M | `` (status === "done" \|\| status === "draft") `` | `` (status === "done") `` | 2 | mark draft walks nested folders in sorted order |
| S62 | `markStep` | M | `` (status === "done" \|\| status === "draft") `` | `` (status === "done" \|\| status !== "pending") `` | 2 | mark --open-questions overrides the count in the step file |
| S63 | `markStep` | M | `` if (found.length) entry.artifacts = found; `` | `` entry.artifacts = found; `` | 2 | mark creates a missing step entry |
| S64 | `markStep` | M | `` entry.note = opts.note; `` | `` entry.note = "x"; `` | 2 | mark --artifacts takes values up to the next option |
| S65 | `markStep` | M | `` m.updated = now(); writeManifest(file, m); const oq `` | `` m.updated = m.updated; writeManifest(file, m); const oq `` | 2 | mark creates a missing step entry |
| S66 | `markStep` | M | `` (${oq} open questions) `` | `` (${oq} questions) `` | 8 | mark --open-questions overrides the count in the step file |
| S67 | `markStep` | M | `` (n ? `, ${n} artifacts` `` | `` (n >= 0 ? `, ${n} artifacts` `` | 6 | mark --open-questions overrides the count in the step file |
| S68 | `markStep` | M | `` (oq !== undefined && oq !== null ? `` | `` (oq !== null ? `` | 2 | mark ignores a step file that is not valid JSON |
| S69 | `walkArtifacts` | M | `` /[\\/]$/.test(dir) ? dir : `` | `` false ? dir : `` | 1 | mark with a trailing slash on --dir makes artifact paths relative to the ddd dir |
| S70 | `walkArtifacts` | M | `` !ent.name.startsWith(".") `` | `` true `` | 1 | mark skips hidden files in the step folder |
| S71 | `walkArtifacts` | M | `` return a < b ? -1 : a > b ? 1 : 0; `` | `` return a < b ? 1 : a > b ? -1 : 0; `` | 4 | mark done records the status, open questions and artifacts |
| S72 | `walkArtifacts` | M | `` if (ent.isDirectory()) walk(p); `` | `` if (false) walk(p); `` | 1 | mark draft walks nested folders in sorted order |
| S73 | `stamp` | M | `` d.produced_at = ts; `` | `` d.produced = ts; `` | 2 | stamp keeps the files it stamped before a failure |
| S74 | `writeJson` | M | `` export function writeJson(file, value) { fs.writeFileSync(file, JSON.stringify(value, null, 2) `` | `` export function writeJson(file, value) { fs.writeFileSync(file, JSON.stringify(value, null, 1) `` | 2 | stamp keeps the files it stamped before a failure |
| S75 | `stamp` | M | `` : produced_at=${ts} `` | `` : produced=${ts} `` | 1 | stamp sets produced_at on each file and prints 1 line per file |
| S76 | `writeManifest` | M | `` export function writeManifest(file, manifest) { fs.writeFileSync(file, JSON.stringify(manifest, null, 2) `` | `` export function writeManifest(file, manifest) { fs.writeFileSync(file, JSON.stringify(manifest, null, 4) `` | 10 | init creates a manifest with the defaults |
| S77 | `stepFolder` | M | `` String(STEPS.indexOf(step) + 1).padStart(2, "0") `` | `` String(STEPS.indexOf(step) + 1).padStart(3, "0") `` | 12 | mark counts 0 open questions for a step file that is not an object |
| S78 | `checkSchema` | J | `` if (schema === false) { `` | `` if (schema === false \|\| Array.isArray(schema)) { `` | 2 | checkSchema: a schema that is not an object is ignored |
| S79 | `checkSchema` | J | `` schema is \`false\` — nothing `` | `` schema is false — nothing `` | 1 | checkSchema: a false schema allows nothing |
| S80 | `checkSchema` | J | `` if (truthy(t) && !typeOk(value, t)) { `` | `` if (truthy(t) && typeOk(value, t)) { `` | 15 | checkSchema: a local ref is followed |
| S81 | `checkSchema` | J | `` expected ${pyStr(t)}, got `` | `` expected ${String(t)}, got `` | 1 | checkSchema: a type list prints as a Python list |
| S82 | `truthy` | J | `` return t.length > 0; `` | `` return true; `` | 1 | checkSchema: an empty type list checks nothing |
| S83 | `pyTypeName` | J | `` if (v === null \|\| v === undefined) return "NoneType"; `` | `` if (v === null \|\| v === undefined) return "None"; `` | 1 | checkSchema: undefined is named NoneType |
| S84 | `checkSchema` | J | `` if (has(schema, "enum") && !pyIn(value, schema.enum)) { `` | `` if (has(schema, "enum") && pyIn(value, schema.enum)) { `` | 3 | checkSchema: a value outside the enum is reported |
| S85 | `pyIn` | J | `` if (isDict(coll)) return typeof value === "string" && has(coll, value); `` | `` if (isDict(coll)) return false; `` | 1 | checkSchema: an enum that is an object matches its keys |
| S86 | `pyEq` | J | `` const numLike = (v) => typeof v === "number" \|\| typeof v === "boolean"; `` | `` const numLike = (v) => typeof v === "number"; `` | 2 | checkSchema: enum compares numbers with booleans the Python way |
| S87 | `checkSchema` | J | `` if (has(schema, "const") && !pyEq(value, schema.const)) `` | `` if (has(schema, "const") && pyEq(value, schema.const)) `` | 1 | checkSchema: a const mismatch is reported |
| S88 | `checkSchema` | J | `` for (const sub of allOf) `` | `` for (const sub of allOf.slice(1)) `` | 1 | checkSchema: allOf reports each failing subschema |
| S89 | `checkSchema` | J | `` !anyOf.some((x) => `` | `` !anyOf.every((x) => `` | 1 | checkSchema: anyOf passes when 1 alternative matches |
| S90 | `checkSchema` | J | `` none of the ${anyOf.length} anyOf `` | `` none of the ${anyOf.length - 1} anyOf `` | 1 | checkSchema: anyOf reports when no alternative matches |
| S91 | `checkSchema` | J | `` if (n !== 1) out.push `` | `` if (n !== 2) out.push `` | 2 | checkSchema: oneOf passes with exactly 1 match |
| S92 | `checkSchema` | J | `` if (n !== 1) out.push `` | `` if (n > 1) out.push `` | 1 | checkSchema: oneOf reports 0 matches |
| S93 | `checkSchema` | J | `` of the ${oneOf.length} oneOf `` | `` of the ${oneOf.length + 1} oneOf `` | 2 | checkSchema: oneOf reports 0 matches |
| S94 | `checkSchema` | J | `` if (has(schema, "not") && valid(value, schema.not, root)) `` | `` if (has(schema, "not") && !valid(value, schema.not, root)) `` | 1 | checkSchema: not reports a match |
| S95 | `checkSchema` | J | `` ? "then" : "else" `` | `` ? "else" : "then" `` | 3 | checkSchema: if applies else when it does not match |
| S96 | `checkSchema` | J | `` if (!has(value, r)) out.push(`${p}: missing required key '${r}'`); } for (const [k, needed] `` | `` if (has(value, r)) out.push(`${p}: missing required key '${r}'`); } for (const [k, needed] `` | 2 | checkSchema: a missing required key is reported |
| S97 | `checkSchema` | J | `` if (has(value, k)) for (const r of asList(needed)) `` | `` if (true) for (const r of asList(needed)) `` | 1 | checkSchema: dependentRequired reports a missing partner |
| S98 | `checkSchema` | J | `` if (has(value, k)) checkSchema(value, sub, p, out, root); `` | `` if (true) checkSchema(value, sub, p, out, root); `` | 1 | checkSchema: dependentSchemas applies when the key is present |
| S99 | `checkSchema` | J | `` nProps < mnP) `` | `` nProps < mnP - 1) `` | 1 | checkSchema: minProperties is reported |
| S100 | `checkSchema` | J | `` nProps > mxP) `` | `` nProps > mxP + 1) `` | 1 | checkSchema: maxProperties is reported |
| S101 | `checkSchema` | J | `` if (has(value, k)) checkSchema(value[k], sub, `${p}.${k}` `` | `` if (true) checkSchema(value[k], sub, `${p}.${k}` `` | 1 | checkSchema: properties check present keys with a dotted path |
| S102 | `checkSchema` | J | `` if (rx.test(k)) checkSchema(value[k], sub `` | `` if (true) checkSchema(value[k], sub `` | 1 | checkSchema: patternProperties check every matching key |
| S103 | `checkSchema` | J | `` patternProperties key '${pat}' is not a valid regex `` | `` patternProperties key '${pat}' is invalid `` | 2 | checkSchema: additionalProperties ignores an invalid pattern |
| S104 | `checkSchema` | J | `` `${p}.<key ${k}>` `` | `` `${p}.${k}` `` | 1 | checkSchema: propertyNames check each key |
| S105 | `checkSchema` | J | `` if (ap !== null && ap !== true) { `` | `` if (ap !== null && ap !== false) { `` | 2 | checkSchema: additionalProperties false reports keys outside properties and patterns |
| S106 | `checkSchema` | J | `` const covered = (k) => has(props, k) \|\| `` | `` const covered = (k) => `` | 1 | checkSchema: additionalProperties false reports keys outside properties and patterns |
| S107 | `checkSchema` | J | `` return rx ? rx.test(k) : false; `` | `` return rx ? !rx.test(k) : false; `` | 1 | checkSchema: additionalProperties false reports keys outside properties and patterns |
| S108 | `checkSchema` | J | `` return rx ? rx.test(k) : false; `` | `` return rx ? rx.test(k) : true; `` | 1 | checkSchema: additionalProperties ignores an invalid pattern |
| S109 | `checkSchema` | J | `` else if (isDict(ap)) checkSchema `` | `` else if (false) checkSchema `` | 1 | checkSchema: additionalProperties as a schema checks the other keys |
| S110 | `checkSchema` | J | `` if (isDict(value)) { for (const r of asList(get(schema, "required"))) { if (!has(value, r)) out.push(`${p}: missing required key '${r}'`); } for (const [k, needed] `` | `` if (isDict(value) \|\| Array.isArray(value)) { for (const r of asList(get(schema, "required"))) { if (!has(value, r)) out.push(`${p}: missing required key '${r}'`); } for (const [k, needed] `` | 1 | checkSchema: object keywords are skipped for an array |
| S111 | `checkSchema` | J | `` prefix.slice(0, value.length).forEach `` | `` prefix.slice(0, value.length - 1).forEach `` | 1 | checkSchema: prefixItems check items by position |
| S112 | `checkSchema` | J | `` const rest = Array.isArray(prefix) ? prefix.length : 0; `` | `` const rest = 0; `` | 2 | checkSchema: items false allows the prefix items |
| S113 | `checkSchema` | J | `` for (let i = rest; i < value.length; i++) `` | `` for (let i = rest; i < value.length - 1; i++) `` | 2 | checkSchema: a ref inside a subschema resolves against the root |
| S114 | `checkSchema` | J | `` checkSchema(value[i], schema.items, `${p}[${i}]` `` | `` checkSchema(value[i], schema.items[0] ?? schema.items, `${p}[${i}]` `` | 1 | checkSchema: an items list is not applied to the items |
| S115 | `checkSchema` | J | `` value.length < mnI) `` | `` value.length < mnI - 1) `` | 1 | checkSchema: minItems is reported |
| S116 | `checkSchema` | J | `` value.length > mxI) `` | `` value.length > mxI + 1) `` | 1 | checkSchema: maxItems is reported |
| S117 | `checkSchema` | J | `` pyDumps(it, { sortKeys: true, ensureAscii: false }) `` | `` pyDumps(it, { sortKeys: false, ensureAscii: false }) `` | 1 | checkSchema: uniqueItems reports the first repeat once |
| S118 | `checkSchema` | J | `` ? schema.minContains : 1; `` | `` ? schema.minContains : 0; `` | 1 | checkSchema: contains needs 1 match by default |
| S119 | `checkSchema` | J | `` isInt(lo) && hits < lo) `` | `` isInt(lo) && hits <= lo) `` | 1 | checkSchema: minContains 0 allows no match |
| S120 | `checkSchema` | J | `` isInt(hi) && hits > hi) `` | `` isInt(hi) && hits > hi + 1) `` | 1 | checkSchema: maxContains is reported |
| S121 | `pyLen` | J | `` if (typeof v === "string") return [...v].length; `` | `` if (typeof v === "string") return v.length; `` | 1 | checkSchema: minLength counts code points |
| S122 | `checkSchema` | J | `` n > mxL) `` | `` n > mxL + 1) `` | 2 | checkSchema: maxLength is reported |
| S123 | `checkSchema` | J | `` else if (!rx.test(value)) `` | `` else if (rx.test(value)) `` | 2 | checkSchema: a pattern is searched, not anchored |
| S124 | `compileRe` | J | `` try { return new RegExp(pat); } `` | `` try { return new RegExp(`^${pat}`); } `` | 1 | checkSchema: a pattern is searched, not anchored |
| S125 | `checkSchema` | J | `` is not a valid regex`); else if `` | `` is invalid`); else if `` | 1 | checkSchema: an invalid pattern is reported |
| S126 | `checkSchema` | J | `` ["minimum", (v, b) => v >= b, `` | `` ["minimum", (v, b) => v > b, `` | 1 | checkSchema: inclusive bounds allow the bound |
| S127 | `checkSchema` | J | `` ["maximum", (v, b) => v <= b, `` | `` ["maximum", (v, b) => v < b, `` | 1 | checkSchema: inclusive bounds allow the bound |
| S128 | `checkSchema` | J | `` ["exclusiveMinimum", (v, b) => v > b, `` | `` ["exclusiveMinimum", (v, b) => v >= b, `` | 1 | checkSchema: exclusive bounds are reported |
| S129 | `checkSchema` | J | `` ["exclusiveMaximum", (v, b) => v < b, `` | `` ["exclusiveMaximum", (v, b) => v <= b, `` | 1 | checkSchema: exclusive bounds are reported |
| S130 | `checkSchema` | J | `` isNum(mo) && mo > 0 && `` | `` isNum(mo) && mo >= 0 && `` | 1 | checkSchema: multipleOf 0 is ignored |
| S131 | `checkSchema` | J | `` value % mo !== 0 `` | `` value % mo === 0 `` | 1 | checkSchema: multipleOf is reported with Python floats |
| S132 | `checkSchema` | J | `` schema = resolveRef(schema, root); `` | `` schema = schema; `` | 2 | checkSchema: a local ref is followed |
| S133 | `checkSchema` | J | `` root = root === null \|\| root === undefined ? schema : root; `` | `` root = schema; `` | 2 | checkSchema: a local ref is followed |
| S134 | `resolveRef` | J | `` if (!ref.startsWith("#")) return schema; `` | `` if (!ref.startsWith("#")) return false; `` | 2 | checkSchema: a remote ref checks nothing |
| S135 | `checkSchemaCore` | J | `` if (truthy(t) && !typeOk(value, t)) { `` | `` if (truthy(t) && typeOk(value, t)) { `` | 4 | checkSchemaCore checks each array item |
| S136 | `checkSchemaCore` | J | `` if (has(schema, "enum") && !pyIn(value, schema.enum)) { `` | `` if (has(schema, "enum") && pyIn(value, schema.enum)) { `` | 2 | checkSchemaCore reports an enum miss |
| S137 | `checkSchemaCore` | J | `` if (!has(value, r)) out.push(`${p}: missing required key '${r}'`); } for (const [k, sub] of Object.entries(orDict(get(schema, "properties")))) { if (has(value, k)) checkSchemaCore `` | `` if (has(value, r)) out.push(`${p}: missing required key '${r}'`); } for (const [k, sub] of Object.entries(orDict(get(schema, "properties")))) { if (has(value, k)) checkSchemaCore `` | 2 | checkSchemaCore checks required keys and nested properties |
| S138 | `checkSchemaCore` | J | `` checkSchemaCore(value[k], sub, `${p}.${k}`, out) `` | `` checkSchemaCore(value[k], sub, `${p}/${k}`, out) `` | 1 | checkSchemaCore checks required keys and nested properties |
| S139 | `checkSchemaCore` | J | `` checkSchemaCore(item, schema.items, `${p}[${i}]`, out) `` | `` checkSchemaCore(item, schema.items, `${p}[${i + 1}]`, out) `` | 1 | checkSchemaCore checks each array item |
| S140 | `checkSchemaCore` | J | `` export function checkSchemaCore(value, schema, p, out) { if (!isDict(schema)) return; `` | `` export function checkSchemaCore(value, schema, p, out) { if (!isDict(schema)) return; if (has(schema, "minLength")) out.push("x"); `` | 1 | checkSchemaCore ignores the keywords outside its core set |
| S141 | `resolveRef` | J | `` depth < 20) `` | `` depth < 21) `` | 1 | resolveRef stops after 20 hops of a cycle |
| S142 | `resolveRef` | J | `` depth < 20) `` | `` depth < 1) `` | 2 | resolveRef follows a chain of local refs |
| S143 | `resolveRef` | J | `` part.replace(/~1/g, "/") `` | `` part.replace(/~1/g, "~") `` | 1 | resolveRef reads an array index and an escaped key |
| S144 | `resolveRef` | J | `` const idx = i < 0 ? node.length + i : i; `` | `` const idx = i; `` | 1 | resolveRef reads a negative array index from the end |
| S145 | `resolveRef` | J | `` if (idx < 0 \|\| idx >= node.length) return schema; `` | `` if (idx < 0 \|\| idx > node.length) return schema; `` | 1 | resolveRef returns the ref itself when the target is missing |
| S146 | `resolveRef` | J | `` if (!/^\s*[+-]?\d+\s*$/.test(part)) `` | `` if (!/^\s*[+-]?\w+\s*$/.test(part)) `` | 1 | resolveRef returns the ref itself when the target is missing |
| S147 | `vocabProblems` | J | `` is not a JSON Schema keyword `` | `` is not a keyword `` | 1 | vocabProblems reports an unknown keyword in a nested subschema |
| S148 | `vocabProblems` | J | `` vocabProblems(sub, `${p}.${k}.${name}`, out) `` | `` vocabProblems(sub, `${p}.${name}`, out) `` | 1 | vocabProblems reports an unknown keyword in a nested subschema |
| S149 | `vocabProblems` | J | `` if (typeof ref === "string" && !ref.startsWith("#")) { `` | `` if (typeof ref === "string" && ref.startsWith("#")) { `` | 1 | vocabProblems reports a remote ref inside a list keyword |
| S150 | `vocabProblems` | J | `` vocabProblems(sub, `${p}.${k}[${i}]`, out) `` | `` vocabProblems(sub, `${p}.${k}.${i}`, out) `` | 1 | vocabProblems reports a remote ref inside a list keyword |
| S151 | `hasConditional` | J | `` if (CONDITIONAL_KEYWORDS.some((k) => has(schema, k))) return true; `` | `` if (CONDITIONAL_KEYWORDS.every((k) => has(schema, k))) return true; `` | 1 | hasConditional finds a conditional keyword in a nested subschema |
| S152 | `hasConditional` | J | `` for (const k of SUB_ONE) if (hasConditional(get(schema, k))) return true; `` | `` for (const k of SUB_ONE) if (hasConditional(get(schema, k))) return false; `` | 1 | hasConditional finds a conditional keyword in a nested subschema |
| S153 | `pyEq` | J | `` return (a ?? null) === (b ?? null); `` | `` return a === b; `` | 1 | pyEq treats true as 1 and compares objects by value |
| S154 | `pyEq` | J | `` if (Array.isArray(a) !== Array.isArray(b)) return false; `` | `` if (Array.isArray(a) !== Array.isArray(b)) return true; `` | 1 | pyEq treats true as 1 and compares objects by value |
| S155 | `pyEq` | J | `` if (typeof a !== typeof b) return false; `` | `` if (typeof a !== typeof b) return true; `` | 1 | pyEq treats true as 1 and compares objects by value |
| S156 | `loadSchema` | J | `` `${name}.schema.json`), "utf8" `` | `` `${name}.json`), "utf8" `` | 1 | loadSchema reads a bundled step schema and returns null for an unknown one |
| S157 | `loadWorkspace` | W | `` problems.push({ step: s, path: file, `` | `` problems.push({ step: s, path: dddDir, `` | 1 | loadWorkspace records a step file that is not valid JSON as a problem |
| S158 | `STEPS` | W | `` "define", "code", "contracts"]; `` | `` "define", "code"]; `` | 4 | ddd passes the exit code of a dispatched module through |
| S159 | `loadWorkspace` | W | `` fs.existsSync(glossaryPath) ? fs.readFileSync(glossaryPath, "utf8") : null `` | `` fs.existsSync(glossaryPath) ? fs.readFileSync(glossaryPath, "utf8") : "" `` | 1 | loadWorkspace has no glossary when the file is missing |
| S160 | `projectRoot` | W | `` .replace(/^\/+\|\/+$/g, "") `` | `` .replace(/^\/+/g, "") `` | 1 | projectRoot strips the manifest ddd_dir from the ddd dir |
| S161 | `projectRoot` | W | `` if (unix.endsWith("/" + rel)) return d.slice(0, d.length - rel.length - 1); `` | `` if (unix.endsWith("/" + rel)) return path.dirname(d); `` | 1 | projectRoot strips the manifest ddd_dir from the ddd dir |
| S162 | `resolvePath` | W | `` if (!p) return null; `` | `` if (!p) return ""; `` | 1 | resolvePath joins a relative path to the project root and keeps an absolute one |
| S163 | `resolvePath` | W | `` if (path.isAbsolute(p)) return p; `` | `` if (false) return p; `` | 1 | resolvePath joins a relative path to the project root and keeps an absolute one |
| S164 | `pathExists` | W | `` if (!p) return true; `` | `` if (!p) return false; `` | 1 | pathExists is true for an empty path and checks the resolved file |

## Tests and the faults that fail them

| Test | Faults |
|---|---|
| checkSchema: a const mismatch is reported | S87 |
| checkSchema: a false schema allows nothing | S79 |
| checkSchema: a local ref is followed | S80, S132, S133 |
| checkSchema: a missing required key is reported | S80, S96 |
| checkSchema: a pattern is searched, not anchored | S123, S124 |
| checkSchema: a pattern mismatch is reported | S123 |
| checkSchema: a ref inside a subschema resolves against the root | S80, S113, S132, S133 |
| checkSchema: a remote ref checks nothing | S134 |
| checkSchema: a schema that is not an object is ignored | S78 |
| checkSchema: a type list prints as a Python list | S80, S81 |
| checkSchema: a type mismatch stops the other checks | S80 |
| checkSchema: a value outside the enum is reported | S84 |
| checkSchema: additionalProperties as a schema checks the other keys | S80, S109 |
| checkSchema: additionalProperties false reports keys outside properties and patterns | S105, S106, S107 |
| checkSchema: additionalProperties ignores an invalid pattern | S103, S105, S108 |
| checkSchema: allOf reports each failing subschema | S88 |
| checkSchema: an empty type list checks nothing | S82 |
| checkSchema: an enum that is an object matches its keys | S84, S85 |
| checkSchema: an invalid pattern is reported | S125 |
| checkSchema: an invalid patternProperties regex is reported | S103 |
| checkSchema: an items list is not applied to the items | S78, S114 |
| checkSchema: anyOf passes when 1 alternative matches | S89 |
| checkSchema: anyOf reports when no alternative matches | S80, S90 |
| checkSchema: contains needs 1 match by default | S80, S118 |
| checkSchema: dependentRequired reports a missing partner | S97 |
| checkSchema: dependentSchemas applies when the key is present | S96, S98 |
| checkSchema: enum compares numbers with booleans the Python way | S84, S86 |
| checkSchema: exclusive bounds are reported | S128, S129 |
| checkSchema: if applies else when it does not match | S95 |
| checkSchema: if applies then when it matches | S95 |
| checkSchema: if without the branch checks nothing | S95 |
| checkSchema: inclusive bounds allow the bound | S126, S127 |
| checkSchema: items check the items after prefixItems | S80, S113 |
| checkSchema: items false allows the prefix items | S112 |
| checkSchema: items false reports the extra items | S112 |
| checkSchema: maxContains is reported | S80, S120 |
| checkSchema: maxItems is reported | S116 |
| checkSchema: maxLength is reported | S122 |
| checkSchema: maxProperties is reported | S100 |
| checkSchema: minContains 0 allows no match | S119 |
| checkSchema: minItems is reported | S115 |
| checkSchema: minLength counts code points | S121 |
| checkSchema: minProperties is reported | S99 |
| checkSchema: multipleOf 0 is ignored | S130 |
| checkSchema: multipleOf is reported with Python floats | S131 |
| checkSchema: not reports a match | S80, S94 |
| checkSchema: object keywords are skipped for an array | S110 |
| checkSchema: oneOf passes with exactly 1 match | S91 |
| checkSchema: oneOf reports 0 matches | S92, S93 |
| checkSchema: oneOf reports 2 matches | S91, S93 |
| checkSchema: patternProperties check every matching key | S80, S102 |
| checkSchema: prefixItems check items by position | S80, S111 |
| checkSchema: properties check present keys with a dotted path | S80, S101 |
| checkSchema: propertyNames check each key | S104, S122 |
| checkSchema: undefined is named NoneType | S80, S83 |
| checkSchema: uniqueItems reports the first repeat once | S117 |
| checkSchemaCore checks each array item | S135, S139 |
| checkSchemaCore checks required keys and nested properties | S135, S137, S138 |
| checkSchemaCore ignores the keywords outside its core set | S140 |
| checkSchemaCore reports a type mismatch and stops | S135 |
| checkSchemaCore reports an enum miss | S136 |
| ddd --help prints the usage on stdout and exits 0 | S1 |
| ddd -h prints the usage on stdout and exits 0 | S2 |
| ddd names the first 2 words of an unknown command and exits 2 | S3 |
| ddd passes only the arguments after the command words to a module | S6, S135, S136, S137 |
| ddd passes the exit code of a dispatched module through | S5, S6, S9, S158 |
| ddd prints the usage error of a dispatched module with exit 2 | S5 |
| ddd rejects a prefix of a command word | S3, S10 |
| ddd rejects an unknown verb of a known step | S3, S9 |
| ddd rejects the first word of a 2-word command alone | S1, S9 |
| ddd reports a command whose module file is missing and exits 2 | S4 |
| ddd with no arguments prints the usage on stderr and exits 2 | S1 |
| hasConditional finds a conditional keyword in a nested subschema | S151, S152 |
| init --bogus --help is a usage error: unrecognized arguments: --bogus | S7 |
| init --deployables 2 is a usage error: ambiguous option: --deployables could match --deployables-min, --deployables-max | S7, S16, S17 |
| init --project --title x is a usage error: argument --project: expected one argument | S7, S20 |
| init --project is a usage error: argument --project: expected one argument | S7, S19 |
| init --project shop -- --title is a usage error: unrecognized arguments: --title | S6, S7, S13, S24 |
| init --project shop --bogus is a usage error: unrecognized arguments: --bogus | S7 |
| init --project shop --mode fast is a usage error: argument --mode: invalid choice: 'fast' (choose from 'interactive', 'auto') | S7, S27 |
| init --project shop --teams 1.5 is a usage error: argument --teams: invalid int value: '1.5' | S7 |
| init --project shop --teams x is a usage error: argument --teams: invalid int value: 'x' | S7 |
| init --project shop extra is a usage error: unrecognized arguments: extra | S6, S7, S24 |
| init --title replaces the title of an existing manifest | S6, S37 |
| init -h prints the init usage and writes nothing | S11, S15, S33 |
| init accepts a unique prefix of an option | S6, S16 |
| init accepts an inline choice | S6, S44 |
| init accepts an inline value with a sign and spaces | S6, S26, S28, S47 |
| init creates a manifest with the defaults | S6, S38, S39, S44, S76 |
| init fills the missing keys of a sparse manifest | S1, S6, S34, S50, S76 |
| init ignores an understand scale target that is not an object | S6, S38, S39, S44, S76 |
| init keeps a custom title over the understand system name | S41 |
| init keeps an existing glossary | S51 |
| init keeps an explicit title over the understand system name | S6 |
| init keeps an inline value that holds an equals sign | S6, S14, S48 |
| init keeps the last value of a repeated option | S6 |
| init lets flags override the understand scale target | S6, S28, S47 |
| init prints the created file and the settings | S6, S34, S39, S44, S53 |
| init prints updated for an existing manifest | S1, S6, S34, S44, S52, S53 |
| init sets every flag on a new manifest | S6, S21, S28, S38, S43, S44, S45, S46, S47, S48, S49, S76 |
| init takes a negative number as an option value | S6, S12, S28, S45 |
| init takes the scale target and the title from an understand file | S6, S38, S39, S40, S44, S76 |
| init updates an existing manifest and keeps its other fields | S6, S21, S28, S43, S44, S49, S76 |
| init with an unreadable understand file exits 1 | S6, S8, S42 |
| init without --project on a new manifest exits 1 and writes no manifest | S1, S6, S8, S36 |
| init writes the ddd dir relative to the working directory | S6, S38, S39, S44, S76 |
| init writes the glossary seed with the title | S6 |
| loadSchema reads a bundled step schema and returns null for an unknown one | S156 |
| loadWorkspace has no glossary when the file is missing | S158, S159 |
| loadWorkspace loads each step file that exists | S158 |
| loadWorkspace records a step file that is not valid JSON as a problem | S157, S158 |
| mark  is a usage error: the following arguments are required: step | S1, S6, S7, S22 |
| mark --artifacts stops at a double dash | S6, S13, S29, S56 |
| mark --artifacts takes 1 inline value | S6, S18, S29, S56 |
| mark --artifacts takes values up to the next option | S6, S29, S56, S64 |
| mark --artifacts with no value records an empty list | S6, S29, S56 |
| mark --help prints the mark usage | S32 |
| mark --open-questions overrides the count in the step file | S6, S29, S35, S57, S62, S66, S67 |
| mark counts 0 open questions for a step file that is not an object | S6, S29, S35, S58, S66, S67, S77 |
| mark counts 0 open questions for any other value | S6, S29, S35, S58, S66, S67, S77 |
| mark counts the keys of an open questions object | S6, S29, S35, S59, S66, S67, S77 |
| mark creates a missing step entry | S6, S29, S63, S65, S76 |
| mark done records the status, open questions and artifacts | S6, S29, S60, S65, S71, S76, S77 |
| mark draft walks nested folders in sorted order | S6, S29, S61, S71, S72, S77 |
| mark finish done is a usage error: argument step: invalid choice: 'finish' (choose from 'understand', 'discover', 'decompose', 'strategize', 'connect', 'organise', 'balance', 'define', 'code', 'contracts') | S6, S7, S23 |
| mark ignores a step file that is not valid JSON | S6, S29, S35, S68, S77 |
| mark of a step with no folder records no open questions or artifacts | S6, S29, S35, S63, S67, S68, S76 |
| mark pending keeps the old artifact list | S6, S29, S35, S60, S66, S77 |
| mark prints the status, open questions and artifact count | S6, S29, S35, S60, S66, S77 |
| mark records the mode, note and explicit artifacts | S6, S29, S35, S55, S56, S60, S64, S66, S77 |
| mark skipped does not walk the step folder | S6, S29, S35, S60, S62, S66, S67, S77 |
| mark skips hidden files in the step folder | S6, S29, S61, S70, S71, S77 |
| mark takes a negative open question count | S6, S12, S28, S29, S57 |
| mark takes positionals after a double dash | S6, S13, S29 |
| mark understand done --artifacts=a b is a usage error: unrecognized arguments: b | S6, S7, S24 |
| mark understand done --note -x is a usage error: argument --note: expected one argument | S7, S11, S20 |
| mark understand done more words is a usage error: unrecognized arguments: more words | S6, S7, S25 |
| mark understand finished is a usage error: argument status: invalid choice: 'finished' (choose from 'pending', 'draft', 'done', 'skipped', 'stale') | S6, S7, S23 |
| mark understand is a usage error: the following arguments are required: status | S6, S7, S22 |
| mark with a trailing slash on --dir makes artifact paths relative to the ddd dir | S6, S69, S71, S77 |
| mark without a manifest exits 1 | S6, S8, S54 |
| pathExists is true for an empty path and checks the resolved file | S164 |
| projectRoot strips the manifest ddd_dir from the ddd dir | S160, S161 |
| pyEq treats true as 1 and compares objects by value | S86, S153, S154, S155 |
| resolvePath joins a relative path to the project root and keeps an absolute one | S162, S163 |
| resolveRef follows a chain of local refs | S142 |
| resolveRef reads a negative array index from the end | S144 |
| resolveRef reads an array index and an escaped key | S143 |
| resolveRef returns the ref itself when the target is missing | S134, S145, S146 |
| resolveRef stops after 20 hops of a cycle | S141, S142 |
| stamp --help prints the stamp usage | S6, S30 |
| stamp keeps the files it stamped before a failure | S6, S73, S74 |
| stamp rewrites the file as 2-space JSON with the new time | S6, S73, S74 |
| stamp sets produced_at on each file and prints 1 line per file | S6, S75 |
| stamp stops at the first unreadable file and exits 1 | S6, S31 |
| stamp with no files prints nothing and exits 0 | S1, S6 |
| vocabProblems reports a remote ref inside a list keyword | S149, S150 |
| vocabProblems reports an unknown keyword in a nested subschema | S147, S148 |

## Equivalent faults removed

- `if (schema === false || schema === true)` and `|| schema === null` in `checkSchema`: the line before returns for `true` and `null`, so the change cannot run. The tests for a `true` and a `null` schema could not fail under any fault, so they were deleted.
- `if (schema.items === false || schema.items === true)` in `checkSchema`: the guard `schema.items !== true` returns first. The test "items true checks nothing" was deleted for the same reason.
- `r.stdout.join(" ")` in `runMark`: `markStep` prints 1 line, so the join has no effect. Replaced by S35.

