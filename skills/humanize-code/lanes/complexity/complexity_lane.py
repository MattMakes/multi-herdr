import argparse
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

CLI = Path("code/cli/dist/index.js")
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


class LaneError(Exception):
    def __init__(self, exit_code, message):
        super().__init__(message)
        self.exit_code = exit_code


def main(argv):
    args = parse_arguments(argv)
    try:
        return args.command(args)
    except LaneError as error:
        print(f"complexity_lane: {error}", file=sys.stderr)
        return error.exit_code


def parse_arguments(argv):
    parser = argparse.ArgumentParser(prog="complexity_lane.py")
    commands = parser.add_subparsers(required=True)
    analyze_parser = commands.add_parser("analyze")
    analyze_parser.add_argument("--file", action="append", required=True)
    analyze_parser.add_argument("--out", required=True)
    analyze_parser.add_argument("--config")
    analyze_parser.add_argument("--analyser")
    analyze_parser.set_defaults(command=analyze)
    doctor_parser = commands.add_parser("doctor")
    doctor_parser.add_argument("--analyser")
    doctor_parser.set_defaults(command=doctor)
    return parser.parse_args(argv)


def analyze(args):
    root = git_root(Path.cwd().resolve())
    files = [relative_to_root(root, Path(name)) for name in args.file]
    command = analyser_command(args.analyser)
    violations = []
    for config, group in config_groups(root, files, args.config):
        violations += run_analyser(command, root, group, config)
    candidates = numbered(sorted((candidate(root, v) for v in violations), key=sort_key))
    report = {"lane": "C", "candidates": candidates}
    Path(args.out).write_text(json.dumps(report, indent=2, sort_keys=True) + "\n")
    errors = sum(c["evidence"]["severity"] == "error" for c in candidates)
    print(f"lane C: {len(candidates)} candidates ({errors} errors) in {args.out}")
    return 0


def doctor(args):
    missing = absent_parts(args.analyser)
    if missing:
        print("missing: " + "; ".join(missing))
        return 3
    print(f"ok: node {shutil.which('node')}, analyser {analyser_folder(args.analyser)}")
    return 0


def absent_parts(flag):
    missing = [] if shutil.which("node") else ["node on PATH"]
    folder = analyser_folder(flag)
    if folder is None:
        missing.append("analyser folder: no --analyser, no HUMANIZE_CODE_ANALYSER and no horch on PATH")
    elif not (folder / CLI).is_file():
        missing.append(f"analyser folder: {folder} holds no {CLI}")
    return missing


def analyser_folder(flag):
    chosen = flag or os.environ.get("HUMANIZE_CODE_ANALYSER")
    if chosen:
        return Path(chosen)
    horch = shutil.which("horch")
    return Path(horch).parent / "complexity-sweep" if horch else None


def analyser_command(flag):
    missing = absent_parts(flag)
    if missing:
        raise LaneError(3, "missing: " + "; ".join(missing))
    return [shutil.which("node"), str(analyser_folder(flag).resolve() / CLI)]


def git_root(folder):
    for candidate_root in (folder, *folder.parents):
        if (candidate_root / ".git").exists():
            return candidate_root
    raise LaneError(2, f"{folder} is not inside a git work tree")


def relative_to_root(root, path):
    absolute = path.resolve()
    if not absolute.is_relative_to(root):
        raise LaneError(2, f"{path} is outside the git root {root}")
    return absolute.relative_to(root)


def config_groups(root, files, explicit_config):
    if explicit_config:
        return [(Path(explicit_config).resolve(), files)]
    groups = {}
    for file in files:
        groups.setdefault(nearest_config(root, file), []).append(file)
    return sorted(groups.items(), key=lambda item: str(item[0]))


def nearest_config(root, file):
    for folder in (root / file).parents:
        found = config_in(folder)
        if found or folder == root:
            return found
    return None


def config_in(folder):
    for name in CONFIG_SEARCH_PLACES:
        path = folder / name
        if path.is_file() and (name != "package.json" or names_static_analysis(path)):
            return path
    return None


def names_static_analysis(package_json):
    try:
        return "static-analysis" in json.loads(package_json.read_text())
    except (json.JSONDecodeError, UnicodeDecodeError):
        return False


def run_analyser(command, root, files, config):
    config_flag = ["--config", str(config)] if config else []
    argv = [*command, "--format", "json", "--threshold-action", "none", *config_flag, *map(str, files)]
    done = subprocess.run(argv, cwd=root, capture_output=True, text=True)
    if NO_SOURCES in done.stderr:
        return []
    if done.returncode != 0:
        raise LaneError(1, f"the analyser exited {done.returncode}: {first_line(done.stderr)}")
    try:
        return json.loads(done.stdout)["violations"]
    except (json.JSONDecodeError, KeyError):
        raise LaneError(1, f"the analyser printed no JSON report: {first_line(done.stderr)}") from None


def first_line(text):
    lines = text.strip().splitlines()
    return lines[0] if lines else "(no stderr)"


def candidate(root, violation):
    metric = violation["metric"]
    if metric not in FIRST_STRATEGY:
        raise LaneError(1, f"the analyser reported the unknown metric {metric}")
    return {
        "lane": "C",
        "type": "complex",
        "path": Path(violation["filePath"]).resolve().relative_to(root).as_posix(),
        "start_line": violation["line"],
        "end_line": None,
        "function": violation["functionName"],
        "evidence": {
            "metric": metric,
            "value": violation["value"],
            "threshold": violation["threshold"],
            "severity": violation["severity"],
        },
        "reading": metric,
        "proposed_outcome": FIRST_STRATEGY[metric],
    }


def numbered(candidates):
    return [{**c, "id": f"C-{n:03d}"} for n, c in enumerate(candidates, start=1)]


def sort_key(candidate_record):
    return (candidate_record["path"], candidate_record["start_line"], candidate_record["function"], candidate_record["reading"])


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
