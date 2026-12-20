import importlib
import json
from pathlib import Path
import subprocess
import sys

sys.dont_write_bytecode = True
REPO = Path(__file__).resolve().parents[3]
SCRIPTS = REPO / "skills/humanize-code/scripts"
ENTRY = SCRIPTS / "humanize_code.py"
FIXTURES = Path(__file__).resolve().parent / "fixtures"
sys.path.insert(0, str(SCRIPTS))


def script_module(name):
    return importlib.import_module(name)


def fixture_text(name):
    return (FIXTURES / name).read_text()


def functions_of(name):
    import rust_adapter

    return {f.qualified_name: f for f in rust_adapter.extract_functions(fixture_text(name), name)}


def run_tool(*args, cwd):
    return subprocess.run(
        [sys.executable, "-I", str(ENTRY), *args],
        cwd=cwd,
        capture_output=True,
        text=True,
    )


def read_json(path):
    return json.loads(Path(path).read_text())
