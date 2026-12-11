from __future__ import annotations

import argparse
import contextlib
import copy
import io
import json
import subprocess
import unittest
from pathlib import Path
from unittest import mock

from base import RecreateTestCase, bind
from test_handoff_leakage import CART, HandoffCase, make_spec
from intakelib.recreate import authority, cmd_evidence, evidence, state

TASK_ID = "20261209-090000-e1d2c3"
CAPTURE = "w-00aa11bb22cc33dd"
OTHER_CAPTURE = "w-99ff88ee77dd66cc"
RUN = "r-notes-1"
SCENARIO = "scenario-1"
LISTED_FILE = "lib/notes/order.txt"
NEWEST = "The list shows the newest note first."
EMPTY = "An empty list shows the text No notes."
SAVE = "A saved note keeps its title."
UNIT = "u-0123456789ab"
MANIFEST = {"task_id": TASK_ID, "skill": "app-recreate", "created": "2026-12-09T09:00:00+00:00", "phase": "gate1"}
INVENTORY = {"task_id": TASK_ID, "files": [{"path": LISTED_FILE, "bytes": 5, "sha256": None, "language": "other",
                                            "role": "source"}]}
DRAFT = {
    "spec_id": f"spec-{UNIT}",
    "unit": {"unit_id": UNIT, "capability_id": UNIT, "depends_on": [], "wave": 1},
    "title": "Note list",
    "summary": "The unit lists the notes of 1 person.",
    "behaviors": [{"behavior_id": "b1", "given": "2 notes", "when": "the list opens", "then": "the newest is first"},
                  {"behavior_id": "b2", "given": "no note", "when": "the list opens", "then": "the list is empty"}],
    "state_model": {"entities": [], "transitions": [], "invariants": []},
    "ui_surface": {"screens": []},
    "test_seams": [],
    "unknowns": [],
    "asset_refs": [],
    "public_contract": [],
    "example_payloads": [],
    "scenarios": [],
    "provenance": {"unit_id": UNIT},
    "review": {"reviewer": "sanitizer", "status": "pending"},
}


def entry(basis: str, *ids: str, confidence: str | None = None, behavior: str = NEWEST) -> dict:
    out = {"behavior": behavior, "basis": basis, "evidence": list(ids)}
    return {**out, "confidence": confidence} if confidence else out


def capability(*entries: dict, behaviors: tuple[str, ...] = (NEWEST, EMPTY)) -> dict:
    cap = {"capability_id": "note-list", "title": "Note list", "summary": "Lists notes.", "behaviors": list(behaviors),
           "acceptance_criteria": [], "depends_on": [], "evidence_files": [], "unknowns": [], "asset_slots": [],
           "decision": "pending"}
    return {**cap, "behavior_evidence": list(entries)} if entries else cap


def listing(*caps: dict) -> dict:
    return {"schema_version": 1, "task_id": TASK_ID, "target": {"kind": "repo"}, "unknowns": [],
            "capabilities": list(caps)}


def draft_with(*entries: dict) -> dict:
    spec = copy.deepcopy(DRAFT)
    spec["provenance"]["behaviors"] = list(entries)
    return spec


def unit_entry(behavior_id: str, basis: str, *ids: str) -> dict:
    return {"behavior_id": behavior_id, "basis": basis, "evidence": list(ids)}


def problems(doc: dict) -> list[str]:
    return sorted(p["problem"] for p in doc["problems"])


class EvidenceCase(RecreateTestCase):
    def setUp(self) -> None:
        super().setUp()
        base = self.state / "app-recreate"
        self.c = base / "contaminated" / TASK_ID
        self.d = base / "drafts" / TASK_ID
        self.k = base / "clean" / TASK_ID
        for folder in (self.c, self.d / "drafts", self.k):
            folder.mkdir(parents=True)
        (self.c / "task.json").write_text(json.dumps(MANIFEST), encoding="utf-8")
        bind(self.c, self.c / "inventory.json", INVENTORY)

    def capabilities(self, *caps: dict) -> Path:
        return bind(self.c, self.c / "capabilities.json", listing(*caps))

    def capture(self, capture_id: str = CAPTURE) -> Path:
        doc = {"capture_id": capture_id, "http": [{"seq": 3, "url": "/notes"}], "console": [{"seq": 4}]}
        return bind(self.c, self.c / "runs" / capture_id / "capture.json", doc)

    def run_record(self) -> Path:
        return bind(self.c, self.c / "runs" / RUN / "run.json", {"run_id": RUN})

    def scenario(self) -> Path:
        return bind(self.c, self.c / "runs" / SCENARIO / "scenario.json", {"scenario_id": SCENARIO})

    def draft(self, spec, unit: str = UNIT) -> Path:
        path = self.d / "drafts" / unit / "spec.json"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(spec if isinstance(spec, bytes) else json.dumps(spec).encode("utf-8"))
        return path

    def evidence(self, *args: str) -> subprocess.CompletedProcess:
        return self.run_recreate("evidence", "--task", str(self.c), *args)

    def record(self) -> dict:
        return json.loads((self.c / "evidence.json").read_text(encoding="utf-8"))

    def checked(self, code: int) -> dict:
        r = self.evidence()
        self.assertEqual(r.returncode, code, r.stdout + r.stderr)
        doc = self.record()
        self.assertEqual(self.schema_errors(doc, "evidence"), [])
        return doc

    def refused(self, text: str) -> None:
        r = self.evidence()
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn(text, r.stderr)
        self.assertNotIn("Traceback", r.stderr)

    def in_process(self) -> int:
        quiet = io.StringIO()
        with contextlib.redirect_stdout(quiet), contextlib.redirect_stderr(quiet):
            return cmd_evidence.run(argparse.Namespace(task=str(self.c), json=False))


class EvidenceRecordTest(EvidenceCase):
    def test_observed_behavior_with_a_capture_and_a_run_passes(self) -> None:
        self.capture()
        self.run_record()
        self.capabilities(capability(entry("observed", f"capture:{CAPTURE}", f"run:{RUN}", confidence="high")))
        doc = self.checked(0)
        row = next(b for b in doc["behaviors"] if b["behavior"] == NEWEST)
        self.assertEqual((row["basis"], row["confidence"]), ("observed", "high"))
        self.assertEqual([e["status"] for e in row["evidence"]], ["found", "found"])
        self.assertEqual(doc["ids"], {"found": 2, "missing": 0, "unchecked": 0})

    def test_counts_by_basis_include_unlabeled_behaviors(self) -> None:
        self.capabilities(capability(entry("inferred", behavior=EMPTY), behaviors=(NEWEST, EMPTY, SAVE)))
        doc = self.checked(0)
        self.assertEqual(doc["counts"], {"observed": 0, "derived": 0, "inferred": 1, "unknown": 0, "unlabeled": 2})

    def test_each_behavior_that_cites_no_id_is_listed(self) -> None:
        self.capabilities(capability(entry("unknown", behavior=EMPTY)))
        doc = self.checked(0)
        self.assertEqual(sorted(p["behavior"] for p in doc["no_evidence"]), sorted([NEWEST, EMPTY]))

    def test_the_record_is_bound_in_the_authority_root(self) -> None:
        self.capabilities(capability())
        self.checked(0)
        task = state.load(str(self.c))
        self.assertEqual(authority.check(task, self.c / "evidence.json"), (self.c / "evidence.json").read_bytes())

    def test_sources_hold_the_digest_of_each_input(self) -> None:
        listed = self.capabilities(capability())
        self.draft(DRAFT)
        doc = self.checked(0)
        self.assertEqual([s["scope"] for s in doc["sources"]], ["capability", "unit"])
        self.assertEqual(doc["sources"][0]["sha256"], evidence.sha256(listed.read_bytes()))

    def test_the_json_flag_prints_the_full_record(self) -> None:
        self.capabilities(capability())
        r = self.evidence("--json")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(json.loads(r.stdout), self.record())

    def test_a_draft_cites_a_listed_source_file_as_derived(self) -> None:
        self.capabilities(capability())
        self.draft(draft_with(unit_entry("b1", "derived", f"file:{LISTED_FILE}")))
        doc = self.checked(0)
        row = next(b for b in doc["behaviors"] if b["scope"] == "unit" and b["behavior"] == "b1")
        self.assertEqual((row["owner"], row["basis"], row["evidence"][0]["status"]), (UNIT, "derived", "found"))

    def test_a_scenario_record_counts_as_an_observation(self) -> None:
        self.scenario()
        self.capabilities(capability(entry("observed", f"scenario:{SCENARIO}")))
        self.assertEqual(problems(self.checked(0)), [])

    def test_a_capture_row_with_its_seq_is_found(self) -> None:
        self.capture()
        self.capabilities(capability(entry("observed", f"capture:{CAPTURE}#4")))
        self.assertEqual(self.checked(0)["ids"]["found"], 1)

    def test_the_command_writes_nothing_on_the_drafts_or_the_clean_side(self) -> None:
        self.capabilities(capability())
        spec = self.draft(DRAFT)
        before = spec.read_bytes()
        self.checked(0)
        self.assertEqual(spec.read_bytes(), before)
        self.assertEqual(sorted(p.name for p in self.d.rglob("*")), ["drafts", "spec.json", UNIT])
        self.assertEqual(list(self.k.rglob("*")), [])


class EvidenceProblemTest(EvidenceCase):
    def test_a_missing_capture_is_a_problem_and_the_record_is_written(self) -> None:
        self.capabilities(capability(entry("observed", f"capture:{OTHER_CAPTURE}")))
        doc = self.checked(1)
        self.assertEqual(problems(doc), ["missing-id", "observed-without-observation"])
        self.assertEqual(doc["ids"]["missing"], 1)

    def test_a_capture_row_that_is_not_in_the_capture_is_missing(self) -> None:
        self.capture()
        self.capabilities(capability(entry("observed", f"capture:{CAPTURE}#99")))
        self.assertIn("missing-id", problems(self.checked(1)))

    def test_a_file_that_the_inventory_does_not_list_is_missing(self) -> None:
        self.capabilities(capability(entry("derived", "file:lib/other.txt")))
        self.assertEqual(problems(self.checked(1)), ["derived-without-evidence", "missing-id"])

    def test_observed_with_only_a_source_file_is_a_problem(self) -> None:
        self.capabilities(capability(entry("observed", f"file:{LISTED_FILE}")))
        self.assertEqual(problems(self.checked(1)), ["observed-without-observation"])

    def test_derived_with_no_id_is_a_problem(self) -> None:
        self.capabilities(capability(entry("derived")))
        self.assertEqual(problems(self.checked(1)), ["derived-without-evidence"])

    def test_an_entry_for_a_behavior_that_is_not_listed_is_dangling(self) -> None:
        self.capabilities(capability(entry("inferred", behavior=SAVE)))
        self.assertEqual(problems(self.checked(1)), ["dangling"])

    def test_a_draft_entry_for_an_unknown_behavior_id_is_dangling(self) -> None:
        self.capabilities(capability())
        self.draft(draft_with(unit_entry("b9", "inferred")))
        self.assertEqual(problems(self.checked(1)), ["dangling"])

    def test_2_entries_for_1_behavior_are_repeated(self) -> None:
        self.capabilities(capability(entry("inferred"), entry("unknown")))
        self.assertEqual(problems(self.checked(1)), ["repeated"])

    def test_a_draft_that_is_not_json_is_unreadable(self) -> None:
        self.capabilities(capability())
        self.draft(b"{not json")
        doc = self.checked(1)
        self.assertEqual(problems(doc), ["unreadable-draft"])
        self.assertEqual(doc["counts"]["unlabeled"], 2)

    def test_a_basis_inside_a_draft_behavior_fails_the_schema(self) -> None:
        self.capabilities(capability())
        spec = copy.deepcopy(DRAFT)
        spec["behaviors"][0]["basis"] = "observed"
        self.draft(spec)
        self.assertEqual(problems(self.checked(1)), ["unreadable-draft"])

    def test_a_deeply_nested_draft_is_unreadable(self) -> None:
        self.capabilities(capability())
        self.draft(("[" * 200 + "]" * 200).encode())
        self.assertEqual(problems(self.checked(1)), ["unreadable-draft"])


class EvidenceLimitTest(EvidenceCase):
    def test_more_than_64_ids_in_1_entry_is_a_problem(self) -> None:
        self.capabilities(capability())
        ids = [f"file:{LISTED_FILE}"] * (evidence.MAX_IDS + 1)
        self.draft(draft_with(unit_entry("b1", "derived", *ids)))
        self.assertEqual(problems(self.checked(1)), ["too-many-ids"])

    def test_a_draft_over_the_read_limit_is_unreadable(self) -> None:
        self.capabilities(capability())
        spec = copy.deepcopy(DRAFT)
        spec["summary"] = "x" * 1_000_001
        self.draft(spec)
        self.assertEqual(problems(self.checked(1)), ["unreadable-draft"])

    def test_a_capture_over_the_parse_limit_is_unchecked(self) -> None:
        self.capture()
        self.capabilities(capability(entry("observed", f"capture:{CAPTURE}#3")))
        with mock.patch.object(evidence, "MAX_PARSE_BYTES", 10):
            self.assertEqual(self.in_process(), 1)
        doc = self.record()
        self.assertEqual(doc["ids"]["unchecked"], 1)
        self.assertIn("unchecked-id", problems(doc))

    def test_more_drafts_than_the_limit_is_refused(self) -> None:
        self.capabilities(capability())
        for n in range(evidence.MAX_DRAFTS + 1):
            self.draft(DRAFT, unit=f"u-{n:012x}")
        self.refused("drafts")

    def test_more_behaviors_than_the_limit_is_refused(self) -> None:
        many = tuple(f"Behavior number {n} holds." for n in range(evidence.MAX_BEHAVIORS + 1))
        self.capabilities(capability(behaviors=many))
        self.refused("behaviors")


class EvidenceRefusalTest(EvidenceCase):
    def test_no_capability_list_is_refused(self) -> None:
        self.refused("capabilities.json")

    def test_a_capability_list_changed_after_its_record_is_refused(self) -> None:
        path = self.capabilities(capability())
        path.write_text(json.dumps(listing(capability(entry("observed")))), encoding="utf-8")
        self.refused("changed after")
        self.assertFalse((self.c / "evidence.json").exists())

    def test_a_capture_changed_after_its_record_is_refused(self) -> None:
        path = self.capture()
        path.write_text(json.dumps({"capture_id": CAPTURE, "http": [{"seq": 5}]}), encoding="utf-8")
        self.capabilities(capability(entry("observed", f"capture:{CAPTURE}")))
        self.refused("changed after")

    def test_a_capability_list_that_fails_its_schema_is_refused(self) -> None:
        bad = capability(entry("guessed"))
        bind(self.c, self.c / "capabilities.json", listing(bad))
        self.refused("capability-list")

    def test_a_task_folder_that_is_not_a_task_is_refused(self) -> None:
        r = self.run_recreate("evidence", "--task", str(self.tmp / "nowhere"))
        self.assertEqual(r.returncode, 2, r.stderr)


class EvidenceSchemaTest(EvidenceCase):
    def test_a_capability_list_without_the_new_fields_stays_valid(self) -> None:
        self.assertEqual(self.schema_errors(listing(capability()), "capability-list"), [])

    def test_a_draft_without_behavior_provenance_stays_valid(self) -> None:
        self.assertEqual(self.schema_errors(DRAFT, "app-unit-spec"), [])

    def test_an_evidence_id_of_an_unknown_form_fails_the_schema(self) -> None:
        bad = listing(capability(entry("derived", "path:/etc/hosts")))
        self.assertNotEqual(self.schema_errors(bad, "capability-list"), [])


class EvidenceWallTest(HandoffCase):
    def test_the_handoff_strips_the_behavior_evidence_of_a_draft(self) -> None:
        spec = make_spec(CART)
        spec["provenance"]["behaviors"] = [unit_entry("b1", "observed", f"capture:{CAPTURE}#3", f"run:{RUN}")]
        self.handoff_ok(spec)
        clean = self.handed_off(CART).read_text(encoding="utf-8")
        self.assertNotIn(CAPTURE, clean)
        self.assertNotIn(RUN, clean)
        self.assertNotIn('"basis"', clean)
        self.assertNotIn("provenance", json.loads(clean))

    def test_the_handoff_refuses_evidence_inside_a_behavior(self) -> None:
        spec = make_spec(CART)
        spec["behaviors"][0]["evidence"] = [f"capture:{CAPTURE}"]
        self.assert_rejected(self.draft(spec))
        self.assertFalse(self.handed_off(CART).exists())


if __name__ == "__main__":
    unittest.main()
