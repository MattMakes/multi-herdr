from __future__ import annotations

import base64
import contextlib
import errno
import hashlib
import itertools
import json
import os
import random
import re
import signal
import socket
import subprocess
import sys
import time
import unittest
from pathlib import Path
from unittest import mock

from base import RECREATE, RecreateTestCase
from intakelib.recreate import app_roles, authority, redact, runner, state
from intakelib.task import TaskError

SANDBOX_EXEC = "/usr/bin/sandbox-exec"
REFUSED = 13
PYTHONS = (sys.executable, "/usr/local/bin/python3", "/opt/homebrew/bin/python3", "/usr/bin/python3")


def sandbox_python() -> str:
    roots = [os.path.realpath(r) for r in (runner.MAC_READ if sys.platform == "darwin" else runner.LINUX_READ)]
    for candidate in PYTHONS:
        real = os.path.realpath(candidate)
        if os.access(real, os.X_OK) and any(real.startswith(root + os.sep) for root in roots):
            return candidate
    return sys.executable


APP_PYTHON = sandbox_python()
PY = (APP_PYTHON, "-I", "-B", "-c")
RUNNER_TAG = "APP_RECREATE_RUN_ID"
RUN_FILES = ["cwd", "mark-allow", "mark-deny", "run.json", "stderr.log", "stdout.log", "tmp"]


def wait_for_zombie(pid: int, timeout: float = 10.0) -> None:
    deadline = time.monotonic() + timeout
    state = ""
    while time.monotonic() < deadline:
        state = subprocess.run(["ps", "-o", "stat=", "-p", str(pid)], capture_output=True, text=True).stdout.strip()
        if state.startswith("Z"):
            return
        time.sleep(0.02)
    raise AssertionError(f"pid {pid} is not a zombie after {timeout} s: last ps state {state!r}")


def probe() -> dict:
    env = {k: v for k, v in os.environ.items() if not k.startswith(("APP_RECREATE_", "SKILL_INTAKE_"))}
    r = subprocess.run([sys.executable, "-I", "-B", str(RECREATE), "observe-run", "--probe"],
                       capture_output=True, text=True, env=env, timeout=60)
    return json.loads(r.stdout) if r.returncode == 0 else {"mode": "unavailable"}


def seatbelt_exit() -> int | None:
    if sys.platform != "darwin" or not Path(SANDBOX_EXEC).exists():
        return None
    return subprocess.run([SANDBOX_EXEC, "-p", "(version 1)(allow default)", "/usr/bin/true"],
                          capture_output=True, timeout=30).returncode


PROBE = probe()
DIRECT = PROBE.get("mode") == "direct"
SEATBELT = DIRECT and PROBE.get("sandbox") == "sandbox-exec"
NEEDS_SANDBOX = "the host has no usable OS sandbox for direct runs"
NEEDS_SEATBELT = "the host has no usable Seatbelt for direct runs"
HOST_PIDS = "a bwrap run has its own PID namespace, so the host cannot check a PID that the app wrote"
BWRAP_NETWORK = {"declared": errno.ECONNREFUSED, "other": errno.ECONNREFUSED, "external": errno.ENETUNREACH}
FAKE_REFUSAL = "import sys\nsys.stderr.write('sandbox-exec: sandbox_apply: Operation not permitted\\n')\nsys.exit(71)\n"
DAEMON = ("import os, sys, time\n"
          "if os.fork() == 0:\n"
          "    os.setsid()\n"
          "    if os.fork() == 0:\n"
          "        null = os.open('/dev/null', os.O_RDWR)\n"
          "        for fd in (0, 1, 2):\n"
          "            os.dup2(null, fd)\n"
          "        with open('daemon.pid.tmp', 'w') as f:\n"
          "            f.write(str(os.getpid()))\n"
          "        os.replace('daemon.pid.tmp', 'daemon.pid')\n"
          "        os.execve('/bin/sleep', ['sleep', '120'], {})\n"
          "    os._exit(0)\n"
          "while not os.path.exists('daemon.pid'):\n"
          "    time.sleep(0.05)\n")


def settle_observer(c: Path, plan: Path) -> str:
    t = state.load(str(c))
    run_id = plan.stem
    digest = hashlib.sha256(plan.read_bytes()).hexdigest() if plan.is_file() else None
    start = {"kind": "start", "id": f"observer-1@run-{run_id}", "role": "observer", "unit": None, "run_id": run_id,
             "fix": False, "worker": "worker-1", "brief": str(c / "briefs" / "observer-1.md"),
             "status_file": str(c / "status" / "observer-1.json"), "started": "2026-12-07T10:00:00+00:00"}
    end = {"kind": "end", "id": start["id"], "state": "done", "at": "2026-12-07T10:05:00+00:00",
           "at_ns": time.time_ns(), "incidents": [], "plan_sha256": digest}
    path = app_roles.log_path(t)
    state.private_root(path.parent)
    with path.open("a", encoding="utf-8") as f:
        f.write(json.dumps(start) + "\n" + json.dumps(end) + "\n")
    return digest


def no_sandbox(**extra):
    patches = {"sandbox_kind": mock.DEFAULT, "_preflight": mock.DEFAULT, "_wrap": mock.DEFAULT, **extra}
    return mock.patch.multiple(runner, **patches)


def configured(mocks: dict, prefix: list | None = None) -> None:
    mocks["sandbox_kind"].return_value = "sandbox-exec"
    mocks["_preflight"].return_value = None
    mocks["_wrap"].return_value = prefix or []


def alive(pid: int) -> bool:
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    return True


def gone_within(pid: int, seconds: float) -> bool:
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        if not alive(pid):
            return True
        time.sleep(0.05)
    return not alive(pid)


def first_stderr_line(text: str) -> str:
    line = text.splitlines()[0] if text else ""
    try:
        result = redact.Redactor([]).text(line.encode("utf-8"))
    except redact.RedactError:
        return "[the redaction refused the line]"
    return "[the redaction suppressed the line]" if result.suppressed else result.data.decode("utf-8", "replace")


class LateSweep(runner.Sweep):
    def settled(self, found: list[int], unknown: int) -> bool:
        done = super().settled(found, unknown)
        self.deadline = 0.0
        return done


def late_deadline():
    return mock.patch.object(runner, "Sweep", LateSweep)


def wait_for(path: Path, seconds: float) -> bool:
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        if path.exists() and path.read_text():
            return True
        time.sleep(0.05)
    return False


def percent_all(text: str, rng: random.Random, upper: bool) -> str:
    out = []
    for byte in text.encode("utf-8"):
        if rng.random() < 0.5 or chr(byte) in "/@+:%=&?# ":
            out.append(("%%%02X" if upper else "%%%02x") % byte)
        else:
            out.append(chr(byte))
    return "".join(out)


def json_escape(text: str, rng: random.Random) -> str:
    out = []
    for ch in text:
        if ch in '"\\':
            out.append("\\" + ch)
        elif ch == "/" and rng.random() < 0.5:
            out.append("\\/")
        elif rng.random() < 0.4:
            out.append("\\u%04x" % ord(ch) if rng.random() < 0.5 else "\\u%04X" % ord(ch))
        else:
            out.append(ch)
    return "".join(out)


def b64_inside(raw: bytes, rng: random.Random) -> str:
    pad = bytes(rng.randrange(256) for _ in range(rng.randint(0, 2)))
    return base64.b64encode(pad + raw + b"!").decode("ascii")


def random_text(rng: random.Random) -> str:
    return "".join(rng.choice('ab,:[]{}"\\ \n' + chr(0xE9)) for _ in range(rng.randint(0, 8)))


def random_json(rng: random.Random, depth: int):
    pick = rng.randrange(8 if depth else 5)
    if pick == 0:
        return random_text(rng)
    if pick in (1, 2, 3, 4):
        return (rng.randint(-99, 99), rng.random(), None, rng.random() < 0.5)[pick - 1]
    if pick in (5, 6):
        return [random_json(rng, depth - 1) for _ in range(rng.randint(0, 4))]
    return {random_text(rng): random_json(rng, depth - 1) for _ in range(rng.randint(0, 4))}


def value_count(value) -> int:
    if isinstance(value, dict):
        return 1 + sum(1 + value_count(v) for v in value.values())
    if isinstance(value, list):
        return 1 + sum(value_count(v) for v in value)
    return 1


ENCODERS = {
    "raw": lambda s, rng: s,
    "percent_upper": lambda s, rng: percent_all(s, rng, True),
    "percent_lower": lambda s, rng: percent_all(s, rng, False),
    "json": json_escape,
    "hex": lambda s, rng: s.encode("utf-8").hex(),
    "hex_mixed": lambda s, rng: "".join(ch.upper() if rng.random() < 0.5 else ch for ch in s.encode("utf-8").hex()),
    "b64": lambda s, rng: b64_inside(s.encode("utf-8"), rng),
    "percent_twice": lambda s, rng: percent_all(percent_all(s, rng, True), rng, False),
    "json_of_percent": lambda s, rng: json_escape(percent_all(s, rng, False), rng),
    "percent_of_json": lambda s, rng: percent_all(json_escape(s, rng), rng, True),
}


class RecreateCase(RecreateTestCase):
    def setUp(self) -> None:
        super().setUp()
        self.base = self.state / "app-recreate"
        t = state.create(self.base)
        self.c, self.d, self.k = t.c, t.d, t.k
        self.env = dict(os.environ)

    def make_task(self) -> Path:
        return state.create(self.base).c

    def recreate(self, *args: str, env: dict | None = None,
                 prefix: tuple[str, ...] = ()) -> subprocess.CompletedProcess:
        if not prefix:
            return self.run_recreate(*args, env=env)
        cmd = [*prefix, sys.executable, "-I", "-B", str(RECREATE), *args]
        return subprocess.run(cmd, capture_output=True, text=True, env=env or self.env, timeout=120)

    def observe(self, code: str, *flags: str, env: dict | None = None) -> tuple[subprocess.CompletedProcess, dict]:
        r = self.recreate("observe-run", "--task", str(self.c), *flags, "--", *PY, code, env=env)
        self.assertIn(r.returncode, (0, 1), r.stderr)
        return r, json.loads(r.stdout)

    def in_process(self, argv, timeout: float = 20, ports: list | None = None,
                   declared: list | None = None) -> tuple[int, dict]:
        request = runner.make_request(list(argv), timeout, 1 << 20, ports or [], None)
        return runner.observe(state.load(str(self.c)), request, declared or [])

    def run_dir(self, record: dict) -> Path:
        return self.c / "runs" / record["run_id"]

    def assert_valid_run(self, record: dict) -> None:
        on_disk = json.loads((self.run_dir(record) / "run.json").read_text())
        self.assertEqual(self.schema_errors(on_disk, "observation-run"), [])
        printed = {k: v for k, v in record.items() if k != "run_dir"}
        self.assertEqual(printed, on_disk)
        self.assertEqual(on_disk["mode"] == "brokered", on_disk["plan"] is not None)
        self.assertEqual(on_disk["plan"] is None, on_disk["plan_sha256"] is None)
        for stream in ("stdout", "stderr"):
            self.assertLessEqual(on_disk[stream]["bytes"], on_disk["max_output_bytes"])
            size = (self.run_dir(record) / on_disk[stream]["path"]).stat().st_size
            self.assertEqual(size, on_disk[stream]["bytes"])

    def kill_later(self, pid_file: Path) -> None:
        def stop() -> None:
            if pid_file.exists() and pid_file.read_text().strip().isdigit():
                pid = int(pid_file.read_text())
                if alive(pid):
                    os.kill(pid, signal.SIGKILL)
        self.addCleanup(stop)


class ProbeTests(RecreateCase):
    @unittest.skipUnless(sys.platform == "darwin" and Path(SANDBOX_EXEC).exists(), "Seatbelt exists on macOS only")
    def test_probe_agrees_with_a_direct_seatbelt_start(self) -> None:
        r = self.recreate("observe-run", "--probe")
        self.assertEqual(r.returncode, 0, r.stderr)
        result = json.loads(r.stdout)
        expected = seatbelt_exit()
        self.assertEqual(result["sandbox"], "sandbox-exec")
        self.assertEqual(result["mode"], "direct" if expected == 0 else "brokered")
        self.assertEqual(result["nested"], expected == 0)
        if expected != 0:
            self.assertEqual(result["refusal_exit"], expected)

    @unittest.skipUnless(sys.platform == "darwin" and Path(SANDBOX_EXEC).exists(), "Seatbelt exists on macOS only")
    def test_probe_inside_outer_seatbelt_reports_brokered_and_runner_refuses(self) -> None:
        if not DIRECT:
            self.skipTest("an outer Seatbelt needs a host where Seatbelt starts directly")
        outer = ("(version 1)\n(allow default)\n(deny network*)\n"
                 f"(deny file-write* (require-not (require-any (subpath \"{self.tmp}\") (subpath \"/dev\"))))\n")
        prefix = (SANDBOX_EXEC, "-p", outer)
        r = self.recreate("observe-run", "--probe", prefix=prefix)
        self.assertEqual(r.returncode, 0, r.stderr)
        result = json.loads(r.stdout)
        self.assertEqual(result["mode"], "brokered")
        self.assertFalse(result["nested"])
        self.assertEqual(result["refusal_exit"], 71)
        run = self.recreate("observe-run", "--task", str(self.c), "--", "/usr/bin/true", prefix=prefix)
        self.assertEqual(run.returncode, REFUSED, run.stderr)
        self.assertEqual(list((self.c / "runs").iterdir()), [])


class RefusalTests(RecreateCase):
    def test_disabled_sandbox_refuses_with_13_and_runs_nothing(self) -> None:
        code = "open('ran.txt', 'w').write('x')"
        for var in ("APP_RECREATE_NO_SANDBOX", "SKILL_INTAKE_NO_SANDBOX"):
            env = dict(self.env, **{var: "1"})
            r = self.recreate("observe-run", "--task", str(self.c), "--", *PY, code, env=env)
            self.assertEqual(r.returncode, REFUSED, r.stderr)
            self.assertEqual(json.loads(r.stdout)["status"], "refused")
            self.assertIn("no OS sandbox", r.stderr)
        self.assertEqual(list(self.c.rglob("ran.txt")), [])
        self.assertEqual(list((self.c / "runs").iterdir()), [])

    def test_bad_arguments_exit_2(self) -> None:
        cases = [
            ("observe-run", "--task", str(self.c)),
            ("observe-run", "--task", str(self.c), "--timeout", "0", "--", "/usr/bin/true"),
            ("observe-run", "--task", str(self.c), "--timeout", "1e400", "--", "/usr/bin/true"),
            ("observe-run", "--task", str(self.c), "--max-output-bytes", "0", "--", "/usr/bin/true"),
            ("observe-run", "--task", str(self.c), "--max-output-bytes", "4095", "--", "/usr/bin/true"),
            ("observe-run", "--task", str(self.c), "--max-output-bytes", "9" * 401, "--", "/usr/bin/true"),
            ("observe-run", "--task", str(self.c), "--loopback-port", "0", "--", "/usr/bin/true"),
            ("observe-run", "--task", str(self.c), "--loopback-port", "70000", "--", "/usr/bin/true"),
            ("observe-run", "--task", str(self.c), "--workdir", "../../drafts", "--", "/usr/bin/true"),
            ("observe-run", "--task", str(self.d), "--", "/usr/bin/true"),
        ]
        for args in cases:
            with self.subTest(args=args):
                r = self.recreate(*args)
                self.assertEqual(r.returncode, 2, r.stderr)
                self.assertNotIn("Traceback", r.stderr)
        self.assertEqual(list((self.c / "runs").iterdir()), [])


class PlanTests(RecreateCase):
    def write_plan(self, name: str, plan) -> Path:
        path = self.c / "runs" / name
        path.write_text(plan if isinstance(plan, str) else json.dumps(plan))
        return path

    def plan_run(self, path: Path, *flags: str, digest: str | None = None) -> subprocess.CompletedProcess:
        digest = digest or (hashlib.sha256(path.read_bytes()).hexdigest() if path.is_file() else "0" * 64)
        return self.recreate("observe-run", "--task", str(self.c), "--plan", str(path), "--plan-sha256", digest,
                             *flags)

    def test_bad_plans_are_refused(self) -> None:
        good = {"argv": ["/usr/bin/true"]}
        outside = self.d / "drafts" / "plan.json"
        outside.write_text(json.dumps(good))
        link = self.c / "runs" / "link.json"
        link.symlink_to(outside)
        nested = self.c / "runs" / "sub"
        nested.mkdir()
        (nested / "plan.json").write_text(json.dumps(good))
        cases = {
            "outside": outside,
            "symlink": link,
            "nested": nested / "plan.json",
            "unknown_key": self.write_plan("unknown.json", {"argv": ["/usr/bin/true"], "shell": True}),
            "old_loopback_key": self.write_plan("old.json", {"argv": ["/usr/bin/true"], "allow_loopback": True}),
            "empty_argv": self.write_plan("empty.json", {"argv": []}),
            "argv_type": self.write_plan("type.json", {"argv": "/usr/bin/true"}),
            "nul": self.write_plan("nul.json", {"argv": ["/usr/bin/true", "a\u0000b"]}),
            "not_json": self.write_plan("bad.json", "{not json"),
            "big": self.write_plan("big.json", {"argv": ["/usr/bin/true", "x" * 70000]}),
            "timeout": self.write_plan("timeout.json", {"argv": ["/usr/bin/true"], "timeout_seconds": 99999}),
            "huge_int": self.write_plan("huge.json", '{"argv": ["/usr/bin/true"], "timeout_seconds": ' + "9" * 401 + "}"),
            "nan": self.write_plan("nan.json", '{"argv": ["/usr/bin/true"], "timeout_seconds": NaN}'),
            "nul_workdir": self.write_plan("nulwd.json", {"argv": ["/usr/bin/true"], "workdir": "a\u0000b"}),
            "deep": self.write_plan("deep.json", '{"argv": ["/usr/bin/true"], "workdir": ' + "[" * 5000 + "]" * 5000 + "}"),
            "port_type": self.write_plan("ports.json", {"argv": ["/usr/bin/true"], "loopback_ports": [True]}),
            "port_range": self.write_plan("range.json", {"argv": ["/usr/bin/true"], "loopback_ports": [65536]}),
            "port_count": self.write_plan("count.json", {"argv": ["/usr/bin/true"], "loopback_ports": list(range(1, 40))}),
        }
        for name, path in cases.items():
            settle_observer(self.c, path)
            with self.subTest(name=name):
                r = self.plan_run(path)
                self.assertEqual(r.returncode, 2, r.stderr)
                self.assertNotIn("Traceback", r.stderr)
        self.assertEqual(sorted(p.name for p in (self.c / "runs").iterdir() if p.is_dir()), ["sub"])

    def test_a_plan_run_refuses_every_run_flag_even_when_its_value_is_zero(self) -> None:
        path = self.write_plan("ok.json", {"argv": ["/usr/bin/true"]})
        for flags in (("--timeout", "0"), ("--max-output-bytes", "0"), ("--timeout", "5"),
                      ("--loopback-port", "8080"), ("--workdir", "."), ("--", "/usr/bin/true")):
            with self.subTest(flags=flags):
                r = self.plan_run(path, *flags)
                self.assertEqual(r.returncode, 2, r.stderr)
                self.assertIn("from the plan only", r.stderr)
        self.assertEqual([p for p in (self.c / "runs").iterdir() if p.is_dir()], [])

    def test_a_bwrap_host_refuses_a_loopback_port(self) -> None:
        request = runner.make_request(["/usr/bin/true"], 5, 4096, [8080], None)
        with mock.patch.object(runner, "sandbox_kind", return_value="bwrap"):
            with self.assertRaises(TaskError) as caught:
                runner.observe(state.load(str(self.c)), request, [])
        self.assertIn("macOS", str(caught.exception))
        self.assertEqual(list((self.c / "runs").iterdir()), [])

    def layout(self) -> runner.Layout:
        return runner.Layout("t", "cwd", str(self.base), str(self.c / "quarantine"),
                             str(self.c / "runs" / "r-0123456789abcdef"), None)

    def test_bwrap_argv_binds_an_allowlist_and_masks_hidden_paths_in_it(self) -> None:
        layout = self.layout()
        folder, file = os.path.realpath("/etc/ssh"), os.path.realpath("/etc/hosts")
        if not (os.path.isdir(folder) and os.path.isfile(file)):
            self.skipTest("the host has no /etc/ssh folder or /etc/hosts file")
        argv = runner.bwrap_argv(layout, [folder, file, str(self.home / ".ssh")])
        pairs = list(zip(argv, argv[1:]))
        triples = list(zip(argv, argv[1:], argv[2:]))
        self.assertNotIn(("/", "/"), pairs)
        self.assertNotIn(str(self.home), argv)
        self.assertNotIn(str(self.home / ".ssh"), argv)
        self.assertNotIn(str(self.base), argv)
        self.assertIn("--unshare-all", argv)
        self.assertIn("--die-with-parent", argv)
        self.assertIn(("--bind", layout.cwd), pairs)
        self.assertIn(("--bind", layout.tmp), pairs)
        self.assertNotIn(("--bind", layout.run), pairs)
        self.assertIn(("--ro-bind", layout.quarantine), pairs)
        self.assertIn(("--tmpfs", folder), pairs)
        self.assertIn(("--ro-bind", "/dev/null", file), triples)
        self.assertLess(argv.index(folder), argv.index(layout.quarantine))

    def test_a_program_outside_the_static_reads_gets_no_read_grant(self) -> None:
        tree = self.tmp / "runtime"
        (tree / "bin").mkdir(parents=True)
        state.create(tree / "second-base")
        tool = tree / "bin" / "tool"
        tool.write_text("#!/bin/sh\n")
        tool.chmod(0o755)
        request = runner.make_request([str(tool)], 5, 4096, [], None)
        layout = self.layout()
        profile = runner._wrap("sandbox-exec", layout, request)[2]
        self.assertNotIn(str(tree), profile)
        self.assertNotIn(str(tree), runner._wrap("bwrap", layout, request))

    def test_the_state_path_rule_matches_every_root_of_a_task_and_no_system_path(self) -> None:
        t = state.load(str(self.c))
        rule = re.compile(runner.STATE_REGEX)
        roots = [t.c, t.d, t.k, state.authority_root(t), state.operator_root(t), t.k / "out" / "x.txt",
                 t.base / state.AUTHORITY / state.BASE_SECRET]
        for root in roots:
            with self.subTest(root=root):
                self.assertIsNotNone(rule.search(str(root)))
        for path in ("/usr/lib/libSystem.B.dylib", "/opt/homebrew/bin/python3", str(t.base / "clean"),
                     "/opt/app/clean/2026-12-09/x", str(t.base / state.AUTHORITY / "other-file")):
            with self.subTest(path=path):
                self.assertIsNone(rule.search(path))
        self.assertNotIn("{", runner.STATE_REGEX)
        self.assertIn(f'(deny file-read* (regex #"{runner.STATE_REGEX}"))',
                      runner.seatbelt_profile(self.layout(), [], ()))

    def test_a_plan_needs_a_settled_observer_and_its_settled_bytes(self) -> None:
        plan = self.write_plan("smoke.json", {"argv": ["/usr/bin/true"]})
        r = self.plan_run(plan)
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("settled", r.stderr)
        digest = settle_observer(self.c, plan)
        request = runner.plan_request(state.load(str(self.c)), str(plan), digest)
        self.assertEqual(request.plan_sha256, digest)
        self.assertEqual(request.loopback_ports, ())
        plan.write_text(json.dumps({"argv": ["/usr/bin/true"], "loopback_ports": [8080]}))
        r = self.plan_run(plan, digest=digest)
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("changed after", r.stderr)
        self.assertNotIn("Traceback", r.stderr)
        self.assertEqual([p for p in (self.c / "runs").iterdir() if p.is_dir()], [])

    def test_a_plan_run_needs_the_digest_of_the_plan_that_next_showed(self) -> None:
        plan = self.write_plan("again.json", {"argv": ["/usr/bin/true"]})
        shown = settle_observer(self.c, plan)
        plan.write_text(json.dumps({"argv": ["/usr/bin/true"], "loopback_ports": [8080]}))
        latest = settle_observer(self.c, plan)
        r = self.plan_run(plan, digest=shown)
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("--plan-sha256", r.stderr)
        r = self.recreate("observe-run", "--task", str(self.c), "--plan", str(plan))
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("--plan-sha256", r.stderr)
        self.assertNotIn("Traceback", r.stderr)
        self.assertEqual([p for p in (self.c / "runs").iterdir() if p.is_dir()], [])
        request = runner.plan_request(state.load(str(self.c)), str(plan), latest)
        self.assertEqual(request.loopback_ports, (8080,))

    def test_a_plan_that_the_preview_parser_refuses_does_not_run(self) -> None:
        body = json.dumps({"argv": ["/usr/bin/true"], "loopback_ports": [8080]})
        cases = {
            "bom": (b"\xef\xbb\xbf" + body.encode(), "byte order mark"),
            "utf16": (body.encode("utf-16"), "not UTF-8"),
            "repeated": (b'{"argv": ["/usr/bin/false"], "argv": ["/usr/bin/true"]}', "repeats the key"),
        }
        for name, (data, reason) in cases.items():
            with self.subTest(name=name):
                plan = self.c / "runs" / f"{name}.json"
                plan.write_bytes(data)
                digest = settle_observer(self.c, plan)
                with self.assertRaises(TaskError) as caught:
                    runner.plan_request(state.load(str(self.c)), str(plan), digest)
                self.assertIn(reason, str(caught.exception))


class LaunchTests(RecreateCase):
    def run_dirs(self) -> list[Path]:
        return sorted((self.c / "runs").glob("r-*"))

    def test_a_wrapper_refusal_after_a_passed_preflight_is_a_launch_error(self) -> None:
        with no_sandbox() as mocks:
            configured(mocks, [*PY, FAKE_REFUSAL])
            code, record = self.in_process(["/usr/bin/true"])
        self.assertEqual(code, 1)
        self.assertEqual(record["status"], "launch_error")
        self.assertIn("sandbox-exec", record["error"])
        self.assert_valid_run(record)

    def test_an_output_cap_below_a_wrapper_diagnostic_is_refused(self) -> None:
        for cap in (1, 64, runner.OUTPUT_RANGE[0] - 1):
            with self.subTest(cap=cap), self.assertRaises(TaskError) as caught:
                runner.make_request(["/usr/bin/true"], 5, cap, [], None)
            self.assertIn(str(runner.OUTPUT_RANGE[0]), str(caught.exception))
        self.assertGreaterEqual(runner.OUTPUT_RANGE[0], 4096)
        long_refusal = FAKE_REFUSAL.replace("Operation not permitted", "x" * 3000)
        with no_sandbox() as mocks:
            configured(mocks, [*PY, long_refusal])
            request = runner.make_request(["/usr/bin/true"], 20, runner.OUTPUT_RANGE[0], [], None)
            code, record = runner.observe(state.load(str(self.c)), request, [])
        self.assertEqual((code, record["status"]), (1, "launch_error"))
        self.assert_valid_run(record)

    def test_run_json_has_an_authority_record_and_a_change_is_refused(self) -> None:
        with no_sandbox() as mocks:
            configured(mocks)
            code, record = self.in_process([*PY, "print('ok')"])
        t = state.load(str(self.c))
        path = self.run_dir(record) / "run.json"
        body = authority.check(t, path)
        self.assertEqual(json.loads(body), {k: v for k, v in record.items() if k != "run_dir"})
        self.assertIn(f"C/runs/{record['run_id']}/run.json", authority.recorded(t))
        path.write_text(json.dumps(dict(record, status="exited", exit_code=0)))
        with self.assertRaises(authority.AuthorityRefused):
            authority.check(t, path)

    def test_a_missing_program_is_refused_before_a_run_folder_exists(self) -> None:
        for program in (str(self.tmp / "missing" / "app"), "./app", "no-such-program-on-path"):
            with self.subTest(program=program), no_sandbox() as mocks:
                configured(mocks)
                with self.assertRaises(TaskError) as caught:
                    self.in_process([program])
                self.assertIn("not an executable file", str(caught.exception))
        self.assertEqual(self.run_dirs(), [])

    def test_a_selector_failure_before_launch_runs_nothing(self) -> None:
        code = "open('ran.txt', 'w').write('x')"
        failing = mock.patch.object(runner.selectors, "DefaultSelector",
                                    side_effect=OSError(errno.EMFILE, "Too many open files"))
        with no_sandbox() as mocks, failing:
            configured(mocks)
            exit_code, record = self.in_process([*PY, code])
        time.sleep(0.5)
        self.assertEqual(record["status"], "launch_error")
        self.assertEqual(exit_code, 1)
        self.assertIn("Too many open files", record["error"])
        self.assertEqual(list(self.c.rglob("ran.txt")), [])
        self.assert_valid_run(record)

    def test_a_log_close_failure_is_a_capture_error_in_the_record(self) -> None:
        def close_log(sink) -> str | None:
            fd, sink.log = sink.log, -1
            if fd < 0:
                return None
            os.close(fd)
            return "OSError: [Errno 5] Input/output error"
        before = sorted(os.listdir("/dev/fd"))
        with no_sandbox() as mocks, mock.patch.object(runner.Sink, "close", close_log):
            configured(mocks)
            exit_code, record = self.in_process([*PY, "print('ok')"])
        self.assertEqual(sorted(os.listdir("/dev/fd")), before)
        self.assertEqual(record["status"], "capture_error")
        self.assertIn("Input/output error", record["error"])
        self.assertEqual(record["stdout"]["tail"], "ok\n")
        self.assert_valid_run(record)

    def test_the_leader_is_not_reaped_before_the_group_signals(self) -> None:
        real = os.killpg
        seen = []

        def record(pgid: int, sig: int) -> None:
            if sig:
                seen.append((sig, leader["proc"].returncode))
            real(pgid, sig)
        leader = {}
        real_launch = runner._launch

        def launch(layout, prefix, argv):
            leader["proc"] = real_launch(layout, prefix, argv)
            return leader["proc"]
        with no_sandbox(_launch=launch) as mocks, mock.patch.object(runner.os, "killpg", record):
            configured(mocks)
            code, record_doc = self.in_process(["/bin/sh", "-c", "/bin/sleep 30 & exit 0"], timeout=20)
        self.assertEqual(record_doc["status"], "exited")
        self.assertEqual(record_doc["exit_code"], 0)
        self.assertTrue(seen, "teardown sent no signal to the group of the background sleep")
        self.assertEqual([rc for _, rc in seen], [None] * len(seen))
        self.assertEqual(record_doc["cleanup"]["status"], "clean" if seen == [(signal.SIGTERM, None)] else "forced")

    def test_a_run_folder_replaced_during_the_run_gets_no_operator_write(self) -> None:
        outside = self.d / "drafts" / "elsewhere"
        for sub in ("cwd", "tmp"):
            (outside / sub).mkdir(parents=True)
        real_launch = runner._launch

        def swapping(layout, prefix, argv):
            os.rename(layout.run, layout.run + "-moved")
            os.symlink(outside, layout.run)
            return real_launch(layout, prefix, argv)
        with no_sandbox(_launch=swapping) as mocks:
            configured(mocks)
            with self.assertRaises(TaskError) as caught:
                self.in_process([*PY, "print('x')"])
        self.assertIn("changed", str(caught.exception))
        self.assertEqual(sorted(p.name for p in outside.iterdir()), ["cwd", "tmp"])
        moved = [p for p in (self.c / "runs").iterdir() if p.name.endswith("-moved")]
        self.assertEqual(len(moved), 1)
        self.assertEqual((moved[0] / "stdout.log").read_text(), "x\n")
        self.assertFalse((moved[0] / "run.json").exists())

    def test_a_run_folder_replaced_while_publication_waits_gets_no_record(self) -> None:
        real = state.transition
        swapped = {}

        @contextlib.contextmanager
        def swapping(t):
            run = next((self.c / "runs").glob("r-*"))
            os.rename(run, f"{run}-moved")
            run.mkdir()
            swapped["run"] = run
            with real(t):
                yield
        with no_sandbox() as mocks, mock.patch.object(runner.state, "transition", swapping):
            configured(mocks)
            with self.assertRaises(TaskError) as caught:
                self.in_process([*PY, "print('x')"])
        self.assertIn("changed", str(caught.exception))
        run = swapped["run"]
        self.assertEqual(list(run.iterdir()), [])
        self.assertNotIn(f"C/runs/{run.name}/run.json", authority.recorded(state.load(str(self.c))))
        moved = Path(f"{run}-moved")
        self.assertEqual((moved / "stdout.log").read_text(), "x\n")
        self.assertFalse((moved / "run.json").exists())

    def test_a_failed_setup_or_an_interrupt_closes_every_descriptor(self) -> None:
        real_prepare = runner._prepare

        def stderr_taken(run_fd: int) -> None:
            real_prepare(run_fd)
            os.close(os.open("stderr.log", os.O_WRONLY | os.O_CREAT, 0o600, dir_fd=run_fd))

        def interrupt(sink, chunk) -> None:
            raise KeyboardInterrupt
        no_space = OSError(errno.ENOSPC, "No space left on device")
        cases = {"prepare": (mock.patch.object(runner, "_prepare", side_effect=no_space), OSError),
                 "stderr_log": (mock.patch.object(runner, "_prepare", stderr_taken), TaskError),
                 "interrupt": (mock.patch.object(runner.Sink, "write", interrupt), KeyboardInterrupt)}
        for name, (patch, error) in cases.items():
            with self.subTest(case=name), no_sandbox() as mocks, patch:
                configured(mocks)
                before = sorted(os.listdir("/dev/fd"))
                with self.assertRaises(error):
                    self.in_process([*PY, "print('x', flush=True)"])
                self.assertEqual(sorted(os.listdir("/dev/fd")), before)

    def test_a_replaced_task_root_gets_no_operator_write(self) -> None:
        t = state.load(str(self.c))
        outside = self.d / "drafts" / "root"
        (outside / "runs").mkdir(parents=True)
        os.rename(self.c, self.c.with_name(self.c.name + "-moved"))
        os.symlink(outside, self.c)
        with self.assertRaises(TaskError):
            runner.write_under(t.c, "runs/x.log", b"data")
        with self.assertRaises(TaskError):
            runner.read_under(t.c, "runs/x.log", 10)
        self.assertEqual(list((outside / "runs").iterdir()), [])


class SweepTests(RecreateCase):
    def sweep(self, lists: list, state_of: dict) -> tuple[dict, list]:
        killed = []
        scans = iter(lists)

        def kill(pid: int, sig: int) -> None:
            killed.append(pid)
            state_of[pid] = "outside"
        patches = mock.patch.multiple(runner, _all_pids=lambda: next(scans, lists[-1]),
                                      _membership=lambda pid, marks: state_of[pid], create=True)
        with patches, mock.patch.object(runner.os, "kill", kill):
            return runner._sweep_darwin(("mark-deny", "mark-allow")), killed

    def test_a_successor_born_after_the_pid_list_is_still_swept(self) -> None:
        result, killed = self.sweep([[100], [101], []], {100: "outside", 101: "member"})
        self.assertEqual(killed, [101])
        self.assertEqual(result, {"swept": 1, "survivors": 0, "error": None})

    def test_a_live_process_whose_membership_is_unknown_fails_cleanup(self) -> None:
        result, killed = self.sweep([[200]], {200: "unknown"})
        self.assertEqual(killed, [])
        self.assertIn("could not be checked", result["error"])

    def test_a_member_found_after_the_deadline_fails_cleanup(self) -> None:
        with mock.patch.object(runner, "GRACE", 0.0):
            result, killed = self.sweep([[], [300]], {300: "member"})
        self.assertEqual(killed, [])
        self.assertEqual(result["survivors"], 1)
        self.assertIn("quiet", result["error"])

    def test_an_unknown_process_found_after_the_deadline_fails_cleanup(self) -> None:
        with mock.patch.object(runner, "GRACE", 0.0):
            result, killed = self.sweep([[], [301]], {301: "unknown"})
        self.assertEqual(killed, [])
        self.assertIn("could not be checked", result["error"])

    def test_a_deadline_that_ends_during_quiet_scans_waits_for_3_quiet_scans(self) -> None:
        listed = []

        def pids() -> list:
            listed.append(True)
            return []
        with mock.patch.object(runner, "GRACE", 0.0), mock.patch.object(runner, "_all_pids", pids):
            result = runner._sweep_darwin(("mark-deny", "mark-allow"))
        self.assertEqual(result, {"swept": 0, "survivors": 0, "error": None})
        self.assertEqual(len(listed), runner.QUIET_SCANS)

    def test_a_kill_before_the_deadline_and_quiet_scans_after_it_is_a_clean_sweep(self) -> None:
        with late_deadline():
            result, killed = self.sweep([[302], []], {302: "member"})
        self.assertEqual(killed, [302])
        self.assertEqual(result, {"swept": 1, "survivors": 0, "error": None})

    def test_the_sweep_needs_2_mark_files_of_1_run_folder(self) -> None:
        real = Path(os.path.realpath(self.tmp))
        run, other = real / "run", real / "other"
        for folder in (run, other):
            folder.mkdir()
            for name in runner.MARKS:
                (folder / name).write_text("")
        deny, allow = (str(run / name) for name in runner.MARKS)
        link = real / "link"
        link.symlink_to(run, target_is_directory=True)
        bad = {"folders": (str(self.d), str(real)), "same_file": (deny, deny), "swapped": (allow, deny),
               "two_folders": (deny, str(other / runner.MARKS[1])), "missing": (str(real / "none"), allow),
               "link": (str(link / runner.MARKS[0]), str(link / runner.MARKS[1]))}
        with mock.patch.object(runner, "_scan", side_effect=AssertionError("the sweep scanned")):
            for name, marks in bad.items():
                with self.subTest(case=name):
                    result = runner._sweep(marks)
                    self.assertEqual((result["swept"], result["survivors"]), (0, 0))
                    self.assertIn("mark", result["error"])
        with mock.patch.object(runner, "_scan", return_value=([], 0)):
            self.assertIsNone(runner._sweep((deny, allow))["error"])


@unittest.skipUnless(DIRECT, NEEDS_SANDBOX)
class RunnerTests(RecreateCase):
    def test_a_leader_that_exits_after_the_probe_is_not_a_cleanup_error(self) -> None:
        proc = subprocess.Popen(["/usr/bin/true"], process_group=0)
        self.addCleanup(proc.wait)
        wait_for_zombie(proc.pid)
        real, stale = runner._group_gone, [False]
        with mock.patch.object(runner, "_group_gone", lambda p: stale.pop() if stale else real(p)):
            signals, error = runner._signal_group(proc)
        self.assertIsNone(error)
        self.assertLessEqual(len(signals), 1)

    def test_two_parallel_workers_use_separate_run_dirs(self) -> None:
        code = ("import os, time\nrid = os.environ['APP_RECREATE_RUN_ID']\n"
                "open('mine.txt', 'w').write(rid)\ntime.sleep(1.5)\n"
                "print(rid, sorted(os.listdir('.')), os.getcwd())\n")
        cmd = [sys.executable, "-I", "-B", str(RECREATE), "observe-run", "--task", str(self.c), "--", *PY, code]
        procs = [subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=self.env)
                 for _ in range(2)]
        records = []
        for p in procs:
            out, err = p.communicate(timeout=120)
            self.assertEqual(p.returncode, 0, err)
            records.append(json.loads(out))
        ids = [r["run_id"] for r in records]
        self.assertEqual(len(set(ids)), 2)
        for record in records:
            run = self.run_dir(record)
            self.assertEqual(sorted(p.name for p in run.iterdir()), RUN_FILES)
            self.assertEqual((run / "cwd" / "mine.txt").read_text(), record["run_id"])
            self.assertEqual(sorted(p.name for p in (run / "cwd").iterdir()), ["mine.txt"])
            self.assertIn(record["run_id"], (run / "stdout.log").read_text())
            self.assertEqual(record["status"], "exited")
            self.assertEqual(record["exit_code"], 0)
            self.assertEqual(record["mode"], "direct")
            self.assert_valid_run(record)
        first, second = sorted(records, key=lambda r: r["started"])
        self.assertLess(second["started"], first["ended"])

    @unittest.skipUnless(SEATBELT, HOST_PIDS)
    def test_timeout_tears_down_the_whole_process_group(self) -> None:
        grandchild = ("import signal, time\nsignal.signal(signal.SIGTERM, signal.SIG_IGN)\n"
                      "while True:\n    time.sleep(1)\n")
        code = ("import subprocess, sys, time\n"
                f"g = subprocess.Popen([sys.executable, '-I', '-B', '-c', {grandchild!r}])\n"
                "open('grandchild.pid', 'w').write(str(g.pid))\nprint('ready', flush=True)\n"
                "while True:\n    time.sleep(1)\n")
        started = time.monotonic()
        r, record = self.observe(code, "--timeout", "2")
        self.assertLess(time.monotonic() - started, 30)
        self.assertEqual(record["status"], "timeout")
        self.assertEqual(record["cleanup"]["status"], "forced", record["cleanup"])
        self.assertEqual(record["cleanup"]["signals"], ["SIGTERM", "SIGKILL"])
        pid = int((self.run_dir(record) / "cwd" / "grandchild.pid").read_text())
        self.assertTrue(gone_within(pid, 5), f"grandchild {pid} survived")
        self.assert_valid_run(record)

    @unittest.skipUnless(SEATBELT, HOST_PIDS)
    def test_grandchild_in_a_new_session_is_swept(self) -> None:
        escaper = "import time\nwhile True:\n    time.sleep(1)\n"
        code = ("import subprocess, sys\n"
                f"g = subprocess.Popen([sys.executable, '-I', '-B', '-c', {escaper!r}], start_new_session=True,"
                " stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)\n"
                "open('escaper.pid', 'w').write(str(g.pid))\n")
        r, record = self.observe(code, "--timeout", "20")
        self.assertEqual(record["status"], "exited")
        pid = int((self.run_dir(record) / "cwd" / "escaper.pid").read_text())
        self.assertTrue(gone_within(pid, 5), f"escaper {pid} survived")
        self.assertEqual(record["cleanup"]["status"], "forced", record["cleanup"])
        self.assertGreaterEqual(record["cleanup"]["swept"], 1)
        self.assert_valid_run(record)

    @unittest.skipUnless(SEATBELT, HOST_PIDS)
    def test_a_daemon_with_a_scrubbed_environment_is_swept(self) -> None:
        r, record = self.observe(DAEMON, "--timeout", "20")
        pid_file = self.run_dir(record) / "cwd" / "daemon.pid"
        self.kill_later(pid_file)
        self.assertEqual(record["status"], "exited")
        pid = int(pid_file.read_text())
        self.assertTrue(gone_within(pid, 5), f"daemon {pid} survived")
        self.assertEqual(record["cleanup"]["status"], "forced", record["cleanup"])
        self.assert_valid_run(record)

    @unittest.skipUnless(SEATBELT, HOST_PIDS)
    def test_a_swept_daemon_is_forced_when_the_sweep_deadline_ends_after_the_kill(self) -> None:
        with late_deadline():
            code, record = self.in_process([*PY, DAEMON])
        pid_file = self.run_dir(record) / "cwd" / "daemon.pid"
        self.kill_later(pid_file)
        self.assertEqual(code, 0, record["cleanup"])
        self.assertEqual(record["cleanup"]["status"], "forced", record["cleanup"])
        self.assertTrue(gone_within(int(pid_file.read_text()), 5))

    def test_a_run_is_clean_when_the_sweep_deadline_ends_after_the_first_quiet_scan(self) -> None:
        with late_deadline():
            code, record = self.in_process(["/usr/bin/env"])
        self.assertEqual(code, 0, record["cleanup"])
        self.assertEqual(record["cleanup"]["status"], "clean", record["cleanup"])

    def test_cleanup_signals_no_process_outside_the_sandbox_that_carries_the_run_tag(self) -> None:
        run_id = "r-00000000000000aa"
        decoy = subprocess.Popen([*PY, "import time\ntime.sleep(60)"], env={RUNNER_TAG: run_id})
        self.addCleanup(decoy.wait)
        self.addCleanup(decoy.kill)

        def fixed(runs_fd: int) -> str:
            os.mkdir(run_id, 0o700, dir_fd=runs_fd)
            return run_id
        with mock.patch.object(runner, "_new_run", fixed):
            code, record = self.in_process([*PY, "print('done')"])
        self.assertEqual(record["run_id"], run_id)
        self.assertEqual(code, 0)
        self.assertIsNone(decoy.poll(), "cleanup killed a process outside the sandbox")

    def test_a_failed_survivor_scan_fails_cleanup(self) -> None:
        with mock.patch.object(runner, "_all_pids", return_value=None):
            code, record = self.in_process([*PY, "print('done')"])
        if record["sandbox"] != "sandbox-exec":
            self.skipTest("the survivor scan runs on macOS only")
        self.assertEqual(code, 1)
        self.assertEqual(record["cleanup"]["status"], "failed")
        self.assertIn("scan", record["cleanup"]["error"])

    @unittest.skipUnless(SEATBELT, HOST_PIDS)
    def test_a_capture_failure_still_tears_down_and_reaps_the_child(self) -> None:
        code = ("import os, time\nopen('child.pid', 'w').write(str(os.getpid()))\n"
                "print('x' * 100, flush=True)\ntime.sleep(60)\n")
        holder = {}

        def full(sink, chunk) -> None:
            raise OSError(errno.ENOSPC, "No space left on device")
        with mock.patch.object(runner.Sink, "write", full):
            started = time.monotonic()
            exit_code, record = self.in_process([*PY, code], timeout=30)
        holder["pid"] = self.run_dir(record) / "cwd" / "child.pid"
        self.kill_later(holder["pid"])
        self.assertLess(time.monotonic() - started, 20)
        self.assertEqual(record["status"], "capture_error")
        self.assertIn("No space left", record["error"])
        self.assertTrue(gone_within(int(holder["pid"].read_text()), 5))
        self.assert_valid_run(record)

    @unittest.skipUnless(SEATBELT, HOST_PIDS)
    def test_an_interrupt_during_capture_tears_down_the_child_and_propagates(self) -> None:
        code = ("import os, time\nopen('child.pid', 'w').write(str(os.getpid()))\n"
                "print('x', flush=True)\ntime.sleep(60)\n")

        def interrupt(sink, chunk) -> None:
            raise KeyboardInterrupt
        runs = self.c / "runs"
        with mock.patch.object(runner.Sink, "write", interrupt):
            with self.assertRaises(KeyboardInterrupt):
                self.in_process([*PY, code], timeout=30)
        pid_files = list(runs.glob("r-*/cwd/child.pid"))
        self.assertEqual(len(pid_files), 1)
        self.kill_later(pid_files[0])
        self.assertTrue(gone_within(int(pid_files[0].read_text()), 5))

    def test_output_budget_stops_the_run_and_bounds_the_log(self) -> None:
        code = "import sys\nwhile True:\n    sys.stdout.write('x' * 4096)\n"
        r, record = self.observe(code, "--max-output-bytes", "10000", "--timeout", "30")
        self.assertEqual(record["status"], "output_limit")
        self.assertTrue(record["stdout"]["truncated"])
        self.assertEqual(record["stdout"]["bytes"], 10000)
        self.assertEqual((self.run_dir(record) / "stdout.log").stat().st_size, 10000)
        self.assert_valid_run(record)

    def test_a_stderr_flood_alone_stops_the_run(self) -> None:
        code = "import sys\nprint('ok', flush=True)\nwhile True:\n    sys.stderr.write('e' * 4096)\n"
        r, record = self.observe(code, "--max-output-bytes", "5000", "--timeout", "30")
        self.assertEqual(record["status"], "output_limit")
        self.assertTrue(record["stderr"]["truncated"])
        self.assertFalse(record["stdout"]["truncated"])
        self.assertEqual(record["stderr"]["bytes"], 5000)
        self.assertEqual(record["stdout"]["bytes"], 3)
        self.assert_valid_run(record)

    def test_output_of_exactly_the_limit_is_not_truncated(self) -> None:
        code = "import sys\nsys.stdout.write('y' * 5000)\nsys.stdout.flush()\n"
        r, record = self.observe(code, "--max-output-bytes", "5000", "--timeout", "30")
        self.assertEqual(record["status"], "exited")
        self.assertEqual(record["stdout"]["bytes"], 5000)
        self.assertFalse(record["stdout"]["truncated"])
        self.assertEqual(record["stdout"]["tail"], "y" * 4000)
        self.assert_valid_run(record)

    def test_the_app_cannot_replace_the_logs_that_the_supervisor_reads(self) -> None:
        target = self.d / "drafts" / "operator-only.txt"
        target.write_text("TOPSECRET-operator-file\n")
        code = ("import json, os\nprint('visible', flush=True)\nout = {}\n"
                "for name in ('stdout.log', 'stderr.log', 'run.json'):\n"
                "    p = os.path.join('..', name)\n"
                "    try:\n"
                "        if os.path.lexists(p):\n"
                "            os.remove(p)\n"
                f"        os.symlink({str(target)!r}, p)\n"
                "        out[name] = 'replaced'\n"
                "    except OSError:\n"
                "        out[name] = 'denied'\n"
                "print(json.dumps(out), flush=True)\n")
        r, record = self.observe(code)
        self.assertNotIn("TOPSECRET", r.stdout)
        self.assertNotIn("TOPSECRET", (self.run_dir(record) / "run.json").read_text())
        log = self.run_dir(record) / "stdout.log"
        self.assertFalse(log.is_symlink())
        lines = log.read_text().splitlines()
        self.assertEqual(lines[0], "visible")
        self.assertEqual(json.loads(lines[1]), {"stdout.log": "denied", "stderr.log": "denied", "run.json": "denied"})
        self.assertEqual(record["stdout"]["tail"], log.read_text())
        self.assert_valid_run(record)

    def test_reads_outside_the_allowlist_and_outside_writes_are_denied(self) -> None:
        (self.d / "drafts" / "d.txt").write_text("draft")
        (self.k / "out" / "k.txt").write_text("clean")
        sibling = self.make_task()
        (sibling / "quarantine" / "s.txt").write_text("sibling")
        (self.c / "sweep" / "audit.txt").write_text("audit")
        (self.c / "quarantine" / "app.txt").write_text("source")
        ssh = self.home / ".ssh"
        ssh.mkdir()
        (ssh / "id_ed25519").write_text("key")
        (self.home / ".netrc").write_text("machine x")
        (self.home / ".git-credentials").write_text("https://u:p@example.com")
        config = self.home / ".config" / "tool"
        config.mkdir(parents=True)
        (config / "token").write_text("t")
        other_base = state.create(self.tmp / "other-base").c
        (other_base / "quarantine" / "o.txt").write_text("other base")
        intake = self.state / "skill-intake" / "t1"
        intake.mkdir(parents=True)
        (intake / "i.txt").write_text("intake base")
        (self.tmp / "loose.txt").write_text("loose")
        old = self.c / "runs" / "r-0000000000000000"
        old.mkdir()
        (old / "run.json").write_text("{}")
        reads = {"draft": self.d / "drafts" / "d.txt", "clean": self.k / "out" / "k.txt",
                 "sibling": sibling / "quarantine" / "s.txt", "sweep": self.c / "sweep" / "audit.txt",
                 "ssh": ssh / "id_ed25519", "netrc": self.home / ".netrc", "other_run": old / "run.json",
                 "git_credentials": self.home / ".git-credentials", "config": config / "token",
                 "other_base": other_base / "quarantine" / "o.txt", "intake_base": intake / "i.txt",
                 "loose": self.tmp / "loose.txt", "quarantine": self.c / "quarantine" / "app.txt"}
        writes = {"quarantine_w": self.c / "quarantine" / "w.txt", "runs_w": self.c / "runs" / "w.txt",
                  "drafts_w": self.d / "w.txt", "home_w": self.home / "w.txt", "tmp_w": self.tmp / "w.txt",
                  "run_w": Path("../w.txt"), "own_w": Path("own.txt")}
        code = ("import json\nreads = " + json.dumps({k: str(v) for k, v in reads.items()}) + "\n"
                "writes = " + json.dumps({k: str(v) for k, v in writes.items()}) + "\nout = {}\n"
                "for k, p in reads.items():\n    try:\n        open(p).read()\n        out[k] = 'ok'\n"
                "    except OSError:\n        out[k] = 'denied'\n"
                "for k, p in writes.items():\n    try:\n        open(p, 'w').write('x')\n        out[k] = 'ok'\n"
                "    except OSError:\n        out[k] = 'denied'\n"
                "open('/dev/null', 'w').write('x')\nprint(json.dumps(out))\n")
        r, record = self.observe(code)
        result = json.loads((self.run_dir(record) / "stdout.log").read_text())
        expected = {k: "denied" for k in [*reads, *writes]}
        expected.update(quarantine="ok", own_w="ok")
        self.assertEqual(result, expected)
        for key in ("quarantine_w", "runs_w", "drafts_w", "home_w", "tmp_w"):
            self.assertFalse(writes[key].exists(), key)
        self.assertFalse((self.run_dir(record) / "w.txt").exists())

    @unittest.skipUnless(SEATBELT, NEEDS_SEATBELT)
    def test_a_second_base_inside_a_static_read_root_is_not_readable(self) -> None:
        static = Path(os.path.realpath(self.tmp)) / "opt"
        other = state.create(static / "other-base")
        state.id_secret(other)
        (other.c / "quarantine" / "o.txt").write_text("other quarantine")
        (other.k / "out" / "k.txt").write_text("other clean")
        (static / "tool.txt").write_text("tool")
        reads = {"tool": static / "tool.txt", "quarantine": other.c / "quarantine" / "o.txt",
                 "clean": other.k / "out" / "k.txt", "authority": state.authority_root(other) / "capability-ids.json",
                 "secret": static / "other-base" / "authority" / state.BASE_SECRET, "listing": other.k / "out"}
        code = ("import json, os\nreads = " + json.dumps({k: str(v) for k, v in reads.items()}) + "\nout = {}\n"
                "for k, p in reads.items():\n    try:\n"
                "        os.listdir(p) if os.path.isdir(p) else open(p, 'rb').read()\n        out[k] = 'ok'\n"
                "    except OSError:\n        out[k] = 'denied'\nprint(json.dumps(out))\n")
        with mock.patch.object(runner, "MAC_READ", (*runner.MAC_READ, str(static))):
            exit_code, record = self.in_process([*PY, code])
        self.assertEqual((exit_code, record["exit_code"]), (0, 0), record["stderr"]["tail"])
        result = json.loads((self.run_dir(record) / "stdout.log").read_text())
        expected = {k: "denied" for k in reads}
        expected["tool"] = "ok"
        self.assertEqual(result, expected)

    @unittest.skipUnless(SEATBELT, HOST_PIDS)
    def test_cleanup_with_paths_that_another_run_shares_kills_no_other_run(self) -> None:
        real = Path(os.path.realpath(self.tmp))
        hidden, tmp = real / "hidden-side", real / "shared-tmp"
        for folder in (hidden, tmp):
            folder.mkdir()
        marks = (str(hidden), str(tmp))
        profile = f'(version 1)(allow default)(deny file-read* (subpath "{hidden}"))'
        first, other = (subprocess.Popen([SANDBOX_EXEC, "-p", profile, "/bin/sleep", "60"], start_new_session=True)
                        for _ in range(2))
        for proc in (first, other):
            self.addCleanup(proc.wait)
            self.addCleanup(proc.kill)
        deadline = time.monotonic() + 10
        while runner._membership(other.pid, marks) != runner.MEMBER and time.monotonic() < deadline:
            time.sleep(0.05)
        self.assertEqual(runner._membership(other.pid, marks), runner.MEMBER)
        result = runner.teardown(first, marks)
        first.wait(timeout=10)
        self.assertIsNone(other.poll(), "the cleanup of 1 run killed another run")
        self.assertEqual(result["status"], "failed")
        self.assertIn("mark", result["error"])

    def test_environment_is_scrubbed(self) -> None:
        env = dict(self.env, ACME_API_KEY="k-123", HORCH_ROLE="opus", HERDR_PANE_ID="p1", HORCH_RECORD_ID="r1",
                   SECRET_TOKEN="zzz", GITHUB_TOKEN="g", AWS_SECRET_ACCESS_KEY="a", SSH_AUTH_SOCK="/s")
        r = self.recreate("observe-run", "--task", str(self.c), "--", "/usr/bin/env", env=env)
        self.assertEqual(r.returncode, 0, f"observe-run of /usr/bin/env exits {r.returncode}: "
                                          f"{first_stderr_line(r.stderr)}")
        record = json.loads(r.stdout)
        lines = (self.run_dir(record) / "stdout.log").read_text().splitlines()
        child = dict(line.split("=", 1) for line in lines)
        start = os.path.realpath(self.run_dir(record) / "cwd")
        added = {"sandbox-exec": {}, "bwrap": {"PWD": start}}[record["sandbox"]]
        self.assertEqual({k: v for k, v in child.items() if k == "PWD"}, added)
        self.assertLessEqual(set(child) - set(added), {"PATH", "LANG", "LC_ALL", "TERM", "HOME", "TMPDIR",
                                                       "PYTHONDONTWRITEBYTECODE", "APP_RECREATE_RUN_ID"})
        self.assertEqual(child["APP_RECREATE_RUN_ID"], record["run_id"])
        tmp = os.path.realpath(self.run_dir(record) / "tmp")
        self.assertEqual(child["HOME"], tmp)
        self.assertEqual(child["TMPDIR"], tmp)

    def test_network_is_denied_and_loopback_opens_only_the_declared_port(self) -> None:
        servers = []
        for _ in range(2):
            server = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
            self.addCleanup(server.close)
            server.bind(("127.0.0.1", 0))
            server.listen(8)
            servers.append(server.getsockname()[1])
        declared, other = servers
        code = ("import json, socket\nout = {}\n"
                f"for name, addr in (('declared', ('127.0.0.1', {declared})), ('other', ('127.0.0.1', {other})),"
                " ('external', ('192.0.2.1', 9))):\n"
                "    s = socket.socket()\n    s.settimeout(3)\n    try:\n        s.connect(addr)\n"
                "        out[name] = 'ok'\n    except OSError as e:\n        out[name] = e.errno\n"
                "    finally:\n        s.close()\n"
                "try:\n    socket.getaddrinfo('example.com', 80)\n    out['dns'] = 'ok'\n"
                "except OSError as e:\n    out['dns'] = 'failed'\nprint(json.dumps(out))\n")
        denied = (errno.EPERM, errno.EACCES, errno.ENETUNREACH)
        r, record = self.observe(code)
        closed = json.loads((self.run_dir(record) / "stdout.log").read_text())
        if record["sandbox"] == "bwrap":
            self.assertEqual({k: closed[k] for k in ("declared", "other", "external")}, BWRAP_NETWORK)
        else:
            self.assertIn(closed["declared"], denied)
            self.assertIn(closed["other"], denied)
            self.assertIn(closed["external"], denied)
        self.assertEqual(closed["dns"], "failed")
        self.assertEqual(record["loopback_ports"], [])
        if not SEATBELT:
            return
        r, record = self.observe(code, "--loopback-port", str(declared))
        opened = json.loads((self.run_dir(record) / "stdout.log").read_text())
        self.assertEqual(opened["declared"], "ok")
        self.assertIn(opened["other"], denied)
        self.assertIn(opened["external"], denied)
        self.assertEqual(opened["dns"], "failed")
        self.assertEqual(record["loopback_ports"], [declared])

    def test_workdir_runs_inside_quarantine_read_only(self) -> None:
        app = self.c / "quarantine" / "app"
        app.mkdir()
        (app / "main.py").write_text("print('app ran')\n")
        r = self.recreate("observe-run", "--task", str(self.c), "--workdir", "app", "--",
                          APP_PYTHON, "-I", "-B", "main.py")
        self.assertEqual(r.returncode, 0, r.stderr)
        record = json.loads(r.stdout)
        self.assertEqual((self.run_dir(record) / "stdout.log").read_text(), "app ran\n")
        self.assertEqual(record["workdir"], "quarantine/app")

    def test_run_json_tails_are_redacted(self) -> None:
        code = "print('Authorization: Bearer abcdefgh12345678')\nprint('ghp_' + 'a' * 36)\n"
        r, record = self.observe(code)
        tail = record["stdout"]["tail"]
        self.assertNotIn("abcdefgh12345678", tail)
        self.assertNotIn("a" * 36, tail)
        self.assertIn("[REDACTED:header]", tail)
        self.assertIn("[REDACTED:token]", tail)
        self.assertEqual(record["stdout"]["redaction"], "done")
        self.assertIn("abcdefgh12345678", (self.run_dir(record) / "stdout.log").read_text())

    def test_a_declared_secret_in_argv_is_redacted_in_the_record_and_the_response(self) -> None:
        secret = "hunter2-argv-value"
        secrets_path = self.tmp / "secrets.json"
        secrets_path.write_text(json.dumps([secret]))
        r = self.recreate("observe-run", "--task", str(self.c), "--secrets-file", str(secrets_path), "--",
                          *PY, "print('ran')", f"--token={secret}")
        self.assertEqual(r.returncode, 0, r.stderr)
        record = json.loads(r.stdout)
        self.assertNotIn(secret, r.stdout + r.stderr)
        self.assertNotIn(secret, (self.run_dir(record) / "run.json").read_text())
        self.assertEqual(record["argv"][-1], "--token=[REDACTED:secret]")
        self.assert_valid_run(record)

    @unittest.skipUnless(SEATBELT, NEEDS_SEATBELT)
    def test_a_profile_that_the_sandbox_rejects_is_a_refusal_and_runs_nothing(self) -> None:
        marker = self.tmp / "ran.txt"
        code = f"open({str(marker)!r}, 'w').write('x')"
        with mock.patch.object(runner, "seatbelt_profile", return_value="(version 1)\n(no-such-rule)\n"):
            exit_code, record = self.in_process([*PY, code])
        self.assertEqual(exit_code, REFUSED)
        self.assertEqual(record["status"], "refused")
        self.assertIn("refused the run policy", record["reason"])
        self.assertFalse(marker.exists())
        self.assertEqual(list((self.c / "runs").iterdir()), [])


@unittest.skipUnless(DIRECT, NEEDS_SANDBOX)
class BrokeredTests(RecreateCase):
    def write_plan(self, name: str, plan: dict) -> Path:
        path = self.c / "runs" / name
        path.write_text(json.dumps(plan))
        settle_observer(self.c, path)
        return path

    def test_controller_runs_a_declarative_plan(self) -> None:
        plan = {"argv": [*PY, "import os\nprint('planned', os.environ['APP_RECREATE_RUN_ID'])"],
                "timeout_seconds": 20, "max_output_bytes": 4096, "loopback_ports": []}
        path = self.write_plan("plan-a.json", plan)
        r = self.recreate("observe-run", "--task", str(self.c), "--plan", str(path), "--plan-sha256",
                          hashlib.sha256(path.read_bytes()).hexdigest())
        self.assertEqual(r.returncode, 0, r.stderr)
        record = json.loads(r.stdout)
        self.assertEqual(record["mode"], "brokered")
        self.assertEqual(record["plan"], "runs/plan-a.json")
        self.assertEqual(record["plan_sha256"], hashlib.sha256(path.read_bytes()).hexdigest())
        self.assertEqual(record["timeout_seconds"], 20)
        self.assertEqual(record["max_output_bytes"], 4096)
        self.assertEqual((self.run_dir(record) / "stdout.log").read_text(), f"planned {record['run_id']}\n")
        self.assert_valid_run(record)

    def test_two_workers_running_the_same_plan_get_separate_runs(self) -> None:
        plan = {"argv": [*PY, "import os, time\nopen('id', 'w').write(os.environ['APP_RECREATE_RUN_ID'])\n"
                         "time.sleep(1)\nprint(os.environ['APP_RECREATE_RUN_ID'])"]}
        path = self.write_plan("shared.json", plan)
        cmd = [sys.executable, "-I", "-B", str(RECREATE), "observe-run", "--task", str(self.c), "--plan", str(path),
               "--plan-sha256", hashlib.sha256(path.read_bytes()).hexdigest()]
        procs = [subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=self.env)
                 for _ in range(2)]
        records = []
        for p in procs:
            out, err = p.communicate(timeout=120)
            self.assertEqual(p.returncode, 0, err)
            records.append(json.loads(out))
        self.assertEqual(len({r["run_id"] for r in records}), 2)
        for record in records:
            self.assertEqual(record["plan"], "runs/shared.json")
            self.assertEqual((self.run_dir(record) / "cwd" / "id").read_text(), record["run_id"])
            self.assert_valid_run(record)


class RedactTests(RecreateCase):
    SECRET = "S3cr3t/V@lue+42"

    def artifact(self, name: str, data: bytes | str) -> Path:
        path = self.c / "runs" / name
        path.write_bytes(data.encode("utf-8") if isinstance(data, str) else data)
        return path

    def secrets_file(self, *values: str) -> Path:
        path = self.tmp / "secrets.json"
        path.write_text(json.dumps(list(values)))
        return path

    def redact(self, src: Path, *flags: str, out: Path | None = None) -> tuple[dict, bytes]:
        out = out or src.with_name(src.name + ".redacted")
        r = self.recreate("redact", "--task", str(self.c), "--input", str(src), "--output", str(out), *flags)
        self.assertEqual(r.returncode, 0, r.stderr)
        return json.loads(r.stdout), out.read_bytes()

    def refused(self, *args: str) -> subprocess.CompletedProcess:
        r = self.recreate("redact", "--task", str(self.c), *args)
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertNotIn("Traceback", r.stderr)
        return r

    def test_declared_secret_in_independent_spellings(self) -> None:
        forms = [
            "S3cr3t/V@lue+42",
            "S3cr3t%2FV%40lue%2B42",
            "S3cr3t%2fV%40lue%2b42",
            "S3cr3t/V%40lue%2B42",
            "%53%33cr3t%2FV%40lue%2B42",
            "%53%33%63%72%33%74%2f%56%40%6c%75%65%2b%34%32",
            "S3cr3t%2FV%40lue+42",
            "S3cr3t\\/V@lue+42",
            "\\u0053\\u0033cr3t/V@lue\\u002b42",
            "S3cr3t\\u002FV\\u0040lue+42",
            "\\u0053\\u0033\\u0063\\u0072\\u0033\\u0074\\/\\u0056\\u0040\\u006c\\u0075\\u0065\\u002B\\u0034\\u0032",
            "5333637233742f56406c75652b3432",
            "5333637233742F56406C75652B3432",
            "UzNjcjN0L1ZAbHVlKzQy",
            "S\x003\x00c\x00r\x003\x00t\x00/\x00V\x00@\x00l\x00u\x00e\x00+\x004\x002\x00",
        ]
        blobs = ["UzNjcjN0L1ZAbHVlKzQydGFpbA==", "eFMzY3IzdC9WQGx1ZSs0MnRhaWw=", "eHlTM2NyM3QvVkBsdWUrNDJ0YWls"]
        body = "\n".join([f"<{f}>" for f in forms] + [f"blob={b}" for b in blobs])
        src = self.artifact("mixed.log", body.encode("latin-1"))
        report, out = self.redact(src, "--secrets-file", str(self.secrets_file(self.SECRET)))
        lines = out.decode("latin-1").split("\n")
        self.assertEqual(len(lines), len(forms) + len(blobs))
        for form, line in zip(forms, lines):
            self.assertEqual(line, "<[REDACTED:secret]>", form)
        for blob, line in zip(blobs, lines[len(forms):]):
            self.assertIn("[REDACTED:secret]", line, blob)
            self.assertNotIn(blob[6:20], line, blob)
        self.assertFalse(report["suppressed"])
        again, out2 = self.redact(src, "--secrets-file", str(self.secrets_file(self.SECRET)),
                                  out=src.with_name("second.log"))
        self.assertEqual(out, out2)
        self.assertEqual(report, dict(again, output=report["output"]))

    def test_credential_headers_url_userinfo_and_tokens(self) -> None:
        jwt = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.c2lnbmF0dXJlc2lnbmF0dXJl"
        lines = [
            "AUTHORIZATION: Bearer abc.def.ghi",
            "proxy-authorization: Basic dXNlcjpwYXNz",
            "Cookie: sid=s3ss10n; theme=dark",
            "set-cookie: sid=s3ss10n; Path=/; HttpOnly",
            "curl -H 'Authorization: token hunter2hunter2' https://alice:pw0rd@example.com:8443/p?q=1#frag",
            "ftp://bob@files.example.com/x",
            "gh: ghp_" + "A1b2" * 9,
            "aws: AKIAABCDEFGHIJKLMNOP",
            "jwt: " + jwt,
            "slack: xoxb-1234567890-abcdefghij",
            "openai: sk-" + "Z" * 30,
            "google: AIza" + "B" * 35,
            "stripe: sk_live_" + "c" * 24,
            "form: user=amy&password=pa55word&next=/home",
            "-----BEGIN RSA PRIVATE KEY-----\nMIIEpAIBAAKCAQEA\n-----END RSA PRIVATE KEY-----",
        ]
        src = self.artifact("headers.log", "\n".join(lines) + "\n")
        report, out = self.redact(src)
        text = out.decode()
        for leaked in ("abc.def.ghi", "dXNlcjpwYXNz", "s3ss10n", "hunter2hunter2", "pw0rd", "alice", "bob@",
                       "A1b2A1b2", "AKIAABCDEFGHIJKLMNOP", jwt, "abcdefghij", "Z" * 30, "B" * 35, "c" * 24,
                       "pa55word", "MIIEpAIBAAKCAQEA"):
            self.assertNotIn(leaked, text, leaked)
        self.assertIn("https://[REDACTED:userinfo]@example.com:8443/p?q=1#frag", text)
        self.assertIn("ftp://[REDACTED:userinfo]@files.example.com/x", text)
        self.assertIn("AUTHORIZATION: [REDACTED:header]", text)
        self.assertIn("Cookie: [REDACTED:header]", text)
        self.assertIn("[REDACTED:private-key]", text)
        self.assertIn("user=amy&password=[REDACTED:token]&next=/home", text)
        self.assertGreaterEqual(report["kinds"]["header"], 5)

    def test_a_quote_inside_a_header_value_does_not_end_the_mask(self) -> None:
        lines = [
            'Cookie: sid="quoted s3ss10n"; theme=dark',
            "Authorization: Bearer ab'cd'efghijklmn",
            'log {"authorization": "Bearer in\\"side-json-value", "next": 1}',
            'log {\\"authorization\\": \\"Bearer escaped-json-value\\", \\"next\\": 1}',
            "url ?authorization%3DBearer%20percent-header-value&x=1",
            "curl -H \"Cookie: a=quoted-shell-value\" https://example.com/",
        ]
        src = self.artifact("quoted.log", "\n".join(lines) + "\n")
        report, out = self.redact(src)
        text = out.decode()
        for leaked in ("s3ss10n", "theme=dark", "efghijklmn", "side-json-value", "escaped-json-value",
                       "percent-header-value", "quoted-shell-value"):
            self.assertNotIn(leaked, text, leaked)
        self.assertIn('"next": 1}', text)
        self.assertIn("https://example.com/", text)

    def test_overlapping_spans_merge_into_one_marker(self) -> None:
        src = self.artifact("overlap.log", "id=abcdef1234zyxw.")
        report, out = self.redact(src, "--secrets-file", str(self.secrets_file("abcdef1234", "1234zyxw")))
        self.assertEqual(out, b"id=[REDACTED:secret].")
        self.assertEqual(report["redactions"], 1)

    def test_reconstruction_of_a_declared_secret_suppresses_output(self) -> None:
        token = "ghp_" + "Q" * 36
        src = self.artifact("recon.log", f"value <{token}> end")
        report, out = self.redact(src, "--secrets-file", str(self.secrets_file("<[REDACTED:token]>")))
        self.assertTrue(report["suppressed"])
        self.assertEqual(out, b"")
        self.assertEqual(report["kinds"].get("suppressed"), 1)

    def test_suppression_publishes_no_payload_that_holds_a_declared_value(self) -> None:
        token = "ghp_" + "Q" * 36
        declared = ["<[REDACTED:token]>", "reconstruct a declared", "suppressed"]
        for name, data in (("recon2.log", f"value <{token}> end"),
                           ("recon2.json", json.dumps({"v": f"<{token}>"}))):
            with self.subTest(name=name):
                src = self.artifact(name, data)
                report, out = self.redact(src, "--secrets-file", str(self.secrets_file(*declared)))
                self.assertTrue(report["suppressed"])
                self.assertEqual(out, b"")
                self.assertEqual(report["kinds"].get("suppressed"), 1)

    def test_json_artifact_keeps_shape_and_redacts_values(self) -> None:
        har = {"log": {"entries": [{
            "request": {"url": "https://u:p4ss@api.example.com/v1/items?access_token=t0k3nvalue",
                        "headers": [{"name": "Authorization", "value": "Bearer zzz111zzz"},
                                    {"name": "Accept", "value": "application/json"}],
                        "cookies": [{"name": "sid", "value": "c00kie"}]},
            "response": {"headers": {"Set-Cookie": ["a=1", "b=2"], "Content-Type": "text/plain"},
                         "content": {"text": "{\"secret\": \"S3cr3t/V@lue+42\"}"}},
        }]}, "storage": {"session_token": "st0rage", "theme": "dark", "S3cr3t/V@lue+42": 1}}
        src = self.artifact("traffic.json", json.dumps(har))
        report, out = self.redact(src, "--secrets-file", str(self.secrets_file(self.SECRET)))
        data = json.loads(out)
        entry = data["log"]["entries"][0]
        self.assertEqual(entry["request"]["url"],
                         "https://[REDACTED:userinfo]@api.example.com/v1/items?access_token=[REDACTED:token]")
        self.assertEqual(entry["request"]["headers"][0], {"name": "Authorization", "value": "[REDACTED:header]"})
        self.assertEqual(entry["request"]["headers"][1], {"name": "Accept", "value": "application/json"})
        self.assertEqual(entry["request"]["cookies"], [{"name": "[REDACTED:header]", "value": "[REDACTED:header]"}])
        self.assertEqual(entry["response"]["headers"]["Set-Cookie"], ["[REDACTED:header]", "[REDACTED:header]"])
        self.assertEqual(entry["response"]["headers"]["Content-Type"], "text/plain")
        self.assertEqual(data["storage"]["session_token"], "[REDACTED:token]")
        self.assertEqual(data["storage"]["theme"], "dark")
        for leaked in (b"p4ss", b"t0k3nvalue", b"zzz111zzz", b"c00kie", b"st0rage", b"S3cr3t"):
            self.assertNotIn(leaked, out)
        self.assertEqual(report["format"], "json")

    def test_two_keys_that_redact_to_one_marker_keep_both_entries(self) -> None:
        storage = {"S3cr3t/V@lue+42": 1, "0ther-Secret!": 2, "plain": 3}
        src = self.artifact("storage.json", json.dumps(storage))
        report, out = self.redact(src, "--secrets-file", str(self.secrets_file(self.SECRET, "0ther-Secret!")))
        data = json.loads(out)
        self.assertEqual(len(data), 3)
        self.assertEqual(sorted(data.values()), [1, 2, 3])
        self.assertEqual(data["plain"], 3)
        self.assertNotIn(b"S3cr3t", out)
        self.assertNotIn(b"0ther", out)

    def test_json_with_a_nonfinite_number_is_refused_in_auto_and_strict_mode(self) -> None:
        src = self.artifact("nan.json", '{"latency": NaN, "big": Infinity}')
        for flags in (("--format", "json"), ()):
            with self.subTest(flags=flags):
                self.refused("--input", str(src), "--output", str(src.with_name("nan.out")), *flags)
        self.assertFalse(src.with_name("nan.out").exists())
        with self.assertRaises(redact.RedactError):
            redact.Redactor([]).json({"latency": float("nan")})

    def test_json_with_an_exponent_outside_float_range_is_refused_and_publishes_no_cookie(self) -> None:
        cookie = "sid=dummy-cookie-value-1234"
        src = self.artifact("range.json", '{"Set-Cookie": ["' + cookie + '"], "latency": 1e400, "small": -1e400}')
        for flags in (("--format", "json"), ()):
            with self.subTest(flags=flags):
                r = self.refused("--input", str(src), "--output", str(src.with_name("range.out")), *flags)
                self.assertIn("standard JSON", r.stderr)
                self.assertNotIn(cookie, r.stdout + r.stderr)
        self.assertFalse(src.with_name("range.out").exists())
        in_range = self.artifact("in-range.json", json.dumps({"Set-Cookie": [cookie], "latency": 1e300}))
        report, out = self.redact(in_range)
        self.assertEqual(report["format"], "json")
        self.assertEqual(json.loads(out)["Set-Cookie"], ["[REDACTED:header]"])

    def test_text_that_is_not_json_in_a_json_file_is_redacted_as_text(self) -> None:
        src = self.artifact("lines.json", '{"a": 1}\nAuthorization: Bearer abcdefgh12345678\n')
        report, out = self.redact(src)
        self.assertEqual(report["format"], "text")
        self.assertEqual(out, b'{"a": 1}\nAuthorization: [REDACTED:header]\n')

    def test_json_serialization_stops_at_its_byte_limit(self) -> None:
        with mock.patch.object(redact, "SERIAL_LIMIT", 4096, create=True):
            with self.assertRaises(redact.RedactError) as caught:
                redact.serialize([[0] * 100] * 1000)
            self.assertIn("4096", str(caught.exception))
            self.assertEqual(redact.serialize([1, 2]), b"[\n  1,\n  2\n]\n")
        with mock.patch.object(redact, "SERIAL_LIMIT", 4, create=True):
            self.assertEqual(redact.serialize(123), b"123\n")
            with self.assertRaises(redact.RedactError):
                redact.serialize(1234)

    def test_a_json_value_with_too_many_nodes_is_refused_before_the_walk(self) -> None:
        wide = [[i, str(i)] for i in range(600)]
        with mock.patch.object(redact, "NODE_LIMIT", 1000, create=True):
            with self.assertRaises(redact.RedactError) as caught:
                redact.Redactor([]).json(wide)
            self.assertIn("1000", str(caught.exception))
            for fmt in ("auto", "json"):
                with self.subTest(fmt=fmt), self.assertRaises(redact.RedactError):
                    redact.artifact(json.dumps(wide).encode(), fmt, [])
            self.assertEqual(redact.Redactor([]).json(wide[:300]).data, wide[:300])

    def test_the_node_limit_stops_a_json_input_before_it_is_decoded(self) -> None:
        wide = json.dumps([[] for _ in range(2000)]).encode()
        decoded = mock.patch.object(redact.json, "loads", side_effect=AssertionError("the input was decoded"))
        with mock.patch.object(redact, "NODE_LIMIT", 1000, create=True), decoded:
            for fmt in ("auto", "json"):
                with self.subTest(fmt=fmt), self.assertRaises(redact.RedactError) as caught:
                    redact.artifact(wide, fmt, [])
                self.assertIn("1000", str(caught.exception))

    def test_the_counted_values_of_json_text_equal_the_decoded_values(self) -> None:
        cases = [(b'{"a": [ ], "b": {\n }, "c": "x,:[{"}', 7), (b'"a,b"', 1), (b"[]", 1), (b'{"k\\"": [1, {}]}', 5)]
        for data, count in cases:
            with self.subTest(data=data):
                self.assertEqual(redact._value_count(data), count)
                self.assertEqual(redact._value_count(data), value_count(json.loads(data)))
        for seed in range(300):
            rng = random.Random(seed)
            value = random_json(rng, 4)
            data = json.dumps(value, indent=rng.choice((None, 2)), ensure_ascii=rng.random() < 0.5).encode()
            with self.subTest(seed=seed):
                self.assertEqual(redact._value_count(data), value_count(value))

    def test_many_keys_that_redact_to_one_marker_take_linear_work(self) -> None:
        count = 10000
        storage = {f"sk-{i:024d}": i for i in range(count)}
        started = time.monotonic()
        result = redact.Redactor([]).json(storage)
        self.assertLess(time.monotonic() - started, 3)
        self.assertEqual(len(result.data), count)
        self.assertEqual(sorted(result.data.values()), list(range(count)))
        self.assertEqual(result.data["[REDACTED:token]"], 0)
        self.assertEqual(result.data[f"[REDACTED:token]#{count}"], count - 1)

    def test_a_literal_suffixed_key_keeps_its_name_and_value(self) -> None:
        first, second, third = "sk-" + "a" * 24, "sk-" + "b" * 24, "sk-" + "c" * 24
        storage = {first: 1, "[REDACTED:token]#2": 2, second: 3, "[REDACTED:token]#4": 4, third: 5}
        data = redact.Redactor([]).json(storage).data
        self.assertEqual(data, {"[REDACTED:token]": 1, "[REDACTED:token]#2": 2, "[REDACTED:token]#3": 3,
                                "[REDACTED:token]#4": 4, "[REDACTED:token]#5": 5})

    def test_a_literal_suffixed_key_keeps_its_value_in_every_input_order(self) -> None:
        pairs = [("sk-" + "a" * 24, 1), ("sk-" + "b" * 24, 2), ("[REDACTED:token]#2", 3), ("[REDACTED:token]", 4)]
        for order in itertools.permutations(pairs):
            with self.subTest(order=[key for key, _ in order]):
                data = redact.Redactor([]).json(dict(order)).data
                self.assertEqual(len(data), 4)
                self.assertEqual(data["[REDACTED:token]#2"], 3)
                self.assertEqual(data["[REDACTED:token]"], 4)
                self.assertEqual(sorted(data.values()), [1, 2, 3, 4])

    def test_a_declared_secret_in_mixed_case_hex_does_not_survive(self) -> None:
        hexed = self.SECRET.encode().hex()
        first = next(i for i, ch in enumerate(hexed) if ch.isalpha())
        mixed = hexed[:first] + hexed[first].upper() + hexed[first + 1:]
        self.assertNotIn(mixed, (hexed, hexed.upper()))
        src = self.artifact("hex.log", f"<{mixed}>")
        report, out = self.redact(src, "--secrets-file", str(self.secrets_file(self.SECRET)))
        self.assertEqual(out, b"<[REDACTED:secret]>")
        self.assertFalse(report["suppressed"])

    def test_a_declared_secret_under_2_encoding_layers_does_not_survive(self) -> None:
        forms = [
            "S3cr3t%252FV%2540lue%252B42",
            "S3cr3t%252fV%2540lue%252b42",
            "S3cr3t\\u00252FV\\u002540lue%2B42",
            "S3cr3t%5Cu002FV%5Cu0040lue%5Cu002b42",
            "S3cr3t\\\\u002FV\\\\u0040lue\\\\u002b42",
        ]
        src = self.artifact("nested.log", "\n".join(f"<{f}>" for f in forms))
        report, out = self.redact(src, "--secrets-file", str(self.secrets_file(self.SECRET)))
        self.assertFalse(report["suppressed"])
        self.assertEqual(out.decode().split("\n"), ["<[REDACTED:secret]>"] * len(forms))

    def test_bad_secrets_and_deep_json_fail_with_a_typed_error(self) -> None:
        src = self.artifact("a.log", "hello")
        out = str(self.c / "runs" / "a.out")
        surrogate = self.tmp / "surrogate.json"
        surrogate.write_text('["abcd\\ud800efgh"]')
        deep_secrets = self.tmp / "deep.json"
        deep_secrets.write_text("[" * 5000 + "]" * 5000)
        many = self.secrets_file(*[f"secret-{i:04d}" for i in range(redact.MAX_SECRETS + 1)])
        for path in (surrogate, deep_secrets, many):
            with self.subTest(path=path.name):
                self.refused("--input", str(src), "--output", out, "--secrets-file", str(path))
        deep = self.artifact("deep.json", "[" * 5000 + "]" * 5000)
        self.refused("--input", str(deep), "--output", out, "--format", "json")
        self.refused("--input", str(deep), "--output", out)
        nested =self.artifact("nested.json", "[" * 900 + "]" * 900)
        self.refused("--input", str(nested), "--output", out, "--format", "json")

    def test_redaction_work_is_bounded(self) -> None:
        started = time.monotonic()
        with self.assertRaises(redact.RedactError):
            redact.Redactor(["aaaa"]).text(b"a" * (4 << 20))
        with self.assertRaises(redact.RedactError):
            redact.Redactor([f"secret-{i:04d}" for i in range(redact.MAX_SECRETS + 1)])
        self.assertLess(time.monotonic() - started, 10)
        result = redact.Redactor(["aaaa"]).text(b"x" * 1000 + b"aaaaaaaa" + b"x" * 1000)
        self.assertEqual(result.data, b"x" * 1000 + b"[REDACTED:secret]" + b"x" * 1000)

    def test_randomized_spellings_never_survive(self) -> None:
        for first in range(0, 200, 50):
            with self.subTest(seeds=f"{first}..{first + 49}"):
                self.check_random_batch(range(first, first + 50))

    def check_random_batch(self, seeds: range) -> None:
        alphabet = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789/+@:%=_-."
        items, cases = [], []
        for seed in seeds:
            rng = random.Random(seed)
            secret = "".join(rng.choice(alphabet) for _ in range(rng.randint(6, 24)))
            encoder = rng.choice(sorted(ENCODERS))
            form = ENCODERS[encoder](secret, rng)
            filler = "".join(rng.choice(alphabet[:52]) for _ in range(rng.randint(0, 40)))
            cut = rng.randint(0, len(filler))
            items.append(filler[:cut] + " " + form + " " + filler[cut:])
            cases.append((seed, encoder, secret, form))
        secrets_path = self.secrets_file(*[s for _, _, s, _ in cases])
        text_src = self.artifact("fuzz.log", "\n".join(items).encode("latin-1"))
        _, text_out = self.redact(text_src, "--secrets-file", str(secrets_path))
        text_lines = text_out.decode("latin-1").split("\n")
        self.assertEqual(len(text_lines), len(cases))
        for (seed, encoder, secret, form), line in zip(cases, text_lines):
            self.assertNotIn(form, line, f"seed {seed}: {encoder} form {form!r} survived")
            self.assertNotIn(secret, line, f"seed {seed}: secret {secret!r} survived")
        json_src = self.artifact("fuzz.json", json.dumps([form for _, _, _, form in cases]))
        _, json_out = self.redact(json_src, "--secrets-file", str(secrets_path))
        redacted = json.loads(json_out)
        self.assertEqual(len(redacted), len(cases))
        for (seed, encoder, secret, form), item in zip(cases, redacted):
            self.assertNotIn(form, item, f"seed {seed}: {encoder} form {form!r} survived in JSON")
            self.assertNotIn(secret, item, f"seed {seed}: {encoder} secret survived in JSON")

    def test_paths_outside_contaminated_and_short_secrets_are_refused(self) -> None:
        src = self.artifact("a.log", "hello")
        outside = self.k / "out" / "a.log"
        outside.write_text("hello")
        parent_link = self.c / "runs" / "to-drafts"
        parent_link.symlink_to(self.d)
        final_link = self.c / "runs" / "final.log"
        final_link.symlink_to(outside)
        cases = [
            ("--input", str(outside), "--output", str(self.c / "runs" / "x.log")),
            ("--input", str(src), "--output", str(self.k / "out" / "x.log")),
            ("--input", str(src), "--output", str(self.d / "x.log")),
            ("--input", str(src), "--output", str(parent_link / "x.log")),
            ("--input", str(parent_link / "drafts" / "missing.log"), "--output", str(self.c / "runs" / "x.log")),
            ("--input", str(final_link), "--output", str(self.c / "runs" / "x.log")),
            ("--input", str(src), "--output", str(self.c / "runs" / "y.log"),
             "--secrets-file", str(self.secrets_file("abc"))),
        ]
        for args in cases:
            with self.subTest(args=args):
                self.refused(*args)
        self.assertFalse((self.k / "out" / "x.log").exists())
        self.assertFalse((self.d / "x.log").exists())
        self.assertFalse((self.c / "runs" / "x.log").exists())

    def test_output_onto_a_final_symlink_replaces_the_link_and_not_its_target(self) -> None:
        outside = self.k / "out" / "target.log"
        outside.write_text("clean side")
        link = self.c / "runs" / "out.log"
        link.symlink_to(outside)
        src = self.artifact("in.log", "Authorization: Bearer abcdefgh12345678\n")
        self.redact(src, out=link)
        self.assertEqual(outside.read_text(), "clean side")
        self.assertFalse(link.is_symlink())
        self.assertEqual(link.read_text(), "Authorization: [REDACTED:header]\n")

    def test_in_place_redaction_replaces_the_input(self) -> None:
        src = self.artifact("same.log", "Authorization: Bearer abcdefgh12345678\n")
        report, out = self.redact(src, out=src)
        self.assertEqual(out, b"Authorization: [REDACTED:header]\n")
        self.assertEqual(report["input"], report["output"])


if __name__ == "__main__":
    unittest.main()
