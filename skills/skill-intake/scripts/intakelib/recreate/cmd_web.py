from __future__ import annotations

import argparse
import json
import math
import os
import shutil
import sys

from .. import task
from . import authority, cdp, redact, sourcemap, state, web_observe

MAX_TIMEOUT = 600.0
HELP = "observe a web app: live capture, scenario, HAR or bundle import, and source-map decoding"
ALLOW_HELP = "scheme://host[:port]; repeat for each allowed origin"
COUNTED = ("navigations", "dom", "console", "http", "websocket", "screenshots", "scripts")


def add_arguments(p) -> None:
    sub = p.add_subparsers(dest="web_action", metavar="<action>", required=True)
    for add in (_add_capture, _add_scenario, _add_har, _add_bundle, _add_sourcemap):
        add(sub)


def _add_capture(sub) -> None:
    capture = sub.add_parser("capture", help="load 1 allowed URL in 1 isolated tab and record what it does")
    _live(capture, _capture)
    capture.add_argument("--url", required=True, help="the URL to load; its origin must be allowed")
    capture.add_argument("--storage-seed", help="JSON {local:{}, session:{}} set before any page script runs")


def _add_scenario(sub) -> None:
    scenario = sub.add_parser("scenario", help="run declarative steps in 1 isolated tab with evidence per step")
    _live(scenario, _scenario)
    scenario.add_argument("--scenario", required=True, help="the scenario JSON file: name, steps, storage_seed")


def _add_har(sub) -> None:
    har = sub.add_parser("har", help="import a saved HAR file without Chrome")
    _task(har, _har)
    har.add_argument("--har", required=True, help="the HAR file to read")
    har.add_argument("--allow-origin", action="append", required=True, metavar="ORIGIN", help=ALLOW_HELP)


def _add_bundle(sub) -> None:
    bundle = sub.add_parser("bundle", help="import a local folder of JavaScript bundles and source maps")
    _task(bundle, _bundle)
    bundle.add_argument("--bundle", required=True, help="the folder to read")


def _add_sourcemap(sub) -> None:
    decode = sub.add_parser("sourcemap", help="decode 1 source map and print its sources")
    decode.add_argument("--map", required=True, help="the version 3 source map file")
    decode.add_argument("--generated", help="the generated file, to count the characters of each source")
    decode.set_defaults(_action=_sourcemap)


def _task(p, action) -> None:
    p.add_argument("--task", required=True, help="the task folder (C) that recreate acquire printed")
    p.add_argument("--secrets-file", help="declared secrets: a JSON list of strings, or 1 per line")
    p.set_defaults(_action=action)


def _live(p, action) -> None:
    _task(p, action)
    p.add_argument("--allow-origin", action="append", required=True, metavar="ORIGIN", help=ALLOW_HELP)
    p.add_argument("--endpoint", help="loopback ws:// or http:// debugger URL; default: the shared Chrome")
    p.add_argument("--timeout", type=_timeout, default=cdp.DEFAULT_TIMEOUT,
                   help=f"seconds per step, more than 0 and at most {MAX_TIMEOUT:g}")


def _timeout(text: str) -> float:
    try:
        value = float(text)
    except ValueError:
        value = math.nan
    if not (math.isfinite(value) and 0 < value <= MAX_TIMEOUT):
        raise argparse.ArgumentTypeError(f"must be a number of seconds, more than 0 and at most {MAX_TIMEOUT:g}")
    return value


def run(args) -> int:
    try:
        report, code = args._action(args)
    except (cdp.CdpError, web_observe.WebError, state.SchemaFailure) as e:
        return _fail(e)
    print(json.dumps(report, indent=2, sort_keys=True))
    print(_summary(report), file=sys.stderr)
    return code


def _fail(error: Exception) -> int:
    print(f"recreate web: {error}", file=sys.stderr)
    return 2 if getattr(error, "caller_mistake", False) else 1


def _summary(report: dict) -> str:
    if "capture_id" not in report:
        return f"decoded {report['segments']} segment(s) over {len(report['sources'])} source(s)"
    return (f"{report['source']} capture {report['capture_id']}: {report['status']}; "
            f"{report['coverage_unknowns']} coverage unknown(s); {report['excluded']} excluded")


def _report(capture: dict, status: str, scenario: str | None) -> dict:
    return {"capture_id": capture["capture_id"], "source": capture["source"], "status": status,
            "capture": f"runs/{capture['capture_id']}/capture.json", "scenario": scenario,
            "counts": {key: len(capture[key]) for key in COUNTED},
            "coverage_unknowns": len(capture["coverage_unknowns"]), "excluded": capture["excluded"],
            "redactions": capture["redaction"]["count"]}


def _standalone(timeout: float) -> str:
    chrome = cdp.find_chrome(os.environ)
    if chrome is None:
        raise cdp.CdpError("chrome_missing", f"no Google Chrome found; set {cdp.CHROME_ENV}")
    return cdp.launch_standalone(cdp.default_chrome_dir(os.environ), chrome, timeout)


def _ws_url(given: str | None, timeout: float) -> str:
    found = cdp.resolve_endpoint(given, env=os.environ, horch=shutil.which("horch"),
                                 standalone=lambda: _standalone(timeout), timeout=timeout)
    return found.ws_url


def _output(args) -> web_observe.Output:
    return web_observe.Output(state.load(args.task), redact.load_secrets_file(args.secrets_file))


def _task_origins(t) -> list[str] | None:
    if f"C/{task.MANIFEST}" not in authority.recorded(t):
        return None
    try:
        doc = json.loads(authority.check(t, t.c / task.MANIFEST))
    except authority.AuthorityRefused as e:
        raise web_observe.WebError("task_refused", str(e)) from None
    web = doc.get("web") if isinstance(doc, dict) else None
    origins = web.get("allowed_origins") if isinstance(web, dict) else None
    return [o for o in origins if isinstance(o, str)] if isinstance(origins, list) else None


def _check_task_origins(t, urls: list[str]) -> None:
    origins = _task_origins(t)
    if origins is None:
        return
    allowed = cdp.Allowlist(origins) if origins else None
    for url in urls:
        if allowed is None or not allowed.allows(url):
            raise web_observe.WebError("origin_refused", f"{url!r} is not in web.allowed_origins of the task")


def _plan(args, steps: list[dict], seed: dict | None) -> web_observe.LivePlan:
    allow = cdp.Allowlist(args.allow_origin)
    t = state.load(args.task)
    _check_task_origins(t, list(args.allow_origin) + [s["url"] for s in steps if s["action"] == "navigate"])
    out = web_observe.Output(t, redact.load_secrets_file(args.secrets_file))
    return web_observe.LivePlan(out, "", allow, list(args.allow_origin), steps, seed, args.timeout)


def _seed_file(path: str | None) -> dict | None:
    if path is None:
        return None
    doc = web_observe.read_json_input(path, web_observe.SCENARIO_LIMIT, "scenario_invalid")
    return web_observe.check_seed(doc)


def _capture(args) -> tuple[dict, int]:
    cdp.Allowlist(args.allow_origin).check(args.url)
    plan = _plan(args, [{"action": "navigate", "url": args.url}], _seed_file(args.storage_seed))
    plan.ws_url = _ws_url(args.endpoint, args.timeout)
    result = web_observe.observe_live(plan)
    passed = web_observe.passed(result.capture, result.steps)
    return _report(result.capture, "passed" if passed else "failed", None), 0 if passed else 1


def _scenario(args) -> tuple[dict, int]:
    allow = cdp.Allowlist(args.allow_origin)
    doc = web_observe.read_json_input(args.scenario, web_observe.SCENARIO_LIMIT, "scenario_invalid")
    name, steps, seed = web_observe.check_scenario(doc, allow)
    plan = _plan(args, steps, seed)
    plan.ws_url = _ws_url(args.endpoint, args.timeout)
    result = web_observe.observe_live(plan)
    record = web_observe.scenario_record(plan, name, result)
    rel = f"runs/{record['scenario_id']}/scenario.json"
    return _report(result.capture, record["status"], rel), 0 if record["status"] == "passed" else 1


def _har(args) -> tuple[dict, int]:
    allow = cdp.Allowlist(args.allow_origin)
    capture = web_observe.import_har(_output(args), args.har, allow, list(args.allow_origin))
    return _report(capture, "imported", None), 0


def _bundle(args) -> tuple[dict, int]:
    capture = web_observe.import_bundle(_output(args), args.bundle)
    return _report(capture, "imported", None), 0


def _sourcemap(args) -> tuple[dict, int]:
    decoded = sourcemap.parse(web_observe.read_input(args.map, sourcemap.MAX_MAP_BYTES + 1))
    generated = None
    if args.generated:
        generated = web_observe.read_input(args.generated, web_observe.SCRIPT_LIMIT).decode("utf-8", "replace")
    return sourcemap.summary(decoded, generated), 0
