from __future__ import annotations

import json
from pathlib import Path

from base import bind
from intakelib.recreate import app_domain, app_roles, state
from test_gate2_isolation import (BLOCKED, BUILD, EXIT_NOT_PASSED, FAILED, NEEDS_FIX, NO_SANDBOX, RATES_JS, Gate2Case,
                                  sha256)
from test_parallel_roles import (CART, DECISIONS, RECEIPT, SCAFFOLD, SCAFFOLD_FILES, STOCK, WAVE, ParallelRolesTest,
                                 write)

MANIFEST = SCAFFOLD_FILES["pyproject.toml"]


class ScaffoldRolesTest(ParallelRolesTest):
    def brief_sections(self, start: dict) -> tuple[list[str], list[str]]:
        text = Path(start["brief"]).read_text(encoding="utf-8")
        reads = text.split("## Read only these paths\n\n")[1].split("\n\n")[0]
        writes = text.split("## Write only these paths\n\n")[1].split("\n\n")[0]
        return reads.splitlines(), writes.splitlines()


def write_text(path: Path, text: str) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")
    return path


class ScaffoldPlanTest(ScaffoldRolesTest):
    def test_scaffold_unit_exists_after_gate1_approval(self) -> None:
        status = self.status()
        self.assertEqual(status["waves"], [[SCAFFOLD], [CART, STOCK], [RECEIPT]])
        rows = {row["unit"]: row for row in status["units"]}
        self.assertEqual(rows[SCAFFOLD], {"unit": SCAFFOLD, "wave": 0, "depends_on": [], "state": "pending",
                                         "title": None})
        for unit in (CART, STOCK, RECEIPT):
            self.assertIn(SCAFFOLD, rows[unit]["depends_on"])
            self.assertEqual(rows[unit]["wave"], WAVE[unit])

    def test_scaffold_has_no_draft_roles(self) -> None:
        for role in ("analyst", "sanitizer"):
            r = self.cli("spawn", role, "--unit", SCAFFOLD, "--task", self.c)
            self.assertEqual(r.returncode, 2, r.stderr)
        self.assertEqual(self.spawn_calls(), [])

    def test_scaffold_writer_waits_for_the_recorded_contract(self) -> None:
        r = self.cli("spawn", "writer", "--unit", SCAFFOLD, "--task", self.c)
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("contract", r.stderr)

    def test_capability_named_scaffold_is_refused(self) -> None:
        self.approve({**DECISIONS, SCAFFOLD: "build"})
        r = self.cli("status", "--task", self.c)
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("reserved", r.stderr)


class ScaffoldWriterTest(ScaffoldRolesTest):
    def test_scaffold_writer_can_write_k_out(self) -> None:
        self.ready_for_writers()
        start = self.write_scaffold()
        self.assertEqual(self.unit_incidents(SCAFFOLD) + self.task_incidents(), [])
        self.assertEqual(self.unit_states()[SCAFFOLD], "written")
        self.assertEqual(self.next_actions(), [self.scaffold_action("reviewer")])
        reads, writes = self.brief_sections(start)
        self.assertEqual(reads, [f"- {self.k / 'context.json'}", f"- {self.k / 'contract.json'}"])
        self.assertEqual(writes[:2], [f"- {self.k / 'out'}", f"- {self.k / 'units' / SCAFFOLD / 'report.json'}"])

    def test_capability_writer_reads_k_out_and_cannot_write_it(self) -> None:
        self.ready_for_units()
        cart = self.spawn("writer", "--unit", CART)
        reads, writes = self.brief_sections(cart)
        self.assertIn(f"- {self.k / 'out'}", reads)
        self.assertNotIn(f"- {self.k / 'units' / SCAFFOLD / 'out'}", reads)
        self.assertNotIn(f"- {self.k / 'out'}", writes)
        stray = write_text(self.k / "out" / "src" / "app.py", "def main():\n    return 1\n")
        r = self.settle(cart, [self.out(CART), self.report(CART, "writer")])
        self.assertEqual(r.returncode, 12, r.stderr)
        incidents = self.unit_incidents(CART)
        self.assertEqual(len(incidents), 1)
        self.assertIn("K/out/src/app.py", incidents[0]["notes"])
        self.assertEqual(self.task_incidents(), [])
        self.assertTrue(stray.is_file())

    def test_scaffold_writer_cannot_write_a_capability_unit(self) -> None:
        self.ready_for_writers()
        start = self.spawn("writer", "--unit", SCAFFOLD)
        r = self.settle(start, [*self.scaffold_files(), self.scaffold_report("writer"), self.out(CART)])
        self.assertEqual(r.returncode, 12, r.stderr)
        self.assertEqual(len(self.unit_incidents(SCAFFOLD)), 1)

    def test_scaffold_reviewer_cannot_write_k_out(self) -> None:
        self.ready_for_writers()
        self.write_scaffold()
        start = self.spawn("reviewer", "--unit", SCAFFOLD)
        _, writes = self.brief_sections(start)
        self.assertNotIn(f"- {self.k / 'out'}", writes)
        write_text(self.k / "out" / "src" / "app.py", "def main():\n    return 2\n")
        r = self.settle(start, [self.scaffold_report("reviewer", "pass", [])])
        self.assertEqual(r.returncode, 12, r.stderr)
        self.assertIn("K/out/src/app.py", self.unit_incidents(SCAFFOLD)[0]["notes"])

    def test_scaffold_and_capability_clean_roles_do_not_overlap(self) -> None:
        self.ready_for_writers()
        self.spawn("writer", "--unit", SCAFFOLD)
        for role in ("writer", "reviewer"):
            r = self.cli("spawn", role, "--unit", CART, "--task", self.c)
            self.assertEqual(r.returncode, 14, r.stderr)

    def test_capability_writer_blocks_the_scaffold_writer(self) -> None:
        self.ready_for_units()
        self.spawn("writer", "--unit", CART)
        r = self.cli("spawn", "writer", "--unit", SCAFFOLD, "--task", self.c)
        self.assertEqual(r.returncode, 14, r.stderr)

    def test_capability_report_with_an_out_path_is_refused(self) -> None:
        self.ready_for_units()
        cart = self.spawn("writer", "--unit", CART)
        report = self.report(CART, "writer")
        doc = json.loads(report.read_text(encoding="utf-8"))
        doc["changed_files"] = ["out/src/app.py"]
        write(report, doc)
        r = self.settle(cart, [self.out(CART), report])
        self.assertEqual(r.returncode, 12, r.stderr)
        self.assertIn(f"outside units/{CART}/out/", r.stderr)

    def test_capability_fix_list_with_an_out_path_is_refused(self) -> None:
        self.ready_for_writers()
        bind(self.c, self.k / "units" / CART / "fixes.json", {"unit": CART, "fixes": [
            {"file": "out/src/app.py", "lines": [1, 2], "check_kind": "line-run", "rule_id": "CT-LINE-RUN"}]})
        calls = len(self.spawn_calls())
        r = self.cli("spawn", "writer", "--unit", CART, "--fix", "--task", self.c)
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("outside the unit", r.stderr)
        self.assertEqual(len(self.spawn_calls()), calls)

    def test_scaffold_fix_list_names_only_k_out(self) -> None:
        self.ready_for_writers()
        self.write_scaffold()
        fixes = self.k / "units" / SCAFFOLD / "fixes.json"
        bind(self.c, fixes, {"unit": SCAFFOLD, "fixes": [
            {"file": f"units/{CART}/out/src/main.py", "lines": [1, 2], "check_kind": "line-run",
             "rule_id": "CT-LINE-RUN"}]})
        r = self.cli("spawn", "writer", "--unit", SCAFFOLD, "--fix", "--task", self.c)
        self.assertEqual(r.returncode, 2, r.stderr)
        bind(self.c, fixes, {"unit": SCAFFOLD, "fixes": [
            {"file": "out/src/app.py", "lines": [1, 2], "check_kind": "line-run", "rule_id": "CT-LINE-RUN"}]})
        start = self.spawn("writer", "--unit", SCAFFOLD, "--fix")
        reads, _ = self.brief_sections(start)
        self.assertEqual(reads[-1], f"- {fixes}")


class ScaffoldNextTest(ScaffoldRolesTest):
    def test_next_offers_the_scaffold_unit_first(self) -> None:
        self.ready_for_writers()
        self.assertEqual(self.next_actions(), [self.scaffold_action("writer")])
        self.assertEqual(self.unit_states(), {SCAFFOLD: "handed-off", CART: "handed-off", STOCK: "handed-off",
                                              RECEIPT: "handed-off"})
        self.write_scaffold()
        self.review_scaffold("pass")
        self.assertEqual(self.next_actions(), [self.verify_step(SCAFFOLD)])
        self.record(SCAFFOLD, "passed", "2026-12-07T10:30:00+00:00")
        self.assertEqual(self.next_actions(), [self.spawn_action("writer", CART), self.spawn_action("writer", STOCK)])

    def test_capability_units_are_blocked_when_the_scaffold_failed(self) -> None:
        self.ready_for_writers()
        self.write_scaffold()
        for _ in range(3):
            self.review_scaffold("fail")
        self.assertEqual(self.unit_states(), {SCAFFOLD: "failed", CART: "blocked", STOCK: "blocked",
                                              RECEIPT: "blocked"})
        self.assertEqual(self.next_actions(), [self.action("report", None, "report", "--task", str(self.c))])


class ScaffoldGate2Test(Gate2Case):
    def write_scaffold(self, files: dict[str, str]) -> None:
        for rel, text in files.items():
            write(self.k / "out" / rel, text)
        changed = sorted(f"out/{rel}" for rel in files)
        review = write(self.k / "units" / SCAFFOLD / "review.json", {
            "role": "reviewer", "unit": SCAFFOLD, "spec_id": f"spec-{SCAFFOLD}", "status": "complete",
            "changed_files": changed, "verification": [{"argv": ["python3", "-m", "compileall", "."],
                                                        "exit_code": 0}],
            "verdict": "pass", "verdicts": [{"item": "scaffold", "result": "pass"}]})
        self.log_reviewer(SCAFFOLD, sha256(review))

    def scaffold_record(self) -> dict:
        return self.record(SCAFFOLD)

    def test_verify_checks_the_scaffold_first_and_records_its_files(self) -> None:
        self.write_scaffold({"pyproject.toml": MANIFEST})
        code, out = self.verify(env=NO_SANDBOX)
        self.assertEqual([u["unit_id"] for u in out["units"]], sorted([SCAFFOLD, *BUILD]))
        t = state.load(str(self.c))
        verified = {u: app_roles.entry_ns(t, f"C/units/{u}/verify.json") for u in [SCAFFOLD, *BUILD]}
        statuses = {u["unit_id"]: u["status"] for u in out["units"]}
        units = [u for u in BUILD if statuses[u] != "waiting"]
        self.assertNotEqual(units, [])
        self.assertEqual([u for u in units if not verified[u]], [])
        self.assertLess(verified[SCAFFOLD], min(verified[u] for u in units))
        doc = self.scaffold_record()
        self.assertEqual([f["path"] for f in doc["files"]], ["out/pyproject.toml"])
        checks = {c["check"]: c["status"] for c in doc["checks"]}
        self.assertEqual((checks["handoff-integrity"], checks["copied-text"]), ("pass", "pass"))

    def test_verify_skips_the_scaffold_while_k_out_is_empty(self) -> None:
        _, out = self.verify(env=NO_SANDBOX)
        self.assertNotIn(SCAFFOLD, [u["unit_id"] for u in out["units"]])

    def test_a_symlinked_k_out_is_verified_and_does_not_pass(self) -> None:
        (self.k / "out").rmdir()
        (self.k / "out").symlink_to(self.c / "quarantine" / "src")
        _, out = self.verify(env=NO_SANDBOX)
        self.assertIn(SCAFFOLD, [u["unit_id"] for u in out["units"]])
        doc = self.scaffold_record()
        copied = next(c for c in doc["checks"] if c["check"] == "copied-text")
        self.assertEqual(copied["status"], "fail")
        self.assertTrue(any("symlink" in note for note in copied["notes"]), copied["notes"])
        self.assertNotEqual(doc["status"], "passed")
        self.assertEqual(doc["files"], [])

    def test_copied_text_in_the_scaffold_gets_a_fix_list_in_k_out(self) -> None:
        self.write_scaffold({"web/tariff.js": RATES_JS})
        code, _ = self.verify(SCAFFOLD, env=NO_SANDBOX)
        self.assertEqual(code, EXIT_NOT_PASSED)
        self.assertEqual(self.scaffold_record()["status"], NEEDS_FIX)
        fixes = self.fixes(SCAFFOLD)
        self.assertEqual(self.schema_errors(fixes, "unit-fixes"), [])
        self.assertEqual({e["file"] for e in fixes["fixes"]}, {"out/web/tariff.js"})

    def test_failed_scaffold_blocks_every_capability_unit(self) -> None:
        self.write_scaffold({"pyproject.toml": MANIFEST})
        folder = app_domain.incident_folders(state.load(str(self.c)), SCAFFOLD)[0]
        write(folder / "inc-0badf00d.json", {"incident_id": "inc-0badf00d"})
        code, _ = self.verify(env=NO_SANDBOX)
        self.assertEqual(code, EXIT_NOT_PASSED)
        self.assertEqual(self.scaffold_record()["status"], FAILED)
        for unit in BUILD:
            doc = self.record(unit)
            self.assertEqual((doc["status"], doc["blocked_by"]), (BLOCKED, [SCAFFOLD]))
