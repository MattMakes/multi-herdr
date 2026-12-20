# Apple bundle reader

`recreate apple-bundle` reads the Apple app bundles of an acquired task
without running them. It reads bytes only: no tool of the platform, no
program of the outside app, no network.

## Design

Inputs:

- `C/task.json` and `C/inventory.json`, each through its record in A.
- Each `.app` folder and each `.ipa` file of the inventory in
  `C/quarantine/src`. A bundle is the outermost folder whose name ends in
  `.app`. An `.ipa` holds 1 bundle for each `Payload/<name>.app/` folder.
- `--bundle PATH` (repeat it) picks bundles by their quarantine path. The
  default is every bundle, at most 16.

Each quarantine file is read through its inventory record. Bytes that differ
from the recorded SHA-256 refuse the command. A file with no SHA-256 (over
the read limit of `acquire`) is not read, and the record names it as unknown.

The record is `C/apple-bundle.json` (schema `apple-bundle`), recorded in A.
It has `task_id`, `bundles` and `summary`. Each bundle has:

| Key | Content |
| --- | --- |
| `path`, `source`, `layout`, `status` | the place, `folder` or `ipa`, `ios`, `macos` or `unknown`, `read` or `unread` |
| `info` | the main keys of `Info.plist` and the list of all its top-level keys |
| `url_schemes`, `document_types` | from `CFBundleURLTypes` and `CFBundleDocumentTypes` |
| `entitlements` | each `.entitlements` and `.xcent` file that is a property list |
| `strings` | each `<language>.lproj/<table>.strings` or `.stringsdict` table |
| `interface_files`, `asset_catalogs` | names and sizes; compiled files are not read |
| `frameworks`, `plugins` | each embedded framework, library and plug-in |
| `executable` | the Mach-O slices: linked libraries, Objective-C class and selector names |
| `resources` | file count and bytes for each file suffix |
| `graph` | nodes and `contains` and `links` edges of the application |
| `unknowns` | each fact that the reader could not determine |

Exit codes: 0 written, 1 internal error (the record fails its schema), 2
caller mistake or refusal (no bundle, an unknown `--bundle`, a changed
quarantine file, a missing or changed trusted file), 3 an `.ipa` that breaks
an archive rule (`ACQ-01` unsafe entry, `ACQ-04` over a cap). A refusal
writes no record.

Limits: 16 bundles, 4 MiB for each property list, 512 MiB for each
executable, 16 slices, 4096 load commands, 4 MiB of load commands, 32 MiB for
each Objective-C name section, 100000 names of each kind, 1024 characters for
each name, 10000 entries for each strings table, 4096 characters for each
value. An `.ipa` gets the archive caps of `acquire`. A value over a limit is
counted in `omitted` or named in `unknowns`. It is never cut and kept.

Not done: see the list at the end.

## Use

Run it after `acquire`, at any phase. It changes no other record, so `graph`,
`triage` and GATE 1 do not depend on it. Run it again after a new `acquire`.

```
recreate acquire ~/inbox/shop-build
recreate apple-bundle --task <C> [--bundle Shop.app] [--json]
```

stdout is `{"artifact", "bundles", "read", "unread", "unknowns"}`. `--json`
prints the whole record. stderr has 1 summary line.

To read an `.ipa`, put it in a folder and acquire the folder, or rename it to
`.zip` and acquire the archive. An acquired `.zip` gives a `Payload/<name>.app`
folder that the reader reads as a folder bundle. An `.ipa` file is read in
place only when the inventory holds its SHA-256: a file over the read limit of
`acquire` (16 MiB by default) needs `acquire --max-read-bytes N`.

Paths in a bundle record are relative to the bundle. The path of a bundle in
an `.ipa` is `<ipa path>!Payload/<name>.app`. The graph has the node ids
`bundle`, `executable:<path>`, `framework:<path>`, `plugin:<path>` and
`library:<install name>`. An install name that starts with `@` links to an
embedded framework or library of the same name. Other install names are
system or outside libraries.

The record is contaminated material. It holds names, strings and identifiers
of the outside app. It stays on C, and no field of it goes into a draft or a
brief of a clean role.

## Example

A `Shop.app` with a text `en.lproj/Localizable.strings` gives this table:

```
{"path": "en.lproj/Localizable.strings", "language": "en", "table": "Localizable",
 "format": "text", "entries": {"checkout.title": "Pay now"}, "omitted": 0}
```

and a main executable that links `@rpath/Basket.framework/Basket` gives the
edge `{"from": "executable:Shop", "to": "framework:Frameworks/Basket.framework",
"kind": "links"}`.

## Not done

- Swift types: the Swift metadata sections hold mangled names and relative
  pointers. A plain-string read gives no reliable type name. Each record says
  so in `unknowns`.
- Content of compiled interface files (`.nib`, `.storyboardc`): the archive
  format is not documented. They are listed with their sizes only.
- Members of a compiled asset catalog (`Assets.car`): the format needs a
  third-party tool. It is listed as found, with `members` null.
- Entitlements inside the code signature and the provisioning profile
  (`embedded.mobileprovision`): the reader reads no signature blob and no
  CMS envelope. Only `.entitlements` and `.xcent` property lists are read.
- Executables of frameworks and plug-ins: only the main executable is read,
  as the scope says.
- Nested apps (for example `Watch/<name>.app`) are not read as bundles of
  their own. Their files count in `resources`.
- Text strings tables with unquoted keys, and the `.loctable` format: such a
  table is named in `unknowns`.
- Objective-C 1 sections (`__OBJC` segment) and names that are not plain
  ASCII: not read, counted in `omitted`.
- The executable code itself: no disassembly, no call graph. The reader never
  runs the app.
