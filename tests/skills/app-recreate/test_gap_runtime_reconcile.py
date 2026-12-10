from __future__ import annotations

import argparse
import contextlib
import hashlib
import io
import json
import sys
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

from base import RecreateTestCase, bind, write_files  # noqa: E402

APP = {
    "web/app.js": "export const start = 1;\n",
    "web/cart.js": "export const cart = 2;\n",
    "web/legacy.js": "export const old = 3;\n",
    "web/util/index.js": "export const util = 4;\n",
    "server/main.py": "import server.db\n",
    "server/db.py": "X = 1\n",
    "tests/test_db.py": "import server.db\n",
}
BUNDLE = "w-b000000000000001"
LIVE = "w-a000000000000001"
RUN = "r-c000000000000001"
BX1 = "1" * 64
BX2 = "2" * 64
OTHER = "f" * 64
MAIN = ["/usr/bin/python3", "src/server/main.py"]


def sha(text: str) -> str:
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def script(seq: int, digest: str, names: list[str] | None = None, status: str = "decoded",
           modules: list[str] | None = None, originals: list[str] | None = None) -> dict:
    summary = None if names is None else {
        "sources": [{"name": n, "clamped": False, "has_content": False, "segments": 1, "generated_chars": 1}
                    for n in names], "names": 0, "segments": len(names), "lines": 1}
    return {"seq": seq, "step": 0, "url": f"https://shop.example.invalid/{seq}.js",
            "path": f"runs/{LIVE}/scripts/{digest}.js", "sha256": digest, "bytes": 10, "verified": True,
            "body_redacted": False, "cdp_hash": None,
            "source_map": {"status": status, "url": None, "error": None, "summary": summary},
            "modules": {"modules": [{"id": m, "imports": []} for m in modules or []], "entries": []},
            "originals": [{"name": "x", "path": f"runs/{LIVE}/scripts/{o}.src", "sha256": o, "bytes": 1,
                           "verified": True} for o in originals or []]}


def args(c: Path, full: bool = False) -> argparse.Namespace:
    return argparse.Namespace(task=str(c), json=full)


class RuntimeReconcileTest(RecreateTestCase):
    def acquired(self, files: dict[str, str] | None = None) -> Path:
        app = write_files(self.tmp / f"app-{len(list(self.tmp.glob('app-*')))}", files or APP)
        return Path(self.ok("acquire", str(app))["task_dir"])

    def capture(self, c: Path, cid: str, source: str, scripts: list[dict], **over) -> Path:
        doc = {"capture_id": cid, "task_id": c.name, "created": "2026-01-01T00:00:00Z", "source": source,
               "origins": [], "redaction": {"redacted": True, "count": 0, "kinds": {}}, "navigations": [],
               "dom": [], "console": [], "storage": {"seeded": None, "snapshots": []}, "http": [],
               "websocket": [], "screenshots": [], "scripts": scripts,
               "routes": {"discovered": [], "reached": []}, "coverage_unknowns": [], "excluded": 0,
               "dropped": 0, **over}
        path = c / "runs" / cid / "capture.json"
        path.parent.mkdir(parents=True, exist_ok=True)
        return bind(c, path, doc)

    def run_record(self, c: Path, rid: str, argv: list[str], status: str = "exited",
                   workdir: str = "quarantine") -> Path:
        stream = {"bytes": 0, "truncated": False, "tail": "", "redaction": "done"}
        doc = {"run_id": rid, "task_id": c.name, "mode": "direct", "plan": None, "plan_sha256": None,
               "argv": argv, "workdir": workdir, "sandbox": "sandbox-exec", "loopback_ports": [],
               "timeout_seconds": 10, "max_output_bytes": 4096, "started": "2026-01-01T00:00:00Z",
               "ended": "2026-01-01T00:00:01Z", "status": status, "exit_code": 0,
               "stdout": {"path": "stdout.log", **stream}, "stderr": {"path": "stderr.log", **stream},
               "cleanup": {"status": "clean", "signals": [], "swept": 0, "survivors": 0, "error": None}}
        path = c / "runs" / rid / "run.json"
        path.parent.mkdir(parents=True, exist_ok=True)
        return bind(c, path, doc)

    def standard(self, c: Path, **live) -> None:
        self.capture(c, BUNDLE, "bundle", [
            script(1, BX1, ["webpack://app/./web/app.js", "../web/cart.js"]),
            script(2, BX2, ["web/legacy.js"])])
        self.capture(c, LIVE, "live", [script(1, BX1, ["webpack://app/./web/app.js", "../web/cart.js"])], **live)
        self.run_record(c, RUN, MAIN)

    def reconcile(self, c: Path) -> dict:
        r = self.run_recreate("runtime-reconcile", "--task", str(c), "--json")
        self.assertEqual(r.returncode, 0, r.stderr)
        doc = json.loads(r.stdout)
        self.assertEqual(self.schema_errors(doc, "runtime-reconcile"), [])
        return doc

    def refused(self, c: Path, needle: str) -> None:
        r = self.run_recreate("runtime-reconcile", "--task", str(c))
        self.assertEqual(r.returncode, 2, r.stdout)
        self.assertIn(needle, r.stderr)
        self.assertFalse((c / "runtime-reconcile.json").exists())

    @staticmethod
    def files(doc: dict) -> dict[str, dict]:
        return {f["path"]: f for f in doc["files"]}

    @staticmethod
    def bundles(doc: dict) -> dict[str, dict]:
        return {b["sha256"]: b for b in doc["bundle_scripts"]}

    def test_each_known_file_gets_its_state_and_its_evidence(self):
        c = self.acquired()
        self.standard(c)
        files = self.files(self.reconcile(c))
        self.assertEqual(sorted(files), ["server/db.py", "server/main.py", "web/app.js", "web/cart.js",
                                         "web/legacy.js", "web/util/index.js"])
        states = {p: f["state"] for p, f in files.items()}
        self.assertEqual(states, {"server/db.py": "never_seen", "server/main.py": "loaded", "web/app.js": "loaded",
                                  "web/cart.js": "loaded", "web/legacy.js": "bundled_only",
                                  "web/util/index.js": "never_seen"})
        self.assertIn({"input": RUN, "side": "runtime", "how": "argv"}, files["server/main.py"]["evidence"])
        self.assertIn({"input": LIVE, "side": "runtime", "how": "name"}, files["web/app.js"]["evidence"])
        self.assertEqual(files["web/legacy.js"]["evidence"], [{"input": BUNDLE, "side": "bundle", "how": "name"}])

    def test_only_a_bundled_file_that_no_web_run_loaded_is_a_dead_code_candidate(self):
        c = self.acquired()
        self.standard(c)
        doc = self.reconcile(c)
        files = self.files(doc)
        self.assertEqual((files["web/legacy.js"]["dead_candidate"], files["web/legacy.js"]["unknown_reason"]),
                         (True, None))
        self.assertEqual((files["web/app.js"]["dead_candidate"], files["web/app.js"]["unknown_reason"]),
                         (False, None))
        self.assertEqual((files["server/db.py"]["dead_candidate"], files["server/db.py"]["unknown_reason"]),
                         (None, "not-in-bundle"))
        self.assertEqual(doc["summary"]["dead_candidates"], 2)
        self.assertEqual(doc["gaps"], [])

    def test_a_bundle_script_is_loaded_only_when_a_web_run_has_its_digest(self):
        c = self.acquired()
        self.standard(c)
        bundles = self.bundles(self.reconcile(c))
        self.assertEqual((bundles[BX1]["state"], bundles[BX1]["dead_candidate"]), ("loaded", False))
        self.assertEqual((bundles[BX2]["state"], bundles[BX2]["dead_candidate"]), ("bundled_only", True))
        self.assertEqual(bundles[BX2]["captures"], [BUNDLE])

    def test_the_digest_of_a_file_or_of_a_map_original_matches_it(self):
        c = self.acquired()
        self.capture(c, LIVE, "live", [script(1, sha(APP["web/cart.js"]), status="none"),
                                       script(2, OTHER, [], originals=[sha(APP["web/legacy.js"])])])
        files = self.files(self.reconcile(c))
        self.assertEqual(files["web/cart.js"]["evidence"], [{"input": LIVE, "side": "runtime", "how": "sha256"}])
        self.assertEqual(files["web/legacy.js"]["evidence"], [{"input": LIVE, "side": "runtime", "how": "original"}])

    def test_a_name_of_2_files_is_ambiguous_and_no_candidate(self):
        c = self.acquired({**APP, "lib/index.js": "export const lib = 5;\n"})
        self.capture(c, BUNDLE, "bundle", [script(1, BX2, ["lib/index.js", "web/util/index.js"])])
        self.capture(c, LIVE, "live", [script(1, OTHER, ["index.js"])])
        files = self.files(self.reconcile(c))
        for path in ("lib/index.js", "web/util/index.js"):
            self.assertEqual((files[path]["state"], files[path]["dead_candidate"], files[path]["unknown_reason"]),
                             ("ambiguous", None, "ambiguous"))

    def test_an_opaque_module_id_names_nothing_and_its_script_is_unmatched(self):
        c = self.acquired()
        self.capture(c, BUNDLE, "bundle", [script(1, BX2, ["web/legacy.js"])])
        self.capture(c, LIVE, "live", [script(3, OTHER, status="none", modules=["12", "web/cart.js"]),
                                       script(4, BX1, status="none", modules=["7"])])
        doc = self.reconcile(c)
        files = self.files(doc)
        self.assertEqual(files["web/cart.js"]["state"], "loaded")
        self.assertEqual(doc["unmatched_runtime"], [{"capture_id": LIVE, "seq": 4, "sha256": BX1, "bytes": 10,
                                                     "attributed": False, "unmatched_names": 0}])
        self.assertIn({"input": LIVE, "kind": "attribution", "reason": "unattributed-script"}, doc["gaps"])

    def test_an_unmatched_script_blocks_file_candidates_but_not_bundle_candidates(self):
        c = self.acquired()
        self.standard(c)
        self.capture(c, "w-a000000000000002", "har", [script(1, OTHER, status="none")])
        doc = self.reconcile(c)
        self.assertEqual((self.files(doc)["web/legacy.js"]["dead_candidate"],
                          self.files(doc)["web/legacy.js"]["unknown_reason"]), (None, "attribution-gap"))
        self.assertTrue(self.bundles(doc)[BX2]["dead_candidate"])

    def test_a_source_name_that_names_no_file_is_reported_as_code_with_no_static_entry(self):
        c = self.acquired()
        self.capture(c, LIVE, "live", [script(1, OTHER, ["web/app.js", "web/gone.js", "web/also-gone.js"])])
        doc = self.reconcile(c)
        self.assertEqual(doc["unmatched_runtime"], [{"capture_id": LIVE, "seq": 1, "sha256": OTHER, "bytes": 10,
                                                     "attributed": True, "unmatched_names": 2}])
        self.assertEqual(doc["gaps"], [])

    def test_a_capture_gap_makes_every_candidate_unknown(self):
        for over in ({"dropped": 1}, {"lost": 2}, {"failures": [{"what": "dom", "code": "timeout"}]},
                     {"coverage_unknowns": [{"kind": "route", "value": "/x", "reason": "not reached"}]}):
            with self.subTest(over=over):
                c = self.acquired()
                self.standard(c, **over)
                doc = self.reconcile(c)
                self.assertEqual(self.files(doc)["web/legacy.js"]["unknown_reason"], "capture-gap")
                self.assertEqual(self.bundles(doc)[BX2]["unknown_reason"], "capture-gap")
                self.assertEqual(doc["summary"]["dead_candidates"], 0)

    def test_a_map_that_did_not_decode_is_an_attribution_gap(self):
        c = self.acquired()
        self.standard(c)
        self.capture(c, "w-a000000000000002", "live", [script(1, BX1, None, status="unavailable")])
        doc = self.reconcile(c)
        self.assertIn({"input": "w-a000000000000002", "kind": "attribution", "reason": "source-map-missing"},
                      doc["gaps"])
        self.assertEqual(self.files(doc)["web/legacy.js"]["unknown_reason"], "attribution-gap")

    def test_without_a_web_run_no_candidate_exists(self):
        c = self.acquired()
        self.capture(c, BUNDLE, "bundle", [script(1, BX2, ["web/legacy.js"])])
        self.run_record(c, RUN, MAIN)
        doc = self.reconcile(c)
        self.assertEqual(self.files(doc)["web/legacy.js"]["unknown_reason"], "no-web-run")
        self.assertEqual(self.bundles(doc)[BX2]["unknown_reason"], "no-web-run")

    def test_argv_resolves_from_the_workdir_and_from_the_absolute_quarantine(self):
        c = self.acquired()
        self.run_record(c, RUN, ["/usr/bin/python3", "main.py"], workdir="quarantine/src/server")
        self.run_record(c, "r-c000000000000002", ["/usr/bin/python3", str(c / "quarantine" / "src" / "server/db.py"),
                                                  "../escape.py"], workdir="cwd")
        files = self.files(self.reconcile(c))
        self.assertEqual(files["server/main.py"]["state"], "loaded")
        self.assertEqual(files["server/db.py"]["state"], "loaded")

    def test_a_run_that_did_not_launch_shows_nothing_and_is_a_gap(self):
        c = self.acquired()
        self.run_record(c, RUN, MAIN, status="launch_error")
        doc = self.reconcile(c)
        self.assertEqual(self.files(doc)["server/main.py"]["state"], "never_seen")
        self.assertEqual(doc["gaps"], [{"input": RUN, "kind": "run", "reason": "run-not-launched"}])

    def test_the_graph_gives_the_importers_of_each_file(self):
        c = self.acquired()
        self.run_record(c, RUN, MAIN)
        self.assertIsNone(self.files(self.reconcile(c))["server/db.py"]["importers"])
        self.ok("capabilities", "--task", str(c))
        self.assertEqual(self.run_recreate("graph", "--task", str(c)).returncode, 0)
        doc = self.reconcile(c)
        self.assertEqual(self.files(doc)["server/db.py"]["importers"], 1)
        self.assertEqual(self.files(doc)["server/main.py"]["importers"], 0)
        self.assertIsNotNone(doc["inputs"]["graph_sha256"])

    def test_the_record_is_on_c_with_an_authority_entry_and_a_brief_by_default(self):
        from intakelib.recreate import authority, state

        c = self.acquired()
        self.standard(c)
        r = self.run_recreate("runtime-reconcile", "--task", str(c))
        self.assertEqual(r.returncode, 0, r.stderr)
        brief = json.loads(r.stdout)
        self.assertEqual(brief["artifact"], str(c / "runtime-reconcile.json"))
        self.assertEqual(brief["dead_candidates"], 2)
        body = authority.check(state.load(str(c)), c / "runtime-reconcile.json")
        doc = json.loads(body)
        self.assertEqual(doc["task_id"], c.name)
        self.assertEqual([x["capture_id"] for x in doc["inputs"]["captures"]], [LIVE, BUNDLE])
        self.assertIn("recreate runtime-reconcile:", r.stderr)

    def test_a_task_with_no_run_is_refused(self):
        c = self.acquired()
        self.capture(c, BUNDLE, "bundle", [script(1, BX2, ["web/legacy.js"])])
        self.refused(c, "no run to reconcile")

    def test_a_missing_inventory_is_refused(self):
        c = self.acquired()
        self.standard(c)
        (c / "inventory.json").unlink()
        self.refused(c, "inventory.json")

    def test_a_capture_changed_after_its_record_is_refused(self):
        c = self.acquired()
        self.standard(c)
        path = c / "runs" / LIVE / "capture.json"
        path.write_text(path.read_text(encoding="utf-8").replace('"dropped": 0', '"dropped": 0 '), encoding="utf-8")
        self.refused(c, "changed after the recreate step")

    def test_a_capture_without_a_record_is_not_an_input(self):
        c = self.acquired()
        self.run_record(c, RUN, MAIN)
        loose = c / "runs" / LIVE / "capture.json"
        loose.parent.mkdir(parents=True)
        loose.write_text("{}", encoding="utf-8")
        self.assertEqual(self.reconcile(c)["inputs"]["captures"], [])

    def test_damaged_inputs_are_refused(self):
        deep: dict = {}
        node = deep
        for _ in range(70):
            node["x"] = {}
            node = node["x"]
        cases = {"not valid JSON": b"{", "not a JSON object": b"[]", "deeper than": deep,
                 "fails web-capture": {"capture_id": LIVE}}
        for needle, data in cases.items():
            with self.subTest(needle=needle):
                c = self.acquired()
                self.run_record(c, RUN, MAIN)
                path = c / "runs" / LIVE / "capture.json"
                path.parent.mkdir(parents=True, exist_ok=True)
                bind(c, path, data)
                self.refused(c, needle)

    def test_an_input_of_another_task_or_folder_is_refused(self):
        for over, needle in (({"task_id": "20260101-000000-aaaaaa"}, "another task"),
                             ({"capture_id": "w-ffffffffffffffff"}, "its folder")):
            with self.subTest(needle=needle):
                c = self.acquired()
                self.capture(c, LIVE, "live", [], **over)
                self.refused(c, needle)

    def test_the_size_and_count_limits_refuse(self):
        from intakelib.recreate import cmd_runtime_reconcile as cmd
        from intakelib.task import TaskError

        c = self.acquired()
        self.standard(c)
        out = io.StringIO()
        with mock.patch.object(cmd, "MAX_INPUTS", 2), self.assertRaisesRegex(TaskError, "more than 2"):
            cmd.run(args(c))
        with mock.patch.object(cmd, "MAX_INPUT_BYTES", 100), self.assertRaisesRegex(TaskError, "over 100 bytes"):
            cmd.run(args(c))
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(cmd.run(args(c, full=True)), 0)
        self.assertEqual(json.loads(out.getvalue())["summary"]["dead_candidates"], 2)

    def test_names_are_normalized_before_they_match(self):
        from intakelib.recreate import runtime_reconcile as rr

        self.assertEqual(rr.normalize("webpack://app/./web/a.js?v=1#x"), "web/a.js")
        self.assertEqual(rr.normalize("../../web/a.js"), "web/a.js")
        self.assertEqual(rr.normalize("/web/a.js"), "web/a.js")
        self.assertEqual(rr.normalize("a.js"), "a.js")
        self.assertIsNone(rr.normalize("12"))
        self.assertIsNone(rr.normalize("webpack://app/"))


if __name__ == "__main__":
    unittest.main()
