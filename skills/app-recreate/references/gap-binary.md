# Native binaries: `recreate binary`

## Design

- Input: `--task C`. The command reads `C/inventory.json` through
  `authority.check` and `app_scan.require_shallow`. It opens each inventory
  file that has a SHA-256, under `C/quarantine/src`, without following a link.
  It reads the first 8 bytes. A file with a native magic is a binary: ELF,
  Mach-O (32 or 64 bit, either byte order), Mach-O fat (`cafebabe` with 1 to
  20 slices, or `cafebabf`), or PE (`MZ` and a `PE\0\0` header).
- A binary is read in full and its SHA-256 must equal the inventory. Else the
  command refuses and writes nothing.
- Output: `C/binary.json` (schema `binary`), written with `authority.record`.
  Fields: `schema_version`, `task_id`, `summary`, `binaries`, `surface`,
  `unknowns`. Each binary has `path`, `sha256`, `bytes`, `format`, `slices`,
  `strings` and `problems`. Each slice has `arch`, `machine`, `bits`,
  `endian`, `kind`, `sections`, `segments`, `symbols`, `libraries`,
  `imports`, `exports`, `notes` and `problems`. `surface` holds the unique
  exports, the linked libraries, and 2 hint lists from the strings: option
  flags (`-x`, `--name`) and usage lines (`usage: ...`).
- A part that the reader cannot read is `null`, with a line in `problems`
  of the slice. A header that cannot be read gives no slice and a line in
  `problems` of the binary. The reader never guesses a value.
- Every offset and size from the file is checked against the length of the
  file or of the slice before the read.
- stdout: a summary. `--json` prints the whole record. stderr: 1 line.
- Exit 0 done, 1 internal error (the record fails its schema), 2 refused or
  caller mistake (no task, no inventory, a changed or unrecorded inventory,
  a binary whose bytes differ from the inventory).

## Limits

| Limit | Value |
| --- | --- |
| Binaries in 1 task | 200 (the rest are unknowns) |
| Bytes of 1 binary | 64 MiB (a larger binary is an unknown) |
| Slices of 1 fat file | 20 |
| Sections, segments, load commands of 1 slice | 1024 each, 4096 load commands |
| Symbol entries read in 1 slice | 200000 |
| Function names kept in 1 slice | 5000 |
| Imports, exports kept in 1 slice | 5000 each |
| Name length | 512 bytes (a longer name is cut and marked) |
| Strings of 1 binary | 2000 unique runs of 6 to 200 printable ASCII bytes |
| Surface lists | 5000 names each |

## Not done

- No pseudocode, no disassembly, no call graph, no cross-references. These
  need a decompiler. The rules forbid a third-party engine, and an own
  decompiler is out of the scope of this command.
- No code of the binary runs, and the OS does not load it.
- ELF without a section header table: the reader does not rebuild the
  dynamic table from the program headers. `symbols`, `libraries`, `imports`
  and `exports` are `null`.
- ELF imports carry no library: the dynamic symbol table does not bind a
  symbol to a library. Symbol versions are not read. `library` is `null`.
- Mach-O: the export trie (`LC_DYLD_INFO`, `LC_DYLD_EXPORTS_TRIE`) and the
  chained fixups are not read. Exports come from the symbol table only, so a
  stripped binary shows fewer exports. Code signatures are not read.
- PE: the COFF symbol table, delay imports, resources (also the version
  resource), the debug directory and .NET metadata are not read. `symbols`
  is `null` for PE.
- Strings: only ASCII runs. UTF-16 and other encodings are not read.
- Static archives (`.a`, `.lib`), WebAssembly, Java class files and other
  formats are not read. A Java class file shares the `cafebabe` magic; the
  slice count test (1 to 20) tells them apart.
