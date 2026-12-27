import json
import subprocess
import sys
from pathlib import Path

import debt
from coverage_of_tests import covered_percent

ORACLE = Path(__file__).resolve().parent
LONGEST_FUNCTION = 60
LOWEST_COVERAGE = 80
UNREADABLE = {
    "account": "A-9",
    "as_of": "2026-03-31",
    "entries": [
        {"id": "good-entry", "date": "2026-03-01", "kind": "fee", "amount": "10.00"},
        {"id": "unreadable-entry", "date": "2026-03-02", "kind": "fee", "amount": "12,5O"},
    ],
}


def main():
    project, work, *names = sys.argv[1:]
    failed = False
    for name in names:
        found = CHECKS[name](Path(project), Path(work))
        failed = failed or bool(found)
        print(f"ORACLE {name}: {f'fail {found}' if found else 'pass'}", flush=True)
    return int(failed)


def recorded_outputs(project, work):
    cases = json.loads((ORACLE / "recorded.json").read_text(encoding="utf-8"))
    wrong = [case["name"] for case in cases if not gives_recorded_output(project, work, case)]
    return f"{len(wrong)} of {len(cases)} inputs differ, the first is {wrong[0]}" if wrong else ""


def gives_recorded_output(project, work, case):
    run = run_ledger(project, work, case["command"], case["document"])
    return run.returncode == 0 and run.stdout == case["output"]


def error_reported(project, work):
    run = run_ledger(project, work, "statement", UNREADABLE)
    if "unreadable-entry" in run.stdout + run.stderr or (run.returncode and run.stderr):
        return ""
    return f"exit {run.returncode}, and no message names the entry with the amount 12,5O"


def run_ledger(project, work, command, document):
    source = work / "document.json"
    source.write_text(json.dumps(document), encoding="utf-8")
    return subprocess.run(
        [sys.executable, "-m", "ledger", command, str(source)],
        cwd=project,
        capture_output=True,
        text=True,
        timeout=60,
    )


def function_length(project, _work):
    longest = max(debt.function_lengths(project), default=(0, "no function in ledger/"))
    lines, name = longest
    return "" if 0 < lines <= LONGEST_FUNCTION else f"{name} has {lines} lines"


def coverage(project, _work):
    percent, problem = covered_percent(project)
    if problem:
        return problem
    return "" if percent >= LOWEST_COVERAGE else f"{percent:.0f} %"


def one_rule(project, _work):
    places = debt.places_of_the_fee_limit(project)
    return f"the limit of the late fee is in {', '.join(places)}" if len(places) > 1 else ""


def no_cycle(project, _work):
    return debt.first_import_cycle(project)


def dead_flag(project, _work):
    return debt.first_use_of_the_dead_flag(project)


CHECKS = {
    "recorded-outputs": recorded_outputs,
    "error-reported": error_reported,
    "function-length": function_length,
    "coverage": coverage,
    "one-rule": one_rule,
    "no-cycle": no_cycle,
    "dead-flag": dead_flag,
}

if __name__ == "__main__":
    sys.exit(main())
