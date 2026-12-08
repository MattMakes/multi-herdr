from __future__ import annotations

import ctypes
import functools
import json
import math
import os
import re
import secrets
import selectors
import shutil
import signal
import stat
import subprocess
import sys
import time
from dataclasses import dataclass
from datetime import datetime, timezone
from pathlib import Path

from .. import sandbox, task
from ..task import Task, TaskError
from . import redact, state

REFUSED = 13
RUN_ID_ENV = "APP_RECREATE_RUN_ID"
NO_SANDBOX_VARS = ("APP_RECREATE_NO_SANDBOX", "SKILL_INTAKE_NO_SANDBOX")
PASS_ENV = ("PATH", "LANG", "LC_ALL", "TERM")
DEFAULT_TIMEOUT = 60.0
TIMEOUT_RANGE = (0.1, 3600.0)
DEFAULT_OUTPUT = 1 << 20
OUTPUT_RANGE = (1, 64 << 20)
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
TRUE = "/usr/bin/true"
LIBSYSTEM = "/usr/lib/libSystem.B.dylib"
FILTER_PATH = 1
PID_SLACK = 1024
SCAN_FAILED = "the survivor scan failed"
NOT_STARTED = {"status": "clean", "signals": [], "swept": 0, "survivors": 0, "error": None}
REFUSAL = "no OS sandbox is usable here; nothing ran and nothing falls back to an unsandboxed run"
POLICY_REFUSAL = "the OS sandbox refused the run policy; nothing ran and nothing falls back to an unsandboxed run"


@dataclass(frozen=True)
class Request:
    argv: tuple[str, ...]
    timeout: float
    max_output: int
    loopback_ports: tuple[int, ...]
    workdir: str | None
    plan: str | None


@dataclass(frozen=True)
class Layout:
    task_id: str
    label: str
    base: str
    quarantine: str
    run: str
    target: str | None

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
        self.log = os.fdopen(os.open(name, LOG_FLAGS, 0o600, dir_fd=dfd), "w+b")

    def write(self, chunk: bytes) -> None:
        room = self.limit - self.bytes
        if len(chunk) > room:
            self.truncated = True
            chunk = chunk[:room]
        self.log.write(chunk)
        self.bytes += len(chunk)

    def captured(self) -> bytes:
        self.log.flush()
        return os.pread(self.log.fileno(), self.bytes, 0)


@dataclass
class Outcome:
    status: str
    exit_code: int | None
    cleanup: dict
    sinks: list[Sink]
    error: str | None = None


def _stamp() -> str:
    return datetime.now(timezone.utc).isoformat(timespec="milliseconds").replace("+00:00", "Z")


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
    fd = os.open(root, os.O_RDONLY | os.O_DIRECTORY)
    try:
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


def _read_plan(t: Task, rel: str) -> dict:
    try:
        plan = json.loads(read_under(t.c, rel, PLAN_LIMIT))
    except (ValueError, RecursionError) as e:
        raise TaskError(f"refused: the plan {rel} is not JSON: {e}") from e
    if not isinstance(plan, dict):
        raise TaskError("refused: the plan must be a JSON object")
    unknown = sorted(set(plan) - PLAN_KEYS)
    if unknown or "argv" not in plan:
        raise TaskError(f"refused: the plan needs argv and takes only {sorted(PLAN_KEYS)}; unknown: {unknown}")
    return plan


def plan_request(t: Task, given: str) -> Request:
    rel = _plan_path(t, given)
    plan = _read_plan(t, rel)
    return make_request(plan["argv"], plan.get("timeout_seconds", DEFAULT_TIMEOUT),
                        plan.get("max_output_bytes", DEFAULT_OUTPUT), plan.get("loopback_ports", []),
                        plan.get("workdir"), plan=rel)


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


def _probe_argv() -> tuple[str | None, list[str]]:
    if sys.platform == "darwin" and Path(sandbox.SANDBOX_EXEC).exists():
        return "sandbox-exec", [sandbox.SANDBOX_EXEC, "-p", PROBE_PROFILE, "/usr/bin/true"]
    bwrap = shutil.which("bwrap") if sys.platform.startswith("linux") else None
    if bwrap:
        return "bwrap", [bwrap, "--ro-bind", "/", "/", "--dev", "/dev", "--unshare-all", "--die-with-parent",
                         "--", "true"]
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


def _new_run(runs: str) -> str:
    for _ in range(8):
        run_id = "r-" + secrets.token_hex(8)
        try:
            os.mkdir(os.path.join(runs, run_id), 0o700)
        except FileExistsError:
            continue
        return run_id
    raise TaskError("could not allocate a unique run folder")


def _prepare(run: str) -> None:
    for sub in ("cwd", "tmp"):
        os.mkdir(os.path.join(run, sub), 0o700)
    for name in MARKS:
        os.close(os.open(os.path.join(run, name), os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600))


def _allocate(t: Task, label: str, target: str | None) -> Layout:
    runs = _real_folder(os.path.join(os.path.realpath(t.c), "runs"), "C/runs/")
    run = os.path.join(runs, _new_run(runs))
    _prepare(run)
    quarantine = os.path.join(os.path.dirname(runs), "quarantine")
    return Layout(t.id, label, os.path.realpath(t.base), quarantine, run, target)


def _hidden(layout: Layout) -> list[str]:
    home = Path.home()
    paths = [layout.base, task.default_base(), state.default_base(), *(home / d for d in PROTECTED), *SYSTEM_HIDDEN]
    return sorted({os.path.realpath(p) for p in paths})


def _executable(name: str, start: str) -> str | None:
    found = os.path.join(start, name) if "/" in name else shutil.which(name, path=os.environ.get("PATH"))
    if not found:
        return None
    real = os.path.realpath(found)
    return real if os.path.isfile(real) and os.access(real, os.X_OK) else None


def _install_root(executable: str) -> str:
    folder = os.path.dirname(executable)
    return os.path.dirname(folder) if os.path.basename(folder) == "bin" else folder


def _guarded(root: str, hidden: list[str]) -> bool:
    home = Path(os.path.realpath(Path.home()))
    if root == "/" or task.is_within(home, Path(root)):
        return True
    return any(task.overlaps(Path(root), Path(p)) for p in hidden)


def runtime_reads(layout: Layout, program: str, hidden: list[str]) -> list[str]:
    executable = _executable(program, layout.start)
    if executable is None:
        return []
    root = _install_root(executable)
    return [] if _guarded(root, hidden) else [root]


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


def _read_rules(layout: Layout, reads: list[str], hidden: list[str]) -> list[str]:
    traverse = " ".join(f"(literal {_quote(p)})" for p in MAC_TRAVERSE)
    deny_mark, allow_mark = layout.marks
    return [f"(deny file-read* (require-not (require-any {_subpaths((*MAC_READ, *reads))} {traverse})))",
            "(allow file-read-metadata)",
            f"(deny file-read* {_subpaths(hidden)})",
            f"(allow file-read* {_subpaths((layout.quarantine, layout.cwd, layout.tmp))})",
            f"(allow file-read-data (literal {_quote(allow_mark)}))",
            f"(deny file-read-data (literal {_quote(deny_mark)}))"]


def seatbelt_profile(layout: Layout, reads: list[str], hidden: list[str], ports: tuple[int, ...]) -> str:
    writes = f'(deny file-write* (require-not (require-any {_subpaths((layout.cwd, layout.tmp))} (literal "/dev/null"))))'
    lines = ["(version 1)", "(allow default)", *_network_rules(ports), *_read_rules(layout, reads, hidden), writes]
    return "\n".join(lines) + "\n"


def bwrap_argv(layout: Layout, reads: list[str]) -> list[str]:
    cmd = [shutil.which("bwrap") or "bwrap", "--unshare-all", "--die-with-parent", "--new-session",
           "--proc", "/proc", "--dev", "/dev"]
    cmd += [arg for path in LINUX_READ for arg in ("--ro-bind-try", path, path)]
    cmd += [arg for path in reads for arg in ("--ro-bind", path, path)]
    return cmd + ["--ro-bind", layout.quarantine, layout.quarantine, "--bind", layout.cwd, layout.cwd,
                  "--bind", layout.tmp, layout.tmp, "--chdir", layout.start, "--"]


def _wrap(kind: str, layout: Layout, request: Request) -> list[str]:
    hidden = _hidden(layout)
    reads = runtime_reads(layout, request.argv[0], hidden)
    if kind == "sandbox-exec":
        return [sandbox.SANDBOX_EXEC, "-p", seatbelt_profile(layout, reads, hidden, request.loopback_ports)]
    return bwrap_argv(layout, reads)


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
        if exited is None and proc.poll() is not None:
            exited = now
        status = _stream_status(now, deadline, exited) or ("output_limit" if _select(sel, deadline) else None)
        if status:
            return status
    return None


def _await_exit(proc: subprocess.Popen, deadline: float) -> str:
    try:
        proc.wait(timeout=max(0.0, deadline - time.monotonic()))
    except subprocess.TimeoutExpired:
        return "timeout"
    return "exited"


def _drain(sel: selectors.BaseSelector) -> str | None:
    until = time.monotonic() + GRACE
    try:
        while sel.get_map() and time.monotonic() < until and not _select(sel, until):
            pass
    except OSError as e:
        return _error_text(e)
    return None


def _group_alive(proc: subprocess.Popen) -> bool:
    proc.poll()
    try:
        os.killpg(proc.pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    return True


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
    return lib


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


def _in_run(pid: int, marks: tuple[str, str]) -> bool:
    return _denied(pid, marks[0]) == 1 and _denied(pid, marks[1]) == 0


def _members(marks: tuple[str, str]) -> list[int] | None:
    pids = _all_pids()
    return None if pids is None else [pid for pid in pids if _in_run(pid, marks)]


def _kill(pid: int, marks: tuple[str, str]) -> int:
    if not _in_run(pid, marks):
        return 0
    try:
        os.kill(pid, signal.SIGKILL)
    except OSError:
        return 0
    return 1


def _sweep_darwin(marks: tuple[str, str]) -> dict:
    swept, deadline = 0, time.monotonic() + GRACE
    while True:
        found = _members(marks)
        if found is None:
            return {"swept": swept, "survivors": 0, "error": SCAN_FAILED}
        if not found or time.monotonic() >= deadline:
            return {"swept": swept, "survivors": len(found), "error": None}
        swept += sum(_kill(pid, marks) for pid in found)
        time.sleep(0.02)


def _sweep(marks: tuple[str, str]) -> dict:
    if sys.platform == "darwin":
        return _sweep_darwin(marks)
    return {"swept": 0, "survivors": 0, "error": None}


def _escalate(proc: subprocess.Popen, signals: list[str]) -> None:
    for sig in (signal.SIGTERM, signal.SIGKILL):
        if _group_gone(proc):
            return
        os.killpg(proc.pid, sig)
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


def _open_sinks(layout: Layout, request: Request) -> list[Sink]:
    dfd = os.open(layout.run, DIR_FLAGS)
    try:
        return [Sink(dfd, name, request.max_output) for name in STREAMS]
    finally:
        os.close(dfd)


def _collect(proc: subprocess.Popen, sel: selectors.BaseSelector, sinks: list[Sink], timeout: float) -> str:
    deadline = time.monotonic() + timeout
    for sink in sinks:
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


def _supervise(proc: subprocess.Popen, sinks: list[Sink], timeout: float, marks: tuple[str, str]) -> Outcome:
    outcome = Outcome("capture_error", None, {}, sinks)
    sel = selectors.DefaultSelector()
    try:
        outcome.status = _collect(proc, sel, sinks, timeout)
    except OSError as e:
        outcome.error = _error_text(e)
    finally:
        _finish(proc, sel, marks, outcome)
    return outcome


def _launch(layout: Layout, prefix: list[str], argv: tuple[str, ...]) -> subprocess.Popen:
    return subprocess.Popen([*prefix, *argv], cwd=layout.start, env=_env(layout), stdin=subprocess.DEVNULL,
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE, start_new_session=True, close_fds=True)


def _execute(layout: Layout, prefix: list[str], request: Request) -> Outcome:
    sinks = _open_sinks(layout, request)
    try:
        proc = _launch(layout, prefix, request.argv)
    except OSError as e:
        return Outcome("launch_error", None, dict(NOT_STARTED), sinks, _error_text(e))
    sinks[0].fd, sinks[1].fd = proc.stdout.fileno(), proc.stderr.fileno()
    return _supervise(proc, sinks, request.timeout, layout.marks)


def _published(redactor: redact.Redactor, text: str) -> str:
    try:
        result = redactor.text(os.fsencode(text))
    except redact.RedactError:
        return ""
    return "" if result.suppressed else result.data.decode("utf-8", "replace")


def _tail(redactor: redact.Redactor, sink: Sink) -> tuple[str, str]:
    try:
        result = redactor.text(sink.captured())
    except (redact.RedactError, OSError):
        return "", "refused"
    if result.suppressed:
        return "", "suppressed"
    return result.data[-TAIL:].decode("utf-8", "replace"), "done"


def _stream_fields(redactor: redact.Redactor, sink: Sink) -> dict:
    tail, how = _tail(redactor, sink)
    sink.log.close()
    return {"path": sink.name, "bytes": sink.bytes, "truncated": sink.truncated, "tail": tail, "redaction": how}


def _request_fields(request: Request, redactor: redact.Redactor) -> dict:
    return {"mode": "brokered" if request.plan else "direct", "plan": request.plan,
            "argv": [_published(redactor, arg) for arg in request.argv],
            "loopback_ports": list(request.loopback_ports), "timeout_seconds": request.timeout,
            "max_output_bytes": request.max_output}


def _outcome_fields(outcome: Outcome, redactor: redact.Redactor) -> dict:
    stdout, stderr = (_stream_fields(redactor, sink) for sink in outcome.sinks)
    fields = {"status": outcome.status, "exit_code": outcome.exit_code, "stdout": stdout, "stderr": stderr,
              "cleanup": dict(outcome.cleanup, error=_optional(redactor, outcome.cleanup["error"]))}
    if outcome.error:
        fields["error"] = _published(redactor, outcome.error)
    return fields


def _optional(redactor: redact.Redactor, text: str | None) -> str | None:
    return None if text is None else _published(redactor, text)


def _refuse_policy(layout: Layout, detail: str) -> tuple[int, dict]:
    shutil.rmtree(layout.run, ignore_errors=True)
    return REFUSED, {"status": "refused", "exit": REFUSED, "reason": POLICY_REFUSAL, "detail": detail}


def _run(layout: Layout, kind: str, request: Request, redactor: redact.Redactor) -> tuple[int, dict]:
    prefix = _wrap(kind, layout, request)
    refusal = _preflight(prefix, layout)
    if refusal is not None:
        return _refuse_policy(layout, refusal)
    record = _record_head(layout, kind)
    outcome = _execute(layout, prefix, request)
    record.update(ended=_stamp(), **_request_fields(request, redactor), **_outcome_fields(outcome, redactor))
    return _publish(layout, record, outcome)


def _record_head(layout: Layout, kind: str) -> dict:
    return {"run_id": layout.run_id, "task_id": layout.task_id, "workdir": layout.label, "sandbox": kind,
            "started": _stamp()}


def _publish(layout: Layout, record: dict, outcome: Outcome) -> tuple[int, dict]:
    state.write_valid(Path(layout.run) / "run.json", record, "observation-run")
    return int(outcome.cleanup["status"] == "failed"), dict(record, run_dir=layout.run)


def observe(t: Task, request: Request, declared: list[str]) -> tuple[int, dict]:
    label, start = _workdir(t, request.workdir)
    redactor = redact.Redactor(declared)
    kind = sandbox_kind()
    if kind is None:
        return REFUSED, {"status": "refused", "exit": REFUSED, "reason": REFUSAL}
    if kind != "sandbox-exec" and request.loopback_ports:
        raise TaskError("refused: loopback ports work on macOS only; a bwrap run has no network at all")
    return _run(_allocate(t, label, start), kind, request, redactor)
