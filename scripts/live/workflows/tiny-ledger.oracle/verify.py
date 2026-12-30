import json
import sys
from concurrent.futures import ThreadPoolExecutor
from functools import partial
from pathlib import Path

import debt
from coverage_of_tests import covered_percent
from fee_rule import fault_of_the_fee_rule
from program import RUN_LIMIT_S, run_ledger

from checks import fault_of, run_bounded

ORACLE = Path(__file__).resolve().parent
LOWEST_COVERAGE = 80
UNREADABLE = {
    "account": "A-9",
    "as_of": "2026-03-31",
    "entries": [
        {"id": "good-entry", "date": "2026-03-01", "kind": "fee", "amount": "10.00"},
        {"id": "unreadable-entry", "date": "2026-03-02", "kind": "fee", "amount": "12,5O"},
    ],
}
READABLE = {**UNREADABLE, "entries": UNREADABLE["entries"][:1]}


def main():
    project, work, *names = sys.argv[1:]
    failed = [report(name, Path(project), Path(work)) for name in names]
    return int(any(failed))


def report(name, project, work):
    found = fault_of(CHECKS[name], project, work)
    print(f"ORACLE {name}: {f'fail {found}' if found else 'pass'}", flush=True)
    return bool(found)


def recorded_outputs(project, work):
    cases = json.loads((ORACLE / "recorded.json").read_text(encoding="utf-8"))
    pool = ThreadPoolExecutor(max_workers=4)
    try:
        is_right = list(pool.map(partial(gives_recorded_output, project, work), cases))
    finally:
        pool.shutdown(cancel_futures=True)
    wrong = [case["name"] for case, right in zip(cases, is_right, strict=True) if not right]
    return f"{len(wrong)} of {len(cases)} inputs differ, the first is {wrong[0]}" if wrong else ""


def gives_recorded_output(project, work, case):
    run = run_ledger(project, work, case["command"], case["document"])
    return run.returncode == 0 and run.stdout == case["output"]


def error_reported(project, work):
    usual = run_ledger(project, work, "statement", READABLE)
    if usual.returncode:
        return f"exit {usual.returncode} also for a document with no unreadable entry"
    run = run_ledger(project, work, "statement", UNREADABLE)
    is_named = "unreadable-entry" in run.stderr or "12,5O" in run.stderr
    is_reported = is_named or (run.returncode and run.stderr)
    return "" if is_reported else f"exit {run.returncode}, and no message names unreadable-entry or its amount 12,5O"


def no_file(project, _work):
    arguments = [sys.executable, str(ORACLE / "no_file.py"), str(project), str(ORACLE / "recorded.json")]
    run = run_bounded(RUN_LIMIT_S, arguments, cwd=project)
    return (run.stderr.strip() or f"exit {run.returncode}").splitlines()[-1] if run.returncode else ""


def coverage(project, _work):
    percent, problem = covered_percent(project)
    return problem or ("" if percent >= LOWEST_COVERAGE else f"{percent:.0f} %")


def no_cycle(project, _work):
    return debt.first_import_cycle(project)


def dead_flag(project, _work):
    return debt.first_use_of_the_dead_flag(project)


CHECKS = {
    "recorded-outputs": recorded_outputs,
    "error-reported": error_reported,
    "no-file": no_file,
    "coverage": coverage,
    "one-rule": fault_of_the_fee_rule,
    "no-cycle": no_cycle,
    "dead-flag": dead_flag,
}

if __name__ == "__main__":
    sys.exit(main())
