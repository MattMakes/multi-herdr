import os
import random
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

SEED = Path(__file__).resolve().parent.parent / "tiny-csv"
LIBRARY = Path("crates/tiny-csv/src/lib.rs")
CARGO_LIMIT_S = 900
HANG_LIMIT_S = 60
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
        shutil.copytree(
            source,
            self.root,
            symlinks=True,
            ignore=shutil.ignore_patterns(".git", ".worktrees", "target", "mutants.out*"),
        )

    def cargo(self, *args: str) -> subprocess.CompletedProcess:
        env = {**os.environ, "CARGO_TARGET_DIR": str(self.target)}
        return subprocess.run(
            ["cargo", *args, "--offline"],
            cwd=self.root,
            env=env,
            capture_output=True,
            text=True,
            errors="replace",
            timeout=CARGO_LIMIT_S,
        )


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


def survives(project: Project, fault: str) -> str:
    library = project.root / LIBRARY
    original = library.read_text()
    old, new = FAULTS[fault]
    if product_part(original).count(old) != 1:
        return f"the fault does not apply: {old!r} is not in the product code 1 time"
    library.write_text(original.replace(old, new, 1))
    try:
        run = project.cargo("test")
    finally:
        library.write_text(original)
    return "each test passes with the fault" if run.returncode == 0 else ""


def trust_the_tests(project: Project) -> dict:
    found = {"product-code": changed_product_code(project)}
    baseline = project.cargo("test")
    if baseline.returncode != 0:
        red = f"the suite is red with no fault: {last_line(baseline.stdout + baseline.stderr)}"
        return found | {fault: red for fault in FAULTS}
    return found | {fault: survives(project, fault) for fault in FAULTS}


def run_cli(binary: Path, file: Path) -> subprocess.CompletedProcess:
    return subprocess.run([str(binary), str(file)], capture_output=True, timeout=HANG_LIMIT_S)


def case_passes(binary: Path, file: Path, expected) -> bool:
    run = run_cli(binary, file)
    if expected is None:
        return run.returncode == 1 and bool(run.stderr)
    return run.returncode == 0 and run.stdout == expected.encode()


def failed_cases(binary: Path, work: Path) -> str:
    failed = []
    for number, (text, expected) in enumerate(QUOTED_CASES, start=1):
        file = work / f"case-{number}.csv"
        file.write_bytes(text.encode())
        if not case_passes(binary, file, expected):
            failed.append(str(number))
    return f"case {', '.join(failed)} of {len(QUOTED_CASES)}" if failed else ""


def crash(binary: Path, file: Path) -> str:
    try:
        code = run_cli(binary, file).returncode
    except subprocess.TimeoutExpired:
        return f"no exit after {HANG_LIMIT_S} s for {file.read_bytes()!r}"
    return "" if code in (0, 1) else f"exit {code} for {file.read_bytes()!r}"


def random_files(work: Path) -> list:
    source = random.Random(20261227)
    files = []
    for number in range(RANDOM_INPUTS):
        file = work / f"random-{number}.csv"
        file.write_bytes(b"".join(source.choices(RANDOM_PIECES, k=source.randrange(0, 24))))
        files.append(file)
    return files


def first_crash(binary: Path, work: Path) -> str:
    with ThreadPoolExecutor(max_workers=8) as pool:
        crashes = [found for found in pool.map(lambda file: crash(binary, file), random_files(work)) if found]
    return f"{len(crashes)} of {RANDOM_INPUTS}, first: {crashes[0]}" if crashes else ""


def old_tests(project: Project) -> str:
    seed_tests = SEED / "crates/tiny-csv/tests/parse.rs"
    shutil.copy(seed_tests, project.root / "crates/tiny-csv/tests/oracle_old.rs")
    run = project.cargo("test", "-p", "tiny-csv", "--test", "oracle_old")
    return "" if run.returncode == 0 else last_line(run.stdout + run.stderr)


def rust_feature(project: Project) -> dict:
    found = {"old-tests": old_tests(project)}
    build = project.cargo("build", "-p", "tiny-csv-cli")
    if build.returncode != 0:
        broken = f"the build fails: {last_line(build.stderr)}"
        return found | {"quoted-cases": broken, "no-panic": broken}
    binary = project.target / "debug" / "tiny-csv-cli"
    inputs = project.root.parent / "inputs"
    inputs.mkdir()
    return found | {"quoted-cases": failed_cases(binary, inputs), "no-panic": first_crash(binary, inputs)}


ORACLES = {"wf-rust-feature": rust_feature, "wf-trust-the-tests": trust_the_tests}


def main(workflow: str, directory: str) -> int:
    with tempfile.TemporaryDirectory(prefix="tiny-csv-oracle-") as work:
        found = ORACLES[workflow](Project(Path(directory), Path(work)))
    for name, fault in found.items():
        print(f"ORACLE {name}: fail {fault}" if fault else f"ORACLE {name}: pass")
    return 1 if any(found.values()) else 0


if __name__ == "__main__":
    sys.exit(main(*sys.argv[1:]))
