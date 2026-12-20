# Android packages

## Design

`recreate apk --task C [--json]` reads each Android package (APK) of the
task statically. It runs no code of the package and uses no outside tool.

Inputs:

- `C/task.json` and `C/inventory.json`, read through `authority.check`.
- Each inventory file whose path ends in `.apk` (any case), read from
  `C/quarantine/src` with no link followed. Its SHA-256 must be the one of
  the inventory, or the command refuses.

Record: `C/apk.json` (schema `apk`), written with `authority.record` under
the transition lock. It is contaminated material and never crosses to D or K.
Fields: `schema_version` 1, `task_id`, `summary`, `limits` and `packages`.
Each package has `path`, `sha256`, `bytes`, `status` (`read` or `refused`),
`reason`, `entries`, `manifest`, `dex`, `classes`, `references`,
`resources`, `signing`, `flutter` and `unknowns`.

Exit codes: 0 every package was read, 3 the record is written and at least 1
package is `refused`, 2 caller mistake or a refused input (no task, no APK
in the inventory, a changed quarantine file or a changed trusted record),
1 internal error (the record fails its schema, nothing is written).

Limits (a package over a limit is `refused`, a section over a limit is cut
and has an unknown):

| Limit | Value |
| --- | --- |
| APK files in 1 task | 32 |
| bytes of 1 APK | 1 GiB |
| zip entries of 1 APK | 65536 |
| decoded bytes of 1 entry that the reader opens | 64 MiB |
| decoded bytes that the reader opens in 1 APK | 512 MiB |
| DEX files of 1 APK | 64 |
| classes of 1 APK | 100000 |
| methods of 1 APK | 300000 |
| class references of 1 APK | 300000 |
| XML elements of the manifest, and their depth | 20000, 64 |
| resource files listed | 20000 |

A package is `refused` when it is not a zip, has an encrypted entry, uses a
compression method other than stored or deflated, or is over a limit of the
archive. A damaged manifest, DEX file, resource table or signature block
gives `null` or a cut list for that section and an unknown that names it.

Not done (see the list at the end).

## Use

The controller runs `recreate apk --task C` after `acquire`, when the
inventory holds a `.apk` file. To read an APK, acquire a folder or an archive
that holds it. A single `.apk` path is not an acquire source. The default
`--max-file-bytes` of `acquire` is 10 MiB: raise it for a larger package.

stdout is a summary. `--json` prints the whole record. stderr has 1 line:
`recreate apk: <n> packages, <n> classes, <n> methods, <n> references`.

Example:

```
python3 -I scripts/recreate.py acquire ~/inbox/shop-app --max-file-bytes 104857600
python3 -I scripts/recreate.py apk --task <task_dir>
```

What each section gives:

- `manifest`: the package name, version code and name, minimum and target
  SDK, the permissions it uses and declares, and each activity, activity
  alias, service, receiver and provider with its `exported` value and its
  intent filters (actions, categories, data attributes). Names stay as the
  manifest writes them: a relative name such as `.Main` is not expanded.
- `dex`: 1 row for each `classes*.dex` entry: version, counts and status.
- `classes`: each class that a DEX file defines, its super class,
  interfaces, access flags and methods (name, descriptor, access flags, code
  size). Type names are DEX descriptors such as `Lcom/shop/Cart;`.
- `references`: 1 row for each pair of classes where a method of `from`
  invokes a method of `to`, with the count of invoke instructions.
  `to_defined` is true when a DEX file of the package defines `to`.
- `resources`: whether `resources.arsc` exists, its packages and their
  resource types with the entry count of each, and the files under `res/`
  and `assets/` with their sizes.
- `signing`: the signature schemes found (`v1`, `v2`, `v3`, `v3.1`) and the
  SHA-256 of each certificate as stored. The reader does not verify a
  signature.
- `flutter`: `detected` and the evidence entries: `libflutter.so`,
  `libapp.so` and `assets/flutter_assets/`.

## Not done

- Decompiled method bodies: out of this task. The reader gives method
  references only.
- Signature verification: the reader records certificate digests as stored.
  It does not prove that a signature is valid or that the digests match the
  entries.
- Resource values and entry names of `resources.arsc`: the reader gives the
  types and their entry counts only.
- Expansion of relative component names and resolution of attribute names
  that the manifest gives only as a resource id: the reader records them as
  unknowns, not as guesses.
- Fields of a class, annotations and debug information of DEX files.
- DEX files that are not at the root of the archive (for example in
  `assets/`), split APKs in a bundle (`.apks`, `.xapk`, `.aab`) and OAT or
  VDEX files.
- Big-endian DEX files: refused as a damaged DEX file.
- Native libraries other than the Flutter files: not analyzed.
