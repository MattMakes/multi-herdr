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
PS_ARGV = ("/bin/ps", "-axwwE", "-o", "pid=", "-o", "command=")
DIR_FLAGS = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
BAD_PARTS = ("", ".", "..")
LOOPBACK_RULES = (
    '(allow network-outbound (remote ip "localhost:*"))',
    '(allow network-inbound (local ip "localhost:*"))',
    '(allow network-bind (local ip "localhost:*"))',
)
REFUSAL = "no OS sandbox is usable here; nothing ran and nothing falls back to an unsandboxed run"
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
    task_id: str
    label: str
    base: str
    quarantine: str
    run: str
    start: str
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


@dataclass
class Outcome:
    status: str
    exit_code: int | None
    cleanup: dict
    sinks: list[Sink]
    error: str | None = None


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
    if not (math.isfinite(value) and bounds[0] <= value <= bounds[1]):
        raise TaskError(f"{name} must be from {bounds[0]} to {bounds[1]}")
    return value


def _check_argv(argv) -> tuple[str, ...]:
    if not isinstance(argv, list) or not argv or not all(isinstance(a, str) for a in argv):
        raise TaskError("the command must be a list of 1 or more strings")
    if any("\0" in a for a in argv):
        raise TaskError("the command contains a NUL character")
    return tuple(argv)


def _check_options(allow_loopback, workdir) -> None:
    if not isinstance(allow_loopback, bool):
        raise TaskError("allow_loopback must be true or false")
    if workdir is not None and not isinstance(workdir, str):
        raise TaskError("workdir must be a string")


def make_request(argv, timeout, max_output, allow_loopback, workdir, plan: str | None = None) -> Request:
    _check_options(allow_loopback, workdir)
    return Request(_check_argv(argv), float(_number(timeout, "timeout", TIMEOUT_RANGE, False)),
                   _number(max_output, "max_output_bytes", OUTPUT_RANGE, True), allow_loopback, workdir, plan)


def _plan_path(t: Task, given: str) -> str:
    rel = relative_to(t.c, given)
    parts = Path(rel).parts
    if len(parts) != 2 or parts[0] != "runs" or not PLAN_NAME.match(parts[1]):
        raise TaskError("refused: an observation plan is a .json file directly in C/runs/")
    return rel


def _read_plan(t: Task, rel: str) -> dict:
    try:
        plan = json.loads(read_under(t.c, rel, PLAN_LIMIT))
    except ValueError as e:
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
                        plan.get("max_output_bytes", DEFAULT_OUTPUT), plan.get("allow_loopback", False),
                        plan.get("workdir"), plan=rel)


def _quarantine_target(quarantine: str, rel: str) -> str:
    target = os.path.realpath(os.path.join(quarantine, rel))
    inside = task.is_within(Path(target), Path(quarantine))
    if "\0" in rel or os.path.isabs(rel) or not inside or not os.path.isdir(target):
        raise TaskError(f"refused: workdir {rel!r} is not a folder inside C/quarantine/")
    return target


def _workdir(t: Task, rel: str | None) -> tuple[str, str | None]:
    if rel is None:
        return "cwd", None
    quarantine = os.path.realpath(t.c / "quarantine")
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


def _run_probe(argv: list[str]) -> tuple[int, str]:
    try:
        proc = subprocess.run(argv, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True,
                              errors="replace", timeout=PROBE_TIMEOUT)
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


def _runs_folder(t: Task) -> str:
    runs = os.path.join(os.path.realpath(t.c), "runs")
    try:
        info = os.lstat(runs)
    except OSError as e:
        raise TaskError(f"no C/runs/ folder in {t.c}") from e
    if not stat.S_ISDIR(info.st_mode):
        raise TaskError("refused: C/runs/ is not a real folder")
    return runs


def _new_run(runs: str) -> str:
    for _ in range(8):
        run_id = "r-" + secrets.token_hex(8)
        try:
            os.mkdir(os.path.join(runs, run_id), 0o700)
        except FileExistsError:
            continue
        return run_id
    raise TaskError("could not allocate a unique run folder")


def _allocate(t: Task, label: str, start: str | None) -> Layout:
    runs = _runs_folder(t)
    run = os.path.join(runs, _new_run(runs))
    for sub in ("cwd", "tmp"):
        os.mkdir(os.path.join(run, sub), 0o700)
    quarantine = os.path.join(os.path.dirname(runs), "quarantine")
    return Layout(os.path.basename(run), t.id, label, os.path.realpath(t.base), quarantine, run,
                  start or os.path.join(run, "cwd"), os.path.join(run, "tmp"))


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


def _bwrap_hide(path: str) -> list[str]:
    if os.path.isdir(path):
        return ["--tmpfs", path]
    return ["--ro-bind", "/dev/null", path] if os.path.lexists(path) else []


def bwrap_argv(layout: Layout, hidden: list[str]) -> list[str]:
    cmd = [shutil.which("bwrap") or "bwrap", "--ro-bind", "/", "/", "--dev", "/dev", "--proc", "/proc",
           "--unshare-all", "--die-with-parent", "--new-session"]
    cmd += [arg for path in hidden for arg in _bwrap_hide(path)]
    return cmd + ["--ro-bind", layout.quarantine, layout.quarantine, "--bind", layout.run, layout.run,
                  "--chdir", layout.start, "--"]


def _wrap(kind: str, layout: Layout, request: Request) -> list[str]:
    hidden = _hidden(layout)
    if kind == "sandbox-exec":
        profile = seatbelt_profile(layout, hidden, request.allow_loopback)
        return [sandbox.SANDBOX_EXEC, "-p", profile, *request.argv]
    return [*bwrap_argv(layout, hidden), *request.argv]


def _env(layout: Layout) -> dict:
    env = {k: os.environ[k] for k in PASS_ENV if k in os.environ}
    env.update({"HOME": layout.tmp, "TMPDIR": layout.tmp, "PYTHONDONTWRITEBYTECODE": "1",
                RUN_ID_ENV: layout.run_id})
    return env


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


def _group_gone(proc: subprocess.Popen) -> bool:
    return not _group_alive(proc)


def _until(done, seconds: float) -> bool:
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        if done():
            return True
        time.sleep(0.02)
    return done()


def _row_has(row: list[str], token: str) -> bool:
    return len(row) > 1 and row[0].isdigit() and token in row[1:]


def _ps_pids(token: str) -> list[int] | None:
    try:
        out = subprocess.run(PS_ARGV, capture_output=True, text=True, errors="replace",
                             timeout=PROBE_TIMEOUT).stdout
    except (OSError, subprocess.TimeoutExpired):
        return None
    return [int(row[0]) for row in map(str.split, out.splitlines()) if _row_has(row, token)]


def _environ_has(entry: Path, needle: bytes) -> bool:
    try:
        return needle in (entry / "environ").read_bytes().split(b"\0")
    except OSError:
        return False


def _proc_pids(token: str) -> list[int]:
    needle = token.encode()
    return [int(entry.name) for entry in Path("/proc").glob("[0-9]*") if _environ_has(entry, needle)]


def _tagged(run_id: str) -> list[int] | None:
    token = f"{RUN_ID_ENV}={run_id}"
    pids = _ps_pids(token) if sys.platform == "darwin" else _proc_pids(token)
    return None if pids is None else [pid for pid in pids if pid != os.getpid()]


def _kill_all(pids: list[int]) -> None:
    for pid in pids:
        try:
            os.kill(pid, signal.SIGKILL)
        except ProcessLookupError:
            pass


def _untagged(run_id: str) -> bool:
    return not _tagged(run_id)


def _left_after_kill(run_id: str, found: list[int]) -> int:
    if not found:
        return 0
    _kill_all(found)
    _until(lambda: _untagged(run_id), GRACE)
    return len(_tagged(run_id) or [])


def _sweep(run_id: str) -> dict:
    found = _tagged(run_id)
    if found is None:
        return {"swept": 0, "survivors": 0, "error": "the survivor scan failed"}
    return {"swept": len(found), "survivors": _left_after_kill(run_id, found), "error": None}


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
        return signals, f"{type(e).__name__}: {e}"
    return signals, None


def _cleanup_status(forced: bool, failed: bool) -> str:
    if failed:
        return "failed"
    return "forced" if forced else "clean"


def teardown(proc: subprocess.Popen, run_id: str) -> dict:
    signals, error = _signal_group(proc)
    sweep = _sweep(run_id)
    sweep["survivors"] += int(_group_alive(proc))
    sweep["error"] = error or sweep["error"]
    forced = "SIGKILL" in signals or sweep["swept"] > 0
    status = _cleanup_status(forced, bool(sweep["survivors"] or sweep["error"]))
    return {"status": status, "signals": signals, **sweep}


def _sinks(layout: Layout, request: Request, fds: tuple[int, int]) -> list[Sink]:
    run = Path(layout.run)
    return [Sink(run / "stdout.log", fds[0], request.max_output), Sink(run / "stderr.log", fds[1], request.max_output)]


def _supervise(proc: subprocess.Popen, sinks: list[Sink], timeout: float, run_id: str) -> tuple[str, dict]:
    deadline = time.monotonic() + timeout
    with selectors.DefaultSelector() as sel:
        for sink in sinks:
            os.set_blocking(sink.fd, False)
            sel.register(sink.fd, selectors.EVENT_READ, sink)
        status = _stream(proc, sel, deadline) or _await_exit(proc, deadline)
        cleanup = teardown(proc, run_id)
        _drain(sel)
    return status, cleanup


def _reap(proc: subprocess.Popen) -> int | None:
    proc.stdout.close()
    proc.stderr.close()
    try:
        return proc.wait(timeout=GRACE)
    except subprocess.TimeoutExpired:
        return None


def _launch_error(layout: Layout, request: Request, error: OSError) -> Outcome:
    clean = {"status": "clean", "signals": [], "swept": 0, "survivors": 0, "error": None}
    return Outcome("launch_error", None, clean, _sinks(layout, request, (-1, -1)), f"{type(error).__name__}: {error}")


def _execute(layout: Layout, kind: str, request: Request) -> Outcome:
    try:
        proc = subprocess.Popen(_wrap(kind, layout, request), cwd=layout.start, env=_env(layout),
                                stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                start_new_session=True, close_fds=True)
    except OSError as e:
        return _launch_error(layout, request, e)
    sinks = _sinks(layout, request, (proc.stdout.fileno(), proc.stderr.fileno()))
    status, cleanup = _supervise(proc, sinks, request.timeout, layout.run_id)
    return Outcome(status, _reap(proc), cleanup, sinks)


def _request_fields(request: Request) -> dict:
    return {"mode": "brokered" if request.plan else "direct", "plan": request.plan, "argv": list(request.argv),
            "allow_loopback": request.allow_loopback, "timeout_seconds": request.timeout,
            "max_output_bytes": request.max_output}


def _outcome_fields(outcome: Outcome, declared: list[str]) -> dict:
    redactor = redact.Redactor(declared)
    stdout, stderr = (sink.summary(redactor) for sink in outcome.sinks)
    fields = {"status": outcome.status, "exit_code": outcome.exit_code, "stdout": stdout, "stderr": stderr,
              "cleanup": outcome.cleanup}
    if outcome.error:
        fields["error"] = outcome.error
    return fields


def _write_record(run: str, record: dict) -> None:
    errors = schema.validate(record, task.read_json(SCHEMA))
    if errors:
        raise TaskError(f"run.json fails observation-run.schema.json: {'; '.join(errors[:5])}")
    task.write_json(Path(run) / "run.json", record)


def _run(layout: Layout, kind: str, request: Request, declared: list[str]) -> tuple[int, dict]:
    record = {"run_id": layout.run_id, "task_id": layout.task_id, "workdir": layout.label, "sandbox": kind,
              "started": _stamp()}
    outcome = _execute(layout, kind, request)
    record.update(ended=_stamp(), **_request_fields(request), **_outcome_fields(outcome, declared))
    _write_record(layout.run, record)
    return int(outcome.cleanup["status"] == "failed"), dict(record, run_dir=layout.run)


def observe(t: Task, request: Request, declared: list[str]) -> tuple[int, dict]:
    label, start = _workdir(t, request.workdir)
    kind = sandbox_kind()
    if kind is None:
        return REFUSED, {"status": "refused", "exit": REFUSED, "reason": REFUSAL}
    return _run(_allocate(t, label, start), kind, request, declared)
