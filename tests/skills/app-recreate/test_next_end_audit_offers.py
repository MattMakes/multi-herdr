from __future__ import annotations

import errno
import hashlib
import json
import os
import sys
from pathlib import Path
from unittest import mock

from base import APP_SKILL, bind, write_files
from intakelib.recreate import app_audit, app_roles, authority, state
from test_gap_scenario_compare import (CAND_ID, INSIDE, OUTSIDE, REF_ID, TWIN_ID, inside_capture, outside_capture,
                                       run_steps, scenario)
from test_next_verify_audit import T3, Gate2NextCase
from test_parallel_roles import CART, RECEIPT, SCAFFOLD, STOCK, write
from test_standin import ORIGIN, StandinTestCase, capture, clean_transactions, har, scenario_record
from test_triage_gate1 import ENV_COPY_APP, NORMAL_APP, TriageGate1Case, capability

FETCH = (
    "import json, os, sys, urllib.request\n"
    "url = os.environ['RECREATE_STANDIN_URL'] + '/api/todos'\n"
    "rows = json.loads(urllib.request.urlopen(url, timeout=10).read())\n"
    "sys.exit(0 if [r['title'] for r in rows] == ['Buy milk', 'Walk dog'] else 7)\n"
)
HTTP_SEAM = {"seam_id": "todo-api", "kind": "http", "description": "The unit reads its rows over HTTP."}
CAPTURE_FOLDER = "w-0123456789abcdef"


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


class EndStepTest(Gate2NextCase):
    def all_final(self) -> None:
        self.all_reviewed()
        self.clock(T3)
        for unit in (CART, STOCK):
            self.record(unit, "passed", T3)
        self.record(RECEIPT, "failed", T3, fix_iterations=3)

    def report_action(self) -> dict:
        return {"actor": "controller", "step": "report", "unit": None, "wave": None,
                "argv": ["recreate", "report", "--task", str(self.c)]}

    def make_report(self) -> dict:
        r = self.cli("report", "--task", self.c)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        return json.loads((self.c / "report.json").read_text(encoding="utf-8"))

    def test_an_interim_report_does_not_stand_for_the_final_report(self) -> None:
        self.scaffold_passed()
        self.write_unit(STOCK)
        self.review_unit(STOCK, "pass")
        self.clock(T3)
        self.record(STOCK, "passed", T3)
        self.write_unit(CART)
        self.review_unit(CART, "fail")
        self.assertFalse(self.make_report()["final"])
        self.review_unit(CART, "fail")
        self.review_unit(CART, "fail")
        self.assertEqual(self.unit_states(), {SCAFFOLD: "passed", CART: "failed", STOCK: "passed", RECEIPT: "blocked"})
        self.assertEqual(self.next_actions(), [self.report_action()])

    def test_a_staged_export_names_the_destination_of_the_operator(self) -> None:
        self.all_final()
        self.make_report()
        self.manifest("staged-for-operator", str(self.tmp / "elsewhere"))
        self.assertEqual(self.next_actions(), [self.export_action("operator", "--dest", str(self.tmp / "dest"))])

    def test_an_integration_failure_offers_the_export_again(self) -> None:
        self.all_final()
        self.make_report()
        self.manifest("integration-failed")
        self.assertEqual(self.next_actions(), [self.export_action()])

    def test_a_report_file_that_recreate_did_not_build_does_not_open_the_export(self) -> None:
        self.all_final()
        write(self.c / "report.json", {"final": True})
        self.assertEqual(self.next_actions(), [self.report_action()])
        self.make_report()
        self.assertEqual(self.next_actions(), [self.export_action()])

    def test_a_rewritten_final_report_does_not_open_the_export(self) -> None:
        self.all_final()
        doc = self.make_report()
        (self.c / "report.json").write_text(json.dumps(doc, indent=1), encoding="utf-8")
        self.assertEqual(self.next_actions(), [self.report_action()])

    def test_a_report_pair_of_2_generations_does_not_open_the_export(self) -> None:
        self.all_final()
        self.make_report()
        text = (self.c / "report.md").read_text(encoding="utf-8")
        newer = text.replace("Generation: ", "Generation: 0", 1).encode("utf-8")
        authority.record(state.load(str(self.c)), self.c / "report.md", newer)
        self.assertEqual(self.next_actions(), [self.report_action()])
        self.make_report()
        (self.c / "report.md").unlink()
        self.assertEqual(self.next_actions(), [self.report_action()])

    def export_action(self, actor: str = "controller", *dest: str) -> dict:
        return {"actor": actor, "step": "export", "unit": None, "wave": None,
                "argv": ["recreate", "export", "--task", str(self.c), *dest]}

    def manifest_doc(self, status: str, destination: str | None = None) -> dict:
        doc = {"schema_version": 1, "task_id": self.task.id, "status": status,
               "staged": str(self.k / "export-stage" / "tree"), "destination": destination or str(self.tmp / "dest"),
               "units": [CART], "capabilities": [CART], "files": [], "retained": [], "removed": [],
               "integration": {"status": "not-run", "runs": [], "note": "none"}, "commit": None, "branch": None}
        self.assertEqual(self.schema_errors(doc, "export-manifest"), [])
        return doc

    def manifest(self, status: str, destination: str | None = None) -> Path:
        return bind(self.c, self.k / "export-stage" / "export-manifest.json", self.manifest_doc(status, destination))

    def test_an_unrecorded_manifest_does_not_stand_for_a_delivery(self) -> None:
        self.all_final()
        self.make_report()
        write(self.k / "export-stage" / "export-manifest.json", self.manifest_doc("exported"))
        self.assertEqual(self.next_actions(), [self.export_action()])

    def test_compare_reads_the_destination_of_the_operator_decision(self) -> None:
        self.all_final()
        self.make_report()
        self.manifest("exported", str(self.tmp / "elsewhere"))
        self.assertEqual(self.next_actions(), [self.compare_action()])

    def test_report_comes_after_the_last_unit_then_export(self) -> None:
        self.all_final()
        self.assertEqual(self.next_actions(), [self.report_action()])
        self.make_report()
        self.assertEqual(self.next_actions(), [self.export_action()])
        self.manifest("exported")
        self.assertEqual(self.next_actions(), [self.compare_action()])

    def compare_action(self) -> dict:
        return {"actor": "controller", "step": "compare", "unit": None, "wave": None,
                "argv": ["recreate", "compare", str(self.c / "capabilities.json"),
                         str(self.tmp / "dest" / "capabilities.json")],
                "again": "run it again at each new commit of the outside app"}

    def test_compare_is_the_last_row_after_an_export_only(self) -> None:
        self.all_final()
        self.make_report()
        for status in ("staged-for-operator", "integration-failed"):
            with self.subTest(status=status):
                self.manifest(status)
                self.assertNotIn("compare", [a["step"] for a in self.next_actions()])
        self.manifest("exported")
        self.assertEqual(self.next_actions(), [self.compare_action()])
        bind(self.c, self.k / "export-stage" / "export-manifest.json", {"status": "exported", "destination": 7})
        self.assertEqual(self.next_actions(), [self.export_action()])

    def test_a_staged_export_is_an_operator_step(self) -> None:
        self.all_final()
        self.make_report()
        self.manifest("staged-for-operator")
        self.assertEqual(self.next_actions(),
                         [self.export_action("operator", "--dest", str(self.tmp / "dest"))])

    def test_a_new_verify_record_makes_the_report_due_again(self) -> None:
        self.all_final()
        self.make_report()
        self.manifest("exported")
        record = self.record(STOCK, "passed", T3)
        later = (self.c / "report.json").stat().st_mtime_ns + 1_000_000
        os.utime(record, ns=(later, later))
        self.assertEqual(self.next_actions(), [self.report_action()])

    def test_no_report_while_a_unit_is_not_final(self) -> None:
        self.all_reviewed()
        self.clock(T3)
        self.record(CART, "passed", T3)
        self.assertNotIn(self.report_action(), self.next_actions())

    def test_no_export_when_no_unit_passed(self) -> None:
        self.all_reviewed()
        self.clock(T3)
        for unit in (CART, STOCK, RECEIPT):
            self.record(unit, "failed", T3, fix_iterations=3)
        self.make_report()
        self.assertEqual(self.next_actions(), [])


class HttpCase(Gate2NextCase):
    seams = [HTTP_SEAM]

    def write_draft(self, unit: str, review: str) -> Path:
        path = super().write_draft(unit, review)
        if unit == CART:
            spec = json.loads(path.read_text(encoding="utf-8"))
            spec["test_seams"] = self.seams
            write(path, spec)
        return path

    def capture_file(self, folder: str = CAPTURE_FOLDER, transactions: list[dict] | None = None) -> Path:
        data = {**capture(transactions), "task_id": self.task.id}
        prints = json.loads((self.c / "fingerprints.json").read_text(encoding="utf-8"))
        prints["coverage"]["fingerprinted"].append(f"runs/{folder}/capture.json")
        bind(self.c, self.c / "fingerprints.json", prints)
        return bind(self.c, self.c / "runs" / folder / "capture.json", data)

    def build(self, path: Path) -> None:
        r = self.cli("standin", "build", "--task", self.c, "--capture", path)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def sanitize(self) -> None:
        self.settle_ok(self.spawn("sanitizer", "--unit", "standin"), [])

    def publish(self) -> None:
        self.build(self.capture_file())
        self.sanitize()
        r = self.cli("standin", "publish", "--task", self.c)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)


class HttpBriefTest(HttpCase):
    def brief(self, role: str, unit: str) -> str:
        return Path(self.spawn(role, "--unit", unit)["brief"]).read_text(encoding="utf-8")

    def test_a_clean_role_of_an_http_unit_gets_the_standin_command(self) -> None:
        self.ready_for_units()
        self.publish()
        bundle = str(self.k / "standin" / "bundle.json")
        text = self.brief("writer", CART)
        self.assertIn(f"- {bundle}", text.split("## Read only these paths")[1].split("##")[0])
        self.assertIn(f"recreate standin test --bundle {bundle} -- ", text)
        self.assertNotIn(str(self.c), text)
        self.assertNotIn(str(self.d), text)

    def test_a_unit_without_an_http_seam_gets_no_standin_section(self) -> None:
        self.ready_for_units()
        text = self.brief("writer", STOCK)
        role_line = f"- Role file: {APP_SKILL / 'roles' / 'writer.md'}\n"
        self.assertEqual(text.count(role_line), 1)
        self.assertNotIn("standin", text.replace(role_line, ""))


class StandinNextTest(HttpCase):
    def rows(self) -> list[dict]:
        return [s for s in self.next_actions() if s["unit"] == "standin"]

    def row(self, step: str, *argv: str) -> dict:
        return {"actor": "controller", "step": step, "unit": "standin", "wave": None,
                "argv": ["recreate", *argv]}

    def build_row(self, *inputs: str) -> dict:
        return self.row("standin-build", "standin", "build", "--task", str(self.c), *inputs)

    def test_the_standin_rows_lead_from_the_captures_to_the_published_bundle(self) -> None:
        path = self.capture_file()
        self.assertEqual(self.rows(), [])
        self.ready_for_writers()
        self.assertEqual(self.rows(), [self.build_row("--capture", str(path))])
        self.build(path)
        self.assertEqual(self.rows(), [self.row("spawn-sanitizer", "spawn", "sanitizer", "--task", str(self.c),
                                                "--unit", "standin")])
        self.sanitize()
        self.assertEqual(self.rows(), [self.row("standin-publish", "standin", "publish", "--task", str(self.c))])
        r = self.cli("standin", "publish", "--task", self.c)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertEqual(self.rows(), [])
        self.build(self.capture_file("w-fedcba9876543210", clean_transactions()))
        self.assertEqual([r["step"] for r in self.rows()], ["spawn-sanitizer"])

    def test_a_scenario_folder_gives_its_scenario_and_not_its_capture(self) -> None:
        self.ready_for_writers()
        self.capture_file()
        scenario = bind(self.c, self.c / "runs" / CAPTURE_FOLDER / "scenario.json", scenario_record())
        other = self.capture_file("w-fedcba9876543210")
        self.assertEqual(self.rows(), [self.build_row("--scenario", str(scenario), "--capture", str(other))])

    def test_no_standin_row_for_a_seam_that_is_not_http(self) -> None:
        self.seams = [{**HTTP_SEAM, "kind": "cli"}]
        self.capture_file()
        self.ready_for_writers()
        self.assertEqual(self.rows(), [])

    def test_no_standin_row_for_an_http_seam_without_replay(self) -> None:
        self.seams = [{**HTTP_SEAM, "replay": "none"}]
        self.capture_file()
        self.ready_for_writers()
        self.assertEqual(self.rows(), [])


class StandinTestCommandTest(StandinTestCase):
    def standin_test(self, *argv: str):
        return self.run_recreate("standin", "test", "--bundle", str(self.bundle_path), "--no-sandbox", "--", *argv)

    def test_the_command_serves_the_bundle_for_1_test_command(self) -> None:
        self.built()
        r = self.standin_test(sys.executable, "-I", "-c", FETCH)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(json.loads(r.stdout)["exit_code"], 0)

    def test_the_exit_code_of_the_test_command_comes_back(self) -> None:
        self.built()
        r = self.standin_test(sys.executable, "-I", "-c", "import sys; sys.exit(3)")
        self.assertEqual(r.returncode, 3, r.stderr)
        self.assertEqual(json.loads(r.stdout)["exit_code"], 3)

    def test_a_bad_bundle_runs_nothing(self) -> None:
        marker = self.tmp / "ran"
        write(self.bundle_path, {"format": "standin-bundle/1"})
        r = self.standin_test(sys.executable, "-I", "-c", f"open({str(marker)!r}, 'w').close()")
        self.assertEqual(r.returncode, 2)
        self.assertIn("standin-bundle", r.stderr)
        self.assertFalse(marker.exists())

    def test_a_missing_test_command_is_refused(self) -> None:
        self.built()
        r = self.run_recreate("standin", "test", "--bundle", str(self.bundle_path))
        self.assertEqual(r.returncode, 2)

    def test_a_test_command_that_does_not_exist_is_refused(self) -> None:
        self.built()
        r = self.standin_test(str(self.tmp / "no-such-program"))
        self.assertEqual(r.returncode, 2)
        self.assertIn("no-such-program", r.stderr)


class AuditLogTest(TriageGate1Case):
    def audit(self, c: Path, *rows) -> Path:
        path = c / "sweep" / "audit.jsonl"
        lines = [r if isinstance(r, str) else json.dumps(r) for r in rows]
        path.write_text("".join(f"{ln}\n" for ln in lines), encoding="utf-8")
        return path

    def finding(self, **over) -> dict:
        row = {"kind": "finding", "rule": "AUD-01", "severity": "medium", "note": "The client sends a token.",
               "malicious": False, "file": "app/client.py", "line": 8}
        row.update(over)
        return row

    def next_steps(self, c: Path) -> list[dict]:
        r = self.run_recreate("next", "--task", str(c))
        self.assertEqual(r.returncode, 0, r.stderr)
        return json.loads(r.stdout)["next"]

    def ready_with_finding(self) -> tuple[Path, dict, dict]:
        c, packet = self.ready({**NORMAL_APP, **ENV_COPY_APP})
        target = packet["security"]["findings"][0]
        self.assertEqual((target["severity"], packet["status"]), ("high", "awaiting-operator"))
        return c, packet, target

    def test_each_audit_entry_shows_in_the_packet_with_its_file_role(self) -> None:
        c, _, target = self.ready_with_finding()
        path = self.audit(c, self.finding(),
                          {"kind": "raise", "target": target["id"], "severity": "critical", "reason": "It is worse."})
        self.triage(c, 0)
        audit = self.packet(c)["audit"]
        self.assertEqual((audit["log"], audit["present"], audit["sha256"]), ("sweep/audit.jsonl", True, sha256(path)))
        first, second = audit["entries"]
        self.assertEqual((first["entry"], first["kind"], first["rule"], first["role"], first["file"]),
                         (1, "finding", "AUD-01", "source", "app/client.py"))
        self.assertEqual((second["entry"], second["kind"], second["target"], second["severity"], second["role"]),
                         (2, "raise", target["id"], "critical", target["role"]))

    def test_no_audit_log_is_recorded_as_missing(self) -> None:
        c, packet = self.ready()
        self.assertEqual(packet["audit"], {"log": "sweep/audit.jsonl", "present": False, "sha256": None,
                                           "entries": []})

    def test_a_malicious_audit_finding_aborts(self) -> None:
        c, _ = self.ready()
        self.audit(c, self.finding(malicious=True, severity="critical"))
        out = self.triage(c, 4)
        self.assertEqual(out["status"], "abort")
        self.assertTrue(any("auditor" in r for r in out["reasons"]), out["reasons"])

    def test_a_malformed_log_stops_triage_with_its_line(self) -> None:
        c, _, target = self.ready_with_finding()
        before = sha256(c / "gate1-packet.json")
        bad = [
            "not json",
            "[1]",
            json.dumps(self.finding(extra=1)),
            json.dumps(self.finding(severity="urgent")),
            json.dumps(self.finding(note="x" * 401)),
            json.dumps({"kind": "close", "target": target["id"]}),
            json.dumps({"kind": "raise", "target": "app-9999", "severity": "high", "reason": "r"}),
            json.dumps({"kind": "raise", "target": target["id"], "severity": "info", "reason": "lower it"}),
        ]
        for row in bad:
            with self.subTest(row=row[:40]):
                self.audit(c, self.finding(), row)
                r = self.run_recreate("triage", "--task", str(c))
                self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
                self.assertIn("sweep/audit.jsonl line 2", r.stderr)
                self.assertEqual(sha256(c / "gate1-packet.json"), before)

    def test_a_symlinked_log_is_refused(self) -> None:
        c, _ = self.ready()
        other = self.tmp / "other.jsonl"
        other.write_text(json.dumps(self.finding()) + "\n", encoding="utf-8")
        (c / "sweep" / "audit.jsonl").symlink_to(other)
        r = self.run_recreate("triage", "--task", str(c))
        self.assertEqual(r.returncode, 2)
        self.assertIn("sweep/audit.jsonl", r.stderr)

    def log_line(self, c: Path, line: dict) -> None:
        path = app_roles.log_path(state.load(str(c)))
        state.private_root(path.parent)
        with path.open("a", encoding="utf-8") as f:
            f.write(json.dumps(line) + "\n")

    def running_auditor(self, c: Path, n: int = 1) -> None:
        start = {"kind": "start", "id": f"auditor-{n}@task", "role": "auditor", "unit": None, "run_id": None,
                 "fix": False, "worker": "worker-1", "brief": str(c / "briefs" / f"auditor-{n}.md"),
                 "status_file": str(c / "status" / f"auditor-{n}.json"), "started": "2026-12-07T10:00:00+00:00"}
        self.log_line(c, start)

    def ended_auditor(self, c: Path, end_state: str, n: int = 1) -> None:
        self.running_auditor(c, n)
        self.log_line(c, {"kind": "end", "id": f"auditor-{n}@task", "state": end_state, "incidents": []})

    def step(self, c: Path, name: str, *argv: str) -> dict:
        return {"actor": "controller", "step": name, "unit": None, "wave": None,
                "argv": ["recreate", *argv, "--task", str(c)]}

    def gate_step(self, c: Path) -> dict:
        return {"actor": "operator", "step": "gate1", "unit": None, "wave": None,
                "argv": ["recreate", "gate1", "--task", str(c), "--decision", "<decision.json>"]}

    def test_next_lists_each_step_before_gate1(self) -> None:
        src = write(self.tmp / "src-pre" / "app" / "main.py", "print('hi')\n").parent.parent
        c = Path(self.ok("acquire", str(src))["task_dir"])
        self.assertEqual(self.next_steps(c), [self.step(c, "capabilities", "capabilities")])
        self.ok("capabilities", "--task", str(c))
        self.assertEqual(self.next_steps(c), [self.step(c, "graph", "graph")])
        self.ok("graph", "--task", str(c))
        self.assertEqual(self.next_steps(c), [self.step(c, "triage", "triage")])
        self.triage(c, 0)
        self.assertTrue((c / "sweep" / "app-triage.json").is_file())
        self.assertEqual(self.next_steps(c), [self.step(c, "spawn-auditor", "spawn", "auditor")])
        self.running_auditor(c)
        self.assertEqual(self.next_steps(c), [])
        self.log_line(c, {"kind": "end", "id": "auditor-1@task", "state": "error", "incidents": []})
        self.assertEqual(self.next_steps(c), [self.step(c, "spawn-auditor", "spawn", "auditor")])
        self.ended_auditor(c, "done", 2)
        self.assertEqual(self.next_steps(c), [self.gate_step(c)])

    def test_a_changed_list_offers_the_graph_then_triage_again(self) -> None:
        c = self.make_task(NORMAL_APP)
        self.ok("graph", "--task", str(c))
        self.triage(c, 0)
        self.ended_auditor(c, "done")
        self.assertEqual(self.next_steps(c), [self.gate_step(c)])
        caps = json.loads((c / "capabilities.json").read_text(encoding="utf-8"))
        caps["capabilities"][0]["title"] = "A new title"
        bind(c, c / "capabilities.json", caps)
        self.assertEqual(self.next_steps(c), [self.step(c, "graph", "graph")])
        self.ok("graph", "--task", str(c))
        self.assertEqual(self.next_steps(c), [self.step(c, "triage", "triage")])
        self.triage(c, 0)
        self.assertEqual(self.next_steps(c), [self.gate_step(c)])

    def observer_step(self, c: Path) -> dict:
        return {"actor": "controller", "step": "spawn-observer", "unit": None, "wave": None,
                "argv": ["recreate", "spawn", "observer", "--task", str(c), "--run-id", "obs-1"]}

    def observer_started(self, c: Path) -> None:
        t = state.load(str(c))
        start = {"kind": "start", "id": "observer-1@run-obs-1", "role": "observer", "unit": None, "run_id": "obs-1",
                 "fix": False, "worker": "worker-1", "brief": str(c / "briefs" / "observer-1.md"),
                 "status_file": str(c / "status" / "observer-1.json"), "started": "2026-12-07T10:00:00+00:00"}
        path = app_roles.log_path(t)
        state.private_root(path.parent)
        with path.open("a", encoding="utf-8") as f:
            f.write(json.dumps(start) + "\n")

    def test_next_lists_the_observer_for_a_repository_with_an_entry_point(self) -> None:
        files = {"package.json": json.dumps({"name": "demo", "version": "1.0.0", "main": "app/main.js"}),
                 "app/main.js": "console.log('hi');\n"}
        src = write_files(self.tmp / "src-entry", files)
        c = Path(self.ok("acquire", str(src))["task_dir"])
        self.ok("capabilities", "--task", str(c))
        kinds = [cap["kind"] for cap in json.loads((c / "capabilities.json").read_text())["capabilities"]]
        self.assertIn("entry", kinds)
        self.assertEqual(self.next_steps(c), [self.observer_step(c), self.step(c, "graph", "graph")])
        self.ok("graph", "--task", str(c))
        self.assertEqual(self.next_steps(c), [self.observer_step(c), self.step(c, "triage", "triage")])
        self.observer_started(c)
        self.assertEqual(self.next_steps(c), [self.step(c, "triage", "triage")])
        self.log_line(c, {"kind": "end", "id": "observer-1@run-obs-1", "state": "error", "incidents": []})
        self.assertEqual(self.next_steps(c), [self.observer_step(c), self.step(c, "triage", "triage")])

    def test_a_later_observer_error_offers_the_observer_again_after_an_earlier_success(self) -> None:
        files = {"package.json": json.dumps({"name": "demo", "version": "1.0.0", "main": "app/main.js"}),
                 "app/main.js": "console.log('hi');\n"}
        c = Path(self.ok("acquire", str(write_files(self.tmp / "src-entry", files)))["task_dir"])
        self.ok("capabilities", "--task", str(c))
        self.observer_started(c)
        self.log_line(c, {"kind": "end", "id": "observer-1@run-obs-1", "state": "done", "incidents": []})
        self.assertNotIn(self.observer_step(c), self.next_steps(c))
        again = {"kind": "start", "id": "observer-2@run-obs-1", "role": "observer", "unit": None, "run_id": "obs-1",
                 "fix": False, "worker": "worker-2", "brief": str(c / "briefs" / "observer-2.md"),
                 "status_file": str(c / "status" / "observer-2.json"), "started": "2026-12-07T11:00:00+00:00"}
        self.log_line(c, again)
        self.log_line(c, {"kind": "end", "id": "observer-2@run-obs-1", "state": "error", "incidents": []})
        self.assertIn(self.observer_step(c), self.next_steps(c))

    def test_the_observer_step_ends_at_the_gate1_approval(self) -> None:
        c = self.make_task(NORMAL_APP)
        caps = json.loads((c / "capabilities.json").read_text())
        caps["capabilities"].append({**capability("entry-points"), "kind": "entry"})
        for n, cap in enumerate(caps["capabilities"]):
            cap["clean_id"] = f"u-{n:012x}"
        bind(c, c / "capabilities.json", caps)
        state.record_clean_ids(state.load(str(c)), caps)
        self.ok("graph", "--task", str(c))
        self.triage(c, 0)
        self.assertIn(self.observer_step(c), self.next_steps(c))
        decided = {"fetch-data": "build", "show-list": "later", "export-csv": "never", "entry-points": "later"}
        r = self.decide(c, self.approval(capabilities=decided))
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertNotIn("spawn-observer", [s["step"] for s in self.next_steps(c)])

    def test_next_lists_a_web_capture_before_the_graph_of_a_web_task(self) -> None:
        c = Path(self.ok("acquire", ORIGIN, "--web", "--allow-origin", ORIGIN)["task_dir"])
        self.assertEqual(self.next_steps(c), [self.step(c, "capabilities", "capabilities")])
        self.ok("capabilities", "--task", str(c))
        capture = {"actor": "controller", "step": "web-capture", "unit": None, "wave": None,
                   "argv": ["recreate", "web", "capture", "--task", str(c), "--allow-origin", ORIGIN, "--url", ORIGIN]}
        self.assertEqual(self.next_steps(c), [capture])
        archive = write(self.tmp / "app.har", har(clean_transactions()))
        self.ok("web", "har", "--task", str(c), "--har", str(archive), "--allow-origin", ORIGIN)
        curate = {"actor": "controller", "step": "curate", "unit": None, "wave": None,
                  "argv": ["recreate", "curate", "--task", str(c), "--edits", "<edits.json>"]}
        self.assertEqual(self.next_steps(c), [curate])
        caps = json.loads((c / "capabilities.json").read_text(encoding="utf-8"))
        bind(c, c / "capabilities.json", {**caps, "capabilities": [capability("fetch-data")]})
        self.assertEqual(self.next_steps(c), [self.step(c, "graph", "graph")])

    def test_no_approval_step_while_an_auditor_runs(self) -> None:
        c, _ = self.ready()
        self.running_auditor(c)
        self.assertEqual([s["step"] for s in self.next_steps(c)], [])

    def test_the_audit_digest_has_the_triage_budget(self) -> None:
        c, _ = self.ready()
        t = state.load(str(c))
        path = c / "sweep" / "audit.jsonl"
        path.write_bytes(b"x" * (app_audit.LOG_BYTES + 1))
        self.assertEqual(app_roles.audit_digest(t), "unreadable")
        path.unlink()
        path.symlink_to(c / "inventory.json")
        self.assertEqual(app_roles.audit_digest(t), "unreadable")
        path.unlink()
        self.assertIsNone(app_roles.audit_digest(t))

    def test_a_read_fault_of_the_audit_log_is_an_unreadable_digest(self) -> None:
        c, _ = self.ready()
        fault = OSError(errno.EIO, "Input/output error")
        with mock.patch.object(app_audit, "digest", side_effect=fault):
            self.assertEqual(app_roles.audit_digest(state.load(str(c))), "unreadable")

    def test_next_lists_triage_again_after_the_auditor_writes(self) -> None:
        c, _ = self.ready()
        gate = self.gate_step(c)
        again = {"actor": "controller", "step": "triage", "unit": None, "wave": None,
                 "argv": ["recreate", "triage", "--task", str(c)]}
        self.ended_auditor(c, "done")
        self.assertEqual(self.next_steps(c), [gate])
        self.audit(c, self.finding())
        self.assertEqual(self.next_steps(c), [again])
        self.triage(c, 0)
        self.assertEqual(self.next_steps(c), [gate])


class StandinAdmissionTest(StandinNextTest):
    def test_an_http_writer_waits_for_the_published_standin(self) -> None:
        path = self.capture_file()
        self.ready_for_units()
        actions = self.next_actions()
        self.assertNotIn(self.spawn_action("writer", CART), actions)
        self.assertIn(self.spawn_action("writer", STOCK), actions)
        r = self.cli("spawn", "writer", "--unit", CART, "--task", self.c)
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("K/standin/bundle.json", r.stderr)
        self.build(path)
        self.sanitize()
        r = self.cli("standin", "publish", "--task", self.c)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn(self.spawn_action("writer", CART), self.next_actions())
        self.spawn("writer", "--unit", CART)

    def test_a_publication_while_an_independent_writer_runs_is_no_incident(self) -> None:
        path = self.capture_file()
        self.ready_for_units()
        self.build(path)
        self.sanitize()
        stock = self.spawn("writer", "--unit", STOCK)
        r = self.cli("standin", "publish", "--task", self.c)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        r = self.settle(stock, [self.out(STOCK), self.report(STOCK, "writer")])
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual((self.unit_incidents(STOCK), self.task_incidents()), ([], []))

    def test_a_manual_build_while_an_independent_writer_runs_is_refused_and_no_incident(self) -> None:
        path = self.capture_file()
        self.ready_for_units()
        self.publish()
        bundle = self.k / "standin" / "bundle.json"
        published = bundle.read_bytes()
        other = self.capture_file("w-fedcba9876543210", clean_transactions())
        stock = self.spawn("writer", "--unit", STOCK)
        r = self.cli("standin", "build", "--task", self.c, "--capture", path, "--capture", other)
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("1 active role", r.stderr)
        self.assertEqual(bundle.read_bytes(), published)
        r = self.settle(stock, [self.out(STOCK), self.report(STOCK, "writer")])
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual((self.unit_incidents(STOCK), self.task_incidents()), ([], []))

    def test_the_board_offers_the_build_only_while_no_role_runs(self) -> None:
        path = self.capture_file()
        self.ready_for_units()
        stock = self.spawn("writer", "--unit", STOCK)
        self.assertEqual(self.rows(), [])
        self.settle_ok(stock, [self.out(STOCK), self.report(STOCK, "writer")])
        self.assertEqual(self.rows(), [self.build_row("--capture", str(path))])

    def test_a_changed_published_bundle_is_still_an_incident(self) -> None:
        path = self.capture_file()
        self.ready_for_units()
        self.build(path)
        self.sanitize()
        r = self.cli("standin", "publish", "--task", self.c)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        stock = self.spawn("writer", "--unit", STOCK)
        bundle = self.k / "standin" / "bundle.json"
        bundle.write_bytes(bundle.read_bytes() + b" ")
        r = self.settle(stock, [self.out(STOCK), self.report(STOCK, "writer")])
        self.assertEqual(r.returncode, 12, r.stderr)
        self.assertIn("K/standin/bundle.json", r.stderr)

    def test_a_publish_row_after_a_build_with_secrets_asks_for_the_secrets_file(self) -> None:
        path = self.capture_file()
        self.ready_for_writers()
        secrets = write(self.tmp / "secrets.json", ["s3cr3t-value-0123456789"])
        r = self.cli("standin", "build", "--task", self.c, "--capture", path, "--secrets-file", secrets)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.sanitize()
        row = self.row("standin-publish", "standin", "publish", "--task", str(self.c), "--secrets-file",
                       "<secrets-file>")
        self.assertEqual(self.rows(), [row])

    def test_an_http_seam_without_replay_needs_no_standin(self) -> None:
        self.seams = [{**HTTP_SEAM, "replay": "none"}]
        self.ready_for_units()
        self.assertIn(self.spawn_action("writer", CART), self.next_actions())
        text = Path(self.spawn("writer", "--unit", CART)["brief"]).read_text(encoding="utf-8")
        role_line = f"- Role file: {APP_SKILL / 'roles' / 'writer.md'}\n"
        self.assertEqual(text.count(role_line), 1)
        self.assertNotIn("standin", text.replace(role_line, ""))


class ApostropheTest(HttpCase):
    STATE_DIR = "app-recreate's state"

    def test_a_k_root_with_an_apostrophe_gets_a_clean_brief(self) -> None:
        self.ready_for_units()
        self.publish()
        text = Path(self.spawn("writer", "--unit", CART)["brief"]).read_text(encoding="utf-8")
        self.assertIn("recreate standin test --bundle ", text)
        self.assertNotIn(str(self.c), text)


PACKED_APP = {
    "web/main.js": "export function start() { return 1; }\n",
    "dist/app.asar": b"\x04\x00\x00\x00",
    "lib/core.dll": b"MZ\x00\x00",
    "build/app.apk": b"PK\x03\x04",
    "vendor/tools.zip": b"PK\x03\x04",
}
PLAIN_APP = {"app/main.py": "def run():\n    return 1\n"}
RUN_FOLDERS = ("r-0000000000000001", "r-0000000000000002")


class AnalysisOfferTest(TriageGate1Case):
    def analysis(self, c: Path) -> list[dict]:
        r = self.run_recreate("next", "--task", str(c))
        self.assertEqual(r.returncode, 0, r.stderr)
        return json.loads(r.stdout)["analysis"]

    def steps(self, c: Path) -> list[str]:
        return [a["step"] for a in self.analysis(c)]

    def offer(self, c: Path, step: str) -> dict:
        return next(a for a in self.analysis(c) if a["step"] == step)

    def run_record(self, c: Path, folder: str, when: int) -> Path:
        path = bind(c, c / "runs" / folder / "run.json", {"run_id": folder, "effects": {"files": []}})
        os.utime(path, (when, when))
        return path

    def test_each_reader_is_offered_for_its_kind_of_file(self) -> None:
        c = self.make_task(PACKED_APP)
        steps = self.steps(c)
        for step in ("unpack", "apk", "electron", "dotnet", "flow", "app-graph"):
            self.assertIn(step, steps)
        self.assertNotIn("apple-bundle", steps)

    def test_no_reader_is_offered_for_a_plain_python_tree(self) -> None:
        c = self.make_task(PLAIN_APP)
        self.assertEqual(self.steps(c), ["routes", "endpoints", "obligations", "evidence"])

    def test_an_offer_gives_the_task_and_its_flags(self) -> None:
        c = self.make_task(PACKED_APP)
        self.assertEqual(self.offer(c, "unpack"),
                         {"actor": "controller", "step": "unpack", "unit": None, "wave": None,
                          "argv": ["recreate", "unpack", "--task", str(c), "--extract"]})

    def test_analysis_leaves_the_next_list_as_status_gives_it(self) -> None:
        c = self.make_task(PACKED_APP)
        r = self.run_recreate("next", "--task", str(c))
        self.assertEqual(json.loads(r.stdout)["next"], self.ok("status", "--task", str(c))["next"])

    def test_a_current_record_is_not_offered_again(self) -> None:
        c = self.make_task(PACKED_APP)
        self.assertEqual(self.run_recreate("flow", "--task", str(c)).returncode, 0)
        self.assertNotIn("flow", self.steps(c))

    def test_a_record_older_than_its_input_is_offered_again(self) -> None:
        c = self.make_task(PACKED_APP)
        self.assertEqual(self.run_recreate("flow", "--task", str(c)).returncode, 0)
        os.utime(c / "flow.json", (1, 1))
        self.assertIn("flow", self.steps(c))

    def test_endpoints_gets_each_recorded_capture(self) -> None:
        c = self.make_task(PLAIN_APP)
        capture = bind(c, c / "runs" / CAPTURE_FOLDER / "capture.json", {"capture_id": CAPTURE_FOLDER})
        self.assertEqual(self.offer(c, "endpoints")["argv"][-2:], ["--capture", str(capture)])

    def test_a_capture_offers_the_runtime_and_bundle_comparisons(self) -> None:
        c = self.make_task(PLAIN_APP)
        bind(c, c / "runs" / CAPTURE_FOLDER / "capture.json", {"capture_id": CAPTURE_FOLDER})
        steps = self.steps(c)
        self.assertIn("runtime-reconcile", steps)
        self.assertIn("compare-bundle", steps)

    def test_route_and_contract_offers_end_with_the_gate_1_decision(self) -> None:
        c = self.make_task({**PLAIN_APP, "api/openapi.json": "{}"})
        self.assertIn("contracts", self.steps(c))
        manifest = json.loads((c / "task.json").read_text(encoding="utf-8"))
        bind(c, c / "task.json", {**manifest, "gate1": "approved"})
        steps = self.steps(c)
        self.assertNotIn("routes", steps)
        self.assertNotIn("contracts", steps)

    def test_the_2_newest_runs_with_effects_are_compared(self) -> None:
        c = self.make_task(PLAIN_APP)
        self.run_record(c, RUN_FOLDERS[1], 2000)
        self.run_record(c, RUN_FOLDERS[0], 1000)
        self.assertEqual(self.offer(c, "observe-compare")["argv"][-4:],
                         ["--left", RUN_FOLDERS[0], "--right", RUN_FOLDERS[1]])

    def web_task(self) -> Path:
        c = self.make_task(PLAIN_APP)
        manifest = json.loads((c / "task.json").read_text(encoding="utf-8"))
        write(c / "task.json", {**manifest, "web": {"origin": OUTSIDE, "allowed_origins": [OUTSIDE, INSIDE]}})
        return c

    def web_run(self, c: Path, run_id: str, capture_doc: dict, steps: list[dict], created: str) -> Path:
        task_id = state.load(str(c)).id
        bind(c, c / "runs" / run_id / "capture.json", {**capture_doc, "capture_id": run_id, "task_id": task_id})
        doc = {**scenario(run_id, run_id, steps), "task_id": task_id, "created": created}
        return bind(c, c / "runs" / run_id / "scenario.json", doc)

    def outside_run(self, c: Path) -> Path:
        return self.web_run(c, REF_ID, outside_capture(), run_steps(OUTSIDE), "2026-12-09T10:00:00Z")

    def inside_run(self, c: Path, run_id: str, created: str) -> Path:
        return self.web_run(c, run_id, inside_capture(), run_steps(INSIDE, (6, 7)), created)

    def test_an_outside_page_check_run_is_compared_with_the_newest_internal_run(self) -> None:
        c = self.web_task()
        reference = self.outside_run(c)
        self.inside_run(c, CAND_ID, "2026-12-09T11:00:00Z")
        newest = self.inside_run(c, TWIN_ID, "2026-12-09T12:00:00Z")
        self.assertEqual(self.offer(c, "scenario-compare")["argv"],
                         ["recreate", "scenario-compare", "--task", str(c), "--reference", str(reference),
                          "--candidate", str(newest)])

    def test_a_current_scenario_comparison_is_not_offered_again(self) -> None:
        from intakelib.recreate import scenario_compare

        c = self.web_task()
        reference = self.outside_run(c)
        candidate = self.inside_run(c, CAND_ID, "2026-12-09T11:00:00Z")
        t = state.load(str(c))
        doc = scenario_compare.compare(t, str(reference), str(candidate))
        bind(c, scenario_compare.record_path(t, doc), doc)
        self.assertNotIn("scenario-compare", self.steps(c))

    def test_an_outside_run_without_an_internal_run_is_not_offered(self) -> None:
        c = self.web_task()
        self.outside_run(c)
        self.assertNotIn("scenario-compare", self.steps(c))

    def test_a_task_without_a_web_origin_gets_no_scenario_comparison(self) -> None:
        c = self.make_task(PLAIN_APP)
        self.outside_run(c)
        self.inside_run(c, CAND_ID, "2026-12-09T11:00:00Z")
        self.assertNotIn("scenario-compare", self.steps(c))

    def test_a_recorded_run_comparison_is_not_offered_again(self) -> None:
        c = self.make_task(PLAIN_APP)
        self.run_record(c, RUN_FOLDERS[0], 1000)
        self.run_record(c, RUN_FOLDERS[1], 2000)
        bind(c, c / "observe-compare" / f"{RUN_FOLDERS[0]}.{RUN_FOLDERS[1]}.json", {"verdict": "equal"})
        self.assertNotIn("observe-compare", self.steps(c))
