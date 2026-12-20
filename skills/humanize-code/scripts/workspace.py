import os
from pathlib import Path
import subprocess

import rust_adapter

ADAPTERS = {rust_adapter.SUFFIX: rust_adapter}


class InputError(Exception):
    pass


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
    if not Path(path).is_file():
        raise InputError(f"no such file: {path}")
    return Path(path)


def scope_files(dirs, root):
    found = set()
    for folder in dirs:
        if not Path(folder).is_dir():
            raise InputError(f"no such scope folder: {folder}")
        found.update(
            relative(path, root) for path in Path(folder).rglob("*") if path.is_file() and adapter_for(path)
        )
    return sorted(found)


def functions_in_text(text, path):
    adapter = adapter_for(path)
    if adapter is None:
        raise InputError(f"no language adapter for: {path}")
    return adapter.extract_functions(text, path)


def functions_in_file(path, root):
    return functions_in_text(Path(root, path).read_text(errors="replace"), path)


def load_population(paths, root):
    return {path: functions_in_file(path, root) for path in paths}
