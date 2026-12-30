import contextlib
import fcntl
import functools
import json
import os
import re
import secrets
import shlex
import shutil
import subprocess
import tempfile
import time
from dataclasses import dataclass
from datetime import datetime, timezone
from pathlib import Path

from ledger import append_text

SLOTS = tuple(f"slot-{number}" for number in range(1, 21))
FIRST_PORT = 41001
FIXTURE_PORT = "8080"
ENGINES = {"xcode", "godot", "blender", "unreal"}
ORCHESTRATOR_TEAMMATES = ("orchestrator.md", "game-design-juicer.md")
ORCHESTRATOR_MODEL = "opus"
CHROME = (
    "test -x '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome' || command -v google-chrome "
    "|| command -v chromium || command -v chromium-browser"
)
METAL = (
    '[ "$(uname -s)" != Darwin ] || '
    '! "${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}/usr/bin/xcodebuild" '
    "-showComponent MetalToolchain 2>/dev/null | grep -q '^Status: uninstalled'"
)
PROBES = {
    "chrome": CHROME,
    "metal-toolchain": METAL,
    "ffmpeg": "command -v ffmpeg && command -v ffprobe",
    "cargo-mutants": "cargo mutants --version",
    "xcode": "xcodebuild -version",
    "godot": "command -v godot || test -d /Applications/Godot.app || test -d /Applications/Godot_mono.app",
    "blender": "command -v blender || test -d /Applications/Blender.app",
    "unreal": "command -v UnrealEditor || ls -d '/Users/Shared/Epic Games'/UE_*",
}
KEPT_ENV = ("HOME", "USER", "LOGNAME", "SHELL", "LANG", "LC_ALL", "TMPDIR", "CARGO_HOME", "RUSTUP_HOME")
STUB_ENV = ("HORCH_HERDR_BIN", "HORCH_CLAUDE_BIN", "HORCH_FAKE_LOG", "HORCH_FAKE_SCENARIO", "CLAUDE_CONFIG_DIR", "STUB_PLAN", "HORCH_QUOTA_FILE")


LOAD_FACTOR = 4
LOAD_LIMIT = LOAD_FACTOR * os.cpu_count()
PACE_LIMIT = 1000
CARGO = "cargo"
ZSH_STARTUP = (".zshenv", ".zprofile", ".zshrc", ".zlogin")
FIXED_VARIABLES = {
    "TERM": "xterm-256color",
    "HORCH_BACKEND": "herdr",
    "HORCH_NO_UPDATE": "1",
    "HORCH_NO_SELF_CHECK": "1",
}


class Skip(Exception):
    pass


class Busy(Exception):
    pass


class Refused(Exception):
    pass


class Held(Exception):
    pass


def git(repo: Path, *args: str) -> str:
    done = subprocess.run(["git", "-C", str(repo), *args], check=True, capture_output=True, text=True)
    return done.stdout.strip()


def repository_path(folder: Path, which: str) -> "Path | None":
    command = ["git", "-C", str(folder), "rev-parse", "--path-format=absolute", which]
    done = subprocess.run(command, capture_output=True, text=True)
    found = done.stdout.strip()
    return Path(found) if done.returncode == 0 and found else None


def main_root(root: Path) -> Path:
    common = repository_path(root, "--git-common-dir")
    if common.name == ".git":
        return common.parent
    return main_root_away_from_its_git_dir(common, root)


def main_root_away_from_its_git_dir(common: Path, root: Path) -> Path:
    submodule = repository_path(common, "--show-toplevel")
    if submodule:
        return submodule
    if git(common, "rev-parse", "--is-bare-repository") == "true":
        return common
    holders = (folder.parent for folder in (root, *root.parents) if folder.name == ".worktrees")
    fleet_holder = next((found for found in holders if repository_path(found, "--git-dir") == common), root)
    return repository_path(fleet_holder, "--show-toplevel")


@dataclass(frozen=True)
class Places:
    root: Path
    main: Path
    fixtures: Path
    scratch: Path
    evidence: Path
    stubbed: bool

    @staticmethod
    def of(root: Path) -> "Places":
        main = main_root(root)
        given = os.environ.get
        return Places(
            root=root,
            main=main,
            fixtures=Path(given("LIVE_WORKFLOW_FIXTURES") or root / "scripts/live/workflows"),
            scratch=Path(given("LIVE_WORKFLOW_SCRATCH") or main / ".worktrees/_scratch"),
            evidence=Path(given("LIVE_WORKFLOW_EVIDENCE") or root / "docs/live-checks/workflows"),
            stubbed=bool(given("LIVE_WORKFLOW_SPEC")),
        )

    def oracle(self, fixture: str) -> Path:
        return self.fixtures / f"{fixture}.oracle"


@dataclass(frozen=True)
class RunFolder:
    base: Path
    state: Path
    session: str

    @property
    def project(self) -> Path:
        return self.base / "project"

    @property
    def logs(self) -> Path:
        return self.base / "logs"

    @property
    def ledger(self) -> Path:
        return self.base / "ledger/ledger.sqlite3"

    @property
    def horch(self) -> Path:
        return self.base / "bin/horch"

    @property
    def zsh(self) -> Path:
        return self.base / "zsh"

    @property
    def policy(self) -> Path:
        return self.state / "policy.json"


def now() -> str:
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def new_run_folder(places: Places, workflow: str) -> RunFolder:
    tag = secrets.token_hex(3)
    stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    base = places.scratch / f"live-workflow-{workflow}" / f"{stamp}-{tag}"
    run = RunFolder(base=base, state=Path.home() / ".local/state/hwf" / tag, session=f"hwf{tag}")
    for folder in (run.logs, run.ledger.parent, run.horch.parent):
        folder.mkdir(parents=True)
    new_state(run)
    write_zsh_startup(run)
    return run


def write_zsh_startup(run: RunFolder) -> None:
    own_programs_first = f'export PATH={shlex.quote(str(run.horch.parent))}:"$PATH"'
    run.zsh.mkdir()
    for name in ZSH_STARTUP:
        (run.zsh / name).write_text(f'[ -r "$HOME/{name}" ] && . "$HOME/{name}"\n{own_programs_first}\n')


def new_state(run: RunFolder) -> None:
    run.state.mkdir(parents=True, mode=0o700)
    policy = {"auto_spawn_max_load_factor": LOAD_FACTOR, "auto_spawn_max_pace": PACE_LIMIT}
    run.policy.write_text(json.dumps(policy) + "\n")


def turn_pool_off(run: RunFolder, pool: str, why: str) -> None:
    off = {"pool": pool, "force_state": "exhausted", "resets_at": None, "set_at": now(), "hold": "pinned", "note": why}
    path = run.state / "telemetry/quota-overrides.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps({"schema": 1, "overrides": [], "state_overrides": [off]}) + "\n")


def program_is_present(name: str, path: str = "") -> bool:
    probe = PROBES.get(name, f"command -v {name}")
    env = {**os.environ, "PATH": path or os.environ["PATH"]}
    return subprocess.run(["sh", "-c", probe], capture_output=True, env=env).returncode == 0


def absent_program(names: list, path: str = "") -> str:
    return next((name for name in names if not program_is_present(name, path)), "")


def is_alive(pid: int) -> bool:
    return subprocess.run(["ps", "-p", str(pid)], capture_output=True).returncode == 0


def read_json(path: Path) -> dict:
    text = path.read_text() if path.is_file() else ""
    return json.loads(text or "{}")


def holder(lock: Path) -> dict:
    held = read_json(lock)
    alive = "pid" in held and is_alive(held["pid"])
    return held if alive else {}


def refuse_shared_record(held: list, record: str) -> None:
    writer = next((found["id"] for found in held if found.get("record") == record), "")
    fault = f"{writer} already runs and writes {record}; 2 fires never write 1 result file"
    if writer:
        raise Busy(fault)


def free_slot(folder: Path, record: str) -> Path:
    held = {name: holder(folder / name) for name in SLOTS}
    taken = [found for found in held.values() if found]
    refuse_shared_record(taken, record)
    free = [folder / name for name, found in held.items() if not found]
    if not free:
        raise Busy(f"all {len(SLOTS)} slots are in use: {', '.join(found['id'] for found in taken)}")
    return free[0]


def engine_lock(folder: Path, name: str) -> Path:
    lock = folder / f"engine-{name}"
    held = holder(lock)
    if held:
        raise Busy(f"the {name} engine lock is in use: {held['id']}")
    return lock


def claim(folder: Path, free_lock, workflow: str, record: str) -> Path:
    lock = free_lock(folder)
    lock.write_text(json.dumps({"pid": os.getpid(), "id": workflow, "record": record}))
    return lock


@contextlib.contextmanager
def locked(path: Path):
    path.parent.mkdir(parents=True, exist_ok=True)
    held = path.open("w")
    fcntl.flock(held, fcntl.LOCK_EX)
    with contextlib.closing(held):
        yield


def guarded_claim(folder: Path, free_lock, workflow: str, record: str) -> Path:
    guard = locked(folder / ".guard")
    with guard:
        lock = claim(folder, free_lock, workflow, record)
    return lock


@contextlib.contextmanager
def claimed(places: Places, free_lock, workflow: str, record: str):
    cleanup = contextlib.ExitStack()
    lock = guarded_claim(places.scratch / "live-workflow-slots", free_lock, workflow, record)
    cleanup.callback(lock.unlink, missing_ok=True)
    with cleanup:
        yield lock


@contextlib.contextmanager
def slot(places: Places, workflow: str, record: str):
    free = functools.partial(free_slot, record=record)
    held = claimed(places, free, workflow, record)
    with held as lock:
        yield FIRST_PORT + SLOTS.index(lock.name)


def engine_claim(places: Places, workflow: str, record: str, name: str):
    free = functools.partial(engine_lock, name=name)
    return claimed(places, free, workflow, record)


def locked_engines(toolchain: list) -> list:
    named = ENGINES & set(toolchain)
    compiler_only = {"xcode"} if "unreal" in named else set()
    return sorted(named - compiler_only)


@contextlib.contextmanager
def engine(places: Places, workflow: str, record: str, toolchain: list):
    claims = [engine_claim(places, workflow, record, name) for name in locked_engines(toolchain)]
    held = contextlib.ExitStack()
    with held:
        yield [held.enter_context(claim) for claim in claims]


def load_average(places: Places) -> float:
    given = places.stubbed and os.environ.get("LIVE_WORKFLOW_LOAD")
    return float(Path(given).read_text()) if given else os.getloadavg()[0]


def wait_for_load(places: Places, workflow: str, pause: float) -> None:
    load = load_average(places)
    said = f"the 1-minute load average is {load:.0f}, above {LOAD_LIMIT}; the fire starts when it is not"
    note = f"WAIT {workflow}: {said}\n" if load > LOAD_LIMIT else ""
    print(note, end="", flush=True)
    while load_average(places) > LOAD_LIMIT:
        time.sleep(pause)


def seed_failure(seeded: subprocess.CompletedProcess) -> Exception:
    absent = seeded.stdout.strip().removeprefix("SKIP ")
    failed = Refused(f"seed.sh exits {seeded.returncode}: {seeded.stderr.strip()}")
    return Skip(absent) if seeded.returncode == 3 else failed


def require_below(path: Path, folder: Path) -> None:
    below = path.resolve().is_relative_to(folder.resolve())
    refusal = Refused(f"{path} is not below the scratch folder {folder}")
    if not below:
        raise refusal


def run_seed(seed: Path, workflow: str, project: Path) -> None:
    command = ["bash", str(seed), workflow, str(project)]
    seeded = subprocess.run(command, capture_output=True, text=True)
    if seeded.returncode:
        raise seed_failure(seeded)


def require_local_repository(project: Path) -> None:
    made = (project / ".git").is_dir()
    remote = made and git(project, "remote")
    fault = "the fixture has a remote, and a fire never pushes" if remote else "seed.sh made no git repository"
    if remote or not made:
        raise Refused(fault)


def files_naming_the_port(fixtures: Path, fixture: str) -> list:
    folders = (fixtures / fixture, fixtures / f"{fixture}.oracle/variants")
    files = [path for folder in folders for path in folder.rglob("*") if path.is_file()]
    return [path for path in files if FIXTURE_PORT in path.read_text(errors="ignore")]


def name_port(path: Path, port: int) -> None:
    path.write_bytes(path.read_bytes().replace(FIXTURE_PORT.encode(), str(port).encode()))


def copied_with_port(fixtures: Path, copy: Path, named: list, port: int) -> Path:
    shutil.copytree(fixtures, copy, ignore=shutil.ignore_patterns("target"))
    for path in named:
        name_port(copy / path.relative_to(fixtures), port)
    return copy


@contextlib.contextmanager
def fixtures_for_port(fixtures: Path, base: Path, fixture: str, port: int):
    named = files_naming_the_port(fixtures, fixture)
    scratch = tempfile.TemporaryDirectory(dir=base)
    with scratch as temporary:
        yield copied_with_port(fixtures, Path(temporary) / "workflows", named, port) if named else fixtures


def seed_from(fixtures: Path, fixture: str, workflow: str, project: Path) -> None:
    shutil.copytree(fixtures / fixture, project, ignore=shutil.ignore_patterns("target"))
    run_seed(fixtures / f"{fixture}.oracle/seed.sh", workflow, project)


def seed_project(places: Places, run: RunFolder, workflow: str, fixture: str, port: int) -> None:
    require_below(run.project, places.scratch)
    with fixtures_for_port(places.fixtures, run.base, fixture, port) as fixtures:
        seed_from(fixtures, fixture, workflow, run.project)
    require_local_repository(run.project)


def write_claude_settings(places: Places, run: RunFolder) -> None:
    parents = {places.main, places.root}
    excluded = [str(parent / name) for parent in parents for name in ("AGENTS.md", "CLAUDE.md", ".claude/**")]
    settings = {"claudeMdExcludes": sorted(excluded), "permissions": {"deny": ["AskUserQuestion"]}}
    target = run.project / ".claude/settings.local.json"
    target.parent.mkdir(exist_ok=True)
    target.write_text(json.dumps(settings, indent=1) + "\n")
    append_text(run.project / ".git/info/exclude", "\n.claude/settings.local.json\n")


def set_model(path: Path) -> None:
    text, count = re.subn(r"(?m)^model: \S+$", f"model: {ORCHESTRATOR_MODEL}", path.read_text(), count=1)
    if count != 1:
        raise Refused(f"teammates/{path.name} has no model line")
    path.write_text(text)


def copy_roster(places: Places, run: RunFolder) -> None:
    roster = run.base / "teammates"
    shutil.copytree(places.root / "teammates", roster)
    for name in ORCHESTRATOR_TEAMMATES:
        set_model(roster / name)


def copy_built(places: Places, run: RunFolder, program: str) -> Path:
    built = places.root / "target/debug" / program
    if not built.is_file():
        raise Refused(f"{built} is missing; run cargo build --workspace --bins")
    return Path(shutil.copy2(built, run.horch.parent / program))


def build_then_copy(places: Places, run: RunFolder, program: str) -> Path:
    subprocess.run([CARGO, "build", "--quiet", "-p", program], cwd=places.root, check=True)
    return copy_built(places, run, program)


def build_and_copy(places: Places, run: RunFolder, program: str) -> Path:
    lock = locked(places.root / "target/live-workflow-build.lock")
    with lock:
        copied = build_then_copy(places, run, program)
    return copied


def copy_horch(places: Places, run: RunFolder) -> None:
    bring = copy_built if places.stubbed else build_and_copy
    bring(places, run, "horch")


def build_ui_prop_tester(places: Places, run: RunFolder) -> Path:
    return build_and_copy(places, run, "ui-prop-tester")


def fire_variables(run: RunFolder) -> dict:
    return {
        **FIXED_VARIABLES,
        "HERDR_SESSION": run.session,
        "HORCH_STATE_DIR": str(run.state),
        "HORCH_LEDGER_DB": str(run.ledger),
        "HORCH_DATA_DIR": str(run.base / "data"),
        "HORCH_PROJECT_DIR": str(run.project),
        "HORCH_TEAMMATES_DIR": str(run.base / "teammates"),
        "ZDOTDIR": str(run.zsh),
    }


def path_for(run: RunFolder) -> str:
    inherited = [entry for entry in os.environ["PATH"].split(os.pathsep) if "/.claude/" not in entry]
    return os.pathsep.join([str(run.horch.parent), *inherited])


def pane_environment(places: Places, run: RunFolder) -> dict:
    kept = KEPT_ENV + (STUB_ENV if places.stubbed else ())
    env = {key: os.environ[key] for key in kept if key in os.environ}
    return {**env, "PATH": path_for(run), **fire_variables(run)}
