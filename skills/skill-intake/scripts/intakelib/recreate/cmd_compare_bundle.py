from __future__ import annotations

import hashlib
import json
import re
import sys
from contextlib import ExitStack
from pathlib import Path

from .. import task
from ..task import TaskError
from . import app_scan, authority, capabilities, compare_bundle, runner, state, web_observe

HELP = "compare the source tree of a task with the scripts that a captured web app ships"
RECORD = "compare-bundle.json"
MAX_JSON_BYTES = 64 * 1024 * 1024
MAX_FILE_BYTES = 8 * 1024 * 1024
MAX_TOTAL_BYTES = 256 * 1024 * 1024
BODY = re.compile(r"runs/(w-[0-9a-f]{16})/scripts/[0-9a-f]{64}\.(?:js|src)")
DIGEST = re.compile(r"[0-9a-f]{64}")


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the contaminated folder of the task with the source tree")
    p.add_argument("--web-task", help="the contaminated folder of the task with the captures; default: --task")
    p.add_argument("--json", action="store_true", help="print the full record, not the summary")


class _Budget:
    def __init__(self, limit: int) -> None:
        self.left = limit

    def take(self, size: int) -> bool:
        if size > self.left:
            return False
        self.left -= size
        return True


def _too_large(path: Path) -> TaskError:
    return TaskError(f"refused: {path} is larger than {MAX_JSON_BYTES} bytes")


def _parsed(path: Path, body: bytes) -> dict:
    try:
        doc = json.loads(body)
        app_scan.require_shallow(doc)
    except (ValueError, RecursionError) as e:
        raise TaskError(f"refused: {path} is not usable JSON ({e})") from None
    if not isinstance(doc, dict):
        raise TaskError(f"refused: {path} is not a JSON object")
    return doc


def _trusted_json(t: task.Task, path: Path) -> dict:
    if path.stat().st_size > MAX_JSON_BYTES:
        raise _too_large(path)
    body = authority.check(t, path)
    if len(body) > MAX_JSON_BYTES:
        raise _too_large(path)
    return _parsed(path, body)


def _rows(doc: dict, key: str, path: Path) -> list[dict]:
    rows = doc.get(key)
    if not isinstance(rows, list) or not all(isinstance(r, dict) for r in rows):
        raise TaskError(f"refused: {path} has no list of {key} rows")
    return rows


def _inventory_doc(t: task.Task, path: Path) -> dict:
    if not path.is_file():
        raise TaskError(f"refused: task {t.id} has no source tree: no inventory.json; run recreate acquire first")
    return _trusted_json(t, path)


def _require_tree(t: task.Task, doc: dict) -> None:
    source = doc.get("source") if isinstance(doc.get("source"), dict) else {}
    if source.get("kind") not in ("local", "git", "archive"):
        raise TaskError(f"refused: task {t.id} has no source tree: its source kind is {source.get('kind')!r}")


def _inventory(t: task.Task) -> dict:
    path = t.c / "inventory.json"
    doc = _inventory_doc(t, path)
    _require_tree(t, doc)
    if not all(isinstance(r.get("path"), str) for r in _rows(doc, "files", path)):
        raise TaskError(f"refused: {path} has a file row with no path")
    return doc


def _capture_paths(w: task.Task) -> list[Path]:
    found = [w.c / rel[2:] for rel in authority.recorded(w) if web_observe.CAPTURE_RECORD.match(rel)]
    if not found:
        raise TaskError(f"refused: task {w.id} has no recorded capture; run recreate web capture, web har or "
                        "web bundle first")
    return sorted(found)


def _limit_reason(row: dict) -> str | None:
    if not isinstance(row.get("sha256"), str):
        return "not read at acquire"
    size = row.get("bytes")
    fits = isinstance(size, int) and size <= MAX_FILE_BYTES
    return None if fits else f"over the read limit of {MAX_FILE_BYTES} bytes"


def _skip_reason(row: dict, budget: _Budget) -> str | None:
    reason = _limit_reason(row)
    if reason is None and not budget.take(row["bytes"]):
        reason = f"over the total read limit of {MAX_TOTAL_BYTES} bytes"
    return reason


def _verified(root: Path, rel: str, digest: str) -> str:
    body = runner.read_under(root, rel, MAX_FILE_BYTES)
    if hashlib.sha256(body).hexdigest() != digest:
        raise TaskError(f"refused: {rel} differs from the SHA-256 of its row")
    return body.decode("utf-8", "replace")


def _read_text(root: Path, rel: str, row: dict, budget: _Budget) -> tuple[str | None, str | None]:
    reason = _skip_reason(row, budget)
    return (None, reason) if reason else (_verified(root, rel, row["sha256"]), None)


def _source_rows(t: task.Task, files: list[dict], budget: _Budget) -> list[dict]:
    web = sorted((r for r in files if r["path"].lower().endswith(compare_bundle.WEB_EXTENSIONS)),
                 key=lambda r: r["path"])
    rows = []
    for row in web:
        text, reason = _read_text(t.c / "quarantine" / "src", row["path"], row, budget)
        rows.append({"path": row["path"], "sha256": row.get("sha256"), "text": text, "reason": reason})
    return rows


def _checked_store(capture_id: str, stored: dict) -> str:
    path = stored.get("path")
    found = BODY.fullmatch(path) if isinstance(path, str) else None
    if not found or found.group(1) != capture_id or not DIGEST.fullmatch(str(stored.get("sha256"))):
        raise TaskError(f"refused: a row of capture {capture_id} names {path!r}, which is not a stored body "
                        "in its scripts folder")
    return path


def _original_name(capture_id: str, stored: dict, kind: str) -> str | None:
    if kind != "original":
        return None
    if not isinstance(stored.get("name"), str):
        raise TaskError(f"refused: an original of capture {capture_id} has no name")
    return stored["name"]


def _vendor(name: str) -> bool:
    return "node_modules" in compare_bundle.normal_name(name).split("/")


def _item(capture_id: str, script: dict, stored: dict, kind: str) -> dict:
    name = _original_name(capture_id, stored, kind)
    url = script.get("url") if isinstance(script.get("url"), str) else ""
    return {"capture_id": capture_id, "kind": kind, "name": name, "url": url,
            "path": _checked_store(capture_id, stored), "sha256": stored["sha256"], "bytes": stored.get("bytes"),
            "vendor": _vendor(name or url)}


def _script_items(capture_id: str, script: dict) -> list[dict]:
    _checked_store(capture_id, script)
    originals = script.get("originals")
    if not isinstance(originals, list) or not all(isinstance(o, dict) for o in originals):
        raise TaskError(f"refused: a script row of capture {capture_id} has no list of originals")
    if originals:
        return [_item(capture_id, script, o, "original") for o in originals]
    return [_item(capture_id, script, script, "script")]


def _map_sources(script: dict) -> list:
    summary = (script.get("source_map") if isinstance(script.get("source_map"), dict) else {}).get("summary")
    sources = summary.get("sources") if isinstance(summary, dict) else None
    return [s for s in sources if isinstance(s, dict)] if isinstance(sources, list) else []


def _no_content(capture_id: str, script: dict) -> list[str]:
    return [f"{s.get('name')} in {capture_id}: the source map has no sourcesContent for it"
            for s in _map_sources(script) if s.get("has_content") is False]


class _Shipped:
    def __init__(self) -> None:
        self.items: dict[tuple, dict] = {}
        self.captures: list[str] = []
        self.unknowns: list[str] = []

    def add(self, w: task.Task, path: Path) -> None:
        capture_id = path.parent.name
        self.captures.append(capture_id)
        for script in _rows(_trusted_json(w, path), "scripts", path):
            self.unknowns += _no_content(capture_id, script)
            for item in _script_items(capture_id, script):
                self.items.setdefault((item["kind"], item["name"], item["url"], item["sha256"]), item)

    def read(self, w: task.Task, budget: _Budget) -> list[dict]:
        texts = list(self.items.values())
        for item in texts:
            item["text"], item["reason"] = _read_text(w.c, item["path"], item, budget)
        return texts


def _shipped(w: task.Task) -> _Shipped:
    found = _Shipped()
    for path in _capture_paths(w):
        found.add(w, path)
    return found


def _source_meta(inventory: dict) -> dict:
    source = inventory["source"]
    return {"kind": source["kind"], "ref": source.get("ref"), "commit": source.get("commit"),
            "tree_sha256": inventory.get("tree_sha256")}


def _limits() -> dict:
    return {"max_file_bytes": MAX_FILE_BYTES, "max_total_bytes": MAX_TOTAL_BYTES, "max_json_bytes": MAX_JSON_BYTES,
            "shingle_tokens": compare_bundle.SHINGLE, "min_tokens": compare_bundle.MIN_TOKENS}


def _header(t: task.Task, w: task.Task, inventory: dict, shipped: _Shipped) -> dict:
    return {"schema_version": 1, "task_id": t.id, "web_task_id": w.id, "created": task.now(),
            "source": _source_meta(inventory), "captures": shipped.captures, "limits": _limits()}


def _finished(result: dict, not_compared: int, unknowns: list[str]) -> dict:
    result["summary"]["not_compared"] = not_compared
    result["unknowns"] += unknowns
    return result


def _record(t: task.Task, w: task.Task, inventory: dict, shipped: _Shipped, budget: _Budget) -> dict:
    sources = _source_rows(t, inventory["files"], budget)
    return {**_header(t, w, inventory, shipped),
            **_finished(compare_bundle.compare(sources, shipped.read(w, budget)),
                        len(inventory["files"]) - len(sources), shipped.unknowns)}


def _compare(t: task.Task, w: task.Task) -> dict:
    inventory = _inventory(t)
    return _record(t, w, inventory, _shipped(w), _Budget(MAX_TOTAL_BYTES))


def _summary_line(s: dict) -> str:
    return (f"recreate compare-bundle: {s['shipped']} shipped, {s['changed']} changed, {s['not_shipped']} not "
            f"shipped, {s['unknown']} unknown; {s['no_source']} shipped items with no source")


def _print(path: Path, doc: dict, full: bool) -> None:
    print(json.dumps(doc, indent=2, sort_keys=True) if full
          else capabilities.brief({"artifact": str(path), **doc["summary"]}))
    print(_summary_line(doc["summary"]), file=sys.stderr)


def _publish(t: task.Task, doc: dict, full: bool) -> int:
    path = t.c / RECORD
    try:
        state.validate(path, doc, "compare-bundle")
    except state.SchemaFailure as e:
        print(f"recreate compare-bundle: internal error: {e}", file=sys.stderr)
        return 1
    authority.record(t, path, doc)
    _print(path, doc, full)
    return 0


def run(args) -> int:
    t = state.load(args.task)
    w = state.load(args.web_task) if args.web_task else t
    with ExitStack() as stack:
        for c in sorted({t.c, w.c}):
            stack.enter_context(state.transition(t if c == t.c else w))
        return _publish(t, _compare(t, w), args.json)
