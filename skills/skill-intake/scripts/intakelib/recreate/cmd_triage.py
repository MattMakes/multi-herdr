from __future__ import annotations

import sys

from .. import task
from . import app_triage

HELP = "run the application security triage and write the GATE 1 packet for the operator"
EXIT = {app_triage.AWAITING: 0, app_triage.ABORT: 4}


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the task dir that acquire printed")


def _report(packet: dict) -> None:
    sec = packet["security"]
    print(f"recreate triage: GATE 1 {packet['status']}, {len(sec['findings'])} finding(s), "
          f"{sec['malicious']} malicious, licence {packet['licence']['class']}", file=sys.stderr)
    for r in packet["reasons"]:
        print(f"recreate triage: abort reason: {r}", file=sys.stderr)
    if sec["acknowledge"]:
        print(f"recreate triage: the GATE 1 decision must acknowledge {', '.join(sec['acknowledge'])}",
              file=sys.stderr)


def run(args) -> int:
    try:
        packet = app_triage.run(app_triage.load_task(args.task))
    except task.TaskError as e:
        print(f"recreate triage: {e}", file=sys.stderr)
        return 2
    print(app_triage.packet_json(packet))
    _report(packet)
    return EXIT[packet["status"]]
