# Nested packages: unpack

## Design

`recreate unpack --task C [--extract] [--max-depth N] [--max-total-bytes N]
[--max-files N]` lists the packages inside the quarantine, and the packages
inside those packages, with a SHA-256 for each member. It reads files only.
It runs no code of the outside app and uses no network.

Inputs:

- `C/inventory.json`, read through `authority.check`. The command takes each
  inventory file whose name has a package suffix. A file that differs from
  its inventory SHA-256 refuses the run (exit 2).
- The bytes of those files in `C/quarantine/src/`.

Record: `C/unpack.json` (schema `unpack`), recorded in A with
`authority.record`. It holds `schema_version`, `task_id`, `max_depth`,
`containers`, `members`, `summary` and `unknowns`.

- A container has `id` (`n0001`, ...), `parent` (an id or null), `path` (in
  the quarantine, or in its parent), `kind`, `depth`, `bytes`, `sha256`,
  `status`, `rule`, `reason`, `folder` and `manifest`.
- `kind`: `zip` (zip, jar, war, apk, ipa, vsix, nupkg, whl), `tar` (tar,
  tar.gz, tgz, tar.bz2, tar.xz), `gzip` (a single `.gz` stream), `asar`, or
  `image` (dmg, iso, img, pkg, mpkg, msi, exe, deb, rpm, appimage, snap, 7z,
  rar, xar, cab).
- `status`: `read`, `refused` (a check refused it; `rule` is `ACQ-01` or
  `ACQ-04`), `not-read` (an `image`, or a file with no inventory digest), or
  `depth-limit` (deeper than `--max-depth`).
- A member has `container`, `path`, `bytes`, `sha256` and `kind` (a container
  kind or `file`). An `asar` member that is stored outside the archive has
  `kind` `unpacked` and `sha256` null.
- `manifest` compares the digests that a package declares with the digests of
  its members: the `RECORD` file of a wheel and the `integrity` of an `asar`
  entry. A contradiction is listed, and the run continues.

With `--extract`, the members of each `read` container stay in
`C/quarantine/unpack/<id>/`, read-only, and `folder` names that folder.
Without it, `folder` is null. Each run deletes `C/quarantine/unpack/` first.

Exit codes: 0 the record is written and no container was refused; 3 the
record is written and 1 or more containers were refused; 2 a caller mistake,
an untrusted input or a changed quarantine; 1 an internal error.

Limits:

- zip and tar go through `acquire_app.extract_archive`: path traversal,
  links, special files, entry count, file size, total size, compression
  ratio and encrypted entries refuse the container.
- `gzip` and `asar` have the same rules in this command.
- The total size and the file count are 1 budget for the whole run. The
  defaults are those of `acquire`. `--max-depth` is 1 to 8, default 3.
- An `asar` header is at most 16 MiB and passes `app_scan.parse_json`.

Not done: see the list at the end of this file.

## Use

The controller runs `unpack` after `acquire`, before `capabilities`, when the
acquire output or the inventory lists a package file. Run it again after a
new `acquire`. The controller reads only the summary on stdout: counts and
the record path. It never opens `C/quarantine/unpack/`, which is a part of
the quarantine.

```
recreate unpack --task C --extract
{"artifact": "C/unpack.json", "containers": 3, "read": 2, "refused": 1, ...}
```

The analyst and the auditor read `C/unpack.json` through their brief. The
auditor reads the members in `C/quarantine/unpack/<id>/` as it reads
`C/quarantine/src/`. A `refused` container and a digest contradiction are
findings for the auditor and for the GATE 1 packet. A `not-read` image is an
unknown of the coverage.

A reader that trusts the record reads it with `authority.check` or
`authority.trusted`. A change of the file after the run refuses it.

## Not done

- Disk images and installers (dmg, iso, pkg, msi, exe, deb, rpm, 7z, rar and
  others) are listed and not read. They need a third-party tool, and the
  skill uses the Python standard library only.
- Single `.bz2` and `.xz` streams, `ar` archives and zip-based forms with
  other suffixes (`aar`, `ear`, `xpi`, `msix`) are plain files here. Each new
  form needs its own limits and tests.
- The signature files of a jar or an apk (`META-INF/MANIFEST.MF`, `*.SF`)
  are not checked. Only the wheel `RECORD` and the asar `integrity` are.
- The asar `integrity.blocks` hashes are not checked. Only the hash of the
  whole entry is.
- The members of an asar `unpacked` entry are in the quarantine next to the
  archive. The record does not link them to the archive.
- `inventory.json`, `capabilities` and `triage` do not read the members. The
  integration task decides how they use `C/unpack.json`.
- A container that is refused stops at its first problem. Its other members
  are unknown.
