#!/usr/bin/env python3
from __future__ import annotations

import sys

if sys.version_info < (3, 11):
    print(f"recreate needs Python 3.11 or later; found {'.'.join(map(str, sys.version_info[:3]))}", file=sys.stderr)
    sys.exit(2)

import argparse  # noqa: E402
import importlib  # noqa: E402
from pathlib import Path  # noqa: E402

sys.dont_write_bytecode = True
LIBRARY = Path(__file__).resolve().parent.parent.parent / "skill-intake" / "scripts"
if not (LIBRARY / "intakelib" / "recreate").is_dir():
    print(f"recreate: the sibling skill-intake library is missing at {LIBRARY}", file=sys.stderr)
    sys.exit(2)
sys.path.insert(0, str(LIBRARY))

from intakelib.task import TaskError  # noqa: E402

COMMAND_PREFIX = "cmd_"


def commands() -> list[str]:
    folder = LIBRARY / "intakelib" / "recreate"
    return sorted(p.stem for p in folder.glob(f"{COMMAND_PREFIX}*.py"))


def chosen(argv: list[str]) -> list[str]:
    name = argv[0] if argv else ""
    module = COMMAND_PREFIX + name.replace("-", "_")
    every = commands()
    return [module] if "_" not in name and module in every else every


def parser(modules: list[str]) -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(prog="recreate", description="app-recreate: clean-room recreation of an application")
    sub = p.add_subparsers(dest="command", metavar="<command>")
    for module in modules:
        mod = importlib.import_module(f"intakelib.recreate.{module}")
        sp = sub.add_parser(module[len(COMMAND_PREFIX):].replace("_", "-"), help=mod.HELP)
        mod.add_arguments(sp)
        sp.set_defaults(_run=mod.run)
    return p


def dispatch(args: argparse.Namespace) -> int:
    try:
        return args._run(args)
    except TaskError as e:
        print(f"recreate: {e}", file=sys.stderr)
        return 2


def main(argv: list[str] | None = None) -> int:
    argv = sys.argv[1:] if argv is None else argv
    return run(parser(chosen(argv)), argv)


def run(p: argparse.ArgumentParser, argv: list[str]) -> int:
    args = p.parse_args(argv)
    if getattr(args, "_run", None):
        return dispatch(args)
    p.print_usage(sys.stderr)
    print("recreate: error: give a command", file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main())
