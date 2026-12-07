from __future__ import annotations

import base64
import copy
import hashlib
import json
import os
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

sys.dont_write_bytecode = True

REPO = Path(__file__).resolve().parents[3]
INTAKE_SCRIPTS = REPO / "skills" / "skill-intake" / "scripts"
RECREATE = REPO / "skills" / "app-recreate" / "scripts" / "recreate.py"
FLEET_ENV = ("HORCH_ROLE", "HORCH_RECORD_ID", "HERDR_PANE_ID", "HC_TERMINAL_ID", "HORCH_RUN_ID")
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
SLOT = "image/assets/brand/logo-mark.png"
SLOT_CLEAN = "image-" + hashlib.sha256(SLOT.encode()).hexdigest()[:10]
DECISIONS = {"cart-totals": "build", "receipt-print": "build", "stock-alerts": "build",
             "price-rules": "build", "export-csv": "later", "admin-panel": "never",
             **{f"batch-{n}": "build" for n in range(8)}}

if str(INTAKE_SCRIPTS) not in sys.path:
    sys.path.insert(0, str(INTAKE_SCRIPTS))

from intakelib import index  # noqa: E402

BOOT = (
    "import sys\n"
    "sys.dont_write_bytecode = True\n"
    "sys.path.insert(0, sys.argv[1])\n"
    "import argparse, importlib\n"
    "from intakelib.task import TaskError\n"
    "m = importlib.import_module('intakelib.recreate.cmd_' + sys.argv[2])\n"
    "p = argparse.ArgumentParser()\n"
    "m.add_arguments(p)\n"
    "a = p.parse_args(sys.argv[3:])\n"
    "try:\n"
    "    sys.exit(m.run(a))\n"
    "except TaskError as e:\n"
    "    print(e, file=sys.stderr)\n"
    "    sys.exit(2)\n"
)


def make_spec(unit: str, wave: int = 0, depends_on: list[str] | None = None) -> dict:
    return {
        "spec_id": f"spec-{unit}",
        "unit": {"unit_id": unit, "capability_id": unit, "depends_on": depends_on or [], "wave": wave},
        "title": "Order totals",
        "summary": "The unit computes the total of an order from its lines.",
        "behaviors": [
            {"behavior_id": "b1", "given": "an order with 2 lines",
             "when": "the operator asks for the total", "then": "the tool shows the sum of each price times its count"},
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
                      "currency": "EUR", "note": "import groceries",
                      "memo": "let alice = team lead",
                      "headers": {"Authorization": "Bearer [REDACTED:token]"},
                      "password": "[REDACTED:password]"}},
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
        "provenance": {"unit_id": unit, "notes": "observed in run r1"},
        "review": {"reviewer": "sanitizer", "status": "approved", "notes": "clean"},
    }


def make_contract(units: list[str]) -> dict:
    return {
        "schema_version": 1,
        "language": "python",
        "modules": [{"module_id": f"mod-{u}", "path": f"src/ledger_{i}", "units": [u],
                     "purpose": "Holds the code of 1 unit."} for i, u in enumerate(units)],
        "shared_types": [{"name": "Money", "kind": "record", "description": "An amount in minor units.",
                          "fields": [{"name": "minor", "type": "int", "description": "The amount."}]}],
        "interfaces": [{"name": "TotalsPort", "owner_unit": units[0], "description": "Computes totals.",
                        "operations": [{"name": "total_of", "inputs": [{"name": "order", "type": "Order"}],
                                        "output": "Money", "errors": ["EmptyInput"],
                                        "description": "Returns the total of 1 order."}]}],
        "test_seams": [{"seam_id": "cli-json", "kind": "cli", "units": units,
                        "description": "Each unit has 1 command that prints JSON."}],
        "asset_wiring": [{"slot_id": SLOT_CLEAN, "used_by": [units[0]], "target_path": "static/brand.png"}],
        "commands": {"build": [["python3", "-m", "compileall", "src"]],
                     "test": [["python3", "-m", "unittest", "discover", "-s", "tests"]]},
        "dependencies": [],
    }


class HandoffLeakageTest(unittest.TestCase):
    def setUp(self) -> None:
        tmp = tempfile.TemporaryDirectory(prefix="recreate-t10-")
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name).resolve()
        saved = dict(os.environ)
        self.addCleanup(lambda: (os.environ.clear(), os.environ.update(saved)))
        for key in list(os.environ):
            if key.startswith(("SKILL_INTAKE_", "APP_RECREATE_")) or key.endswith("_API_KEY") or key in FLEET_ENV:
                del os.environ[key]
        (self.tmp / "home").mkdir()
        os.environ["HOME"] = str(self.tmp / "home")
        os.environ["XDG_STATE_HOME"] = str(self.tmp / "state")
        self.base = self.tmp / "state" / "app-recreate"
        self.c = self.base / "contaminated" / TASK_ID
        self.d = self.base / "drafts" / TASK_ID
        self.k = self.base / "clean" / TASK_ID
        for side, subs in ((self.c, ("quarantine/src", "units", "status")), (self.d, ("drafts", "units")),
                           (self.k, ("handoff", "units"))):
            for sub in subs:
                (side / sub).mkdir(parents=True)
        self.write(self.c / "task.json", {"task_id": TASK_ID, "skill": "app-recreate",
                                          "created": "2026-12-06T10:15:00+00:00", "phase": "gate1"})
        self.write(self.c / "inventory.json", {
            "task_id": TASK_ID,
            "source": {"kind": "git", "input": SOURCE_URL + ".git", "url": SOURCE_URL, "ref": None,
                       "commit": COMMIT, "archive_sha256": None},
            "files": [{"path": "src/cart/totals.js", "bytes": 10, "sha256": None, "language": "javascript",
                       "role": "source"},
                      {"path": "assets/brand/logo-mark.png", "bytes": 10, "sha256": None, "language": "other",
                       "role": "asset"}]})
        self.write(self.c / "fingerprints.json", {
            "shingle_k": index.SHINGLE_K, "sample_mod": index.SAMPLE_MOD,
            "identifiers": sorted({n for n in index.IDENT_RE.findall(SOURCE_TEXT) if index.is_distinctive(n)}),
            "shingles": sorted(index.shingles(SOURCE_TEXT))})
        self.write(self.c / "asset-manifest.json", {"task_id": TASK_ID, "assets": [
            {"slot_id": SLOT, "kind": "image", "path": "assets/brand/logo-mark.png", "bytes": 10, "sha256": None,
             "constraints": {"format": "png", "width": 64, "height": 64}}]})
        self.write(self.c / "gate1-decision.json", {
            "proceed": True, "target_language": "python", "destination_path": str(self.tmp / "dest"),
            "dependency_policy": "stdlib-only", "allowed_dependencies": [], "capabilities": dict(DECISIONS)})

    @staticmethod
    def write(path: Path, data) -> Path:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(data, indent=2), encoding="utf-8")
        return path

    def cli(self, command: str, *args: str) -> subprocess.CompletedProcess:
        if RECREATE.is_file():
            argv = [sys.executable, "-I", "-B", str(RECREATE), command, *args]
        else:
            argv = [sys.executable, "-I", "-B", "-c", BOOT, str(INTAKE_SCRIPTS), command, *args]
        return subprocess.run(argv, capture_output=True, text=True, env=dict(os.environ), timeout=120)

    def draft(self, spec: dict, unit: str | None = None, name: str = "spec.json") -> Path:
        return self.write(self.d / "drafts" / (unit or spec["unit"]["unit_id"]) / name, spec)

    def handoff(self, *drafts: Path) -> subprocess.CompletedProcess:
        return self.cli("handoff", "--task", str(self.c), *map(str, drafts))

    def scan(self, *paths: Path) -> subprocess.CompletedProcess:
        return self.cli("scan", "--task", str(self.c), *map(str, paths))

    def quarantined(self) -> list[str]:
        return sorted(p.name for p in (self.d / "quarantine-cr").glob("*")) if (self.d / "quarantine-cr").is_dir() else []

    def incidents(self) -> list[dict]:
        folder = self.c / "contaminated" / "incidents"
        return [json.loads(p.read_text()) for p in sorted(folder.glob("inc-*.json"))] if folder.is_dir() else []

    def clean_side_text(self) -> str:
        return "\n".join(p.read_text(encoding="utf-8") for p in sorted(self.k.rglob("*.json")))

    def assert_rejected_and_quarantined(self, spec: dict, check: str) -> None:
        path = self.draft(spec)
        r = self.scan(path)
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        checks = {f["check"] for res in json.loads(r.stdout)["results"] for f in res["findings"]
                  if f["severity"] == "block"}
        self.assertIn(check, checks)
        before = {i["incident_id"] for i in self.incidents()}
        r = self.handoff(path)
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertEqual(json.loads(r.stdout)["handed_off"], [])
        self.assertFalse((self.k / "handoff" / spec["unit"]["unit_id"] / "spec.json").exists())
        new = [i for i in self.incidents() if i["incident_id"] not in before]
        self.assertEqual(len(new), 1)
        self.assertIn(check, new[0]["checks"])
        self.assertTrue(any(n.endswith("spec.json") for n in self.quarantined()))

    def test_valid_unit_spec_with_typed_payloads_crosses_cleanly(self) -> None:
        path = self.draft(make_spec("cart-totals"))
        r = self.scan(path)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        r = self.handoff(path)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertEqual(json.loads(r.stdout)["handed_off"], ["cart-totals"])
        out = self.k / "handoff" / "cart-totals" / "spec.json"
        clean = json.loads(out.read_text())
        self.assertNotIn("provenance", clean)
        self.assertNotIn("review", clean)
        self.assertEqual(clean["example_payloads"][0]["data"]["note"], "import groceries")
        package = json.loads((self.k / "handoff" / "package.json").read_text())
        item = {i["unit_id"]: i for i in package["items"]}["cart-totals"]
        self.assertEqual(item["file"], "cart-totals/spec.json")
        self.assertEqual(item["sha256"], hashlib.sha256(out.read_bytes()).hexdigest())
        self.assertEqual(self.quarantined(), [])
        self.assertEqual(self.incidents(), [])

    def test_context_is_source_free(self) -> None:
        self.assertEqual(self.handoff(self.draft(make_spec("cart-totals"))).returncode, 0)
        r = self.handoff(self.draft(make_spec("receipt-print", wave=1, depends_on=["cart-totals"])))
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        context = json.loads((self.k / "context.json").read_text())
        self.assertEqual(context["target_language"], "python")
        self.assertEqual(context["dependency_policy"], {"policy": "stdlib-only", "allowed_dependencies": []})
        self.assertEqual([s["slot_id"] for s in context["asset_slots"]], [SLOT_CLEAN])
        self.assertEqual(context["waves"], [["cart-totals"], ["receipt-print"]])
        units = {u["unit_id"]: u for u in context["units"]}
        self.assertEqual(units["receipt-print"]["depends_on"], ["cart-totals"])
        self.assertEqual(units["receipt-print"]["out"], "units/receipt-print/out")
        text = (self.k / "context.json").read_text().lower()
        for forbidden in (str(self.c), str(self.d), "contaminated", "drafts/", "widgetforge", "acmeworks",
                          "assets/brand", COMMIT, "quarantine"):
            self.assertNotIn(forbidden.lower(), text)
        slot_map = json.loads((self.c / "asset-slots.json").read_text())
        self.assertEqual(slot_map["slots"], {SLOT_CLEAN: SLOT})

    def test_prose_leaks_are_blocked_and_quarantined(self) -> None:
        cases = {
            "identifiers": ("then", f"the tool calls {LEAKED_ID} once"),
            "identifiers-zero-width": ("then", "the tool calls computeCart\u200bTotal_v2 once"),
            "verbatim": ("then", VERBATIM_RUN),
            "code-fence": ("then", "the tool prints ```x``` to the screen"),
            "code-line": ("then", "the result is shown\nimport groceries"),
            "source-name": ("then", "the tool acts like WidgetForge does"),
            "source-path": ("then", f"the tool reads {self.c}/quarantine/src/a.txt"),
            "drafts-path": ("then", f"the tool reads {self.d}/drafts/x"),
            "task-fragment": ("then", f"see ~/.local/state/app-recreate/contaminated/{TASK_ID}/quarantine"),
            "relative-source-path": ("then", "the logic matches src/cart/totals.js exactly"),
            "secret": ("then", "the key ghp_ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 opens it"),
            "commit": ("then", f"the build of {COMMIT} behaves this way"),
        }
        expect = {"identifiers-zero-width": "identifiers", "drafts-path": "source-path",
                  "task-fragment": "source-path", "relative-source-path": "source-path", "commit": "source-name"}
        for label, (field, text) in cases.items():
            with self.subTest(label):
                spec = make_spec("cart-totals")
                spec["behaviors"][0][field] = text
                self.assert_rejected_and_quarantined(spec, expect.get(label, label))

    def test_payload_leaks_are_blocked_and_quarantined(self) -> None:
        encoded = base64.b64encode(f"the helper is {LEAKED_ID} in the code".encode()).decode()
        cases = {
            "identifier-key": ({LEAKED_ID: 1}, "identifiers"),
            "identifier-value": ({"name": LEAKED_ID}, "identifiers"),
            "verbatim": ({"text": VERBATIM_RUN}, "verbatim"),
            "c-path": ({"file": f"{self.c}/quarantine/src/cart/totals.js"}, "source-path"),
            "percent-path": ({"file": f"file://{str(self.c).replace('/', '%2F')}"}, "source-path"),
            "double-percent-path": ({"file": str(self.c).replace("/", "%252F")}, "source-path"),
            "double-slash-path": ({"file": str(self.c).replace("/", "//")}, "source-path"),
            "dot-segment-path": ({"file": str(self.c).replace("/", "/./")}, "source-path"),
            "backslash-path": ({"file": str(self.c).replace("/", "\\")}, "source-path"),
            "code-fence": ({"text": "~~~\nhidden\n~~~"}, "code-fence"),
            "bearer": ({"headers": {"Authorization": "Bearer abcdef0123456789abcdef0123"}}, "secret"),
            "password": ({"password": "hunter2hunter2"}, "secret"),
            "url-credentials": ({"url": "https://admin:s3cretpass@example.com/x"}, "secret"),
            "cookie-header": ("Cookie: sid=9f8e7d6c5b4a39281706f5e4d3c2b1a0", "secret"),
            "base64-identifier": ({"blob": encoded}, "identifiers"),
            "source-name": ({"vendor": "widgetforge"}, "source-name"),
        }
        for label, (data, check) in cases.items():
            with self.subTest(label):
                spec = make_spec("cart-totals")
                spec["example_payloads"][0]["data"] = data
                self.assert_rejected_and_quarantined(spec, check)
        with self.subTest("scenario-input"):
            spec = make_spec("cart-totals")
            spec["scenarios"][0]["steps"][0]["input"] = {"fn": LEAKED_ID}
            self.assert_rejected_and_quarantined(spec, "identifiers")
        with self.subTest("scenario-expect"):
            spec = make_spec("cart-totals")
            spec["scenarios"][0]["expect"][1]["value"] = {"token": "sk-live0123456789abcdefghij"}
            self.assert_rejected_and_quarantined(spec, "secret")

    def test_public_contract_name_may_appear_in_payload_and_prose(self) -> None:
        spec = make_spec("cart-totals")
        spec["public_contract"].append({"kind": "library-api", "name": LEAKED_ID,
                                        "description": "The name must match for callers."})
        spec["example_payloads"][0]["data"]["call"] = LEAKED_ID
        spec["behaviors"][0]["then"] = f"the {LEAKED_ID} entry point returns the sum"
        r = self.handoff(self.draft(spec))
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def test_gate1_must_be_approved(self) -> None:
        path = self.draft(make_spec("cart-totals"))
        decision = json.loads((self.c / "gate1-decision.json").read_text())
        for label, change in (("proceed-false", {"proceed": False}),
                              ("no-build", {"capabilities": {k: "later" for k in DECISIONS}})):
            with self.subTest(label):
                self.write(self.c / "gate1-decision.json", {**decision, **change})
                r = self.handoff(path)
                self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
                self.assertIn("GATE 1", r.stderr)
        (self.c / "gate1-decision.json").unlink()
        r = self.handoff(path)
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertFalse((self.k / "handoff" / "cart-totals").exists())

    def test_only_build_capabilities_cross(self) -> None:
        for unit in ("export-csv", "admin-panel", "not-listed"):
            with self.subTest(unit):
                r = self.handoff(self.draft(make_spec(unit)))
                self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
                self.assertIn("build", r.stderr)
                self.assertFalse((self.k / "handoff" / unit).exists())
        self.assertEqual(self.quarantined(), [])

    def test_unapproved_or_invalid_drafts_are_rejected(self) -> None:
        pending = make_spec("cart-totals")
        pending["review"]["status"] = "rejected"
        missing = make_spec("receipt-print")
        del missing["behaviors"]
        wrong_dir = make_spec("stock-alerts")
        cases = {"not-approved": self.draft(pending), "schema": self.draft(missing),
                 "unit-mismatch": self.draft(wrong_dir, unit="price-rules")}
        unknown_slot = make_spec("stock-alerts")
        unknown_slot["asset_refs"] = [{"slot_id": "image-0000000000", "use": "A logo."}]
        cases["unknown-slot"] = self.draft(unknown_slot)
        for label, path in cases.items():
            with self.subTest(label):
                r = self.handoff(path)
                self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
                self.assertEqual(json.loads(r.stdout)["handed_off"], [])
        self.assertEqual(list((self.k / "handoff").glob("*/spec.json")), [])

    def test_hostile_draft_files_are_refused(self) -> None:
        secret = self.write(self.c / "quarantine" / "src" / "private.json", make_spec("cart-totals"))
        link = self.d / "drafts" / "cart-totals" / "spec.json"
        link.parent.mkdir(parents=True)
        link.symlink_to(secret)
        r = self.handoff(link)
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertEqual(self.quarantined(), [])
        self.assertEqual(self.scan(secret).returncode, 2)
        outside = self.write(self.d / "loose.json", make_spec("cart-totals"))
        self.assertEqual(self.handoff(outside).returncode, 1)
        deep = self.d / "drafts" / "receipt-print" / "spec.json"
        deep.parent.mkdir(parents=True)
        deep.write_text("[" * 5000 + "]" * 5000)
        r = self.handoff(deep)
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertNotIn("Traceback", r.stderr)
        big = self.d / "drafts" / "stock-alerts" / "spec.json"
        big.parent.mkdir(parents=True)
        big.write_text(json.dumps({"pad": "x" * 3_000_000}))
        r = self.handoff(big)
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertNotIn("Traceback", r.stderr)

    def test_hostile_text_shapes_scan_in_linear_time(self) -> None:
        spec = make_spec("cart-totals")
        spec["behaviors"][0]["then"] = "\n" * 150_000 + " \t\r\n" * 20_000 + "1:\n" * 20_000
        spec["example_payloads"][0]["data"] = {
            "a": "a" * 60_000 + "://", "b": "bearer " + "b" * 60_000, "c": "c" * 60_000,
            "d": "cookie:\n" * 10_000, "e": "x/" * 30_000}
        path = self.draft(spec)
        started = time.monotonic()
        r = self.scan(path)
        self.assertLess(time.monotonic() - started, 30)
        self.assertNotIn("Traceback", r.stderr)
        self.assertIn(r.returncode, (0, 1))

    def test_symlinked_handoff_folder_is_refused(self) -> None:
        elsewhere = self.tmp / "elsewhere"
        elsewhere.mkdir()
        (self.k / "handoff" / "cart-totals").symlink_to(elsewhere)
        r = self.handoff(self.draft(make_spec("cart-totals")))
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertEqual(list(elsewhere.iterdir()), [])

    def test_missing_fingerprints_fail_closed(self) -> None:
        (self.c / "fingerprints.json").unlink()
        r = self.handoff(self.draft(make_spec("cart-totals")))
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("fingerprints", r.stderr)

    def test_parallel_handoffs_keep_every_package_item(self) -> None:
        units = ["cart-totals", "receipt-print", "stock-alerts", "price-rules", *(f"batch-{n}" for n in range(8))]
        for _ in range(3):
            paths = [self.draft(make_spec(u)) for u in units]
            procs = []
            for p in paths:
                argv = ([sys.executable, "-I", "-B", str(RECREATE), "handoff"] if RECREATE.is_file()
                        else [sys.executable, "-I", "-B", "-c", BOOT, str(INTAKE_SCRIPTS), "handoff"])
                procs.append(subprocess.Popen([*argv, "--task", str(self.c), str(p)], stdout=subprocess.PIPE,
                                              stderr=subprocess.PIPE, env=dict(os.environ)))
            for proc in procs:
                _, err = proc.communicate(timeout=120)
                self.assertEqual(proc.returncode, 0, err)
            package = json.loads((self.k / "handoff" / "package.json").read_text())
            self.assertEqual(sorted(i["unit_id"] for i in package["items"]), sorted(units))
            context = json.loads((self.k / "context.json").read_text())
            self.assertEqual(sorted(u["unit_id"] for u in context["units"]), sorted(units))

    def contract_ready(self, units: list[str]) -> None:
        for u in units:
            r = self.handoff(self.draft(make_spec(u)))
            self.assertEqual(r.returncode, 0, r.stderr)

    def test_contract_is_validated_and_recorded(self) -> None:
        units = ["cart-totals", "receipt-print"]
        self.contract_ready(units)
        self.write(self.k / "contract.json", make_contract(units))
        r = self.cli("contract", "--task", str(self.c))
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        record = json.loads((self.k / "contract-record.json").read_text())
        self.assertEqual(record["sha256"], hashlib.sha256((self.k / "contract.json").read_bytes()).hexdigest())
        self.assertEqual(record["units"], units)

    def test_contract_refusals(self) -> None:
        units = ["cart-totals", "receipt-print"]
        r = self.cli("contract", "--task", str(self.c))
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.contract_ready(units)
        good = make_contract(units)

        def bad(change) -> dict:
            data = copy.deepcopy(good)
            change(data)
            return data

        cases = {
            "c-path": bad(lambda d: d["commands"]["test"].append(["cat", f"{self.c}/inventory.json"])),
            "d-path": bad(lambda d: d["modules"][0].update(purpose=f"Mirrors {self.d}/drafts")),
            "source-identifier": bad(lambda d: d["shared_types"][0].update(name=LEAKED_ID)),
            "source-name": bad(lambda d: d["shared_types"][0].update(description="Like widgetforge money.")),
            "missing-unit": bad(lambda d: d["modules"].pop()),
            "unknown-slot": bad(lambda d: d["asset_wiring"][0].update(slot_id="image-ffffffffff")),
            "escape-path": bad(lambda d: d["modules"][0].update(path="../outside")),
            "absolute-path": bad(lambda d: d["asset_wiring"][0].update(target_path="/etc/brand.png")),
            "shell-string": bad(lambda d: d["commands"].update(test="make test")),
        }
        for label, data in cases.items():
            with self.subTest(label):
                self.write(self.k / "contract.json", data)
                r = self.cli("contract", "--task", str(self.c))
                self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
                self.assertFalse((self.k / "contract-record.json").exists())

    def test_contract_refuses_tampered_handoff(self) -> None:
        units = ["cart-totals"]
        self.contract_ready(units)
        self.write(self.k / "contract.json", make_contract(units))
        spec = self.k / "handoff" / "cart-totals" / "spec.json"
        spec.write_text(spec.read_text().replace("zero", "one"))
        r = self.cli("contract", "--task", str(self.c))
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("changed after handoff", r.stderr)


if __name__ == "__main__":
    unittest.main()
