from __future__ import annotations

import copy
import fnmatch
import hashlib
import json
import os
import shutil
import subprocess
import sys
import time
import unittest
from pathlib import Path
from unittest import mock

from base import APP_SKILL, RECREATE, RecreateTestCase, bind, decision_file, operator_decision, shared_state
from intakelib import index
from intakelib.recreate import (app_domain, app_roles, app_scan, capture_import, cmd_apk, cmd_app_graph,
                                cmd_apple_bundle, cmd_binary, cmd_compare_bundle, cmd_contracts, cmd_dotnet,
                                cmd_electron, cmd_endpoints, cmd_flow, cmd_obligations, cmd_observe_compare,
                                cmd_routes, cmd_runtime_reconcile, cmd_status, cmd_trace, cmd_unbundle, cmd_unknowns,
                                cmd_unpack, compare_versions, contracts, evidence, gate2, scenario_compare,
                                standin_probe, state, unpack, web_listeners, web_record)

SOURCE_URL = "https://github.com/acmeworks/widgetforge"
SOURCE_TEXT = (
    "export function ledger2024(rows, table) {\n"
    "  const subtotalInCents = rows.reduce((acc, row) => acc + row.unitPriceCents * row.quantity, 0);\n"
    "  return applyRegionalSurcharge(subtotalInCents, table.regionCode, table.tierLevel);\n"
    "}\n"
)
CART, STOCK, RECEIPT = "u-0ca100000001", "u-2c0c00000002", "u-1ec100000003"
OUTSIDE_NAMES = {CART: "cart-totals", STOCK: "stock-alerts", RECEIPT: "receipt-print"}
SCAFFOLD = "scaffold"
SCAFFOLD_FILES = {"pyproject.toml": "[project]\nname = \"internal-app\"\n", "src/app.py": "def main():\n    return 0\n"}
DEPENDS = {CART: [], STOCK: [], RECEIPT: [CART]}
WAVE = {CART: 1, STOCK: 1, RECEIPT: 2}
DECISIONS = {CART: "build", STOCK: "build", RECEIPT: "build", "export-csv": "later"}
ROLE_FILES = APP_SKILL / "roles"
VERIFIED = "2026-12-07T10:30:00+00:00"
SLOT = "image/assets/logo.png"
SLOT_CLEAN = "image-" + hashlib.sha256(SLOT.encode()).hexdigest()[:10]
FAKE_HORCH = """#!/bin/sh
echo "$*" >> "$FAKE_HORCH_LOG"
if [ -n "$FAKE_HORCH_DELAY" ]; then sleep "$FAKE_HORCH_DELAY"; fi
if [ "$FAKE_HORCH_FAIL" = "1" ]; then echo "no pane" >&2; exit 3; fi
if [ -n "$FAKE_HORCH_CLAIMS" ] && ! grep -q '"kind": "start"' "$FAKE_HORCH_CLAIMS"; then exit 4; fi
n=$(wc -l < "$FAKE_HORCH_LOG" | tr -d ' ')
echo "spawned worker-$n (pane p$n)" >&2
"""
SPEC = {
    "spec_id": "",
    "unit": {},
    "title": "Order totals",
    "summary": "The unit computes the total of an order from its lines.",
    "behaviors": [{"behavior_id": "b1", "given": "an order with 2 lines", "when": "the operator asks for the total",
                   "then": "the tool shows the sum of each price times its count"}],
    "state_model": {"entities": [], "transitions": [], "invariants": ["The total is never below zero."]},
    "ui_surface": {"screens": []},
    "test_seams": [{"seam_id": "total-cli", "kind": "cli", "description": "A command prints the total as JSON."}],
    "unknowns": [],
    "asset_refs": [],
    "public_contract": [],
    "example_payloads": [],
    "scenarios": [],
    "review": {"reviewer": "sanitizer", "status": "pending"},
}
CONTRACT = {
    "schema_version": 1,
    "language": "python",
    "modules": [],
    "shared_types": [],
    "interfaces": [],
    "test_seams": [],
    "asset_wiring": [],
    "commands": {"build": [["python3", "-m", "compileall", "src"]],
                 "test": [["python3", "-m", "unittest", "discover", "-s", "tests"]]},
    "dependencies": [],
}


def capability_id(unit: str) -> str:
    return OUTSIDE_NAMES.get(unit, unit)


def clean_id(key: str) -> str:
    return key if key in OUTSIDE_NAMES else "u-" + hashlib.sha256(key.encode()).hexdigest()[:12]


def write(path: Path, data) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, indent=2), encoding="utf-8")
    return path


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def jsonl(path: Path) -> list[dict]:
    if not path.is_file():
        return []
    return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]


CODE_ROLES = ("analyst", "observer", "auditor")
CLEAN_SIDE_ROLES = {"sanitizer", "writer", "reviewer"}
CAPTURE_RUN = "runs/w-00000000000000c1"
SCENARIO_RUN = "runs/checkout"
OBSERVE_RUN = "runs/r-00000000000000a1"
BUNDLE = f"{cmd_unbundle.FOLDER}/b-00000000000000b1"
RECORD_GRANTS = (
    (cmd_unpack.RECORD, CODE_ROLES),
    (f"quarantine/{unpack.KEEP}/p-0000000000000001/member.bin", CODE_ROLES),
    (cmd_apk.RECORD, CODE_ROLES),
    (cmd_apple_bundle.RECORD, CODE_ROLES),
    (cmd_electron.RECORD, CODE_ROLES),
    (cmd_dotnet.RECORD, CODE_ROLES),
    (cmd_binary.RECORD, CODE_ROLES),
    (cmd_flow.FLOW, CODE_ROLES),
    (cmd_app_graph.RECORD, CODE_ROLES),
    (cmd_trace.RECORD, ("analyst", "auditor")),
    (cmd_trace.EDITS, ("analyst",)),
    (cmd_routes.RECORD, CODE_ROLES),
    (cmd_routes.EDITS, ("analyst",)),
    (cmd_contracts.RECORD, CODE_ROLES),
    (contracts.EDITS_FILE, ("analyst",)),
    (cmd_endpoints.RECORD, CODE_ROLES),
    (f"{BUNDLE}/{cmd_unbundle.RECORD}", CODE_ROLES),
    (f"{BUNDLE}/src/main.js", CODE_ROLES),
    (cmd_compare_bundle.RECORD, CODE_ROLES),
    (compare_versions.OWN, CODE_ROLES),
    (cmd_runtime_reconcile.RECORD, CODE_ROLES),
    (f"{cmd_observe_compare.FOLDER}/r-00000000000000a1.r-00000000000000a2.json", CODE_ROLES),
    (f"{scenario_compare.FOLDER}/w-00000000000000d1_w-00000000000000d2.json", CODE_ROLES),
    (standin_probe.RECORD_REL, CODE_ROLES),
    (evidence.RECORD, ("observer", "auditor")),
    (cmd_obligations.RECORD, ("analyst", "observer")),
    (cmd_unknowns.LEDGER, CODE_ROLES),
    (f"{CAPTURE_RUN}/{web_listeners.RECORD}", CODE_ROLES),
    (f"{CAPTURE_RUN}/{web_record.RECORD}", CODE_ROLES),
    (f"{CAPTURE_RUN}/{web_record.CAPTURE}", CODE_ROLES),
    (f"{CAPTURE_RUN}/{capture_import.RECORD}", CODE_ROLES),
    (f"{SCENARIO_RUN}/{evidence.RECORDS['scenario']}", CODE_ROLES),
    (f"{SCENARIO_RUN}/a11y/0.json", CODE_ROLES),
    (f"{OBSERVE_RUN}/{evidence.RECORDS['run']}", CODE_ROLES),
)
UNREDACTED_RUN_FILES = (f"{CAPTURE_RUN}/scripts/s-0001.js", f"{OBSERVE_RUN}/stdout.log", f"{OBSERVE_RUN}/stderr.log")


def role_claims() -> tuple[app_roles.Claim, ...]:
    claim = app_roles.Claim
    return (claim("analyst", unit=CART), claim("observer", run_id="smoke"), claim("auditor"),
            claim("sanitizer", unit=CART), claim("sanitizer", unit=app_roles.STANDIN), claim("writer"),
            claim("writer", unit=CART), claim("writer", unit=CART, fix=True), claim("writer", unit=SCAFFOLD),
            claim("writer", unit=SCAFFOLD, fix=True), claim("reviewer", unit=CART), claim("reviewer", unit=SCAFFOLD))


def covers(listed: Path, path: Path) -> bool:
    return len(path.parts) >= len(listed.parts) and all(map(fnmatch.fnmatchcase, path.parts, listed.parts))


class ParallelRolesTest(RecreateTestCase):
    STATE_DIR = "app-recreate"

    def setUp(self) -> None:
        super().setUp()
        self.make_task(self.STATE_DIR)

    @shared_state
    def make_task(self, state_dir: str) -> None:
        self.task = state.create(self.state / state_dir)
        self.c, self.d, self.k = self.task.c, self.task.d, self.task.k
        self.horch_log = self.tmp / "horch.log"
        self.horch = self.tmp / "bin" / "horch"
        self.horch.parent.mkdir()
        self.horch.write_text(FAKE_HORCH, encoding="utf-8")
        os.chmod(self.horch, 0o755)
        self.write_source_side()
        self.approve(DECISIONS)

    def write_source_side(self) -> None:
        inventory = {"task_id": self.task.id, "files": [{"path": "src/cart/totals.js", "role": "source"}],
                     "source": {"kind": "git", "input": SOURCE_URL + ".git", "url": SOURCE_URL, "ref": None,
                                "commit": "4f0c2e9d1b7a3c5e8f6d2a1b9c0e7f3a5d8b6c4e", "archive_sha256": None}}
        fingerprints = {"shingle_k": index.SHINGLE_K, "sample_mod": index.SAMPLE_MOD,
                        "identifiers": sorted({n for n in index.IDENT_RE.findall(SOURCE_TEXT)
                                               if index.is_distinctive(n)}),
                        "shingles": sorted(index.shingles(SOURCE_TEXT)),
                        "coverage": {"complete": True, "truncated": False, "fingerprinted": [], "omitted": []}}
        bind(self.c, self.c / "inventory.json", inventory)
        bind(self.c, self.c / "fingerprints.json", fingerprints)
        bind(self.c, self.c / "asset-manifest.json", {"task_id": self.task.id, "assets": []})

    def approve(self, decisions: dict[str, str], depends: dict[str, list[str]] | None = None) -> None:
        depends = DEPENDS if depends is None else depends
        caps = [{"capability_id": capability_id(k), "clean_id": clean_id(k), "title": f"Title {k}",
                 "depends_on": [capability_id(d) for d in depends.get(k, [])], "wave": WAVE.get(k, 1)}
                for k in sorted(decisions)]
        doc = {"schema_version": 1, "capabilities": caps}
        listing = bind(self.c, self.c / "capabilities.json", doc)
        state.record_clean_ids(self.task, doc)
        graph = self.bind_graph(caps, sha256(listing))
        packet = bind(self.c, self.c / "gate1-packet.json", {"status": "awaiting-operator", "capabilities": caps,
                                                             "capability_list": {"sha256": sha256(listing)}})
        operator_decision(self.c, {
            "proceed": True, "task_id": self.task.id, "decided": "2026-12-07T10:00:00+00:00",
            "packet_sha256": sha256(packet), "graph_sha256": sha256(graph), "target_language": "python", "target_language_source": "operator",
            "destination_path": str(self.tmp / "dest"), "dependency_policy": "stdlib-only",
            "allowed_dependencies": [], "capabilities": {capability_id(k): v for k, v in decisions.items()},
            "acknowledged_findings": []})
        manifest = json.loads((self.c / "task.json").read_text(encoding="utf-8"))
        manifest.update(gate1="approved", phase="gate1-approved")
        write(self.c / "task.json", manifest)

    def bind_graph(self, caps: list[dict], listing_sha: str | None) -> Path:
        nodes = [{"capability_id": c["capability_id"], "depends_on": c["depends_on"]} for c in caps]
        doc = {"schema_version": 1, "units": {"nodes": nodes}, "cycles": []}
        if listing_sha is not None:
            doc["capability_list_sha256"] = listing_sha
        return bind(self.c, self.c / "graph.json", doc)

    def env(self, **extra: str) -> dict:
        return {"SKILL_INTAKE_MODE": "fleet", "HORCH_ROLE": "app-recreator", "APP_RECREATE_HORCH": str(self.horch),
                "FAKE_HORCH_LOG": str(self.horch_log), **extra}

    def cli(self, *args: str, **extra: str) -> subprocess.CompletedProcess:
        return self.run_recreate(*map(str, args), env=self.env(**extra))

    def popen(self, *args: str, **extra: str) -> subprocess.Popen:
        full = {**os.environ, **self.env(**extra)}
        return subprocess.Popen([sys.executable, "-I", "-B", str(RECREATE), *map(str, args)], env=full,
                                stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)

    def spawn(self, role: str, *flags: str) -> dict:
        r = self.cli("spawn", role, "--task", self.c, *flags)
        self.assertEqual(r.returncode, 0, r.stderr)
        return json.loads(r.stdout)

    def spawn_many(self, *flag_sets: tuple[str, ...]) -> list[tuple[int, str]]:
        procs = [self.popen("spawn", *flags, "--task", self.c, FAKE_HORCH_DELAY="0.5") for flags in flag_sets]
        results = []
        for p in procs:
            out, err = p.communicate(timeout=120)
            results.append((p.returncode, out + err))
        return results

    def settle(self, start: dict, outputs: list[Path], status: str = "ok") -> subprocess.CompletedProcess:
        doc = {"role": start["role"], "status": status, "outputs": [str(p) for p in outputs],
               "error": None if status == "ok" else "the role stopped"}
        write(Path(start["status_file"]), doc)
        return self.cli("role-result", start["status_file"])

    def settle_ok(self, start: dict, outputs: list[Path]) -> None:
        r = self.settle(start, outputs)
        self.assertEqual(r.returncode, 0, r.stderr)

    def starts(self) -> list[dict]:
        return [ln for ln in jsonl(app_roles.log_path(self.task)) if ln["kind"] == "start"]

    def spawn_calls(self) -> list[str]:
        return self.horch_log.read_text(encoding="utf-8").splitlines() if self.horch_log.is_file() else []

    def unit_incidents(self, unit: str) -> list[dict]:
        folder = self.c / "units" / unit / "incidents"
        return [json.loads(p.read_text()) for p in sorted(folder.glob("inc-*.json"))] if folder.is_dir() else []

    def task_incidents(self) -> list[dict]:
        folder = self.c / "contaminated" / "incidents"
        found = [json.loads(p.read_text()) for p in sorted(folder.glob("inc-*.json"))] if folder.is_dir() else []
        return [i for i in found if "domain-snapshot" in i["checks"]]

    def draft_path(self, unit: str) -> Path:
        return self.d / "drafts" / unit / "spec.json"

    def write_draft(self, unit: str, review: str) -> Path:
        spec = copy.deepcopy(SPEC)
        spec["spec_id"] = f"spec-{unit}"
        spec["unit"] = {"unit_id": unit, "capability_id": unit, "depends_on": DEPENDS[unit], "wave": WAVE[unit]}
        spec["review"]["status"] = review
        return write(self.draft_path(unit), spec)

    def scan(self, unit: str) -> None:
        r = self.cli("scan", "--task", self.c, self.draft_path(unit))
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    @shared_state
    def run_analyst_and_sanitizer(self, unit: str) -> None:
        analyst = self.spawn("analyst", "--unit", unit)
        self.settle_ok(analyst, [self.write_draft(unit, "pending")])
        self.scan(unit)
        sanitizer = self.spawn("sanitizer", "--unit", unit)
        self.settle_ok(sanitizer, [self.write_draft(unit, "approved")])

    @shared_state
    def hand_off(self, *units: str) -> None:
        r = self.cli("handoff", "--task", self.c, *[self.draft_path(u) for u in units])
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def write_contract(self, units: list[str]) -> Path:
        contract = copy.deepcopy(CONTRACT)
        contract["modules"] = [{"module_id": f"mod-{u}", "path": f"src/part_{i}", "units": [u],
                                "purpose": "Holds the code of 1 unit."} for i, u in enumerate(units)]
        contract["test_seams"] = [{"seam_id": "cli-json", "kind": "cli", "units": list(units),
                                   "description": "Each unit has 1 command that prints JSON."}]
        return write(self.k / "contract.json", contract)

    @shared_state
    def record_contract(self, units: list[str]) -> None:
        start = self.spawn("writer")
        self.settle_ok(start, [self.write_contract(units)])
        r = self.cli("contract", "--task", self.c)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    @shared_state
    def ready_for_writers(self) -> None:
        for unit in (CART, STOCK, RECEIPT):
            self.run_analyst_and_sanitizer(unit)
        self.hand_off(CART, STOCK, RECEIPT)
        self.record_contract([CART, STOCK, RECEIPT])

    def file_rows(self, unit: str) -> list[dict]:
        roots = [(self.k / "out", "out/")]
        if unit != SCAFFOLD:
            roots.append((self.k / "units" / unit / "out", f"units/{unit}/out/"))
        rows = [{"path": prefix + p.relative_to(root).as_posix(), "sha256": sha256(p),
                 "mode": "100755" if p.stat().st_mode & 0o111 else "100644"}
                for root, prefix in roots for p in sorted(root.rglob("*")) if p.is_file()]
        return sorted(rows, key=lambda r: r["path"])

    @shared_state
    def record(self, unit: str, status: str, verified: str, fix_iterations: int = 0) -> Path:
        doc = {"unit_id": unit, "status": status, "files": self.file_rows(unit), "task_id": self.task.id,
               "verified": verified, "fix_iterations": fix_iterations, "max_fix_iterations": 3,
               "blocked_by": [], "reasons": [], "checks": []}
        self.assertEqual(self.schema_errors(doc, "unit-verify"), [])
        return bind(self.c, self.c / "units" / unit / "verify.json", doc)

    @shared_state
    def ready_for_units(self) -> None:
        self.ready_for_writers()
        self.write_scaffold()
        self.review_scaffold("pass")
        self.record(SCAFFOLD, "passed", VERIFIED)

    @shared_state
    def pass_unit(self, unit: str) -> None:
        self.write_unit(unit)
        self.review_unit(unit, "pass")
        self.record(unit, "passed", VERIFIED)

    def out(self, unit: str, name: str = "main.py") -> Path:
        path = self.k / "units" / unit / "out" / "src" / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(f"def run():\n    return '{unit}'\n", encoding="utf-8")
        return path

    @staticmethod
    def report_doc(unit: str, files: list[str], role: str = "writer") -> dict:
        return {"role": role, "unit": unit, "spec_id": f"spec-{unit}", "status": "complete", "changed_files": files,
                "verification": [{"argv": ["python3", "-m", "unittest"], "exit_code": 0}]}

    def report(self, unit: str, role: str, verdict: str | None = None) -> Path:
        doc = self.report_doc(unit, [f"units/{unit}/out/src/main.py"], role)
        if verdict:
            doc["verdict"] = verdict
            doc["verdicts"] = [{"item": "b1", "result": verdict}]
        name = "review.json" if role == "reviewer" else "report.json"
        return write(self.k / "units" / unit / name, doc)

    @shared_state
    def write_unit(self, unit: str) -> None:
        start = self.spawn("writer", "--unit", unit)
        self.settle_ok(start, [self.out(unit), self.report(unit, "writer")])

    @shared_state
    def review_unit(self, unit: str, verdict: str) -> None:
        start = self.spawn("reviewer", "--unit", unit)
        self.settle_ok(start, [self.report(unit, "reviewer", verdict)])

    def scaffold_files(self) -> list[Path]:
        paths = [self.k / "out" / rel for rel in SCAFFOLD_FILES]
        for path, text in zip(paths, SCAFFOLD_FILES.values()):
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8")
        return paths

    def scaffold_report(self, role: str, verdict: str | None = None, files: list[str] | None = None) -> Path:
        doc = {"role": role, "unit": SCAFFOLD, "spec_id": f"spec-{SCAFFOLD}", "status": "complete",
               "changed_files": files if files is not None else sorted(f"out/{rel}" for rel in SCAFFOLD_FILES),
               "verification": [{"argv": ["python3", "-m", "compileall", "src"], "exit_code": 0}]}
        if verdict:
            doc["verdict"] = verdict
            doc["verdicts"] = [{"item": SCAFFOLD, "result": verdict}]
        return write(self.k / "units" / SCAFFOLD / ("review.json" if role == "reviewer" else "report.json"), doc)

    @shared_state
    def write_scaffold(self) -> dict:
        start = self.spawn("writer", "--unit", SCAFFOLD)
        self.settle_ok(start, [*self.scaffold_files(), self.scaffold_report("writer")])
        return start

    @shared_state
    def review_scaffold(self, verdict: str) -> None:
        start = self.spawn("reviewer", "--unit", SCAFFOLD)
        self.settle_ok(start, [self.scaffold_report("reviewer", verdict, [])])

    def scaffold_action(self, role: str) -> dict:
        return {"actor": "controller", "step": f"spawn-{role}", "unit": SCAFFOLD, "wave": 0,
                "argv": ["recreate", "spawn", role, "--task", str(self.c), "--unit", SCAFFOLD], "title": None}

    def next_actions(self) -> list[dict]:
        r = self.cli("next", "--task", self.c)
        self.assertEqual(r.returncode, 0, r.stderr)
        again = self.cli("next", "--task", self.c)
        self.assertEqual(again.stdout, r.stdout)
        return json.loads(r.stdout)["next"]

    def status(self) -> dict:
        r = self.cli("status", "--task", self.c)
        self.assertEqual(r.returncode, 0, r.stderr)
        return json.loads(r.stdout)

    def unit_states(self) -> dict[str, str]:
        return {u["unit"]: u["state"] for u in self.status()["units"]}

    def action(self, step: str, unit: str | None, *argv: str, actor: str = "controller") -> dict:
        doc = {"actor": actor, "step": step, "unit": unit, "wave": WAVE.get(unit) if unit else None,
               "argv": ["recreate", *argv]}
        return {**doc, "title": f"Title {unit}"} if unit else doc

    def spawn_action(self, role: str, unit: str | None) -> dict:
        flags = ["--unit", unit] if unit else []
        return self.action(f"spawn-{role}", unit, "spawn", role, "--task", str(self.c), *flags)

    def verify_step(self, unit: str) -> dict:
        return {"actor": "operator", "step": "verify", "unit": unit, "wave": WAVE.get(unit, 0),
                "argv": ["recreate", "verify", "--task", str(self.c), "--unit", unit],
                "title": None if unit == SCAFFOLD else f"Title {unit}"}


class ConcurrencyTest(ParallelRolesTest):
    def test_two_analysts_on_distinct_units_spawn_at_once(self) -> None:
        results = self.spawn_many(("analyst", "--unit", CART), ("analyst", "--unit", STOCK))
        self.assertEqual([code for code, _ in results], [0, 0], results)
        self.assertEqual(sorted(s["unit"] for s in self.starts()), [CART, STOCK])
        self.assertEqual(len(self.spawn_calls()), 2)

    def test_two_writers_on_distinct_units_settle_cleanly(self) -> None:
        self.ready_for_units()
        cart = self.spawn("writer", "--unit", CART)
        stock = self.spawn("writer", "--unit", STOCK)
        cart_files = [self.out(CART), self.report(CART, "writer")]
        stock_files = [self.out(STOCK), self.report(STOCK, "writer")]
        self.settle_ok(stock, stock_files)
        self.settle_ok(cart, cart_files)
        self.assertEqual(self.unit_incidents(CART) + self.unit_incidents(STOCK) + self.task_incidents(), [])
        ends = [ln for ln in jsonl(app_roles.log_path(self.task)) if ln["kind"] == "end"]
        self.assertEqual({e["id"]: e["state"] for e in ends if e["id"] in (cart["id"], stock["id"])},
                         {cart["id"]: "done", stock["id"]: "done"})

    def test_concurrent_duplicate_claim_is_refused(self) -> None:
        results = self.spawn_many(("analyst", "--unit", CART), ("analyst", "--unit", CART))
        self.assertEqual(sorted(code for code, _ in results), [0, 14], results)
        self.assertEqual(len(self.spawn_calls()), 1)
        self.assertEqual(len(self.starts()), 1)

    def test_sequential_duplicate_claims_are_refused(self) -> None:
        self.spawn("analyst", "--unit", CART)
        for args in (("analyst", "--unit", CART), ("sanitizer", "--unit", CART)):
            r = self.cli("spawn", *args, "--task", self.c)
            self.assertEqual(r.returncode, 14, r.stderr)
        self.assertEqual(len(self.spawn_calls()), 1)

    def test_observer_runs_are_claimed_by_run_id(self) -> None:
        self.spawn("observer", "--run-id", "smoke")
        self.spawn("observer", "--run-id", "checkout")
        r = self.cli("spawn", "observer", "--run-id", "smoke", "--task", self.c)
        self.assertEqual(r.returncode, 14, r.stderr)

    def test_spawn_failure_ends_the_claim_and_frees_it(self) -> None:
        r = self.cli("spawn", "analyst", "--unit", CART, "--task", self.c, FAKE_HORCH_FAIL="1")
        self.assertEqual(r.returncode, 11, r.stderr)
        lines = jsonl(app_roles.log_path(self.task))
        self.assertEqual([(ln["kind"], ln.get("state")) for ln in lines], [("start", None), ("end", "error")])
        self.assertEqual(self.status()["active"], [])
        self.spawn("analyst", "--unit", CART)

    def test_the_claim_exists_before_the_pane_starts(self) -> None:
        r = self.cli("spawn", "analyst", "--unit", CART, "--task", self.c,
                     FAKE_HORCH_CLAIMS=str(app_roles.log_path(self.task)))
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual([w["worker"] for w in app_roles.workers(self.task)], ["worker-1"])

    def test_an_abandoned_claim_has_a_close_command(self) -> None:
        start = self.spawn("analyst", "--unit", CART)
        close = ["recreate", "role-result", start["status_file"]]
        self.assertEqual([w["close"] for w in self.status()["active"]], [close])
        r = self.cli(*close[1:])
        self.assertEqual(r.returncode, 12, r.stderr)
        self.assertEqual(self.status()["active"], [])
        self.assertIn(self.spawn_action("analyst", CART), self.next_actions())


class BriefTest(ParallelRolesTest):
    def test_spawn_uses_the_exact_teammate_and_brief(self) -> None:
        start = self.spawn("analyst", "--unit", CART)
        brief = Path(start["brief"])
        self.assertEqual(brief.parent, self.c / "units" / CART / "briefs")
        self.assertEqual(self.spawn_calls(), [f"spawn intake-analyst --exact Read and follow {brief} exactly."])
        self.assertEqual(start["worker"], "worker-1")

    def test_observer_brief_is_brokered(self) -> None:
        start = self.spawn("observer", "--run-id", "smoke")
        text = Path(start["brief"]).read_text(encoding="utf-8")
        plan = self.c / "runs" / "smoke.json"
        self.assertIn(f"- {plan}", text)
        self.assertIn(f"recreate observe-run --task {self.c} --plan {plan} --plan-sha256 <", text)
        self.assertIn("Mode: brokered", text)

    def test_clean_briefs_name_only_clean_paths(self) -> None:
        self.ready_for_units()
        self.pass_unit(CART)
        start = self.spawn("writer", "--unit", RECEIPT)
        text = Path(start["brief"]).read_text(encoding="utf-8")
        named = [w for w in text.split() if w.startswith("/") and w != str(ROLE_FILES / "writer.md")]
        self.assertTrue(named)
        self.assertTrue(all(w.startswith(str(self.k)) for w in named), named)
        self.assertIn(str(self.k / "units" / CART / "out"), text)

    def test_each_brief_names_its_app_recreate_role_file(self) -> None:
        self.ready_for_units()
        starts = [self.spawn("observer", "--run-id", "smoke"), self.spawn("writer", "--unit", CART),
                  self.spawn("reviewer", "--unit", STOCK)]
        for start in starts:
            text = Path(start["brief"]).read_text(encoding="utf-8")
            self.assertIn(f"- Role file: {ROLE_FILES / (start['role'] + '.md')}\n", text)

    def test_analyst_brief_maps_each_asset_slot_to_its_clean_id(self) -> None:
        assets = [{"slot_id": SLOT, "kind": "image", "path": "assets/logo.png", "bytes": 10, "sha256": None,
                   "constraints": {"format": "png", "width": 64, "height": 64}}]
        bind(self.c, self.c / "asset-manifest.json", {"task_id": self.task.id, "assets": assets})
        start = self.spawn("analyst", "--unit", CART)
        text = Path(start["brief"]).read_text(encoding="utf-8")
        self.assertIn(f'- "{SLOT}" -> {SLOT_CLEAN}\n', text)
        self.assertIn(f"- {self.c / 'asset-slots.json'}\n", text)
        slots = json.loads((self.c / "asset-slots.json").read_text(encoding="utf-8"))["slots"]
        self.assertEqual(slots, {SLOT_CLEAN: SLOT})

    def test_a_source_name_capability_reaches_no_clean_brief(self) -> None:
        self.approve({**DECISIONS, "widgetforge": "build", "ledger2024": "build"})
        for command, cap in (("brief", "widgetforge"), ("spawn", "ledger2024")):
            for role in ("writer", "reviewer"):
                r = self.cli(command, role, "--task", self.c, "--unit", cap)
                self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
                self.assertIn("is not the clean id of a capability marked build", r.stderr)
                r = self.cli(command, role, "--task", self.c, "--unit", clean_id(cap))
                self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
                self.assertIn(f"unit {clean_id(cap)} waits for it", r.stderr)
                self.assertNotIn(cap, r.stdout + r.stderr)
        self.assertEqual(list(self.k.rglob("*.md")), [])
        self.assertEqual(self.spawn_calls(), [])
        self.assertEqual(self.starts(), [])

    def test_bad_names_and_units_are_refused(self) -> None:
        cases = [("analyst", "--unit", "../x"), ("analyst", "--unit", "export-csv"), ("analyst", "--unit", "ghost"),
                 ("observer", "--run-id", "r-0123456789abcdef"), ("observer", "--run-id", "a/b"), ("analyst",),
                 ("writer", "--unit", CART)]
        for args in cases:
            r = self.cli("spawn", *args, "--task", self.c)
            self.assertEqual(r.returncode, 2, (args, r.stderr))
        self.assertEqual(self.spawn_calls(), [])

    def test_spawn_needs_fleet_mode(self) -> None:
        r = self.cli("spawn", "analyst", "--unit", CART, "--task", self.c, SKILL_INTAKE_MODE="plain")
        self.assertEqual(r.returncode, 10, r.stderr)

    def test_brief_prints_the_brief_and_status_file(self) -> None:
        self.write_draft(CART, "pending")
        self.scan(CART)
        r = self.cli("brief", "sanitizer", "--task", self.c, "--unit", CART)
        self.assertEqual(r.returncode, 0, r.stderr)
        out = json.loads(r.stdout)
        self.assertEqual(Path(out["brief"]), self.d / "units" / CART / "briefs" / "sanitizer-1.md")
        self.assertEqual(Path(out["status_file"]), self.d / "units" / CART / "status" / "sanitizer-1.json")


class DomainTest(ParallelRolesTest):
    def test_out_of_set_write_makes_a_unit_incident_only(self) -> None:
        self.ready_for_units()
        cart = self.spawn("writer", "--unit", CART)
        stray = self.report(STOCK, "writer")
        r = self.settle(cart, [self.out(CART), self.report(CART, "writer")])
        self.assertEqual(r.returncode, 12, r.stderr)
        incidents = self.unit_incidents(CART)
        self.assertEqual(len(incidents), 1)
        self.assertIn(f"units/{STOCK}/report.json", incidents[0]["notes"])
        self.assertEqual(self.task_incidents(), [])
        stray.unlink()
        self.write_unit(STOCK)
        self.assertEqual(self.unit_incidents(STOCK), [])
        states = self.unit_states()
        self.assertEqual((states[CART], states[STOCK]), ("incident", "written"))
        self.assertIn(self.spawn_action("reviewer", STOCK), self.next_actions())

    def test_cross_side_write_makes_a_task_incident(self) -> None:
        self.ready_for_units()
        cart = self.spawn("writer", "--unit", CART)
        self.draft_path(STOCK).write_text("{}", encoding="utf-8")
        r = self.settle(cart, [self.out(CART), self.report(CART, "writer")])
        self.assertEqual(r.returncode, 12, r.stderr)
        self.assertEqual(len(self.task_incidents()), 1)
        self.assertEqual(self.unit_incidents(CART), [])
        status = self.status()
        self.assertTrue(status["halted"])
        self.assertEqual(status["next"], [])

    def test_a_halted_task_refuses_every_role_admission(self) -> None:
        self.ready_for_units()
        cart = self.spawn("writer", "--unit", CART)
        self.draft_path(STOCK).write_text("{}", encoding="utf-8")
        self.assertEqual(self.settle(cart, [self.out(CART), self.report(CART, "writer")]).returncode, 12)
        for command, args in (("spawn", ("writer", "--unit", STOCK)), ("brief", ("writer", "--unit", STOCK)),
                              ("spawn", ("observer", "--run-id", "smoke"))):
            r = self.cli(command, *args, "--task", self.c)
            self.assertEqual(r.returncode, 2, (command, args, r.stderr))
            self.assertIn("task-level domain incident", r.stderr)
        self.assertEqual(len(self.spawn_calls()), 10)

    def test_a_unit_incident_refuses_roles_of_that_unit_only(self) -> None:
        self.ready_for_units()
        cart = self.spawn("writer", "--unit", CART)
        stray = self.report(STOCK, "writer")
        self.assertEqual(self.settle(cart, [self.out(CART), self.report(CART, "writer")]).returncode, 12)
        stray.unlink()
        r = self.cli("spawn", "writer", "--unit", CART, "--task", self.c)
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn(f"unit {CART} has a domain incident", r.stderr)
        self.spawn("writer", "--unit", STOCK)

    def test_an_audit_written_after_the_gate1_packet_refuses_admission(self) -> None:
        write(self.c / "sweep" / "audit.jsonl", {"kind": "finding"})
        r = self.cli("spawn", "analyst", "--unit", CART, "--task", self.c)
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("audit.jsonl changed after the GATE 1 packet", r.stderr)
        self.assertEqual(self.spawn_calls(), [])

    def test_concurrent_sibling_writes_are_allowed(self) -> None:
        self.ready_for_units()
        cart = self.spawn("writer", "--unit", CART)
        stock = self.spawn("writer", "--unit", STOCK)
        stock_files = [self.out(STOCK), self.report(STOCK, "writer")]
        self.settle_ok(cart, [self.out(CART), self.report(CART, "writer")])
        self.settle_ok(stock, stock_files)

    def test_an_unlisted_change_in_the_own_set_during_a_sibling_is_an_incident(self) -> None:
        self.ready_for_units()
        cart = self.spawn("writer", "--unit", CART)
        stock = self.spawn("writer", "--unit", STOCK)
        stray = self.out(STOCK, "extra.py")
        r = self.settle(stock, [self.out(STOCK), self.report(STOCK, "writer")])
        self.assertEqual(r.returncode, 12, r.stderr)
        incidents = self.unit_incidents(STOCK)
        self.assertEqual(len(incidents), 1)
        self.assertIn(f"K/units/{STOCK}/out/src/extra.py", incidents[0]["notes"])
        self.settle_ok(cart, [self.out(CART), self.report(CART, "writer")])
        self.assertTrue(stray.is_file())

    def test_a_write_into_an_ended_sibling_is_an_incident(self) -> None:
        self.ready_for_units()
        cart = self.spawn("writer", "--unit", CART)
        stock = self.spawn("writer", "--unit", STOCK)
        self.settle_ok(stock, [self.out(STOCK), self.report(STOCK, "writer")])
        self.out(STOCK).write_text("def run():\n    return 'changed'\n", encoding="utf-8")
        r = self.settle(cart, [self.out(CART), self.report(CART, "writer")])
        self.assertEqual(r.returncode, 12, r.stderr)
        self.assertIn(f"K/units/{STOCK}/out/src/main.py", self.unit_incidents(CART)[0]["notes"])

    def test_a_clean_role_that_changes_controller_evidence_halts_the_task(self) -> None:
        self.ready_for_units()
        for target in (self.k / "handoff" / STOCK / "spec.json", self.k / "contract-record.json",
                       self.c / "units" / SCAFFOLD / "verify.json"):
            with self.subTest(target=target.name):
                original = target.read_bytes()
                cart = self.spawn("writer", "--unit", CART)
                target.write_bytes(original.replace(b"}", b" }", 1))
                r = self.settle(cart, [self.out(CART), self.report(CART, "writer")])
                self.assertEqual(r.returncode, 12, r.stderr)
                self.assertTrue(self.status()["halted"])
                self.assertIn(target.name, self.task_incidents()[-1]["notes"])
                target.write_bytes(original)
                for folder in app_domain.incident_folders(self.task, None):
                    shutil.rmtree(folder)

    def test_a_changed_quarantine_copy_is_an_incident(self) -> None:
        kept = write(self.d / "quarantine-cr" / "inc-0001-spec.json", {"spec_id": "x"})
        analyst = self.spawn("analyst", "--unit", CART)
        kept.write_text("{}", encoding="utf-8")
        r = self.settle(analyst, [self.write_draft(CART, "pending")])
        self.assertEqual(r.returncode, 12, r.stderr)
        self.assertIn("D/quarantine-cr/inc-0001-spec.json", self.unit_incidents(CART)[0]["notes"])

    def test_a_snapshot_over_1_mb_settles(self) -> None:
        many = self.c / "quarantine" / "src"
        many.mkdir(parents=True)
        for n in range(4000):
            (many / f"{n:05d}-{'x' * 200}.txt").write_bytes(b"")
        analyst = self.spawn("analyst", "--unit", CART)
        self.assertGreater(app_roles.snapshot_path(self.task, analyst["id"]).stat().st_size, 1_000_000)
        self.settle_ok(analyst, [self.write_draft(CART, "pending")])
        self.assertEqual(self.task_incidents(), [])

    def test_a_file_that_cannot_be_read_ends_the_claim_with_an_error(self) -> None:
        analyst = self.spawn("analyst", "--unit", CART)
        locked = write(self.d / "drafts" / CART / "notes.json", {})
        locked.chmod(0)
        self.addCleanup(locked.chmod, 0o600)
        r = self.settle(analyst, [self.write_draft(CART, "pending")])
        self.assertEqual(r.returncode, 12, r.stderr)
        self.assertIn("the domain snapshot failed", r.stderr)
        self.assertEqual(self.status()["active"], [])

    def test_a_folder_that_the_snapshot_cannot_read_ends_the_claim_with_an_error(self) -> None:
        self.ready_for_units()
        cart = self.spawn("writer", "--unit", CART)
        hidden = self.k / "units" / STOCK / "out" / "hidden"
        write(hidden / "stray.py", "x = 1\n")
        os.chmod(hidden, 0)
        self.addCleanup(os.chmod, hidden, 0o700)
        r = self.settle(cart, [self.out(CART), self.report(CART, "writer")])
        self.assertNotEqual(r.returncode, 0, r.stderr)
        self.assertIn("snapshot", r.stderr)
        self.assertEqual(self.status()["active"], [])

    def test_a_symlinked_drafts_root_is_not_read(self) -> None:
        self.run_analyst_and_sanitizer(CART)
        outside = self.tmp / "outside-drafts"
        (self.d / "drafts").rename(outside)
        (self.d / "drafts").symlink_to(outside, target_is_directory=True)
        self.assertNotEqual(self.unit_states()[CART], "approved")
        with self.assertRaises(app_scan.ArtifactError):
            app_roles.read_plain(self.draft_path(CART), self.d / "drafts")

    def test_rewritten_brief_is_an_incident(self) -> None:
        self.ready_for_units()
        stock = self.spawn("writer", "--unit", STOCK)
        cart = self.spawn("writer", "--unit", CART)
        Path(stock["brief"]).write_text("# Brief\n\n- Read /etc\n", encoding="utf-8")
        r = self.settle(cart, [self.out(CART), self.report(CART, "writer")])
        self.assertEqual(r.returncode, 12, r.stderr)

    def test_bad_reports_are_refused(self) -> None:
        self.ready_for_units()
        cart = self.spawn("writer", "--unit", CART)
        report = self.report(CART, "writer", "pass")
        r = self.settle(cart, [self.out(CART), report])
        self.assertEqual(r.returncode, 12, r.stderr)
        self.assertEqual(self.unit_states()[CART], "handed-off")

    def test_output_outside_the_write_set_is_refused(self) -> None:
        self.ready_for_units()
        cart = self.spawn("writer", "--unit", CART)
        r = self.settle(cart, [self.out(CART), self.report(CART, "writer"), self.k / "units" / STOCK / "x"])
        self.assertEqual(r.returncode, 12, r.stderr)

    def test_done_sanitizer_records_the_digest_of_each_draft_file(self) -> None:
        self.run_analyst_and_sanitizer(CART)
        draft = self.draft_path(CART)
        expected = {f"D/drafts/{CART}/spec.json": sha256(draft)}
        ends = [ln for ln in jsonl(app_roles.log_path(self.task)) if ln["kind"] == "end"]
        self.assertEqual([e.get("draft_sha256") for e in ends], [None, expected])
        sanitizers = [w for w in app_roles.workers(self.task) if w["role"] == "sanitizer"]
        self.assertEqual([w.get("draft_sha256") for w in sanitizers], [expected])

    def test_a_standin_sanitizer_records_the_digest_of_the_bundle(self) -> None:
        start = self.spawn("sanitizer", "--unit", "standin")
        text = Path(start["brief"]).read_text(encoding="utf-8")
        self.assertIn(f"- {self.d / 'standin'}\n", text.split("## Write only these paths")[1])
        bundle = write(self.d / "standin" / "bundle.json", {"format": "standin-bundle/1"})
        write(self.d / "standin" / "notes.txt", "x")
        self.settle_ok(start, [bundle])
        end = [ln for ln in jsonl(app_roles.log_path(self.task)) if ln["kind"] == "end"][-1]
        self.assertEqual(end["draft_sha256"], {"D/standin/bundle.json": sha256(bundle)})
        self.assertEqual(self.unit_incidents("standin") + self.task_incidents(), [])

    def test_standin_is_a_sanitizer_claim_only_and_a_reserved_unit_id(self) -> None:
        for role in ("analyst", "writer", "reviewer"):
            r = self.cli("spawn", role, "--unit", "standin", "--task", self.c)
            self.assertEqual(r.returncode, 2, (role, r.stderr))
        for reserved in ("standin", SCAFFOLD):
            self.approve({**DECISIONS, reserved: "build"})
            r = self.cli("spawn", "analyst", "--unit", CART, "--task", self.c)
            self.assertEqual(r.returncode, 2, r.stderr)
            self.assertIn(f"the capability id {reserved} is reserved", r.stderr)

    def test_a_parent_segment_in_a_changed_file_is_refused(self) -> None:
        bad = ["out/../units/stock-alerts/out/x.py", f"units/{CART}/out/../report.json", "out/./x.py", "out//x.py",
               f"units/{CART}/out/src/../../x.py", "out/../x.py", f"units/{CART}/out/../x.py"]
        for path in bad:
            self.assertNotEqual(self.schema_errors(self.report_doc(CART, [path]), "unit-report"), [], path)
        self.assertEqual(self.schema_errors(self.report_doc(CART, [f"units/{CART}/out/src/..x.py"]), "unit-report"), [])
        self.ready_for_units()
        cart = self.spawn("writer", "--unit", CART)
        report = write(self.k / "units" / CART / "report.json", self.report_doc(CART, [bad[1]]))
        r = self.settle(cart, [self.out(CART), report])
        self.assertEqual(r.returncode, 12, r.stderr)

    def test_unknown_status_file_is_refused(self) -> None:
        stray = write(self.k / "units" / CART / "status" / "writer-1.json", {"role": "writer"})
        r = self.cli("role-result", stray)
        self.assertEqual(r.returncode, 12, r.stderr)


class SpacedPathTest(ParallelRolesTest):
    STATE_DIR = "app recreate"

    def test_a_state_path_with_a_space_gets_clean_briefs_and_quoted_commands(self) -> None:
        self.ready_for_units()
        text = Path(self.spawn("writer", "--unit", CART)["brief"]).read_text(encoding="utf-8")
        self.assertIn(f"- {self.k / 'units' / CART / 'out'}\n", text)
        start = self.spawn("observer", "--run-id", "smoke")
        text = Path(start["brief"]).read_text(encoding="utf-8")
        plan = self.c / "runs" / "smoke.json"
        self.assertIn(f"recreate observe-run --task '{self.c}' --plan '{plan}'", text)


class StatusTest(ParallelRolesTest):
    def test_next_follows_the_waves_across_restarts(self) -> None:
        analysts = [self.spawn_action("analyst", u) for u in (CART, STOCK, RECEIPT)]
        self.assertEqual(self.next_actions(), analysts)
        for unit in (CART, STOCK, RECEIPT):
            self.run_analyst_and_sanitizer(unit)
        handoffs = [self.action("handoff", u, "handoff", "--task", str(self.c), str(self.draft_path(u)))
                    for u in (CART, STOCK, RECEIPT)]
        self.assertEqual(self.next_actions(), handoffs)
        self.hand_off(CART, STOCK)
        self.assertEqual(self.next_actions(), handoffs[2:])
        self.hand_off(RECEIPT)
        self.assertEqual(self.next_actions(), [self.spawn_action("writer", None)])
        start = self.spawn("writer")
        self.settle_ok(start, [self.write_contract([CART, STOCK, RECEIPT])])
        self.assertEqual(self.next_actions(), [self.action("contract", None, "contract", "--task", str(self.c))])
        self.assertEqual(self.cli("contract", "--task", self.c).returncode, 0)
        self.assertEqual(self.next_actions(), [self.scaffold_action("writer")])
        self.write_scaffold()
        self.assertEqual(self.next_actions(), [self.scaffold_action("reviewer")])
        self.review_scaffold("pass")
        self.assertEqual(self.next_actions(), [self.verify_step(SCAFFOLD)])
        self.record(SCAFFOLD, "passed", VERIFIED)
        self.assertEqual(self.next_actions(), [self.spawn_action("writer", CART), self.spawn_action("writer", STOCK)])
        self.write_unit(CART)
        self.write_unit(STOCK)
        self.assertEqual(self.next_actions(), [self.spawn_action("reviewer", CART), self.spawn_action("reviewer", STOCK)])
        self.review_unit(STOCK, "pass")
        self.assertEqual(self.next_actions(), [self.verify_step(STOCK), self.spawn_action("reviewer", CART)])
        self.review_unit(CART, "pass")
        self.assertEqual(self.next_actions(), [self.verify_step(CART), self.verify_step(STOCK)])
        self.assertEqual(self.unit_states(), {SCAFFOLD: "passed", CART: "reviewed", STOCK: "reviewed",
                                              RECEIPT: "handed-off"})
        self.record(CART, "passed", VERIFIED)
        self.assertEqual(self.next_actions(), [self.verify_step(STOCK), self.spawn_action("writer", RECEIPT)])

    def test_status_reports_waves_and_active_workers(self) -> None:
        start = self.spawn("analyst", "--unit", RECEIPT)
        status = self.status()
        self.assertEqual(status["waves"], [[SCAFFOLD], [CART, STOCK], [RECEIPT]])
        self.assertEqual(status["gate1"], "approved")
        self.assertEqual([w["id"] for w in status["active"]], [start["id"]])
        self.assertEqual(self.unit_states()[RECEIPT], "analyst-running")
        self.assertEqual(self.next_actions(), [self.spawn_action("analyst", u) for u in (CART, STOCK)])

    def test_failed_unit_blocks_only_its_dependents(self) -> None:
        self.ready_for_units()
        self.write_unit(CART)
        self.write_unit(STOCK)
        self.review_unit(STOCK, "pass")
        for _ in range(3):
            self.review_unit(CART, "fail")
        self.assertEqual(self.unit_states(), {SCAFFOLD: "passed", CART: "failed", STOCK: "reviewed",
                                              RECEIPT: "blocked"})
        self.assertEqual(self.next_actions(), [self.verify_step(STOCK)])

    def test_a_unit_incident_is_final_and_the_report_follows(self) -> None:
        self.ready_for_units()
        self.pass_unit(STOCK)
        cart = self.spawn("writer", "--unit", CART)
        stray = self.out(STOCK, "extra.py")
        self.assertEqual(self.settle(cart, [self.out(CART), self.report(CART, "writer")]).returncode, 12)
        stray.unlink()
        self.assertEqual(self.unit_states(), {SCAFFOLD: "passed", CART: "incident", STOCK: "passed",
                                              RECEIPT: "blocked"})
        self.assertEqual(self.next_actions(), [self.action("report", None, "report", "--task", str(self.c))])

    def test_rejected_draft_goes_back_to_an_analyst(self) -> None:
        analyst = self.spawn("analyst", "--unit", CART)
        self.settle_ok(analyst, [self.write_draft(CART, "pending")])
        self.scan(CART)
        sanitizer = self.spawn("sanitizer", "--unit", CART)
        self.settle_ok(sanitizer, [self.write_draft(CART, "rejected")])
        self.assertEqual(self.next_actions()[0], self.spawn_action("analyst", CART))

    def test_a_rejected_scan_of_the_current_draft_goes_back_to_an_analyst(self) -> None:
        analyst = self.spawn("analyst", "--unit", CART)
        draft = self.write_draft(CART, "pending")
        write(draft, {**json.loads(draft.read_text(encoding="utf-8")), "extra": 1})
        self.settle_ok(analyst, [draft])
        self.assertEqual(self.next_actions()[0]["step"], "scan")
        r = self.cli("scan", "--task", self.c, draft)
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertEqual(self.unit_states()[CART], "drafted")
        self.assertEqual(self.next_actions()[0], self.spawn_action("analyst", CART))

    def test_observer_plan_becomes_an_operator_step(self) -> None:
        start = self.spawn("observer", "--run-id", "smoke")
        plan = write(self.c / "runs" / "smoke.json", {"argv": ["./app", "--help"]})
        self.settle_ok(start, [plan])
        step = self.observe_step(plan)
        self.assertEqual(self.next_actions()[0], step)
        self.run_record(plan, "launch_error")
        self.assertEqual(self.next_actions()[0], step)
        self.run_record(plan)
        self.assertNotIn(step, self.next_actions())

    def test_a_run_record_without_an_authority_record_does_not_consume_the_plan(self) -> None:
        start = self.spawn("observer", "--run-id", "smoke")
        plan = write(self.c / "runs" / "smoke.json", {"argv": ["./app", "--help"]})
        self.settle_ok(start, [plan])
        step = self.observe_step(plan)
        write(self.c / "runs" / "r-0123456789abcdef" / "run.json",
              {"plan": f"runs/{plan.name}", "plan_sha256": sha256(plan), "status": "ok"})
        self.assertEqual(self.next_actions()[0], step)

    def run_record(self, plan: Path, status: str = "ok") -> Path:
        return bind(self.c, self.c / "runs" / "r-0123456789abcdef" / "run.json",
                    {"plan": f"runs/{plan.name}", "plan_sha256": sha256(plan), "status": status})

    def test_the_plan_follows_edges_through_a_later_capability(self) -> None:
        self.approve({**DECISIONS, "export-csv": "later"}, {CART: [], STOCK: [], "export-csv": [CART],
                                                            RECEIPT: ["export-csv"]})
        rows = {u["unit"]: u for u in self.status()["units"]}
        self.assertEqual(rows[RECEIPT]["depends_on"], [SCAFFOLD, CART])
        self.assertEqual(self.status()["waves"], [[SCAFFOLD], [CART, STOCK], [RECEIPT]])

    def test_a_graph_of_another_capability_list_is_refused(self) -> None:
        caps = [{"capability_id": capability_id(k), "depends_on": [capability_id(d) for d in DEPENDS.get(k, [])]}
                for k in sorted(DECISIONS)]
        for listing_sha in ("0" * 64, None):
            self.bind_graph(caps, listing_sha)
            r = self.cli("spawn", "analyst", "--unit", CART, "--task", self.c)
            self.assertEqual(r.returncode, 2, (listing_sha, r.stdout))
            self.assertIn("C/graph.json", r.stderr)
            status = self.status()
            self.assertEqual((status["gate1"], status["units"], status["next"]), ("not-approved", [], []))
        (self.c / "graph.json").write_text("{}", encoding="utf-8")
        status = self.status()
        self.assertEqual((status["gate1"], status["next"]), ("not-approved", []))
        self.assertEqual(self.spawn_calls(), [])

    def test_the_plan_refuses_a_graph_of_another_list_without_the_gate1_binding(self) -> None:
        decision = json.loads(decision_file(self.c).read_text(encoding="utf-8"))
        caps = [{"capability_id": capability_id(k), "depends_on": [capability_id(d) for d in DEPENDS.get(k, [])]}
                for k in sorted(DECISIONS)]
        for listing_sha in ("0" * 64, None):
            self.bind_graph(caps, listing_sha)
            with self.assertRaises(app_roles.TaskError) as caught:
                app_roles.plan(self.task, decision)
            self.assertIn("C/graph.json", str(caught.exception))

    def observe_step(self, plan: Path) -> dict:
        step = self.action("observe-run", None, "observe-run", "--task", str(self.c), "--plan", str(plan),
                           "--plan-sha256", sha256(plan), actor="operator")
        return {**step, "plan_sha256": sha256(plan), "loopback_ports": []}

    def observe_steps(self) -> list[dict]:
        return [a for a in self.next_actions() if a["step"] == "observe-run"]

    def test_a_revised_plan_of_a_later_attempt_is_offered_again(self) -> None:
        start = self.spawn("observer", "--run-id", "smoke")
        plan = write(self.c / "runs" / "smoke.json", {"argv": ["./app", "--help"]})
        self.settle_ok(start, [plan])
        self.run_record(plan)
        self.assertEqual(self.observe_steps(), [])
        again = self.spawn("observer", "--run-id", "smoke")
        self.settle_ok(again, [write(plan, {"argv": ["./app", "--version"]})])
        self.assertEqual(self.observe_steps(), [self.observe_step(plan)])

    def test_a_changed_plan_is_not_offered(self) -> None:
        start = self.spawn("observer", "--run-id", "smoke")
        plan = write(self.c / "runs" / "smoke.json", {"argv": ["./app", "--help"]})
        self.settle_ok(start, [plan])
        write(plan, {"argv": ["./app", "--other"]})
        self.assertEqual(self.observe_steps(), [])

    def test_a_failed_latest_attempt_is_not_offered(self) -> None:
        start = self.spawn("observer", "--run-id", "smoke")
        plan = write(self.c / "runs" / "smoke.json", {"argv": ["./app", "--help"]})
        self.settle_ok(start, [plan])
        self.assertEqual(self.observe_steps(), [self.observe_step(plan)])
        again = self.spawn("observer", "--run-id", "smoke")
        self.assertEqual(self.settle(again, [plan], status="error").returncode, 0)
        self.assertEqual(self.observe_steps(), [])

    def test_gate1_not_approved_has_no_unit_steps(self) -> None:
        decision_file(self.c).unlink()
        status = self.status()
        self.assertEqual(status["gate1"], "not-approved")
        self.assertEqual(status["next"], [])


class IncidentAuthorityTest(ParallelRolesTest):
    def cart_incident(self) -> None:
        self.ready_for_units()
        cart = self.spawn("writer", "--unit", CART)
        stray = self.report(STOCK, "writer")
        self.assertEqual(self.settle(cart, [self.out(CART), self.report(CART, "writer")]).returncode, 12)
        stray.unlink()

    def task_halt(self) -> None:
        self.ready_for_units()
        cart = self.spawn("writer", "--unit", CART)
        self.draft_path(STOCK).write_text("{}", encoding="utf-8")
        self.assertEqual(self.settle(cart, [self.out(CART), self.report(CART, "writer")]).returncode, 12)

    def test_a_deleted_c_copy_of_a_task_incident_keeps_the_halt(self) -> None:
        self.task_halt()
        shutil.rmtree(self.c / "contaminated" / "incidents")
        self.assertTrue(app_domain.halted(self.task))
        self.assertTrue(self.status()["halted"])
        r = self.cli("spawn", "writer", "--unit", STOCK, "--task", self.c)
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("task-level domain incident", r.stderr)

    def test_a_deleted_c_copy_of_a_unit_incident_keeps_the_unit_stopped(self) -> None:
        self.cart_incident()
        shutil.rmtree(self.c / "units" / CART / "incidents")
        self.assertTrue(app_domain.unit_incident(self.task, CART))
        self.assertFalse(app_domain.unit_incident(self.task, STOCK))
        self.assertEqual(self.unit_states()[CART], "incident")
        r = self.cli("spawn", "writer", "--unit", CART, "--task", self.c)
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn(f"unit {CART} has a domain incident", r.stderr)

    def test_only_the_authority_record_of_an_incident_stops_work(self) -> None:
        write(self.c / "contaminated" / "incidents" / "inc-00000000.json", {"checks": ["domain-snapshot"]})
        write(self.c / "units" / STOCK / "incidents" / "inc-00000001.json", {"checks": ["domain-snapshot"]})
        self.assertFalse(app_domain.halted(self.task))
        self.assertFalse(app_domain.unit_incident(self.task, STOCK))
        self.assertFalse(self.status()["halted"])
        task_record, _ = app_domain.incident_folders(self.task, None)
        unit_record, _ = app_domain.incident_folders(self.task, STOCK)
        write(unit_record / "inc-00000001.json", {"checks": ["domain-snapshot"]})
        self.assertTrue(app_domain.unit_incident(self.task, STOCK))
        self.assertFalse(app_domain.halted(self.task))
        write(task_record / "inc-00000000.json", {"checks": ["domain-snapshot"]})
        self.assertTrue(app_domain.halted(self.task))

    def test_status_shows_the_halt_when_a_downstream_record_is_broken(self) -> None:
        self.task_halt()
        (self.k / "handoff" / "package.json").write_text("{}", encoding="utf-8")
        status = self.status()
        self.assertTrue(status["halted"])
        self.assertEqual(status["next"], [])
        with mock.patch.object(app_roles, "plan", side_effect=app_roles.TaskError("C/graph.json is broken")):
            report = cmd_status.report(self.task)
        self.assertEqual((report["halted"], report["next"], report["units"]), (True, [], []))
        self.assertIn("C/graph.json", report["error"])

    def test_an_upstream_incident_blocks_a_reviewed_dependent_and_the_report_follows(self) -> None:
        self.ready_for_units()
        self.pass_unit(STOCK)
        self.pass_unit(CART)
        self.write_unit(RECEIPT)
        self.review_unit(RECEIPT, "pass")
        reviewer = self.spawn("reviewer", "--unit", CART)
        stray = self.out(STOCK, "extra.py")
        self.assertEqual(self.settle(reviewer, [self.report(CART, "reviewer", "pass")]).returncode, 12)
        stray.unlink()
        self.assertEqual(self.unit_states(), {SCAFFOLD: "passed", CART: "incident", STOCK: "passed",
                                              RECEIPT: "blocked"})
        self.assertEqual(self.next_actions(), [self.action("report", None, "report", "--task", str(self.c))])


class TransitionLockTest(ParallelRolesTest):
    def held(self, *args: str) -> subprocess.CompletedProcess:
        with state.transition(self.task):
            p = self.popen(*args)
            time.sleep(2)
            self.assertIsNone(p.poll(), "the command did not wait for the transition lock")
        out, err = p.communicate(timeout=120)
        return subprocess.CompletedProcess(args, p.returncode, out, err)

    def test_spawn_waits_for_the_transition_lock(self) -> None:
        r = self.held("spawn", "analyst", "--unit", CART, "--task", self.c)
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_role_result_waits_for_the_transition_lock(self) -> None:
        start = self.spawn("analyst", "--unit", CART)
        draft = self.write_draft(CART, "pending")
        write(Path(start["status_file"]), {"role": "analyst", "status": "ok", "outputs": [str(draft)], "error": None})
        r = self.held("role-result", start["status_file"])
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_an_auditor_start_after_the_gate1_decision_is_refused(self) -> None:
        for command in ("spawn", "brief"):
            r = self.cli(command, "auditor", "--task", self.c)
            self.assertEqual(r.returncode, 2, r.stderr)
            self.assertIn("GATE 1 decision", r.stderr)
        self.assertEqual(self.spawn_calls(), [])


class ObserverPlanTest(ParallelRolesTest):
    def test_a_plan_that_the_runner_refuses_fails_the_settlement(self) -> None:
        for n, doc in enumerate(({"command": ["./app"]}, {"argv": []}, {"argv": ["./app"], "loopback_ports": [0]})):
            with self.subTest(doc=doc):
                start = self.spawn("observer", "--run-id", f"bad-{n}")
                plan = write(self.c / "runs" / f"bad-{n}.json", doc)
                r = self.settle(start, [plan])
                self.assertEqual(r.returncode, 12, r.stderr)
                self.assertIn("plan", r.stderr)
        self.assertEqual([a for a in self.next_actions() if a["step"] == "observe-run"], [])

    def test_an_observer_with_no_plan_fails_the_settlement(self) -> None:
        start = self.spawn("observer", "--run-id", "smoke")
        r = self.settle(start, [])
        self.assertEqual(r.returncode, 12, r.stderr)

    def test_the_operator_step_shows_the_ports_and_the_digest_of_the_plan(self) -> None:
        start = self.spawn("observer", "--run-id", "smoke")
        plan = write(self.c / "runs" / "smoke.json", {"argv": ["./app"], "loopback_ports": [8080]})
        self.settle_ok(start, [plan])
        step = next(a for a in self.next_actions() if a["step"] == "observe-run")
        self.assertEqual((step["loopback_ports"], step["plan_sha256"]), ([8080], sha256(plan)))

    def write_bom_plan(self, run_id: str) -> Path:
        plan = self.c / "runs" / f"{run_id}.json"
        plan.parent.mkdir(parents=True, exist_ok=True)
        plan.write_bytes(b"\xef\xbb\xbf" + json.dumps({"argv": ["./app"], "loopback_ports": [8080]}).encode())
        return plan

    def test_a_plan_with_a_byte_order_mark_fails_the_settlement(self) -> None:
        start = self.spawn("observer", "--run-id", "smoke")
        r = self.settle(start, [self.write_bom_plan("smoke")])
        self.assertEqual(r.returncode, 12, r.stderr)
        self.assertIn("byte order mark", r.stderr)
        self.assertEqual([a for a in self.next_actions() if a["step"] == "observe-run"], [])

    def test_the_preview_of_a_settled_plan_that_does_not_parse_is_an_error(self) -> None:
        plan = self.write_bom_plan("smoke")
        observer = {"role": "observer", "run_id": "smoke", "state": "done", "plan_sha256": sha256(plan)}
        with self.assertRaises(app_roles.TaskError) as caught:
            cmd_status.observer_actions(self.task, [observer])
        self.assertIn("byte order mark", str(caught.exception))
        self.assertIn("smoke", str(caught.exception))

    def test_a_run_record_of_other_plan_bytes_does_not_consume_the_plan(self) -> None:
        start = self.spawn("observer", "--run-id", "smoke")
        plan = write(self.c / "runs" / "smoke.json", {"argv": ["./app", "--help"]})
        self.settle_ok(start, [plan])
        record = self.c / "runs" / "r-0123456789abcdef" / "run.json"
        bind(self.c, record, {"plan": "runs/smoke.json", "plan_sha256": "0" * 64, "status": "ok"})
        self.assertIn("observe-run", [a["step"] for a in self.next_actions()])
        bind(self.c, record, {"plan": "runs/smoke.json", "plan_sha256": sha256(plan), "status": "ok"})
        self.assertNotIn("observe-run", [a["step"] for a in self.next_actions()])


class RoleLogTest(ParallelRolesTest):
    def test_the_end_line_keeps_the_own_digests_out_of_the_role_log(self) -> None:
        self.ready_for_units()
        cart = self.spawn("writer", "--unit", CART)
        self.settle_ok(cart, [self.out(CART), self.report(CART, "writer")])
        end = next(ln for ln in jsonl(app_roles.log_path(self.task)) if ln["kind"] == "end" and ln["id"] == cart["id"])
        self.assertNotIn("own_sha256", end)
        own = app_roles.own_digests(self.task, cart["id"])
        self.assertEqual(own[f"K/units/{CART}/out/src/main.py"], sha256(self.out(CART)))

    def test_an_append_over_the_read_limit_is_refused(self) -> None:
        self.spawn("analyst", "--unit", CART)
        size = app_roles.log_path(self.task).stat().st_size
        with mock.patch.object(app_roles, "LOG_LIMIT", size + 10):
            with self.assertRaises(app_roles.TaskError):
                app_roles.append_line(self.task, {"kind": "worker", "id": "x", "worker": "y" * 20})
        self.assertEqual(app_roles.log_path(self.task).stat().st_size, size)
        self.assertEqual(len(app_roles.workers(self.task)), 1)

    def test_a_role_starts_only_with_room_in_the_log_to_settle(self) -> None:
        self.spawn("analyst", "--unit", CART)
        size = app_roles.log_path(self.task).stat().st_size
        with mock.patch.dict(os.environ, self.env()), mock.patch.object(app_roles, "LOG_LIMIT", 2 * size + 8):
            with self.assertRaises(app_roles.TaskError) as caught:
                app_roles.spawn(self.task, app_roles.Claim("analyst", STOCK))
        self.assertIn("room", str(caught.exception))
        self.assertEqual(len(app_roles.workers(self.task)), 1)
        limit = size + 2 * app_roles.ROLE_RESERVE
        with mock.patch.dict(os.environ, self.env()), mock.patch.object(app_roles, "LOG_LIMIT", limit):
            stock = app_roles.spawn(self.task, app_roles.Claim("analyst", STOCK))
            write(Path(stock["status_file"]), {"role": "analyst", "status": "ok",
                                               "outputs": [str(self.write_draft(STOCK, "pending"))], "error": None})
            self.assertEqual(app_roles.role_result(stock["status_file"])["status"], "ok")
        self.assertEqual([w["state"] for w in app_roles.workers(self.task)], ["running", "done"])


class PassMemoTest(unittest.TestCase):
    def test_each_unit_is_checked_once_on_a_graph_of_splits_and_joins(self) -> None:
        layer, last = {"u0": []}, "u0"
        for n in range(1, 13):
            layer.update({f"a{n}": [last], f"b{n}": [last], f"j{n}": [f"a{n}", f"b{n}"]})
            last = f"j{n}"
        calls = []
        with mock.patch.object(gate2, "read_tree", lambda root, prefix: None), \
                mock.patch.object(gate2.Passes, "own", lambda passes, unit: calls.append(unit) or True):
            self.assertTrue(app_roles.current_pass(mock.Mock(), last, layer))
        self.assertEqual(sorted(calls), sorted(layer))


class StatusPathTest(ParallelRolesTest):
    def test_a_symlinked_status_file_ends_the_claim_with_an_error(self) -> None:
        start = self.spawn("analyst", "--unit", CART)
        other = write(self.tmp / "elsewhere.json", {"role": "analyst", "status": "ok", "outputs": [], "error": None})
        status = Path(start["status_file"])
        status.parent.mkdir(parents=True, exist_ok=True)
        status.symlink_to(other)
        r = self.cli("role-result", status)
        self.assertEqual(r.returncode, 12, r.stderr)
        self.assertIn("unreadable status file", r.stderr)
        self.assertEqual(self.status()["active"], [])

    def test_a_status_folder_linked_out_of_the_task_ends_the_claim_with_an_error(self) -> None:
        start = self.spawn("analyst", "--unit", CART)
        status = Path(start["status_file"])
        outside = self.tmp / "outside-status"
        write(outside / status.name, {"role": "analyst", "status": "ok", "outputs": [], "error": None})
        status.parent.parent.mkdir(parents=True, exist_ok=True)
        status.parent.symlink_to(outside, target_is_directory=True)
        r = self.cli("role-result", status)
        self.assertEqual(r.returncode, 12, r.stderr)
        self.assertIn("unreadable status file", r.stderr)
        self.assertEqual(self.status()["active"], [])


class RecordReadTest(ParallelRolesTest):
    def role_paths(self, c: app_roles.Claim) -> tuple[list[Path], list[Path]]:
        table = app_roles.SCAFFOLD_PATHS if c.unit == SCAFFOLD else app_roles.PATHS
        return table[c.role](self.task, c, [])

    def readers(self, path: Path) -> set[str]:
        return {c.role for c in role_claims() if any(covers(p, path) for p in self.role_paths(c)[0])}

    def test_each_record_is_read_by_exactly_its_granted_roles(self) -> None:
        for rel, roles in RECORD_GRANTS:
            with self.subTest(rel):
                self.assertEqual(self.readers(self.c / rel), set(roles))

    def test_no_clean_side_role_reads_a_record(self) -> None:
        for rel, _ in RECORD_GRANTS:
            with self.subTest(rel):
                self.assertEqual(self.readers(self.c / rel) & CLEAN_SIDE_ROLES, set())

    def test_no_role_writes_a_record(self) -> None:
        for c in role_claims():
            writes = self.role_paths(c)[1]
            for rel, _ in RECORD_GRANTS:
                with self.subTest(role=c.role, unit=c.unit, record=rel):
                    self.assertFalse(any(covers(p, self.c / rel) for p in writes))

    def test_the_auditor_reads_no_unredacted_run_file(self) -> None:
        for rel in UNREDACTED_RUN_FILES:
            with self.subTest(rel):
                self.assertNotIn("auditor", self.readers(self.c / rel))

    def test_the_analyst_reads_the_standin_draft(self) -> None:
        self.assertEqual(self.readers(self.d / app_roles.STANDIN_BUNDLE), {"analyst", "sanitizer"})

    def test_a_role_that_changes_a_record_makes_a_task_incident(self) -> None:
        for rel, _ in RECORD_GRANTS:
            bind(self.c, self.c / rel, {"recorded": True})
        analyst = self.spawn("analyst", "--unit", CART)
        for rel, _ in RECORD_GRANTS:
            write(self.c / rel, {"recorded": False})
        r = self.settle(analyst, [self.write_draft(CART, "pending")])
        self.assertEqual(r.returncode, 12, r.stderr)
        notes = " ".join(i["notes"] for i in self.task_incidents())
        for rel, _ in RECORD_GRANTS:
            self.assertIn(f"C/{rel}", notes)

    def test_a_record_linked_out_of_c_is_refused_as_a_present_path_is(self) -> None:
        for rel in ("inventory.json", *(rel for rel, _ in RECORD_GRANTS)):
            with self.subTest(rel):
                outside = write(self.tmp / "outside" / rel, {"secret": "outside"})
                link = self.c / rel
                link.parent.mkdir(parents=True, exist_ok=True)
                link.unlink(missing_ok=True)
                link.symlink_to(outside)
                with self.assertRaises(app_scan.ArtifactError):
                    app_roles.read_plain(link, self.c)
