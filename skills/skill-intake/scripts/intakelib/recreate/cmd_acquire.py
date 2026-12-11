from __future__ import annotations

import json
import lzma
import subprocess
import sys
import zlib
from pathlib import Path

from .. import acquire, evidence, task
from ..acquire import BadSource, Caps, Refused, Skipped
from ..task import TaskError
from ..cmd_acquire import FINDINGS, finding, write_findings
from . import acquire_app, authority, capabilities, cdp, state, web_observe

HELP = "fetch an application source into a read-only quarantine and write its inventory and asset manifest"


CAP_OPTIONS = (("--max-total-bytes", "total_bytes"), ("--max-files", "files"),
               ("--max-file-bytes", "file_bytes"), ("--max-depth", "depth"))
READ_HELP = "files over this size are listed but not read; the tree digest is then omitted"


def add_arguments(p) -> None:
    p.add_argument("source", help="a local folder, a .zip/.tar/.tar.gz/.tgz archive, or a git URL")
    p.add_argument("--ref", help="branch, tag or 40-hex commit (git URL only)")
    p.add_argument("--base", help="the state base (not in fleet mode)")
    for flag, field in CAP_OPTIONS:
        p.add_argument(flag, type=int, default=getattr(acquire_app.APP_CAPS, field))
    p.add_argument("--max-read-bytes", type=int, default=acquire_app.READ_CAP, help=READ_HELP)
    p.add_argument("--web", action="store_true", help="the source is a live web origin with no source code")
    p.add_argument("--allow-origin", action="append", metavar="ORIGIN",
                   help="with --web: scheme://host[:port]; repeat for each origin a capture may load")


def _source_record(src: acquire.Source, fetched: acquire_app.Fetched) -> dict:
    url = acquire_app.scrub(src.url) if src.url else None
    return {"kind": src.kind, "input": evidence.escape(src.input), "url": url, "ref": src.ref,
            "commit": fetched.commit, "archive_sha256": fetched.archive_sha256}


def record_task(t: task.Task) -> None:
    authority.record(t, t.c / task.MANIFEST, t.manifest)


def set_phase(t: task.Task, phase: str) -> None:
    t.manifest["phase"] = phase
    record_task(t)


def _recorded_findings(t: task.Task, rows: list[dict]) -> None:
    write_findings(t, rows)
    path = t.c / FINDINGS
    authority.record(t, path, path.read_bytes())


def _refused(t: task.Task, e: Refused) -> int:
    acquire.clear(t.c / "quarantine")
    _recorded_findings(t, [finding(1, e.rule, e.file, e.reason)])
    set_phase(t, "refused")
    where = f" ({evidence.escape(e.file)})" if e.file else ""
    print(f"recreate acquire: refused, {e.rule}: {e.reason}{where}", file=sys.stderr)
    print(json.dumps({"task_dir": str(t.c), "refused": e.rule}))
    return 3


def _quarantine(t: task.Task):
    return t.c / "quarantine" / "src"


def _file_summary(files: list[dict]) -> dict:
    return {
        "totals": {"files": len(files), "bytes": sum(f["bytes"] for f in files)},
        "languages": acquire_app.summary_counts(files, "language"),
        "roles": acquire_app.summary_counts(files, "role"),
        "primary_language": acquire_app.primary_language(files),
        "files": files,
        "manifests": sorted(f["path"] for f in files if acquire_app.is_manifest(f["path"])),
    }


def _package_report(q, files: list[dict], read_cap: int) -> dict:
    return {"dependencies": acquire_app.dependencies(q, files, read_cap),
            "licence": acquire_app.licence_report(q, files, read_cap)}


def _without_source(source: dict, scan: dict) -> dict:
    if source["kind"] != "web":
        return scan
    return {**scan, "tree_sha256": None, "coverage": {**scan["coverage"], "complete": False}}


def _inventory(t: task.Task, source: dict, scan: dict, read_cap: int) -> dict:
    scan = _without_source(source, scan)
    return {
        "task_id": t.id, "created": task.now(), "source": source,
        "tree_sha256": scan["tree_sha256"], "coverage": scan["coverage"],
        **_file_summary(scan["files"]), **_package_report(_quarantine(t), scan["files"], read_cap),
    }


ARTIFACTS = ("inventory.json", "asset-manifest.json", "fingerprints.json")
STAGE_ERRORS = (state.SchemaFailure, UnicodeError, OSError, ValueError, RecursionError)


def _staged(t: task.Task, source: dict, fetched: acquire_app.Fetched, read_cap: int) -> dict[str, bytes]:
    scan = acquire_app.scan_tree(_quarantine(t), fetched.skipped, read_cap, capabilities.entry_targets,
                                 fetched.gitlinks)
    inventory = _inventory(t, source, scan, read_cap)
    assets = {"task_id": t.id, "assets": acquire_app.asset_manifest(_quarantine(t), scan["files"])}
    docs = {"inventory.json": state.validate(t.c / "inventory.json", inventory, "app-inventory"),
            "asset-manifest.json": state.validate(t.c / "asset-manifest.json", assets, "asset-manifest"),
            "fingerprints.json": scan["fingerprints"]}
    return {name: (json.dumps(doc, indent=2, ensure_ascii=False) + "\n").encode("utf-8") for name, doc in docs.items()}


def _publish(t: task.Task, staged: dict[str, bytes]) -> dict:
    for name in ARTIFACTS:
        authority.record(t, t.c / name, staged[name])
    return json.loads(staged["inventory.json"])


def _discard(t: task.Task) -> None:
    acquire.clear(t.c / "quarantine")
    for name in ARTIFACTS:
        authority.record(t, t.c / name, None)


def _summary(inv: dict) -> str:
    cov = "complete" if inv["coverage"]["complete"] else f"partial ({len(inv['coverage']['unread'])} unread)"
    return (f"recreate acquire: {inv['totals']['files']} files, {len(inv['dependencies'])} dependencies, "
            f"licence {inv['licence']['class']}, coverage {cov}")


def _caps(args) -> Caps:
    caps = Caps(args.max_total_bytes, args.max_files, args.max_file_bytes, args.max_depth)
    if min(caps.total_bytes, caps.files, caps.file_bytes, caps.depth, args.max_read_bytes) < 1:
        raise TaskError("every cap must be 1 or more")
    return caps


def _parse(args) -> acquire.Source:
    if args.allow_origin:
        raise TaskError("--allow-origin applies to --web only")
    try:
        return acquire_app.parse(args.source, args.ref)
    except BadSource as e:
        raise TaskError(f"{e}\n{acquire_app.ACCEPTED_FORMS}") from None


def _new_task(src: acquire.Source, given_base: str | None) -> task.Task:
    base = state.base_for(given_base)
    if src.path is not None and task.overlaps(src.path, base):
        raise TaskError("the source and the state base overlap")
    t = state.create(base)
    record_task(t)
    return t


FETCH_ERRORS = (BadSource, OSError, ValueError, EOFError, RecursionError, subprocess.SubprocessError, zlib.error,
                lzma.LZMAError)


def _where(t: task.Task, name: str) -> str:
    path = Path(name)
    if path.is_relative_to(t.c):
        return f"{evidence.escape(path.relative_to(t.c).as_posix())} in the task folder {evidence.escape(str(t.c))}"
    return evidence.escape(name)


def _fetch_detail(t: task.Task, e: Exception) -> str:
    if not isinstance(e, OSError) or e.filename is None or e.filename2 is not None:
        return evidence.escape(str(e))
    return f"{evidence.escape(e.strerror or '')}: {_where(t, str(e.filename))}"


def _fetch(t: task.Task, src: acquire.Source, caps: Caps):
    try:
        return acquire_app.fetch(src, t.c / "quarantine", caps)
    except FETCH_ERRORS as e:
        acquire.clear(t.c / "quarantine")
        set_phase(t, "failed")
        raise TaskError(f"the fetch failed ({type(e).__name__}): {_fetch_detail(t, e)}") from None


def _write_skipped(t: task.Task, skipped) -> None:
    _recorded_findings(t, [finding(i, r, f, d) for i, (r, f, d) in enumerate(skipped.items, 1)])


def _record(t: task.Task, source: dict, fetched: acquire_app.Fetched, read_cap: int) -> dict:
    staged = _staged(t, source, fetched, read_cap)
    acquire.make_read_only(_quarantine(t))
    _write_skipped(t, fetched.skipped)
    inventory = _publish(t, staged)
    set_phase(t, "acquired")
    return inventory


def _internal_error(t: task.Task, e: Exception) -> int:
    _discard(t)
    set_phase(t, "failed")
    print(f"recreate acquire: failed, no artifact written: {evidence.escape(str(e))}", file=sys.stderr)
    return 1


def _complete(t: task.Task, source: dict, fetched: acquire_app.Fetched, read_cap: int) -> int:
    try:
        inventory = _record(t, source, fetched, read_cap)
    except Refused as e:
        return _refused(t, e)
    except STAGE_ERRORS as e:
        return _internal_error(t, e)
    print(_summary(inventory), file=sys.stderr)
    print(json.dumps({"task_dir": str(t.c)}))
    return 0


def _allowed(origin: str, given: list[str] | None) -> list[str]:
    try:
        cdp.Allowlist([origin])
        allow = cdp.Allowlist(given or [])
    except cdp.CdpError as e:
        raise TaskError(f"--web: {e}") from None
    if not allow.allows(origin):
        raise TaskError(f"--web: the origin {origin!r} is not in the --allow-origin list")
    return sorted({web_observe.origin_of(o) for o in given})


def _web_task(given_base: str | None, origin: str, allowed: list[str]) -> task.Task:
    t = state.create(state.base_for(given_base))
    t.manifest["web"] = {"origin": origin, "allowed_origins": allowed}
    record_task(t)
    _quarantine(t).mkdir()
    return t


def _web(args) -> int:
    if args.ref:
        raise TaskError("--ref applies to a git URL only")
    allowed = _allowed(args.source, args.allow_origin)
    origin = web_observe.origin_of(args.source)
    t = _web_task(args.base, origin, allowed)
    source = {"kind": "web", "input": origin, "url": origin, "ref": None, "commit": None, "archive_sha256": None}
    return _complete(t, source, acquire_app.Fetched(Skipped()), args.max_read_bytes)


def run(args) -> int:
    caps = _caps(args)
    return _web(args) if args.web else _acquire(args, caps)


def _acquire(args, caps: Caps) -> int:
    src = _parse(args)
    t = _new_task(src, args.base)
    try:
        fetched = _fetch(t, src, caps)
    except Refused as e:
        return _refused(t, e)
    return _complete(t, _source_record(src, fetched), fetched, args.max_read_bytes)
