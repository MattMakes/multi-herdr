from __future__ import annotations

import json
import sys

from .. import acquire, evidence, task
from ..acquire import BadSource, Caps, Refused
from ..cmd_acquire import finding, write_findings
from . import acquire_app, state

HELP = "fetch an application source into a read-only quarantine and write its inventory and asset manifest"


def add_arguments(p) -> None:
    caps = acquire_app.APP_CAPS
    p.add_argument("source", help="a local folder, a .zip/.tar/.tar.gz/.tgz archive, or a git URL")
    p.add_argument("--ref", help="branch, tag or 40-hex commit (git URL only)")
    p.add_argument("--base", help="the state base (not in fleet mode)")
    p.add_argument("--max-total-bytes", type=int, default=caps.total_bytes)
    p.add_argument("--max-files", type=int, default=caps.files)
    p.add_argument("--max-file-bytes", type=int, default=caps.file_bytes)
    p.add_argument("--max-depth", type=int, default=caps.depth)
    p.add_argument("--max-read-bytes", type=int, default=acquire_app.READ_CAP,
                   help="files over this size are listed but not read; the tree digest is then omitted")


def _fail(message: str) -> int:
    print(f"recreate acquire: {message}", file=sys.stderr)
    return 2


def _source_record(src: acquire.Source, commit: str | None) -> dict:
    archive_sha = acquire.sha256_file(src.path) if src.kind == "archive" else None
    url = acquire_app.scrub(src.url) if src.url else None
    return {"kind": src.kind, "input": evidence.escape(src.input), "url": url, "ref": src.ref,
            "commit": commit, "archive_sha256": archive_sha}


def _refused(t: task.Task, e: Refused) -> int:
    acquire.clear(t.c / "quarantine")
    write_findings(t, [finding(1, e.rule, e.file, e.reason)])
    task.set_phase(t, "refused")
    where = f" ({evidence.escape(e.file)})" if e.file else ""
    print(f"recreate acquire: refused, {e.rule}: {e.reason}{where}", file=sys.stderr)
    print(json.dumps({"task_dir": str(t.c), "refused": e.rule}))
    return 3


def _write_artifacts(t: task.Task, src: acquire.Source, commit: str | None, skipped, read_cap: int) -> dict:
    q = t.c / "quarantine" / "src"
    scan = acquire_app.scan_tree(q, skipped, read_cap)
    files = scan["files"]
    inventory = {
        "task_id": t.id, "created": task.now(), "source": _source_record(src, commit),
        "tree_sha256": scan["tree_sha256"], "coverage": scan["coverage"],
        "totals": {"files": len(files), "bytes": sum(f["bytes"] for f in files)},
        "languages": acquire_app.summary_counts(files, "language"),
        "roles": acquire_app.summary_counts(files, "role"),
        "primary_language": acquire_app.primary_language(files),
        "files": files,
        "manifests": sorted(f["path"] for f in files if f["role"] == "manifest" and acquire_app.is_manifest(f["path"])),
        "dependencies": acquire_app.dependencies(q, files, read_cap),
        "licence": acquire_app.licence_report(q, files, read_cap),
    }
    state.write_valid(t.c / "inventory.json", inventory, "app-inventory")
    assets = {"task_id": t.id, "assets": acquire_app.asset_manifest(q, files)}
    state.write_valid(t.c / "asset-manifest.json", assets, "asset-manifest")
    task.write_json(t.c / "fingerprints.json", scan["fingerprints"])
    return inventory


def _summary(inv: dict) -> str:
    cov = "complete" if inv["coverage"]["complete"] else f"partial ({len(inv['coverage']['unread'])} unread)"
    return (f"recreate acquire: {inv['totals']['files']} files, {len(inv['dependencies'])} dependencies, "
            f"licence {inv['licence']['class']}, coverage {cov}")


def run(args) -> int:
    caps = Caps(args.max_total_bytes, args.max_files, args.max_file_bytes, args.max_depth)
    if min(caps.total_bytes, caps.files, caps.file_bytes, caps.depth, args.max_read_bytes) < 1:
        return _fail("every cap must be 1 or more")
    try:
        src = acquire_app.parse(args.source, args.ref)
    except BadSource as e:
        return _fail(f"{e}\n{acquire_app.ACCEPTED_FORMS}")
    base = state.base_for(args.base)
    if src.path is not None and task.overlaps(src.path, base):
        return _fail("the source and the state base overlap")
    t = state.create(base)
    try:
        skipped, commit = acquire_app.fetch(src, t.c / "quarantine", caps)
    except Refused as e:
        return _refused(t, e)
    except (BadSource, OSError) as e:
        acquire.clear(t.c / "quarantine")
        task.set_phase(t, "failed")
        return _fail(str(e))
    write_findings(t, [finding(i, r, f, d) for i, (r, f, d) in enumerate(skipped.items, 1)])
    try:
        inventory = _write_artifacts(t, src, commit, skipped, args.max_read_bytes)
    except state.SchemaFailure as e:
        task.set_phase(t, "failed")
        print(f"recreate acquire: internal error: {e}", file=sys.stderr)
        return 1
    acquire.make_read_only(t.c / "quarantine" / "src")
    task.set_phase(t, "acquired")
    print(_summary(inventory), file=sys.stderr)
    print(json.dumps({"task_dir": str(t.c)}))
    return 0
