from __future__ import annotations

import hashlib
import json
from collections import Counter
from dataclasses import dataclass

from .. import task
from . import app_scan, authority, cdp, redact, state, web_observe

RECORD = "web-record.json"
CAPTURE = "capture.json"
PHASES = ("load", "window")
KIND = "web-record"
HEADLESS = "HeadlessChrome"
INPUT_REASON = ("the window records what the page did; it does not record the keys, clicks or pointer moves "
                "of the operator, or whether the operator acted at all")


@dataclass(frozen=True)
class Window:
    url: str
    seconds: int


def _task_doc(t: task.Task) -> dict:
    try:
        doc = json.loads(authority.check(t, t.c / task.MANIFEST))
        app_scan.require_shallow(doc)
    except authority.AuthorityRefused as e:
        raise web_observe.WebError("task_refused", str(e)) from None
    except ValueError as e:
        raise web_observe.WebError("task_refused", f"{t.c / task.MANIFEST} is not readable JSON: {e}") from None
    return doc if isinstance(doc, dict) else {}


def task_allowlist(t: task.Task) -> cdp.Allowlist:
    web = _task_doc(t).get("web")
    origins = web.get("allowed_origins") if isinstance(web, dict) else None
    if not isinstance(origins, list) or not origins:
        raise web_observe.WebError("task_refused", f"{t.c / task.MANIFEST} has no web.allowed_origins list")
    return cdp.Allowlist(origins)


def check_origins(t: task.Task, origins: list[str], url: str) -> None:
    cdp.Allowlist(origins).check(url)
    allowed = task_allowlist(t)
    for found in [*origins, url]:
        if not allowed.allows(found):
            raise web_observe.WebError("origin_refused", f"{found!r} is not in web.allowed_origins of the task")


def require_headed(ws_url: str, timeout: float) -> None:
    with cdp.connect(ws_url, timeout) as conn:
        product = conn.send("Browser.getVersion").get("product")
    if not isinstance(product, str) or not product or product.startswith(HEADLESS):
        raise web_observe.WebError("chrome_headless", "this Chrome shows no window, or does not name its product, "
                                   "so the operator cannot work in the tab; give --endpoint of a Chrome with a window")


def steps(window: Window) -> list[dict]:
    return [{"action": "navigate", "url": window.url}, {"action": "wait", "ms": window.seconds * 1000}]


def _phases(results: list[dict]) -> dict:
    return {name: {"status": step["status"], "error": step["error"]} for name, step in zip(PHASES, results)}


def _run_file(result: web_observe.LiveResult, name: str) -> str:
    return f"runs/{result.capture['capture_id']}/{name}"


def _document(out: web_observe.Output, window: Window, result: web_observe.LiveResult, digest: str) -> dict:
    capture = result.capture
    return {"record_id": capture["capture_id"], "task_id": out.task_id, "created": task.now(),
            "url": web_observe.clean_url(window.url), "seconds": window.seconds,
            "capture": _run_file(result, CAPTURE), "capture_sha256": digest,
            "status": "passed" if web_observe.passed(capture, result.steps) else "failed",
            "phases": _phases(result.steps), "teardown": {"disposed": result.disposed},
            "coverage_unknowns": len(capture["coverage_unknowns"]),
            "unknowns": [{"what": "operator_input", "reason": INPUT_REASON}]}


def _capture_digest(t: task.Task, result: web_observe.LiveResult) -> str:
    return hashlib.sha256(authority.check(t, t.c / _run_file(result, CAPTURE))).hexdigest()


def _write(out: web_observe.Output, window: Window, result: web_observe.LiveResult) -> dict:
    rel = _run_file(result, RECORD)
    with state.transition(out.task):
        doc = _document(out, window, result, _capture_digest(out.task, result))
        doc = web_observe.redacted(doc, out.declared, Counter(), Counter())
        state.validate(out.c / rel, doc, KIND)
        authority.record(out.task, out.c / rel, redact.serialize(doc))
    return {**doc, "record": rel}


def observe(plan: web_observe.LivePlan, window: Window) -> dict:
    require_headed(plan.ws_url, plan.timeout)
    return _write(plan.out, window, web_observe.observe_live(plan))
