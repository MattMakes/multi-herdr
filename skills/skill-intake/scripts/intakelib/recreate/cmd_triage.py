from __future__ import annotations

import sys

from .. import task
from . import app_triage, state

HELP = "run the application security triage and write the GATE 1 packet for the operator"
EXIT = {app_triage.AWAITING: 0, app_triage.ABORT: 4}


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the task dir that acquire printed")


def _gaps(packet: dict) -> None:
    cov = packet["coverage"]
    if not cov["complete"]:
        print(f"recreate triage: the assessment is incomplete: {len(cov['submodules'])} submodule(s) not "
              f"acquired, {len(cov['unread'])} file(s) unread, {len(cov['unscanned'])} file(s) not scanned, "
              f"{len(cov['manifest_errors'])} manifest(s) not parsed", file=sys.stderr)


def _graph(packet: dict) -> None:
    if not packet["cycles"]["graph"]:
        print("recreate triage: no graph of the current capability list; GATE 1 refuses an approval: "
              f"{app_triage.GRAPH_HINT}", file=sys.stderr)


def _digest(packet: dict, digest: str) -> None:
    if packet["status"] == app_triage.AWAITING:
        print(f"recreate triage: copy this line into the GATE 1 decision file: \"packet_sha256\": \"{digest}\"",
              file=sys.stderr)


def _held(sec: dict) -> None:
    ids = [f["id"] for f in sec["findings"] if "held" in f]
    if ids:
        print(f"recreate triage: {len(ids)} malicious finding(s) of test, fixture or tooling files are "
              f"held for acknowledgement: {', '.join(ids)}", file=sys.stderr)


def _report(packet: dict) -> None:
    sec = packet["security"]
    print(f"recreate triage: GATE 1 {packet['status']}, {len(sec['findings'])} finding(s), "
          f"{app_triage.malicious_total(packet)} malicious, licence {packet['licence']['class']}", file=sys.stderr)
    for r in packet["reasons"]:
        print(f"recreate triage: abort reason: {r}", file=sys.stderr)
    if sec["acknowledge"]:
        print(f"recreate triage: the GATE 1 decision must acknowledge {', '.join(sec['acknowledge'])}",
              file=sys.stderr)
    _held(sec)
    _gaps(packet)
    _graph(packet)


def run(args) -> int:
    try:
        packet, digest = app_triage.run(state.load(args.task))
    except task.TaskError as e:
        print(f"recreate triage: {e}", file=sys.stderr)
        return 2
    print(app_triage.packet_json(packet, digest))
    _report(packet)
    _digest(packet, digest)
    return EXIT[packet["status"]]
