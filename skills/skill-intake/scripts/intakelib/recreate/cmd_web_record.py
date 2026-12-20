from __future__ import annotations

import argparse
import json
import os
import shutil
import sys

from . import cdp, redact, state, web_observe, web_record

HELP = "record a web app while the operator works in 1 isolated tab for a chosen number of seconds"
MAX_SECONDS = 1800


def window_seconds(text: str) -> int:
    try:
        value = int(text, 10)
    except ValueError:
        value = 0
    if not 1 <= value <= MAX_SECONDS:
        raise argparse.ArgumentTypeError(f"must be a whole number of seconds from 1 to {MAX_SECONDS}")
    return value


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the web task folder (C) that recreate acquire printed")
    p.add_argument("--allow-origin", action="append", required=True, metavar="ORIGIN",
                   help="scheme://host[:port]; repeat for each allowed origin")
    p.add_argument("--url", required=True, help="the URL to load first; its origin must be allowed")
    p.add_argument("--seconds", type=window_seconds, required=True,
                   help=f"how long the operator works in the tab, 1 to {MAX_SECONDS}")
    p.add_argument("--secrets-file", required=True,
                   help="what the operator types that is secret: a JSON list of strings, or 1 per line; [] for none")
    p.add_argument("--endpoint", help="loopback ws:// or http:// debugger URL of a Chrome with a window")
    p.add_argument("--timeout", type=float, default=cdp.DEFAULT_TIMEOUT, help="seconds per browser step")


def _standalone(timeout: float) -> str:
    chrome = cdp.find_chrome(os.environ)
    if chrome is None:
        raise cdp.CdpError("chrome_missing", f"no Google Chrome found; set {cdp.CHROME_ENV}")
    return cdp.launch_standalone(cdp.default_chrome_dir(os.environ), chrome, timeout)


def _ws_url(given: str | None, timeout: float) -> str:
    found = cdp.resolve_endpoint(given, env=os.environ, horch=shutil.which("horch"),
                                 standalone=lambda: _standalone(timeout), timeout=timeout)
    return found.ws_url


def _plan(args, window: web_record.Window) -> web_observe.LivePlan:
    timeout = cdp.check_timeout(args.timeout)
    declared = redact.load_secrets_file(args.secrets_file)
    t = state.load(args.task)
    web_record.check_origins(t, list(args.allow_origin), window.url)
    out = web_observe.Output(t, declared)
    return web_observe.LivePlan(out, "", cdp.Allowlist(args.allow_origin), list(args.allow_origin),
                                web_record.steps(window), None, timeout)


def _summary(doc: dict) -> str:
    return (f"web-record {doc['record_id']}: {doc['status']} after a {doc['seconds']} s window; "
            f"{doc['coverage_unknowns']} coverage unknown(s)")


def _fail(error: Exception) -> int:
    print(f"recreate web-record: {error}", file=sys.stderr)
    return 2 if getattr(error, "caller_mistake", False) else 1


def _recorded(args) -> dict:
    window = web_record.Window(args.url, args.seconds)
    plan = _plan(args, window)
    plan.ws_url = _ws_url(args.endpoint, plan.timeout)
    return web_record.observe(plan, window)


def _report(doc: dict) -> int:
    print(json.dumps({"record": doc["record"], "capture": doc["capture"], "status": doc["status"]}, indent=2))
    print(_summary(doc), file=sys.stderr)
    return 0 if doc["status"] == "passed" else 1


def run(args) -> int:
    try:
        doc = _recorded(args)
    except (cdp.CdpError, web_observe.WebError, state.SchemaFailure) as e:
        return _fail(e)
    return _report(doc)
