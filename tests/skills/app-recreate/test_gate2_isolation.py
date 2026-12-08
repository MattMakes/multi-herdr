from __future__ import annotations

import copy
import hashlib
import json
import os
import socket
import subprocess
import sys
import unittest
from pathlib import Path

from base import RECREATE, RecreateTestCase, bind, operator_decision
from intakelib import index
from intakelib.recreate import state

PASSED, FAILED, BLOCKED, NEEDS_FIX, UNVERIFIED = "passed", "failed", "blocked", "needs-fix", "unverified"
EXIT_NOT_PASSED, EXIT_UNVERIFIED = 5, 13
MAX_FIXES = 3
NO_SANDBOX = {"APP_RECREATE_NO_SANDBOX": "1"}

LEDGER, PRICING, CHECKOUT = "ledger-balance", "price-rules", "checkout-flow"
RECEIPTS, ORDERS = "receipt-mail", "order-feed"
LATER, NEVER = "csv-export", "usage-beacon"
DEPENDS = {LEDGER: [], PRICING: [], CHECKOUT: [PRICING], RECEIPTS: [CHECKOUT], ORDERS: [], LATER: [LEDGER],
           NEVER: []}
WAVE = {LEDGER: 1, PRICING: 1, CHECKOUT: 2, RECEIPTS: 3, ORDERS: 1, LATER: 2, NEVER: 1}
DECISIONS = {LEDGER: "build", PRICING: "build", CHECKOUT: "build", RECEIPTS: "build", ORDERS: "build",
             LATER: "later", NEVER: "never"}
BUILD = sorted(u for u, d in DECISIONS.items() if d == "build")
UNKNOWN_NOTE = "The retry schedule of the payment step is not observed."

RATES_JS = """export const quarterlyTariffMatrix = [
  [1101, 2203, 3307, 4409, 5501, 6607],
  [1213, 2311, 3413, 4517, 5623, 6719],
  [1327, 2423, 3529, 4621, 5737, 6833],
];

export function computeTariffForBasket(basketLines, regionCode, loyaltyTier) {
  let runningSubtotal = 0;
  for (const lineItem of basketLines) {
    const tierRow = quarterlyTariffMatrix[loyaltyTier % quarterlyTariffMatrix.length];
    const unitRate = tierRow[lineItem.skuBand % tierRow.length];
    runningSubtotal += unitRate * lineItem.quantityOrdered;
  }
  if (regionCode === "north-east") {
    runningSubtotal = Math.round(runningSubtotal * 1.0725);
  }
  return Math.max(runningSubtotal, 0);
}
"""
LEDGER_JS = """export function settleAccountBook(bookEntries) {
  const grouped = new Map();
  for (const entryRow of bookEntries) {
    grouped.set(entryRow.accountKey, (grouped.get(entryRow.accountKey) || 0) + entryRow.amountCents);
  }
  return grouped;
}
"""
CAPTURED_JS = """window.__feedBoot = function feedBootstrapper(panelNode, feedRows) {
  const listNode = document.createElement("ul");
  feedRows.forEach(function appendFeedRow(rowData) {
    const itemNode = document.createElement("li");
    itemNode.textContent = rowData.label + " / " + rowData.quantityShipped;
    listNode.appendChild(itemNode);
  });
  panelNode.replaceChildren(listNode);
  return listNode.childElementCount;
};
"""
SOURCE_FILES = {"src/money/rates.js": RATES_JS, "src/books/ledger.js": LEDGER_JS}
SOURCE_LINES = [ln.strip() for text in (RATES_JS, LEDGER_JS, CAPTURED_JS) for ln in text.splitlines()
                if len(ln.strip()) > 12]

TEST_ARGV = ["python3", "-m", "unittest", "discover", "-s", "tests", "-t", "."]
SUM_MODULE = """def balance(entries):
    totals = {}
    for owner, cents in entries:
        totals[owner] = totals.get(owner, 0) + cents
    return totals
"""
SUM_TEST = """import unittest

from {pkg}.core import balance


class CoreTest(unittest.TestCase):
    def test_sums_by_owner(self):
        self.assertEqual(balance([("a", 2), ("b", 5), ("a", 3)]), {{"a": 5, "b": 5}})
"""
FEED_MODULE = """import json
import urllib.request


def fetch_feed(base):
    with urllib.request.urlopen(base + "/api/feed", timeout=10) as reply:
        return reply.status, json.loads(reply.read())
"""
FEED_TEST = """import os
import socket
import unittest

from feed.core import fetch_feed


class FeedTest(unittest.TestCase):
    def test_reads_the_feed_from_the_stand_in(self):
        status, body = fetch_feed(os.environ["RECREATE_STANDIN_URL"])
        self.assertEqual(status, 200)
        self.assertEqual([row["id"] for row in body["rows"]], [1, 2])

    def test_external_network_is_off(self):
        with self.assertRaises(OSError):
            socket.create_connection(("198.51.100.7", 80), timeout=3).close()
"""
READ_PROBE_TEST = """import unittest


class ProbeTest(unittest.TestCase):
    def test_reads_the_outside_source(self):
        with open({path!r}, encoding="utf-8") as f:
            self.assertTrue(f.read())
"""
PORT_PROBE_TEST = """import socket
import unittest


class ProbeTest(unittest.TestCase):
    def test_reaches_another_loopback_service(self):
        socket.create_connection(("127.0.0.1", {port}), timeout=3).close()
"""
DECODE_RUN = """import base64


def boot(blob):
    code = base64.b64decode(blob)
    exec(code)
"""
NETWORK_CALL = """import urllib.request


def ping(url):
    with urllib.request.urlopen(url, timeout=5) as reply:
        return reply.status
"""
CLEAN_PRICING = """def price(lines, surcharge):
    total = sum(rate * count for rate, count in lines)
    return max(round(total * surcharge), 0)
"""
BUNDLE = {
    "format": "standin-bundle/1",
    "created": "2026-12-07T10:00:00+00:00",
    "origins": ["origin-1"],
    "resources": [],
    "static": [{"endpoint": "e1", "origin": "origin-1", "method": "GET", "target": "/api/feed",
                "responses": [{"scenario": "scenario-1", "status": 200, "mime": "application/json",
                               "body": "{\"rows\": [{\"id\": 1}, {\"id\": 2}]}"}]}],
    "coverage": {"endpoints": [{"endpoint_id": "e1", "origin": "origin-1", "method": "GET", "template": "/api/feed",
                                "mode": "static-replay", "transactions": 1, "reason": None}],
                 "exclusions": [], "counts": {"stateful": 0, "static-replay": 1, "unmodeled": 0}},
    "scenarios": [],
}
SPEC = {
    "spec_id": "",
    "unit": {},
    "title": "Unit behavior",
    "summary": "The unit gives 1 capability of the internal app.",
    "behaviors": [{"behavior_id": "b1", "given": "valid input rows", "when": "the operator asks for a result",
                   "then": "the tool gives a result that agrees with the rows"}],
    "state_model": {"entities": [], "transitions": [], "invariants": ["A result is never below zero."]},
    "ui_surface": {"screens": []},
    "test_seams": [{"seam_id": "core-call", "kind": "library", "description": "A function call returns the result."}],
    "unknowns": [],
    "asset_refs": [],
    "public_contract": [],
    "example_payloads": [],
    "scenarios": [{"scenario_id": "s1", "title": "Rows give a result", "behavior_ids": ["b1"],
                   "steps": [{"action": "run", "target": "core", "input": {"rows": 2}}],
                   "expect": [{"subject": "output", "op": "exists"}]}],
    "review": {"reviewer": "sanitizer", "status": "approved"},
}


def write(path: Path, data) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(data if isinstance(data, str) else json.dumps(data, indent=2), encoding="utf-8")
    return path


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def probe() -> dict:
    env = {k: v for k, v in os.environ.items() if not k.startswith(("APP_RECREATE_", "SKILL_INTAKE_"))}
    r = subprocess.run([sys.executable, "-I", "-B", str(RECREATE), "observe-run", "--probe"],
                       capture_output=True, text=True, env=env, timeout=60)
    return json.loads(r.stdout) if r.returncode == 0 else {"mode": "unavailable"}


PROBE = probe()
DIRECT = PROBE.get("mode") == "direct"
SEATBELT = DIRECT and PROBE.get("sandbox") == "sandbox-exec"
NEEDS_SANDBOX = "the host has no usable OS sandbox for direct runs"


class Gate2Case(RecreateTestCase):
    def setUp(self) -> None:
        super().setUp()
        self.task = state.create(self.state / "app-recreate")
        self.c, self.d, self.k = self.task.c, self.task.d, self.task.k
        self.write_outside_side()
        self.approve()
        for unit in BUILD:
            self.write_draft(unit)
        r = self.cli("handoff", "--task", self.c, *[self.d / "drafts" / u / "spec.json" for u in BUILD])
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        for unit in BUILD:
            self.write_clean_unit(unit)
            self.write_review(unit)
        write(self.k / "standin" / "bundle.json", BUNDLE)

    def write_outside_side(self) -> None:
        for rel, text in SOURCE_FILES.items():
            write(self.c / "quarantine" / "src" / rel, text)
        write(self.c / "runs" / "cap-1" / "scripts" / (hashlib.sha256(CAPTURED_JS.encode()).hexdigest() + ".js"),
              CAPTURED_JS)
        every = "\n".join(SOURCE_FILES.values()) + CAPTURED_JS
        inventory = {"task_id": self.task.id,
                     "files": [{"path": rel, "role": "source"} for rel in SOURCE_FILES],
                     "source": {"kind": "git", "input": "https://example.invalid/shop.git", "url": None,
                                "ref": None, "commit": "4f0c2e9d1b7a3c5e8f6d2a1b9c0e7f3a5d8b6c4e",
                                "archive_sha256": None}}
        fingerprints = {"shingle_k": index.SHINGLE_K, "sample_mod": index.SAMPLE_MOD,
                        "identifiers": sorted({n for n in index.IDENT_RE.findall(every) if index.is_distinctive(n)}),
                        "shingles": sorted(index.shingles(every))}
        bind(self.c, self.c / "inventory.json", inventory)
        bind(self.c, self.c / "fingerprints.json", fingerprints)
        bind(self.c, self.c / "asset-manifest.json", {"task_id": self.task.id, "assets": []})

    def approve(self) -> None:
        caps = [{"capability_id": cid, "depends_on": DEPENDS[cid], "wave": WAVE[cid],
                 "unknowns": [UNKNOWN_NOTE] if cid == CHECKOUT else []} for cid in sorted(DECISIONS)]
        listing = bind(self.c, self.c / "capabilities.json", {
            "schema_version": 1, "target": {"kind": "repo"}, "unknowns": ["The admin pages need a login."],
            "capabilities": caps})
        packet = bind(self.c, self.c / "gate1-packet.json", {"status": "awaiting-operator", "capabilities": caps,
                                                             "capability_list": {"sha256": sha256(listing)}})
        operator_decision(self.c, {
            "proceed": True, "task_id": self.task.id, "decided": "2026-12-07T10:00:00+00:00",
            "packet_sha256": sha256(packet), "target_language": "python", "target_language_source": "operator",
            "destination_path": str(self.tmp / "dest"), "dependency_policy": "stdlib-only",
            "allowed_dependencies": [], "capabilities": DECISIONS, "acknowledged_findings": []})
        manifest = json.loads((self.c / "task.json").read_text(encoding="utf-8"))
        manifest.update(gate1="approved", phase="gate1-approved")
        write(self.c / "task.json", manifest)
        self.write_graph()

    def write_graph(self) -> None:
        ids = sorted(DECISIONS)
        nodes = [{"capability_id": c, "depends_on": DEPENDS[c], "wave": WAVE[c], "files": []} for c in ids]
        edges = [{"from": c, "to": d, "kinds": ["declared"], "via": []} for c in ids for d in DEPENDS[c]]
        waves = [sorted(c for c in ids if WAVE[c] == w) for w in sorted(set(WAVE.values()))]
        bind(self.c, self.c / "graph.json", {
            "schema_version": 1, "task_id": self.task.id,
            "summary": {"files": 0, "edges": 0, "unresolved": 0, "unread": 0, "file_cycles": 0, "unit_cycles": 0,
                        "waves": len(waves)},
            "files": {"nodes": [], "unread": [], "cycles": [], "breaks": [], "waves": []},
            "units": {"nodes": nodes, "edges": edges, "test_only_edges": [], "cycles": [], "breaks": [],
                      "waves": waves}})

    def write_draft(self, unit: str) -> None:
        spec = copy.deepcopy(SPEC)
        spec["spec_id"] = f"spec-{unit}"
        spec["unit"] = {"unit_id": unit, "capability_id": unit, "depends_on": DEPENDS[unit], "wave": WAVE[unit]}
        if unit == ORDERS:
            spec["test_seams"] = [{"seam_id": "feed-http", "kind": "http",
                                   "description": "An HTTP call reads the feed rows."}]
        if unit == LEDGER:
            spec["behaviors"].append({"behavior_id": "b2", "given": "no rows", "when": "the operator asks",
                                      "then": "the tool gives an empty result"})
        write(self.d / "drafts" / unit / "spec.json", spec)

    def out(self, unit: str) -> Path:
        return self.k / "units" / unit / "out"

    def write_clean_unit(self, unit: str) -> None:
        if unit == ORDERS:
            write(self.out(unit) / "feed" / "__init__.py", "")
            write(self.out(unit) / "feed" / "core.py", FEED_MODULE)
            write(self.out(unit) / "tests" / "__init__.py", "")
            write(self.out(unit) / "tests" / "test_feed.py", FEED_TEST)
            return
        pkg = unit.replace("-", "_")
        write(self.out(unit) / pkg / "__init__.py", "")
        write(self.out(unit) / pkg / "core.py", SUM_MODULE)
        write(self.out(unit) / "tests" / "__init__.py", "")
        write(self.out(unit) / "tests" / "test_core.py", SUM_TEST.format(pkg=pkg))
        if unit == PRICING:
            write(self.out(unit) / "web" / "tariff.js", RATES_JS)

    def review_doc(self, unit: str, argv: list[str] | None = None, items: list[str] | None = None) -> dict:
        items = items if items is not None else (["b1", "b2", "s1"] if unit == LEDGER else ["b1", "s1"])
        files = sorted(p.relative_to(self.k).as_posix() for p in self.out(unit).rglob("*") if p.is_file())
        return {"role": "reviewer", "unit": unit, "spec_id": f"spec-{unit}", "status": "complete",
                "changed_files": files, "verification": [{"argv": argv or TEST_ARGV, "exit_code": 0}],
                "scenarios": [{"id": "s1", "result": "pass"}], "verdict": "pass",
                "verdicts": [{"item": i, "result": "pass"} for i in items]}

    def write_review(self, unit: str, **kwargs) -> None:
        write(self.k / "units" / unit / "review.json", self.review_doc(unit, **kwargs))

    def cli(self, *args, env: dict | None = None) -> subprocess.CompletedProcess:
        return self.run_recreate(*map(str, args), env=env)

    def verify(self, *units: str, env: dict | None = None) -> tuple[int, dict]:
        flags = [x for u in units for x in ("--unit", u)]
        r = self.cli("verify", "--task", self.c, *flags, env=env)
        self.assertIn(r.returncode, (0, EXIT_NOT_PASSED, EXIT_UNVERIFIED), r.stdout + r.stderr)
        return r.returncode, json.loads(r.stdout)

    def record(self, unit: str) -> dict:
        doc = json.loads((self.c / "units" / unit / "verify.json").read_text(encoding="utf-8"))
        self.assertEqual(self.schema_errors(doc, "unit-verify"), [])
        return doc

    def statuses(self) -> dict[str, str]:
        return {u: self.record(u)["status"] for u in BUILD if (self.c / "units" / u / "verify.json").is_file()}

    def check(self, unit: str, name: str) -> dict:
        return next(c for c in self.record(unit)["checks"] if c["check"] == name)

    def fixes(self, unit: str) -> dict | None:
        path = self.k / "units" / unit / "fixes.json"
        return json.loads(path.read_text(encoding="utf-8")) if path.is_file() else None

    def assert_source_blind(self, text: str) -> None:
        for line in SOURCE_LINES:
            self.assertNotIn(line, text)
        for marker in ("quarantine", "contaminated", "drafts", str(self.c), str(self.d), "src/money", "cap-1"):
            self.assertNotIn(marker, text)

    def assert_files_recorded(self, unit: str) -> None:
        on_disk = {p.relative_to(self.k).as_posix(): sha256(p) for p in self.out(unit).rglob("*") if p.is_file()}
        recorded = {f["path"]: f["sha256"] for f in self.record(unit)["files"]}
        self.assertEqual(recorded, on_disk)

    def report(self) -> dict:
        r = self.cli("report", "--task", self.c)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        doc = json.loads((self.c / "report.json").read_text(encoding="utf-8"))
        self.assertEqual(self.schema_errors(doc, "app-report"), [])
        return doc

    def outcomes(self, report: dict) -> dict[str, str]:
        return {row["capability_id"]: row["outcome"] for row in report["capabilities"]}

    def fail_pricing_out(self, env: dict | None = None, first: int = 1) -> None:
        for n in range(first, MAX_FIXES + 1):
            self.verify(PRICING, env=env)
            self.assertEqual(self.record(PRICING)["status"], NEEDS_FIX)
            self.assertEqual(self.record(PRICING)["fix_iterations"], n)
        code, _ = self.verify(PRICING, env=env)
        self.assertEqual(code, EXIT_NOT_PASSED)


@unittest.skipUnless(DIRECT, NEEDS_SANDBOX)
class IsolationTest(Gate2Case):
    def test_failing_unit_stops_alone_and_blocks_its_dependents(self) -> None:
        code, out = self.verify()
        self.assertEqual(code, EXIT_NOT_PASSED, out)
        web = PASSED if SEATBELT else UNVERIFIED
        self.assertEqual(self.statuses(), {LEDGER: PASSED, PRICING: NEEDS_FIX, CHECKOUT: PASSED, RECEIPTS: PASSED,
                                           ORDERS: web})
        self.assertEqual(self.record(PRICING)["fix_iterations"], 1)
        self.fail_pricing_out(first=2)
        self.assertEqual(self.statuses(), {LEDGER: PASSED, PRICING: FAILED, CHECKOUT: BLOCKED, RECEIPTS: BLOCKED,
                                           ORDERS: web})
        self.assertEqual(self.record(CHECKOUT)["blocked_by"], [PRICING])
        self.assertEqual(self.record(RECEIPTS)["blocked_by"], [PRICING])
        self.assertEqual(self.record(PRICING)["fix_iterations"], MAX_FIXES)
        for unit in (LEDGER, CHECKOUT, RECEIPTS, ORDERS, PRICING):
            self.assert_files_recorded(unit)
        outcomes = self.outcomes(self.report())
        self.assertEqual(outcomes, {LEDGER: PASSED, PRICING: FAILED, CHECKOUT: BLOCKED, RECEIPTS: BLOCKED,
                                    ORDERS: web, LATER: "later", NEVER: "never"})

    def test_pass_is_by_capability_not_by_names_or_layout(self) -> None:
        self.verify(LEDGER)
        self.assertEqual(self.record(LEDGER)["status"], PASSED)
        self.assertEqual(self.record(LEDGER)["fix_iterations"], 0)
        execution = self.check(LEDGER, "sandbox-execution")
        self.assertEqual(execution["status"], "pass")
        self.assertEqual([r["exit_code"] for r in execution["runs"]], [0])
        self.assertIsNone(self.fixes(LEDGER))

    def test_failing_tests_send_the_unit_back(self) -> None:
        write(self.out(LEDGER) / "tests" / "test_core.py", SUM_TEST.format(pkg="ledger_balance").replace("5}", "6}"))
        self.write_review(LEDGER)
        self.verify(LEDGER)
        self.assertEqual(self.record(LEDGER)["status"], NEEDS_FIX)
        self.assertEqual(self.check(LEDGER, "sandbox-execution")["status"], "fail")

    def test_sandbox_denies_reads_of_the_outside_source(self) -> None:
        target = self.c / "quarantine" / "src" / "books" / "ledger.js"
        write(self.out(LEDGER) / "tests" / "test_probe.py", READ_PROBE_TEST.format(path=str(target)))
        self.write_review(LEDGER)
        self.verify(LEDGER)
        self.assertEqual(self.record(LEDGER)["status"], NEEDS_FIX)
        self.assertEqual(self.check(LEDGER, "sandbox-execution")["status"], "fail")

    def test_fixed_unit_passes_on_the_next_round(self) -> None:
        self.verify(PRICING)
        self.assertEqual(self.record(PRICING)["status"], NEEDS_FIX)
        (self.out(PRICING) / "web" / "tariff.js").unlink()
        write(self.out(PRICING) / "price_rules" / "rates.py", CLEAN_PRICING)
        self.write_review(PRICING)
        self.verify(PRICING)
        self.assertEqual(self.record(PRICING)["status"], PASSED)
        self.assertEqual(self.record(PRICING)["fix_iterations"], 1)
        self.assertIsNone(self.fixes(PRICING))

    def test_declared_application_behavior_passes_the_security_resweep(self) -> None:
        write(self.out(LEDGER) / "ledger_balance" / "net.py", NETWORK_CALL)
        self.write_review(LEDGER)
        self.verify(LEDGER)
        self.assertEqual(self.record(LEDGER)["status"], PASSED)
        self.assertEqual(self.check(LEDGER, "security-resweep")["status"], "pass")


@unittest.skipUnless(SEATBELT, "the stand-in loopback rule needs Seatbelt")
class WebUnitTest(Gate2Case):
    def test_web_unit_runs_offline_against_the_stand_in(self) -> None:
        self.verify(ORDERS)
        self.assertEqual(self.record(ORDERS)["status"], PASSED)
        runs = self.check(ORDERS, "sandbox-execution")["runs"]
        self.assertTrue(all(r["standin"] for r in runs))

    def test_web_unit_reaches_only_the_stand_in_port(self) -> None:
        with socket.socket() as other:
            other.bind(("127.0.0.1", 0))
            other.listen()
            write(self.out(ORDERS) / "tests" / "test_probe.py", PORT_PROBE_TEST.format(port=other.getsockname()[1]))
            self.write_review(ORDERS)
            self.verify(ORDERS)
        self.assertEqual(self.record(ORDERS)["status"], NEEDS_FIX)
        self.assertEqual(self.check(ORDERS, "sandbox-execution")["status"], "fail")

    def test_web_unit_without_a_stand_in_does_not_pass(self) -> None:
        (self.k / "standin" / "bundle.json").unlink()
        self.verify(ORDERS)
        self.assertEqual(self.record(ORDERS)["status"], NEEDS_FIX)
        self.assertEqual(self.check(ORDERS, "sandbox-execution")["status"], "fail")


class FixLoopTest(Gate2Case):
    def test_copied_unit_gets_3_source_blind_fix_rounds_then_fails(self) -> None:
        for n in range(1, MAX_FIXES + 1):
            code, _ = self.verify(PRICING, env=NO_SANDBOX)
            self.assertEqual(code, EXIT_NOT_PASSED)
            doc = self.record(PRICING)
            self.assertEqual((doc["status"], doc["fix_iterations"]), (NEEDS_FIX, n))
            fixes = self.fixes(PRICING)
            self.assertEqual(self.schema_errors(fixes, "unit-fixes"), [])
            self.assertTrue(fixes["fixes"])
            for entry in fixes["fixes"]:
                self.assertEqual(set(entry), {"file", "lines", "check_kind", "rule_id"})
                self.assertEqual(entry["file"], f"units/{PRICING}/out/web/tariff.js")
            self.assertIn("line-run", {e["check_kind"] for e in fixes["fixes"]})
            self.assert_source_blind((self.k / "units" / PRICING / "fixes.json").read_text(encoding="utf-8"))
        self.verify(PRICING, env=NO_SANDBOX)
        doc = self.record(PRICING)
        self.assertEqual((doc["status"], doc["fix_iterations"]), (FAILED, MAX_FIXES))
        self.verify(PRICING, env=NO_SANDBOX)
        self.assertEqual(self.record(PRICING)["status"], FAILED)

    def test_failed_unit_blocks_transitive_dependents_only(self) -> None:
        self.fail_pricing_out(env=NO_SANDBOX)
        self.verify(env=NO_SANDBOX)
        self.assertEqual(self.statuses(), {LEDGER: UNVERIFIED, PRICING: FAILED, CHECKOUT: BLOCKED,
                                           RECEIPTS: BLOCKED, ORDERS: UNVERIFIED})
        self.assertEqual(self.record(RECEIPTS)["blocked_by"], [PRICING])

    def test_copy_of_a_captured_web_script_is_caught(self) -> None:
        write(self.out(ORDERS) / "static" / "panel.js", CAPTURED_JS)
        self.write_review(ORDERS)
        self.verify(ORDERS, env=NO_SANDBOX)
        self.assertEqual(self.record(ORDERS)["status"], NEEDS_FIX)
        self.assertTrue(all(e["file"] == f"units/{ORDERS}/out/static/panel.js"
                            for e in self.fixes(ORDERS)["fixes"]))

    def test_copy_of_handed_off_spec_prose_is_caught(self) -> None:
        prose = "The unit gives 1 capability of the internal app. the tool gives a result that agrees with the rows\n"
        write(self.out(LEDGER) / "NOTES.md", prose)
        self.write_review(LEDGER)
        self.verify(LEDGER, env=NO_SANDBOX)
        self.assertEqual(self.record(LEDGER)["status"], NEEDS_FIX)
        self.assertEqual(self.check(LEDGER, "copied-text")["status"], "fail")
        self.assertEqual({e["file"] for e in self.fixes(LEDGER)["fixes"]}, {f"units/{LEDGER}/out/NOTES.md"})

    def test_security_hit_writes_a_rule_fix_entry(self) -> None:
        write(self.out(LEDGER) / "ledger_balance" / "boot.py", DECODE_RUN)
        self.write_review(LEDGER)
        self.verify(LEDGER, env=NO_SANDBOX)
        self.assertEqual(self.record(LEDGER)["status"], NEEDS_FIX)
        self.assertEqual(self.check(LEDGER, "security-resweep")["status"], "fail")
        entries = self.fixes(LEDGER)["fixes"]
        self.assertIn({"file": f"units/{LEDGER}/out/ledger_balance/boot.py", "lines": [6, 6],
                       "check_kind": "security-rule", "rule_id": "SCR-07"}, entries)
        self.assert_source_blind(json.dumps(entries))

    def test_binary_or_symlinked_clean_files_are_not_skipped(self) -> None:
        write(self.out(LEDGER) / "blob.bin", "")
        (self.out(LEDGER) / "blob.bin").write_bytes(b"\0" + RATES_JS.encode())
        (self.out(LEDGER) / "link.js").symlink_to(self.c / "quarantine" / "src" / "money" / "rates.js")
        self.write_review(LEDGER)
        self.verify(LEDGER, env=NO_SANDBOX)
        self.assertEqual(self.record(LEDGER)["status"], NEEDS_FIX)
        files = {e["file"] for e in self.fixes(LEDGER)["fixes"]}
        self.assertEqual(files, {f"units/{LEDGER}/out/blob.bin", f"units/{LEDGER}/out/link.js"})
        self.assertNotIn(f"units/{LEDGER}/out/link.js", {f["path"] for f in self.record(LEDGER)["files"]})


    def test_out_folder_symlinked_to_the_source_is_not_read(self) -> None:
        for path in sorted(self.out(LEDGER).rglob("*"), reverse=True):
            path.rmdir() if path.is_dir() else path.unlink()
        self.out(LEDGER).rmdir()
        self.out(LEDGER).symlink_to(self.c / "quarantine" / "src")
        self.verify(LEDGER, env=NO_SANDBOX)
        doc = self.record(LEDGER)
        self.assertEqual((doc["status"], doc["files"]), (NEEDS_FIX, []))
        self.assertEqual(self.check(LEDGER, "copied-text")["status"], "fail")
        self.assertEqual(self.check(LEDGER, "sandbox-execution")["status"], "fail")


class RefusalTest(Gate2Case):
    def test_no_sandbox_is_unverified_and_never_passed(self) -> None:
        code, out = self.verify(LEDGER, env=NO_SANDBOX)
        self.assertEqual(code, EXIT_UNVERIFIED, out)
        self.assertEqual(self.record(LEDGER)["status"], UNVERIFIED)
        self.assertEqual(self.check(LEDGER, "sandbox-execution")["status"], "unverified")
        self.assertEqual(self.record(LEDGER)["fix_iterations"], 0)

    def test_tampered_handoff_fails_at_once_and_blocks_dependents(self) -> None:
        spec = self.k / "handoff" / PRICING / "spec.json"
        spec.write_text(spec.read_text(encoding="utf-8").replace("Unit behavior", "Unit behaviour"), encoding="utf-8")
        self.verify(env=NO_SANDBOX)
        self.assertEqual(self.record(PRICING)["status"], FAILED)
        self.assertEqual(self.record(PRICING)["fix_iterations"], 0)
        self.assertEqual(self.check(PRICING, "handoff-integrity")["status"], "fail")
        self.assertEqual(self.record(CHECKOUT)["status"], BLOCKED)
        self.assertEqual(self.record(RECEIPTS)["status"], BLOCKED)
        self.assertEqual(self.record(LEDGER)["status"], UNVERIFIED)

    def test_unit_incident_fails_the_unit(self) -> None:
        write(self.c / "units" / LEDGER / "incidents" / "inc-0badf00d.json",
              {"incident_id": "inc-0badf00d", "detected": "2026-12-07T10:00:00+00:00", "artifact": "role writer",
               "checks": ["domain-snapshot"], "action": "escalated-to-user", "notes": "1 write outside the set"})
        self.verify(LEDGER, env=NO_SANDBOX)
        self.assertEqual(self.record(LEDGER)["status"], FAILED)
        self.assertEqual(self.check(LEDGER, "domain-snapshot")["status"], "fail")

    def test_missing_reviewer_verdict_sends_the_unit_back(self) -> None:
        self.write_review(LEDGER, items=["b1", "s1"])
        self.verify(LEDGER, env=NO_SANDBOX)
        self.assertEqual(self.record(LEDGER)["status"], NEEDS_FIX)
        coverage = self.check(LEDGER, "reviewer-coverage")
        self.assertEqual(coverage["status"], "fail")
        self.assertIn("b2", " ".join(coverage["notes"]))

    def test_test_command_that_names_the_contaminated_side_is_refused(self) -> None:
        target = self.c / "quarantine" / "src" / "books" / "ledger.js"
        self.write_review(LEDGER, argv=["python3", str(target)])
        self.verify(LEDGER, env=NO_SANDBOX)
        execution = self.check(LEDGER, "sandbox-execution")
        self.assertEqual(execution["status"], "fail")
        self.assertEqual([r["status"] for r in execution["runs"]], ["refused"])
        self.assertEqual(self.record(LEDGER)["status"], NEEDS_FIX)

    def test_unknown_unit_is_refused(self) -> None:
        r = self.cli("verify", "--task", self.c, "--unit", LATER, env=NO_SANDBOX)
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)


class ReportTest(Gate2Case):
    def test_report_lists_every_outcome_and_no_source_text(self) -> None:
        self.fail_pricing_out(env=NO_SANDBOX)
        self.verify(env=NO_SANDBOX)
        report = self.report()
        self.assertEqual(self.outcomes(report), {LEDGER: UNVERIFIED, PRICING: FAILED, CHECKOUT: BLOCKED,
                                                 RECEIPTS: BLOCKED, ORDERS: UNVERIFIED, LATER: "later",
                                                 NEVER: "never"})
        rows = {row["capability_id"]: row for row in report["capabilities"]}
        self.assertEqual(rows[CHECKOUT]["blocked_by"], [PRICING])
        self.assertIn(UNKNOWN_NOTE, rows[CHECKOUT]["unknowns"])
        self.assertEqual(rows[PRICING]["verify_log"], f"units/{PRICING}/verify.json")
        self.assertGreater(sum(rows[PRICING]["copied_text"].values()), 0)
        self.assertTrue(rows[PRICING]["reasons"])
        self.assertIsNone(rows[LATER]["verify_log"])
        markdown = (self.c / "report.md").read_text(encoding="utf-8")
        for unit in DECISIONS:
            self.assertIn(unit, markdown)
        self.assert_source_blind_report(json.dumps(report) + markdown)
        for path in self.k.glob("units/*/fixes.json"):
            self.assert_source_blind(path.read_text(encoding="utf-8"))

    def assert_source_blind_report(self, text: str) -> None:
        for line in SOURCE_LINES:
            self.assertNotIn(line, text)

    def test_report_before_verify_lists_pending_units(self) -> None:
        outcomes = self.outcomes(self.report())
        self.assertEqual({outcomes[u] for u in BUILD}, {"pending"})


class DomainTest(Gate2Case):
    FAKE_HORCH = "#!/bin/sh\necho \"$*\" >> \"$FAKE_HORCH_LOG\"\necho \"spawned worker-1 (pane p1)\" >&2\n"

    def fleet_env(self) -> dict:
        horch = write(self.tmp / "bin" / "horch", self.FAKE_HORCH)
        os.chmod(horch, 0o755)
        return {"SKILL_INTAKE_MODE": "fleet", "HORCH_ROLE": "app-recreator", "APP_RECREATE_HORCH": str(horch),
                "FAKE_HORCH_LOG": str(self.tmp / "horch.log")}

    def test_verify_and_report_beside_a_role_worker_make_no_incident(self) -> None:
        env = self.fleet_env()
        r = self.cli("spawn", "writer", "--task", self.c, env=env)
        self.assertEqual(r.returncode, 0, r.stderr)
        start = json.loads(r.stdout)
        self.fail_pricing_out(env=NO_SANDBOX)
        self.verify(env=NO_SANDBOX)
        self.report()
        contract = write(self.k / "contract.json", {"schema_version": 1})
        write(Path(start["status_file"]), {"role": "writer", "status": "ok", "outputs": [str(contract)],
                                           "error": None})
        r = self.cli("role-result", start["status_file"], env=env)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        incidents = list(self.c.glob("contaminated/incidents/*.json")) + list(self.c.glob("units/*/incidents/*"))
        self.assertEqual(incidents, [])


if __name__ == "__main__":
    unittest.main()
