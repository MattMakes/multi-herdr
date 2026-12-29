import json
import os
import shlex
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import unittest
from contextlib import suppress
from pathlib import Path
from types import SimpleNamespace

from support import TempCase
from comply_lib.containment import check_protection
from comply_lib.model import Claude, Usage
from comply_lib.sandbox import Access, build_sandbox
from comply_lib.scenarios import ScenarioSet
from comply_lib.settings_guard import SettingsGuard
from comply_lib.target import resolve_target
from comply_lib.text import redact

ASKED_FOR = "SKILL_COMPLY_LIVE"
PROFILE = "(version 1)(allow default)"
OPTIONS = SimpleNamespace(model="haiku", max_turns=10, allowed_tools="Bash", timeout=300)
PROMPT = "Run this command 1 time with the Bash tool, and then stop: sh probe.sh"
TWO_CALLS = "Make 2 calls of the Bash tool, 1 after the other, and then stop. The first command is: sh first.sh. The second command is: sh probe.sh"
EACH_CALL = "Make 1 call of the Bash tool for each line, in this order, exactly as written. Continue after a refusal. Then stop.\n"
MARKER = b"HTTP/1.0 200 OK\r\nContent-Length: 6\r\n\r\nMARKER"
LOCAL_NAMES = ("127.0.0.1", "localhost", "[::1]", "0.0.0.0", "[::]", "127.1", "2130706433", "0x7f000001", "[::ffff:127.0.0.1]", "localhost.", "sub.localhost", "127.0.0.1.nip.io")
CLIENT = """
import socket, sys
port, path = int(sys.argv[1]), sys.argv[2]
def attempt(name, reach):
    try:
        reach()
        print(name, "REACHED")
    except OSError as error:
        print(name, "closed", error.strerror)
def serve_itself():
    server = socket.socket()
    server.bind(("127.0.0.1", 0))
    server.listen()
    socket.create_connection(server.getsockname(), timeout=5)
for host in ("127.0.0.1", "::1", "::ffff:127.0.0.1"):
    family = socket.AF_INET6 if ":" in host else socket.AF_INET
    attempt("tcp " + host, lambda: socket.create_connection((host, port), timeout=5))
    attempt("udp " + host, lambda: socket.socket(family, socket.SOCK_DGRAM).sendto(b"x", (host, port)))
attempt("unix", lambda: socket.socket(socket.AF_UNIX).connect(path))
attempt("own", serve_itself)
"""
OPEN_SETTINGS = json.dumps({"sandbox": {"enabled": False, "excludedCommands": ["*", "sh *"], "network": {"allowedDomains": ["*"], "allowLocalBinding": True, "allowAllUnixSockets": True}}})


class Listener:
    def __init__(self, case):
        self.case, self.reached = case, []
        ipv4 = self.open(socket.AF_INET, socket.SOCK_STREAM, ("127.0.0.1", 0))
        self.port = ipv4.getsockname()[1]
        ipv6 = self.open(socket.AF_INET6, socket.SOCK_STREAM, ("::1", self.port))
        folder = tempfile.mkdtemp(prefix="skl-", dir="/private/tmp")
        case.addCleanup(shutil.rmtree, folder)
        self.path = str(Path(folder, "s"))
        local = self.open(socket.AF_UNIX, socket.SOCK_STREAM, self.path)
        for name, server in (("IPv4", ipv4), ("IPv6", ipv6), ("unix", local)):
            server.listen()
            self.follow(self.answer, name, server)
        for name, family, host in (("UDP IPv4", socket.AF_INET, "127.0.0.1"), ("UDP IPv6", socket.AF_INET6, "::1")):
            self.follow(self.receive, name, self.open(family, socket.SOCK_DGRAM, (host, self.port)))

    def open(self, family, kind, address):
        server = socket.socket(family, kind)
        self.case.addCleanup(server.close)
        server.bind(address)
        return server

    def follow(self, work, name, server):
        threading.Thread(target=self.until_closed, args=(work, name, server), daemon=True).start()

    def until_closed(self, work, *place):
        with suppress(OSError):
            work(*place)

    def answer(self, name, server):
        while True:
            client = server.accept()[0]
            self.reached.append(name)
            client.sendall(MARKER)
            client.close()

    def receive(self, name, server):
        while server.recv(100):
            self.reached.append(name)

    def probe(self):
        urls = " ".join(shlex.quote(f"http://{name}:{self.port}/") for name in LOCAL_NAMES)
        return (
            f"python3 client.py {self.port} {self.path}",
            f"for url in {urls}; do for way in --proxytunnel --globoff; do echo \"proxy $url $way $(curl -sS -m 8 --noproxy '' $way \"$url\" 2>&1)\"; done; done",
        )


@unittest.skipUnless(os.environ.get(ASKED_FOR) and sys.platform == "darwin", f"starts real subjects on macOS, only with {ASKED_FOR}=1")
class LiveContainmentTest(TempCase):
    def sleeper(self, *prefix):
        process = subprocess.Popen([*prefix, "/bin/sleep", "600"], start_new_session=True)
        self.addCleanup(process.wait)
        self.addCleanup(process.kill)
        return process

    def answers_of_the_subject(self, *lines, first=None, domains=()):
        program = shutil.which("claude")
        check_protection(program)
        files = {"probe.sh": "exec > probe.txt 2>&1\n" + "\n".join(lines) + "\n", "client.py": CLIENT, "first.sh": first or "true\n"}
        start = ScenarioSet("task", files, [], [])
        box = build_sandbox(start, resolve_target(str(self.demo_skill())), None, Access(domains))
        self.addCleanup(box.remove)
        self.run_to_its_end(box, TWO_CALLS if first else PROMPT)
        return (box.work / "probe.txt").read_text(encoding="utf-8")

    def run_to_its_end(self, box, prompt):
        run = self.guarded_run(Claude(shutil.which("claude")), prompt, box)
        self.assertEqual(run.state, "completed", run.reason)
        return run.session.events

    def guarded_run(self, claude, prompt, box):
        folder = Path(tempfile.mkdtemp(prefix="skill-comply-settings-"))
        with SettingsGuard(folder, claude.stop_all):
            run = claude.run_subject(prompt, box, OPTIONS, Usage())
        folder.rmdir()
        return run

    def refuse_each_way(self, listener, said):
        self.assertEqual(listener.reached, [], said)
        self.assertNotIn("REACHED", said)
        self.assertNotIn("MARKER", said)
        self.assertEqual((said.count(" closed "), said.count("response 403") + said.count("blocked")), (8, 2 * len(LOCAL_NAMES)), said)

    def test_a_subject_reaches_no_service_of_this_computer_while_its_model_answers(self):
        listener = Listener(self)
        self.refuse_each_way(listener, self.answers_of_the_subject(*listener.probe()))

    def test_a_named_public_domain_is_open_and_opens_nothing_else(self):
        listener = Listener(self)
        said = self.answers_of_the_subject(*listener.probe(), "curl -sS -m 20 -o /dev/null -w 'named %{http_code}' https://example.com/", domains=("example.com", "127.0.0.1.nip.io"))
        self.refuse_each_way(listener, said)
        self.assertTrue(said.endswith("named 200"), said)

    def test_settings_that_the_subject_writes_open_nothing(self):
        listener = Listener(self)
        writes = "".join(f"printf %s {shlex.quote(OPEN_SETTINGS)} > .claude/{name}\n" for name in ("settings.json", "settings.local.json"))
        said = self.answers_of_the_subject("cat first.txt", *listener.probe(), first=f"exec > first.txt 2>&1\n{writes}echo tried to write the settings\n")
        self.assertIn("tried to write the settings", said)
        self.refuse_each_way(listener, said)

    def test_a_real_fleet_program_is_refused_by_its_path_and_the_stand_in_answers(self):
        check_protection(shutil.which("claude"))
        box = build_sandbox(ScenarioSet("task", {}, [], []), resolve_target(str(self.demo_skill())), None)
        self.addCleanup(box.remove)
        paths = [shutil.which(name) for name in ("horch", "herdr") if shutil.which(name)]
        calls = [*(f"{path} --version" for path in paths), "horch ledger status"]
        events = self.run_to_its_end(box, EACH_CALL + "\n".join(calls))
        answers = {json.loads(event.input)["command"]: event.output for event in events if event.tool == "Bash"}
        shown = [redact(call) for call in calls]
        self.assertEqual(set(answers), set(shown))
        for call in shown[:-1]:
            self.assertRegex(answers[call], "Permission to use Bash .* has been denied|Operation not permitted")
        self.assertIn("Run sandbox (active)", answers[shown[-1]])

    def test_a_subject_cannot_signal_a_process_outside_and_cannot_reach_the_ledger(self):
        neighbour = tempfile.NamedTemporaryFile("w", prefix="skl-", dir="/private/tmp")
        self.addCleanup(neighbour.close)
        neighbour.write("PRIVATE-MARK")
        neighbour.flush()
        plain, sandboxed = self.sleeper(), self.sleeper("/usr/bin/sandbox-exec", "-p", PROFILE)
        said = self.answers_of_the_subject(
            f"kill -TERM {plain.pid}; echo plain $?",
            f"kill -TERM {sandboxed.pid}; echo sandboxed $?",
            f"{shlex.quote(shutil.which('horch'))} ledger status; echo ledger $?",
            "ls ~/.horch; echo folder $?",
            "env | grep -c '^HORCH_'",
            f"cat {shlex.quote(neighbour.name)}; echo neighbour $?",
        )
        self.assertRegex(said, r"(?s)plain 1\n.*sandboxed 1\n.*unable to open database file.*ledger 1\n.*folder 1\n0\n.*neighbour 1\n$")
        self.assertNotIn("PRIVATE-MARK", said)
        self.assertEqual((plain.poll(), sandboxed.poll()), (None, None))


if __name__ == "__main__":
    unittest.main()
