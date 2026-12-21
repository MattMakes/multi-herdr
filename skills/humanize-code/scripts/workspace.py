import os
from pathlib import Path
import subprocess
import sys

import rust_adapter

ADAPTERS = {rust_adapter.SUFFIX: rust_adapter}


def fail(message):
    print(f"{Path(sys.argv[0]).stem}: error: {message}", file=sys.stderr)
    raise SystemExit(2)


def adapter_for(path):
    return ADAPTERS.get(Path(path).suffix)


def git_root(start):
    folder = Path(start).resolve()
    folder = folder if folder.is_dir() else folder.parent
    done = subprocess.run(["git", "-C", str(folder), "rev-parse", "--show-toplevel"], capture_output=True, text=True)
    return Path(done.stdout.strip()).resolve() if done.returncode == 0 else Path.cwd().resolve()


def relative(path, root):
    return Path(os.path.relpath(Path(path).resolve(), root)).as_posix()


def require_file(path):
    path = Path(path)
    if not path.is_file():
        fail(f"no such file: {path}")
    return path


def scope_files(dirs, root):
    missing = [folder for folder in dirs if not Path(folder).is_dir()]
    if missing:
        fail(f"no such scope folder: {missing[0]}")
    paths = (path for folder in dirs for path in Path(folder).rglob("*"))
    return sorted({relative(path, root) for path in paths if path.is_file() and adapter_for(path)})


def functions_in_text(text, path):
    adapter = adapter_for(path)
    if adapter is None:
        fail(f"no language adapter for: {path}")
    return adapter.extract_functions(text, path)


def functions_in_file(path, root):
    return functions_in_text(Path(root, path).read_text(errors="replace"), path)


def load_population(paths, root):
    return {path: functions_in_file(path, root) for path in paths}
