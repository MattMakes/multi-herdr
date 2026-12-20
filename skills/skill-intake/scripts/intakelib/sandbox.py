"""Run clean verification commands (the rewritten scripts' tests) offline in an OS sandbox.

Ported from clean-room crlib/sandbox.py and changed for skill-intake:

- macOS uses sandbox-exec; Linux uses bwrap (bubblewrap);
- with no usable sandbox, or with SKILL_INTAKE_NO_SANDBOX=1, nothing runs and
  the run is logged as `unverified`;
- cwd is K/out/; writes are allowed only there and in a throwaway temp dir;
  reads of every task's C and D roots and of credential folders are denied;
- each run is appended to K/verify-log/log.json;
- argv runs without a shell, so a literal `$TMPDIR` or `${TMPDIR}` in it is
  replaced by the run's temp dir; the log keeps the argv as given.

No container images, so nothing is pulled from any registry.
"""

from __future__ import annotations

import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from .task import SIDES, Task, TaskError, is_within, now, read_json, resolve, write_json

SANDBOX_EXEC = "/usr/bin/sandbox-exec"
CREDENTIAL_DIRS = [".ssh", ".aws", ".gnupg", ".config/gh", ".docker", ".kube", ".netrc",
                   ".npmrc", ".pypirc", ".claude", ".codex", "Library/Keychains"]
PASS_ENV = ("PATH", "LANG", "LC_ALL", "TERM")
OUTPUT_TAIL = 4000
UNVERIFIED = 13  # exit code: no sandbox, nothing ran
PROBE_TIMEOUT = 10
TMPDIR_VAR = re.compile(r"\$(?:\{TMPDIR\}|TMPDIR(?![A-Za-z0-9_]))")


def _q(path: str) -> str:
    return '"' + path.replace("\\", "\\\\").replace('"', '\\"') + '"'


def profile(deny_read: list[str], allow_write: list[str]) -> str:
    reads = "\n".join(f"(deny file-read* (subpath {_q(p)}))" for p in deny_read)
    writes = " ".join(f"(subpath {_q(p)})" for p in allow_write)
    return (
        "(version 1)\n(allow default)\n(deny network*)\n"
        f"{reads}\n"
        f"(deny file-write* (require-not (require-any {writes} (subpath \"/dev\"))))\n"
    )


def _works(argv: list[str]) -> bool:
    try:
        return subprocess.run(argv, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                              timeout=PROBE_TIMEOUT).returncode == 0
    except (OSError, subprocess.TimeoutExpired):
        return False


def kind() -> str | None:
    """The usable sandbox on this host: "sandbox-exec", "bwrap", or None."""
    if os.environ.get("SKILL_INTAKE_NO_SANDBOX") == "1":
        return None
    if sys.platform == "darwin" and Path(SANDBOX_EXEC).exists():
        if _works([SANDBOX_EXEC, "-p", "(version 1)(allow default)", "/usr/bin/true"]):
            return "sandbox-exec"
        return None
    if sys.platform.startswith("linux"):
        bwrap = shutil.which("bwrap")
        if bwrap and _works([bwrap, "--ro-bind", "/", "/", "--dev", "/dev", "--unshare-net", "--", "true"]):
            return "bwrap"
    return None


def _hidden(task: Task) -> list[str]:
    """Paths no verify run may read: every task's C and D, and credential folders."""
    home = Path.home()
    paths = [task.base / s for s in SIDES if s != "clean"]
    paths += [home / d for d in CREDENTIAL_DIRS]
    return [os.path.realpath(p) for p in paths if p.exists()]


def _wrap(sandbox: str, argv: list[str], out: str, tmp: str, hidden: list[str]) -> list[str]:
    if sandbox == "sandbox-exec":
        prof = Path(tmp) / "profile.sb"
        prof.write_text(profile(hidden, [out, tmp]))
        return [SANDBOX_EXEC, "-f", str(prof), *argv]
    cmd = [shutil.which("bwrap") or "bwrap", "--ro-bind", "/", "/", "--dev", "/dev", "--proc", "/proc",
           "--unshare-net", "--unshare-pid", "--die-with-parent"]
    for p in hidden:
        cmd += ["--tmpfs", p] if os.path.isdir(p) else ["--ro-bind", "/dev/null", p]
    cmd += ["--bind", out, out, "--bind", tmp, tmp, "--chdir", out, "--"]
    return cmd + argv


# ---- static readers (nm, otool, objdump) on 1 hostile file ----------------------
# System folders a reader needs to start (its binary, dyld, the toolchain). Every
# other path is unreadable, except the artifact and the reader's own temp dir.
READER_SYSTEM = ("/usr", "/System", "/Library", "/Applications/Xcode.app", "/private/var/db", "/dev")
READER_LINUX_RO = ("/usr", "/bin", "/sbin", "/lib", "/lib32", "/lib64", "/etc/alternatives", "/etc/ld.so.cache")


def reader_profile(artifact: str, tmp: str) -> str:
    """sandbox-exec profile: deny by default; no network; reads of system folders,
    the artifact and `tmp` only; writes to `tmp` and /dev/null only."""
    system = " ".join(f"(subpath {_q(p)})" for p in READER_SYSTEM)
    return (
        "(version 1)\n(deny default)\n"
        "(allow process-exec* process-fork)\n"
        "(allow sysctl-read mach-lookup signal)\n"
        "(allow file-read-metadata)\n"
        f"(allow file-read* {system} (literal \"/\") (literal \"/private\") (literal \"/private/var\")"
        f" (literal {_q(artifact)}) (subpath {_q(tmp)}))\n"
        f"(allow file-write* (subpath {_q(tmp)}) (literal \"/dev/null\"))\n"
    )


def wrap_reader(sandbox: str, argv: list[str], artifact: str, tmp: str) -> list[str]:
    """argv of 1 static reader run, wrapped in the sandbox. `artifact` and `tmp` are real paths."""
    if sandbox == "sandbox-exec":
        prof = Path(tmp) / "reader.sb"
        prof.write_text(reader_profile(artifact, tmp))
        return [SANDBOX_EXEC, "-f", str(prof), *argv]
    cmd = [shutil.which("bwrap") or "bwrap", "--unshare-all", "--die-with-parent", "--new-session",
           "--clearenv", "--setenv", "PATH", "/usr/bin:/bin", "--setenv", "LANG", "C"]
    for p in READER_LINUX_RO:
        cmd += ["--ro-bind-try", p, p]
    cmd += ["--proc", "/proc", "--dev", "/dev", "--bind", tmp, tmp, "--ro-bind", artifact, artifact,
            "--chdir", tmp, "--"]
    return cmd + argv


def _check_argv(task: Task, argv: list[str]) -> None:
    """A verify run never names a file of C or D (no script from quarantine ever runs)."""
    for arg in argv:
        if "/" not in arg:
            continue
        p = resolve(arg) if os.path.isabs(os.path.expanduser(arg)) else resolve(task.k / "out" / arg)
        if any(is_within(p, task.base / s) for s in SIDES if s != "clean"):
            raise TaskError(f"refused: verify argument points into a contaminated or drafts root: {arg}")


def _log(task: Task, entry: dict) -> dict:
    """Append `entry` to K/verify-log/log.json and return it."""
    path = task.k / "verify-log" / "log.json"
    log = read_json(path) if path.is_file() else {"runs": []}
    log["runs"].append(entry)
    write_json(path, log)
    return entry


def run(task: Task, argv: list[str], timeout: int = 600) -> tuple[int, dict]:
    """Run argv in the sandbox with cwd K/out/. Return (exit code, log entry)."""
    if not argv:
        raise ValueError("no command given")
    _check_argv(task, argv)
    started, sandbox = now(), kind()
    if sandbox is None:
        return UNVERIFIED, _log(task, {"argv": argv, "started": started, "sandbox": None, "status": "unverified",
                                       "exit_code": None, "output_tail": ""})
    ran = _in_sandbox(task, sandbox, argv, timeout)
    return ran[0], _log(task, _entry(argv, started, sandbox, *ran))


def _entry(argv: list[str], started: str, sandbox: str, code: int, output: str) -> dict:
    return {"argv": argv, "started": started, "sandbox": sandbox, "status": "pass" if code == 0 else "fail",
            "exit_code": code, "output_tail": output[-OUTPUT_TAIL:]}


def _in_sandbox(task: Task, sandbox: str, argv: list[str], timeout: int) -> tuple[int, str]:
    """(exit code, output) of argv in a fresh temp dir."""
    tmp = os.path.realpath(tempfile.mkdtemp(prefix="intake-verify-"))
    try:
        return _execute(_wrapped(task, sandbox, argv, tmp), os.path.realpath(task.k / "out"), _env(tmp), timeout)
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def _wrapped(task: Task, sandbox: str, argv: list[str], tmp: str) -> list[str]:
    """argv wrapped in the sandbox, with each literal $TMPDIR replaced by `tmp`."""
    return _wrap(sandbox, [_expand(a, tmp) for a in argv], os.path.realpath(task.k / "out"), tmp, _hidden(task))


def _expand(arg: str, tmp: str) -> str:
    return TMPDIR_VAR.sub(tmp.replace("\\", "\\\\"), arg)


def _env(tmp: str) -> dict[str, str]:
    env = {k: os.environ[k] for k in PASS_ENV if k in os.environ}
    env.update(HOME=tmp, TMPDIR=tmp, XDG_CACHE_HOME=f"{tmp}/cache", PIP_NO_INDEX="1",
               npm_config_offline="true", PYTHONDONTWRITEBYTECODE="1")
    return env


def _execute(cmd: list[str], cwd: str, env: dict[str, str], timeout: int) -> tuple[int, str]:
    """(exit code, output); 124 on a timeout, 127 when the program is missing."""
    try:
        proc = subprocess.run(cmd, cwd=cwd, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                              text=True, timeout=timeout, errors="replace")
        return proc.returncode, proc.stdout
    except subprocess.TimeoutExpired as exc:
        return 124, f"timed out after {timeout}s\n{_partial(exc)}"
    except FileNotFoundError as exc:
        return 127, str(exc)


def _partial(exc: subprocess.TimeoutExpired) -> str:
    partial = exc.stdout or ""
    return partial.decode("utf-8", "replace") if isinstance(partial, bytes) else partial
