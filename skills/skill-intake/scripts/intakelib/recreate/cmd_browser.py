from __future__ import annotations

import json
import os
import shutil
import sys

from . import cdp

HELP = "drive the shared headless Chrome over CDP: probe, session-check, stop"
ENDPOINT_HELP = (
    f"loopback ws:// or http:// debugger URL; default: ${cdp.ENDPOINT_ENV}, "
    "then horch browser endpoint, then a standalone Chrome"
)


def add_arguments(p) -> None:
    sub = p.add_subparsers(dest="browser_action", metavar="<action>", required=True)
    probe = sub.add_parser("probe", help="resolve the debugger endpoint and print the Chrome version")
    probe.add_argument("--endpoint", help=ENDPOINT_HELP)
    probe.add_argument("--timeout", type=float, default=cdp.DEFAULT_TIMEOUT, help="seconds per step")
    probe.set_defaults(_action=_probe)
    check = sub.add_parser("session-check", help="load 1 allowed URL in 1 isolated tab and print its recording")
    check.add_argument("--endpoint", help=ENDPOINT_HELP)
    check.add_argument("--allow-origin", action="append", required=True, metavar="ORIGIN", help="scheme://host[:port]; repeat")
    check.add_argument("--url", required=True, help="the URL to load; its origin must be allowed")
    check.add_argument("--timeout", type=float, default=cdp.DEFAULT_TIMEOUT, help="seconds per step")
    check.set_defaults(_action=_session_check)
    stop = sub.add_parser("stop", help="stop the standalone Chrome that this skill started")
    stop.set_defaults(_action=_stop)


def run(args) -> int:
    try:
        report = args._action(args)
    except cdp.CdpError as e:
        print(f"recreate browser: {e}", file=sys.stderr)
        return 2 if e.caller_mistake else 1
    print(json.dumps(report, indent=2, sort_keys=True))
    return 0


def _standalone(timeout: float) -> str:
    chrome = cdp.find_chrome(os.environ)
    if chrome is None:
        raise cdp.CdpError("chrome_missing", f"no Google Chrome found; set {cdp.CHROME_ENV}")
    return cdp.launch_standalone(cdp.default_chrome_dir(os.environ), chrome, timeout)


def _endpoint(given: str | None, timeout: float) -> cdp.Endpoint:
    return cdp.resolve_endpoint(
        given,
        env=os.environ,
        horch=shutil.which("horch"),
        standalone=lambda: _standalone(timeout),
        timeout=timeout,
    )


def _probe(args) -> dict:
    found = _endpoint(args.endpoint, args.timeout)
    version = cdp.browser_version(found.ws_url, args.timeout)
    return {
        "source": found.source,
        "ws_url": found.ws_url,
        "browser": version.get("Browser"),
        "protocol": version.get("Protocol-Version"),
    }


def _session_check(args) -> dict:
    allow = cdp.Allowlist(args.allow_origin)
    allow.check(args.url)
    found = _endpoint(args.endpoint, args.timeout)
    with cdp.open_tab(found.ws_url, allow, args.timeout) as tab:
        tab.navigate(args.url)
        landed = tab.evaluate("location.href")
        recording = tab.recording()
    allow.check(landed)
    print(f"recreate browser: {len(recording['requests'])} requests recorded, {recording['excluded']} excluded", file=sys.stderr)
    return {
        "source": found.source,
        "context_id": tab.context_id,
        "disposed": tab.disposed,
        "url": cdp.strip_userinfo(landed),
        **recording,
    }


def _stop(args) -> dict:
    return {"stopped": cdp.stop_standalone(cdp.default_chrome_dir(os.environ))}
