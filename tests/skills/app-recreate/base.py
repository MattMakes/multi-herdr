from __future__ import annotations

import atexit
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True

REPO = Path(__file__).resolve().parents[3]
SKILLS = REPO / "skills"
APP_SKILL = SKILLS / "app-recreate"
RECREATE = APP_SKILL / "scripts" / "recreate.py"
INTAKE_SCRIPTS = SKILLS / "skill-intake" / "scripts"
CREDENTIAL = re.compile(r"(?:^|_)(?:API_?KEY|KEYS?|TOKENS?|SECRETS?|PASSWORD|PASSWD|CREDENTIALS?|AUTH)(?:_|$)", re.IGNORECASE)
FLEET_ENV = ("HORCH_ROLE", "HORCH_RECORD_ID", "HERDR_PANE_ID", "HC_TERMINAL_ID", "HORCH_RUN_ID")
GIT_ID = ("-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid", "-c", "commit.gpgsign=false")
BYTECODE = Path(tempfile.mkdtemp(prefix="recreate-pyc-"))
CHILD_PYTHON = (sys.executable, "-X", f"pycache_prefix={BYTECODE}")
WARM = ("import importlib, pathlib, sys\n"
        "sys.path.insert(0, sys.argv[1])\n"
        "for p in sorted(pathlib.Path(sys.argv[1], 'intakelib', 'recreate').glob('[!_]*.py')):\n"
        "    importlib.import_module('intakelib.recreate.' + p.stem)\n")

if str(INTAKE_SCRIPTS) not in sys.path:
    sys.path.insert(0, str(INTAKE_SCRIPTS))
atexit.register(shutil.rmtree, BYTECODE, True)


def write_files(root: Path, files: dict[str, str | bytes]) -> Path:
    for rel, content in files.items():
        target = root / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        data = content.encode("utf-8") if isinstance(content, str) else content
        target.write_bytes(data)
    return root


def git(root: Path, *args: str) -> str:
    env = {k: os.environ[k] for k in [k for k in os.environ if not k.startswith("GIT_") and not secret_name(k)]}
    env["GIT_CONFIG_NOSYSTEM"] = "1"
    r = subprocess.run(["git", *GIT_ID, *args], cwd=root, env=env, capture_output=True, text=True, timeout=60)
    if r.returncode != 0:
        raise RuntimeError(f"git {args[0]} failed: {r.stderr}")
    return r.stdout.strip()


def git_repo(root: Path, files: dict[str, str | bytes]) -> str:
    root.mkdir(parents=True)
    write_files(root, files)
    git(root, "init", "--quiet", "--initial-branch=main")
    git(root, "add", "--all")
    git(root, "commit", "--quiet", "--message", "fixture")
    return git(root, "rev-parse", "HEAD")


def secret_name(key: str) -> bool:
    return CREDENTIAL.search(key) is not None


def scrubbed(key: str) -> bool:
    return key.startswith(("SKILL_INTAKE_", "APP_RECREATE_")) or secret_name(key) or key in FLEET_ENV


def allowed_values() -> dict[str, str]:
    return {k: os.environ[k] for k in [k for k in os.environ if not secret_name(k)]}


subprocess.run([*CHILD_PYTHON, "-I", "-c", WARM, str(INTAKE_SCRIPTS)], check=True, capture_output=True, timeout=120,
               env=allowed_values())


def bind(c: Path, path: Path, data) -> Path:
    from intakelib.recreate import authority, state

    authority.record(state.load(str(c)), path, data)
    return path


def decision_file(c: Path) -> Path:
    from intakelib.recreate import gate1, state

    return gate1.decision_path(state.load(str(c)))


def operator_decision(c: Path, decision: dict) -> Path:
    from intakelib.recreate import state

    path = decision_file(c)
    state.private_root(path.parent)
    path.write_text(json.dumps(decision, indent=2), encoding="utf-8")
    return path


def approvals_file(c: Path) -> Path:
    from intakelib.recreate import state

    path = state.operator_root(state.load(str(c))) / "draft-approvals.json"
    state.private_root(path.parent)
    return path


def approve_drafts(c: Path, *drafts: Path) -> Path:
    path = approvals_file(c)
    doc = json.loads(path.read_text(encoding="utf-8")) if path.is_file() else {"approved": []}
    for draft in drafts:
        entry = {"unit": draft.parent.name, "sha256": hashlib.sha256(draft.read_bytes()).hexdigest()}
        doc["approved"] += [] if entry in doc["approved"] else [entry]
    path.write_text(json.dumps(doc, indent=2), encoding="utf-8")
    return path


def load_schema(name: str) -> dict:
    return json.loads((APP_SKILL / "schemas" / f"{name}.schema.json").read_text(encoding="utf-8"))


class RecreateTestCase(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory(prefix="recreate-test-")
        self.addCleanup(self._tmp.cleanup)
        self.tmp = Path(self._tmp.name).resolve()
        self.home = self.tmp / "home"
        self.state = self.tmp / "state"
        self.home.mkdir()
        self.state.mkdir()
        self._isolate_env()
        self._enter_work_dir()

    def _isolate_env(self) -> None:
        self._saved_env = allowed_values()
        self.addCleanup(self._restore_env, self._saved_env)
        for key in [k for k in os.environ if scrubbed(k) and not secret_name(k)]:
            del os.environ[key]
        os.environ["HOME"] = str(self.home)
        os.environ["XDG_STATE_HOME"] = str(self.state)

    @staticmethod
    def child_env() -> dict[str, str]:
        return allowed_values()

    def _enter_work_dir(self) -> None:
        self.addCleanup(os.chdir, os.getcwd())
        work = self.tmp / "work"
        work.mkdir()
        os.chdir(work)

    @staticmethod
    def _restore_env(saved: dict) -> None:
        for key in [k for k in os.environ if not secret_name(k) and k not in saved]:
            del os.environ[key]
        os.environ.update(saved)

    def run_recreate(self, *args: str, env: dict | None = None, script: Path = RECREATE) -> subprocess.CompletedProcess:
        full_env = self.child_env()
        full_env.update(env or {})
        return subprocess.run(
            [*CHILD_PYTHON, "-I", "-B", str(script), *args],
            capture_output=True,
            text=True,
            env=full_env,
            timeout=120,
        )

    def ok(self, *args: str, env: dict | None = None) -> dict:
        r = self.run_recreate(*args, env=env)
        self.assertEqual(r.returncode, 0, r.stderr)
        return json.loads(r.stdout)

    def schema_errors(self, data, name: str) -> list[str]:
        from intakelib import schema

        return schema.validate(data, load_schema(name))
