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
- Each assembly entry has `path`, `sha256` and `status`:
  - `managed`: the reader gives the metadata version, `assembly` (name,
    version, culture, or null for a module with no Assembly row), `module`,
    `references` (assembly references), `module_refs` (native modules),
    `types` (name, base type, flags, fields, methods, properties), `pinvoke`
    (member, native module, entry name), `resources` (name, location) and
    `unknowns`.
  - `not_pe`, `not_managed`: the file is not a PE file, or a PE file with no
    CLI header.
  - `damaged`: an offset, a size, a count, a string or a list is out of
    range. The entry holds the reason and no metadata.
  - `unsupported`: a metadata form that the reader does not read (the `#-`
    stream, pointer tables, a table number above 0x2C).
  - `unread`: the inventory has no digest (over the read cap of acquire), or
    the file is over the byte limit of this command.
  - `skipped`: the candidate is over the count limit.
- A method with a body gets `cil`: `bytes` (the code size), `calls` (each
  `call`, `callvirt`, `newobj`, `jmp`, `ldftn` and `ldvirtftn` target, as owner
  and name) and `unresolved` (tokens that do not resolve). A body that does
  not decode gets `bytes` null or `calls` null and a reason in `unknown`.
- Exit codes: 0 the record is written. 1 internal error: the record fails its
  schema, nothing is written. 2 refused: no trusted inventory, a changed
  record, a changed quarantine file, a deep JSON input.
- Limits: 256 candidates, 64 MiB for each assembly, 96 sections, 8 streams,
  1024 bytes for each name, 100000 rows in each table, 512 distinct calls for
  each method (the rest is counted in `more_calls`), 16 levels of type
  nesting.
- Nothing of the record crosses the wall. It stays on C, like `graph.json`.

## Not done

- No decompile: no instructions other than the calls, no locals, no
  exception clauses.
- No signature decode: no parameter types, return types, field types or
  property types. Generic instance owners (`TypeSpec`) are a null owner.
- No custom attributes, so no compiled views, routes or serializer hints.
- No resource bodies: embedded schemas and views stay unread.
- No ReadyToRun native code, no mixed-mode native code, no strong-name check.
