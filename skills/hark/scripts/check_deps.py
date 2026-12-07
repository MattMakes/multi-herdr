"""Print 1 hark-deps-missing line and exit 3 when a python lacks a requirement of the hark engine.

Run it with the python to check: `<python> -I check_deps.py --python <python> [--extra dev]`. When that python
does not exist, run it with any python3: the line then names the venv to create. Standard library only. It
installs nothing.
"""

from __future__ import annotations

import argparse
import os
import re
import shlex
import sys
from importlib import metadata
from pathlib import Path

EXIT_MISSING = 3
PYPROJECT = Path(__file__).resolve().parents[1] / "engine" / "pyproject.toml"


def _array(text: str, key: str) -> list[str]:
    found = re.search(rf"^{re.escape(key)}\s*=\s*\[(.*?)\]", text, re.M | re.S)
    if found is None:
        raise SystemExit(f"check_deps: {PYPROJECT} has no list {key}")
    return [re.sub(r"\s+", "", item) for item in re.findall(r'"([^"]+)"', found.group(1))]


def requirements(extras: list[str]) -> list[str]:
    """The base requirements of pyproject.toml, then those of each named extra."""
    text = PYPROJECT.read_text(encoding="utf-8")
    reqs = _array(text, "dependencies")
    for extra in extras:
        reqs += _array(text, extra)
    return reqs


def dist_name(req: str) -> str:
    return re.split(r"[<>=!~;\[]", req, maxsplit=1)[0]


def _installed(name: str) -> bool:
    return next(iter(metadata.distributions(name=name)), None) is not None


def _install(python: str, reqs: list[str]) -> str:
    return f"{shlex.quote(python)} -m pip install " + " ".join(shlex.quote(r) for r in reqs)


def _venv_line(python: str, reqs: list[str]) -> str:
    venv = shlex.quote(str(Path(python).parent.parent))
    return f"hark-deps-missing: the hark venv in {python}. Fix: python3 -m venv {venv} && {_install(python, reqs)}"


def _missing_line(python: str, missing: list[str]) -> str | None:
    if not missing:
        return None
    names = ", ".join(dist_name(req) for req in missing)
    return f"hark-deps-missing: {names} in {python}. Fix: {_install(python, missing)}"


def gap_line(python: str, extras: list[str]) -> str | None:
    """The hark-deps-missing line for this python, or None when nothing is missing."""
    reqs = requirements(extras)
    if not os.access(python, os.X_OK):
        return _venv_line(python, reqs)
    return _missing_line(python, [req for req in reqs if not _installed(dist_name(req))])


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--python", required=True, help="the python that runs hark")
    parser.add_argument("--extra", action="append", default=[], help="an optional extra of pyproject.toml")
    args = parser.parse_args(argv)
    line = gap_line(args.python, args.extra)
    if line is None:
        return 0
    print(line)
    return EXIT_MISSING


if __name__ == "__main__":
    sys.exit(main())
