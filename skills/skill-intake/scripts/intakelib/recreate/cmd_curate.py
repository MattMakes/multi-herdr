from __future__ import annotations

import json
import os
import stat
import sys
from pathlib import Path

from .. import task
from . import acquire_app, app_triage, authority, capabilities, curate, state

HELP = ("apply an analyst's capability edits (merge, split, rename, drop, set, rules, add) "
        "to C/capabilities.json before GATE 1")
OUTPUT = "capabilities.json"
ASSETS = "asset-manifest.json"
CAPTURE = "capture.json"
CAPTURE_MAX = 1 << 28


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the contaminated task folder that acquire printed")
    p.add_argument("--edits", required=True, help="the edits file (capability-edits.schema.json)")
    p.add_argument("--json", action="store_true", help="print the full capability list, not the summary")


def _reader(t: task.Task):
    root = t.c / "quarantine" / "src"

    def read(rel: str) -> str | None:
        path = root / rel
        return acquire_app.read_text(path, acquire_app.READ_CAP) if path.is_file() else None
    return read


def _slots(t: task.Task) -> dict[str, str]:
    doc = json.loads(authority.check(t, t.c / ASSETS))
    return {a["slot_id"]: a["path"] for a in doc.get("assets", [])}


def _plain_bytes(path: Path) -> bytes | None:
    try:
        fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    except OSError:
        return None
    with os.fdopen(fd, "rb") as f:
        body = f.read(CAPTURE_MAX + 1) if stat.S_ISREG(os.fstat(f.fileno()).st_mode) else b""
    return body if 0 < len(body) <= CAPTURE_MAX else None


def _capture(t: task.Task):
    runs = t.c / "runs"

    def valid(run: str) -> bool:
        if runs.is_symlink() or (runs / run).is_symlink():
            return False
        body = _plain_bytes(runs / run / CAPTURE)
        return body is not None and curate.valid_capture(body, run, t.id)
    return valid


def _context(t: task.Task) -> curate.Context:
    return curate.Context(capabilities.clean_namer(state.id_secret(t)), _reader(t), _slots(t), _capture(t))


def _curated(t: task.Task, edits: dict) -> dict:
    path = t.c / OUTPUT
    if not path.is_file():
        raise curate.CurateRefused(f"no {OUTPUT} in {t.c}; run recreate capabilities first")
    return curate.apply(authority.trusted(t, path).doc, edits, task.now(), _context(t))


def _next(c: Path) -> list[str]:
    triage = [f"recreate triage --task {c}"] if (c / app_triage.PACKET).is_file() else []
    return [f"recreate graph --task {c}", *triage]


def _brief(c: Path, doc: dict, applied: int) -> str:
    return capabilities.brief({**capabilities.summary(c / OUTPUT, doc), "applied_edits": applied, "next": _next(c)})


def _written(args) -> tuple[Path, dict, int]:
    edits = curate.read_edits(args.edits)
    with state.transition(state.load(args.task)):
        t = curate.require_open(state.load(args.task))
        doc = _curated(t, edits)
        state.validate(t.c / OUTPUT, doc, "capability-list")
        state.record_clean_ids(t, doc)
        authority.record(t, t.c / OUTPUT, doc)
    return t.c, doc, len(edits["edits"])


def _publish(c: Path, doc: dict, applied: int, full: bool) -> int:
    print(json.dumps(doc, indent=2, sort_keys=True) if full else _brief(c, doc, applied))
    print(f"recreate curate: applied {applied} edit(s); run recreate graph again", file=sys.stderr)
    return 0


def run(args) -> int:
    try:
        c, doc, applied = _written(args)
    except task.TaskError as e:
        print(f"recreate curate: refused: {e}", file=sys.stderr)
        return 2
    except state.SchemaFailure as e:
        print(f"recreate curate: internal error: {e}", file=sys.stderr)
        return 1
    return _publish(c, doc, applied, args.json)
