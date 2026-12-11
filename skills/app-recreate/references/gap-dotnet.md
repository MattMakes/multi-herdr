# Managed .NET assemblies

`recreate dotnet` reads the metadata and the CIL of the managed assemblies in
the quarantine. It never loads, runs or decompiles an assembly. It reads
bytes and checks each offset and each size before it uses them.

## Design

- Input: `--task C`. The command reads the trusted `C/task.json` and
  `C/inventory.json` (`authority.check`, no retry). The inventory must pass
  `app_scan.require_shallow`. A candidate is an inventory file whose name ends
  in `.dll`, `.exe`, `.winmd` or `.netmodule`, in path order.
- Each candidate is read from `C/quarantine/src` with no link followed. Its
  bytes must have the SHA-256 of its inventory record. A changed, missing or
  linked file refuses the command.
- Record: `C/dotnet.json`, schema `dotnet`, written with `authority.record`
  under `state.transition`. Keys: `schema_version` 1, `task_id`, `created`,
  `summary` (a count for each status, and the totals of types, methods and
  P/Invoke declarations) and `assemblies`.
- Each assembly entry has `path`, `sha256`, `status`, `reason` and
  `metadata`. Only `managed` has `metadata`. Every other status has a reason
  and `metadata` null:
  - `managed`: `runtime` (the metadata version), `assembly` (name, version,
    culture, or null for a module with no Assembly row), `module`,
    `references` (assembly references), `module_refs` (native modules),
    `types` (name, base type, flags, fields, methods, properties), `pinvoke`
    (member, native module, entry name), `resources` (name, location) and
    `unknowns`.
  - `not_pe`, `not_managed`: the file is not a PE file, or a PE file with no
    CLI header.
  - `damaged`: an offset, a size, a count, a string, a list or a nesting is
    out of range.
  - `unsupported`: a metadata form that the reader does not read (the `#-`
    stream, pointer tables, a table number above 0x2C).
  - `over_limit`: the file is over the byte limit, or a table is over the row
    limit.
  - `unread`: the inventory has no digest (the file is over the read cap of
    acquire).
  - `skipped`: the candidate is over the count limit.
- A method with a body gets `cil`: `bytes` (the code size), `calls` (each
  `call`, `callvirt`, `newobj`, `jmp`, `ldftn` and `ldvirtftn` target, as owner
  and name), `more_calls` and `unresolved` (tokens that do not resolve). A
  body that does not decode gets `calls` null and a reason in `unknown`.
  `bytes` is null when the body header itself is out of range.
- Exit codes: 0 the record is written. 1 internal error: the record fails its
  schema, nothing is written. 2 refused: not a task, no trusted inventory, a
  changed record, a changed or linked quarantine file, a deep JSON input.
- Nothing of the record crosses the wall. It stays on C, like `graph.json`.

## Use

The controller runs it after `acquire`, when the inventory lists a `.dll`,
`.exe`, `.winmd` or `.netmodule` file. It writes no capability and changes
no gate. A role reads `C/dotnet.json` as contaminated material.

```
python3 -I <skill folder>/scripts/recreate.py dotnet --task <C>
```

stdout is a summary with `artifact` and the counts. `--json` prints the whole
record. stderr has 1 line, for example:

```
recreate dotnet: 3 candidates, 1 managed, 3 types, 4 methods, 1 P/Invoke declarations
```

A managed method entry, for example:

```
{"name": "Total", "flags": [], "cil": {"bytes": 52, "unresolved": 1,
 "calls": [{"owner": "System.Console", "name": "WriteLine"}],
 "more_calls": 0, "unknown": null}}
```

An `owner` of null is a generic instance (`TypeSpec`) that the reader does not
decode. `unresolved` counts call tokens whose row does not exist.

## Limits

| Limit | Value | Over the limit |
| --- | --- | --- |
| Candidates in 1 run | 256 | `skipped` |
| Bytes of 1 assembly | 64 MiB | `over_limit` |
| Rows of 1 table | 100000 | `over_limit` |
| Sections | 96 | `damaged` |
| Metadata streams | 8 | `damaged` |
| Bytes of 1 name | 1024 | `damaged` |
| Type nesting | 16 levels | `damaged` |
| Distinct calls of 1 method | 512 | counted in `more_calls` |

## Not done

- No decompile. The reader lists only the call targets of a body: no other
  instructions, no locals, no exception clauses. A decompile is a large
  separate tool, and the task asks for the call surface only.
- No signature decode: no parameter, return, field or property types, and a
  generic instance owner is null. The blob grammar is a separate parser.
- No custom attributes, so no compiled views, routes, serializer hints or
  feature flags. Their values need the signature decode first.
- No resource bodies: embedded schemas and views stay unread. Each resource
  format (`.resources`, XAML, JSON) needs its own bounded reader.
- No `#-` stream, no pointer tables and no edit-and-continue metadata. These
  forms are rare in a shipped assembly. The entry says `unsupported`.
- No ReadyToRun native code, no mixed-mode native code and no strong-name
  check. Native code is out of a static metadata reader's scope.
- No application graph across assemblies. The record lists the references of
  each assembly. A join of the records is a later step.
- The reader is tested on fixtures that the tests build. No real assembly is
  in the tests, so a compiler form that the fixtures do not cover is unproven.
