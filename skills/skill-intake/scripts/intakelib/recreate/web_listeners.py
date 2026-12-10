from __future__ import annotations

import base64
import binascii
import bisect
import hashlib
import json
import time
import urllib.parse
from collections import Counter
from dataclasses import dataclass, field

from .. import schema, task
from . import authority, cdp, redact, sourcemap, state, web_observe

KIND = "web-listeners"
RECORD = "listeners.json"
MAX_LISTENERS = 500
MAX_FUNCTIONS = 2000
NAME_LIMIT = 200
MAX_SELECTOR = 2048
MAX_SETTLE_MS = 10000
QUERY_JS = "document.querySelector(%s)"
COVERAGE = {"callCount": True, "detailed": False}
LISTENER_FIELDS = (("type", str), ("scriptId", str), ("lineNumber", int), ("columnNumber", int))
UNKNOWN_PLACE = {"url": None, "line": None, "column": None, "sha256": None, "stored": False, "map": "unknown",
                 "original": None}


@dataclass(frozen=True)
class Request:
    selector: str
    click: bool
    settle_ms: int


@dataclass
class Script:
    url: str
    sha256: str | None = None
    starts: list[int] | None = None
    lines: dict[int, list[sourcemap.Segment]] = field(default_factory=dict)
    source_map: sourcemap.SourceMap | None = None
    map_state: str = "unknown"


class ProbeFailure(Exception):
    def __init__(self, code: str, message: str):
        super().__init__(message)
        self.code = code


def check_request(selector: str, settle_ms: int) -> None:
    if not 0 < len(selector) <= MAX_SELECTOR:
        raise web_observe.WebError("usage", f"--selector must hold 1 to {MAX_SELECTOR} characters")
    if not 0 <= settle_ms <= MAX_SETTLE_MS:
        raise web_observe.WebError("usage", f"--settle-ms must be 0 to {MAX_SETTLE_MS}")


def line_starts(text: str) -> list[int]:
    starts, units, prev = [0], 0, 0
    for match in sourcemap.LINE_BREAK.finditer(text):
        units += len(text[prev:match.end()].encode("utf-16-le", "surrogatepass")) // 2
        starts.append(units)
        prev = match.end()
    return starts


def inline_map(ref: str) -> bytes:
    meta, _, payload = ref[5:].partition(",")
    try:
        return base64.b64decode(payload, validate=True) if meta.endswith(";base64") else urllib.parse.unquote_to_bytes(payload)
    except (binascii.Error, ValueError):
        return b""


def mapped_lines(sm: sourcemap.SourceMap) -> dict[int, list[sourcemap.Segment]]:
    lines: dict[int, list[sourcemap.Segment]] = {}
    for segment in sm.segments:
        if segment.source is not None:
            lines.setdefault(segment.line, []).append(segment)
    for row in lines.values():
        row.sort(key=lambda s: s.column)
    return lines


def _segment(script: Script, line: int, column: int) -> sourcemap.Segment | None:
    row = script.lines.get(line, [])
    at = bisect.bisect_right([s.column for s in row], column)
    return row[at - 1] if at else None


def _original(script: Script, segment: sourcemap.Segment) -> dict:
    sm = script.source_map
    name = sm.names[segment.name] if segment.name is not None else None
    return {"source": sm.sources[segment.source].name, "line": segment.original_line,
            "column": segment.original_column, "name": name}


def _resolved(script: Script, line: int | None, column: int | None) -> tuple[str, dict | None]:
    if script.source_map is None or line is None:
        return (script.map_state if line is not None else "unknown"), None
    segment = _segment(script, line, column)
    return ("mapped", _original(script, segment)) if segment else ("unmapped", None)


def place(script: Script | None, line: int | None, column: int | None) -> dict:
    if script is None:
        return {"state": "not_admitted", **UNKNOWN_PLACE}
    known = line is not None and script.sha256 is not None
    shown_map, original = _resolved(script, line if known else None, column)
    return {"state": "recorded", **UNKNOWN_PLACE, "url": script.url, "line": line, "column": column,
            "sha256": script.sha256, "map": shown_map, "original": original}


def _response_bytes(reply: dict) -> bytes | None:
    body = reply.get("body")
    if not isinstance(body, str):
        return None
    if reply.get("base64Encoded"):
        return inline_map("data:;base64," + body)
    return body.encode("utf-8", "surrogatepass")


class Scripts:
    def __init__(self, session: web_observe.Session):
        self.session = session
        self.known: dict[str, Script | None] = {}

    def get(self, script_id: str) -> Script | None:
        if script_id not in self.known:
            self.known[script_id] = self._load(script_id)
        return self.known[script_id]

    def _params(self, script_id: str) -> dict | None:
        self.session.pump()
        return next((p for p in self.session.observer.parsed if p.get("scriptId") == script_id), None)

    def _load(self, script_id: str) -> Script | None:
        params = self._params(script_id)
        if params is None:
            return None
        script = Script(web_observe.clean_url(params["url"]))
        text = self._source(script_id)
        if text is not None:
            self._fill(script, params, text)
        return script

    def _source(self, script_id: str) -> str | None:
        try:
            text = self.session.tab.send("Debugger.getScriptSource", {"scriptId": script_id}).get("scriptSource")
        except cdp.CdpError:
            return None
        return text if isinstance(text, str) else None

    def _fill(self, script: Script, params: dict, text: str) -> None:
        script.sha256 = hashlib.sha256(text.encode("utf-8", "surrogatepass")).hexdigest()
        script.starts = line_starts(text)
        ref = params.get("sourceMapURL") or web_observe.map_reference(text)
        script.map_state = "none"
        if ref:
            self._decode(script, self._map_bytes(ref, script.url))

    def _decode(self, script: Script, data: bytes | None) -> None:
        if data is None:
            script.map_state = "unavailable"
            return
        try:
            script.source_map = sourcemap.parse(data)
        except sourcemap.SourceMapError:
            script.map_state = "error"
            return
        script.map_state = "mapped"
        script.lines = mapped_lines(script.source_map)

    def _map_bytes(self, ref: str, url: str) -> bytes | None:
        if ref.startswith("data:"):
            return inline_map(ref)
        target = web_observe.join_url(url, ref)
        return self._loaded(web_observe.clean_url(target)) if target else None

    def _loaded(self, url: str) -> bytes | None:
        observer = self.session.observer
        for rid in observer.finished:
            record = observer.tx.get(rid)
            if record and record["url"] == url and record["failure"] is None:
                return self._body(rid)
        return None

    def _body(self, rid: str) -> bytes | None:
        try:
            reply = self.session.tab.send("Network.getResponseBody", {"requestId": rid})
        except cdp.CdpError:
            return None
        return _response_bytes(reply)

    def at_offset(self, script_id: str, offset: int) -> dict:
        script = self.get(script_id)
        if script is None or script.starts is None:
            return place(script, None, None)
        line = bisect.bisect_right(script.starts, offset) - 1
        return place(script, line, offset - script.starts[line])


def _valid_listener(item) -> bool:
    return isinstance(item, dict) and all(isinstance(item.get(key), kind) for key, kind in LISTENER_FIELDS)


def _calls(function: dict) -> int:
    ranges = function.get("ranges")
    first = ranges[0] if isinstance(ranges, list) and ranges and isinstance(ranges[0], dict) else {}
    count = first.get("count")
    return count if isinstance(count, int) else 0


def _start(function: dict) -> int | None:
    offset = function["ranges"][0].get("startOffset")
    return offset if isinstance(offset, int) and offset >= 0 else None


def _dicts(value) -> list[dict]:
    return [item for item in value if isinstance(item, dict)] if isinstance(value, list) else []


def _protocol(method: str, error: cdp.CdpError) -> ProbeFailure:
    return ProbeFailure("protocol", f"the browser command {method} failed with {error.code}")


class Probe:
    def __init__(self, session: web_observe.Session, request: Request):
        self.session = session
        self.request = request
        self.scripts = Scripts(session)
        self.omitted: Counter = Counter()
        self.steps: list[dict] = []
        self.error: dict | None = None
        self.element = "unknown"
        self.listeners: list[dict] = []
        self.action: dict | None = None

    def run(self) -> None:
        self.steps = web_observe.run_steps(self.session, self.session.plan.steps)
        error = self.steps[0]["error"]
        if error is not None and error["code"] not in web_observe.EVIDENCE_CODES:
            self.error = error
            return
        self._listen()
        if self.request.click:
            self._act()

    def send(self, method: str, params: dict | None = None) -> dict:
        try:
            return self.session.tab.send(method, params)
        except cdp.CdpError as e:
            raise _protocol(method, e) from None

    def _listen(self) -> None:
        try:
            self._listeners()
        except ProbeFailure as e:
            self.error = {"code": e.code, "message": str(e)}

    def _element(self) -> str | None:
        reply = self.send("Runtime.evaluate", {"expression": QUERY_JS % json.dumps(self.request.selector),
                                               "returnByValue": False})
        if "exceptionDetails" in reply:
            raise ProbeFailure("selector_invalid", "the page refused the selector")
        result = reply.get("result")
        found = result.get("objectId") if isinstance(result, dict) else None
        return found if isinstance(found, str) else None

    def _listeners(self) -> None:
        found = self._element()
        if found is None:
            self.element = "missing"
            raise ProbeFailure("element_missing", "no element matches the selector")
        items = self.send("DOMDebugger.getEventListeners", {"objectId": found}).get("listeners")
        self.element = "found"
        for item in items if isinstance(items, list) else []:
            self._add_listener(item)

    def _add_listener(self, item) -> None:
        if not _valid_listener(item):
            self.omitted["listener_invalid"] += 1
        elif len(self.listeners) >= MAX_LISTENERS:
            self.omitted["listener_limit"] += 1
        else:
            self.listeners.append(self._listener_row(item))

    def _listener_row(self, item: dict) -> dict:
        script = self.scripts.get(item["scriptId"])
        return {"type": item["type"][:NAME_LIMIT], "use_capture": item.get("useCapture") is True,
                "passive": item.get("passive") is True, "once": item.get("once") is True,
                "location": place(script, item["lineNumber"], item["columnNumber"])}

    def _act(self) -> None:
        self.action = {"kind": "click", "status": "failed", "error": None, "settle_ms": self.request.settle_ms,
                       "functions": None}
        try:
            self._covered_click()
        except ProbeFailure as e:
            self.action["error"] = {"code": e.code, "message": str(e)}

    def _covered_click(self) -> None:
        for method, params in (("Profiler.enable", None), ("Profiler.startPreciseCoverage", COVERAGE),
                               ("Profiler.takePreciseCoverage", None)):
            self.send(method, params)
        self._click()
        time.sleep(self.request.settle_ms / 1000)
        self.action["functions"] = self._functions(self._coverage())

    def _click(self) -> None:
        step = web_observe.run_step(self.session, len(self.steps), {"action": "click", "selector": self.request.selector})
        self.steps.append(step)
        self.action.update(status=step["status"], error=step["error"])

    def _coverage(self) -> list[dict]:
        taken = self.send("Profiler.takePreciseCoverage").get("result")
        self.send("Profiler.stopPreciseCoverage")
        return _dicts(taken)

    def _functions(self, scripts: list[dict]) -> list[dict]:
        rows: list[dict] = []
        for script in scripts:
            for function in _dicts(script.get("functions")):
                self._add_function(rows, script.get("scriptId"), function)
        return rows

    def _add_function(self, rows: list[dict], script_id, function: dict) -> None:
        calls = _calls(function)
        if calls <= 0:
            return
        if not isinstance(script_id, str) or self.scripts.get(script_id) is None:
            self.omitted["not_admitted"] += 1
        elif len(rows) >= MAX_FUNCTIONS:
            self.omitted["function_limit"] += 1
        else:
            rows.append(self._function_row(script_id, function, calls))

    def _function_row(self, script_id: str, function: dict, calls: int) -> dict:
        name = function.get("functionName")
        offset = _start(function)
        location = self.scripts.at_offset(script_id, offset) if offset is not None else place(None, None, None)
        return {"name": name[:NAME_LIMIT] if isinstance(name, str) and name else None, "calls": calls,
                "location": location}

    def locations(self) -> list[dict]:
        functions = (self.action or {}).get("functions") or []
        return [row["location"] for row in self.listeners + functions]


def _passed(probe: Probe, capture: dict) -> bool:
    action_ok = probe.action is None or (probe.action["status"] == "passed" and probe.action["functions"] is not None)
    return probe.error is None and probe.element == "found" and action_ok and web_observe.passed(capture, probe.steps)


def _mark_stored(probe: Probe, capture: dict) -> None:
    stored = {row["sha256"] for row in capture["scripts"]}
    for location in probe.locations():
        location["stored"] = location["sha256"] in stored


def _data(plan: web_observe.LivePlan, probe: Probe, capture: dict, disposed: bool) -> dict:
    _mark_stored(probe, capture)
    capture_id = capture["capture_id"]
    return {"listeners_id": capture_id, "task_id": plan.out.task_id, "created": task.now(),
            "capture": f"runs/{capture_id}/capture.json", "url": web_observe.clean_url(plan.steps[0]["url"]),
            "selector": probe.request.selector, "status": "passed" if _passed(probe, capture) else "failed",
            "error": probe.error, "element": probe.element, "listeners": probe.listeners, "action": probe.action,
            "omitted": dict(sorted(probe.omitted.items())), "teardown": {"disposed": disposed}}


def _body(rel: str, data: dict) -> bytes:
    errors = schema.validate(data, state.load_schema(KIND))
    if errors:
        raise state.SchemaFailure(f"{rel} fails {KIND}.schema.json: {'; '.join(errors[:5])}")
    body = redact.serialize(data)
    if len(body) > web_observe.ARTIFACT_LIMIT:
        raise web_observe.WebError("record_too_large", f"{rel} would hold {len(body)} bytes; "
                                   f"the limit is {web_observe.ARTIFACT_LIMIT}")
    return body


def _write(plan: web_observe.LivePlan, data: dict) -> tuple[str, dict]:
    record = web_observe.redacted(data, plan.out.declared, Counter(), Counter())
    rel = f"runs/{record['listeners_id']}/{RECORD}"
    body = _body(rel, record)
    with state.transition(plan.out.task):
        authority.record(plan.out.task, plan.out.c / rel, body)
    return rel, record


def _probed(plan: web_observe.LivePlan, request: Request, recorder: web_observe.Recorder,
            store: web_observe.Scripts) -> tuple[Probe, bool]:
    observer = web_observe.Observer(recorder)
    tab = web_observe.open_observed(plan.ws_url, plan.allow, plan.timeout, observer)
    with tab:
        probe = Probe(web_observe.Session(tab, recorder, observer, plan), request)
        probe.run()
        web_observe._final(probe.session, store)
    return probe, tab.disposed


def _session_probe(plan: web_observe.LivePlan, request: Request) -> tuple[Probe, dict, bool]:
    recorder = web_observe.Recorder("live", plan.origins, plan.allow.allows, web_observe.new_capture_id(),
                                    plan.out.declared)
    store = web_observe.Scripts(plan.out.c, recorder.capture_id)
    probe, disposed = _probed(plan, request, recorder, store)
    return probe, web_observe.write_capture(plan.out, recorder, store), disposed


def observe(plan: web_observe.LivePlan, request: Request) -> tuple[str, dict]:
    probe, capture, disposed = _session_probe(plan, request)
    return _write(plan, _data(plan, probe, capture, disposed))
