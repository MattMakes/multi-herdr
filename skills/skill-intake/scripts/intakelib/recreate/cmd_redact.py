from __future__ import annotations

import json
import sys
from pathlib import Path

from . import redact, runner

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


def run(args) -> int:
    t = runner.load_task(args.task)
    source = runner.relative_to(t.c, args.input)
    target = runner.relative_to(t.c, args.output)
    declared = redact.load_secrets(Path(args.secrets_file).read_bytes()) if args.secrets_file else []
    fmt = args.format
    if fmt == "auto" and Path(source).suffix.lower() not in JSON_SUFFIXES:
        fmt = "text"
    data, used, result = redact.artifact(runner.read_under(t.c, source, INPUT_LIMIT), fmt, declared)
    runner.write_under(t.c, target, data)
    report = {"input": source, "output": target, "format": used, "redactions": sum(result.kinds.values()),
              "kinds": dict(sorted(result.kinds.items())), "suppressed": result.suppressed}
    print(json.dumps(report, indent=2))
    note = "; output suppressed" if result.suppressed else ""
    print(f"redacted {report['redactions']} span(s) of {source} into {target}{note}", file=sys.stderr)
    return 0
