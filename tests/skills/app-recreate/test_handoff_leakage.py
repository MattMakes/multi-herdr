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

from base import REPO, RECREATE, RecreateTestCase, bind, decision_file, load_schema, operator_decision
from intakelib import index
from intakelib.recreate import app_handoff, app_roles, app_scan, state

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
DEPENDS = {"receipt-print": ["cart-totals"]}
DECISIONS = {**{u: "build" for u in UNITS}, "export-csv": "later", "admin-panel": "never"}
DECISION = {"proceed": True, "target_language": "python", "destination_path": "/tmp/recreate-dest",
            "dependency_policy": "stdlib-only", "allowed_dependencies": [], "capabilities": DECISIONS}
WEB_PATH = "webpack/src/hiddenModule.ts"
UNICODE_PATH = "src/K" + chr(0xE4) + "sse/z" + chr(0xE4) + "hlung.js"
SOURCE_PATHS = ("src/cart/totals.js", "assets/brand/logo-mark.png", "rules.py", "ui/Cart View.py",
                UNICODE_PATH)
INVENTORY = {
    "task_id": TASK_ID,
    "source": {"kind": "git", "input": SOURCE_URL + ".git", "url": SOURCE_URL, "ref": None, "commit": COMMIT,
               "archive_sha256": None},
    "files": [{"path": p, "bytes": 10, "sha256": None, "language": "other", "role": "source"} for p in SOURCE_PATHS],
}
FINGERPRINTS = {
    "shingle_k": index.SHINGLE_K, "sample_mod": index.SAMPLE_MOD,
    "identifiers": sorted({n for n in index.IDENT_RE.findall(SOURCE_TEXT) if index.is_distinctive(n)}),
    "shingles": sorted(index.shingles(SOURCE_TEXT)),
    "paths": [WEB_PATH],
    "coverage": {"complete": True, "truncated": False, "fingerprinted": ["src/cart/totals.js"], "omitted": []},
}
GAP = {"path": "src/vendor/big.min.js", "reason": "too-large"}
FLEET = {"SKILL_INTAKE_MODE": "fleet", "HORCH_ROLE": "app-recreator", "HORCH_RECORD_ID": "rec-1"}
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
                  "headers": {"Authorization": "Bearer [REDACTED:token]"}, "password": "[REDACTED:secret]"}},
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
    ("root-level-path", "the rules come from rules.py at the top", "source-path"),
    ("spaced-path", "the screen is drawn by ui/Cart View.py.", "source-path"),
    ("unicode-path", f"the count is in {UNICODE_PATH} today", "source-path"),
    ("web-source-map-path", f"the bundle maps to {WEB_PATH} in the browser", "source-path"),
    ("html-entity-fence", "the tool prints &#96;&#96;&#96;x&#96;&#96;&#96; to the screen", "code-fence"),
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
    ("password-beside-marker", DATA, {"password": "hunter2hunter2 [REDACTED:secret]"}, "secret"),
    ("password-list", DATA, {"password": ["hunter2hunter2"]}, "secret"),
    ("password-unknown-marker", DATA, {"password": "[REDACTED:mine]"}, "secret"),
    ("nested-credentials", DATA, {"credentials": {"user": "[REDACTED:secret]", "pin": 4321}}, "secret"),
    ("cookie-beside-marker", DATA, "Cookie: sid=plainvalue [REDACTED:token]", "secret"),
    ("header-dict-beside-marker", DATA, {"headers": {"Cookie": "sid=plainvalue [REDACTED:token]"}}, "secret"),
    ("html-entity-fence", DATA, {"text": "&#126;&#126;&#126;\nhidden\n&#126;&#126;&#126;"}, "code-fence"),
]
PUBLIC_NAME_ABUSE = [
    ("route-holds-identifier", f"/api/{LEAKED_ID}/run", f"the tool calls {LEAKED_ID} once", "identifiers"),
    ("source-name", "widgetforge", "the tool acts like widgetforge does", "source-name"),
    ("source-path", "src/cart/totals.js", "the logic matches src/cart/totals.js exactly", "source-path"),
]
BAD_JSON = [
    ("huge-integer", '{"n": ' + "7" * 5000 + "}"),
    ("lone-surrogate", '{"s": "\\ud800"}'),
    ("nan", '{"n": NaN}'),
    ("infinite-float", '{"n": 1e999}'),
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
    ("c-path", ("commands", "test"), [["cat", "@C@/inventory.json"]], "leakage source-path"),
    ("d-path", ("modules", 0, "purpose"), "Mirrors @D@/drafts", "leakage source-path"),
    ("source-identifier", ("shared_types", 0, "name"), LEAKED_ID, "leakage identifiers"),
    ("source-name", ("shared_types", 0, "description"), "Like widgetforge money.", "leakage source-name"),
    ("missing-unit", ("modules", 1, "units"), ["ghost-unit"], "module unit ghost-unit was not handed off"),
    ("unknown-slot", ("asset_wiring", 0, "slot_id"), "image-ffffffffff", "unknown asset slot"),
    ("escape-path", ("modules", 0, "path"), "../outside", "schema"),
    ("absolute-path", ("asset_wiring", 0, "target_path"), "/etc/brand.png", "schema"),
    ("shell-string", ("commands", "test"), "make test", "schema"),
    ("repeated-module-id", ("modules", 1, "module_id"), "mod-cart-totals", "a module id repeats"),
    ("repeated-module-path", ("modules", 1, "path"), "src/ledger_0", "a module path repeats"),
    ("unit-in-2-modules", ("modules", 1, "units"), ["cart-totals", "receipt-print"], "unit cart-totals is in 2"),
    ("unknown-interface-owner", ("interfaces", 0, "owner_unit"), "ghost-owner", "unknown unit ghost-owner"),
    ("unknown-seam-unit", ("test_seams", 0, "units"), ["ghost-seam"], "unknown unit ghost-seam"),
    ("other-language", ("language",), "javascript", "language"),
    ("dependency-under-stdlib-only", ("dependencies",), ["requests"], "dependency requests"),
]
HOSTILE_PROSE = "\n" * 150_000 + " \t\r\n" * 20_000 + "1:\n" * 20_000
HOSTILE_DATA = {"a": "a" * 60_000 + "://", "b": "bearer " + "b" * 60_000, "c": "c" * 60_000,
                "d": "cookie:\n" * 10_000, "e": "x/" * 30_000}
HOSTILE_BLOCKS = {"numbered-listing"}


def make_spec(unit: str, wave: int = 0, depends_on: tuple[str, ...] | None = None) -> dict:
    spec = copy.deepcopy(SPEC_TEMPLATE)
    spec["spec_id"] = f"spec-{unit}"
    deps = list(DEPENDS.get(unit, [])) if depends_on is None else list(depends_on)
    spec["unit"] = {"unit_id": unit, "capability_id": unit, "depends_on": deps, "wave": wave}
    spec["provenance"] = {"unit_id": unit, "runs": ["r1"]}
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


class HandoffCase(RecreateTestCase):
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

    def bind_graph(self, listing_sha256: str) -> None:
        nodes = [{"capability_id": cid, "depends_on": DEPENDS.get(cid, []), "wave": 1 + len(DEPENDS.get(cid, [])),
                  "files": []} for cid in DECISIONS]
        bind(self.c, self.c / "graph.json", {"schema_version": 1, "units": {"nodes": nodes}, "cycles": [],
                                             "capability_list_sha256": listing_sha256})

    def decide(self, decision: dict) -> None:
        caps = [{"capability_id": cid} for cid in DECISIONS]
        listing = bind(self.c, self.c / "capabilities.json", {"schema_version": 1, "capabilities": caps})
        self.bind_graph(hashlib.sha256(listing.read_bytes()).hexdigest())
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

    def cli(self, command: str, *args, env: dict | None = None) -> subprocess.CompletedProcess:
        return self.run_recreate(command, "--task", str(self.c), *map(str, args), env=env)

    def task(self):
        return state.load(str(self.c))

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
        new = {key: i for key, i in self.incidents().items() if key not in before}
        self.assertEqual(len(new), 1)
        inc_id, incident = next(iter(new.items()))
        self.assertIn(check, incident["checks"])
        kept = self.d / "quarantine-cr" / f"{inc_id}-{unit}-spec.json"
        self.assertEqual(kept.read_bytes(), path.read_bytes())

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


class HandoffLeakageTest(HandoffCase):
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
        self.assertEqual((r.returncode, blocked_checks(r.stdout)), (1, HOSTILE_BLOCKS), r.stdout)

    def scan_seconds(self, copies: int) -> float:
        spec = make_spec("cart-totals")
        set_at(spec, THEN, "1:\n" * copies + "x/" * copies + " a" * copies)
        set_at(spec, DATA, {"a": "b/" * copies, "c": "Cookie:\n" * copies})
        task = self.task()
        started = time.perf_counter()
        app_scan.scan_spec(spec, task)
        return time.perf_counter() - started

    def test_scan_time_grows_linearly_with_the_input(self) -> None:
        small, large = self.scan_seconds(10_000), self.scan_seconds(80_000)
        self.assertLess(large, 16 * small + 0.5, (small, large))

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

    def round_spec(self, unit: str, n: int) -> dict:
        spec = make_spec(unit)
        spec["title"] = f"Order totals in round {n}"
        return spec

    def handoff_in_parallel(self, n: int) -> None:
        procs = [self.spawn_handoff(self.draft(self.round_spec(u, n))) for u in UNITS]
        codes = [(p.communicate(timeout=120)[1], p.returncode) for p in procs]
        self.assertEqual([c for _, c in codes], [0] * len(UNITS), codes)

    def test_parallel_handoffs_keep_every_package_item(self) -> None:
        for n in range(3):
            self.handoff_in_parallel(n)
            package = json.loads((self.k / "handoff" / "package.json").read_text())
            context = json.loads((self.k / "context.json").read_text())
            self.assertEqual(sorted(i["unit_id"] for i in package["items"]), sorted(UNITS))
            self.assertEqual(sorted(u["unit_id"] for u in context["units"]), sorted(UNITS))
            titles = {json.loads(self.handed_off(u).read_text())["title"] for u in UNITS}
            self.assertEqual(titles, {f"Order totals in round {n}"})
            self.assertEqual(app_handoff.verify_package(self.task()), [])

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

    def assert_contract_refused(self, units: list[str], contract: dict, problem: str) -> None:
        write(self.k / "contract.json", make_contract(units))
        self.assertEqual(self.cli("contract").returncode, 0)
        self.assertTrue((self.k / "contract-record.json").exists())
        write(self.k / "contract.json", contract)
        r = self.cli("contract")
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn(problem, r.stderr)
        self.assertFalse((self.k / "contract-record.json").exists())

    def test_contract_refusals(self) -> None:
        units = ["cart-totals", "receipt-print"]
        self.ready_for_contract(units)
        for label, path, value, problem in CONTRACT_BREAKS:
            with self.subTest(label):
                contract = make_contract(units)
                set_at(contract, path, fill(value, self.variables()))
                self.assert_contract_refused(units, contract, problem)

    def test_contract_follows_the_gate1_language_and_dependency_list(self) -> None:
        self.decide({**DECISION, "target_language": "Python", "dependency_policy": "approved-list",
                     "allowed_dependencies": ["attrs"]})
        self.ready_for_contract(["cart-totals"])
        contract = make_contract(["cart-totals"])
        contract["dependencies"] = ["attrs"]
        write(self.k / "contract.json", contract)
        self.assertEqual(self.cli("contract").returncode, 0)
        contract["dependencies"] = ["attrs", "requests"]
        self.assert_contract_refused(["cart-totals"], contract, "dependency requests")

    def test_contract_record_names_the_handoff_generation(self) -> None:
        self.ready_for_contract(["cart-totals"])
        self.assertEqual(self.cli("contract").returncode, 0)
        record = json.loads((self.k / "contract-record.json").read_text())
        self.assertEqual(record["generation"], app_handoff.generation(self.task()))
        spec = make_spec("cart-totals")
        spec["title"] = "Order totals with tax"
        self.handoff_ok(spec)
        self.assertNotEqual(record["generation"], app_handoff.generation(self.task()))

    def test_contract_of_an_older_handoff_generation_is_not_recorded(self) -> None:
        self.ready_for_contract(["cart-totals"])
        self.assertEqual(self.cli("contract").returncode, 0)
        self.assertEqual(app_roles.contract_state(self.task(), ["cart-totals"]), "recorded")
        spec = make_spec("cart-totals")
        spec["title"] = "Order totals with tax"
        self.handoff_ok(spec)
        self.assertEqual(app_roles.contract_state(self.task(), ["cart-totals"]), "written")

    def test_contract_refuses_a_spec_and_package_changed_together(self) -> None:
        self.ready_for_contract(["cart-totals"])
        spec = self.handed_off("cart-totals")
        spec.write_text(spec.read_text().replace("zero", "one"))
        package_path = self.k / "handoff" / "package.json"
        package = json.loads(package_path.read_text())
        package["items"][0]["sha256"] = hashlib.sha256(spec.read_bytes()).hexdigest()
        write(package_path, package)
        r = self.cli("contract")
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("K/handoff/package.json changed after the recreate step that recorded it", r.stderr)
        self.assertFalse((self.k / "contract-record.json").exists())

    def test_contract_refuses_a_tampered_handoff(self) -> None:
        self.ready_for_contract(["cart-totals"])
        spec = self.handed_off("cart-totals")
        spec.write_text(spec.read_text().replace("zero", "one"))
        r = self.cli("contract")
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("K/handoff/cart-totals/spec.json changed after the recreate step that recorded it", r.stderr)

    def leaky_draft(self) -> Path:
        spec = make_spec("cart-totals")
        set_at(spec, THEN, f"the tool calls {LEAKED_ID} once")
        return self.draft(spec)

    def test_quarantine_folder_link_into_k_is_not_followed(self) -> None:
        target = self.k / "units" / "cart-totals"
        target.mkdir(parents=True)
        (self.d / "quarantine-cr").symlink_to(target)
        r = self.cli("handoff", self.leaky_draft())
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertNotIn("Traceback", r.stderr)
        self.assertEqual(list(target.iterdir()), [])

    def test_incident_folder_link_into_k_is_not_followed(self) -> None:
        target = self.k / "units" / "incidents"
        target.mkdir(parents=True)
        (self.c / "contaminated").symlink_to(target)
        r = self.cli("handoff", self.leaky_draft())
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertNotIn("Traceback", r.stderr)
        self.assertEqual(list(target.iterdir()), [])

    def test_public_contract_names_do_not_exempt_parts_or_provenance(self) -> None:
        for label, name, text, check in PUBLIC_NAME_ABUSE:
            with self.subTest(label):
                spec = make_spec("cart-totals")
                spec["public_contract"].append({"kind": "other", "name": name, "description": "A public name."})
                set_at(spec, THEN, text)
                self.assert_scan_blocks(self.draft(spec), check)

    def assert_coverage_refused(self, fingerprints: dict, words: str) -> None:
        bind(self.c, self.c / "fingerprints.json", fingerprints)
        draft = self.draft(make_spec("cart-totals"))
        r = self.cli("handoff", draft)
        self.assertEqual((r.returncode, json.loads(r.stdout)["handed_off"]), (1, []), r.stderr)
        self.assertIn(words, r.stderr)
        self.assertEqual((self.incidents(), self.quarantined()), ({}, []))
        self.assertIn("fingerprints", blocked_checks(self.cli("scan", draft).stdout))

    def test_incomplete_fingerprint_coverage_is_refused(self) -> None:
        coverage = {"complete": False, "truncated": True, "fingerprinted": [], "omitted": [GAP]}
        self.assert_coverage_refused({**FINGERPRINTS, "coverage": coverage}, "src/vendor/big.min.js (too-large)")

    def test_fingerprints_without_coverage_are_refused(self) -> None:
        fingerprints = {k: v for k, v in FINGERPRINTS.items() if k != "coverage"}
        self.assert_coverage_refused(fingerprints, "no coverage")

    def test_missing_inventory_fails_closed(self) -> None:
        (self.c / "inventory.json").unlink()
        r = self.cli("handoff", self.draft(make_spec("cart-totals")))
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("inventory", r.stderr)

    def test_malformed_inventory_fails_closed(self) -> None:
        bind(self.c, self.c / "inventory.json", {"task_id": TASK_ID, "files": "src/cart/totals.js"})
        r = self.cli("handoff", self.draft(make_spec("cart-totals")))
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("inventory", r.stderr)

    def test_generic_json_keys_are_scanned(self) -> None:
        for label, doc, check in (("identifier", {LEAKED_ID: 1}, "identifiers"),
                                  ("path", {"src/cart/totals.js": 2}, "source-path")):
            with self.subTest(label):
                self.assert_scan_blocks(write(self.k / "notes" / f"{label}.json", doc), check)

    def test_stale_packet_approval_is_refused(self) -> None:
        packet = json.loads((self.c / "gate1-packet.json").read_text())
        bind(self.c, self.c / "gate1-packet.json", {**packet, "note": "triage ran again"})
        self.assert_gate_refused()

    def test_destination_in_the_checkout_is_refused(self) -> None:
        self.decide({**DECISION, "destination_path": str(REPO / "rebuilt")})
        self.assert_gate_refused()

    def test_context_rejection_publishes_nothing(self) -> None:
        self.decide({**DECISION, "dependency_policy": "approved-list", "allowed_dependencies": ["widgetforge"]})
        r = self.cli("handoff", self.draft(make_spec("cart-totals")))
        self.assertEqual((r.returncode, json.loads(r.stdout)["handed_off"]), (1, []), r.stderr)
        self.assertIn("context would leak", r.stderr)
        self.assertFalse(self.handed_off("cart-totals").exists())
        self.assertFalse((self.k / "handoff" / "package.json").exists())

    def test_context_rejection_keeps_the_previous_set(self) -> None:
        self.handoff_ok(make_spec("cart-totals"))
        before = {p: p.read_bytes() for p in (self.k / "context.json", self.k / "handoff" / "package.json")}
        self.decide({**DECISION, "dependency_policy": "approved-list", "allowed_dependencies": ["widgetforge"]})
        r = self.cli("handoff", self.draft(make_spec("receipt-print")))
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertFalse(self.handed_off("receipt-print").exists())
        self.assertEqual({p: p.read_bytes() for p in before}, before)

    def test_spec_too_large_after_formatting_is_not_published(self) -> None:
        spec = make_spec("cart-totals")
        set_at(spec, DATA, [0] * 125_000)
        path = self.d / "drafts" / "cart-totals" / "spec.json"
        path.parent.mkdir(parents=True)
        path.write_text(json.dumps(spec, separators=(",", ":")), encoding="utf-8")
        r = self.cli("handoff", path)
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("larger than", r.stderr)
        self.assertFalse(self.handed_off("cart-totals").exists())

    def test_unsupported_json_is_rejected_in_a_mixed_batch(self) -> None:
        for label, text in BAD_JSON:
            with self.subTest(label):
                bad = self.d / "drafts" / "stock-alerts" / "spec.json"
                bad.parent.mkdir(parents=True, exist_ok=True)
                bad.write_text(text, encoding="utf-8")
                r = self.cli("handoff", bad, self.draft(make_spec("cart-totals")))
                self.assertNotIn("Traceback", r.stderr)
                self.assertEqual((r.returncode, json.loads(r.stdout)["handed_off"]), (1, ["cart-totals"]))

    def test_unsupported_json_is_malformed_for_scan(self) -> None:
        for label, text in BAD_JSON:
            with self.subTest(label):
                path = self.k / "notes" / f"{label}.json"
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(text, encoding="utf-8")
                self.assert_scan_blocks(path, "malformed")

    def test_unit_metadata_must_match_the_plan(self) -> None:
        moved = make_spec("cart-totals")
        moved["unit"]["unit_id"] = "custom-unit"
        drafts = {"other-folder": self.draft(moved, unit="custom-unit"),
                  "ghost-dependency": self.draft(make_spec("cart-totals", depends_on=("ghost",))),
                  "missing-dependency": self.draft(make_spec("receipt-print", depends_on=()))}
        for label, path in drafts.items():
            with self.subTest(label):
                self.assert_rejected(path)
                self.assertEqual(list((self.k / "handoff").glob("*/spec.json")), [])

    def test_unit_id_must_equal_its_capability_id(self) -> None:
        spec = make_spec("cart-totals")
        spec["unit"]["capability_id"] = "receipt-print"
        r = self.cli("handoff", self.draft(spec))
        self.assertEqual((r.returncode, json.loads(r.stdout)["handed_off"]), (1, []), r.stderr)
        self.assertIn("unit_id cart-totals differs from capability_id receipt-print", r.stdout + r.stderr)
        self.assertFalse(self.handed_off("cart-totals").exists())
        self.assertFalse(self.handed_off("receipt-print").exists())

    def test_graph_of_another_capability_list_is_refused(self) -> None:
        self.bind_graph("0" * 64)
        r = self.cli("handoff", self.draft(make_spec("cart-totals")))
        self.assertEqual((r.returncode, json.loads(r.stdout)["handed_off"]), (1, []), r.stderr)
        self.assertIn("C/graph.json", r.stderr)
        self.assertFalse(self.handed_off("cart-totals").exists())

    def test_changed_graph_is_refused(self) -> None:
        path = self.c / "graph.json"
        path.write_text(path.read_text().replace('"depends_on": []', '"depends_on": ["price-rules"]', 1))
        r = self.cli("handoff", self.draft(make_spec("cart-totals")))
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("C/graph.json changed after the recreate step", r.stderr)

    def test_published_wave_comes_from_the_plan(self) -> None:
        self.handoff_ok(make_spec("cart-totals", wave=7), make_spec("receipt-print", wave=0))
        waves = {u: json.loads(self.handed_off(u).read_text())["unit"]["wave"] for u in ("cart-totals", "receipt-print")}
        self.assertEqual(waves, {"cart-totals": 1, "receipt-print": 2})
        context = json.loads((self.k / "context.json").read_text())
        self.assertEqual(context["waves"], [["cart-totals"], ["receipt-print"]])

    def test_coverage_ids_must_be_unique_and_resolved(self) -> None:
        breaks = {"repeated-behavior": lambda s: s["behaviors"][1].update(behavior_id="b1"),
                  "scenario-named-like-a-behavior": lambda s: s["scenarios"][0].update(scenario_id="b2"),
                  "unknown-behavior": lambda s: s["scenarios"][0].update(behavior_ids=["b9"]),
                  "expect-without-value": lambda s: s["scenarios"][0]["expect"][0].pop("value")}
        for label, change in breaks.items():
            with self.subTest(label):
                spec = make_spec("cart-totals")
                change(spec)
                self.assert_rejected(self.draft(spec))
                self.assertFalse(self.handed_off("cart-totals").exists())

    def test_provenance_holds_no_free_text(self) -> None:
        spec = make_spec("cart-totals")
        spec["provenance"]["notes"] = "copied from src/cart/totals.js"
        self.assert_rejected(self.draft(spec))
        bad_run = make_spec("cart-totals")
        bad_run["provenance"]["runs"] = ["/tmp/outside/src/cart"]
        self.assertNotEqual(self.schema_errors(bad_run, "app-unit-spec"), [])

    def test_http_seam_declares_its_replay(self) -> None:
        spec = make_spec("cart-totals")
        for value, valid in (("standin", True), ("none", True), ("live", False)):
            spec["test_seams"] = [{"seam_id": "api", "kind": "http", "description": "The JSON API.", "replay": value}]
            self.assertEqual(self.schema_errors(spec, "app-unit-spec") == [], valid, value)

    def scan_record(self, unit: str) -> dict:
        path = state.authority_root(self.task()) / "scans" / "D" / "drafts" / unit / "spec.json.json"
        return json.loads(path.read_text())

    def test_scan_records_the_draft_digest_in_the_authority_root(self) -> None:
        draft = self.draft(make_spec("cart-totals"))
        self.assertEqual(self.cli("scan", draft).returncode, 0)
        record = self.scan_record("cart-totals")
        self.assertEqual((record["passed"], record["sha256"]), (True, hashlib.sha256(draft.read_bytes()).hexdigest()))
        self.assertTrue(app_scan.draft_scan_passed(self.task(), "cart-totals"))
        draft.write_text(draft.read_text().replace("zero", "nothing"))
        self.assertFalse(app_scan.draft_scan_passed(self.task(), "cart-totals"))

    def test_a_failed_or_partial_scan_does_not_pass(self) -> None:
        self.assertEqual(self.cli("scan", self.leaky_draft()).returncode, 1)
        self.assertEqual(self.scan_record("cart-totals")["passed"], False)
        self.assertFalse(app_scan.draft_scan_passed(self.task(), "cart-totals"))
        draft = self.draft(make_spec("stock-alerts"))
        self.assertEqual(self.cli("scan", draft).returncode, 0)
        (draft.parent / "notes.txt").write_text("not scanned")
        self.assertFalse(app_scan.draft_scan_passed(self.task(), "stock-alerts"))
        self.assertFalse(app_scan.draft_scan_passed(self.task(), "price-rules"))


class FleetHandoffTest(HandoffCase):
    def roles_log(self, *lines: dict) -> None:
        path = state.authority_root(self.task()) / "roles.jsonl"
        path.write_text("".join(json.dumps(ln) + "\n" for ln in lines), encoding="utf-8")

    def role_lines(self, role: str, unit: str, end: dict | None) -> list[dict]:
        wid = f"{role}-1@{unit}"
        status = str(self.d / "units" / unit / "status" / f"{role}-1.json")
        start = {"kind": "start", "id": wid, "role": role, "unit": unit, "status_file": status}
        return [start] if end is None else [start, {"kind": "end", "id": wid, "at": "2026-12-06T10:20:00+00:00",
                                                     "incidents": [], **end}]

    def sanitized(self, unit: str, draft: Path) -> list[dict]:
        digest = hashlib.sha256(draft.read_bytes()).hexdigest()
        return self.role_lines("sanitizer", unit, {"state": "done",
                                                   "draft_sha256": {f"D/drafts/{unit}/spec.json": digest}})

    def fleet_handoff(self, draft: Path) -> subprocess.CompletedProcess:
        return self.cli("handoff", draft, env=FLEET)

    def assert_fleet_rejected(self, draft: Path, words: str) -> None:
        r = self.fleet_handoff(draft)
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn(words, r.stderr)
        self.assertFalse(self.handed_off("cart-totals").exists())

    def test_draft_with_no_sanitizer_result_is_rejected(self) -> None:
        self.assert_fleet_rejected(self.draft(make_spec("cart-totals")), "no sanitizer result")

    def test_draft_the_sanitizer_approved_crosses(self) -> None:
        draft = self.draft(make_spec("cart-totals"))
        self.roles_log(*self.role_lines("analyst", "cart-totals", {"state": "done"}),
                       *self.sanitized("cart-totals", draft))
        r = self.fleet_handoff(draft)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def test_draft_changed_after_the_sanitizer_is_rejected(self) -> None:
        draft = self.draft(make_spec("cart-totals"))
        self.roles_log(*self.sanitized("cart-totals", draft))
        draft.write_text(draft.read_text().replace("zero", "nothing"))
        self.assert_fleet_rejected(draft, "changed after the sanitizer")

    def test_analyst_after_the_sanitizer_is_rejected(self) -> None:
        draft = self.draft(make_spec("cart-totals"))
        self.roles_log(*self.sanitized("cart-totals", draft), *self.role_lines("analyst", "cart-totals", None))
        self.assert_fleet_rejected(draft, "still runs")

    def cart_steps(self) -> list[tuple[str, list[str]]]:
        r = self.cli("next")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        return [(a["step"], a["argv"]) for a in json.loads(r.stdout)["next"] if a["unit"] == "cart-totals"]

    def test_next_scans_a_draft_before_the_sanitizer(self) -> None:
        draft = self.draft(make_spec("cart-totals"))
        self.roles_log(*self.role_lines("analyst", "cart-totals", {"state": "done"}))
        scan = ("scan", ["recreate", "scan", "--task", str(self.c), str(draft)])
        self.assertEqual(self.cart_steps(), [scan])
        self.assertEqual(self.cli("scan", draft).returncode, 0)
        sanitizer = ["recreate", "spawn", "sanitizer", "--task", str(self.c), "--unit", "cart-totals"]
        self.assertEqual(self.cart_steps(), [("spawn-sanitizer", sanitizer)])
        draft.write_text(draft.read_text().replace("zero", "nothing"))
        self.assertEqual(self.cart_steps(), [scan])

    def test_failed_sanitizer_is_rejected(self) -> None:
        draft = self.draft(make_spec("cart-totals"))
        self.roles_log(*self.role_lines("sanitizer", "cart-totals", {"state": "error"}))
        self.assert_fleet_rejected(draft, "no sanitizer result")


if __name__ == "__main__":
    unittest.main()
