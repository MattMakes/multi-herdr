from __future__ import annotations

import json
import sys

from . import cdp, cmd_web, state, web_listeners, web_observe

HELP = "list the event listeners of 1 element, and the functions that 1 click runs, with script locations"
DEFAULT_SETTLE_MS = 250


def add_arguments(p) -> None:
    _add_target(p)
    _add_session(p)


def _add_target(p) -> None:
    p.add_argument("--task", required=True, help="the task folder (C) that recreate acquire --web printed")
    p.add_argument("--url", required=True, help="the page to load; its origin must be allowed")
    p.add_argument("--selector", required=True, help="a CSS selector; the first element that matches it is inspected")
    p.add_argument("--click", action="store_true", help="also click the element and list the functions that ran")
    p.add_argument("--settle-ms", type=int, default=DEFAULT_SETTLE_MS,
                   help=f"milliseconds to wait after the click, 0 to {web_listeners.MAX_SETTLE_MS}")


def _add_session(p) -> None:
    p.add_argument("--allow-origin", action="append", required=True, metavar="ORIGIN", help=cmd_web.ALLOW_HELP)
    p.add_argument("--secrets-file", help="declared secrets: a JSON list of strings, or 1 per line")
    p.add_argument("--endpoint", help="loopback ws:// or http:// debugger URL; default: the shared Chrome")
    p.add_argument("--timeout", type=cmd_web._timeout, default=cdp.DEFAULT_TIMEOUT,
                   help=f"seconds per step, more than 0 and at most {cmd_web.MAX_TIMEOUT:g}")


def _observe(args) -> tuple[str, dict]:
    web_listeners.check_request(args.selector, args.settle_ms)
    cdp.Allowlist(args.allow_origin).check(args.url)
    plan = cmd_web._plan(args, [{"action": "navigate", "url": args.url}], None)
    plan.ws_url = cmd_web._ws_url(args.endpoint, args.timeout)
    request = web_listeners.Request(args.selector, args.click, args.settle_ms)
    return web_listeners.observe(plan, request)


def _report(rel: str, record: dict) -> dict:
    action = record["action"]
    return {"listeners_id": record["listeners_id"], "record": rel, "capture": record["capture"],
            "status": record["status"], "element": record["element"], "listeners": len(record["listeners"]),
            "functions": len(action["functions"] or []) if action else None, "omitted": record["omitted"]}


def run(args) -> int:
    try:
        rel, record = _observe(args)
    except (cdp.CdpError, web_observe.WebError, state.SchemaFailure) as e:
        return cmd_web._fail(e)
    report = _report(rel, record)
    print(json.dumps(report, indent=2, sort_keys=True))
    print(f"recreate web-listeners: {report['status']}; {report['listeners']} listener(s); "
          f"{report['functions']} function(s) ran", file=sys.stderr)
    return 0 if record["status"] == "passed" else 1
