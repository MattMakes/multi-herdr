from __future__ import annotations

import base64
import errno
import json
import os
import random
import secrets as pysecrets
import socket
import subprocess
import sys
import tempfile
import time
import unittest
import urllib.parse
from pathlib import Path

sys.dont_write_bytecode = True

REPO = Path(__file__).resolve().parents[3]
RECREATE = REPO / "skills" / "app-recreate" / "scripts" / "recreate.py"
INTAKE_SCRIPTS = REPO / "skills" / "skill-intake" / "scripts"
RUN_SCHEMA = REPO / "skills" / "app-recreate" / "schemas" / "observation-run.schema.json"
SANDBOX_EXEC = "/usr/bin/sandbox-exec"
FLEET_ENV = ("HORCH_ROLE", "HORCH_RECORD_ID", "HERDR_PANE_ID", "HC_TERMINAL_ID", "HORCH_RUN_ID")
REFUSED = 13
PY = (sys.executable, "-I", "-B", "-c")

if str(INTAKE_SCRIPTS) not in sys.path:
    sys.path.insert(0, str(INTAKE_SCRIPTS))

from intakelib import schema  # noqa: E402


def probe() -> dict:
    env = {k: v for k, v in os.environ.items() if not k.startswith(("APP_RECREATE_", "SKILL_INTAKE_"))}
    r = subprocess.run([sys.executable, "-I", "-B", str(RECREATE), "observe-run", "--probe"],
                       capture_output=True, text=True, env=env, timeout=60)
    return json.loads(r.stdout) if r.returncode == 0 else {"mode": "unavailable"}


PROBE = probe()
DIRECT = PROBE.get("mode") == "direct"
SEATBELT = DIRECT and PROBE.get("sandbox") == "sandbox-exec"
NEEDS_SANDBOX = "the host has no usable OS sandbox for direct runs"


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


def b64_core(secret: bytes, offset: int, alphabet: str = "std") -> str:
    encoded = base64.b64encode(b"\0" * offset + secret).decode("ascii")
    core = encoded[-(-offset * 8 // 6):(offset + len(secret)) * 8 // 6]
    if alphabet == "url":
        core = core.translate(str.maketrans("+/", "-_"))
    return core


def spellings(secret: str) -> list[bytes]:
    raw = secret.encode("utf-8")
    quoted = [urllib.parse.quote(secret, safe=""), urllib.parse.quote(secret), urllib.parse.quote_plus(secret)]
    out = [raw, raw.hex().encode(), raw.hex().upper().encode(), secret.encode("utf-16-le"), secret.encode("utf-16-be"),
           json.dumps(secret)[1:-1].encode(), json.dumps(secret)[1:-1].replace("/", "\\/").encode(),
           base64.b64encode(raw), base64.urlsafe_b64encode(raw)]
    for q in quoted:
        out.append(q.encode())
        out.append(lower_percent(q).encode())
    for offset in (0, 1, 2):
        for alphabet in ("std", "url"):
            core = b64_core(raw, offset, alphabet)
            if len(core) >= 4:
                out.append(core.encode())
    return sorted(set(out), key=lambda s: (-len(s), s))


def lower_percent(text: str) -> str:
    parts = text.split("%")
    return parts[0] + "".join("%" + p[:2].lower() + p[2:] for p in parts[1:])


class RecreateCase(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory(prefix="recreate-runner-")
        self.addCleanup(self._tmp.cleanup)
        self.tmp = Path(os.path.realpath(self._tmp.name))
        self.home = self.tmp / "home"
        self.home.mkdir()
        self.base = self.tmp / "state" / "app-recreate"
        self.task_id = self.make_task()
        self.c = self.base / "contaminated" / self.task_id
        self.d = self.base / "drafts" / self.task_id
        self.k = self.base / "clean" / self.task_id
        self.env = {k: v for k, v in os.environ.items()
                    if not k.startswith(("APP_RECREATE_", "SKILL_INTAKE_")) and not k.endswith("_API_KEY")
                    and k not in FLEET_ENV}
        self.env["HOME"] = str(self.home)
        self.env["XDG_STATE_HOME"] = str(self.tmp / "state")

    def make_task(self) -> str:
        task_id = "t-" + pysecrets.token_hex(6)
        layout = {"contaminated": ("quarantine", "runs", "sweep", "status"), "drafts": ("drafts",),
                  "clean": ("handoff", "out")}
        for side, subs in layout.items():
            root = self.base / side / task_id
            for sub in subs:
                (root / sub).mkdir(parents=True)
        manifest = {"task_id": task_id, "skill": "app-recreate", "created": "2026-12-06T00:00:00Z",
                    "phase": "observing"}
        (self.base / "contaminated" / task_id / "task.json").write_text(json.dumps(manifest))
        return task_id

    def recreate(self, *args: str, env: dict | None = None, timeout: float = 120,
                 prefix: tuple[str, ...] = ()) -> subprocess.CompletedProcess:
        cmd = [*prefix, sys.executable, "-I", "-B", str(RECREATE), *args]
        return subprocess.run(cmd, capture_output=True, text=True, env=env or self.env, timeout=timeout,
                              cwd=self.tmp)

    def observe(self, code: str, *flags: str, env: dict | None = None) -> tuple[subprocess.CompletedProcess, dict]:
        r = self.recreate("observe-run", "--task", str(self.c), *flags, "--", *PY, code, env=env)
        self.assertIn(r.returncode, (0, 1), r.stderr)
        return r, json.loads(r.stdout)

    def run_dir(self, record: dict) -> Path:
        return self.c / "runs" / record["run_id"]

    def assert_valid_run(self, record: dict) -> None:
        on_disk = json.loads((self.run_dir(record) / "run.json").read_text())
        errors = schema.validate(on_disk, json.loads(RUN_SCHEMA.read_text()))
        self.assertEqual(errors, [])


class ProbeTests(RecreateCase):
    @unittest.skipUnless(sys.platform == "darwin", "Seatbelt exists on macOS only")
    def test_probe_outside_seatbelt_reports_direct(self) -> None:
        if not DIRECT:
            self.skipTest("this test process already runs inside an OS sandbox")
        r = self.recreate("observe-run", "--probe")
        self.assertEqual(r.returncode, 0, r.stderr)
        result = json.loads(r.stdout)
        self.assertEqual(result["mode"], "direct")
        self.assertTrue(result["nested"])
        self.assertEqual(result["sandbox"], "sandbox-exec")

    @unittest.skipUnless(sys.platform == "darwin" and Path(SANDBOX_EXEC).exists(), "Seatbelt exists on macOS only")
    def test_probe_inside_outer_seatbelt_reports_brokered_and_runner_refuses(self) -> None:
        if not DIRECT:
            self.skipTest("this test process already runs inside an OS sandbox")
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
        marker = self.tmp / "ran.txt"
        code = f"open({str(marker)!r}, 'w').write('x')"
        for var in ("APP_RECREATE_NO_SANDBOX", "SKILL_INTAKE_NO_SANDBOX"):
            env = dict(self.env, **{var: "1"})
            r = self.recreate("observe-run", "--task", str(self.c), "--", *PY, code, env=env)
            self.assertEqual(r.returncode, REFUSED, r.stderr)
            self.assertEqual(json.loads(r.stdout)["status"], "refused")
            self.assertIn("no OS sandbox", r.stderr)
        self.assertFalse(marker.exists())
        self.assertEqual(list((self.c / "runs").iterdir()), [])

    def test_bad_arguments_exit_2(self) -> None:
        cases = [
            ("observe-run", "--task", str(self.c)),
            ("observe-run", "--task", str(self.c), "--timeout", "0", "--", "/usr/bin/true"),
            ("observe-run", "--task", str(self.c), "--max-output-bytes", "0", "--", "/usr/bin/true"),
            ("observe-run", "--task", str(self.c), "--workdir", "../../drafts", "--", "/usr/bin/true"),
            ("observe-run", "--task", str(self.d), "--", "/usr/bin/true"),
        ]
        for args in cases:
            with self.subTest(args=args):
                self.assertEqual(self.recreate(*args).returncode, 2)


@unittest.skipUnless(DIRECT, NEEDS_SANDBOX)
class RunnerTests(RecreateCase):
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
            self.assertEqual(sorted(p.name for p in run.iterdir()),
                             ["cwd", "run.json", "stderr.log", "stdout.log", "tmp"])
            self.assertEqual((run / "cwd" / "mine.txt").read_text(), record["run_id"])
            self.assertEqual(sorted(p.name for p in (run / "cwd").iterdir()), ["mine.txt"])
            self.assertIn(record["run_id"], (run / "stdout.log").read_text())
            self.assertEqual(record["status"], "exited")
            self.assertEqual(record["exit_code"], 0)
            self.assertEqual(record["mode"], "direct")
            self.assert_valid_run(record)
        first, second = sorted(records, key=lambda r: r["started"])
        self.assertLess(second["started"], first["ended"])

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
        self.assertEqual(record["cleanup"]["status"], "forced")
        self.assertEqual(record["cleanup"]["signals"], ["SIGTERM", "SIGKILL"])
        pid = int((self.run_dir(record) / "cwd" / "grandchild.pid").read_text())
        self.assertTrue(gone_within(pid, 5), f"grandchild {pid} survived")
        self.assert_valid_run(record)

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
        self.assertIn(record["cleanup"]["status"], ("forced", "clean"))
        self.assert_valid_run(record)

    def test_output_budget_stops_the_run_and_bounds_the_log(self) -> None:
        code = "import sys\nwhile True:\n    sys.stdout.write('x' * 4096)\n"
        r, record = self.observe(code, "--max-output-bytes", "10000", "--timeout", "30")
        self.assertEqual(record["status"], "output_limit")
        self.assertTrue(record["stdout"]["truncated"])
        self.assertEqual(record["stdout"]["bytes"], 10000)
        self.assertEqual((self.run_dir(record) / "stdout.log").stat().st_size, 10000)
        self.assert_valid_run(record)

    def test_reads_of_drafts_clean_siblings_and_credentials_and_outside_writes_are_denied(self) -> None:
        (self.d / "drafts" / "d.txt").write_text("draft")
        (self.k / "out" / "k.txt").write_text("clean")
        sibling = self.base / "contaminated" / self.make_task()
        (sibling / "quarantine" / "s.txt").write_text("sibling")
        (self.c / "sweep" / "audit.txt").write_text("audit")
        (self.c / "quarantine" / "app.txt").write_text("source")
        ssh = self.home / ".ssh"
        ssh.mkdir()
        (ssh / "id_ed25519").write_text("key")
        (self.home / ".netrc").write_text("machine x")
        old = self.c / "runs" / "r-0000000000000000"
        old.mkdir()
        (old / "run.json").write_text("{}")
        reads = {"draft": self.d / "drafts" / "d.txt", "clean": self.k / "out" / "k.txt",
                 "sibling": sibling / "quarantine" / "s.txt", "sweep": self.c / "sweep" / "audit.txt",
                 "ssh": ssh / "id_ed25519", "netrc": self.home / ".netrc", "other_run": old / "run.json",
                 "quarantine": self.c / "quarantine" / "app.txt"}
        writes = {"quarantine_w": self.c / "quarantine" / "w.txt", "runs_w": self.c / "runs" / "w.txt",
                  "drafts_w": self.d / "w.txt", "home_w": self.home / "w.txt", "tmp_w": self.tmp / "w.txt",
                  "own_w": Path("own.txt")}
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

    def test_environment_is_scrubbed(self) -> None:
        env = dict(self.env, ACME_API_KEY="k-123", HORCH_ROLE="opus", HERDR_PANE_ID="p1", HORCH_RECORD_ID="r1",
                   SECRET_TOKEN="zzz")
        code = "import json, os\nprint(json.dumps(dict(os.environ)))\n"
        r, record = self.observe(code, env=env)
        child = json.loads((self.run_dir(record) / "stdout.log").read_text())
        for key in ("ACME_API_KEY", "HORCH_ROLE", "HERDR_PANE_ID", "HORCH_RECORD_ID", "SECRET_TOKEN"):
            self.assertNotIn(key, child)
        self.assertFalse([k for k in child if k.endswith("_API_KEY")])
        self.assertEqual(child["APP_RECREATE_RUN_ID"], record["run_id"])
        run = os.path.realpath(self.run_dir(record))
        self.assertTrue(child["HOME"].startswith(run))
        self.assertTrue(child["TMPDIR"].startswith(run))

    def test_network_is_denied_and_loopback_is_opt_in(self) -> None:
        server = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        self.addCleanup(server.close)
        server.bind(("127.0.0.1", 0))
        server.listen(8)
        port = server.getsockname()[1]
        code = ("import json, socket\nout = {}\n"
                f"for name, addr in (('loopback', ('127.0.0.1', {port})), ('external', ('192.0.2.1', 9))):\n"
                "    s = socket.socket()\n    s.settimeout(3)\n    try:\n        s.connect(addr)\n"
                "        out[name] = 'ok'\n    except OSError as e:\n        out[name] = e.errno\n"
                "    finally:\n        s.close()\n"
                "try:\n    socket.getaddrinfo('example.com', 80)\n    out['dns'] = 'ok'\n"
                "except OSError as e:\n    out['dns'] = 'failed'\nprint(json.dumps(out))\n")
        denied = (errno.EPERM, errno.EACCES, errno.ENETUNREACH)
        r, record = self.observe(code)
        closed = json.loads((self.run_dir(record) / "stdout.log").read_text())
        self.assertIn(closed["loopback"], denied)
        self.assertIn(closed["external"], denied)
        self.assertEqual(closed["dns"], "failed")
        self.assertFalse(record["allow_loopback"])
        r, record = self.observe(code, "--allow-loopback")
        opened = json.loads((self.run_dir(record) / "stdout.log").read_text())
        self.assertIn(opened["external"], denied)
        self.assertEqual(opened["dns"], "failed")
        self.assertTrue(record["allow_loopback"])
        if SEATBELT:
            self.assertEqual(opened["loopback"], "ok")

    def test_workdir_runs_inside_quarantine_read_only(self) -> None:
        app = self.c / "quarantine" / "app"
        app.mkdir()
        (app / "main.py").write_text("print('app ran')\n")
        r = self.recreate("observe-run", "--task", str(self.c), "--workdir", "app", "--",
                          sys.executable, "-I", "-B", "main.py")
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
        self.assertIn("abcdefgh12345678", (self.run_dir(record) / "stdout.log").read_text())


@unittest.skipUnless(DIRECT, NEEDS_SANDBOX)
class BrokeredTests(RecreateCase):
    def write_plan(self, name: str, plan: dict) -> Path:
        path = self.c / "runs" / name
        path.write_text(json.dumps(plan))
        return path

    def test_controller_runs_a_declarative_plan(self) -> None:
        plan = {"argv": [*PY, "import os\nprint('planned', os.environ['APP_RECREATE_RUN_ID'])"],
                "timeout_seconds": 20, "max_output_bytes": 4096, "allow_loopback": False}
        path = self.write_plan("plan-a.json", plan)
        r = self.recreate("observe-run", "--task", str(self.c), "--plan", str(path))
        self.assertEqual(r.returncode, 0, r.stderr)
        record = json.loads(r.stdout)
        self.assertEqual(record["mode"], "brokered")
        self.assertEqual(record["plan"], "runs/plan-a.json")
        self.assertEqual(record["timeout_seconds"], 20)
        self.assertEqual(record["max_output_bytes"], 4096)
        self.assertEqual((self.run_dir(record) / "stdout.log").read_text(), f"planned {record['run_id']}\n")
        self.assert_valid_run(record)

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
            "empty_argv": self.write_plan("empty.json", {"argv": []}),
            "argv_type": self.write_plan("type.json", {"argv": "/usr/bin/true"}),
            "nul": self.write_plan("nul.json", {"argv": ["/usr/bin/true", "a\u0000b"]}),
            "not_json": self.write_plan("bad.json", {}),
            "big": self.write_plan("big.json", {"argv": ["/usr/bin/true", "x" * 70000]}),
            "timeout": self.write_plan("timeout.json", {"argv": ["/usr/bin/true"], "timeout_seconds": 99999}),
        }
        (self.c / "runs" / "bad.json").write_text("{not json")
        for name, path in cases.items():
            with self.subTest(name=name):
                r = self.recreate("observe-run", "--task", str(self.c), "--plan", str(path))
                self.assertEqual(r.returncode, 2, r.stderr)
        both = self.recreate("observe-run", "--task", str(self.c), "--plan",
                             str(self.write_plan("ok.json", good)), "--", "/usr/bin/true")
        self.assertEqual(both.returncode, 2)
        self.assertEqual(sorted(p.name for p in (self.c / "runs").iterdir() if p.is_dir()), ["sub"])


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

    def test_declared_secret_in_every_spelling(self) -> None:
        forms = spellings(self.SECRET)
        raw = self.SECRET.encode()
        blobs = [base64.b64encode(p + raw + b"tail") for p in (b"", b"x", b"xy")]
        body = b"\n".join([b"<" + f + b">" for f in forms] + [b"blob=" + b for b in blobs])
        src = self.artifact("mixed.log", body)
        report, out = self.redact(src, "--secrets-file", str(self.secrets_file(self.SECRET)))
        for form in forms:
            self.assertNotIn(form, out, form)
        self.assertIn(b"[REDACTED:secret]", out)
        self.assertGreaterEqual(report["kinds"]["secret"], len(forms))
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
        self.assertNotIn(b"<[REDACTED:token]>", out)
        self.assertNotIn(token.encode(), out)
        self.assertIn(b"REDACTED", out)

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

    def test_randomized_spellings_never_survive(self) -> None:
        alphabet = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789/+@:%=_-."
        items, cases = [], []
        for seed in range(60):
            rng = random.Random(seed)
            secret = "".join(rng.choice(alphabet) for _ in range(rng.randint(6, 24)))
            form = rng.choice(spellings(secret))
            filler = "".join(rng.choice(alphabet[:52]) for _ in range(rng.randint(0, 40)))
            cut = rng.randint(0, len(filler))
            text = filler[:cut] + form.decode("latin-1") + filler[cut:]
            items.append(text)
            cases.append((seed, secret))
        secrets_path = self.secrets_file(*[s for _, s in cases])
        src = self.artifact("fuzz.json", json.dumps(items))
        report, out = self.redact(src, "--secrets-file", str(secrets_path))
        redacted = json.loads(out)
        text_src = self.artifact("fuzz.log", "\n".join(items).encode("latin-1"))
        _, text_out = self.redact(text_src, "--secrets-file", str(secrets_path))
        text_lines = text_out.decode("latin-1").split("\n")
        for (seed, secret), item, line in zip(cases, redacted, text_lines):
            for form in spellings(secret):
                self.assertNotIn(form, item.encode("latin-1"), f"seed {seed}: {form!r} in JSON item")
                self.assertNotIn(form, line.encode("latin-1"), f"seed {seed}: {form!r} in text line")

    def test_paths_outside_contaminated_and_short_secrets_are_refused(self) -> None:
        src = self.artifact("a.log", "hello")
        outside = self.k / "out" / "a.log"
        outside.write_text("hello")
        cases = [
            ("--input", str(outside), "--output", str(self.c / "runs" / "x.log")),
            ("--input", str(src), "--output", str(self.k / "out" / "x.log")),
            ("--input", str(src), "--output", str(self.d / "x.log")),
            ("--input", str(src), "--output", str(self.c / "runs" / "y.log"),
             "--secrets-file", str(self.secrets_file("abc"))),
        ]
        for args in cases:
            with self.subTest(args=args):
                r = self.recreate("redact", "--task", str(self.c), *args)
                self.assertEqual(r.returncode, 2, r.stderr)
        self.assertFalse((self.k / "out" / "x.log").exists())
        self.assertFalse((self.d / "x.log").exists())


if __name__ == "__main__":
    unittest.main()
