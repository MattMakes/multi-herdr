from __future__ import annotations

import argparse
import json
import os
import shutil
import sys

from . import cdp, redact

SHOWN_LIMIT = 400
HELP = "drive the shared headless Chrome over CDP: probe, session-check, stop"
ENDPOINT_HELP = (
    f"loopback ws:// or http:// debugger URL; default: ${cdp.ENDPOINT_ENV}, "
    "then horch browser endpoint, then a standalone Chrome"
)


def add_arguments(p) -> None:
    sub = p.add_subparsers(dest="browser_action", metavar="<action>", required=True)
    probe = sub.add_parser("probe", help="resolve the debugger endpoint and print the Chrome version")
    _add_endpoint(probe, _probe)
    check = sub.add_parser("session-check", help="load 1 allowed URL in 1 isolated tab and print its recording")
    _add_endpoint(check, _session_check)
    check.add_argument("--allow-origin", action="append", required=True, metavar="ORIGIN", help="scheme://host[:port]; repeat")
    check.add_argument("--url", required=True, help="the URL to load; its origin must be allowed")
    sub.add_parser("stop", help="stop the standalone Chrome that this skill started").set_defaults(_action=_stop)


def _seconds(text: str) -> float:
    try:
        return cdp.check_timeout(float(text))
    except (ValueError, cdp.CdpError):
        raise argparse.ArgumentTypeError(f"give a number of seconds above 0 and at most {cdp.MAX_TIMEOUT:g}") from None


def _add_endpoint(p, action) -> None:
    p.add_argument("--endpoint", help=ENDPOINT_HELP)
    p.add_argument("--timeout", type=_seconds, default=cdp.DEFAULT_TIMEOUT, help="seconds per step")
    p.set_defaults(_action=action)


def run(args) -> int:
    try:
        report = args._action(args)
    except cdp.CdpError as e:
        print(f"recreate browser: {_diagnostic(e)}", file=sys.stderr)
        return 2 if e.caller_mistake else 1
    print(json.dumps(report, indent=2, sort_keys=True))
    return 0


def _diagnostic(error: cdp.CdpError) -> str:
    text = redact.artifact(str(error).encode("utf-8", "replace"), "text", []).data.decode("utf-8", "replace")
    return "".join(c if c.isprintable() else "?" for c in text[:SHOWN_LIMIT])


def _standalone(timeout: float) -> str:
    chrome = cdp.installed_chrome(os.environ)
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


def _final_recording(tab: cdp.Tab) -> dict:
    if not tab.disposed:
        raise cdp.CdpError("teardown", "Chrome did not confirm that it disposed the tab context; the recording is not final")
    return tab.recording()


def _visit(ws_url: str, allow: cdp.Allowlist, url: str, timeout: float) -> tuple[cdp.Tab, object, dict]:
    with cdp.open_tab(ws_url, allow, timeout) as tab:
        tab.refuse_open_popups()
        tab.navigate(url)
        landed = tab.evaluate("location.href")
    recording = _final_recording(tab)
    allow.check(landed)
    if recording["blocked"]:
        raise cdp.CdpError("origin_refused", f"the page tried {recording['blocked']} navigations outside the origin allowlist")
    return tab, landed, recording


def _session_check(args) -> dict:
    allow = cdp.Allowlist(args.allow_origin)
    allow.check(args.url)
    found = _endpoint(args.endpoint, args.timeout)
    tab, landed, recording = _visit(found.ws_url, allow, args.url, args.timeout)
    print(f"recreate browser: {len(recording['requests'])} requests recorded, {recording['excluded']} excluded", file=sys.stderr)
    summary = {"source": found.source, "context_id": tab.context_id, "disposed": tab.disposed}
    return {**summary, "url": cdp.strip_userinfo(landed), **recording}


def _stop(args) -> dict:
    return {"stopped": cdp.stop_standalone(cdp.default_chrome_dir(os.environ), cdp.find_chrome(os.environ))}
