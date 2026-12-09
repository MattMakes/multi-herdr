from __future__ import annotations

import argparse
import json
import sys

from ..task import TaskError
from . import redact, runner, state

HELP = "run the outside app once in an OS sandbox, in its own folder C/runs/<run-id>/"
SECRETS_HELP = "a file of declared secrets (a JSON list, or 1 per line) to redact from the run.json tails"


def _add_direct_arguments(p) -> None:
    p.add_argument("--timeout", type=float, help=f"wall-clock seconds (default {runner.DEFAULT_TIMEOUT:g})")
    p.add_argument("--max-output-bytes", type=int, help=f"bytes kept per stream (default {runner.DEFAULT_OUTPUT})")
    p.add_argument("--loopback-port", type=int, action="append",
                   help="permit 127.0.0.1 traffic to this port only (macOS; repeat it for each port)")
    p.add_argument("--workdir", help="the start folder, relative to C/quarantine/ (default: the run's cwd/)")
    p.add_argument("command", nargs=argparse.REMAINDER, help="-- <program> [args...] (direct runs)")


def add_arguments(p) -> None:
    p.add_argument("--probe", action="store_true",
                   help="print which observation mode works here (direct or brokered) and exit")
    p.add_argument("--task", help="the task folder (C) that recreate acquire printed")
    p.add_argument("--plan", help="a controller run: an observation plan file directly in C/runs/")
    p.add_argument("--plan-sha256", help="the plan digest that recreate next shows with the observe-run step")
    p.add_argument("--secrets-file", help=SECRETS_HELP)
    _add_direct_arguments(p)


def _command(args) -> list[str]:
    return args.command[1:] if args.command[:1] == ["--"] else args.command


def _direct_request(args) -> runner.Request:
    if args.plan_sha256 is not None:
        raise TaskError("refused: --plan-sha256 belongs to a --plan run")
    timeout = runner.DEFAULT_TIMEOUT if args.timeout is None else args.timeout
    limit = runner.DEFAULT_OUTPUT if args.max_output_bytes is None else args.max_output_bytes
    return runner.make_request(_command(args), timeout, limit, args.loopback_port or [], args.workdir)


def _plan_request(args, t) -> runner.Request:
    flags = (args.timeout, args.max_output_bytes, args.loopback_port, args.workdir)
    if _command(args) or any(flag is not None for flag in flags):
        raise TaskError("refused: a --plan run takes its command and limits from the plan only")
    if args.plan_sha256 is None:
        raise TaskError("refused: a --plan run needs --plan-sha256, the plan digest that recreate next shows; "
                        "run the exact observe-run command of recreate next")
    return runner.plan_request(t, args.plan, args.plan_sha256)


def _summary(record: dict) -> str:
    if record["status"] == "refused":
        return f"recreate: refused: {record['reason']}"
    return (f"run {record['run_id']}: {record['status']}, exit {record['exit_code']}, "
            f"cleanup {record['cleanup']['status']}")


def _observe(args) -> int:
    t = state.load(args.task)
    request = _direct_request(args) if args.plan is None else _plan_request(args, t)
    code, record = runner.observe(t, request, redact.load_secrets_file(args.secrets_file))
    print(json.dumps(record, indent=2))
    print(_summary(record), file=sys.stderr)
    return code


def run(args) -> int:
    if args.probe:
        print(json.dumps(runner.probe_nested_sandbox(), indent=2))
        return 0
    if not args.task:
        raise TaskError("give --task <task folder>, or --probe")
    return _observe(args)
