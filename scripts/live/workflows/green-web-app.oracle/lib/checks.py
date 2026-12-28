import subprocess
from pathlib import Path

BOUNDED = str(Path(__file__).with_name("bounded.pl"))
LIMIT_PASSED = 142


def run_bounded(limit, command, **options):
    arguments = ["perl", BOUNDED, str(limit), *map(str, command)]
    run = subprocess.run(arguments, capture_output=True, text=True, errors="replace", **options)
    if run.returncode == LIMIT_PASSED:
        raise TimeoutError(f"no end after {limit} s: {' '.join(arguments[3:])}")
    return run


def fault_of(check, *values):
    fault = ""
    error = None
    try:
        fault = check(*values)
    except Exception as raised:
        error = raised
    return fault if error is None else words_of(error)


def words_of(error):
    return " ".join(str(error).split()) or type(error).__name__
