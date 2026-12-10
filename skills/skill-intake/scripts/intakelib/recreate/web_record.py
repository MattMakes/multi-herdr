from __future__ import annotations

import hashlib
import json
from collections import Counter
from dataclasses import dataclass

from .. import task
from . import app_scan, authority, cdp, redact, state, web_observe

RECORD = "web-record.json"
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


def _phase(step: dict) -> dict:
    return {"status": step["status"], "error": step["error"]}


def _document(out: web_observe.Output, window: Window, result: web_observe.LiveResult, digest: str) -> dict:
    capture = result.capture
    cid = capture["capture_id"]
    load, held = result.steps
    return {"record_id": cid, "task_id": out.task_id, "created": task.now(), "url": web_observe.clean_url(window.url),
            "seconds": window.seconds, "capture": f"runs/{cid}/capture.json", "capture_sha256": digest,
            "status": "passed" if web_observe.passed(capture, result.steps) else "failed",
            "phases": {"load": _phase(load), "window": _phase(held)}, "teardown": {"disposed": result.disposed},
            "coverage_unknowns": len(capture["coverage_unknowns"]),
            "unknowns": [{"what": "operator_input", "reason": INPUT_REASON}]}


def _write(out: web_observe.Output, window: Window, result: web_observe.LiveResult) -> dict:
    t = out.task
    rel = f"runs/{result.capture['capture_id']}/{RECORD}"
    with state.transition(t):
        digest = hashlib.sha256(authority.check(t, t.c / f"runs/{result.capture['capture_id']}/capture.json")).hexdigest()
        doc = web_observe.redacted(_document(out, window, result, digest), out.declared, Counter(), Counter())
        state.validate(t.c / rel, doc, KIND)
        authority.record(t, t.c / rel, redact.serialize(doc))
    return {**doc, "record": rel}


def observe(plan: web_observe.LivePlan, window: Window) -> dict:
    require_headed(plan.ws_url, plan.timeout)
    return _write(plan.out, window, web_observe.observe_live(plan))
