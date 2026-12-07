from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

from ..task import TaskError
from . import redact, runner

HELP = "run the outside app once in an OS sandbox, in its own folder C/runs/<run-id>/"
SECRETS_HELP = "a file of declared secrets (a JSON list, or 1 per line) to redact from the run.json tails"


def add_arguments(p) -> None:
    p.add_argument("--probe", action="store_true",
                   help="print which observation mode works here (direct or brokered) and exit")
    p.add_argument("--task", help="the task folder (C) that recreate acquire printed")
    p.add_argument("--plan", help="a controller run: an observation plan file directly in C/runs/")
    p.add_argument("--timeout", type=float, help=f"wall-clock seconds (default {runner.DEFAULT_TIMEOUT:g})")
    p.add_argument("--max-output-bytes", type=int, help=f"bytes kept per stream (default {runner.DEFAULT_OUTPUT})")
    p.add_argument("--allow-loopback", action="store_true", help="permit 127.0.0.1 traffic (macOS)")
    p.add_argument("--workdir", help="the start folder, relative to C/quarantine/ (default: the run's cwd/)")
    p.add_argument("--secrets-file", help=SECRETS_HELP)
    p.add_argument("command", nargs=argparse.REMAINDER, help="-- <program> [args...] (direct runs)")


def _request(args, t) -> runner.Request:
    command = args.command[1:] if args.command[:1] == ["--"] else args.command
    if args.plan is None:
        return runner.make_request(command, runner.DEFAULT_TIMEOUT if args.timeout is None else args.timeout,
                                   runner.DEFAULT_OUTPUT if args.max_output_bytes is None else args.max_output_bytes,
                                   args.allow_loopback, args.workdir)
    flags = (command, args.timeout, args.max_output_bytes, args.allow_loopback, args.workdir)
    if any(flags):
        raise TaskError("refused: a --plan run takes its command and limits from the plan only")
    return runner.plan_request(t, args.plan)


def run(args) -> int:
    if args.probe:
        print(json.dumps(runner.probe_nested_sandbox(), indent=2))
        return 0
    if not args.task:
        raise TaskError("give --task <task folder>, or --probe")
    t = runner.load_task(args.task)
    request = _request(args, t)
    declared = redact.load_secrets(Path(args.secrets_file).read_bytes()) if args.secrets_file else []
    code, record = runner.observe(t, request, declared)
    print(json.dumps(record, indent=2))
    if record["status"] == "refused":
        print(f"recreate: refused: {record['reason']}", file=sys.stderr)
    else:
        print(f"run {record['run_id']}: {record['status']}, exit {record['exit_code']}, "
              f"cleanup {record['cleanup']['status']}", file=sys.stderr)
    return code
