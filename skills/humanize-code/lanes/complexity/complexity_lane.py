import argparse
import json
import os
import shutil
import subprocess
import sys
from itertools import groupby
from operator import itemgetter
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))

from workspace import adapter_for

CLI =Path("code/cli/dist/index.js")
NO_SOURCES = "No source files found matching the provided patterns"

CONFIG_SEARCH_PLACES = (
    "package.json",
    ".static-analysisrc",
    ".static-analysisrc.json",
    ".static-analysisrc.yaml",
    ".static-analysisrc.yml",
    ".static-analysisrc.js",
    ".static-analysisrc.ts",
    ".static-analysisrc.cjs",
    ".static-analysisrc.mjs",
    ".config/static-analysisrc",
    ".config/static-analysisrc.json",
    ".config/static-analysisrc.yaml",
    ".config/static-analysisrc.yml",
    ".config/static-analysisrc.js",
    ".config/static-analysisrc.ts",
    ".config/static-analysisrc.cjs",
    ".config/static-analysisrc.mjs",
    "static-analysis.config.js",
    "static-analysis.config.ts",
    "static-analysis.config.cjs",
    "static-analysis.config.mjs",
)

FIRST_STRATEGY = {
    "cyclomaticComplexity": "Extract method",
    "essentialComplexity": "Consolidate early returns",
    "moduleDesignComplexity": "Extract and delegate",
    "globalDataComplexity": "Parameterize",
    "specifiedDataComplexity": "Split by concern",
    "peakLiveVariables": "Extract helper functions",
    "variableSpan": "Move definitions closer to use",
    "abcScore": "Extract data setup into builder/factory functions",
    "scopeDepthWeightedLoc": "Early return / guard clause",
    "scopeDepthRatio": "Early return / guard clause",
    "halsteadVolume": "Reduce function length",
    "halsteadDifficulty": "Reduce operand reuse",
    "halsteadEffort": "Reduce function length",
    "maintainabilityIndex": "Reduce Halstead Volume",
}


def main(argv):
    args = parse_arguments(argv)
    return args.command(args)


def parse_arguments(argv):
    parser = argparse.ArgumentParser(prog="complexity_lane.py")
    commands = parser.add_subparsers(required=True)
    add_analyze_command(commands)
    add_doctor_command(commands)
    return parser.parse_args(argv)


def add_analyze_command(commands):
    analyze_parser = commands.add_parser("analyze")
    analyze_parser.add_argument("--file", action="append", required=True)
    analyze_parser.add_argument("--out", required=True)
    analyze_parser.add_argument("--config")
    analyze_parser.add_argument("--analyser")
    analyze_parser.set_defaults(command=analyze)


def add_doctor_command(commands):
    doctor_parser = commands.add_parser("doctor")
    doctor_parser.add_argument("--analyser")
    doctor_parser.set_defaults(command=doctor)


def analyze(args):
    candidates = lane_candidates(args)
    report = {"lane": "C", "candidates": candidates}
    Path(args.out).write_text(json.dumps(report, indent=2, sort_keys=True) + "\n")
    errors = sum(c["evidence"]["severity"] == "error" for c in candidates)
    print(f"lane C: {len(candidates)} candidates ({errors} errors) in {args.out}")
    return 0


def doctor(args):
    print("ok: " + " ".join(analyser_command(args.analyser)))
    return 0


def lane_candidates(args):
    root = git_root(Path.cwd().resolve())
    files = [relative_to_root(root, Path(name)) for name in args.file]
    violations = analyse_groups(analyser_command(args.analyser), root, config_groups(root, files, args.config))
    return numbered(sorted(with_sizes(root, [candidate(root, v) for v in violations]), key=sort_key))


def with_sizes(root, found):
    records = {path: function_records(root, path) for path in {c["path"] for c in found}}
    return [sized(c, records[c["path"]]) for c in found]


def function_records(root, path):
    adapter = adapter_for(path)
    functions = adapter.extract_functions((root / path).read_text(errors="replace"), path) if adapter else []
    return [record for record in functions if not record.is_test]


def sized(found, records):
    owner = owning_record(found, records)
    if owner is None:
        return {**found, "evidence": {**found["evidence"], "size": None}}
    own = line_count(owner)
    size = {"lines": own, "rank": 1 + sum(line_count(record) > own for record in records), "of": len(records)}
    return {**found, "end_line": owner.end_line, "evidence": {**found["evidence"], "size": size}}


def owning_record(found, records):
    holders = [r for r in records if r.name == found["function"] and r.start_line <= found["start_line"] <= r.end_line]
    return min(holders, key=line_count, default=None)


def line_count(record):
    return record.end_line - record.start_line + 1


def require(condition, exit_code, message):
    if condition:
        return
    print(f"complexity_lane: {message}", file=sys.stderr)
    raise SystemExit(exit_code)


def analyser_command(flag):
    missing = absent_parts(flag)
    require(not missing, 3, "missing: " + "; ".join(missing))
    return [shutil.which("node"), str(analyser_folder(flag).resolve() / CLI)]


def absent_parts(flag):
    folder = analyser_folder(flag)
    checks = [
        (shutil.which("node") is not None, "node on PATH"),
        (folder is not None, "analyser folder: no --analyser, no HUMANIZE_CODE_ANALYSER and no horch on PATH"),
        (folder is None or (folder / CLI).is_file(), f"analyser folder: {folder} holds no {CLI}"),
    ]
    return [message for present, message in checks if not present]


def analyser_folder(flag):
    chosen = flag or os.environ.get("HUMANIZE_CODE_ANALYSER")
    horch = shutil.which("horch")
    if chosen:
        return Path(chosen)
    return Path(horch).parent / "complexity-sweep" if horch else None


def git_root(folder):
    root = next((f for f in (folder, *folder.parents) if (f / ".git").exists()), None)
    require(root is not None, 2, f"{folder} is not inside a git work tree")
    return root


def relative_to_root(root, path):
    absolute = path.resolve()
    require(absolute.is_relative_to(root), 2, f"{path} is outside the git root {root}")
    return absolute.relative_to(root)


def config_groups(root, files, explicit_config):
    return [(str(Path(explicit_config).resolve()), files)] if explicit_config else grouped_by_nearest_config(root, files)


def analyse_groups(command, root, groups):
    return [violation for config, group in groups for violation in run_analyser(command, root, group, config)]


def grouped_by_nearest_config(root, files):
    pairs = sorted((nearest_config(root, file), file) for file in files)
    return [(config, [file for _, file in group]) for config, group in groupby(pairs, key=itemgetter(0))]


def nearest_config(root, file):
    folders = [folder for folder in (root / file).parents if folder.is_relative_to(root)]
    return next((config for config in map(config_in, folders) if config), "")


def config_in(folder):
    places = (folder / name for name in CONFIG_SEARCH_PLACES)
    return next((str(path) for path in places if is_config(path)), "")


def is_config(path):
    return path.is_file() and (path.name != "package.json" or '"static-analysis"' in path.read_text())


def run_analyser(command, root, files, config):
    config_flag = ["--config", config] if config else []
    argv = [*command, "--format", "json", "--threshold-action", "none", *config_flag, *map(str, files)]
    done = subprocess.run(argv, cwd=root, capture_output=True, text=True)
    return [] if NO_SOURCES in done.stderr else violations_of(done)


def violations_of(done):
    require(done.returncode == 0, 1, f"the analyser exited {done.returncode}: {first_line(done.stderr)}")
    return json.loads(done.stdout)["violations"]


def first_line(text):
    lines = text.strip().splitlines()
    return lines[0] if lines else "(no stderr)"


def candidate(root, violation):
    return {
        "lane": "C",
        "type": "complex",
        "path": Path(violation["filePath"]).resolve().relative_to(root).as_posix(),
        "start_line": violation["line"],
        "end_line": None,
        "function": violation["functionName"],
        "evidence": evidence(violation),
        "reading": violation["metric"],
        "proposed_outcome": first_strategy(violation["metric"]),
    }


def evidence(violation):
    return {key: violation[key] for key in ("metric", "value", "threshold", "severity")}


def first_strategy(metric):
    require(metric in FIRST_STRATEGY, 1, f"the analyser reported the unknown metric {metric}")
    return FIRST_STRATEGY[metric]


def numbered(candidates):
    return [{**c, "id": f"C-{n:03d}"} for n, c in enumerate(candidates, start=1)]


def sort_key(candidate_record):
    return (candidate_record["path"], candidate_record["start_line"], candidate_record["function"], candidate_record["reading"])


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
