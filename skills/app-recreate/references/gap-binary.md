# Native binaries: `recreate binary`

## Design

- Input: `--task C`. The command reads `C/inventory.json` through
  `authority.check` and `app_scan.require_shallow`. It opens each inventory
  file that has a SHA-256, under `C/quarantine/src`, without following a link,
  and reads its first 4096 bytes. A file with a native magic is a binary: ELF,
  Mach-O (32 or 64 bit, either byte order), Mach-O fat (`cafebabe` with 1 to
  20 slices, or `cafebabf`), or PE (`MZ` and a `PE\0\0` header inside the
  first 4096 bytes).
- A binary is read in full, and its SHA-256 must equal the inventory. Else the
  command refuses and writes nothing.
- Output: `C/binary.json` (schema `binary`), written with `authority.record`
  under the transition lock. Fields: `schema_version`, `task_id`, `summary`,
  `binaries`, `surface`, `unknowns`. Each binary has `path`, `sha256`,
  `bytes`, `format`, `slices`, `strings` and `problems`. Each slice has
  `arch`, `machine`, `bits`, `endian`, `kind`, `sections`, `segments`,
  `symbols`, `libraries`, `imports`, `exports`, `notes` and `problems`.
  `surface` holds the unique exports, the linked libraries, and 2 hint lists
  from the strings: option flags (`-x`, `--name`) and usage lines
  (`usage: ...`).
- A part that the reader cannot read is `null`, with a line in `problems` of
  the slice. A header that cannot be read gives no slice and a line in
  `problems` of the binary. An architecture or a kind that the reader does
  not know is `unknown` or `other`, with the raw number in `machine`. The
  reader never guesses a value.
- Every offset and size from the file is checked against the length of the
  file or of the fat slice before the read.
- stdout: a summary with the path of the record. `--json` prints the whole
  record. stderr: 1 line.
- Exit 0 done, 1 internal error (the record fails its schema), 2 refused or
  caller mistake (no task, no inventory, a changed or unrecorded inventory,
  a binary that differs from the inventory or that cannot be opened).
- The record stays on C. No field of it crosses to D or K.

## Use

The controller runs it after `acquire` and before `triage`, when the
inventory holds compiled programs or libraries. It can run again at any time;
each run replaces the record:

```
recreate binary --task <C>
recreate binary --task <C> --json
```

Example: a task that holds 1 shared library prints

```
{
  "artifact": "<C>/binary.json",
  "binaries": 1,
  "exports": 2,
  "libraries": 1,
  "slices": 1,
  "strings": 14,
  "unread": 0,
  "with_problems": 0
}
```

and `recreate binary: 1 binaries, 1 slices, 0 with problems, 0 unread` on
stderr. In `binary.json`, the slice of that library lists its sections, its
`libraries` (`DT_NEEDED`), its `imports` and its `exports`. An analyst reads
`surface` to find feature candidates: each export, each linked library and
each option flag is a lead to a behavior, not a behavior.

A binary in a task is evidence only. The command does not change the
capability list. Each binary file stays in the inventory and in the GATE 1
packet as the other files do.

## Limits

| Limit | Value |
| --- | --- |
| Binaries in 1 task | 200 (the rest are counted in `unread` and named in `unknowns`) |
| Bytes of 1 binary | 64 MiB (a larger binary is an unknown) |
| Slices of 1 fat file | 20 |
| Sections and segments of 1 slice | 1024 each |
| Load commands of 1 Mach-O slice | 4096 |
| Symbol, dynamic, import and export entries read in 1 table | 200000 |
| Functions, libraries, imports, exports kept in 1 slice | 5000 each (a problem line names the cut) |
| Name length | 512 bytes (a longer name is cut, and a problem line counts the cuts) |
| Strings of 1 binary | 2000 unique runs of 6 or more printable ASCII bytes, each cut to 200 |
| Surface lists | 5000 names each, with `truncated` |
| Inventory files without a SHA-256 | not opened; 1 line in `unknowns` |

## Not done

- No pseudocode, no disassembly, no call graph, no cross-references, no
  function boundaries of stripped code. These need a decompiler. The rules of
  `app-recreate` forbid a third-party engine, and an own decompiler is out of
  the scope of this command. `unknowns` always holds this line.
- No code of the binary runs, and the OS does not load it.
- Names are raw. C++, Rust and Swift names are not demangled.
- ELF without a section header table: the reader does not rebuild the
  dynamic table from the program headers. `symbols`, `libraries`, `imports`
  and `exports` are `null`, with a problem line.
- ELF imports carry no library: the dynamic symbol table does not bind a
  symbol to a library. Symbol versions are not read. `library` is `null`.
- ELF type 3 is `shared-object`: a library and a position-independent
  executable have the same type, and the reader does not choose.
- Mach-O: the export trie (`LC_DYLD_INFO`, `LC_DYLD_EXPORTS_TRIE`), chained
  fixups and code signatures are not read. Exports come from the symbol table
  only, so a stripped binary shows fewer exports.
- PE: the COFF symbol table, delay imports, resources (also the version
  resource), the debug directory and .NET metadata are not read. `symbols` is
  `null` and `segments` is empty for PE. An export that forwards to another
  library has the kind `unknown`.
- Strings: only ASCII runs. UTF-16 and other encodings are not read. A flag
  or a usage line is a hint from a string, not a proven command.
- Static archives (`.a`, `.lib`), WebAssembly, Java class files and other
  formats are not read. A Java class file shares the `cafebabe` magic: a
  slice count over 20 tells it apart.
- A DOS program with `MZ` and no PE header, and a PE whose header starts after
  the first 4096 bytes, are not read.
