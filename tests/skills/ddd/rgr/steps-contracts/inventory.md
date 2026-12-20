# Contracts use cases

Line numbers refer to the code before this refactor. For library calls, the output column gives the return value or exception. Exit codes apply to the CLI verbs.

| Command or function | Caller | Inputs | Output and exit codes | Decision | Critical |
|---|---|---|---|---|---|
| `ddd contracts check [ddd_dir] [--strict] [--json]` / `check.main` | CLI and review | Workspace and flags | Diagnostics as text or JSON. 0 pass, 1 gate failure, 2 usage or workspace error | check.mjs:336, lib.mjs:425 | yes |
| `cmdCheck` | check.main | Flags, directory, print callback | Required entries, metadata, payloads, examples and render marker checked. 0 or 1, IoError if connect is absent | check.mjs:98,321 | yes |
| `ddd contracts prefill [ddd_dir] [--mode MODE] [--depth DEPTH] [--no-schema-refresh]` / `prefill.main` | CLI | Workspace and flags | Draft and companion files, write summary. 0 success, 2 usage or workspace error | prefill.mjs:310, lib.mjs:425 | yes |
| `cmdPrefill` | prefill.main | Flags, directory, print callback | Writes contract JSON, schema skeletons and example stubs. 0 or IoError on missing input or invalid JSON | prefill.mjs:121 | yes |
| `ddd contracts render [ddd_dir]` / `render.main` | CLI | Workspace and arguments | Markdown and write summary. 0 success, 2 usage or workspace error | render.mjs:262, lib.mjs:425 | yes |
| `cmdRender` | render.main | Options, directory, print callback | Replaces contracts.md and its marker. 0 or IoError for missing or invalid contracts JSON | render.mjs:121 | yes |
| `isFilled` | mergeEntry | Field value | Boolean indicating whether to retain the authored value | prefill.mjs:20 | yes |
| `mergeEntry` | cmdPrefill | Existing and drafted entries | Updates the existing entry in place, including provenance and alternate channels | prefill.mjs:27 | yes |
| `resolvePath` | cmdCheck, entryBody | Path, workspace and manifest | Resolved reference or null | lib.mjs:7, ../../lib/workspace.mjs | yes |
| `projectRoot` | Re-export | Workspace and manifest | Project root path | lib.mjs:7, ../../lib/workspace.mjs | no |
| `pyDumps` | check, prefill, render, saveJson, entriesHash | Value and formatting options | Python-compatible JSON text | lib.mjs:7, ../../lib/jsonschema.mjs | yes |
| `pyRepr` | cmdCheck | Value | Python-style representation | lib.mjs:7, ../../lib/jsonschema.mjs | no |
| `pyStr` | check, prefill, render and lib helpers | Value | Python-style string | lib.mjs:7, ../../lib/jsonschema.mjs | no |
| `isDict` | check, prefill, render and lib helpers | Value | True for a non-null, non-array object | lib.mjs:26 | yes |
| `has` | check, prefill, render and lib helpers | Object, key | Own-property membership | lib.mjs:27 | yes |
| `get` | check, prefill, render and lib helpers | Object, key, optional fallback | Own value or fallback | lib.mjs:28 | yes |
| `truthy` | check, prefill, render and lib helpers | Value | Python-like truth test | lib.mjs:29 | yes |
| `or` | check, prefill, render and lib helpers | Value and fallback | Value when truthy, fallback otherwise | lib.mjs:35 | yes |
| `strip` | check, prefill and lib helpers | Value | Trimmed string | lib.mjs:36 | yes |
| `isKebab` | cmdCheck | Entry ID string | Slug validity | lib.mjs:37 | no |
| `asList` | check, prefill, render and lib helpers | Value | Array or empty array | lib.mjs:38 | yes |
| `asDict` | check, prefill, render and lib helpers | Value | Object or empty object | lib.mjs:39 | yes |
| `pyIn` | cmdCheck | Value and enum | Membership boolean | lib.mjs:40 | yes |
| `cmpStr` | sorted, sortedEntries | Two values | Sort comparison | lib.mjs:43 | no |
| `sorted` | cmdCheck, cmdRender | Iterable | Sorted array | lib.mjs:44 | yes |
| `uniq` | draftEntry, crossParty, chooseVia | Iterable | Unique items in insertion order | lib.mjs:45 | yes |
| `ljust` | cmdPrefill | String, width | Padded summary text | lib.mjs:46 | no |
| `Report` | cmdCheck | Diagnostic text | Ordered errors, warnings and notes | lib.mjs:51 | yes |
| `IoError` | Contract operations and runVerb | Message, optional code | Exception with exit code, default 2 | lib.mjs:58 | yes |
| `loadJson` | check, prefill, render and lib helpers | File path | Parsed JSON or read/parse exception | lib.mjs:64 | yes |
| `loadJsonOrNull` | prefill, render, loadWorkspace | File path | Parsed JSON or null on failure | lib.mjs:67 | yes |
| `saveJson` | cmdPrefill | File path, data | Writes JSON and trailing newline, or throws | lib.mjs:70 | yes |
| `readText` | cmdCheck, verifySchemaFile, verifyExampleFile, loadWorkspace | File path | UTF-8 text or null | lib.mjs:73 | yes |
| `exists` | check, prefill, render and lib helpers | File path | Existence boolean | lib.mjs:76 | yes |
| `ids` | cmdCheck, partySets, findRelationship | List, optional key | Present non-null values | lib.mjs:78 | yes |
| `slug` | cmdCheck, cmdRender, glossaryAnchor | Text | Lowercase anchor slug | lib.mjs:82 | no |
| `titlecase` | prefill, render | Message ID | Title from the ID | lib.mjs:86 | no |
| `entriesHash` | cmdCheck, cmdRender | Raw entries and optional plain words | 16-character SHA-256 prefix | lib.mjs:90 | yes |
| `payloadName` | cmdPrefill | Payload notation | Leading identifier, trimmed fallback or null | lib.mjs:95 | yes |
| `propertyNames` | cmdPrefill | Schema, optional accumulator | Set of nested property names | lib.mjs:102 | yes |
| `loadWorkspace` | cmdCheck, cmdPrefill, cmdRender | Workspace directory | Parsed step files and glossary text, or IoError on invalid step JSON | lib.mjs:115 | yes |
| `relPrefix` | cmdPrefill, cmdRender | Workspace and directory | Relative artifact path prefix | lib.mjs:133 | yes |
| `partySets` | cmdCheck, cmdPrefill, cmdRender, crossParty | Workspace | Context IDs and names, external and actor sets | lib.mjs:139 | yes |
| `placement` | crossParty | Workspace | Map from context IDs to deployable sets | lib.mjs:160 | yes |
| `crossParty` | cmdCheck, cmdPrefill, cmdRender | Workspace | Maps for cross-party and in-process messages with flow metadata | lib.mjs:173 | yes |
| `sortedEntries` | cmdCheck, cmdPrefill, cmdRender | Map | Entries sorted by key | lib.mjs:250 | no |
| `chooseVia` | draftEntry | Flow and channel metadata | Primary transport and alternate channels | lib.mjs:252 | yes |
| `channelNames` | cmdPrefill, cmdRender | Alternate channels | Comma-separated transport names | lib.mjs:273 | no |
| `channelLines` | routeLine | Alternate channels | Formatted transport, delivery and sync details | lib.mjs:277 | no |
| `discoverLookup` | draftEntry, cmdPrefill | Workspace, message ID | First event or command match, or null | lib.mjs:290 | yes |
| `findRelationship` | draftEntry | Workspace, producer, consumers | First matching relationship ID or null | lib.mjs:298 | yes |
| `canvasRelationship` | draftEntry, wrapperPattern | Workspace, context, collaborator | Canvas relationship or null | lib.mjs:311 | yes |
| `decomposePattern` | wrapperPattern | Workspace and two party IDs | Relationship pattern or null | lib.mjs:323 | yes |
| `alias` | firstPattern | Pattern | Canonical alias or original value | lib.mjs:330 | yes |
| `firstPattern` | draftEntry, wrapperPattern | Candidate patterns | First recognized pattern or null | lib.mjs:332 | yes |
| `wrapperPattern` | draftEntry | Workspace, context, external party | Canvas or decompose pattern, with conformist fallback | lib.mjs:337 | yes |
| `teamsOwning` | draftEntry | Workspace, contexts | Unique team IDs in declaration order | lib.mjs:342 | yes |
| `glossaryHeadings` | cmdCheck, glossaryAnchor | Glossary text | ATX heading texts | lib.mjs:352 | no |
| `glossaryAnchor` | draftEntry | Workspace, relative prefix, domain and names | Context anchor, glossary path or null | lib.mjs:358 | no |
| `plainWordsBlock` | cmdRender | Contract document | Markdown explanation lines, or empty array | lib.mjs:366 | no |
| `UsageError` | parseArgs, runVerb | Diagnostic text | Argument exception mapped to exit 2 | lib.mjs:379 | yes |
| `parseArgs` | runVerb | Argument tokens and option definitions | Defaults and parsed flags or UsageError | lib.mjs:381 | yes |
| `runVerb` | check.main, prefill.main, render.main | Arguments, command context, verb, options, usage and body | Writes stdout/stderr and resolves to body exit code, 0 for help, 2 for usage or missing directory. IoError supplies its own code | lib.mjs:425 | yes |

## Bugs found

- No confirmed defects. The characterization tests pin the Unplaced contracts fallback for an unknown producer and domain.
