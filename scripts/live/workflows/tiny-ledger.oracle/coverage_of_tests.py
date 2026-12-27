import json
import subprocess
import sys
from pathlib import Path


def covered_percent(project):
    run = subprocess.run(
        [sys.executable, __file__, str(project)], cwd=project, capture_output=True, text=True, timeout=240
    )
    if run.returncode:
        return 0, f"the tests fail: {(run.stderr.strip().splitlines() or ['no output'])[-1]}"
    hit = {(name, line) for name, line in json.loads(run.stdout.splitlines()[-1])}
    wanted = {(str(path), line) for path in product_files(project) for line in lines_with_code(path)}
    return (100 * len(hit & wanted) / len(wanted) if wanted else 0), ""


def product_files(project):
    return sorted((project.resolve() / "ledger").rglob("*.py"))


def lines_with_code(path):
    waiting = [compile(path.read_text(encoding="utf-8"), str(path), "exec")]
    lines = set()
    while waiting:
        code = waiting.pop()
        lines.update(line for _, _, line in code.co_lines() if line)
        waiting.extend(part for part in code.co_consts if hasattr(part, "co_lines"))
    return lines


def trace_the_tests(project):
    import trace
    import unittest

    sys.path.insert(0, str(project))
    tracer = trace.Trace(count=1, trace=0)
    outcomes = []
    tracer.runfunc(lambda: outcomes.append(run_tests(unittest, project)))
    counted = {(str(Path(name).resolve()), line) for name, line in tracer.results().counts}
    print(json.dumps(sorted(counted)))
    return 0 if outcomes[0] else 1


def run_tests(unittest, project):
    suite = unittest.defaultTestLoader.discover(str(project / "tests"), top_level_dir=str(project / "tests"))
    result = unittest.TextTestRunner(stream=sys.stderr).run(suite)
    return result.wasSuccessful() and result.testsRun > 0


if __name__ == "__main__":
    sys.exit(trace_the_tests(Path(sys.argv[1]).resolve()))
