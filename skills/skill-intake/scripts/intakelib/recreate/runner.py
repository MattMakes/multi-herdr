from __future__ import annotations

import ctypes
import functools
import hashlib
import itertools
import math
import os
import re
import secrets
import select
import selectors
import shutil
import signal
import stat
import subprocess
import sys
import threading
import time
from contextlib import contextmanager
from dataclasses import dataclass, field, replace
from datetime import datetime, timezone
from pathlib import Path
from typing import NamedTuple

from .. import sandbox, task
from ..task import Task, TaskError
from . import app_roles, app_scan, authority, redact, state

REFUSED = 13
RUN_ID_ENV = "APP_RECREATE_RUN_ID"
NO_SANDBOX_VARS = ("APP_RECREATE_NO_SANDBOX", "SKILL_INTAKE_NO_SANDBOX")
PASS_ENV = ("PATH", "LANG", "LC_ALL", "TERM")
DEFAULT_TIMEOUT = 60.0
TIMEOUT_RANGE = (0.1, 3600.0)
DEFAULT_OUTPUT = 1 << 20
OUTPUT_RANGE = (4096, 64 << 20)
PORT_RANGE = (1, 65535)
MAX_PORTS = 16
GRACE = 2.0
DRAIN = 0.5
CHUNK = 65536
TAIL = 4000
PLAN_LIMIT = 65536
PLAN_KEYS = frozenset(("argv", "timeout_seconds", "max_output_bytes", "loopback_ports", "workdir"))
PLAN_NAME = re.compile(r"^[A-Za-z0-9._-]+\.json$")
PROBE_TIMEOUT = 10
PROBE_PROFILE = "(version 1)(allow default)"
DIR_FLAGS = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
LOG_FLAGS = os.O_RDWR | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW
BAD_PARTS = ("", ".", "..")
STREAMS = ("stdout.log", "stderr.log")
MARKS = ("mark-deny", "mark-allow")
MAC_READ = ("/usr", "/bin", "/sbin", "/System", "/Library", "/opt", "/private/etc", "/private/var/db",
            "/private/var/select", "/dev", "/Applications/Xcode.app")
MAC_TRAVERSE = ("/", "/private", "/private/var", "/var", "/etc", "/tmp")
LINUX_READ = ("/usr", "/bin", "/sbin", "/lib", "/lib32", "/lib64", "/etc", "/opt")
PROTECTED = (*sandbox.CREDENTIAL_DIRS, ".git-credentials", ".config", ".local/state")
SYSTEM_HIDDEN = ("/Library/Keychains",)
TASK_ID = "[0-9]" * 8 + "-" + "[0-9]" * 6 + "-" + "[0-9a-f]" * 6
STATE_SIDES = "|".join((*task.SIDES, state.AUTHORITY, state.OPERATOR))
STATE_REGEX = f"/({STATE_SIDES})/({TASK_ID}(/|$)|{state.BASE_SECRET}$)"
TRUE = "/usr/bin/true"
LIBSYSTEM = "/usr/lib/libSystem.B.dylib"
FILTER_PATH = 1
PID_SLACK = 1024
QUIET_SCANS = 3
MEMBER, OUTSIDE, UNKNOWN = "member", "outside", "unknown"
WRAPPERS = {"sandbox-exec": b"sandbox-exec: ", "bwrap": b"bwrap: "}
SCAN_FAILED = "the survivor scan failed"
UNSETTLED = f"the survivor scan reached its deadline before {QUIET_SCANS} quiet scans in a row"
MARK_REFUSAL = "the survivor scan did not run: the marks are not the 2 mark files of 1 run folder"
MOVED = "refused: the run folder {} changed during the run; run.json has no authority record"
NOT_STARTED = {"status": "clean", "signals": [], "swept": 0, "survivors": 0, "error": None}
REFUSAL = "no OS sandbox is usable here; nothing ran and nothing falls back to an unsandboxed run"
POLICY_REFUSAL = "the OS sandbox refused the run policy; nothing ran and nothing falls back to an unsandboxed run"
MAX_ENTRIES = 2000
MAX_DEPTH = 32
MAX_PATH = 1024
FILE_LIMIT = 64 << 20
DIGEST_BUDGET = 256 << 20
MAX_NAMES = 256
NAME_SIZE = 64
SAMPLE_SECONDS = 0.05
INTERVAL_MS = int(SAMPLE_SECONDS * 1000)
FILE_KINDS = ((stat.S_ISREG, "file"), (stat.S_ISDIR, "dir"), (stat.S_ISLNK, "symlink"))
REDACTED_PATH = "[REDACTED:path]"
NOT_LAUNCHED = "the program did not start"
SEATBELT_ONLY = "process sampling needs Seatbelt; a bwrap run is not sampled"
PID_LIST_FAILED = "the process list could not be read"
SAMPLER_UNFINISHED = "the process sampler did not finish"
FILES_LIVE = "the cleanup failed, so a process of the run can still change its files; no folder was read"
LINKED = "a file with more than 1 link gets no digest"
UNREADABLE_FILE = "a file that could not be read gets no digest"
UNREADABLE_FOLDER = "a folder that could not be read is not listed"
REDACTED_NAME = "a path that held a secret is redacted"


@dataclass(frozen=True)
class Request:
    argv: tuple[str, ...]
    timeout: float
    max_output: int
    loopback_ports: tuple[int, ...]
    workdir: str | None
    plan: str | None
    plan_sha256: str | None = None


@dataclass(frozen=True)
class Layout:
    task_id: str
    label: str
    base: str
    quarantine: str
    run: str
    target: str | None
    runs_fd: int = -1
    fd: int = -1
    t: Task | None = None

    @property
    def run_id(self) -> str:
        return os.path.basename(self.run)

    @property
    def cwd(self) -> str:
        return os.path.join(self.run, "cwd")

    @property
    def tmp(self) -> str:
        return os.path.join(self.run, "tmp")

    @property
    def start(self) -> str:
        return self.target or self.cwd

    @property
    def marks(self) -> tuple[str, str]:
        return os.path.join(self.run, MARKS[0]), os.path.join(self.run, MARKS[1])


class Sink:
    def __init__(self, dfd: int, name: str, limit: int) -> None:
        self.name = name
        self.limit = limit
        self.bytes = 0
        self.truncated = False
        self.fd = -1
        self.log = os.open(name, LOG_FLAGS, 0o600, dir_fd=dfd)

    def write(self, chunk: bytes) -> None:
        room = self.limit - self.bytes
        if len(chunk) > room:
            self.truncated = True
            chunk = chunk[:room]
        view = memoryview(chunk)
        while view:
            written = os.write(self.log, view)
            self.bytes += written
            view = view[written:]

    def captured(self) -> bytes:
        return os.pread(self.log, self.bytes, 0)

    def close(self) -> str | None:
        fd, self.log = self.log, -1
        if fd < 0:
            return None
        try:
            os.close(fd)
        except OSError as e:
            return _error_text(e)
        return None


def _stamp() -> str:
    return datetime.now(timezone.utc).isoformat(timespec="milliseconds").replace("+00:00", "Z")


def _unknown_processes(reason: str) -> dict:
    return {"state": "unknown", "reason": reason, "interval_ms": INTERVAL_MS, "seen": None, "names": []}


@dataclass
class Outcome:
    status: str
    exit_code: int | None
    cleanup: dict
    sinks: list[Sink]
    error: str | None = None
    started: str = field(default_factory=_stamp)
    wall: float | None = None
    processes: dict = field(default_factory=lambda: _unknown_processes(NOT_LAUNCHED))


@dataclass(frozen=True)
class Normal:
    run: bytes
    run_id: bytes

    def __call__(self, data: bytes) -> bytes:
        return data.replace(self.run, b"<run>").replace(self.run_id, b"<run-id>")


def _error_text(error: BaseException) -> str:
    return f"{type(error).__name__}: {error}"


def relative_to(root: Path, given: str) -> str:
    real_root = os.path.realpath(root)
    path = os.path.abspath(given)
    parent = os.path.realpath(os.path.dirname(path))
    name = os.path.basename(path)
    if name in BAD_PARTS or not task.is_within(Path(parent), Path(real_root)):
        raise TaskError(f"refused: {given} is not a file inside {real_root}")
    return os.path.relpath(os.path.join(parent, name), real_root)


def _descend(fd: int, part: str) -> int:
    try:
        return os.open(part, DIR_FLAGS, dir_fd=fd)
    finally:
        os.close(fd)


def _dir_under(root: Path, parts: tuple[str, ...]) -> int:
    if any(part in BAD_PARTS for part in parts):
        raise TaskError(f"refused path {'/'.join(parts)!r}")
    try:
        fd = os.open(root, DIR_FLAGS)
        for part in parts:
            fd = _descend(fd, part)
    except OSError as e:
        raise TaskError(f"refused: {'/'.join(parts)} is not a real folder ({e.strerror})") from e
    return fd


def _open_file(root: Path, rel: str) -> int:
    parts = Path(rel).parts
    dfd = _dir_under(root, parts[:-1])
    try:
        return os.open(parts[-1], os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=dfd)
    except OSError as e:
        raise TaskError(f"refused: {rel} is not a regular file ({e.strerror})") from e
    finally:
        os.close(dfd)


def read_under(root: Path, rel: str, limit: int) -> bytes:
    with os.fdopen(_open_file(root, rel), "rb") as f:
        if not stat.S_ISREG(os.fstat(f.fileno()).st_mode):
            raise TaskError(f"refused: {rel} is not a regular file")
        data = f.read(limit + 1)
    if len(data) > limit:
        raise TaskError(f"refused: {rel} is larger than {limit} bytes")
    return data


def _replace_in(dfd: int, name: str, data: bytes) -> None:
    temp = f".tmp-{secrets.token_hex(6)}"
    fd = os.open(temp, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600, dir_fd=dfd)
    with os.fdopen(fd, "wb") as f:
        f.write(data)
    os.replace(temp, name, src_dir_fd=dfd, dst_dir_fd=dfd)


def write_under(root: Path, rel: str, data: bytes) -> None:
    parts = Path(rel).parts
    dfd = _dir_under(root, parts[:-1])
    try:
        _replace_in(dfd, parts[-1], data)
    except OSError as e:
        raise TaskError(f"could not write {rel}: {e.strerror}") from e
    finally:
        os.close(dfd)


def _number(value, name: str, bounds: tuple, integer: bool):
    kinds = (int,) if integer else (int, float)
    if isinstance(value, bool) or not isinstance(value, kinds):
        raise TaskError(f"{name} must be a {'whole ' if integer else ''}number")
    finite = not isinstance(value, float) or math.isfinite(value)
    if not (finite and bounds[0] <= value <= bounds[1]):
        raise TaskError(f"{name} must be from {bounds[0]} to {bounds[1]}")
    return value


def _host_text(value: str) -> bool:
    try:
        os.fsencode(value)
    except UnicodeEncodeError:
        return False
    return "\0" not in value


def _check_argv(argv) -> tuple[str, ...]:
    if not isinstance(argv, list) or not argv or not all(isinstance(a, str) for a in argv):
        raise TaskError("the command must be a list of 1 or more strings")
    if not all(_host_text(a) for a in argv):
        raise TaskError("the command contains a NUL character or text that is not valid Unicode")
    return tuple(argv)


def _check_workdir(workdir) -> None:
    if workdir is not None and not isinstance(workdir, str):
        raise TaskError("workdir must be a string")
    if workdir is not None and not _host_text(workdir):
        raise TaskError("workdir contains a NUL character or text that is not valid Unicode")


def _ports(value) -> tuple[int, ...]:
    if not isinstance(value, list) or len(value) > MAX_PORTS:
        raise TaskError(f"loopback_ports must be a list of at most {MAX_PORTS} port numbers")
    return tuple(sorted({_number(port, "a loopback port", PORT_RANGE, True) for port in value}))


def _seconds(value) -> float:
    return float(_number(value, "timeout", TIMEOUT_RANGE, False))


def make_request(argv, timeout, max_output, loopback_ports, workdir, plan: str | None = None) -> Request:
    _check_workdir(workdir)
    return Request(_check_argv(argv), _seconds(timeout), _number(max_output, "max_output_bytes", OUTPUT_RANGE, True),
                   _ports(loopback_ports), workdir, plan)


def _plan_path(t: Task, given: str) -> str:
    rel = relative_to(t.c, given)
    parts = Path(rel).parts
    if len(parts) != 2 or parts[0] != "runs" or not PLAN_NAME.match(parts[1]):
        raise TaskError("refused: an observation plan is a .json file directly in C/runs/")
    return rel


def parse_plan(rel: str, data: bytes) -> dict:
    try:
        plan = app_scan.parse_json(data, f"the plan {rel}")
    except app_scan.ArtifactError as e:
        raise TaskError(f"refused: {e}") from e
    if not isinstance(plan, dict):
        raise TaskError("refused: the plan must be a JSON object")
    unknown = sorted(set(plan) - PLAN_KEYS)
    if unknown or "argv" not in plan:
        raise TaskError(f"refused: the plan needs argv and takes only {sorted(PLAN_KEYS)}; unknown: {unknown}")
    return plan


def request_of_plan(rel: str, data: bytes) -> Request:
    plan = parse_plan(rel, data)
    return make_request(plan["argv"], plan.get("timeout_seconds", DEFAULT_TIMEOUT),
                        plan.get("max_output_bytes", DEFAULT_OUTPUT), plan.get("loopback_ports", []),
                        plan.get("workdir"), plan=rel)


def _settled_digest(t: Task, rel: str) -> str:
    run_id = Path(rel).stem
    observers = [w for w in app_roles.workers(t) if w["role"] == "observer" and w.get("run_id") == run_id]
    last = observers[-1] if observers else {}
    digest = last.get("plan_sha256") if last.get("state") == "done" else None
    if not isinstance(digest, str):
        raise TaskError(f"refused: no observer settled the plan {rel}; the observer of run {run_id!r} must end "
                        f"with recreate role-result, which records the plan digest in A")
    return digest


def _settled_plan(t: Task, rel: str) -> tuple[Request, str]:
    digest = _settled_digest(t, rel)
    data = read_under(t.c, rel, PLAN_LIMIT)
    if hashlib.sha256(data).hexdigest() != digest:
        raise TaskError(f"refused: the plan {rel} changed after its observer settled it; nothing ran. "
                        f"Spawn the observer again to get a new plan")
    return request_of_plan(rel, data), digest


def plan_request(t: Task, given: str, expected: str) -> Request:
    rel = _plan_path(t, given)
    request, digest = _settled_plan(t, rel)
    if digest != expected:
        raise TaskError(f"refused: the settled plan {rel} has sha256 {digest}, not the --plan-sha256 of this "
                        f"command; the observer settled it again after recreate next showed the command. Nothing "
                        f"ran. Run recreate next and use its new observe-run command")
    return replace(request, plan_sha256=digest)


def _real_folder(path: str, name: str) -> str:
    try:
        info = os.lstat(path)
    except OSError as e:
        raise TaskError(f"no {name} folder at {path}") from e
    if not stat.S_ISDIR(info.st_mode):
        raise TaskError(f"refused: {name} is not a real folder")
    return path


def _quarantine_target(quarantine: str, rel: str) -> str:
    if "\0" in rel or os.path.isabs(rel):
        raise TaskError(f"refused: workdir {rel!r} is not a folder inside C/quarantine/")
    target = os.path.realpath(os.path.join(quarantine, rel))
    if not task.is_within(Path(target), Path(quarantine)) or not os.path.isdir(target):
        raise TaskError(f"refused: workdir {rel!r} is not a folder inside C/quarantine/")
    return target


def _workdir(t: Task, rel: str | None) -> tuple[str, str | None]:
    quarantine = _real_folder(os.path.join(os.path.realpath(t.c), "quarantine"), "C/quarantine/")
    if rel is None:
        return "cwd", None
    target = _quarantine_target(quarantine, rel)
    inner = Path(os.path.relpath(target, quarantine)).as_posix()
    return ("quarantine" if inner == "." else f"quarantine/{inner}"), target


def sandbox_kind() -> str | None:
    if any(os.environ.get(var) == "1" for var in NO_SANDBOX_VARS):
        return None
    return sandbox.kind()


def _bwrap_system(bwrap: str) -> list[str]:
    cmd = [bwrap, "--unshare-all", "--die-with-parent", "--new-session", "--proc", "/proc", "--dev", "/dev"]
    return cmd + [arg for path in LINUX_READ for arg in ("--ro-bind-try", path, path)]


def _probe_argv() -> tuple[str | None, list[str]]:
    if sys.platform == "darwin" and Path(sandbox.SANDBOX_EXEC).exists():
        return "sandbox-exec", [sandbox.SANDBOX_EXEC, "-p", PROBE_PROFILE, "/usr/bin/true"]
    bwrap = shutil.which("bwrap") if sys.platform.startswith("linux") else None
    if bwrap:
        return "bwrap", [*_bwrap_system(bwrap), "--remount-ro", "/", "--", "true"]
    return None, []


def _run_probe(argv: list[str], cwd: str | None = None, env: dict | None = None) -> tuple[int, str]:
    try:
        proc = subprocess.run(argv, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True,
                              errors="replace", timeout=PROBE_TIMEOUT, cwd=cwd, env=env)
    except (OSError, subprocess.TimeoutExpired) as e:
        return -1, str(e)[:200]
    return proc.returncode, proc.stderr.strip()[:200]


def _probe_outcome(tool: str, code: int, detail: str) -> dict:
    if code == 0:
        return {"nested": True, "mode": "direct", "detail": f"{tool} starts here"}
    return {"nested": False, "mode": "brokered", "refusal_exit": code, "detail": detail or f"{tool} exits {code}"}


def probe_nested_sandbox() -> dict:
    """Start the OS sandbox once around /usr/bin/true and report which observation mode works here.

    Observed on macOS 26 (Darwin 25.5, arm64): inside any Seatbelt profile, a nested
    `sandbox-exec` exits 71 with "sandbox-exec: sandbox_apply: Operation not permitted".
    Seatbelt does not nest. A worker whose pane runs under Seatbelt gets mode "brokered":
    it writes an observation plan to C/runs/ and the controller runs
    `recreate observe-run --plan`. A worker outside Seatbelt gets mode "direct".
    """
    tool, argv = _probe_argv()
    disabled = next((v for v in NO_SANDBOX_VARS if os.environ.get(v) == "1"), None)
    result = {"platform": sys.platform, "sandbox": tool, "nested": None, "mode": "unavailable",
              "refusal_exit": None, "detail": "no OS sandbox tool on this host", "disabled_by": disabled}
    if tool:
        result.update(_probe_outcome(tool, *_run_probe(argv)))
    if disabled:
        result["mode"] = "unavailable"
    return result


def _new_run(runs_fd: int) -> str:
    for _ in range(8):
        run_id = "r-" + secrets.token_hex(8)
        try:
            os.mkdir(run_id, 0o700, dir_fd=runs_fd)
        except FileExistsError:
            continue
        return run_id
    raise TaskError("could not allocate a unique run folder")


def _prepare(run_fd: int) -> None:
    for sub in ("cwd", "tmp"):
        os.mkdir(sub, 0o700, dir_fd=run_fd)
    for name in MARKS:
        os.close(os.open(name, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600, dir_fd=run_fd))


def _close_fds(*fds: int) -> None:
    for fd in fds:
        if fd >= 0:
            os.close(fd)


def _pinned_run(runs_fd: int) -> tuple[str, int, int]:
    run_fd = -1
    try:
        run_id = _new_run(runs_fd)
        run_fd = os.open(run_id, DIR_FLAGS, dir_fd=runs_fd)
        _prepare(run_fd)
    except BaseException:
        _close_fds(run_fd, runs_fd)
        raise
    return run_id, runs_fd, run_fd


def _allocate(t: Task, label: str, target: str | None) -> Layout:
    c = os.path.join(os.path.realpath(t.base), "contaminated", t.id)
    run_id, *fds = _pinned_run(_dir_under(Path(c), ("runs",)))
    return Layout(t.id, label, os.path.dirname(os.path.dirname(c)), os.path.join(c, "quarantine"),
                  os.path.join(c, "runs", run_id), target, *fds, t)


def _release(layout: Layout) -> None:
    _close_fds(layout.fd, layout.runs_fd)


def _moved(layout: Layout) -> bool:
    try:
        named = os.lstat(layout.run)
    except OSError:
        return True
    held = os.fstat(layout.fd)
    return (named.st_dev, named.st_ino) != (held.st_dev, held.st_ino)


def _hidden(layout: Layout) -> list[str]:
    home = Path.home()
    paths = [layout.base, task.default_base(), state.default_base(), *(home / d for d in PROTECTED), *SYSTEM_HIDDEN]
    return sorted({os.path.realpath(p) for p in paths})


def _located(name: str, start: str | None) -> str | None:
    if "/" not in name:
        return shutil.which(name, path=os.environ.get("PATH"))
    if os.path.isabs(name):
        return name
    return os.path.join(start, name) if start else None


def _executable(name: str, start: str | None) -> str | None:
    found = _located(name, start)
    if not found:
        return None
    real = os.path.realpath(found)
    return real if os.path.isfile(real) and os.access(real, os.X_OK) else None


def _require_program(name: str, start: str | None) -> None:
    if _executable(name, start) is None:
        raise TaskError(f"refused: {name!r} is not an executable file here; nothing ran. Name a program on PATH, "
                        f"an absolute path, or a path inside --workdir")


def _quote(path: str) -> str:
    if any(ord(ch) < 32 for ch in path):
        raise TaskError(f"refused: a sandbox path contains a control character: {path!r}")
    return '"' + path.replace("\\", "\\\\").replace('"', '\\"') + '"'


def _subpaths(paths) -> str:
    return " ".join(f"(subpath {_quote(p)})" for p in paths)


def _network_rules(ports: tuple[int, ...]) -> list[str]:
    rules = ["(deny network*)"]
    for port in ports:
        rules += [f'(allow network-outbound (remote ip "localhost:{port}"))',
                  f'(allow network-inbound (local ip "localhost:{port}"))',
                  f'(allow network-bind (local ip "localhost:{port}"))']
    return rules


def _read_rules(layout: Layout, hidden: list[str]) -> list[str]:
    traverse = " ".join(f"(literal {_quote(p)})" for p in MAC_TRAVERSE)
    deny_mark, allow_mark = layout.marks
    return [f"(deny file-read* (require-not (require-any {_subpaths(MAC_READ)} {traverse})))",
            "(allow file-read-metadata)",
            f"(deny file-read* {_subpaths(hidden)})",
            f'(deny file-read* (regex #"{STATE_REGEX}"))',
            f"(allow file-read* {_subpaths((layout.quarantine, layout.cwd, layout.tmp))})",
            f"(allow file-read-data (literal {_quote(allow_mark)}))",
            f"(deny file-read-data (literal {_quote(deny_mark)}))"]


def seatbelt_profile(layout: Layout, hidden: list[str], ports: tuple[int, ...]) -> str:
    writes = f'(deny file-write* (require-not (require-any {_subpaths((layout.cwd, layout.tmp))} (literal "/dev/null"))))'
    lines = ["(version 1)", "(allow default)", *_network_rules(ports), *_read_rules(layout, hidden), writes]
    return "\n".join(lines) + "\n"


def _mask(path: str) -> list[str]:
    if os.path.isdir(path):
        return ["--tmpfs", path]
    return ["--ro-bind", "/dev/null", path] if os.path.lexists(path) else []


def _masks(hidden: list[str]) -> list[str]:
    roots = [Path(os.path.realpath(root)) for root in LINUX_READ]
    inside = [path for path in hidden if any(task.is_within(Path(path), root) for root in roots)]
    return [arg for path in inside for arg in _mask(path)]


def bwrap_argv(layout: Layout, hidden: list[str]) -> list[str]:
    cmd = _bwrap_system(shutil.which("bwrap") or "bwrap")
    return cmd + _masks(hidden) + ["--ro-bind", layout.quarantine, layout.quarantine, "--bind", layout.cwd,
                                   layout.cwd, "--bind", layout.tmp, layout.tmp, "--remount-ro", "/",
                                   "--chdir", layout.start, "--"]


def _wrap(kind: str, layout: Layout, request: Request) -> list[str]:
    hidden = _hidden(layout)
    if kind == "sandbox-exec":
        return [sandbox.SANDBOX_EXEC, "-p", seatbelt_profile(layout, hidden, request.loopback_ports)]
    return bwrap_argv(layout, hidden)


def _env(layout: Layout) -> dict:
    env = {k: os.environ[k] for k in PASS_ENV if k in os.environ}
    env.update({"HOME": layout.tmp, "TMPDIR": layout.tmp, "PYTHONDONTWRITEBYTECODE": "1",
                RUN_ID_ENV: layout.run_id})
    return env


def _preflight(prefix: list[str], layout: Layout) -> str | None:
    code, detail = _run_probe([*prefix, shutil.which("true") or TRUE], cwd=layout.start, env=_env(layout))
    return None if code == 0 else (detail or f"the sandbox exits {code}")


def _read_one(sel: selectors.BaseSelector, sink: Sink) -> None:
    try:
        chunk = os.read(sink.fd, CHUNK)
    except BlockingIOError:
        return
    if chunk:
        sink.write(chunk)
    else:
        sel.unregister(sink.fd)


def _select(sel: selectors.BaseSelector, until: float) -> bool:
    ready = sel.select(max(0.0, min(until - time.monotonic(), 0.1)))
    for key, _ in ready:
        _read_one(sel, key.data)
    return any(key.data.truncated for key, _ in ready)


def _stream_status(now: float, deadline: float, exited: float | None) -> str | None:
    if now >= deadline:
        return "timeout"
    if exited is not None and now - exited >= DRAIN:
        return "exited"
    return None


def _stream(proc: subprocess.Popen, sel: selectors.BaseSelector, deadline: float) -> str | None:
    exited = None
    while sel.get_map():
        now = time.monotonic()
        if exited is None and _exited(proc):
            exited = now
        status = _stream_status(now, deadline, exited) or ("output_limit" if _select(sel, deadline) else None)
        if status:
            return status
    return None


def _await_exit(proc: subprocess.Popen, deadline: float) -> str:
    return "exited" if _until(functools.partial(_exited, proc), max(0.0, deadline - time.monotonic())) else "timeout"


def _drain(sel: selectors.BaseSelector) -> str | None:
    until = time.monotonic() + GRACE
    try:
        while sel.get_map() and time.monotonic() < until and not _select(sel, until):
            pass
    except OSError as e:
        return _error_text(e)
    return None


def _kqueue_exited(pid: int) -> bool:
    queue = select.kqueue()
    event = select.kevent(pid, select.KQ_FILTER_PROC, select.KQ_EV_ADD | select.KQ_EV_ONESHOT, select.KQ_NOTE_EXIT)
    try:
        return bool(queue.control([event], 1, 0))
    except ProcessLookupError:
        return True
    finally:
        queue.close()


def _waitid_exited(pid: int) -> bool:
    try:
        return os.waitid(os.P_PID, pid, os.WEXITED | os.WNOHANG | os.WNOWAIT) is not None
    except ChildProcessError:
        return True


def _exited(proc: subprocess.Popen) -> bool:
    if proc.returncode is not None:
        return True
    return _kqueue_exited(proc.pid) if hasattr(select, "kqueue") else _waitid_exited(proc.pid)


def _live_member(entry: str, pgid: int) -> bool:
    try:
        text = Path("/proc", entry, "stat").read_text()
    except OSError:
        return False
    fields = text[text.rfind(")") + 2:].split()
    return len(fields) > 2 and fields[0] != "Z" and fields[2] == str(pgid)


def _others_alive(pgid: int) -> bool:
    if not sys.platform.startswith("linux"):
        return True
    try:
        entries = [e for e in os.listdir("/proc") if e.isdigit()]
    except OSError:
        return True
    return any(_live_member(entry, pgid) for entry in entries)


def _group_alive(proc: subprocess.Popen) -> bool:
    try:
        os.killpg(proc.pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return not _exited(proc)
    return not _exited(proc) or _others_alive(proc.pid)


def _group_gone(proc: subprocess.Popen) -> bool:
    return not _group_alive(proc)


def _until(done, seconds: float) -> bool:
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        if done():
            return True
        time.sleep(0.02)
    return done()


@functools.cache
def _libsystem() -> ctypes.CDLL:
    lib = ctypes.CDLL(LIBSYSTEM, use_errno=True)
    lib.sandbox_check.restype = ctypes.c_int
    lib.sandbox_check.argtypes = [ctypes.c_int, ctypes.c_char_p, ctypes.c_int]
    lib.proc_listallpids.restype = ctypes.c_int
    lib.proc_listallpids.argtypes = [ctypes.c_void_p, ctypes.c_int]
    lib.proc_name.restype = ctypes.c_int
    lib.proc_name.argtypes = [ctypes.c_int, ctypes.c_void_p, ctypes.c_uint32]
    return lib


def _proc_name(pid: int) -> bytes:
    buf = ctypes.create_string_buffer(NAME_SIZE)
    got = _libsystem().proc_name(pid, buf, NAME_SIZE)
    return buf.raw[:max(got, 0)]


def _listed(lib: ctypes.CDLL) -> list[int] | None:
    buf = (ctypes.c_int * (max(lib.proc_listallpids(None, 0), 0) + PID_SLACK))()
    got = lib.proc_listallpids(buf, ctypes.sizeof(buf))
    return list(buf[:got]) if 0 < got < len(buf) else None


def _all_pids() -> list[int] | None:
    try:
        pids = _listed(_libsystem())
    except (OSError, AttributeError):
        return None
    return None if pids is None else [pid for pid in pids if pid > 0 and pid != os.getpid()]


def _denied(pid: int, path: str) -> int:
    return _libsystem().sandbox_check(pid, b"file-read-data", FILTER_PATH, ctypes.c_char_p(os.fsencode(path)))


def _alive(pid: int) -> bool:
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    return True


def _membership(pid: int, marks: tuple[str, str]) -> str:
    answers = (_denied(pid, marks[0]), _denied(pid, marks[1]))
    if answers == (1, 0):
        return MEMBER
    return UNKNOWN if -1 in answers and _alive(pid) else OUTSIDE


def _scan(marks: tuple[str, str]) -> tuple[list[int], int] | None:
    pids = _all_pids()
    if pids is None:
        return None
    found = {pid: _membership(pid, marks) for pid in pids}
    return [pid for pid, how in found.items() if how == MEMBER], sum(how == UNKNOWN for how in found.values())


def _kill(pid: int, marks: tuple[str, str]) -> int:
    if _membership(pid, marks) != MEMBER:
        return 0
    try:
        os.kill(pid, signal.SIGKILL)
    except OSError:
        return 0
    return 1


class Sampler:
    def __init__(self, marks: tuple[str, str], root: int) -> None:
        self.marks, self.root = marks, root
        self.names: dict[int, set[bytes]] = {}
        self.reason: str | None = SEATBELT_ONLY
        self.stopping = threading.Event()
        self.thread: threading.Thread | None = None
        self.began = time.monotonic()

    def elapsed(self) -> float:
        return round(time.monotonic() - self.began, 3)

    def start(self, active: bool) -> None:
        if not active:
            return
        self.reason, self.thread = None, threading.Thread(target=self._loop, daemon=True)
        try:
            self.thread.start()
        except RuntimeError as e:
            self.thread, self.reason = None, _error_text(e)

    def _loop(self) -> None:
        try:
            while self._sample() and not self.stopping.wait(SAMPLE_SECONDS):
                pass
        except (OSError, AttributeError, ValueError, ctypes.ArgumentError) as e:
            self.reason = _error_text(e)

    def _sample(self) -> bool:
        pids = _all_pids()
        if pids is None:
            self.reason = PID_LIST_FAILED
            return False
        for pid in pids:
            if pid != self.root and _membership(pid, self.marks) == MEMBER:
                self._name(pid)
        return True

    def _name(self, pid: int) -> None:
        name = _proc_name(pid)
        if _membership(pid, self.marks) == MEMBER:
            self.names.setdefault(pid, set()).add(name)

    def stop(self) -> dict:
        self.stopping.set()
        if self.thread is not None:
            self.thread.join(GRACE)
        if self.thread is None or self.thread.is_alive() or self.reason:
            return _unknown_processes(self.reason or SAMPLER_UNFINISHED)
        names = sorted({name for seen in self.names.values() for name in seen if name})
        return {"state": "sampled", "reason": None, "interval_ms": INTERVAL_MS, "seen": len(self.names),
                "names": names}


@dataclass
class Sweep:
    deadline: float
    swept: int = 0
    quiet: int = 0

    def settled(self, found: list[int], unknown: int) -> bool:
        self.quiet = 0 if found or unknown else self.quiet + 1
        return self.quiet >= QUIET_SCANS or (not self.quiet and time.monotonic() >= self.deadline)

    def error(self, unknown: int) -> str | None:
        if unknown:
            return f"the run membership of {unknown} live process(es) could not be checked"
        return None if self.quiet >= QUIET_SCANS else UNSETTLED


def _swept(sweep: Sweep, found: list[int], unknown: int) -> dict:
    return {"swept": sweep.swept, "survivors": len(found), "error": sweep.error(unknown)}


def _sweep_darwin(marks: tuple[str, str]) -> dict:
    sweep = Sweep(time.monotonic() + GRACE)
    while True:
        scan = _scan(marks)
        if scan is None:
            return {"swept": sweep.swept, "survivors": 0, "error": SCAN_FAILED}
        if sweep.settled(*scan):
            return _swept(sweep, *scan)
        sweep.swept += sum(_kill(pid, marks) for pid in scan[0])
        time.sleep(0.02)


def _mark_file(path: str) -> bool:
    try:
        return stat.S_ISREG(os.lstat(path).st_mode)
    except OSError:
        return False


def _run_marks(marks: tuple[str, str]) -> bool:
    folder = os.path.dirname(marks[0])
    named = tuple(marks) == tuple(os.path.join(folder, name) for name in MARKS)
    return named and os.path.realpath(folder) == folder and all(_mark_file(mark) for mark in marks)


def _sweep(marks: tuple[str, str]) -> dict:
    if not _run_marks(marks):
        return {"swept": 0, "survivors": 0, "error": MARK_REFUSAL}
    if sys.platform == "darwin":
        return _sweep_darwin(marks)
    return {"swept": 0, "survivors": 0, "error": None}


def _signal_live_group(proc: subprocess.Popen, sig: signal.Signals) -> bool:
    try:
        os.killpg(proc.pid, sig)
    except PermissionError:
        if _group_gone(proc):
            return False
        raise
    return True


def _escalate(proc: subprocess.Popen, signals: list[str]) -> None:
    for sig in (signal.SIGTERM, signal.SIGKILL):
        if _group_gone(proc) or not _signal_live_group(proc, sig):
            return
        signals.append(sig.name)
        _until(lambda: _group_gone(proc), GRACE)


def _signal_group(proc: subprocess.Popen) -> tuple[list[str], str | None]:
    signals: list[str] = []
    try:
        _escalate(proc, signals)
    except ProcessLookupError:
        pass
    except OSError as e:
        return signals, _error_text(e)
    return signals, None


def _cleanup_status(forced: bool, failed: bool) -> str:
    if failed:
        return "failed"
    return "forced" if forced else "clean"


def teardown(proc: subprocess.Popen, marks: tuple[str, str]) -> dict:
    signals, error = _signal_group(proc)
    sweep = _sweep(marks)
    sweep["survivors"] += int(_group_alive(proc))
    sweep["error"] = error or sweep["error"]
    forced = "SIGKILL" in signals or sweep["swept"] > 0
    status = _cleanup_status(forced, bool(sweep["survivors"] or sweep["error"]))
    return {"status": status, "signals": signals, **sweep}


def _close_sinks(sinks: list[Sink]) -> list[str]:
    return [error for error in (sink.close() for sink in sinks) if error]


def _open_sinks(layout: Layout, request: Request) -> list[Sink]:
    sinks: list[Sink] = []
    try:
        for name in STREAMS:
            sinks.append(Sink(layout.fd, name, request.max_output))
    except OSError as e:
        _close_sinks(sinks)
        raise TaskError(f"could not create the run logs in {layout.run}: {e.strerror}; nothing ran") from e
    return sinks


def _collect(proc: subprocess.Popen, sel: selectors.BaseSelector, sinks: list[Sink], timeout: float) -> str:
    deadline = time.monotonic() + timeout
    for sink, pipe in zip(sinks, (proc.stdout, proc.stderr)):
        sink.fd = pipe.fileno()
        os.set_blocking(sink.fd, False)
        sel.register(sink.fd, selectors.EVENT_READ, sink)
    return _stream(proc, sel, deadline) or _await_exit(proc, deadline)


def _reap(proc: subprocess.Popen) -> int | None:
    proc.stdout.close()
    proc.stderr.close()
    try:
        return proc.wait(timeout=GRACE)
    except subprocess.TimeoutExpired:
        return None


def _finish(proc: subprocess.Popen, sel: selectors.BaseSelector, marks: tuple[str, str], outcome: Outcome) -> None:
    try:
        outcome.cleanup = teardown(proc, marks)
        outcome.error = outcome.error or _drain(sel)
    finally:
        sel.close()
        outcome.exit_code = _reap(proc)


class Watch(NamedTuple):
    argv: tuple[str, ...]
    timeout: float
    marks: tuple[str, str]
    sample: bool


def _watch(layout: Layout, kind: str, request: Request) -> Watch:
    return Watch(request.argv, request.timeout, layout.marks, kind == "sandbox-exec")


def _capture(proc: subprocess.Popen, sel: selectors.BaseSelector, watch: Watch, outcome: Outcome) -> None:
    sampler = Sampler(watch.marks, proc.pid)
    try:
        sampler.start(watch.sample)
        outcome.status = _collect(proc, sel, outcome.sinks, watch.timeout)
    except OSError as e:
        outcome.error = _error_text(e)
    finally:
        outcome.wall = sampler.elapsed()
        outcome.processes = sampler.stop()


def _supervise(proc: subprocess.Popen, sel: selectors.BaseSelector, sinks: list[Sink], watch: Watch) -> Outcome:
    outcome = Outcome("capture_error", None, {}, sinks)
    try:
        _capture(proc, sel, watch, outcome)
    finally:
        _finish(proc, sel, watch.marks, outcome)
    return outcome


def _launch(layout: Layout, prefix: list[str], argv: tuple[str, ...]) -> subprocess.Popen:
    return subprocess.Popen([*prefix, *argv], cwd=layout.start, env=_env(layout), stdin=subprocess.DEVNULL,
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE, start_new_session=True, close_fds=True)


def _launch_with(layout: Layout, prefix: list[str], argv: tuple[str, ...]):
    sel = selectors.DefaultSelector()
    try:
        return _launch(layout, prefix, argv), sel
    except BaseException:
        sel.close()
        raise


def _execute(layout: Layout, prefix: list[str], watch: Watch, sinks: list[Sink]) -> Outcome:
    try:
        launched = _launch_with(layout, prefix, watch.argv)
    except OSError as e:
        return Outcome("launch_error", None, dict(NOT_STARTED), sinks, _error_text(e))
    return _supervise(*launched, sinks, watch)


def _wrapper_refusal(kind: str, outcome: Outcome) -> str | None:
    if outcome.status != "exited" or not outcome.exit_code:
        return None
    try:
        head = outcome.sinks[1].captured()[:TAIL]
    except OSError:
        return None
    return head.decode("utf-8", "replace").strip() if head.startswith(WRAPPERS[kind]) else None


def _classify(kind: str, outcome: Outcome) -> None:
    refusal = _wrapper_refusal(kind, outcome)
    if refusal:
        outcome.status, outcome.error = "launch_error", f"the sandbox did not start the program: {refusal}"


def _close_logs(outcome: Outcome) -> None:
    errors = _close_sinks(outcome.sinks)
    if errors and not outcome.error:
        outcome.status, outcome.error = "capture_error", f"a log did not close: {errors[0]}"


def _published(redactor: redact.Redactor, text: str) -> str:
    try:
        result = redactor.text(os.fsencode(text))
    except redact.RedactError:
        return ""
    return "" if result.suppressed else result.data.decode("utf-8", "replace")


def _tail(redactor: redact.Redactor, sink: Sink, normal: Normal) -> tuple[str, str, str | None]:
    try:
        result = redactor.text(sink.captured())
    except (redact.RedactError, OSError):
        return "", "refused", None
    if result.suppressed:
        return "", "suppressed", None
    return result.data[-TAIL:].decode("utf-8", "replace"), "done", hashlib.sha256(normal(result.data)).hexdigest()


def _stream_fields(redactor: redact.Redactor, sink: Sink, normal: Normal) -> dict:
    tail, how, digest = _tail(redactor, sink, normal)
    return {"path": sink.name, "bytes": sink.bytes, "truncated": sink.truncated, "tail": tail, "redaction": how,
            "normalized_sha256": digest}


def _escape_char(ch: str) -> str:
    code = ord(ch)
    if 0xDC80 <= code <= 0xDCFF:
        return f"\\x{code - 0xDC00:02x}"
    if code < 0x20 or code == 0x7F:
        return f"\\x{code:02x}"
    return "\\\\" if ch == "\\" else ch


def _escaped(raw: bytes) -> str:
    return "".join(_escape_char(ch) for ch in raw.decode("utf-8", "surrogateescape"))


def _shown(redactor: redact.Redactor, raw: bytes) -> tuple[str, bool]:
    text = _escaped(raw)
    shown = _published(redactor, text) or REDACTED_PATH
    return shown, shown != text


def _kind(mode: int) -> str:
    return next((name for test, name in FILE_KINDS if test(mode)), "other")


def _same_file(fd: int, info: os.stat_result) -> bool:
    held = os.fstat(fd)
    return stat.S_ISREG(held.st_mode) and (held.st_dev, held.st_ino) == (info.st_dev, info.st_ino)


@dataclass
class Walk:
    redactor: redact.Redactor
    normal: Normal
    entries: list[dict] = field(default_factory=list)
    gaps: set[str] = field(default_factory=set)
    digested: int = 0

    def below(self, dfd: int, name: str, rel: bytes, depth: int) -> None:
        fd = self._folder(dfd, name, depth)
        if fd is None:
            return
        try:
            self._list(fd, rel, depth)
        finally:
            os.close(fd)

    def _folder(self, dfd: int, name: str, depth: int) -> int | None:
        if depth > MAX_DEPTH:
            self.gaps.add(f"a folder deeper than {MAX_DEPTH} levels is not listed")
            return None
        try:
            return os.open(name, DIR_FLAGS, dir_fd=dfd)
        except OSError:
            self.gaps.add(UNREADABLE_FOLDER)
            return None

    def _room(self, _item: os.DirEntry) -> bool:
        if len(self.entries) < MAX_ENTRIES:
            return True
        self.gaps.add(f"the walk stops at {MAX_ENTRIES} entries")
        return False

    def _list(self, fd: int, rel: bytes, depth: int) -> None:
        with os.scandir(fd) as found:
            for item in itertools.takewhile(self._room, found):
                self._entry(fd, item.name, rel + b"/" + os.fsencode(item.name), depth)

    def _entry(self, dfd: int, name: str, rel: bytes, depth: int) -> None:
        info = os.stat(name, dir_fd=dfd, follow_symlinks=False)
        kind = _kind(info.st_mode)
        self._add(rel, kind, *self._content(dfd, name, info, kind))
        if kind == "dir":
            self.below(dfd, name, rel, depth + 1)

    def _content(self, dfd: int, name: str, info: os.stat_result, kind: str) -> tuple[int | None, str | None]:
        if kind == "file":
            return info.st_size, self._file_digest(dfd, name, info)
        if kind == "symlink":
            target = os.readlink(os.fsencode(name), dir_fd=dfd)
            return len(target), hashlib.sha256(self.normal(target)).hexdigest()
        return None, None

    def _refusal(self, info: os.stat_result) -> str | None:
        rules = ((info.st_nlink > 1, LINKED),
                 (info.st_size > FILE_LIMIT, f"a file larger than {FILE_LIMIT} bytes gets no digest"),
                 (self.digested + info.st_size > DIGEST_BUDGET,
                  f"the file digests of 1 run stop at {DIGEST_BUDGET} bytes"))
        return next((text for hit, text in rules if hit), None)

    def _file_digest(self, dfd: int, name: str, info: os.stat_result) -> str | None:
        refusal = self._refusal(info)
        data = None if refusal else self._read(dfd, name, info)
        if data is None:
            self.gaps.add(refusal or UNREADABLE_FILE)
            return None
        self.digested += len(data)
        return hashlib.sha256(self.normal(data)).hexdigest()

    @staticmethod
    def _read(dfd: int, name: str, info: os.stat_result) -> bytes | None:
        try:
            fd = os.open(name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=dfd)
        except OSError:
            return None
        with os.fdopen(fd, "rb") as f:
            data = f.read(FILE_LIMIT + 1) if _same_file(fd, info) else None
        return data if data is not None and len(data) == info.st_size else None

    def _add(self, rel: bytes, kind: str, size: int | None, digest: str | None) -> None:
        path, redacted = _shown(self.redactor, self.normal(rel))
        if redacted:
            self.gaps.add(REDACTED_NAME)
        if len(path) > MAX_PATH:
            self.gaps.add(f"a path longer than {MAX_PATH} characters is not recorded")
            return
        self.entries.append({"path": path, "type": kind, "bytes": size, "normalized_sha256": digest})

    def result(self) -> dict:
        entries = sorted(self.entries, key=lambda entry: entry["path"])
        reason = "; ".join(sorted(self.gaps)) or None
        return {"state": "partial" if self.gaps else "complete", "reason": reason, "count": len(entries),
                "entries": entries}


def _unknown_files(reason: str) -> dict:
    return {"state": "unknown", "reason": reason, "count": 0, "entries": []}


def _file_effects(layout: Layout, outcome: Outcome, redactor: redact.Redactor, normal: Normal) -> dict:
    if outcome.cleanup["status"] == "failed":
        return _unknown_files(FILES_LIVE)
    walk = Walk(redactor, normal)
    try:
        for top in ("cwd", "tmp"):
            walk.below(layout.fd, top, top.encode(), 0)
    except OSError as e:
        return _unknown_files(_published(redactor, f"the run folders could not be read: {_error_text(e)}"))
    return walk.result()


def _process_effects(processes: dict, redactor: redact.Redactor) -> dict:
    names = sorted({_shown(redactor, name)[0] for name in processes["names"]})
    return dict(processes, names=names[:MAX_NAMES])


def _effects(layout: Layout, outcome: Outcome, redactor: redact.Redactor, normal: Normal) -> dict:
    return {"wall_seconds": outcome.wall, "files": _file_effects(layout, outcome, redactor, normal),
            "processes": _process_effects(outcome.processes, redactor)}


def _request_fields(request: Request, redactor: redact.Redactor) -> dict:
    return {"mode": "brokered" if request.plan else "direct", "plan": request.plan,
            "plan_sha256": request.plan_sha256, "argv": [_published(redactor, arg) for arg in request.argv],
            "loopback_ports": list(request.loopback_ports), "timeout_seconds": request.timeout,
            "max_output_bytes": request.max_output}


def _outcome_fields(outcome: Outcome, redactor: redact.Redactor, normal: Normal) -> dict:
    stdout, stderr = (_stream_fields(redactor, sink, normal) for sink in outcome.sinks)
    _close_logs(outcome)
    fields = {"status": outcome.status, "exit_code": outcome.exit_code, "stdout": stdout, "stderr": stderr,
              "cleanup": dict(outcome.cleanup, error=_optional(redactor, outcome.cleanup["error"]))}
    if outcome.error:
        fields["error"] = _published(redactor, outcome.error)
    return fields


def _optional(redactor: redact.Redactor, text: str | None) -> str | None:
    return None if text is None else _published(redactor, text)


def _refuse_policy(layout: Layout, detail: str) -> tuple[int, dict]:
    shutil.rmtree(layout.run_id, ignore_errors=True, dir_fd=layout.runs_fd)
    return REFUSED, {"status": "refused", "exit": REFUSED, "reason": POLICY_REFUSAL, "detail": detail}


def _run(layout: Layout, kind: str, request: Request, redactor: redact.Redactor) -> tuple[int, dict]:
    prefix = _wrap(kind, layout, request)
    refusal = _preflight(prefix, layout)
    if refusal is not None:
        return _refuse_policy(layout, refusal)
    with _logs(layout, request) as sinks:
        return _reported(layout, kind, request, redactor,
                         _execute(layout, prefix, _watch(layout, kind, request), sinks))


@contextmanager
def _logs(layout: Layout, request: Request):
    sinks = _open_sinks(layout, request)
    try:
        yield sinks
    finally:
        _close_sinks(sinks)


def _reported(layout: Layout, kind: str, request: Request, redactor: redact.Redactor,
              outcome: Outcome) -> tuple[int, dict]:
    _classify(kind, outcome)
    return _publish(layout, _record(layout, kind, request, redactor, outcome), outcome)


def _record(layout: Layout, kind: str, request: Request, redactor: redact.Redactor, outcome: Outcome) -> dict:
    head = {"run_id": layout.run_id, "task_id": layout.task_id, "workdir": layout.label, "sandbox": kind,
            "started": outcome.started, "ended": _stamp()}
    normal = Normal(os.fsencode(layout.run), layout.run_id.encode())
    return {**head, **_request_fields(request, redactor), **_outcome_fields(outcome, redactor, normal),
            "effects": _effects(layout, outcome, redactor, normal)}


def _held_digest(layout: Layout) -> str | None:
    try:
        fd = os.open("run.json", os.O_RDONLY | os.O_NOFOLLOW, dir_fd=layout.fd)
    except OSError:
        return None
    with os.fdopen(fd, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()


def _record_held(layout: Layout, path: Path, doc: dict) -> None:
    if not _moved(layout):
        digest = authority.record(layout.t, path, doc)
        if not _moved(layout) and _held_digest(layout) == digest:
            return
        authority.record(layout.t, path, None)
    raise TaskError(MOVED.format(layout.run))


def _write_record(layout: Layout, record: dict) -> None:
    path = Path(layout.run) / "run.json"
    doc = state.validate(path, record, "observation-run")
    try:
        with state.transition(layout.t):
            _record_held(layout, path, doc)
    except OSError as e:
        raise TaskError(f"could not write {layout.run}/run.json: {e.strerror}") from e


def _publish(layout: Layout, record: dict, outcome: Outcome) -> tuple[int, dict]:
    _write_record(layout, record)
    failed = outcome.cleanup["status"] == "failed" or outcome.status == "launch_error"
    return int(failed), dict(record, run_dir=layout.run)


def _usable_kind(request: Request, start: str | None) -> str | None:
    kind = sandbox_kind()
    if kind is None:
        return None
    if kind != "sandbox-exec" and request.loopback_ports:
        raise TaskError("refused: loopback ports work on macOS only; a bwrap run has no network at all")
    _require_program(request.argv[0], start)
    return kind


def _run_released(layout: Layout, kind: str, request: Request, redactor: redact.Redactor) -> tuple[int, dict]:
    try:
        return _run(layout, kind, request, redactor)
    finally:
        _release(layout)


def observe(t: Task, request: Request, declared: list[str]) -> tuple[int, dict]:
    where = _workdir(t, request.workdir)
    redactor = redact.Redactor(declared)
    kind = _usable_kind(request, where[1])
    if kind is None:
        return REFUSED, {"status": "refused", "exit": REFUSED, "reason": REFUSAL}
    return _run_released(_allocate(t, *where), kind, request, redactor)
