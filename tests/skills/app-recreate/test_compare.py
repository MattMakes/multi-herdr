from __future__ import annotations

import json
import sys
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))

from base import RecreateTestCase  # noqa: E402


def capability(cid: str, behaviors: list[str], unknowns: list[str] | None = None, title: str | None = None) -> dict:
    return {
        "capability_id": cid,
        "title": title or cid.replace("-", " ").title(),
        "summary": f"The {cid} capability.",
        "behaviors": behaviors,
        "acceptance_criteria": [f"{cid} works"],
        "depends_on": [],
        "evidence_files": ["src/main.py"],
        "unknowns": unknowns or [],
        "asset_slots": [],
        "decision": "pending",
    }


def capability_list(kind: str, name: str, caps: list[dict], commit: str | None = None) -> dict:
    target = {"kind": kind, "name": name}
    if commit:
        target["source"] = {"kind": "git", "commit": commit}
    return {"schema_version": 1, "target": target, "unknowns": [], "capabilities": caps}


OUTSIDE = capability_list("repo", "outside-app", [
    capability("export-csv", ["Writes one row per record.", "Quotes fields that hold a comma."]),
    capability("login", ["Rejects an empty password.", "Locks the account after 5 failures."]),
    capability("search", ["Matches titles case-insensitively."]),
    capability("sync", ["Retries 3 times."], unknowns=["The retry delay is not observed."]),
    capability("themes", ["Offers a dark theme."]),
], commit="a" * 40)

INSIDE = capability_list("internal", "inside-app", [
    capability("audit-log", ["Records each login."]),
    capability("login", ["  locks the ACCOUNT after 5 failures. ", "Rejects an empty password."]),
    capability("search", ["Matches titles exactly."]),
    capability("sync", ["Retries 3 times."]),
    capability("themes", ["Offers a dark theme."]),
])


class CompareTest(RecreateTestCase):
    def write(self, name: str, data) -> Path:
        path = self.tmp / name
        text = data if isinstance(data, str) else json.dumps(data)
        path.write_text(text, encoding="utf-8")
        return path

    def compare(self, *extra: str, outside=OUTSIDE, inside=INSIDE):
        return self.run_recreate("compare", str(self.write("outside.json", outside)),
                                 str(self.write("inside.json", inside)), *extra)

    def test_groups_are_exact_and_sorted(self) -> None:
        r = self.compare()
        self.assertEqual(r.returncode, 0, r.stderr)
        doc = json.loads(r.stdout)
        self.assertEqual(self.schema_errors(doc, "capability-compare"), [])
        self.assertEqual([c["capability_id"] for c in doc["only_outside"]], ["export-csv"])
        self.assertEqual([c["capability_id"] for c in doc["only_inside"]], ["audit-log"])
        self.assertEqual([(c["outside_id"], c["inside_id"], c["status"]) for c in doc["in_both"]], [
            ("login", "login", "unchanged"),
            ("search", "search", "changed"),
            ("sync", "sync", "unknown_coverage"),
            ("themes", "themes", "unchanged"),
        ])
        self.assertEqual(doc["counts"], {"only_outside": 1, "only_inside": 1, "in_both": 4,
                                         "unchanged": 2, "changed": 1, "unknown_coverage": 1})
        self.assertEqual(doc["outside"], {"kind": "repo", "name": "outside-app", "commit": "a" * 40})
        self.assertEqual(doc["inside"], {"kind": "internal", "name": "inside-app", "commit": None})

    def test_changed_item_names_the_rules_that_differ(self) -> None:
        doc = json.loads(self.compare().stdout)
        search = next(c for c in doc["in_both"] if c["outside_id"] == "search")
        self.assertEqual(search["behaviors_added"], ["Matches titles case-insensitively."])
        self.assertEqual(search["behaviors_removed"], ["Matches titles exactly."])
        login = next(c for c in doc["in_both"] if c["outside_id"] == "login")
        self.assertEqual((login["behaviors_added"], login["behaviors_removed"]), ([], []))

    def test_output_is_deterministic_and_summary_goes_to_stderr(self) -> None:
        shuffled = dict(OUTSIDE, capabilities=list(reversed(OUTSIDE["capabilities"])))
        first = self.compare()
        second = self.compare(outside=shuffled)
        self.assertEqual(first.stdout, second.stdout)
        self.assertIn("1 only outside, 1 only inside, 4 in both", first.stderr)
        self.assertIn("2 unchanged, 1 changed, 1 unknown coverage", first.stderr)

    def test_empty_behaviors_on_one_side_is_unknown_coverage(self) -> None:
        inside = capability_list("internal", "inside-app", [capability("search", [])])
        outside = capability_list("repo", "outside-app", [capability("search", ["Matches titles."])])
        doc = json.loads(self.compare(outside=outside, inside=inside).stdout)
        self.assertEqual(doc["in_both"][0]["status"], "unknown_coverage")

    def test_map_matches_outside_ids_to_internal_ids(self) -> None:
        inside = capability_list("internal", "inside-app", [
            capability("csv-out", ["Writes one row per record.", "Quotes fields that hold a comma."]),
            capability("login", ["Rejects an empty password.", "Locks the account after 5 failures."]),
        ])
        mapping = self.write("map.json", {"export-csv": "csv-out", "retired": "gone"})
        r = self.compare("--map", str(mapping), inside=inside)
        self.assertEqual(r.returncode, 0, r.stderr)
        doc = json.loads(r.stdout)
        self.assertEqual(doc["only_inside"], [])
        self.assertEqual(sorted(c["capability_id"] for c in doc["only_outside"]), ["search", "sync", "themes"])
        self.assertIn({"outside_id": "export-csv", "inside_id": "csv-out", "title": "Export Csv",
                       "status": "unchanged", "behaviors_added": [], "behaviors_removed": []}, doc["in_both"])
        self.assertEqual(doc["unused_mappings"], [{"outside_id": "retired", "inside_id": "gone"}])

    def test_map_that_joins_two_outside_ids_to_one_internal_id_is_refused(self) -> None:
        mapping = self.write("map.json", {"export-csv": "login"})
        r = self.compare("--map", str(mapping))
        self.assertEqual(r.returncode, 2)
        self.assertIn("login", r.stderr)
        self.assertEqual(r.stdout, "")

    def test_bad_map_file_is_refused(self) -> None:
        for bad in ('["export-csv"]', '{"export-csv": 3}', '{"Export CSV": "x"}', "{nope"):
            with self.subTest(bad=bad):
                r = self.compare("--map", str(self.write("map.json", bad)))
                self.assertEqual(r.returncode, 2, r.stderr)
                self.assertIn("map.json", r.stderr)

    def test_invalid_capability_list_is_refused_with_exit_2(self) -> None:
        missing_field = capability_list("repo", "outside-app", [{"capability_id": "login"}])
        duplicate = capability_list("repo", "outside-app", [capability("login", []), capability("login", [])])
        cases = {"schema": missing_field, "duplicate": duplicate, "json": "{not json", "array": "[]"}
        for name, bad in cases.items():
            with self.subTest(case=name):
                r = self.compare(outside=bad)
                self.assertEqual(r.returncode, 2, r.stderr)
                self.assertIn("outside.json", r.stderr)
                self.assertEqual(r.stdout, "")
        r = self.run_recreate("compare", str(self.tmp / "absent.json"), str(self.write("inside.json", INSIDE)))
        self.assertEqual(r.returncode, 2)
        self.assertIn("absent.json", r.stderr)

    def test_out_selection_writes_a_pending_gate1_packet(self) -> None:
        packet_path = self.tmp / "gate1" / "selection.json"
        r = self.compare("--out-selection", str(packet_path))
        self.assertEqual(r.returncode, 0, r.stderr)
        packet = json.loads(packet_path.read_text(encoding="utf-8"))
        self.assertEqual(self.schema_errors(packet, "capability-list"), [])
        self.assertEqual([c["capability_id"] for c in packet["capabilities"]], ["export-csv", "search"])
        self.assertEqual({c["decision"] for c in packet["capabilities"]}, {"pending"})
        search = next(c for c in packet["capabilities"] if c["capability_id"] == "search")
        self.assertEqual(search["behaviors"], ["Matches titles case-insensitively."])
        self.assertEqual(packet["target"], OUTSIDE["target"])
        self.assertIn("2 pending", r.stderr)
        self.assertIn(str(packet_path), r.stderr)

    def test_out_selection_rerun_is_idempotent_and_never_overwrites_an_edited_packet(self) -> None:
        packet_path = self.tmp / "selection.json"
        self.assertEqual(self.compare("--out-selection", str(packet_path)).returncode, 0)
        first = packet_path.read_text(encoding="utf-8")
        self.assertEqual(self.compare("--out-selection", str(packet_path)).returncode, 0)
        self.assertEqual(packet_path.read_text(encoding="utf-8"), first)
        edited = first.replace('"pending"', '"build"', 1)
        packet_path.write_text(edited, encoding="utf-8")
        r = self.compare("--out-selection", str(packet_path))
        self.assertEqual(r.returncode, 2)
        self.assertIn("selection.json", r.stderr)
        self.assertEqual(packet_path.read_text(encoding="utf-8"), edited)


if __name__ == "__main__":
    unittest.main()
