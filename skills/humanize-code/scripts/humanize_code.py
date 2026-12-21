#!/usr/bin/env python3
import argparse
from contextlib import suppress
import json
from pathlib import Path
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))

import config
from guard import guard, worse_lines
from report import render_report
from sweep_one import scan, scan_table, sweep_one
from sweep_two import repository_root, sweep_two
from unchanged_tests import changed_tests
from workspace import fail, git_root, require_file


LANES = ("A", "S", "C")


class OneLineParser(argparse.ArgumentParser):
    def error(self, message):
        fail(message)


def main(argv):
    args = build_parser().parse_args(argv)
    return args.run(args)


def build_parser():
    parser = OneLineParser(prog="humanize_code.py")
    commands = parser.add_subparsers(dest="command", required=True)
    for name, add_arguments in COMMANDS.items():
        add_arguments(commands.add_parser(name))
    return parser


def scan_arguments(parser):
    parser.add_argument("--scope", nargs="+", required=True)
    parser.add_argument("--top", type=int, default=config.DEFAULT_TOP)
    parser.add_argument("--json", action="store_true")
    parser.set_defaults(run=run_scan)


def sweep1_arguments(parser):
    parser.add_argument("--file", required=True)
    parser.add_argument("--scope", nargs="+", required=True)
    parser.add_argument("--out", required=True)
    parser.set_defaults(run=run_sweep1)


def sweep2_arguments(parser):
    parser.add_argument("--sweep1", required=True)
    parser.add_argument("--repo", required=True)
    parser.add_argument("--out", required=True)
    parser.add_argument("--max-commits", type=int, default=config.DEFAULT_MAX_COMMITS)
    parser.set_defaults(run=run_sweep2)


def report_arguments(parser):
    parser.add_argument("--input", nargs="+", action="extend", required=True)
    parser.add_argument("--out", required=True)
    parser.set_defaults(run=run_report)


def guard_arguments(parser):
    parser.add_argument("--before", required=True)
    parser.add_argument("--after", required=True)
    parser.add_argument("--scope", nargs="+", default=[])
    parser.add_argument("--out", required=True)
    parser.set_defaults(run=run_guard)


def verify_tests_arguments(parser):
    parser.add_argument("--repo", required=True)
    parser.add_argument("--base", required=True)
    parser.set_defaults(run=run_verify_tests)


def run_verify_tests(args):
    refused = changed_tests(repository_root(args.repo), args.base)
    sys.stdout.write("".join(f"changed test: {path}\n" for path in refused))
    return 1 if refused else 0


def run_scan(args):
    result = scan(args.scope, git_root(args.scope[0]), args.top)
    sys.stdout.write(json_text(result) if args.json else scan_table(result))
    return 0


def run_sweep1(args):
    write_text(args.out, json_text(sweep_one(args.file, args.scope, git_root(args.file))))
    return 0


def run_sweep2(args):
    if args.max_commits < 1:
        fail("--max-commits must be 1 or more")
    write_text(args.out, json_text(sweep_two(read_output(args.sweep1, "sweep1"), args.repo, args.max_commits)))
    return 0


def run_report(args):
    outputs = [read_lane_output(path) for path in args.input]
    lanes = [output["lane"] for output in outputs]
    if len(set(lanes)) < len(lanes):
        fail(f"2 inputs of 1 lane: {', '.join(sorted(lanes))}")
    write_text(args.out, render_report(outputs))
    return 0


def run_guard(args):
    result = guard(args.before, args.after, args.scope, git_root(args.after))
    write_text(args.out, json_text(result))
    sys.stdout.write(worse_lines(result))
    return 1 if result["worse"] else 0


def read_lane_output(path):
    data = read_json_file(path)
    is_lane = isinstance(data, dict) and isinstance(data.get("candidates"), list)
    lane = data.get("lane") if is_lane else None
    is_shape_evidence = lane != "S" or data.get("command") == "sweep2"
    return data if lane in LANES and is_shape_evidence else fail(f"not the output of sweep2 or a lane analyser: {path}")


def read_output(path, command):
    data = read_json_file(path)
    is_output = isinstance(data, dict) and data.get("command") == command
    return data if is_output else fail(f"not a {command} output: {path}")


def read_json_file(path):
    text = require_file(path).read_text(errors="replace")
    with suppress(json.JSONDecodeError):
        return json.loads(text)
    return None


def json_text(data):
    return json.dumps(data, indent=2, sort_keys=True) + "\n"


def write_text(path, text):
    Path(path).parent.mkdir(parents=True, exist_ok=True)
    Path(path).write_text(text)


COMMANDS = {
    "scan": scan_arguments,
    "sweep1": sweep1_arguments,
    "sweep2": sweep2_arguments,
    "report": report_arguments,
    "guard": guard_arguments,
    "verify_tests_unchanged": verify_tests_arguments,
}

if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
