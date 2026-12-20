#!/usr/bin/env python3
import argparse
import json
from pathlib import Path
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))

import config
from guard import guard, worse_lines
from report import render_report
from sweep_one import scan, scan_table, sweep_one
from sweep_two import sweep_two
from workspace import InputError, git_root, require_file


class OneLineParser(argparse.ArgumentParser):
    def error(self, message):
        raise InputError(message)


def main(argv):
    try:
        args = build_parser().parse_args(argv)
        return args.run(args)
    except InputError as error:
        print(f"humanize_code: error: {error}", file=sys.stderr)
        return 2


def build_parser():
    parser = OneLineParser(prog="humanize_code.py")
    commands = parser.add_subparsers(dest="command", required=True)
    scan_parser = commands.add_parser("scan")
    scan_parser.add_argument("--scope", nargs="+", required=True)
    scan_parser.add_argument("--top", type=int, default=config.DEFAULT_TOP)
    scan_parser.add_argument("--json", action="store_true")
    scan_parser.set_defaults(run=run_scan)
    sweep1_parser = commands.add_parser("sweep1")
    sweep1_parser.add_argument("--file", required=True)
    sweep1_parser.add_argument("--scope", nargs="+", required=True)
    sweep1_parser.add_argument("--out", required=True)
    sweep1_parser.set_defaults(run=run_sweep1)
    sweep2_parser = commands.add_parser("sweep2")
    sweep2_parser.add_argument("--sweep1", required=True)
    sweep2_parser.add_argument("--repo", required=True)
    sweep2_parser.add_argument("--out", required=True)
    sweep2_parser.add_argument("--max-commits", type=int, default=config.DEFAULT_MAX_COMMITS)
    sweep2_parser.set_defaults(run=run_sweep2)
    report_parser = commands.add_parser("report")
    report_parser.add_argument("--sweep2", required=True)
    report_parser.add_argument("--out", required=True)
    report_parser.set_defaults(run=run_report)
    guard_parser = commands.add_parser("guard")
    guard_parser.add_argument("--before", required=True)
    guard_parser.add_argument("--after", required=True)
    guard_parser.add_argument("--scope", nargs="+", default=[])
    guard_parser.add_argument("--out", required=True)
    guard_parser.set_defaults(run=run_guard)
    return parser


def run_scan(args):
    result = scan(args.scope, git_root(args.scope[0]), args.top)
    sys.stdout.write(json_text(result) if args.json else scan_table(result))
    return 0


def run_sweep1(args):
    write_text(args.out, json_text(sweep_one(args.file, args.scope, git_root(args.file))))
    return 0


def run_sweep2(args):
    if args.max_commits < 1:
        raise InputError("--max-commits must be 1 or more")
    write_text(args.out, json_text(sweep_two(read_output(args.sweep1, "sweep1"), args.repo, args.max_commits)))
    return 0


def run_report(args):
    write_text(args.out, render_report(read_output(args.sweep2, "sweep2")))
    return 0


def run_guard(args):
    result = guard(args.before, args.after, args.scope, git_root(args.after))
    write_text(args.out, json_text(result))
    sys.stdout.write(worse_lines(result))
    return 1 if result["worse"] else 0


def read_output(path, command):
    try:
        data = json.loads(require_file(path).read_text())
    except (json.JSONDecodeError, UnicodeDecodeError):
        raise InputError(f"not a JSON file: {path}") from None
    if not isinstance(data, dict) or data.get("command") != command:
        raise InputError(f"not a {command} output: {path}")
    return data


def json_text(data):
    return json.dumps(data, indent=2, sort_keys=True) + "\n"


def write_text(path, text):
    Path(path).parent.mkdir(parents=True, exist_ok=True)
    Path(path).write_text(text)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
