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
HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parents[1] / "scripts")]

from expression_levels import extra_levels
from workspace import adapter_for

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

DEPTH_METRICS = ("scopeDepthRatio", "scopeDepthWeightedLoc")
SUSPECT_OUTCOME = "leave: the value comes from closure lines and expression arms, not from nested blocks"
DIGITS = 3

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
    outputs = analyse_groups(analyser_command(args.analyser), root, config_groups(root, files, args.config))
    found = [candidate(root, violation) for output in outputs for violation in output["violations"]]
    weights = weighted_lines(root, outputs)
    records = {path: function_records(root, path) for path in {c["path"] for c in found}}
    return numbered(sorted((with_function(c, records[c["path"]], weights) for c in found), key=sort_key))


def weighted_lines(root, outputs):
    rows = [row for output in outputs for file in output["files"] for row in measured_functions(root, file)]
    return dict(rows)


def measured_functions(root, file):
    path = relative_path(root, file["filePath"])
    return [((path, row["name"], row["line"]), row["metrics"]["scopeDepthWeightedLoc"]) for row in file["functions"]]


def function_records(root, path):
    adapter = adapter_for(path)
    return adapter.extract_functions((root / path).read_text(errors="replace"), path) if adapter else []


def with_function(found, records, weights):
    owner = owning_record(found, records)
    if owner is None:
        return with_evidence(found, size=None)
    weighted = weights.get((found["path"], found["function"], found["start_line"]))
    sized = with_evidence({**found, "end_line": owner.end_line}, size=size_of(owner, records))
    return marked_when_suspect(sized, flat_value(found["evidence"], owner, weighted))


def with_evidence(found, **more):
    return {**found, "evidence": {**found["evidence"], **more}}


def size_of(owner, records):
    counts = [line_count(record) for record in records if not record.is_test]
    own = line_count(owner)
    return None if owner.is_test else {"lines": own, "rank": 1 + sum(count > own for count in counts), "of": len(counts)}


def flat_value(measured, owner, weighted):
    if weighted is None or measured["metric"] not in DEPTH_METRICS:
        return None
    share = measured["value"] / weighted
    return round((weighted - extra_levels(owner)) * share, DIGITS)


def marked_when_suspect(found, flat):
    is_suspect = flat is not None and flat < found["evidence"]["threshold"]
    marked = with_evidence(found, parser_suspect={"value_without_extra_levels": flat})
    return {**marked, "proposed_outcome": SUSPECT_OUTCOME} if is_suspect else found


def owning_record(found, records):
    name = found["function"].rsplit("::", 1)[-1]
    holders = [r for r in records if r.name == name and r.start_line <= found["start_line"] <= r.end_line]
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
    return [run_analyser(command, root, group, config) for config, group in groups]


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
    return {"files": [], "violations": []} if NO_SOURCES in done.stderr else output_of(done)


def output_of(done):
    require(done.returncode == 0, 1, f"the analyser exited {done.returncode}: {first_line(done.stderr)}")
    return json.loads(done.stdout)


def first_line(text):
    lines = text.strip().splitlines()
    return lines[0] if lines else "(no stderr)"


def candidate(root, violation):
    return {
        "lane": "C",
        "type": "complex",
        "path": relative_path(root, violation["filePath"]),
        "start_line": violation["line"],
        "end_line": violation["line"],
        "function": violation["functionName"],
        "evidence": evidence(violation),
        "reading": violation["metric"],
        "proposed_outcome": first_strategy(violation["metric"]),
    }


def relative_path(root, path):
    return Path(path).resolve().relative_to(root).as_posix()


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
