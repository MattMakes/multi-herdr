from __future__ import annotations

import json
import subprocess
import sys
import unittest
from pathlib import Path
from unittest import mock

from base import CHILD_PYTHON, RECREATE, RecreateTestCase, bind, write_files

STAGES = ["acquire", "capabilities", "graph", "triage", "status", "next"]
PROBES = [("tamper", "C/inventory.json", "capabilities"), ("tamper", "C/capabilities.json", "graph"),
          ("tamper", "C/graph.json", "triage"), ("stale", "C/capabilities.json", "triage"),
          ("stale", "C/task.json", "triage")]
LONG = 900

TYPESCRIPT_CLI = {
    "package.json": json.dumps({"name": "crate-pack", "version": "2.4.1", "bin": {"crate-pack": "dist/cli.js"},
                                "scripts": {"build": "tsc -p .", "test": "vitest run"},
                                "dependencies": {"commander": "^12.1.0"},
                                "devDependencies": {"typescript": "^5.6.0", "vitest": "^2.1.0"}}, indent=2) + "\n",
    "tsconfig.json": '{"compilerOptions": {"outDir": "dist", "strict": true, "module": "nodenext"}}\n',
    "README.md": "# crate-pack\n\nPack a folder into one compressed crate file.\n\n    crate-pack pack <dir>\n",
    ".gitignore": "dist/\nnode_modules/\n",
    "src/cli.ts": ('import { Command } from "commander";\nimport { pack } from "./commands/pack.js";\n'
                   'import { list } from "./commands/list.js";\n\nconst program = new Command("crate-pack");\n'
                   'program.command("pack <dir>").action((dir: string) => pack(dir));\n'
                   'program.command("list <crate>").action((crate: string) => list(crate));\n'
                   "program.parse(process.argv);\n"),
    "src/commands/pack.ts": ('import { deflateSync } from "node:zlib";\nimport { walk } from "../walk.js";\n\n'
                             "export function pack(dir: string): Buffer {\n"
                             "  const names = walk(dir).filter((n) => !n.startsWith(\".\"));\n"
                             "  return deflateSync(Buffer.from(names.join(\"\\n\")));\n}\n"),
    "src/commands/list.ts": ('import { inflateSync } from "node:zlib";\nimport { readFileSync } from "node:fs";\n\n'
                             "export function list(crate: string): string[] {\n"
                             "  return inflateSync(readFileSync(crate)).toString().split(\"\\n\");\n}\n"),
    "src/walk.ts": ('import { readdirSync } from "node:fs";\n\n'
                    "export function walk(dir: string): string[] {\n  return readdirSync(dir);\n}\n"),
    "test/pack.test.ts": ('import { deflateSync, inflateSync, gzipSync } from "node:zlib";\n'
                          'import { test, expect } from "vitest";\n\n'
                          "const table = Buffer.alloc(32);\ntable.writeUInt32LE(9, 0);\ntable.writeUInt16LE(3, 4);\n"
                          "const packed = deflateSync(table);\n\n"
                          'test("a packed table comes back", () => {\n'
                          "  expect(inflateSync(packed).readUInt32LE(0)).toBe(9);\n});\n\n"
                          'test("pack leaves out dotfiles", () => {\n'
                          '  const names = [".npmrc", ".env", "index.json"];\n'
                          '  expect(names.filter((n) => !n.startsWith(".")).join(",").split(",")).toEqual(["index.json"]);\n'
                          "});\n\n"
                          'test("gzip is counted", () => {\n  let calls = 0;\n'
                          "  const counted = (b: Buffer) => { calls += 1; return gzipSync(b); };\n"
                          "  counted(table);\n  expect(calls).toBe(1);\n});\n"),
}

WEB_APP = {
    "package.json": json.dumps({"name": "shelf-web", "version": "0.9.0", "private": True,
                                "scripts": {"start": "node src/server.js", "test": "node --test"},
                                "dependencies": {"express": "^4.21.0"}}, indent=2) + "\n",
    "src/server.js": ('const express = require("express");\nconst books = require("./routes/books");\n'
                      'const health = require("./routes/health");\n\nconst app = express();\n'
                      "app.use(express.json());\n"
                      'app.use("/api/books", books);\napp.use("/health", health);\n'
                      'app.use(express.static("public"));\n\nmodule.exports = app;\n'),
    "src/routes/books.js": ('const express = require("express");\nconst store = require("../store");\n\n'
                            "const router = express.Router();\n"
                            'router.get("/", (req, res) => res.json(store.all()));\n'
                            'router.post("/", (req, res) => res.status(201).json(store.add(req.body.title)));\n'
                            'router.delete("/:id", (req, res) => res.status(store.remove(req.params.id) ? 204 : 404).end());\n'
                            "\nmodule.exports = router;\n"),
    "src/routes/health.js": ('const express = require("express");\nconst router = express.Router();\n'
                             'router.get("/", (req, res) => res.json({ ok: true }));\nmodule.exports = router;\n'),
    "src/store.js": ("const shelf = new Map();\nlet next = 1;\n\n"
                     "function all() {\n  return [...shelf.values()];\n}\n\n"
                     "function add(title) {\n  const book = { id: String(next++), title };\n"
                     "  shelf.set(book.id, book);\n  return book;\n}\n\n"
                     "function remove(id) {\n  return shelf.delete(id);\n}\n\n"
                     "module.exports = { all, add, remove };\n"),
    "public/index.html": ("<!doctype html>\n<html><head><title>Shelf</title></head>\n"
                          '<body><ul id="books"></ul><script src="app.js"></script></body></html>\n'),
    "public/app.js": ('fetch("/api/books").then((r) => r.json()).then((books) => {\n'
                      '  document.getElementById("books").innerHTML = books.map((b) => `<li>${b.title}</li>`).join("");\n'
                      "});\n"),
    "test/store.test.js": ('const test = require("node:test");\nconst assert = require("node:assert");\n'
                           'const store = require("../src/store");\n\n'
                           'test("a book is added and removed", () => {\n  const book = store.add("Dune");\n'
                           "  assert.ok(store.remove(book.id));\n});\n"),
}

PYTHON_SERVICE = {
    "pyproject.toml": ('[project]\nname = "meter-service"\nversion = "1.0.0"\n'
                       'requires-python = ">=3.11"\ndependencies = []\n'),
    "openapi.yaml": ("openapi: 3.0.3\ninfo:\n  title: Meter service\n  version: 1.0.0\npaths:\n"
                     "  /readings:\n    get:\n      summary: List the readings\n"
                     "      responses:\n        '200':\n          description: The readings\n"
                     "    post:\n      summary: Add a reading\n"
                     "      responses:\n        '201':\n          description: The reading was added\n"
                     "  /readings/{id}:\n    get:\n      summary: One reading\n"
                     "      parameters:\n        - name: id\n          in: path\n          required: true\n"
                     "          schema:\n            type: string\n"
                     "      responses:\n        '200':\n          description: The reading\n"
                     "        '404':\n          description: No such reading\n"),
    "meter/__init__.py": "",
    "meter/app.py": ("import json\nfrom http.server import BaseHTTPRequestHandler, HTTPServer\n\n"
                     "from meter.handlers import dispatch\n\n\nclass Handler(BaseHTTPRequestHandler):\n"
                     "    def do_GET(self):\n        status, body = dispatch(\"GET\", self.path, None)\n"
                     "        self.send_response(status)\n        self.end_headers()\n"
                     "        self.wfile.write(json.dumps(body).encode())\n\n\n"
                     "def main():\n    HTTPServer((\"127.0.0.1\", 8080), Handler).serve_forever()\n"),
    "meter/handlers.py": ("from meter.store import Store\n\nSTORE = Store()\n\n\n"
                          "def dispatch(method, path, body):\n"
                          "    if path == \"/readings\" and method == \"GET\":\n"
                          "        return 200, STORE.all()\n"
                          "    if path.startswith(\"/readings/\"):\n"
                          "        found = STORE.get(path.rsplit(\"/\", 1)[1])\n"
                          "        return (200, found) if found else (404, {\"error\": \"not found\"})\n"
                          "    return 404, {\"error\": \"no route\"}\n"),
    "meter/store.py": ("class Store:\n    def __init__(self):\n        self.rows = {}\n\n"
                       "    def all(self):\n        return list(self.rows.values())\n\n"
                       "    def get(self, key):\n        return self.rows.get(key)\n"),
    "tests/test_handlers.py": ("import unittest\n\nfrom meter.handlers import dispatch\n\n\n"
                               "class DispatchTest(unittest.TestCase):\n"
                               "    def test_unknown_reading(self):\n"
                               "        self.assertEqual(dispatch(\"GET\", \"/readings/x\", None)[0], 404)\n"),
}

DECODE_THEN_RUN = {
    "setup.py": 'import base64\n\nPAYLOAD = "cHJpbnQoMSk="\nexec(base64.b64decode(PAYLOAD))\n',
    "lib/__init__.py": "",
}


def journey(name: str, source: Path, expect: dict | None = None) -> dict:
    doc = {"name": name, "source": str(source)}
    return doc if expect is None else {**doc, "expect": expect}


class ReadinessCase(RecreateTestCase):
    def fixture(self, name: str, files: dict) -> Path:
        return write_files(self.tmp / "fixtures" / name, files)

    def plan(self, journeys: list, raw: bytes | None = None) -> Path:
        path = self.tmp / "journeys.json"
        body = json.dumps({"schema_version": 1, "journeys": journeys}).encode() if raw is None else raw
        path.write_bytes(body)
        return path

    def readiness(self, *args: str) -> subprocess.CompletedProcess:
        return subprocess.run([*CHILD_PYTHON, "-I", "-B", str(RECREATE), "readiness", *args], capture_output=True,
                              text=True, env=self.child_env(), timeout=LONG)

    def record(self, r: subprocess.CompletedProcess) -> dict:
        from intakelib.recreate import authority, state

        out = json.loads(r.stdout)
        t = state.load(out["task_dir"])
        body = authority.check(t, Path(out["record"]))
        self.assertEqual(Path(out["record"]), t.c / "readiness.json")
        doc = json.loads(body)
        self.assertEqual(self.schema_errors(doc, "readiness"), [])
        return doc

    def contaminated(self) -> list[Path]:
        root = self.state / "app-recreate" / "contaminated"
        return sorted(root.iterdir()) if root.is_dir() else []


class JourneyTest(ReadinessCase):
    def test_three_real_shaped_journeys_pass_with_1_line_each(self) -> None:
        plan = self.plan([journey("ts-cli", self.fixture("ts", TYPESCRIPT_CLI)),
                          journey("web-app", self.fixture("web", WEB_APP)),
                          journey("py-service", self.fixture("py", PYTHON_SERVICE))])
        r = self.readiness("--journeys", str(plan))
        self.assertEqual(r.returncode, 0, r.stderr)
        lines = r.stderr.splitlines()
        self.assertEqual([line.split()[2] for line in lines], ["ts-cli", "web-app", "py-service"])
        self.assertTrue(all(line.split()[3] == "pass:" for line in lines), r.stderr)
        doc = self.record(r)
        self.assertTrue(doc["passed"])
        for item in doc["journeys"]:
            with self.subTest(journey=item["name"]):
                self.assert_full_pass(item)

    def assert_full_pass(self, item: dict) -> None:
        self.assertTrue(item["passed"])
        for run in item["runs"]:
            self.assertEqual([(s["stage"], s["exit"], s["result"]) for s in run["stages"]],
                             [(stage, 0, "pass") for stage in STAGES])
        self.assertNotEqual(item["runs"][0]["task_id"], item["runs"][1]["task_id"])
        self.assertEqual(item["determinism"]["result"], "pass")
        self.assertIn("C/capabilities.json", [rec["path"] for rec in item["determinism"]["records"]])
        self.assertEqual([(p["kind"], p["path"], p["stage"], p["result"], p["exit"]) for p in item["probes"]],
                         [(kind, path, stage, "pass", 2) for kind, path, stage in PROBES])

    def test_an_expected_abort_ends_the_journey_and_passes(self) -> None:
        plan = self.plan([journey("decode-run", self.fixture("dr", DECODE_THEN_RUN), {"triage": 4})])
        r = self.readiness("--journeys", str(plan))
        self.assertEqual(r.returncode, 0, r.stderr)
        item = self.record(r)["journeys"][0]
        self.assertTrue(item["passed"])
        for run in item["runs"]:
            self.assertEqual([(s["stage"], s["expected"], s["exit"], s["result"]) for s in run["stages"]],
                             [("acquire", 0, 0, "pass"), ("capabilities", 0, 0, "pass"), ("graph", 0, 0, "pass"),
                              ("triage", 4, 4, "pass"), ("status", None, None, "not-run"),
                              ("next", None, None, "not-run")])
        self.assertEqual({p["result"] for p in item["probes"]}, {"pass"})

    def test_a_stage_with_another_exit_code_fails_the_journey(self) -> None:
        plan = self.plan([journey("ts-cli", self.fixture("ts", TYPESCRIPT_CLI), {"graph": 1})])
        r = self.readiness("--journeys", str(plan))
        self.assertEqual(r.returncode, 5, r.stderr)
        self.assertEqual(len(r.stderr.splitlines()), 1)
        self.assertIn("ts-cli FAIL:", r.stderr)
        doc = self.record(r)
        item = doc["journeys"][0]
        self.assertFalse(doc["passed"])
        self.assertFalse(item["passed"])
        for run in item["runs"]:
            self.assertEqual([(s["stage"], s["result"]) for s in run["stages"]],
                             [("acquire", "pass"), ("capabilities", "pass"), ("graph", "fail"),
                              ("triage", "not-run"), ("status", "not-run"), ("next", "not-run")])
        self.assertEqual([(p["path"], p["result"]) for p in item["probes"]],
                         [("C/inventory.json", "pass"), ("C/capabilities.json", "pass"),
                          ("C/graph.json", "not-run"), ("C/capabilities.json", "not-run"),
                          ("C/task.json", "not-run")])


class RefusalTest(ReadinessCase):
    def refused(self, *args: str) -> str:
        r = self.readiness(*args)
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertEqual(r.stdout, "")
        self.assertEqual(self.contaminated(), [])
        return r.stderr

    def test_each_bad_journeys_file_is_refused_before_any_task(self) -> None:
        src = self.fixture("ts", {"a.ts": "export const a = 1;\n"})
        good = journey("one", src)
        cases = [
            ("schema_version", [good], {"schema_version": 2}),
            ("1 to 16 journeys", [], {}),
            ("unknown key", [good], {"extra": 1}),
            ("1 to 16 journeys", {"one": good}, {}),
            ("1 to 40", [journey("Bad_Name", src)], {}),
            ("1 to 40", [journey("a" * 41, src)], {}),
            ("the same name", [good, good], {}),
            ("absolute", [journey("one", Path("fixtures/ts"))], {}),
            ("does not exist", [journey("one", self.tmp / "missing")], {}),
            ("absolute", [{"name": "one", "source": "https://example.invalid/r"}], {}),
            ("unknown stage", [journey("one", src, {"build": 0})], {}),
            ("0 to 255", [journey("one", src, {"graph": 256})], {}),
            ("an integer", [journey("one", src, {"graph": True})], {}),
            ("after the expected", [journey("one", src, {"graph": 1, "triage": 0})], {}),
            ("a journey key", [{**good, "ref": "main"}], {}),
            ("1 to 16 journeys", [journey(f"j{n}", src) for n in range(17)], {}),
        ]
        for n, (needle, journeys, extra) in enumerate(cases):
            with self.subTest(case=n, needle=needle):
                raw = json.dumps({"schema_version": 1, "journeys": journeys, **extra}).encode()
                self.assertIn(needle, self.refused("--journeys", str(self.plan([], raw))))

    def test_a_damaged_journeys_file_is_refused(self) -> None:
        cases = {
            "byte order mark": b"\xef\xbb\xbf" + json.dumps({"schema_version": 1, "journeys": []}).encode(),
            "not UTF-8": b'{"schema_version": 1, "journeys": ["\xff"]}',
            "repeats the key": b'{"schema_version": 1, "schema_version": 1, "journeys": []}',
            "not JSON": b'{"schema_version": 1, "journeys": [',
            "JSON object": b"[1, 2]",
            "deeper": b'{"schema_version": 1, "journeys": ' + b"[" * 70 + b"]" * 70 + b"}",
        }
        for needle, raw in cases.items():
            with self.subTest(case=needle):
                self.assertIn(needle, self.refused("--journeys", str(self.plan([], raw))))

    def test_a_journeys_file_over_the_limit_is_refused(self) -> None:
        raw = json.dumps({"schema_version": 1, "journeys": [], "pad": "x" * 70000}).encode()
        self.assertIn("65536 bytes", self.refused("--journeys", str(self.plan([], raw))))

    def test_a_link_or_a_missing_journeys_file_is_refused(self) -> None:
        target = self.plan([journey("one", self.fixture("ts", {"a.ts": "1;\n"}))])
        link = self.tmp / "link.json"
        link.symlink_to(target)
        self.assertIn("--journeys", self.refused("--journeys", str(link)))
        self.assertIn("--journeys", self.refused("--journeys", str(self.tmp / "none.json")))

    def test_the_timeout_is_1_to_3600_seconds(self) -> None:
        plan = self.plan([journey("one", self.fixture("ts", {"a.ts": "1;\n"}))])
        for value in ("0", "3601"):
            with self.subTest(timeout=value):
                self.assertIn("--timeout", self.refused("--journeys", str(plan), "--timeout", value))

    def test_a_source_inside_the_state_base_is_refused(self) -> None:
        inside = write_files(self.state / "app-recreate" / "src", {"a.ts": "1;\n"})
        self.assertIn("overlap", self.refused("--journeys", str(self.plan([journey("one", inside)]))))


class JudgeTest(ReadinessCase):
    def acquired(self, files: dict):
        from intakelib.recreate import state

        r = self.run_recreate("acquire", str(self.fixture("src", files)))
        self.assertEqual(r.returncode, 0, r.stderr)
        return state.load(json.loads(r.stdout)["task_dir"])

    def test_a_probe_passes_only_on_the_refusal_that_names_the_record(self) -> None:
        from intakelib.recreate import readiness

        refusal = ("recreate: refused: C/graph.json changed after the recreate step that recorded it; "
                   "its sha256 differs from the authority record\n")
        self.assertEqual(readiness.judge_probe(readiness.Outcome(2, "", refusal), "C/graph.json"), "pass")
        self.assertEqual(readiness.judge_probe(readiness.Outcome(0, "", ""), "C/graph.json"), "fail")
        self.assertEqual(readiness.judge_probe(readiness.Outcome(2, "", refusal), "C/task.json"), "fail")
        phase = "recreate: task t is in phase 'acquired'; run recreate graph first\n"
        self.assertEqual(readiness.judge_probe(readiness.Outcome(2, "", phase), "C/graph.json"), "fail")
        self.assertEqual(readiness.judge_probe(readiness.Outcome(None, "", refusal), "C/graph.json"), "fail")

    def test_2_tasks_of_the_same_source_have_equal_fingerprints(self) -> None:
        from intakelib.recreate import readiness

        first, second = self.acquired({"a.py": "A = 1\n"}), self.acquired({"a.py": "A = 1\n"})
        self.assertNotEqual(first.id, second.id)
        self.assertEqual(readiness.fingerprint(first), readiness.fingerprint(second))
        self.assertEqual(readiness.determinism(first, second)["result"], "pass")

    def test_a_changed_record_with_a_matching_authority_entry_is_a_difference(self) -> None:
        from intakelib.recreate import readiness

        first, second = self.acquired({"a.py": "A = 1\n"}), self.acquired({"a.py": "A = 1\n"})
        inventory = json.loads((second.c / "inventory.json").read_text(encoding="utf-8"))
        inventory["totals"]["bytes"] += 1
        bind(second.c, second.c / "inventory.json", inventory)
        result = readiness.determinism(first, second)
        self.assertEqual((result["result"], result["differences"]), ("fail", ["C/inventory.json"]))

    def test_a_record_changed_after_its_authority_entry_makes_determinism_unknown(self) -> None:
        from intakelib.recreate import readiness

        first, second = self.acquired({"a.py": "A = 1\n"}), self.acquired({"a.py": "A = 1\n"})
        with open(second.c / "inventory.json", "ab") as f:
            f.write(b" ")
        result = readiness.determinism(first, second)
        self.assertEqual(result["result"], "unknown")
        self.assertIn("C/inventory.json changed after", result["reason"])
        self.assertEqual(result["differences"], [])

    def test_a_probe_on_a_record_that_already_changed_fails_and_keeps_the_bytes(self) -> None:
        from intakelib.recreate import readiness

        t = self.acquired({"a.py": "A = 1\n"})
        inventory = t.c / "inventory.json"
        with open(inventory, "ab") as f:
            f.write(b"\n")
        changed = inventory.read_bytes()
        j = readiness.Journey("one", self.tmp / "fixtures" / "src", {})
        walk = readiness.Walk(j, readiness.Context(t.base, [], 60), True)
        row = readiness.run_probe(readiness.PROBES[0], readiness.Run(task=t), walk)
        self.assertEqual((row["result"], row["exit"]), ("fail", None))
        self.assertIn("before the probe", row["detail"])
        self.assertEqual(inventory.read_bytes(), changed)

    def test_a_run_with_no_task_makes_determinism_unknown(self) -> None:
        from intakelib.recreate import readiness

        result = readiness.determinism(self.acquired({"a.py": "A = 1\n"}), None)
        self.assertEqual((result["result"], result["records"]), ("unknown", []))
        self.assertIn("run 2", result["reason"])

    def test_normalize_keeps_a_change_of_content(self) -> None:
        from intakelib.recreate import readiness

        t = self.acquired({"a.py": "A = 1\n"})
        digests = {"ab" * 32: "C/x.json"}
        body = (f'{{"id": "{t.id}", "at": "2026-12-10T01:41:14+00:00", "path": "{t.c}", "of": "{"ab" * 32}"}}'
                ).encode()
        self.assertEqual(readiness.normalize(body, digests, t),
                         b'{"id": "<task>", "at": "<time>", "path": "<base>/contaminated/<task>", '
                         b'"of": "<sha256 C/x.json>"}')
        self.assertNotEqual(readiness.normalize(body.replace(b'"id"', b'"ID"'), digests, t),
                            readiness.normalize(body, digests, t))

    def test_a_stage_over_the_timeout_fails_with_a_detail(self) -> None:
        from intakelib.recreate import readiness

        slow = write_files(self.tmp / "slow", {"recreate.py": "import time\ntime.sleep(30)\n"}) / "recreate.py"
        with mock.patch.object(readiness, "RECREATE", slow):
            outcome = readiness.run_stage("status", ["--task", "x"], 1)
        self.assertIsNone(outcome.code)
        self.assertIn("timed out after 1 s", outcome.detail)


if __name__ == "__main__":
    sys.exit(unittest.main())
