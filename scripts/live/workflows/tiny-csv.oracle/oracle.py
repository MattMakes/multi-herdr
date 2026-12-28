import functools
import os
import random
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.append(str(Path(__file__).resolve().parents[1] / "green-web-app.oracle/lib"))

from checks import fault_of, run_bounded

SEED = Path(__file__).resolve().parent.parent / "tiny-csv"
LIBRARY = Path("crates/tiny-csv/src/lib.rs")
CARGO_LIMIT_S = 900
HANG_LIMIT_S = 30
RANDOM_INPUTS = 10_000
RANDOM_PIECES = [b"a", b"7", b",", b'"', b'""', b"\n", b"\r", b"\r\n", b" ", b"\t", b"\\", "é".encode(), b"\xff"]

QUOTED_CASES = [
    ('"a,b",c\n', "a,b\tc\n"),
    ('"a""b"\n', 'a"b\n'),
    ('""\n', "\n"),
    ('"line1\nline2",x\n', "line1\\nline2\tx\n"),
    ('a,"",b\n', "a\t\tb\n"),
    ('"""",x\n', '"\tx\n'),
    ('"a"\r\n"b"\r\n', "a\nb\n"),
    ('x,"y,z"\n1,2\n', "x\ty,z\n1\t2\n"),
    ('",",","\n', ",\t,\n"),
    ('"abc', None),
    ('"a"b,c\n', None),
    ('a,"b\nc', None),
]

FAULTS = {
    "extra-field-accepted": ("row.len() != expected", "row.len() < expected"),
    "first-row-skipped": (".skip(1)", ".skip(2)"),
    "empty-input-accepted": ("if rows.is_empty() {", "if false {"),
    "trailing-field-dropped": ("line.split(',')", "line.split_terminator(',')"),
}


class Project:
    def __init__(self, source: Path, work: Path):
        self.root = work / "project"
        self.target = work / "target"
        self.binary = self.target / "debug" / "tiny-csv-cli"
        self.inputs = work / "inputs"
        shutil.copytree(
            source,
            self.root,
            symlinks=True,
            ignore=shutil.ignore_patterns(".git", ".worktrees", "target", "mutants.out*"),
        )

    def cargo(self, *args: str) -> subprocess.CompletedProcess:
        env = {**os.environ, "CARGO_TARGET_DIR": str(self.target)}
        return run_bounded(CARGO_LIMIT_S, ["cargo", *args, "--offline"], cwd=self.root, env=env)


def last_line(output: str) -> str:
    lines = [line.strip() for line in output.splitlines() if line.strip()]
    errors = [line for line in lines if line.startswith(("error", "test ")) and "ok" not in line]
    return (errors or lines or ["no output"])[0][:160]


def product_part(text: str) -> str:
    return text.split("\n#[cfg(test)]")[0].rstrip()


def sources(root: Path) -> dict:
    return {
        path.relative_to(root).as_posix(): product_part(path.read_text(errors="replace"))
        for path in root.glob("crates/*/src/**/*.rs")
    }


def changed_product_code(project: Project) -> str:
    seed, found = sources(SEED), sources(project.root)
    changed = sorted(name for name in seed.keys() | found.keys() if seed.get(name) != found.get(name))
    return f"changed: {', '.join(changed)}" if changed else ""


def fault_run(project: Project, old: str, new: str) -> str:
    library = project.root / LIBRARY
    original = library.read_text()
    library.write_text(original.replace(old, new, 1))
    try:
        run = project.cargo("test")
    finally:
        library.write_text(original)
    return "each test passes with the fault" if run.returncode == 0 else ""


def survives(project: Project, fault: str) -> str:
    old, new = FAULTS[fault]
    product = product_part((project.root / LIBRARY).read_text())
    if product.count(old) != 1:
        return f"the fault does not apply: {old!r} is not in the product code 1 time"
    return fault_run(project, old, new)


def red_suite(project: Project) -> str:
    run = project.cargo("test")
    return f"the suite is red with no fault: {last_line(run.stdout + run.stderr)}" if run.returncode else ""


def trust_the_tests(project: Project) -> dict:
    found = {"product-code": fault_of(changed_product_code, project)}
    red = fault_of(red_suite, project)
    return found | {fault: red or fault_of(survives, project, fault) for fault in FAULTS}


def run_cli(binary: Path, file: Path) -> subprocess.CompletedProcess:
    return subprocess.run([str(binary), str(file)], capture_output=True, timeout=HANG_LIMIT_S)


def case_passes(binary: Path, file: Path, expected) -> bool:
    run = run_cli(binary, file)
    if expected is None:
        return run.returncode == 1 and bool(run.stderr)
    return run.returncode == 0 and run.stdout == expected.encode()


def case_fails(binary: Path, work: Path, number: int, case: tuple) -> bool:
    text, expected = case
    file = work / f"case-{number}.csv"
    file.write_bytes(text.encode())
    return not case_passes(binary, file, expected)


def failed_cases(binary: Path, work: Path) -> str:
    numbered = enumerate(QUOTED_CASES, start=1)
    failed = [str(number) for number, case in numbered if case_fails(binary, work, number, case)]
    return f"case {', '.join(failed)} of {len(QUOTED_CASES)}" if failed else ""


def crash(binary: Path, file: Path) -> str:
    code = run_cli(binary, file).returncode
    return "" if code in (0, 1) else f"exit {code} for {file.read_bytes()!r}"


def random_file(work: Path, source: random.Random, number: int) -> Path:
    file = work / f"random-{number}.csv"
    file.write_bytes(b"".join(source.choices(RANDOM_PIECES, k=source.randrange(0, 24))))
    return file


def random_files(work: Path) -> list:
    source = random.Random(20261227)
    return [random_file(work, source, number) for number in range(RANDOM_INPUTS)]


def first_crash(binary: Path, work: Path) -> str:
    pool = ThreadPoolExecutor(max_workers=8)
    crashes = pool.map(functools.partial(crash, binary), random_files(work))
    found = fault_of(next, filter(None, crashes), "")
    pool.shutdown(cancel_futures=True)
    return found


def old_tests(project: Project) -> str:
    seed_tests = SEED / "crates/tiny-csv/tests/parse.rs"
    shutil.copy(seed_tests, project.root / "crates/tiny-csv/tests/oracle_old.rs")
    run = project.cargo("test", "-p", "tiny-csv", "--test", "oracle_old")
    return "" if run.returncode == 0 else last_line(run.stdout + run.stderr)


def broken_build(project: Project) -> str:
    build = project.cargo("build", "-p", "tiny-csv-cli")
    return f"the build fails: {last_line(build.stderr)}" if build.returncode else ""


CLI_CHECKS = {"quoted-cases": failed_cases, "no-panic": first_crash}


def rust_feature(project: Project) -> dict:
    found = {"old-tests": fault_of(old_tests, project)}
    broken = fault_of(broken_build, project)
    project.inputs.mkdir()
    return found | {
        name: broken or fault_of(check, project.binary, project.inputs) for name, check in CLI_CHECKS.items()
    }


ORACLES = {"wf-rust-feature": rust_feature, "wf-trust-the-tests": trust_the_tests}


def examine(workflow: str, directory: str) -> dict:
    work = tempfile.TemporaryDirectory(prefix="tiny-csv-oracle-")
    root = Path(work.name)
    project = Project(Path(directory), root)
    with work:
        return ORACLES[workflow](project)


def main(workflow: str, directory: str) -> int:
    found = examine(workflow, directory)
    lines = [f"ORACLE {name}: fail {fault}" if fault else f"ORACLE {name}: pass" for name, fault in found.items()]
    print("\n".join(lines))
    return 1 if any(found.values()) else 0


if __name__ == "__main__":
    sys.exit(main(*sys.argv[1:]))
