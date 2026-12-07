from __future__ import annotations

import json
import sys
from pathlib import Path

from . import redact, runner, state

HELP = "redact credentials and declared secrets from a JSON or text observation artifact on C"
INPUT_LIMIT = 64 << 20
JSON_SUFFIXES = (".json", ".har")


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the task folder (C) that recreate acquire printed")
    p.add_argument("--input", required=True, help="the artifact to read, inside C")
    p.add_argument("--output", required=True, help="the file to write, inside C (it can be the input)")
    p.add_argument("--format", choices=("auto", "text", "json"), default="auto",
                   help="auto reads .json and .har as JSON when they parse, and all else as text")
    p.add_argument("--secrets-file", help="declared secrets: a JSON list of strings, or 1 per line")


def _format(requested: str, source: str) -> str:
    if requested == "auto" and Path(source).suffix.lower() not in JSON_SUFFIXES:
        return "text"
    return requested


def _report(source: str, target: str, result: redact.Result) -> dict:
    return {"input": source, "output": target, "format": result.format, "redactions": sum(result.kinds.values()),
            "kinds": dict(sorted(result.kinds.items())), "suppressed": result.suppressed}


def _redact_file(c: Path, source: str, target: str, requested: str, declared: list[str]) -> dict:
    result = redact.artifact(runner.read_under(c, source, INPUT_LIMIT), _format(requested, source), declared)
    runner.write_under(c, target, result.data)
    return _report(source, target, result)


def _summary(report: dict) -> str:
    note = "; output suppressed" if report["suppressed"] else ""
    return f"redacted {report['redactions']} span(s) of {report['input']} into {report['output']}{note}"


def run(args) -> int:
    t = state.load(args.task)
    source = runner.relative_to(t.c, args.input)
    target = runner.relative_to(t.c, args.output)
    report = _redact_file(t.c, source, target, args.format, redact.load_secrets_file(args.secrets_file))
    print(json.dumps(report, indent=2))
    print(_summary(report), file=sys.stderr)
    return 0
