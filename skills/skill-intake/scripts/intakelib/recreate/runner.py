from __future__ import annotations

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

from .. import sandbox, schema, task
from ..task import Task, TaskError
from . import redact

SKILL = "app-recreate"
REFUSED = 13
RUN_ID_ENV = "APP_RECREATE_RUN_ID"
NO_SANDBOX_VARS = ("APP_RECREATE_NO_SANDBOX", "SKILL_INTAKE_NO_SANDBOX")
PASS_ENV = ("PATH", "LANG", "LC_ALL", "TERM")
DEFAULT_TIMEOUT = 60.0
TIMEOUT_RANGE = (0.1, 3600.0)
DEFAULT_OUTPUT = 1 << 20
OUTPUT_RANGE = (1, 64 << 20)
GRACE = 2.0
DRAIN = 0.5
CHUNK = 65536
TAIL = 4000
PLAN_LIMIT = 65536
PLAN_KEYS = frozenset(("argv", "timeout_seconds", "max_output_bytes", "allow_loopback", "workdir"))
PLAN_NAME = re.compile(r"^[A-Za-z0-9._-]+\.json$")
PROBE_TIMEOUT = 10
PROBE_PROFILE = "(version 1)(allow default)"
LOOPBACK_RULES = (
    '(allow network-outbound (remote ip "localhost:*"))',
    '(allow network-inbound (local ip "localhost:*"))',
    '(allow network-bind (local ip "localhost:*"))',
)
SCHEMA = Path(__file__).resolve().parents[4] / SKILL / "schemas" / "observation-run.schema.json"


@dataclass(frozen=True)
class Request:
    argv: tuple[str, ...]
    timeout: float
    max_output: int
    allow_loopback: bool
    workdir: str | None
    plan: str | None


@dataclass(frozen=True)
class Layout:
    run_id: str
    base: str
    quarantine: str
    run: str
    cwd: str
    tmp: str


class Sink:
    def __init__(self, path: Path, fd: int, limit: int) -> None:
        self.path = path
        self.fd = fd
        self.limit = limit
        self.bytes = 0
        self.truncated = False
        self.file = open(path, "wb")

    def write(self, chunk: bytes) -> None:
        room = self.limit - self.bytes
        if len(chunk) > room:
            self.truncated = True
            chunk = chunk[:room]
        self.file.write(chunk)
        self.bytes += len(chunk)

    def summary(self, redactor: redact.Redactor) -> dict:
        self.file.close()
        tail = redactor.text(self.path.read_bytes()).data[-TAIL:]
        return {"path": self.path.name, "bytes": self.bytes, "truncated": self.truncated,
                "tail": tail.decode("utf-8", "replace")}


def load_task(task_dir: str) -> Task:
    t = task.load(task_dir)
    if t.manifest.get("skill") != SKILL:
        raise TaskError(f"not an {SKILL} task: {t.c}")
    return t


def _stamp() -> str:
    return datetime.now(timezone.utc).isoformat(timespec="milliseconds").replace("+00:00", "Z")


def relative_to(root: Path, given: str) -> str:
    real_root = os.path.realpath(root)
    path = os.path.abspath(given)
    parent = os.path.realpath(os.path.dirname(path))
    name = os.path.basename(path)
    if name in ("", ".", "..") or not task.is_within(Path(parent), Path(real_root)):
        raise TaskError(f"refused: {given} is not a file inside {real_root}")
    return os.path.relpath(os.path.join(parent, name), real_root)


def _dir_under(root: Path, parts: tuple[str, ...]) -> int:
    fd = os.open(root, os.O_RDONLY | os.O_DIRECTORY)
    try:
        for part in parts:
            if part in ("", ".", ".."):
                raise TaskError(f"refused path part {part!r}")
            nxt = os.open(part, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=fd)
            os.close(fd)
            fd = nxt
    except OSError as e:
        os.close(fd)
        raise TaskError(f"refused: {'/'.join(parts)} is not a real folder ({e.strerror})") from e
    except TaskError:
        os.close(fd)
        raise
    return fd


def read_under(root: Path, rel: str, limit: int) -> bytes:
    parts = Path(rel).parts
    dfd = _dir_under(root, parts[:-1])
    try:
        fd = os.open(parts[-1], os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=dfd)
    except OSError as e:
        raise TaskError(f"refused: {rel} is not a regular file ({e.strerror})") from e
    finally:
        os.close(dfd)
    with os.fdopen(fd, "rb") as f:
        info = os.fstat(f.fileno())
        if not stat.S_ISREG(info.st_mode):
            raise TaskError(f"refused: {rel} is not a regular file")
        data = f.read(limit + 1)
    if len(data) > limit:
        raise TaskError(f"refused: {rel} is larger than {limit} bytes")
    return data


def write_under(root: Path, rel: str, data: bytes) -> None:
    parts = Path(rel).parts
    dfd = _dir_under(root, parts[:-1])
    temp = f".tmp-{secrets.token_hex(6)}"
    try:
        fd = os.open(temp, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600, dir_fd=dfd)
        with os.fdopen(fd, "wb") as f:
            f.write(data)
        os.replace(temp, parts[-1], src_dir_fd=dfd, dst_dir_fd=dfd)
    except OSError as e:
        raise TaskError(f"could not write {rel}: {e.strerror}") from e
    finally:
        os.close(dfd)


def _number(value, name: str, bounds: tuple, integer: bool):
    kinds = (int,) if integer else (int, float)
    if isinstance(value, bool) or not isinstance(value, kinds):
        raise TaskError(f"{name} must be a {'whole ' if integer else ''}number")
    if not (math.isfinite(value) and bounds[0] <= value <= bounds[1]):
        raise TaskError(f"{name} must be from {bounds[0]} to {bounds[1]}")
    return value


def make_request(argv, timeout, max_output, allow_loopback, workdir, plan: str | None = None) -> Request:
    if not isinstance(argv, list) or not argv or not all(isinstance(a, str) for a in argv):
        raise TaskError("the command must be a list of 1 or more strings")
    if any("\0" in a for a in argv):
        raise TaskError("the command contains a NUL character")
    if not isinstance(allow_loopback, bool):
        raise TaskError("allow_loopback must be true or false")
    if workdir is not None and not isinstance(workdir, str):
        raise TaskError("workdir must be a string")
    return Request(tuple(argv), float(_number(timeout, "timeout", TIMEOUT_RANGE, False)),
                   _number(max_output, "max_output_bytes", OUTPUT_RANGE, True), allow_loopback, workdir, plan)


def plan_request(t: Task, given: str) -> Request:
    rel = relative_to(t.c, given)
    parts = Path(rel).parts
    if len(parts) != 2 or parts[0] != "runs" or not PLAN_NAME.match(parts[1]):
        raise TaskError("refused: an observation plan is a .json file directly in C/runs/")
    try:
        plan = json.loads(read_under(t.c, rel, PLAN_LIMIT))
    except ValueError as e:
        raise TaskError(f"refused: the plan {rel} is not JSON: {e}") from e
    if not isinstance(plan, dict):
        raise TaskError("refused: the plan must be a JSON object")
    unknown = sorted(set(plan) - PLAN_KEYS)
    if unknown or "argv" not in plan:
        raise TaskError(f"refused: the plan needs argv and takes only {sorted(PLAN_KEYS)}; unknown: {unknown}")
    return make_request(plan["argv"], plan.get("timeout_seconds", DEFAULT_TIMEOUT),
                        plan.get("max_output_bytes", DEFAULT_OUTPUT), plan.get("allow_loopback", False),
                        plan.get("workdir"), plan=rel)


def _workdir(t: Task, rel: str | None) -> tuple[str, str | None]:
    if rel is None:
        return "cwd", None
    quarantine = os.path.realpath(t.c / "quarantine")
    target = os.path.realpath(os.path.join(quarantine, rel))
    if "\0" in rel or os.path.isabs(rel) or not task.is_within(Path(target), Path(quarantine)):
        raise TaskError(f"refused: workdir {rel!r} is not inside C/quarantine/")
    if not os.path.isdir(target):
        raise TaskError(f"refused: workdir {rel!r} is not a folder")
    inner = os.path.relpath(target, quarantine)
    return ("quarantine" if inner == "." else f"quarantine/{Path(inner).as_posix()}"), target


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


def probe_nested_sandbox() -> dict:
    """Start the OS sandbox once around /usr/bin/true and report which observation mode works here.

    Observed on macOS 26 (Darwin 25.5, arm64): inside any Seatbelt profile, a nested
    `sandbox-exec` exits 71 with "sandbox-exec: sandbox_apply: Operation not permitted".
    Seatbelt does not nest. A worker whose pane runs under Seatbelt gets mode "brokered":
    it writes an observation plan to C/runs/ and the controller runs
    `recreate observe-run --plan`. A worker outside Seatbelt gets mode "direct".
    """
    tool, argv = _probe_argv()
    result = {"platform": sys.platform, "sandbox": tool, "nested": None, "mode": "unavailable",
              "refusal_exit": None, "detail": "no OS sandbox tool on this host",
              "disabled_by": next((v for v in NO_SANDBOX_VARS if os.environ.get(v) == "1"), None)}
    if tool is None:
        return result
    try:
        proc = subprocess.run(argv, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True,
                              errors="replace", timeout=PROBE_TIMEOUT)
        code, detail = proc.returncode, proc.stderr.strip()[:200]
    except (OSError, subprocess.TimeoutExpired) as e:
        code, detail = -1, str(e)[:200]
    if code == 0:
        result.update(nested=True, mode="direct", detail=f"{tool} starts here")
    else:
        result.update(nested=False, mode="brokered", refusal_exit=code,
                      detail=detail or f"{tool} exits {code} here")
    if result["disabled_by"]:
        result["mode"] = "unavailable"
    return result


def _allocate(t: Task) -> Layout:
    c = os.path.realpath(t.c)
    runs = os.path.join(c, "runs")
    try:
        info = os.lstat(runs)
    except OSError as e:
        raise TaskError(f"no C/runs/ folder in {c}") from e
    if not stat.S_ISDIR(info.st_mode):
        raise TaskError("refused: C/runs/ is not a real folder")
    for _ in range(8):
        run_id = "r-" + secrets.token_hex(8)
        run = os.path.join(runs, run_id)
        try:
            os.mkdir(run, 0o700)
        except FileExistsError:
            continue
        for sub in ("cwd", "tmp"):
            os.mkdir(os.path.join(run, sub), 0o700)
        return Layout(run_id, os.path.realpath(t.base), os.path.join(c, "quarantine"), run,
                      os.path.join(run, "cwd"), os.path.join(run, "tmp"))
    raise TaskError("could not allocate a unique run folder")


def _hidden(layout: Layout) -> list[str]:
    home = Path.home()
    return [layout.base, *(os.path.realpath(home / d) for d in sandbox.CREDENTIAL_DIRS)]


def _quote(path: str) -> str:
    if any(ord(ch) < 32 for ch in path):
        raise TaskError(f"refused: a sandbox path contains a control character: {path!r}")
    return '"' + path.replace("\\", "\\\\").replace('"', '\\"') + '"'


def seatbelt_profile(layout: Layout, hidden: list[str], allow_loopback: bool) -> str:
    lines = ["(version 1)", "(allow default)", "(deny network*)"]
    if allow_loopback:
        lines += LOOPBACK_RULES
    lines.append("(deny file-read* " + " ".join(f"(subpath {_quote(p)})" for p in hidden) + ")")
    lines.append(f"(allow file-read* (subpath {_quote(layout.quarantine)}) (subpath {_quote(layout.run)}))")
    lines.append(f'(deny file-write* (require-not (require-any (subpath {_quote(layout.run)}) (literal "/dev/null"))))')
    return "\n".join(lines) + "\n"


def bwrap_argv(layout: Layout, hidden: list[str], cwd: str) -> list[str]:
    cmd = [shutil.which("bwrap") or "bwrap", "--ro-bind", "/", "/", "--dev", "/dev", "--proc", "/proc",
           "--unshare-all", "--die-with-parent", "--new-session"]
    for path in hidden:
        if os.path.isdir(path):
            cmd += ["--tmpfs", path]
        elif os.path.lexists(path):
            cmd += ["--ro-bind", "/dev/null", path]
    return cmd + ["--ro-bind", layout.quarantine, layout.quarantine, "--bind", layout.run, layout.run,
                  "--chdir", cwd, "--"]


def _wrap(kind: str, layout: Layout, request: Request, cwd: str) -> list[str]:
    hidden = _hidden(layout)
    if kind == "sandbox-exec":
        return [sandbox.SANDBOX_EXEC, "-p", seatbelt_profile(layout, hidden, request.allow_loopback),
                *request.argv]
    return [*bwrap_argv(layout, hidden, cwd), *request.argv]


def _env(layout: Layout) -> dict:
    env = {k: os.environ[k] for k in PASS_ENV if k in os.environ}
    env.update({"HOME": layout.tmp, "TMPDIR": layout.tmp, "PYTHONDONTWRITEBYTECODE": "1",
                RUN_ID_ENV: layout.run_id})
    return env


def _select(sel: selectors.BaseSelector, until: float) -> bool:
    for key, _ in sel.select(max(0.0, min(until - time.monotonic(), 0.1))):
        sink = key.data
        try:
            chunk = os.read(sink.fd, CHUNK)
        except BlockingIOError:
            continue
        if not chunk:
            sel.unregister(sink.fd)
            continue
        sink.write(chunk)
        if sink.truncated:
            return True
    return False


def _pump(proc: subprocess.Popen, sel: selectors.BaseSelector, deadline: float) -> str:
    exited = None
    while sel.get_map():
        now = time.monotonic()
        if now >= deadline:
            return "timeout"
        if exited is None and proc.poll() is not None:
            exited = now
        if exited is not None and now - exited >= DRAIN:
            return "exited"
        if _select(sel, deadline):
            return "output_limit"
    try:
        proc.wait(timeout=max(0.0, deadline - time.monotonic()))
    except subprocess.TimeoutExpired:
        return "timeout"
    return "exited"


def _drain(sel: selectors.BaseSelector) -> None:
    until = time.monotonic() + GRACE
    while sel.get_map() and time.monotonic() < until:
        if _select(sel, until):
            return


def _group_alive(proc: subprocess.Popen) -> bool:
    proc.poll()
    try:
        os.killpg(proc.pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    return True


def _until(done, seconds: float) -> bool:
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        if done():
            return True
        time.sleep(0.02)
    return done()


def _tagged(run_id: str) -> list[int] | None:
    token = f"{RUN_ID_ENV}={run_id}"
    if sys.platform == "darwin":
        try:
            out = subprocess.run(["/bin/ps", "-axwwE", "-o", "pid=", "-o", "command="], capture_output=True,
                                 text=True, errors="replace", timeout=PROBE_TIMEOUT).stdout
        except (OSError, subprocess.TimeoutExpired):
            return None
        rows = (line.split() for line in out.splitlines())
        pids = [int(row[0]) for row in rows if len(row) > 1 and row[0].isdigit() and token in row[1:]]
    else:
        pids = []
        for entry in Path("/proc").glob("[0-9]*"):
            try:
                environ = (entry / "environ").read_bytes()
            except OSError:
                continue
            if token.encode() in environ.split(b"\0"):
                pids.append(int(entry.name))
    return [pid for pid in pids if pid != os.getpid()]


def _sweep(run_id: str) -> tuple[int, int, str | None]:
    found = _tagged(run_id)
    if found is None:
        return 0, 0, "the survivor scan failed"
    for pid in found:
        try:
            os.kill(pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
    left: list[int] = []
    if found:
        _until(lambda: not (_tagged(run_id) or []), GRACE)
        left = _tagged(run_id) or []
    return len(found), len(left), None


def teardown(proc: subprocess.Popen, run_id: str) -> dict:
    signals: list[str] = []
    error = None
    try:
        for sig in (signal.SIGTERM, signal.SIGKILL):
            if not _group_alive(proc):
                break
            os.killpg(proc.pid, sig)
            signals.append(sig.name)
            _until(lambda: not _group_alive(proc), GRACE)
    except ProcessLookupError:
        pass
    except OSError as e:
        error = f"{type(e).__name__}: {e}"
    swept, left, scan_error = _sweep(run_id)
    survivors = left + int(_group_alive(proc))
    error = error or scan_error
    forced = "SIGKILL" in signals or swept > 0
    status = "failed" if survivors or error else "forced" if forced else "clean"
    return {"status": status, "signals": signals, "swept": swept, "survivors": survivors, "error": error}


@dataclass
class Outcome:
    status: str
    exit_code: int | None
    cleanup: dict
    sinks: list[Sink]
    error: str | None = None


def _sinks(layout: Layout, request: Request, fds: tuple[int, int]) -> list[Sink]:
    run = Path(layout.run)
    return [Sink(run / "stdout.log", fds[0], request.max_output), Sink(run / "stderr.log", fds[1], request.max_output)]


def _execute(layout: Layout, kind: str, request: Request, cwd: str) -> Outcome:
    try:
        proc = subprocess.Popen(_wrap(kind, layout, request, cwd), cwd=cwd, env=_env(layout),
                                stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                start_new_session=True, close_fds=True)
    except OSError as e:
        clean = {"status": "clean", "signals": [], "swept": 0, "survivors": 0, "error": None}
        return Outcome("launch_error", None, clean, _sinks(layout, request, (-1, -1)), f"{type(e).__name__}: {e}")
    sinks = _sinks(layout, request, (proc.stdout.fileno(), proc.stderr.fileno()))
    with selectors.DefaultSelector() as sel:
        for sink in sinks:
            os.set_blocking(sink.fd, False)
            sel.register(sink.fd, selectors.EVENT_READ, sink)
        status = _pump(proc, sel, time.monotonic() + request.timeout)
        cleanup = teardown(proc, layout.run_id)
        _drain(sel)
    proc.stdout.close()
    proc.stderr.close()
    try:
        proc.wait(timeout=GRACE)
    except subprocess.TimeoutExpired:
        pass
    return Outcome(status, proc.returncode, cleanup, sinks)


def observe(t: Task, request: Request, declared: list[str]) -> tuple[int, dict]:
    label, workdir = _workdir(t, request.workdir)
    kind = sandbox_kind()
    if kind is None:
        return REFUSED, {"status": "refused", "exit": REFUSED,
                         "reason": "no OS sandbox is usable here; nothing ran and nothing falls back to an "
                                   "unsandboxed run"}
    layout = _allocate(t)
    started = _stamp()
    outcome = _execute(layout, kind, request, workdir or layout.cwd)
    redactor = redact.Redactor(declared)
    streams = [s.summary(redactor) for s in outcome.sinks]
    record = {"run_id": layout.run_id, "task_id": t.id, "mode": "brokered" if request.plan else "direct",
              "plan": request.plan, "argv": list(request.argv), "workdir": label, "sandbox": kind,
              "allow_loopback": request.allow_loopback, "timeout_seconds": request.timeout,
              "max_output_bytes": request.max_output, "started": started, "ended": _stamp(),
              "status": outcome.status, "exit_code": outcome.exit_code, "stdout": streams[0], "stderr": streams[1],
              "cleanup": outcome.cleanup}
    if outcome.error:
        record["error"] = outcome.error
    cleanup = outcome.cleanup
    errors = schema.validate(record, task.read_json(SCHEMA))
    if errors:
        raise TaskError(f"run.json fails observation-run.schema.json: {'; '.join(errors[:5])}")
    task.write_json(Path(layout.run) / "run.json", record)
    return (1 if cleanup["status"] == "failed" else 0), dict(record, run_dir=layout.run)
