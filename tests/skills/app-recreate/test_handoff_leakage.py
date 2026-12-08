from __future__ import annotations

import base64
import copy
import hashlib
import json
import os
import subprocess
import sys
import time
import unittest
from pathlib import Path

from base import RECREATE, RecreateTestCase, bind, decision_file, operator_decision
from intakelib import index

TASK_ID = "20261206-101500-a1b2c3"
COMMIT = "4f0c2e9d1b7a3c5e8f6d2a1b9c0e7f3a5d8b6c4e"
SOURCE_URL = "https://github.com/acmeworks/widgetforge"
LEAKED_ID = "computeCartTotal_v2"
SOURCE_TEXT = (
    "export function computeCartTotal_v2(lineItems, discountTable) {\n"
    "  const subtotalInCents = lineItems.reduce((acc, row) => acc + row.unitPriceCents * row.quantity, 0);\n"
    "  return applyRegionalSurcharge(subtotalInCents, discountTable.regionCode, discountTable.tierLevel);\n"
    "}\n"
)
VERBATIM_RUN = (
    "lineItems.reduce((acc, row) => acc + row.unitPriceCents * row.quantity, 0); "
    "return applyRegionalSurcharge(subtotalInCents, discountTable.regionCode, discountTable.tierLevel);"
)
ENCODED_LEAK = base64.b64encode(f"the helper is {LEAKED_ID} in the code".encode()).decode()
SLOT = "image/assets/brand/logo-mark.png"
SLOT_CLEAN = "image-" + hashlib.sha256(SLOT.encode()).hexdigest()[:10]
BATCH = [f"batch-{n}" for n in range(8)]
UNITS = ["cart-totals", "receipt-print", "stock-alerts", "price-rules", *BATCH]
DECISIONS = {**{u: "build" for u in UNITS}, "export-csv": "later", "admin-panel": "never"}
DECISION = {"proceed": True, "target_language": "python", "destination_path": "/tmp/recreate-dest",
            "dependency_policy": "stdlib-only", "allowed_dependencies": [], "capabilities": DECISIONS}
INVENTORY = {
    "task_id": TASK_ID,
    "source": {"kind": "git", "input": SOURCE_URL + ".git", "url": SOURCE_URL, "ref": None, "commit": COMMIT,
               "archive_sha256": None},
    "files": [{"path": "src/cart/totals.js", "bytes": 10, "sha256": None, "language": "javascript",
               "role": "source"},
              {"path": "assets/brand/logo-mark.png", "bytes": 10, "sha256": None, "language": "other",
               "role": "asset"}],
}
FINGERPRINTS = {
    "shingle_k": index.SHINGLE_K, "sample_mod": index.SAMPLE_MOD,
    "identifiers": sorted({n for n in index.IDENT_RE.findall(SOURCE_TEXT) if index.is_distinctive(n)}),
    "shingles": sorted(index.shingles(SOURCE_TEXT)),
}
ASSETS = {"task_id": TASK_ID, "assets": [
    {"slot_id": SLOT, "kind": "image", "path": "assets/brand/logo-mark.png", "bytes": 10, "sha256": None,
     "constraints": {"format": "png", "width": 64, "height": 64}}]}
TASK_MANIFEST = {"task_id": TASK_ID, "skill": "app-recreate", "created": "2026-12-06T10:15:00+00:00",
                 "phase": "gate1"}
SPEC_TEMPLATE = {
    "spec_id": "",
    "unit": {},
    "title": "Order totals",
    "summary": "The unit computes the total of an order from its lines.",
    "behaviors": [
        {"behavior_id": "b1", "given": "an order with 2 lines", "when": "the operator asks for the total",
         "then": "the tool shows the sum of each price times its count"},
        {"behavior_id": "b2", "given": "an empty order", "when": "the operator asks for the total",
         "then": "the tool shows zero"},
    ],
    "state_model": {
        "entities": [{"name": "Order", "description": "A list of lines with a currency.",
                      "fields": [{"name": "lines", "type": "list of line", "description": "The order lines."}]}],
        "transitions": [{"from": "open", "to": "closed", "trigger": "the operator closes the order"}],
        "invariants": ["The total is never below zero."],
    },
    "ui_surface": {"screens": [{"screen_id": "total-view", "purpose": "Shows the total of 1 order.",
                                "controls": [{"control_id": "refresh", "kind": "button", "label": "Refresh",
                                              "behavior": "The total is computed again."}]}]},
    "test_seams": [{"seam_id": "total-cli", "kind": "cli", "description": "A command prints the total as JSON."}],
    "unknowns": ["The rounding of half cents was not observed."],
    "asset_refs": [{"slot_id": SLOT_CLEAN, "use": "The logo at the top of the total view."}],
    "public_contract": [{"kind": "http-route", "name": "/api/orders/total",
                         "description": "The route returns the total of 1 order."}],
    "example_payloads": [
        {"payload_id": "order-request", "description": "A request with 2 lines.", "format": "json",
         "direction": "request",
         "data": {"lines": [{"sku": "A-100", "qty": 2, "price_cents": 1250},
                            {"sku": "B-7", "qty": 1, "price_cents": 99}],
                  "currency": "EUR", "note": "import groceries", "memo": "let alice = team lead",
                  "headers": {"Authorization": "Bearer [REDACTED:token]"}, "password": "[REDACTED:password]"}},
        {"payload_id": "shopping-list", "description": "A plain text list from the operator.", "format": "text",
         "direction": "input", "data": "1: milk\n2: eggs\n3: bread\n4: coffee"},
    ],
    "scenarios": [
        {"scenario_id": "two-lines", "title": "The total of 2 lines", "behavior_ids": ["b1"],
         "steps": [{"action": "request", "target": "/api/orders/total",
                    "input": {"lines": [{"sku": "A-100", "qty": 2, "price_cents": 1250}]}}],
         "expect": [{"subject": "status", "op": "equals", "value": 200},
                    {"subject": "body", "path": "/total_cents", "op": "equals", "value": 2500}]},
    ],
    "provenance": {},
    "review": {"reviewer": "sanitizer", "status": "approved", "notes": "clean"},
}
THEN = ("behaviors", 0, "then")
DATA = ("example_payloads", 0, "data")
PROSE_LEAKS = [
    ("identifiers", f"the tool calls {LEAKED_ID} once", "identifiers"),
    ("zero-width", "the tool calls computeCart\u200bTotal_v2 once", "identifiers"),
    ("verbatim", VERBATIM_RUN, "verbatim"),
    ("code-fence", "the tool prints ```x``` to the screen", "code-fence"),
    ("code-line", "the result is shown\nimport groceries", "code-line"),
    ("diff", "the change is\n@@ -1,2 +1,2 @@\nshown here", "diff"),
    ("decompiler", "the ghidra output shows the total", "decompiler"),
    ("numbered-listing", "1: milk\n2: eggs\n3: bread", "numbered-listing"),
    ("source-name", "the tool acts like WidgetForge does", "source-name"),
    ("c-path", "the tool reads @C@/quarantine/src/a.txt", "source-path"),
    ("d-path", "the tool reads @D@/drafts/x", "source-path"),
    ("task-fragment", f"see ~/.local/state/app-recreate/contaminated/{TASK_ID}/quarantine", "source-path"),
    ("relative-source-path", "the logic matches src/cart/totals.js exactly", "source-path"),
    ("secret", "the key ghp_ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 opens it", "secret"),
    ("commit", f"the build of {COMMIT} behaves this way", "source-name"),
]
PAYLOAD_LEAKS = [
    ("identifier-key", DATA, {LEAKED_ID: 1}, "identifiers"),
    ("identifier-value", DATA, {"name": LEAKED_ID}, "identifiers"),
    ("verbatim", DATA, {"text": VERBATIM_RUN}, "verbatim"),
    ("c-path", DATA, {"file": "@C@/quarantine/src/cart/totals.js"}, "source-path"),
    ("percent-path", DATA, {"file": "file://@C_PCT@"}, "source-path"),
    ("double-percent-path", DATA, {"file": "@C_PCT2@"}, "source-path"),
    ("double-slash-path", DATA, {"file": "@C_DSLASH@"}, "source-path"),
    ("dot-segment-path", DATA, {"file": "@C_DOT@"}, "source-path"),
    ("backslash-path", DATA, {"file": "@C_BSLASH@"}, "source-path"),
    ("code-fence", DATA, {"text": "~~~\nhidden\n~~~"}, "code-fence"),
    ("bearer", DATA, {"headers": {"Authorization": "Bearer abcdef0123456789abcdef0123"}}, "secret"),
    ("password", DATA, {"password": "hunter2hunter2"}, "secret"),
    ("url-credentials", DATA, {"url": "https://admin:s3cretpass@example.com/x"}, "secret"),
    ("cookie-header", DATA, "Cookie: sid=9f8e7d6c5b4a39281706f5e4d3c2b1a0", "secret"),
    ("base64-identifier", DATA, {"blob": ENCODED_LEAK}, "identifiers"),
    ("source-name", DATA, {"vendor": "widgetforge"}, "source-name"),
    ("scenario-input", ("scenarios", 0, "steps", 0, "input"), {"fn": LEAKED_ID}, "identifiers"),
    ("scenario-expect", ("scenarios", 0, "expect", 1, "value"), {"token": "sk-live0123456789abcdefghij"},
     "secret"),
]
CONTRACT_TEMPLATE = {
    "schema_version": 1,
    "language": "python",
    "modules": [],
    "shared_types": [{"name": "Money", "kind": "record", "description": "An amount in minor units.",
                      "fields": [{"name": "minor", "type": "int", "description": "The amount."}]}],
    "interfaces": [{"name": "TotalsPort", "owner_unit": "", "description": "Computes totals.",
                    "operations": [{"name": "total_of", "inputs": [{"name": "order", "type": "Order"}],
                                    "output": "Money", "errors": ["EmptyInput"],
                                    "description": "Returns the total of 1 order."}]}],
    "test_seams": [{"seam_id": "cli-json", "kind": "cli", "units": [],
                    "description": "Each unit has 1 command that prints JSON."}],
    "asset_wiring": [{"slot_id": SLOT_CLEAN, "used_by": [], "target_path": "static/brand.png"}],
    "commands": {"build": [["python3", "-m", "compileall", "src"]],
                 "test": [["python3", "-m", "unittest", "discover", "-s", "tests"]]},
    "dependencies": [],
}
CONTRACT_BREAKS = [
    ("c-path", ("commands", "test"), [["cat", "@C@/inventory.json"]]),
    ("d-path", ("modules", 0, "purpose"), "Mirrors @D@/drafts"),
    ("source-identifier", ("shared_types", 0, "name"), LEAKED_ID),
    ("source-name", ("shared_types", 0, "description"), "Like widgetforge money."),
    ("missing-unit", ("modules", 1, "units"), ["ghost-unit"]),
    ("unknown-slot", ("asset_wiring", 0, "slot_id"), "image-ffffffffff"),
    ("escape-path", ("modules", 0, "path"), "../outside"),
    ("absolute-path", ("asset_wiring", 0, "target_path"), "/etc/brand.png"),
    ("shell-string", ("commands", "test"), "make test"),
]
HOSTILE_PROSE = "\n" * 150_000 + " \t\r\n" * 20_000 + "1:\n" * 20_000
HOSTILE_DATA = {"a": "a" * 60_000 + "://", "b": "bearer " + "b" * 60_000, "c": "c" * 60_000,
                "d": "cookie:\n" * 10_000, "e": "x/" * 30_000}


def make_spec(unit: str, wave: int = 0, depends_on: tuple[str, ...] = ()) -> dict:
    spec = copy.deepcopy(SPEC_TEMPLATE)
    spec["spec_id"] = f"spec-{unit}"
    spec["unit"] = {"unit_id": unit, "capability_id": unit, "depends_on": list(depends_on), "wave": wave}
    spec["provenance"] = {"unit_id": unit, "notes": "observed in run r1"}
    return spec


def make_contract(units: list[str]) -> dict:
    contract = copy.deepcopy(CONTRACT_TEMPLATE)
    contract["modules"] = [{"module_id": f"mod-{u}", "path": f"src/ledger_{i}", "units": [u],
                            "purpose": "Holds the code of 1 unit."} for i, u in enumerate(units)]
    contract["interfaces"][0]["owner_unit"] = units[0]
    contract["test_seams"][0]["units"] = list(units)
    contract["asset_wiring"][0]["used_by"] = [units[0]]
    return contract


def set_at(data, path: tuple, value) -> None:
    for key in path[:-1]:
        data = data[key]
    data[path[-1]] = value


def fill(value, variables: dict[str, str]):
    text = json.dumps(value)
    for token, real in variables.items():
        text = text.replace(token, json.dumps(real)[1:-1])
    return json.loads(text)


def write(path: Path, data) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, indent=2), encoding="utf-8")
    return path


def blocked_checks(stdout: str) -> set[str]:
    results = json.loads(stdout)["results"]
    return {f["check"] for r in results for f in r["findings"] if f["severity"] == "block"}


class HandoffLeakageTest(RecreateTestCase):
    def setUp(self) -> None:
        super().setUp()
        self.base = self.state / "app-recreate"
        self.c = self.base / "contaminated" / TASK_ID
        self.d = self.base / "drafts" / TASK_ID
        self.k = self.base / "clean" / TASK_ID
        self.make_sides()
        self.write_c_files()

    def make_sides(self) -> None:
        for sub in (self.c / "quarantine" / "src", self.c / "units", self.d / "drafts", self.k / "handoff"):
            sub.mkdir(parents=True)

    def write_c_files(self) -> None:
        write(self.c / "task.json", TASK_MANIFEST)
        files = {"inventory.json": INVENTORY, "fingerprints.json": FINGERPRINTS, "asset-manifest.json": ASSETS}
        for name, data in files.items():
            bind(self.c, self.c / name, data)
        self.decide(DECISION)

    def decide(self, decision: dict) -> None:
        caps = [{"capability_id": cid} for cid in DECISIONS]
        listing = bind(self.c, self.c / "capabilities.json", {"schema_version": 1, "capabilities": caps})
        packet = bind(self.c, self.c / "gate1-packet.json", {
            "status": "awaiting-operator", "capabilities": caps,
            "capability_list": {"sha256": hashlib.sha256(listing.read_bytes()).hexdigest()}})
        operator_decision(self.c, {**decision, "task_id": TASK_ID, "decided": "2026-12-06T10:15:00+00:00",
                                   "packet_sha256": hashlib.sha256(packet.read_bytes()).hexdigest()})

    def variables(self) -> dict[str, str]:
        c = str(self.c)
        return {"@C@": c, "@D@": str(self.d), "@C_PCT@": c.replace("/", "%2F"), "@C_PCT2@": c.replace("/", "%252F"),
                "@C_DSLASH@": c.replace("/", "//"), "@C_DOT@": c.replace("/", "/./"),
                "@C_BSLASH@": c.replace("/", "\\")}

    def draft(self, spec: dict, unit: str | None = None) -> Path:
        return write(self.d / "drafts" / (unit or spec["unit"]["unit_id"]) / "spec.json", spec)

    def cli(self, command: str, *args) -> subprocess.CompletedProcess:
        return self.run_recreate(command, "--task", str(self.c), *map(str, args))

    def handed_off(self, unit: str) -> Path:
        return self.k / "handoff" / unit / "spec.json"

    def quarantined(self) -> list[str]:
        folder = self.d / "quarantine-cr"
        return sorted(p.name for p in folder.glob("*")) if folder.is_dir() else []

    def incidents(self) -> dict[str, dict]:
        files = (self.c / "contaminated" / "incidents").glob("inc-*.json")
        return {p.stem: json.loads(p.read_text()) for p in files}

    def assert_scan_blocks(self, path: Path, check: str) -> None:
        r = self.cli("scan", path)
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn(check, blocked_checks(r.stdout))

    def assert_quarantined(self, path: Path, unit: str, check: str) -> None:
        before = set(self.incidents())
        r = self.cli("handoff", path)
        self.assertEqual((r.returncode, json.loads(r.stdout)["handed_off"]), (1, []), r.stderr)
        self.assertFalse(self.handed_off(unit).exists())
        new = [i for key, i in self.incidents().items() if key not in before]
        self.assertEqual(len(new), 1)
        self.assertIn(check, new[0]["checks"])
        self.assertTrue(any(n.endswith("spec.json") for n in self.quarantined()))

    def assert_leak(self, path: tuple, value, check: str) -> None:
        spec = make_spec("cart-totals")
        set_at(spec, path, fill(value, self.variables()))
        draft = self.draft(spec)
        self.assert_scan_blocks(draft, check)
        self.assert_quarantined(draft, "cart-totals", check)

    def handoff_ok(self, *specs: dict) -> None:
        for spec in specs:
            r = self.cli("handoff", self.draft(spec))
            self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def assert_rejected(self, path: Path) -> None:
        r = self.cli("handoff", path)
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertNotIn("Traceback", r.stderr)

    def test_valid_spec_with_typed_payloads_scans_clean(self) -> None:
        r = self.cli("scan", self.draft(make_spec("cart-totals")))
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def test_valid_spec_crosses_without_provenance_or_review(self) -> None:
        self.handoff_ok(make_spec("cart-totals"))
        clean = json.loads(self.handed_off("cart-totals").read_text())
        self.assertEqual(set(clean) & {"provenance", "review"}, set())
        self.assertEqual(clean["example_payloads"][0]["data"]["note"], "import groceries")
        self.assertEqual((self.quarantined(), self.incidents()), ([], {}))

    def test_package_records_the_sha256_of_each_spec(self) -> None:
        self.handoff_ok(make_spec("cart-totals"))
        package = json.loads((self.k / "handoff" / "package.json").read_text())
        item = package["items"][0]
        self.assertEqual((item["unit_id"], item["file"]), ("cart-totals", "cart-totals/spec.json"))
        self.assertEqual(item["sha256"], hashlib.sha256(self.handed_off("cart-totals").read_bytes()).hexdigest())

    def test_context_carries_language_policy_slots_and_waves(self) -> None:
        self.handoff_ok(make_spec("cart-totals"), make_spec("receipt-print", 1, ("cart-totals",)))
        context = json.loads((self.k / "context.json").read_text())
        self.assertEqual(context["target_language"], "python")
        self.assertEqual(context["dependency_policy"], {"policy": "stdlib-only", "allowed_dependencies": []})
        self.assertEqual([s["slot_id"] for s in context["asset_slots"]], [SLOT_CLEAN])
        self.assertEqual(context["waves"], [["cart-totals"], ["receipt-print"]])

    def test_context_units_name_dependencies_and_clean_out_folders(self) -> None:
        self.handoff_ok(make_spec("cart-totals"), make_spec("receipt-print", 1, ("cart-totals",)))
        units = {u["unit_id"]: u for u in json.loads((self.k / "context.json").read_text())["units"]}
        self.assertEqual(units["receipt-print"]["depends_on"], ["cart-totals"])
        self.assertEqual(units["receipt-print"]["out"], "units/receipt-print/out")

    def test_context_holds_no_source_text(self) -> None:
        self.handoff_ok(make_spec("cart-totals"))
        text = (self.k / "context.json").read_text().lower()
        forbidden = (str(self.c), str(self.d), "contaminated", "drafts/", "widgetforge", "acmeworks",
                     "assets/brand", COMMIT, "quarantine")
        self.assertEqual([f for f in forbidden if f.lower() in text], [])

    def test_slot_map_stays_on_the_contaminated_side(self) -> None:
        self.handoff_ok(make_spec("cart-totals"))
        self.assertEqual(json.loads((self.c / "asset-slots.json").read_text())["slots"], {SLOT_CLEAN: SLOT})

    def test_prose_leaks_are_blocked_and_quarantined(self) -> None:
        for label, text, check in PROSE_LEAKS:
            with self.subTest(label):
                self.assert_leak(THEN, text, check)

    def test_payload_and_scenario_leaks_are_blocked_and_quarantined(self) -> None:
        for label, path, value, check in PAYLOAD_LEAKS:
            with self.subTest(label):
                self.assert_leak(path, value, check)

    def test_public_contract_name_may_appear_in_payload_and_prose(self) -> None:
        spec = make_spec("cart-totals")
        spec["public_contract"].append({"kind": "library-api", "name": LEAKED_ID,
                                        "description": "The name must match for callers."})
        spec["example_payloads"][0]["data"]["call"] = LEAKED_ID
        set_at(spec, THEN, f"the {LEAKED_ID} entry point returns the sum")
        self.handoff_ok(spec)

    def assert_gate_refused(self) -> None:
        r = self.cli("handoff", self.draft(make_spec("cart-totals")))
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("GATE 1", r.stderr)
        self.assertFalse(self.handed_off("cart-totals").exists())

    def test_gate1_refuses_proceed_false(self) -> None:
        self.decide({**DECISION, "proceed": False})
        self.assert_gate_refused()

    def test_gate1_refuses_no_build_capability(self) -> None:
        self.decide({**DECISION, "capabilities": {k: "later" for k in DECISIONS}})
        self.assert_gate_refused()

    def test_gate1_refuses_a_missing_decision(self) -> None:
        decision_file(self.c).unlink()
        self.assert_gate_refused()

    def test_only_build_capabilities_cross(self) -> None:
        for unit in ("export-csv", "admin-panel", "not-listed"):
            with self.subTest(unit):
                r = self.cli("handoff", self.draft(make_spec(unit)))
                self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
                self.assertIn("build", r.stderr)
                self.assertFalse(self.handed_off(unit).exists())
        self.assertEqual(self.quarantined(), [])

    def test_unapproved_draft_is_rejected(self) -> None:
        spec = make_spec("cart-totals")
        spec["review"]["status"] = "rejected"
        self.assert_rejected(self.draft(spec))
        self.assertEqual(self.quarantined(), [])

    def test_schema_invalid_draft_is_rejected(self) -> None:
        spec = make_spec("cart-totals")
        del spec["behaviors"]
        self.assert_rejected(self.draft(spec))

    def test_draft_in_another_unit_folder_is_rejected(self) -> None:
        self.assert_rejected(self.draft(make_spec("stock-alerts"), unit="price-rules"))
        self.assertFalse(self.handed_off("price-rules").exists())

    def test_unknown_asset_slot_is_rejected(self) -> None:
        spec = make_spec("cart-totals")
        spec["asset_refs"] = [{"slot_id": "image-0000000000", "use": "A logo."}]
        self.assert_rejected(self.draft(spec))

    def test_symlink_into_the_contaminated_side_is_refused(self) -> None:
        secret = write(self.c / "quarantine" / "src" / "private.json", make_spec("cart-totals"))
        link = self.d / "drafts" / "cart-totals" / "spec.json"
        link.parent.mkdir(parents=True)
        link.symlink_to(secret)
        self.assert_rejected(link)
        self.assertEqual(self.quarantined(), [])
        self.assertEqual(self.cli("scan", secret).returncode, 2)

    def test_draft_outside_a_unit_folder_is_refused(self) -> None:
        self.assert_rejected(write(self.d / "loose.json", make_spec("cart-totals")))

    def test_deeply_nested_draft_is_refused(self) -> None:
        deep = self.d / "drafts" / "receipt-print" / "spec.json"
        deep.parent.mkdir(parents=True)
        deep.write_text("[" * 5000 + "]" * 5000)
        self.assert_rejected(deep)

    def test_oversized_draft_is_refused(self) -> None:
        self.assert_rejected(write(self.d / "drafts" / "stock-alerts" / "spec.json", {"pad": "x" * 3_000_000}))

    def test_hostile_text_shapes_scan_in_linear_time(self) -> None:
        spec = make_spec("cart-totals")
        set_at(spec, THEN, HOSTILE_PROSE)
        set_at(spec, DATA, HOSTILE_DATA)
        started = time.monotonic()
        r = self.cli("scan", self.draft(spec))
        self.assertLess(time.monotonic() - started, 30)
        self.assertNotIn("Traceback", r.stderr)
        self.assertIn(r.returncode, (0, 1))

    def test_symlinked_handoff_folder_is_refused(self) -> None:
        elsewhere = self.tmp / "elsewhere"
        elsewhere.mkdir()
        (self.k / "handoff" / "cart-totals").symlink_to(elsewhere)
        self.assert_rejected(self.draft(make_spec("cart-totals")))
        self.assertEqual(list(elsewhere.iterdir()), [])

    def test_missing_fingerprints_fail_closed(self) -> None:
        (self.c / "fingerprints.json").unlink()
        r = self.cli("handoff", self.draft(make_spec("cart-totals")))
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("fingerprints", r.stderr)

    def spawn_handoff(self, path: Path) -> subprocess.Popen:
        argv = [sys.executable, "-I", "-B", str(RECREATE), "handoff", "--task", str(self.c), str(path)]
        return subprocess.Popen(argv, stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=dict(os.environ))

    def handoff_in_parallel(self) -> None:
        procs = [self.spawn_handoff(self.draft(make_spec(u))) for u in UNITS]
        codes = [(p.communicate(timeout=120)[1], p.returncode) for p in procs]
        self.assertEqual([c for _, c in codes], [0] * len(UNITS), codes)

    def test_parallel_handoffs_keep_every_package_item(self) -> None:
        for _ in range(3):
            self.handoff_in_parallel()
            package = json.loads((self.k / "handoff" / "package.json").read_text())
            context = json.loads((self.k / "context.json").read_text())
            self.assertEqual(sorted(i["unit_id"] for i in package["items"]), sorted(UNITS))
            self.assertEqual(sorted(u["unit_id"] for u in context["units"]), sorted(UNITS))

    def ready_for_contract(self, units: list[str]) -> None:
        self.handoff_ok(*(make_spec(u) for u in units))
        write(self.k / "contract.json", make_contract(units))

    def test_contract_is_validated_and_recorded(self) -> None:
        self.ready_for_contract(["cart-totals", "receipt-print"])
        r = self.cli("contract")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        record = json.loads((self.k / "contract-record.json").read_text())
        self.assertEqual(record["sha256"], hashlib.sha256((self.k / "contract.json").read_bytes()).hexdigest())
        self.assertEqual(record["units"], ["cart-totals", "receipt-print"])

    def test_contract_needs_a_handoff_first(self) -> None:
        r = self.cli("contract")
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)

    def test_contract_refusals(self) -> None:
        units = ["cart-totals", "receipt-print"]
        self.ready_for_contract(units)
        for label, path, value in CONTRACT_BREAKS:
            with self.subTest(label):
                contract = make_contract(units)
                set_at(contract, path, fill(value, self.variables()))
                write(self.k / "contract.json", contract)
                r = self.cli("contract")
                self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
                self.assertFalse((self.k / "contract-record.json").exists())

    def test_contract_refuses_a_tampered_handoff(self) -> None:
        self.ready_for_contract(["cart-totals"])
        spec = self.handed_off("cart-totals")
        spec.write_text(spec.read_text().replace("zero", "one"))
        r = self.cli("contract")
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("K/handoff/cart-totals/spec.json changed after the recreate step that recorded it", r.stderr)


if __name__ == "__main__":
    unittest.main()
