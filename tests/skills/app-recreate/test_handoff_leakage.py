from __future__ import annotations

import argparse
import base64
import contextlib
import copy
import fcntl
import hashlib
import io
import json
import os
import random
import subprocess
import sys
import time
import unittest
from pathlib import Path
from unittest import mock
from urllib.parse import quote

from base import (REPO, RECREATE, RecreateTestCase, approvals_file, approve_drafts, bind, decision_file, load_schema,
                  operator_decision)
from intakelib import index
from intakelib.recreate import app_domain, app_handoff, app_roles, app_scan, authority, cmd_contract, state
from test_parallel_roles import RECORD_GRANTS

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
CART, RECEIPT, STOCK, PRICE = "u-0ca100000001", "u-1ec100000002", "u-2c0c00000003", "u-3a1c00000004"
BATCH = [f"u-ba7c0000000{n}" for n in range(8)]
OUTSIDE_NAMES = {CART: "cart-totals", RECEIPT: "receipt-print", STOCK: "stock-alerts", PRICE: "price-rules",
                 **{u: f"batch-{n}" for n, u in enumerate(BATCH)}}
UNITS = [CART, RECEIPT, STOCK, PRICE, *BATCH]
DEPENDS = {RECEIPT: [CART]}
LATER, NEVER = "u-1a7e00000005", "u-0e7e00000006"
OUTSIDE_NAMES.update({LATER: "export-csv", NEVER: "admin-panel"})
DECISIONS = {**{OUTSIDE_NAMES[u]: "build" for u in UNITS}, "export-csv": "later", "admin-panel": "never"}
DECISION = {"proceed": True, "target_language": "python", "destination_path": "/tmp/recreate-dest",
            "dependency_policy": "stdlib-only", "allowed_dependencies": [], "capabilities": DECISIONS}
WEB_PATH = "webpack/src/hiddenModule.ts"
UNICODE_PATH = "src/K" + chr(0xE4) + "sse/z" + chr(0xE4) + "hlung.js"
LONG_PATH = "docs/one two three four five six seven eight nine.md"
LONG_TOP_NAME = "a b c d e f g h i j.txt"
SOURCE_PATHS = ("src/cart/totals.js", "assets/brand/logo-mark.png", "rules.py", "ui/Cart View.py",
                UNICODE_PATH, "src/O'Brien.js", "deploy_widgets", "Makefile", "widget_core/sum.py", "ReadMeFirst",
                LONG_PATH, LONG_TOP_NAME)
DEEP_PREFIX = "a/" * 40
PERCENT_ENTITY = "%26%2396%3B" * 3
PERCENT_IDENTIFIER = "".join(f"%{b:02X}" for b in LEAKED_ID.encode())
ENCODED_PERCENT_LEAK = base64.b64encode(f"the helper is {PERCENT_IDENTIFIER} in the code".encode()).decode()
FULLWIDTH_ID = "".join(chr(ord(ch) + 0xFEE0) for ch in LEAKED_ID)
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
    "unknowns": ["The rounding of half cents was not observed.", "The Makefile of the tool was not observed."],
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
    ("apostrophe-path", "the parser is in src/O'Brien.js today", "source-path"),
    ("quoted-apostrophe-path", "the parser is in 'src/O'Brien.js' today", "source-path"),
    ("quoted-path", "the logic is in 'src/cart/totals.js', as before", "source-path"),
    ("extensionless-top-name", "run deploy_widgets first", "source-path"),
    ("deep-path", f"the file is {DEEP_PREFIX}src/cart/totals.js", "source-path"),
    ("percent-encoded-entity-fence", f"the tool prints {PERCENT_ENTITY}x{PERCENT_ENTITY} to the screen", "code-fence"),
    ("base64-of-percent-identifier", f"the blob {ENCODED_PERCENT_LEAK} is sent", "identifiers"),
    ("capability-id", "the cart-totals part sums the lines", "source-name"),
    ("source-folder-name", "the widget_core part sums the lines", "source-name"),
    ("camel-case-top-name", "run ReadMeFirst first", "source-path"),
    ("long-spaced-path", f"the notes are in {LONG_PATH} today", "source-path"),
    ("long-spaced-top-name", f"the notes are in {LONG_TOP_NAME} today", "source-path"),
    ("percent-fullwidth-identifier", f"the tool calls {quote(FULLWIDTH_ID)} once", "identifiers"),
    ("entity-zero-width-identifier", "the tool calls computeCart&#8203;Total_v2 once", "identifiers"),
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
    ("repeated-module-id", ("modules", 1, "module_id"), f"mod-{CART}", "a module id repeats"),
    ("repeated-module-path", ("modules", 1, "path"), "src/ledger_0", "a module path repeats"),
    ("unit-in-2-modules", ("modules", 1, "units"), [CART, RECEIPT], f"unit {CART} is in 2"),
    ("unknown-interface-owner", ("interfaces", 0, "owner_unit"), "ghost-owner", "unknown unit ghost-owner"),
    ("unknown-seam-unit", ("test_seams", 0, "units"), ["ghost-seam"], "unknown unit ghost-seam"),
    ("other-language", ("language",), "javascript", "language"),
    ("dependency-under-stdlib-only", ("dependencies",), ["requests"], "dependency requests"),
    ("boolean-schema-version", ("schema_version",), True, "schema"),
]
MONEY = CONTRACT_TEMPLATE["shared_types"][0]
MINOR = MONEY["fields"][0]
PORT = CONTRACT_TEMPLATE["interfaces"][0]
TOTAL_OF = PORT["operations"][0]
SEAM = CONTRACT_TEMPLATE["test_seams"][0]
NAME_CLASHES = [
    ("repeated-shared-type", ("shared_types",), [MONEY, {**MONEY, "fields": [{**MINOR, "type": "str"}]}],
     "the type name Money repeats"),
    ("type-and-interface-name", ("interfaces", 0, "name"), "Money", "the type name Money repeats"),
    ("repeated-interface", ("interfaces",), [{**PORT, "owner_unit": "@CART@"}, {**PORT, "owner_unit": "@RECEIPT@"}],
     "the type name TotalsPort repeats"),
    ("repeated-field", ("shared_types", 0, "fields"), [MINOR, {**MINOR, "type": "str"}],
     "the field minor repeats in Money"),
    ("repeated-operation", ("interfaces", 0, "operations"), [TOTAL_OF, TOTAL_OF],
     "the operation total_of repeats in TotalsPort"),
    ("repeated-input", ("interfaces", 0, "operations", 0, "inputs"), TOTAL_OF["inputs"] * 2,
     "the input order repeats in TotalsPort.total_of"),
    ("repeated-seam", ("test_seams",), [{**SEAM, "units": ["@CART@"]}] * 2, "the seam id cli-json repeats"),
]
BAD_OPERANDS = [("length-object", "length", {"n": 1}), ("length-negative", "length", -1),
                ("length-boolean", "length", True), ("length-float", "length", 1.5), ("gte-string", "gte", "5"),
                ("lte-boolean", "lte", False), ("type-unknown", "type", "thing"), ("type-number", "type", 3)]
GOOD_OPERANDS = [("length-zero", "length", 0), ("gte-float", "gte", -2.5), ("lte-integer", "lte", 10),
                 ("type-array", "type", "array"), ("equals-object", "equals", {"n": 1})]
HOSTILE_PROSE = "\n" * 150_000 + " \t\r\n" * 20_000 + "1:\n" * 20_000
HOSTILE_DATA = {"a": "a" * 60_000 + "://", "b": "bearer " + "b" * 60_000, "c": "c" * 60_000,
                "d": "cookie:\n" * 10_000, "e": "x/" * 30_000}
HOSTILE_BLOCKS = {"numbered-listing", "schema"}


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

    def bind_graph(self, listing_sha256: str) -> str:
        nodes = [{"capability_id": OUTSIDE_NAMES[u], "depends_on": [OUTSIDE_NAMES[d] for d in DEPENDS.get(u, [])],
                  "wave": 1 + len(DEPENDS.get(u, [])), "files": []} for u in OUTSIDE_NAMES]
        path = bind(self.c, self.c / "graph.json", {"schema_version": 1, "units": {"nodes": nodes}, "cycles": [],
                                                    "capability_list_sha256": listing_sha256})
        return hashlib.sha256(path.read_bytes()).hexdigest()

    def decide(self, decision: dict) -> bytes:
        caps = [{"capability_id": cid, "clean_id": unit} for unit, cid in OUTSIDE_NAMES.items()]
        doc = {"schema_version": 1, "capabilities": caps}
        listing = bind(self.c, self.c / "capabilities.json", doc)
        state.record_clean_ids(self.task(), doc)
        graph_sha256 = self.bind_graph(hashlib.sha256(listing.read_bytes()).hexdigest())
        packet = bind(self.c, self.c / "gate1-packet.json", {
            "status": "awaiting-operator", "capabilities": caps,
            "capability_list": {"sha256": hashlib.sha256(listing.read_bytes()).hexdigest()}})
        path = operator_decision(self.c, {**decision, "task_id": TASK_ID, "decided": "2026-12-06T10:15:00+00:00",
                                          "packet_sha256": hashlib.sha256(packet.read_bytes()).hexdigest(),
                                          "graph_sha256": graph_sha256})
        return path.read_bytes()

    def variables(self) -> dict[str, str]:
        c = str(self.c)
        return {"@C@": c, "@D@": str(self.d), "@C_PCT@": c.replace("/", "%2F"), "@C_PCT2@": c.replace("/", "%252F"),
                "@C_DSLASH@": c.replace("/", "//"), "@C_DOT@": c.replace("/", "/./"),
                "@C_BSLASH@": c.replace("/", "\\"), "@CART@": CART, "@RECEIPT@": RECEIPT}

    def unapproved(self, spec: dict, unit: str | None = None) -> Path:
        return write(self.d / "drafts" / (unit or spec["unit"]["unit_id"]) / "spec.json", spec)

    def draft(self, spec: dict, unit: str | None = None) -> Path:
        path = self.unapproved(spec, unit)
        approve_drafts(self.c, path)
        return path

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
        spec = make_spec(CART)
        set_at(spec, path, fill(value, self.variables()))
        draft = self.draft(spec)
        self.assert_scan_blocks(draft, check)
        self.assert_quarantined(draft, CART, check)

    def handoff_ok(self, *specs: dict) -> None:
        for spec in specs:
            r = self.cli("handoff", self.draft(spec))
            self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def assert_rejected(self, path: Path) -> None:
        r = self.cli("handoff", path)
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertNotIn("Traceback", r.stderr)

    def round_spec(self, unit: str, n: int) -> dict:
        spec = make_spec(unit)
        spec["title"] = f"Order totals in round {n}"
        return spec

    def ready_for_contract(self, units: list[str]) -> None:
        self.handoff_ok(*(make_spec(u) for u in units))
        write(self.k / "contract.json", make_contract(units))

    def published(self) -> dict[str, bytes]:
        paths = [self.k / "context.json", self.k / "handoff" / "package.json", *self.k.glob("handoff/*/spec.json")]
        return {str(p.relative_to(self.k)): p.read_bytes() for p in paths if p.is_file()}

    def transition_held(self) -> bool:
        fd = os.open(state.authority_root(self.task()) / state.TRANSITION_LOCK, os.O_RDWR | os.O_CREAT, 0o600)
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            return True
        finally:
            os.close(fd)
        return False

    def contract_in_process(self, during) -> int:
        original = cmd_contract._problems

        def probe(*args):
            during()
            return original(*args)

        quiet = io.StringIO()
        with mock.patch.object(cmd_contract, "_problems", probe), contextlib.redirect_stdout(quiet), \
                contextlib.redirect_stderr(quiet):
            return cmd_contract.run(argparse.Namespace(task=str(self.c)))

    def handoff_in_process(self, spec: dict, during) -> tuple[list[str], list[str]]:
        original = app_scan.scan_spec

        def probe(clean, task):
            during()
            return original(clean, task)

        with mock.patch.object(app_scan, "scan_spec", probe):
            return app_handoff.handoff(self.task(), [str(self.draft(spec))])

    def package(self) -> dict:
        return json.loads((self.k / "handoff" / "package.json").read_text())

    def approve_names(self, doc) -> None:
        path = state.operator_root(self.task()) / "public-names.json"
        state.private_root(path.parent)
        path.write_bytes(doc if isinstance(doc, bytes) else json.dumps(doc).encode())


class HandoffLeakageTest(HandoffCase):
    def test_valid_spec_with_typed_payloads_scans_clean(self) -> None:
        r = self.cli("scan", self.draft(make_spec(CART)))
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def test_valid_spec_crosses_without_provenance_or_review(self) -> None:
        self.handoff_ok(make_spec(CART))
        clean = json.loads(self.handed_off(CART).read_text())
        self.assertEqual(set(clean) & {"provenance", "review"}, set())
        self.assertEqual(clean["example_payloads"][0]["data"]["note"], "import groceries")
        self.assertEqual((self.quarantined(), self.incidents()), ([], {}))

    def test_package_records_the_sha256_of_each_spec(self) -> None:
        self.handoff_ok(make_spec(CART))
        package = json.loads((self.k / "handoff" / "package.json").read_text())
        item = package["items"][0]
        self.assertEqual((item["unit_id"], item["file"]), (CART, f"{CART}/spec.json"))
        self.assertEqual(item["sha256"], hashlib.sha256(self.handed_off(CART).read_bytes()).hexdigest())

    def test_context_carries_language_policy_slots_and_waves(self) -> None:
        self.handoff_ok(make_spec(CART), make_spec(RECEIPT, 1, (CART,)))
        context = json.loads((self.k / "context.json").read_text())
        self.assertEqual(context["target_language"], "python")
        self.assertEqual(context["dependency_policy"], {"policy": "stdlib-only", "allowed_dependencies": []})
        self.assertEqual([s["slot_id"] for s in context["asset_slots"]], [SLOT_CLEAN])
        self.assertEqual(context["waves"], [[CART], [RECEIPT]])

    def test_context_units_name_dependencies_and_clean_out_folders(self) -> None:
        self.handoff_ok(make_spec(CART), make_spec(RECEIPT, 1, (CART,)))
        units = {u["unit_id"]: u for u in json.loads((self.k / "context.json").read_text())["units"]}
        self.assertEqual(units[RECEIPT]["depends_on"], [CART])
        self.assertEqual(units[RECEIPT]["out"], f"units/{RECEIPT}/out")

    def test_context_holds_no_source_text(self) -> None:
        self.handoff_ok(make_spec(CART))
        text = (self.k / "context.json").read_text().lower()
        forbidden = (str(self.c), str(self.d), "contaminated", "drafts/", "widgetforge", "acmeworks",
                     "assets/brand", COMMIT, "quarantine")
        self.assertEqual([f for f in forbidden if f.lower() in text], [])

    def test_slot_map_stays_on_the_contaminated_side(self) -> None:
        self.handoff_ok(make_spec(CART))
        self.assertEqual(json.loads((self.c / "asset-slots.json").read_text())["slots"], {SLOT_CLEAN: SLOT})

    def test_prose_leaks_are_blocked_and_quarantined(self) -> None:
        for label, text, check in PROSE_LEAKS:
            with self.subTest(label):
                self.assert_leak(THEN, text, check)

    def test_payload_and_scenario_leaks_are_blocked_and_quarantined(self) -> None:
        for label, path, value, check in PAYLOAD_LEAKS:
            with self.subTest(label):
                self.assert_leak(path, value, check)

    def public_name_spec(self) -> dict:
        spec = make_spec(CART)
        spec["public_contract"].append({"kind": "library-api", "name": LEAKED_ID,
                                        "description": "The name must match for callers."})
        spec["example_payloads"][0]["data"]["call"] = LEAKED_ID
        set_at(spec, THEN, f"the {LEAKED_ID} entry point returns the sum")
        return spec

    def test_an_operator_approved_public_name_may_appear_in_payload_and_prose(self) -> None:
        self.approve_names({"public_names": [LEAKED_ID]})
        self.handoff_ok(self.public_name_spec())

    def test_a_declared_public_name_without_approval_is_blocked(self) -> None:
        r = self.cli("scan", self.draft(self.public_name_spec()))
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        details = [f["detail"] for res in json.loads(r.stdout)["results"] for f in res["findings"]]
        self.assertTrue(any("O/public-names.json" in d and LEAKED_ID in d for d in details), details)

    def test_approval_is_for_the_exact_whole_name(self) -> None:
        for label, approved in (("other-case", LEAKED_ID.upper()), ("longer-name", f"{LEAKED_ID}(order)")):
            with self.subTest(label):
                self.approve_names({"public_names": [approved]})
                self.assert_scan_blocks(self.draft(self.public_name_spec()), "identifiers")

    def test_a_damaged_public_names_file_is_a_refusal(self) -> None:
        damaged = {"not-json": b"{", "repeated-name": {"public_names": ["a", "a"]},
                   "too-many": {"public_names": [f"n{i}" for i in range(501)]},
                   "too-long": {"public_names": ["n" * 201]}, "empty-name": {"public_names": [""]},
                   "not-a-list": {"public_names": "a"}, "other-key": {"public_names": [], "names": []},
                   "not-an-object": [LEAKED_ID]}
        for label, doc in damaged.items():
            with self.subTest(label):
                self.approve_names(doc)
                r = self.cli("scan", self.draft(make_spec(CART)))
                self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
                self.assertIn("public-names", blocked_checks(r.stdout))

    def test_a_linked_public_names_file_is_a_refusal(self) -> None:
        real = write(self.tmp / "names.json", {"public_names": [LEAKED_ID]})
        path = state.operator_root(self.task()) / "public-names.json"
        path.symlink_to(real)
        self.assert_scan_blocks(self.draft(self.public_name_spec()), "public-names")

    def test_contract_exempts_only_an_approved_public_name(self) -> None:
        self.approve_names({"public_names": [LEAKED_ID]})
        self.handoff_ok(self.public_name_spec())
        contract = make_contract([CART])
        contract["shared_types"][0]["description"] = f"The value that {LEAKED_ID} returns."
        write(self.k / "contract.json", contract)
        self.assertEqual(self.cli("contract").returncode, 0)
        self.approve_names({"public_names": []})
        r = self.cli("contract")
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("leakage identifiers", r.stderr)

    def assert_gate_refused(self) -> None:
        r = self.cli("handoff", self.draft(make_spec(CART)))
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("GATE 1", r.stderr)
        self.assertFalse(self.handed_off(CART).exists())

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
        for unit in (LATER, NEVER, "not-listed", OUTSIDE_NAMES[CART]):
            with self.subTest(unit):
                r = self.cli("handoff", self.draft(make_spec(unit)))
                self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
                self.assertIn("build", r.stderr)
                self.assertFalse(self.handed_off(unit).exists())
        self.assertEqual(self.quarantined(), [])

    def test_unapproved_draft_is_rejected(self) -> None:
        spec = make_spec(CART)
        spec["review"]["status"] = "rejected"
        self.assert_rejected(self.draft(spec))
        self.assertEqual(self.quarantined(), [])

    def test_schema_invalid_draft_is_rejected(self) -> None:
        spec = make_spec(CART)
        del spec["behaviors"]
        self.assert_rejected(self.draft(spec))

    def test_draft_in_another_unit_folder_is_rejected(self) -> None:
        self.assert_rejected(self.draft(make_spec(STOCK), unit=PRICE))
        self.assertFalse(self.handed_off(PRICE).exists())

    def test_unknown_asset_slot_is_rejected(self) -> None:
        spec = make_spec(CART)
        spec["asset_refs"] = [{"slot_id": "image-0000000000", "use": "A logo."}]
        self.assert_rejected(self.draft(spec))

    def test_symlink_into_the_contaminated_side_is_refused(self) -> None:
        secret = write(self.c / "quarantine" / "src" / "private.json", make_spec(CART))
        link = self.d / "drafts" / CART / "spec.json"
        link.parent.mkdir(parents=True)
        link.symlink_to(secret)
        self.assert_rejected(link)
        self.assertEqual(self.quarantined(), [])
        self.assertEqual(self.cli("scan", secret).returncode, 2)

    def test_draft_outside_a_unit_folder_is_refused(self) -> None:
        self.assert_rejected(write(self.d / "loose.json", make_spec(CART)))

    def test_deeply_nested_draft_is_refused(self) -> None:
        deep = self.d / "drafts" / RECEIPT / "spec.json"
        deep.parent.mkdir(parents=True)
        deep.write_text("[" * 5000 + "]" * 5000)
        self.assert_rejected(deep)

    def test_oversized_draft_is_refused(self) -> None:
        self.assert_rejected(write(self.d / "drafts" / STOCK / "spec.json", {"pad": "x" * 3_000_000}))

    def test_hostile_text_shapes_scan_in_linear_time(self) -> None:
        spec = make_spec(CART)
        set_at(spec, THEN, HOSTILE_PROSE)
        set_at(spec, DATA, HOSTILE_DATA)
        started = time.monotonic()
        r = self.cli("scan", self.draft(spec))
        self.assertLess(time.monotonic() - started, 30)
        self.assertNotIn("Traceback", r.stderr)
        self.assertEqual((r.returncode, blocked_checks(r.stdout)), (1, HOSTILE_BLOCKS), r.stdout)

    def scan_seconds(self, prose: str, data: dict) -> float:
        spec = make_spec(CART)
        set_at(spec, THEN, prose)
        set_at(spec, DATA, data)
        task = self.task()
        started = time.process_time()
        app_scan.scan_spec(spec, task)
        return time.process_time() - started

    def test_scan_time_grows_linearly_with_the_input(self) -> None:
        shapes = {"lines-and-slashes": lambda n: ("1:\n" * n + "x/" * n + " a" * n,
                                                  {"a": "b/" * n, "c": "Cookie:\n" * n}),
                  "encodings": lambda n: ("%2526%2523" * n + "&amp;" * n, {"a": "%41" * n}),
                  "path-punctuation": lambda n: ("'a'/(b)/" * n + " x" * n, {"a": "'src/'" * n})}
        for label, shape in shapes.items():
            with self.subTest(label):
                small, large = self.scan_seconds(*shape(10_000)), self.scan_seconds(*shape(80_000))
                self.assertLess(large, 16 * small + 0.5, (small, large))

    def path_scan_seconds(self, depth: int, text: str) -> float:
        files = [*INVENTORY["files"], {**INVENTORY["files"][0], "path": "a/" * depth + "x.js"}]
        bind(self.c, self.c / "inventory.json", {**INVENTORY, "files": files})
        scan = app_scan.Scan(app_scan.load_wall(self.task()), frozenset())
        started = time.process_time()
        scan.paths(text)
        elapsed = time.process_time() - started
        self.assertNotIn("source-path", scan.found)
        return elapsed

    def test_any_listed_path_in_prose_is_found(self) -> None:
        letters = "abcdefghijklmnopqrstuvwxyz0123456789_-"
        for seed in range(300):
            with self.subTest(seed=seed):
                rng = random.Random(seed)
                word = lambda: "".join(rng.choice(letters) for _ in range(rng.randint(1, 6)))
                part = lambda: " ".join(word() for _ in range(rng.randint(1, 3)))
                path = "/".join([part() for _ in range(rng.randint(0, 5))] + [part() + ".js"])
                source = app_scan.source_paths({"files": [{"path": path}]}, {})
                scan = app_scan.Scan(app_scan.Wall((), None, source, True, None, frozenset(), frozenset()), frozenset())
                text = f"{part()} {rng.choice(['', '(', '['])}{path}{rng.choice(['', '.', ',', ')', ';'])} {part()}"
                scan.paths(text)
                self.assertIn("source-path", scan.found, (seed, path, text))

    def test_path_scan_time_of_other_text_does_not_grow_with_the_inventory_depth(self) -> None:
        shallow, deep = self.path_scan_seconds(8, "b/" * 50_000), self.path_scan_seconds(64, "b/" * 50_000)
        self.assertLess(deep, 3 * shallow + 0.1, (shallow, deep))

    def test_path_scan_time_grows_at_most_linearly_with_the_inventory_depth(self) -> None:
        shallow, deep = self.path_scan_seconds(8, "a/" * 50_000), self.path_scan_seconds(64, "a/" * 50_000)
        self.assertLess(deep, 16 * shallow + 0.25, (shallow, deep))

    def test_symlinked_handoff_folder_is_refused(self) -> None:
        elsewhere = self.tmp / "elsewhere"
        elsewhere.mkdir()
        (self.k / "handoff" / CART).symlink_to(elsewhere)
        self.assert_rejected(self.draft(make_spec(CART)))
        self.assertEqual(list(elsewhere.iterdir()), [])

    def test_missing_fingerprints_fail_closed(self) -> None:
        (self.c / "fingerprints.json").unlink()
        r = self.cli("handoff", self.draft(make_spec(CART)))
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("fingerprints", r.stderr)

    def spawn_handoff(self, path: Path) -> subprocess.Popen:
        argv = [sys.executable, "-I", "-B", str(RECREATE), "handoff", "--task", str(self.c), str(path)]
        return subprocess.Popen(argv, stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=dict(os.environ))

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

    def test_contract_is_validated_and_recorded(self) -> None:
        self.ready_for_contract([CART, RECEIPT])
        r = self.cli("contract")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        record = json.loads((self.k / "contract-record.json").read_text())
        self.assertEqual(record["sha256"], hashlib.sha256((self.k / "contract.json").read_bytes()).hexdigest())
        self.assertEqual(record["units"], [CART, RECEIPT])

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
        units = [CART, RECEIPT]
        self.ready_for_contract(units)
        for label, path, value, problem in CONTRACT_BREAKS:
            with self.subTest(label):
                contract = make_contract(units)
                set_at(contract, path, fill(value, self.variables()))
                self.assert_contract_refused(units, contract, problem)

    def test_contract_follows_the_gate1_language_and_dependency_list(self) -> None:
        self.decide({**DECISION, "target_language": "Python", "dependency_policy": "approved-list",
                     "allowed_dependencies": ["attrs"]})
        self.ready_for_contract([CART])
        contract = make_contract([CART])
        contract["dependencies"] = ["attrs"]
        write(self.k / "contract.json", contract)
        self.assertEqual(self.cli("contract").returncode, 0)
        contract["dependencies"] = ["attrs", "requests"]
        self.assert_contract_refused([CART], contract, "dependency requests")

    def test_contract_record_names_the_handoff_generation(self) -> None:
        self.ready_for_contract([CART])
        self.assertEqual(self.cli("contract").returncode, 0)
        record = json.loads((self.k / "contract-record.json").read_text())
        digests = {key: hashlib.sha256(path.read_bytes()).hexdigest() for key, path in (
            ("package_sha256", self.k / "handoff" / "package.json"), ("context_sha256", self.k / "context.json"),
            ("decision_sha256", decision_file(self.c)))}
        self.assertEqual(record["generation"], digests)
        spec = make_spec(CART)
        spec["title"] = "Order totals with tax"
        self.handoff_ok(spec)
        self.assertNotEqual(record["generation"], app_handoff.generation(self.task()))

    def test_contract_of_an_older_handoff_generation_is_not_recorded(self) -> None:
        self.ready_for_contract([CART])
        self.assertEqual(self.cli("contract").returncode, 0)
        self.assertEqual(app_roles.contract_state(self.task(), [CART]), "recorded")
        spec = make_spec(CART)
        spec["title"] = "Order totals with tax"
        self.handoff_ok(spec)
        self.assertEqual(app_roles.contract_state(self.task(), [CART]), "written")

    def test_contract_refuses_a_spec_and_package_changed_together(self) -> None:
        self.ready_for_contract([CART])
        spec = self.handed_off(CART)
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
        self.ready_for_contract([CART])
        spec = self.handed_off(CART)
        spec.write_text(spec.read_text().replace("zero", "one"))
        r = self.cli("contract")
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn(f"K/handoff/{CART}/spec.json changed after the recreate step that recorded it", r.stderr)

    def leaky_draft(self) -> Path:
        spec = make_spec(CART)
        set_at(spec, THEN, f"the tool calls {LEAKED_ID} once")
        return self.draft(spec)

    def test_quarantine_folder_link_into_k_is_not_followed(self) -> None:
        target = self.k / "units" / CART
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
                self.approve_names({"public_names": [name]})
                spec = make_spec(CART)
                spec["public_contract"].append({"kind": "other", "name": name, "description": "A public name."})
                set_at(spec, THEN, text)
                self.assert_scan_blocks(self.draft(spec), check)

    def assert_coverage_refused(self, fingerprints: dict, words: str) -> None:
        bind(self.c, self.c / "fingerprints.json", fingerprints)
        draft = self.draft(make_spec(CART))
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
        r = self.cli("handoff", self.draft(make_spec(CART)))
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("inventory", r.stderr)

    def test_malformed_inventory_fails_closed(self) -> None:
        bind(self.c, self.c / "inventory.json", {"task_id": TASK_ID, "files": "src/cart/totals.js"})
        r = self.cli("handoff", self.draft(make_spec(CART)))
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("inventory", r.stderr)

    def test_a_damaged_public_names_file_fails_a_generic_scan(self) -> None:
        self.approve_names(b"{")
        self.assert_scan_blocks(write(self.k / "notes" / "plain.json", {"note": "a total"}), "public-names")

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
        r = self.cli("handoff", self.draft(make_spec(CART)))
        self.assertEqual((r.returncode, json.loads(r.stdout)["handed_off"]), (1, []), r.stderr)
        self.assertIn("context would leak", r.stderr)
        self.assertFalse(self.handed_off(CART).exists())
        self.assertFalse((self.k / "handoff" / "package.json").exists())

    def test_context_rejection_keeps_the_previous_set(self) -> None:
        self.handoff_ok(make_spec(CART))
        before = self.published()
        self.decide({**DECISION, "dependency_policy": "approved-list", "allowed_dependencies": ["widgetforge"]})
        r = self.cli("handoff", self.draft(self.round_spec(CART, 1)), self.draft(make_spec(RECEIPT)))
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("context would leak", r.stderr)
        self.assertFalse(self.handed_off(RECEIPT).exists())
        self.assertEqual(self.published(), before)

    def test_spec_too_large_after_formatting_is_not_published(self) -> None:
        spec = make_spec(CART)
        set_at(spec, DATA, [0] * 125_000)
        path = self.d / "drafts" / CART / "spec.json"
        path.parent.mkdir(parents=True)
        path.write_text(json.dumps(spec, separators=(",", ":")), encoding="utf-8")
        approve_drafts(self.c, path)
        r = self.cli("handoff", path)
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("larger than", r.stderr)
        self.assertFalse(self.handed_off(CART).exists())

    def test_unsupported_json_is_rejected_in_a_mixed_batch(self) -> None:
        for label, text in BAD_JSON:
            with self.subTest(label):
                bad = self.d / "drafts" / STOCK / "spec.json"
                bad.parent.mkdir(parents=True, exist_ok=True)
                bad.write_text(text, encoding="utf-8")
                r = self.cli("handoff", bad, self.draft(make_spec(CART)))
                self.assertNotIn("Traceback", r.stderr)
                self.assertEqual((r.returncode, json.loads(r.stdout)["handed_off"]), (1, [CART]))

    def test_unsupported_json_is_malformed_for_scan(self) -> None:
        for label, text in BAD_JSON:
            with self.subTest(label):
                path = self.k / "notes" / f"{label}.json"
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(text, encoding="utf-8")
                self.assert_scan_blocks(path, "malformed")

    def test_unit_metadata_must_match_the_plan(self) -> None:
        moved = make_spec(CART)
        moved["unit"]["unit_id"] = "custom-unit"
        drafts = {"other-folder": self.draft(moved, unit="custom-unit"),
                  "ghost-dependency": self.draft(make_spec(CART, depends_on=("ghost",))),
                  "missing-dependency": self.draft(make_spec(RECEIPT, depends_on=()))}
        for label, path in drafts.items():
            with self.subTest(label):
                self.assert_rejected(path)
                self.assertEqual(list((self.k / "handoff").glob("*/spec.json")), [])

    def test_unit_id_must_equal_its_capability_id(self) -> None:
        spec = make_spec(CART)
        spec["unit"]["capability_id"] = OUTSIDE_NAMES[RECEIPT]
        r = self.cli("handoff", self.draft(spec))
        self.assertEqual((r.returncode, json.loads(r.stdout)["handed_off"]), (1, []), r.stderr)
        self.assertIn(f"unit_id {CART} differs from capability_id receipt-print", r.stdout + r.stderr)
        self.assertFalse(self.handed_off(CART).exists())
        self.assertFalse(self.handed_off(RECEIPT).exists())

    def test_graph_of_another_capability_list_is_refused(self) -> None:
        self.bind_graph("0" * 64)
        r = self.cli("handoff", self.draft(make_spec(CART)))
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("C/graph.json changed after the GATE 1 decision", r.stderr)
        self.assertFalse(self.handed_off(CART).exists())

    def test_changed_graph_is_refused(self) -> None:
        path = self.c / "graph.json"
        path.write_text(path.read_text().replace('"depends_on": []', f'"depends_on": ["{PRICE}"]', 1))
        r = self.cli("handoff", self.draft(make_spec(CART)))
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("C/graph.json changed after the recreate step", r.stderr)

    def test_published_wave_comes_from_the_plan(self) -> None:
        self.handoff_ok(make_spec(CART, wave=7), make_spec(RECEIPT, wave=0))
        waves = {u: json.loads(self.handed_off(u).read_text())["unit"]["wave"] for u in (CART, RECEIPT)}
        self.assertEqual(waves, {CART: 1, RECEIPT: 2})
        context = json.loads((self.k / "context.json").read_text())
        self.assertEqual(context["waves"], [[CART], [RECEIPT]])

    def test_coverage_ids_must_be_unique_and_resolved(self) -> None:
        breaks = {"repeated-behavior": lambda s: s["behaviors"][1].update(behavior_id="b1"),
                  "scenario-named-like-a-behavior": lambda s: s["scenarios"][0].update(scenario_id="b2"),
                  "unknown-behavior": lambda s: s["scenarios"][0].update(behavior_ids=["b9"]),
                  "expect-without-value": lambda s: s["scenarios"][0]["expect"][0].pop("value")}
        for label, change in breaks.items():
            with self.subTest(label):
                spec = make_spec(CART)
                change(spec)
                self.assert_rejected(self.draft(spec))
                self.assertFalse(self.handed_off(CART).exists())

    def test_provenance_holds_no_free_text(self) -> None:
        spec = make_spec(CART)
        spec["provenance"]["notes"] = "copied from src/cart/totals.js"
        self.assert_rejected(self.draft(spec))
        bad_run = make_spec(CART)
        bad_run["provenance"]["runs"] = ["/tmp/outside/src/cart"]
        self.assertNotEqual(self.schema_errors(bad_run, "app-unit-spec"), [])

    def test_http_seam_declares_its_replay(self) -> None:
        spec = make_spec(CART)
        for value, valid in (("standin", True), ("none", True), ("live", False)):
            spec["test_seams"] = [{"seam_id": "api", "kind": "http", "description": "The JSON API.", "replay": value}]
            self.assertEqual(self.schema_errors(spec, "app-unit-spec") == [], valid, value)

    def scan_record(self, unit: str) -> dict:
        path = state.authority_root(self.task()) / "scans" / "D" / "drafts" / unit / "spec.json.json"
        return json.loads(path.read_text())

    def test_scan_records_the_draft_digest_in_the_authority_root(self) -> None:
        draft = self.draft(make_spec(CART))
        self.assertEqual(self.cli("scan", draft).returncode, 0)
        record = self.scan_record(CART)
        self.assertEqual((record["passed"], record["sha256"]), (True, hashlib.sha256(draft.read_bytes()).hexdigest()))
        self.assertTrue(app_scan.draft_scan_passed(self.task(), CART))
        draft.write_text(draft.read_text().replace("zero", "nothing"))
        self.assertFalse(app_scan.draft_scan_passed(self.task(), CART))

    def test_a_failed_or_partial_scan_does_not_pass(self) -> None:
        self.assertEqual(self.cli("scan", self.leaky_draft()).returncode, 1)
        self.assertEqual(self.scan_record(CART)["passed"], False)
        self.assertFalse(app_scan.draft_scan_passed(self.task(), CART))
        draft = self.draft(make_spec(STOCK))
        self.assertEqual(self.cli("scan", draft).returncode, 0)
        (draft.parent / "notes.txt").write_text("not scanned")
        self.assertFalse(app_scan.draft_scan_passed(self.task(), STOCK))
        self.assertFalse(app_scan.draft_scan_passed(self.task(), PRICE))

    def test_only_a_current_failed_scan_is_a_rejection(self) -> None:
        task = self.task()
        self.assertFalse(app_scan.draft_scan_rejected(task, CART))
        leaky = self.leaky_draft()
        self.assertFalse(app_scan.draft_scan_rejected(task, CART))
        self.assertEqual(self.cli("scan", leaky).returncode, 1)
        self.assertTrue(app_scan.draft_scan_rejected(task, CART))
        self.draft(make_spec(CART))
        self.assertFalse(app_scan.draft_scan_rejected(task, CART))
        self.assertEqual(self.cli("scan", leaky).returncode, 0)
        self.assertEqual((app_scan.draft_scan_rejected(task, CART), app_scan.draft_scan_passed(task, CART)),
                         (False, True))


class AnalysisRecordWallTest(HandoffCase):
    def test_each_analysis_record_is_refused_as_a_draft(self) -> None:
        for rel, _ in RECORD_GRANTS:
            with self.subTest(rel):
                record = write(self.c / rel, make_spec(CART))
                self.assert_rejected(record)
                self.assertFalse(self.handed_off(CART).exists())
        self.assertEqual(self.quarantined(), [])

    def test_a_draft_linked_to_each_analysis_record_is_refused(self) -> None:
        link = self.d / "drafts" / CART / "spec.json"
        link.parent.mkdir(parents=True)
        for rel, _ in RECORD_GRANTS:
            with self.subTest(rel):
                record = write(self.c / rel, make_spec(CART))
                link.unlink(missing_ok=True)
                link.symlink_to(record)
                self.assert_rejected(link)
                self.assertFalse(self.handed_off(CART).exists())
                self.assertEqual(self.cli("scan", record).returncode, 2)
        self.assertEqual(self.quarantined(), [])

    def test_each_analysis_record_path_in_a_draft_is_blocked_and_quarantined(self) -> None:
        for rel, _ in RECORD_GRANTS:
            with self.subTest(rel):
                self.assert_leak(THEN, f"the tool reads @C@/{rel} first", "source-path")

    def test_each_analysis_record_text_in_a_draft_is_blocked_and_quarantined(self) -> None:
        for rel, _ in RECORD_GRANTS:
            with self.subTest(rel):
                body = {"record": f"@C@/{rel}", "files": [{"path": "src/cart/totals.js", "functions": [LEAKED_ID]}]}
                self.assert_leak(DATA, body, "source-path")
                self.assert_leak(THEN, json.dumps(body, indent=2), "identifiers")

    def test_an_unrecorded_run_record_makes_the_wall_incomplete(self) -> None:
        write(self.c / "runs" / "w-00000000000000c1" / "listeners.json", {"listeners": []})
        r = self.cli("handoff", self.draft(make_spec(CART)))
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("the leakage wall is incomplete", r.stdout)
        self.assertFalse(self.handed_off(CART).exists())


class HandoffGenerationTest(HandoffCase):
    def test_contract_holds_the_transition_lock_while_it_validates(self) -> None:
        self.ready_for_contract([CART])
        held: list[bool] = []
        self.assertEqual(self.contract_in_process(lambda: held.append(self.transition_held())), 0)
        self.assertEqual(held, [True])

    def test_contract_record_names_the_decision_it_checked(self) -> None:
        self.ready_for_contract([CART])
        checked = hashlib.sha256(decision_file(self.c).read_bytes()).hexdigest()
        stricter = {**DECISION, "dependency_policy": "approved-list", "allowed_dependencies": ["attrs"]}
        self.assertEqual(self.contract_in_process(lambda: self.decide(stricter)), 0)
        record = json.loads((self.k / "contract-record.json").read_text())
        self.assertEqual(record["generation"]["decision_sha256"], checked)
        self.assertEqual(app_roles.contract_state(self.task(), [CART]), "written")

    def test_handoff_holds_the_transition_lock(self) -> None:
        held: list[bool] = []
        done, failures = self.handoff_in_process(make_spec(CART), lambda: held.append(self.transition_held()))
        self.assertEqual((done, failures, held), ([CART], [], [True]))

    def test_package_names_the_decision_that_handoff_checked(self) -> None:
        checked = hashlib.sha256(decision_file(self.c).read_bytes()).hexdigest()
        other = {**DECISION, "target_language": "rust"}
        done, failures = self.handoff_in_process(make_spec(CART), lambda: self.decide(other))
        self.assertEqual((done, failures), ([CART], []))
        self.assertEqual(self.package()["decision_sha256"], checked)
        self.assertIn("refused", app_handoff.generation(self.task()))

    def test_reapproval_drops_a_unit_that_is_no_longer_built(self) -> None:
        self.handoff_ok(make_spec(CART), make_spec(STOCK))
        self.decide({**DECISION, "capabilities": {**DECISIONS, OUTSIDE_NAMES[STOCK]: "later"}})
        self.handoff_ok(make_spec(CART))
        self.assertEqual([i["unit_id"] for i in self.package()["items"]], [CART])
        context = json.loads((self.k / "context.json").read_text())
        self.assertEqual([u["unit_id"] for u in context["units"]], [CART])
        self.assertFalse(self.handed_off(STOCK).exists())
        write(self.k / "contract.json", make_contract([CART]))
        r = self.cli("contract")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertEqual(app_roles.contract_state(self.task(), [CART]), "recorded")

    def test_reapproval_keeps_a_unit_whose_plan_is_unchanged(self) -> None:
        self.handoff_ok(make_spec(CART), make_spec(STOCK))
        kept = self.handed_off(CART).read_bytes()
        self.decide({**DECISION, "capabilities": {**DECISIONS, OUTSIDE_NAMES[PRICE]: "later"}})
        self.handoff_ok(make_spec(STOCK))
        self.assertEqual([i["unit_id"] for i in self.package()["items"]], sorted([CART, STOCK]))
        self.assertEqual(self.handed_off(CART).read_bytes(), kept)

    def test_new_language_needs_a_new_handoff(self) -> None:
        self.ready_for_contract([CART])
        self.decide({**DECISION, "target_language": "rust"})
        contract = make_contract([CART])
        contract["language"] = "rust"
        write(self.k / "contract.json", contract)
        r = self.cli("contract")
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("run recreate handoff again", r.stderr)
        self.assertFalse((self.k / "contract-record.json").exists())
        self.handoff_ok(make_spec(CART))
        self.assertEqual(json.loads((self.k / "context.json").read_text())["target_language"], "rust")
        self.assertEqual(self.cli("contract").returncode, 0)

    def test_changed_or_missing_context_stops_writer_admission(self) -> None:
        changes = {"edited": lambda p: p.write_text(p.read_text().replace("python", "rust")),
                   "missing": lambda p: p.unlink()}
        for label, change in changes.items():
            with self.subTest(label):
                self.ready_for_contract([CART])
                self.assertEqual(self.cli("contract").returncode, 0)
                self.assertEqual(app_roles.contract_state(self.task(), [CART]), "recorded")
                change(self.k / "context.json")
                self.assertEqual(app_roles.contract_state(self.task(), [CART]), "written")

    def test_generation_of_a_tampered_package_is_a_refusal_not_an_error(self) -> None:
        self.ready_for_contract([CART])
        self.assertEqual(self.cli("contract").returncode, 0)
        package = self.k / "handoff" / "package.json"
        package.write_text(package.read_text().replace(CART, RECEIPT))
        self.assertIn("refused", app_handoff.generation(self.task()))
        self.assertEqual(app_roles.contract_state(self.task(), [CART]), "written")

    def test_a_folder_at_the_context_path_publishes_nothing(self) -> None:
        self.handoff_ok(make_spec(CART))
        context = self.k / "context.json"
        context.unlink()
        context.mkdir()
        before = self.published()
        r = self.cli("handoff", self.draft(self.round_spec(CART, 1)))
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertNotIn("Traceback", r.stderr)
        self.assertIn("context.json", r.stderr)
        self.assertEqual(self.published(), before)

    def test_a_write_failure_restores_the_previous_set(self) -> None:
        self.handoff_ok(make_spec(CART))
        before = self.published()
        original = authority.record
        failed: list[Path] = []

        def failing(t, path, data):
            if path.name == "package.json" and not failed:
                failed.append(path)
                raise OSError(28, "No space left on device")
            return original(t, path, data)

        with mock.patch.object(authority, "record", failing):
            done, failures = app_handoff.handoff(self.task(), [str(self.draft(self.round_spec(CART, 1)))])
        self.assertEqual(done, [])
        self.assertIn("No space left on device", failures[0])
        self.assertEqual(self.published(), before)
        self.assertEqual(app_handoff.verify_package(self.task()), [])

    def handoff_with(self, record, unit: str = CART) -> tuple[list[str], list[str]]:
        with mock.patch.object(authority, "record", record):
            return app_handoff.handoff(self.task(), [str(self.draft(self.round_spec(unit, 1)))])

    def assert_lost_unit_leaves_the_package(self, lost: str) -> None:
        done, failures = app_handoff.handoff(self.task(), [str(self.draft(self.round_spec(STOCK, 2)))])
        self.assertEqual(done, [STOCK], failures)
        named = [f for f in failures if f.startswith(f"{lost}: ") and "hand off its draft again" in f]
        self.assertEqual(len(named), 1, failures)
        self.assertEqual([i["unit_id"] for i in self.package()["items"]], [STOCK])
        self.assertEqual(app_handoff.verify_package(self.task()), [])
        self.assertNotIn("refused", app_handoff.generation(self.task()))
        self.assertFalse(self.handed_off(lost).exists())

    def test_a_missing_retained_spec_leaves_the_package_by_name(self) -> None:
        self.handoff_ok(make_spec(CART), make_spec(STOCK))
        self.handed_off(CART).unlink()
        self.assert_lost_unit_leaves_the_package(CART)

    def test_the_next_handoff_repairs_a_persistent_write_failure(self) -> None:
        self.handoff_ok(make_spec(CART), make_spec(STOCK))
        original, seen = authority.record, set()

        def full_disk(t, path, data):
            if path.name in ("context.json", "package.json") or path in seen:
                raise OSError(28, "No space left on device")
            seen.add(path)
            return original(t, path, data)

        done, failures = self.handoff_with(full_disk)
        self.assertEqual(done, [])
        self.assertIn("the restore failed for K/handoff/", failures[0])
        self.assertIn(f"hand off the draft of each of these units again: {CART}", failures[0])
        self.assert_lost_unit_leaves_the_package(CART)

    def test_the_next_handoff_repairs_an_interrupted_publication(self) -> None:
        self.handoff_ok(make_spec(CART), make_spec(STOCK))
        original = authority.record

        def killed(t, path, data):
            if path.name == "context.json":
                raise KeyboardInterrupt
            return original(t, path, data)

        with self.assertRaises(KeyboardInterrupt):
            self.handoff_with(killed)
        self.assert_lost_unit_leaves_the_package(CART)

    def lost_in_status(self) -> dict:
        r = self.cli("status")
        self.assertEqual(r.returncode, 0, r.stderr)
        return json.loads(r.stdout).get("handoff_lost", {})

    def test_status_names_each_unit_that_an_interrupted_handoff_dropped(self) -> None:
        self.handoff_ok(make_spec(CART), make_spec(STOCK))
        self.assertEqual(self.lost_in_status(), {})
        original = authority.record

        def killed(t, path, data):
            if path.name == "context.json":
                raise KeyboardInterrupt
            return original(t, path, data)

        with self.assertRaises(KeyboardInterrupt):
            self.handoff_with(killed)
        lost = self.lost_in_status()
        self.assertEqual(list(lost), [CART])
        self.assertIn(f"{CART}/spec.json changed after handoff", lost[CART])
        self.assertIn("hand off its draft again", lost[CART])
        self.assert_lost_unit_leaves_the_package(CART)
        self.assertEqual(self.lost_in_status(), {})

    def test_a_restore_error_does_not_stop_the_restore_of_the_other_files(self) -> None:
        self.handoff_ok(make_spec(CART))
        before = self.published()
        original, seen = authority.record, set()

        def failing(t, path, data):
            if path.name == "package.json" or (path.name == "spec.json" and path in seen):
                raise OSError(28, "No space left on device")
            seen.add(path)
            return original(t, path, data)

        done, failures = self.handoff_with(failing)
        self.assertEqual(done, [])
        self.assertIn(f"K/handoff/{CART}/spec.json", failures[0])
        self.assertEqual(self.published()["context.json"], before["context.json"])

    def test_a_package_that_fails_its_record_starts_a_new_package(self) -> None:
        self.handoff_ok(make_spec(CART), make_spec(STOCK))
        package = self.k / "handoff" / "package.json"
        package.write_text(package.read_text() + " ")
        r = self.cli("handoff", self.draft(self.round_spec(STOCK, 1)))
        self.assertEqual((r.returncode, json.loads(r.stdout)["handed_off"]), (1, [STOCK]), r.stderr)
        self.assertIn("this handoff starts a new package", r.stderr)
        self.assertEqual([i["unit_id"] for i in self.package()["items"]], [STOCK])
        self.assertEqual(app_handoff.verify_package(self.task()), [])
        self.assertFalse(self.handed_off(CART).exists())

    def test_missing_asset_manifest_is_refused(self) -> None:
        spec = make_spec(CART)
        spec["asset_refs"] = []
        (self.c / "asset-manifest.json").unlink()
        r = self.cli("handoff", self.draft(spec))
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("asset-manifest.json", r.stderr)
        self.assertFalse(self.handed_off(CART).exists())

    def test_app_without_assets_crosses_with_no_slots(self) -> None:
        bind(self.c, self.c / "asset-manifest.json", {"task_id": TASK_ID, "assets": []})
        spec = make_spec(CART)
        spec["asset_refs"] = []
        self.handoff_ok(spec)
        self.assertEqual(json.loads((self.k / "context.json").read_text())["asset_slots"], [])

    def test_malformed_asset_manifest_is_refused(self) -> None:
        bind(self.c, self.c / "asset-manifest.json", {"task_id": TASK_ID, "assets": [{"kind": "image"}]})
        r = self.cli("handoff", self.draft(make_spec(CART)))
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("asset-manifest.json", r.stderr)

    def halt(self) -> None:
        write(app_domain.incident_folders(self.task(), None)[0] / "inc-0000dead.json",
              {"incident_id": "inc-0000dead", "detected": "2026-12-06T10:30:00+00:00", "artifact": "K/context.json",
               "action": "halted", "checks": ["domain-snapshot"], "notes": "a role wrote a trusted file"})

    def test_a_halted_task_publishes_nothing(self) -> None:
        self.ready_for_contract([CART])
        before = self.published()
        self.halt()
        handoff = self.cli("handoff", self.draft(self.round_spec(CART, 1)))
        contract = self.cli("contract")
        for r in (handoff, contract):
            self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
            self.assertIn("domain incident", r.stderr)
        self.assertEqual(self.published(), before)
        self.assertFalse((self.k / "contract-record.json").exists())

    def test_handoff_checks_the_graph_of_the_current_list(self) -> None:
        self.bind_graph("0" * 64)
        with self.assertRaisesRegex(app_handoff.Rejected, "C/graph.json was not built from the current"):
            app_handoff.graph_deps(self.task())


class SpecRulesTest(HandoffCase):
    def test_contract_names_are_unique_in_their_namespace(self) -> None:
        units = [CART, RECEIPT]
        self.ready_for_contract(units)
        for label, path, value, problem in NAME_CLASHES:
            with self.subTest(label):
                contract = make_contract(units)
                set_at(contract, path, fill(value, self.variables()))
                self.assert_contract_refused(units, contract, problem)

    def assert_contract_refused(self, units: list[str], contract: dict, problem: str) -> None:
        write(self.k / "contract.json", contract)
        r = self.cli("contract")
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn(problem, r.stderr)
        self.assertFalse((self.k / "contract-record.json").exists())

    def operand_spec(self, op: str, value) -> dict:
        spec = make_spec(CART)
        spec["scenarios"][0]["expect"].append({"subject": "body", "path": "/lines", "op": op, "value": value})
        return spec

    def test_an_operand_that_its_op_cannot_use_is_rejected(self) -> None:
        for label, op, value in BAD_OPERANDS:
            with self.subTest(label):
                r = self.cli("handoff", self.draft(self.operand_spec(op, value)))
                self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
                self.assertIn(f"an expect with op {op} has a value that the op cannot use", r.stderr)
                self.assertFalse(self.handed_off(CART).exists())

    def test_an_operand_of_the_right_type_crosses(self) -> None:
        for label, op, value in GOOD_OPERANDS:
            with self.subTest(label):
                self.handoff_ok(self.operand_spec(op, value))

    def duplicate_member_draft(self) -> Path:
        text = json.dumps(make_spec(CART), indent=2)
        leak = json.dumps(f"the tool calls {LEAKED_ID} once")
        path = self.d / "drafts" / CART / "spec.json"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text.replace('"summary":', f'"summary": {leak},\n  "summary":', 1), encoding="utf-8")
        return path

    def test_a_duplicate_member_fails_scan_and_handoff(self) -> None:
        draft = self.duplicate_member_draft()
        self.assert_scan_blocks(draft, "malformed")
        self.assertFalse(app_scan.draft_scan_passed(self.task(), CART))
        r = self.cli("handoff", draft)
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("repeats the key", r.stderr)
        self.assertFalse(self.handed_off(CART).exists())

    def test_a_spec_shaped_draft_with_an_unknown_key_is_blocked(self) -> None:
        for label, key, check in (("path", "src/cart/totals.js", "source-path"),
                                  ("identifier", LEAKED_ID, "identifiers")):
            with self.subTest(label):
                spec = make_spec(CART)
                spec[key] = "a harmless value"
                draft = self.draft(spec)
                self.assert_scan_blocks(draft, "schema")
                self.assert_scan_blocks(draft, check)
                self.assertFalse(app_scan.draft_scan_passed(self.task(), CART))

    def test_a_spec_shaped_draft_with_a_wrong_field_type_is_blocked(self) -> None:
        spec = make_spec(CART)
        spec["behaviors"] = {"b1": f"the tool calls {LEAKED_ID} once"}
        draft = self.draft(spec)
        self.assert_scan_blocks(draft, "schema")
        self.assert_scan_blocks(draft, "identifiers")

    def test_a_draft_spec_without_a_shape_field_fails_its_scan(self) -> None:
        for field in ("behaviors", "unit"):
            with self.subTest(field):
                spec = make_spec(CART)
                del spec[field]
                draft = self.draft(spec, CART)
                self.assert_scan_blocks(draft, "schema")
                self.assertFalse(app_scan.draft_scan_passed(self.task(), CART))

    def test_another_draft_file_gets_the_generic_scan(self) -> None:
        notes = write(self.d / "drafts" / CART / "notes.json", {"note": "the total of 1 order"})
        r = self.cli("scan", notes)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)


class PlainApprovalTest(HandoffCase):
    def approvals(self, doc) -> Path:
        path = approvals_file(self.c)
        path.write_bytes(doc if isinstance(doc, bytes) else json.dumps(doc).encode())
        return path

    def entry(self, draft: Path, unit: str = CART) -> dict:
        return {"unit": unit, "sha256": hashlib.sha256(draft.read_bytes()).hexdigest()}

    def assert_not_approved(self, draft: Path, *words: str) -> str:
        r = self.cli("handoff", draft)
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertEqual(json.loads(r.stdout)["handed_off"], [])
        self.assertFalse(self.handed_off(CART).exists())
        for word in ("O/draft-approvals.json", *words):
            self.assertIn(word, r.stderr)
        return r.stderr

    def test_no_approval_file_is_rejected(self) -> None:
        draft = self.unapproved(make_spec(CART))
        digest = self.entry(draft)["sha256"]
        stderr = self.assert_not_approved(draft, digest)
        entry = json.dumps({"unit": CART, "sha256": digest})
        self.assertIn(f"REJECTED {CART}: O/draft-approvals.json does not list {entry}; ", stderr)
        self.assertEqual(self.quarantined(), [])

    def test_an_approval_of_other_bytes_or_another_unit_is_rejected(self) -> None:
        draft = self.unapproved(make_spec(CART))
        entries = {"other-digest": {"unit": CART, "sha256": "0" * 64},
                   "other-unit": self.entry(draft, STOCK), "empty": None}
        for label, entry in entries.items():
            with self.subTest(label):
                self.approvals({"approved": [entry] if entry else []})
                self.assert_not_approved(draft, self.entry(draft)["sha256"])

    def test_a_draft_changed_after_the_approval_is_rejected(self) -> None:
        draft = self.draft(make_spec(CART))
        draft.write_text(draft.read_text().replace("zero", "nothing"))
        self.assert_not_approved(draft, self.entry(draft)["sha256"])

    def test_a_damaged_approval_file_is_a_refusal_with_its_reason(self) -> None:
        draft = self.unapproved(make_spec(CART))
        good = self.entry(draft)
        damaged = {"not-json": (b"{", "not valid JSON"), "not-an-object": ([good], "not a JSON object"),
                   "other-key": ({"approved": [good], "names": []}, "1 key"),
                   "not-a-list": ({"approved": good}, "1 key"),
                   "extra-field": ({"approved": [{**good, "by": "analyst"}]}, "unit and sha256"),
                   "short-digest": ({"approved": [{**good, "sha256": good["sha256"][:63]}]}, "unit and sha256"),
                   "upper-digest": ({"approved": [{**good, "sha256": good["sha256"].upper()}]}, "unit and sha256"),
                   "number-unit": ({"approved": [{**good, "unit": 7}]}, "unit and sha256"),
                   "repeated": ({"approved": [good, good]}, "2 times"),
                   "repeated-key": (b'{"approved": [], "approved": []}', "repeats the key")}
        for label, (doc, reason) in damaged.items():
            with self.subTest(label):
                self.approvals(doc)
                self.assert_not_approved(draft, "is damaged", reason)

    def test_a_linked_approval_file_is_a_refusal(self) -> None:
        draft = self.unapproved(make_spec(CART))
        real = write(self.tmp / "approvals.json", {"approved": [self.entry(draft)]})
        approvals_file(self.c).symlink_to(real)
        self.assert_not_approved(draft, "is damaged")

    def test_the_exact_approved_digest_publishes(self) -> None:
        draft = self.unapproved(make_spec(CART))
        self.approvals({"approved": [{"unit": STOCK, "sha256": "0" * 64}, self.entry(draft)]})
        r = self.cli("handoff", draft)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertTrue(self.handed_off(CART).is_file())

    def test_status_prints_the_unit_and_digest_to_approve(self) -> None:
        draft = self.unapproved(make_spec(CART))
        digest = self.entry(draft)["sha256"]
        rows = self.ok("status", "--task", str(self.c))["drafts"]
        self.assertIn({"unit": CART, "sha256": digest, "approved": False}, rows)
        self.approvals({"approved": [self.entry(draft)]})
        rows = self.ok("status", "--task", str(self.c))["drafts"]
        self.assertIn({"unit": CART, "sha256": digest, "approved": True}, rows)
        self.assertEqual([r["unit"] for r in rows], [CART])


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
        self.assertFalse(self.handed_off(CART).exists())

    def test_draft_with_no_sanitizer_result_is_rejected(self) -> None:
        self.assert_fleet_rejected(self.draft(make_spec(CART)), "no sanitizer result")

    def test_draft_the_sanitizer_approved_crosses(self) -> None:
        draft = self.draft(make_spec(CART))
        self.roles_log(*self.role_lines("analyst", CART, {"state": "done"}),
                       *self.sanitized(CART, draft))
        r = self.fleet_handoff(draft)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def test_draft_changed_after_the_sanitizer_is_rejected(self) -> None:
        draft = self.draft(make_spec(CART))
        self.roles_log(*self.sanitized(CART, draft))
        draft.write_text(draft.read_text().replace("zero", "nothing"))
        self.assert_fleet_rejected(draft, "changed after the sanitizer")

    def test_analyst_after_the_sanitizer_is_rejected(self) -> None:
        draft = self.draft(make_spec(CART))
        self.roles_log(*self.sanitized(CART, draft), *self.role_lines("analyst", CART, None))
        self.assert_fleet_rejected(draft, "still runs")

    def cart_steps(self) -> list[tuple[str, list[str]]]:
        r = self.cli("next")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        return [(a["step"], a["argv"]) for a in json.loads(r.stdout)["next"] if a["unit"] == CART]

    def test_next_scans_a_draft_before_the_sanitizer(self) -> None:
        draft = self.draft(make_spec(CART))
        self.roles_log(*self.role_lines("analyst", CART, {"state": "done"}))
        scan = ("scan", ["recreate", "scan", "--task", str(self.c), str(draft)])
        self.assertEqual(self.cart_steps(), [scan])
        self.assertEqual(self.cli("scan", draft).returncode, 0)
        sanitizer = ["recreate", "spawn", "sanitizer", "--task", str(self.c), "--unit", CART]
        self.assertEqual(self.cart_steps(), [("spawn-sanitizer", sanitizer)])
        draft.write_text(draft.read_text().replace("zero", "nothing"))
        self.assertEqual(self.cart_steps(), [scan])

    def approved_drafts(self, *specs: dict) -> dict[str, Path]:
        drafts = {spec["unit"]["unit_id"]: self.draft(spec) for spec in specs}
        lines = []
        for unit, draft in drafts.items():
            digest = hashlib.sha256(draft.read_bytes()).hexdigest()
            lines += self.role_lines("analyst", unit, {"state": "done"})
            lines += self.role_lines("sanitizer", unit, {"state": "done", "at": "2026-12-06T10:30:00+00:00",
                                                         "draft_sha256": {f"D/drafts/{unit}/spec.json": digest}})
        self.roles_log(*lines)
        return drafts

    def test_next_offers_the_handoff_again_for_each_unit_that_an_interruption_dropped(self) -> None:
        first = self.approved_drafts(make_spec(CART), make_spec(STOCK))
        for draft in first.values():
            self.assertEqual(self.fleet_handoff(draft).returncode, 0)
        drafts = self.approved_drafts(self.round_spec(CART, 1), make_spec(STOCK))
        original = authority.record

        def killed(t, path, data):
            if path.name == "context.json":
                raise KeyboardInterrupt
            return original(t, path, data)

        with mock.patch.object(authority, "record", killed), self.assertRaises(KeyboardInterrupt):
            app_handoff.handoff(self.task(), [str(drafts[CART])])
        r = self.cli("status", env=FLEET)
        lost = json.loads(r.stdout)["handoff_lost"]
        self.assertEqual(list(lost), [CART])
        retry = self.fleet_handoff(drafts[STOCK])
        self.assertEqual(retry.returncode, 1, retry.stdout + retry.stderr)
        self.assertIn(f"{CART}: the unit left the package; hand off its draft again", retry.stderr)
        r = self.cli("next", env=FLEET)
        steps = [(a["step"], a["unit"]) for a in json.loads(r.stdout)["next"] if a["unit"] in lost]
        self.assertEqual(steps, [("handoff", unit) for unit in lost])

    def test_failed_sanitizer_is_rejected(self) -> None:
        draft = self.draft(make_spec(CART))
        self.roles_log(*self.role_lines("sanitizer", CART, {"state": "error"}))
        self.assert_fleet_rejected(draft, "no sanitizer result")


if __name__ == "__main__":
    unittest.main()
