from __future__ import annotations

import copy
import hashlib
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

from base import RECREATE, RecreateTestCase, bind, operator_decision
from intakelib import index
from intakelib.recreate import app_roles, state

PASSED, FAILED, BLOCKED, NEEDS_FIX, UNVERIFIED = "passed", "failed", "blocked", "needs-fix", "unverified"
EXIT_NOT_PASSED, EXIT_UNVERIFIED = 5, 13
MAX_FIXES = 3
NO_SANDBOX = {"APP_RECREATE_NO_SANDBOX": "1"}

LEDGER, PRICING, CHECKOUT = "u-2ed900000003", "u-4a1c00000005", "u-0c4e00000001"
RECEIPTS, ORDERS = "u-5ec100000006", "u-3fee00000004"
LATER, NEVER = "u-1c5e00000002", "u-6bea00000007"
OUTSIDE_NAMES = {LEDGER: "ledger-balance", PRICING: "price-rules", CHECKOUT: "checkout-flow",
                 RECEIPTS: "receipt-mail", ORDERS: "order-feed", LATER: "csv-export", NEVER: "usage-beacon"}
DEPENDS = {LEDGER: [], PRICING: [], CHECKOUT: [PRICING], RECEIPTS: [CHECKOUT], ORDERS: [], LATER: [LEDGER],
           NEVER: []}
WAVE = {LEDGER: 1, PRICING: 1, CHECKOUT: 2, RECEIPTS: 3, ORDERS: 1, LATER: 2, NEVER: 1}
DECISIONS = {LEDGER: "build", PRICING: "build", CHECKOUT: "build", RECEIPTS: "build", ORDERS: "build",
             LATER: "later", NEVER: "never"}
BUILD = sorted(u for u, d in DECISIONS.items() if d == "build")
UNKNOWN_NOTE = "The retry schedule of the payment step is not observed."
HANDOFF_NOTE = "No run reached the refund screen."
UNBOUND_REVIEW = ("review.json is not the report of the last done reviewer of this unit, "
                  "or the clean files changed after that review")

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
        with self.assertRaises(PermissionError):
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
FEED_BODY = "{\"rows\": [{\"id\": 1}, {\"id\": 2}]}"
FEED_STEP = {"origin": "origin-1", "method": "GET", "target": "/api/feed", "mime": None, "body": None,
             "expect": {"status": 200, "mime": "application/json", "body": FEED_BODY}}
FEED_CHECK = {"index": 1, "action": "assert", "check": {"step": 0, "status": 200}}
NAVIGATE_GAP = {"index": 0, "action": "navigate", "check": None}
BUNDLE = {
    "format": "standin-bundle/1",
    "created": "2026-12-07T10:00:00+00:00",
    "origins": ["origin-1"],
    "resources": [],
    "static": [{"endpoint": "e1", "origin": "origin-1", "method": "GET", "target": "/api/feed",
                "responses": [{"scenario": f"scenario-{n}", "status": 200, "mime": "application/json",
                               "body": FEED_BODY} for n in (1, 2)]}],
    "coverage": {"endpoints": [{"endpoint_id": "e1", "origin": "origin-1", "method": "GET", "template": "/api/feed",
                                "mode": "static-replay", "transactions": 2, "reason": None}],
                 "exclusions": [], "counts": {"stateful": 0, "static-replay": 1, "unmodeled": 0}},
    "scenarios": [{"scenario_id": "scenario-1", "units": [ORDERS], "capture": {"dropped": 0, "lost": 0, "failures": 0},
                   "steps": [FEED_STEP],
                   "checks": [{**FEED_CHECK, "index": 0, "state": "checked", "reason": None}]}],
}
GAP_SCENARIO = {"scenario_id": "scenario-2", "units": [ORDERS], "capture": {"dropped": 0, "lost": 0, "failures": 0},
                "steps": [FEED_STEP],
                "checks": [{**NAVIGATE_GAP, "state": "missing", "reason": "step-not-passed"},
                           {**FEED_CHECK, "state": "checked", "reason": None}]}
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
        bind(self.c, self.k / "standin" / "bundle.json", BUNDLE)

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
                        "shingles": sorted(index.shingles(every)),
                        "coverage": {"complete": True, "truncated": False, "fingerprinted": [], "omitted": []}}
        bind(self.c, self.c / "inventory.json", inventory)
        bind(self.c, self.c / "fingerprints.json", fingerprints)
        bind(self.c, self.c / "asset-manifest.json", {"task_id": self.task.id, "assets": []})

    def approve(self) -> None:
        caps = [{"capability_id": OUTSIDE_NAMES[u], "clean_id": u, "depends_on": [OUTSIDE_NAMES[d] for d in DEPENDS[u]],
                 "wave": WAVE[u], "unknowns": [UNKNOWN_NOTE] if u == CHECKOUT else []} for u in sorted(DECISIONS)]
        doc = {"schema_version": 1, "target": {"kind": "repo"}, "unknowns": ["The admin pages need a login."],
               "capabilities": caps}
        listing = bind(self.c, self.c / "capabilities.json", doc)
        state.record_clean_ids(self.task, doc)
        packet = bind(self.c, self.c / "gate1-packet.json", {"status": "awaiting-operator", "capabilities": caps,
                                                             "capability_list": {"sha256": sha256(listing)}})
        operator_decision(self.c, {
            "proceed": True, "task_id": self.task.id, "decided": "2026-12-07T10:00:00+00:00",
            "packet_sha256": sha256(packet), "target_language": "python", "target_language_source": "operator",
            "destination_path": str(self.tmp / "dest"), "dependency_policy": "stdlib-only",
            "allowed_dependencies": [], "capabilities": {OUTSIDE_NAMES[u]: d for u, d in DECISIONS.items()},
            "acknowledged_findings": []})
        manifest = json.loads((self.c / "task.json").read_text(encoding="utf-8"))
        manifest.update(gate1="approved", phase="gate1-approved")
        write(self.c / "task.json", manifest)
        self.write_graph()

    def write_graph(self) -> None:
        ids = sorted(DECISIONS)
        name = OUTSIDE_NAMES.get
        nodes = [{"capability_id": name(c), "depends_on": [name(d) for d in DEPENDS[c]], "wave": WAVE[c], "files": []}
                 for c in ids]
        edges = [{"from": name(c), "to": name(d), "kinds": ["declared"], "via": []} for c in ids for d in DEPENDS[c]]
        waves = [sorted(name(c) for c in ids if WAVE[c] == w) for w in sorted(set(WAVE.values()))]
        bind(self.c, self.c / "graph.json", {
            "schema_version": 1, "task_id": self.task.id, "capability_list_sha256": sha256(self.c / "capabilities.json"),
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
        if unit == CHECKOUT:
            spec["unknowns"] = [HANDOFF_NOTE]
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
        path = write(self.k / "units" / unit / "review.json", self.review_doc(unit, **kwargs))
        self.log_reviewer(unit, sha256(path))

    def log_reviewer(self, unit: str, report: str) -> None:
        log = app_roles.log_path(self.task)
        state.private_root(log.parent)
        wid = f"reviewer-{time.time_ns()}@{unit}"
        start = {"kind": "start", "id": wid, "role": "reviewer", "unit": unit,
                 "status_file": str(self.c / "status" / f"{wid}.json")}
        end = {"kind": "end", "id": wid, "state": "done", "report_sha256": report,
               "tree_sha256": app_roles.clean_tree(self.task, unit)}
        with log.open("a", encoding="utf-8") as f:
            f.write(json.dumps(start) + "\n" + json.dumps(end) + "\n")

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
        rows = report["capabilities"]
        self.assertEqual({r["clean_id"]: r["capability_id"] for r in rows}, OUTSIDE_NAMES)
        return {row["clean_id"]: row["outcome"] for row in rows}

    def new_revision(self, n: int) -> None:
        write(self.out(PRICING) / "web" / "tariff.js", RATES_JS + "\n" * n)
        self.write_review(PRICING)

    def fail_pricing_out(self, env: dict | None = None, first: int = 1) -> None:
        for n in range(first, MAX_FIXES + 1):
            self.new_revision(n)
            self.verify(PRICING, env=env)
            self.assertEqual(self.record(PRICING)["status"], NEEDS_FIX)
            self.assertEqual(self.record(PRICING)["fix_iterations"], n)
        self.new_revision(MAX_FIXES + 1)
        code, _ = self.verify(PRICING, env=env)
        self.assertEqual(code, EXIT_NOT_PASSED)
        self.assertEqual(self.record(PRICING)["status"], FAILED)

    def in_process_verify(self, *units: str) -> dict:
        from intakelib.recreate import copied_text, gate2

        return gate2.verify(state.load(str(self.c)), list(units), copied_text.Limits(), 60.0)

    def tail(self, unit: str) -> str:
        runs = self.check(unit, "sandbox-execution")["runs"]
        self.assertTrue(runs)
        return "\n".join(r["output_tail"] for r in runs)

    def bind_scenarios(self, *scenarios: dict) -> None:
        bind(self.c, self.k / "standin" / "bundle.json", {**BUNDLE, "scenarios": list(scenarios)})

    def replay_rows(self, unit: str) -> list[tuple[str, str, list[int]]]:
        rows = self.check(unit, "standin-replay")["scenarios"]
        return [(r["scenario_id"], r["status"], r["missing"]) for r in rows]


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
        target = self.c / "quarantine" / "src" / "src" / "books" / "ledger.js"
        write(self.out(LEDGER) / "tests" / "test_probe.py", READ_PROBE_TEST.format(path=str(target)))
        self.write_review(LEDGER)
        self.verify(LEDGER)
        self.assertEqual(self.record(LEDGER)["status"], NEEDS_FIX)
        self.assertEqual(self.check(LEDGER, "sandbox-execution")["status"], "fail")
        self.assertTrue(target.is_file())
        self.assertIn(f"PermissionError: [Errno 1] Operation not permitted: '{target}'", self.tail(LEDGER))

    def test_sandbox_denies_reads_of_a_local_checkout_outside_the_state_base(self) -> None:
        target = write(self.tmp / "checkout" / "books" / "ledger.js", LEDGER_JS)
        write(self.out(LEDGER) / "tests" / "test_probe.py", READ_PROBE_TEST.format(path=str(target)))
        self.write_review(LEDGER)
        self.verify(LEDGER)
        self.assertEqual(self.check(LEDGER, "sandbox-execution")["status"], "fail")
        self.assertIn("PermissionError", self.tail(LEDGER))
        self.assertIn("test_reads_the_outside_source", self.tail(LEDGER))

    def test_command_that_runs_0_tests_fails(self) -> None:
        self.write_review(LEDGER, argv=["python3", "-c", "print('running 0 tests')"])
        self.verify(LEDGER)
        self.assertEqual(self.check(LEDGER, "sandbox-execution")["status"], "fail")
        self.assertIn("[the test command ran 0 tests]", self.tail(LEDGER))

    def test_test_output_is_capped(self) -> None:
        self.write_review(LEDGER, argv=["python3", "-c", "import sys; sys.stdout.write('x' * (80 << 20))"])
        self.verify(LEDGER)
        self.assertEqual(self.check(LEDGER, "sandbox-execution")["status"], "fail")
        self.assertIn("[the output reached the 64 MiB limit]", self.tail(LEDGER))

    def test_timeout_ends_every_process_of_the_run(self) -> None:
        child = ("import subprocess, time; p = subprocess.Popen(['sleep', '300']); "
                 "print('child', p.pid, flush=True); time.sleep(300)")
        self.write_review(LEDGER, argv=["python3", "-c", child])
        r = self.cli("verify", "--task", self.c, "--unit", LEDGER, "--timeout", "2")
        self.assertEqual(r.returncode, EXIT_NOT_PASSED, r.stdout + r.stderr)
        run = self.check(LEDGER, "sandbox-execution")["runs"][0]
        self.assertEqual(run["status"], "timeout")
        pid = int(run["output_tail"].split("child ")[1].split()[0])
        with self.assertRaises(ProcessLookupError):
            os.kill(pid, 0)

    def test_tests_run_on_the_bytes_that_gate2_records(self) -> None:
        from intakelib.recreate import gate2

        test_file = self.out(LEDGER) / "tests" / "test_core.py"
        good = test_file.read_text(encoding="utf-8")
        bad = good.replace("5}", "6}")
        write(test_file, bad)
        self.write_review(LEDGER)
        real = gate2.run_sandboxed

        def swap(ex, argv):
            write(test_file, good)
            try:
                return real(ex, argv)
            finally:
                write(test_file, bad)

        with mock.patch.object(gate2, "run_sandboxed", swap):
            self.in_process_verify(LEDGER)
        self.assertEqual(self.record(LEDGER)["status"], NEEDS_FIX)
        self.assertEqual(self.check(LEDGER, "sandbox-execution")["status"], "fail")
        recorded = {f["path"]: f["sha256"] for f in self.record(LEDGER)["files"]}
        self.assertEqual(recorded[f"units/{LEDGER}/out/tests/test_core.py"], hashlib.sha256(bad.encode()).hexdigest())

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

    def test_network_call_passes_the_security_resweep_under_the_default_policy(self) -> None:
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
        self.assertEqual([(r["status"], r["standin"]) for r in runs], [("pass", True)])
        self.assertEqual(self.check(ORDERS, "standin-replay")["status"], "pass")
        self.assertEqual(self.replay_rows(ORDERS), [("scenario-1", "passed", [])])

    def test_web_unit_with_a_scenario_that_the_replay_does_not_check_in_full_does_not_pass(self) -> None:
        self.bind_scenarios(BUNDLE["scenarios"][0], GAP_SCENARIO)
        code, _ = self.verify(ORDERS)
        self.assertEqual(code, EXIT_UNVERIFIED)
        self.assertEqual(self.record(ORDERS)["status"], UNVERIFIED)
        self.assertEqual(self.check(ORDERS, "sandbox-execution")["status"], "pass")
        self.assertEqual(self.check(ORDERS, "standin-replay")["status"], "unverified")
        self.assertEqual(self.record(ORDERS)["fix_iterations"], 0)

    def test_web_unit_reaches_only_the_stand_in_port(self) -> None:
        with socket.socket() as other:
            other.bind(("127.0.0.1", 0))
            other.listen()
            write(self.out(ORDERS) / "tests" / "test_probe.py", PORT_PROBE_TEST.format(port=other.getsockname()[1]))
            self.write_review(ORDERS)
            self.verify(ORDERS)
        self.assertEqual(self.record(ORDERS)["status"], NEEDS_FIX)
        self.assertEqual(self.check(ORDERS, "sandbox-execution")["status"], "fail")
        self.assertIn("PermissionError", self.tail(ORDERS))
        self.assertIn("test_reaches_another_loopback_service", self.tail(ORDERS))

    def test_web_unit_without_a_stand_in_does_not_pass(self) -> None:
        (self.k / "standin" / "bundle.json").unlink()
        self.verify(ORDERS)
        self.assertEqual(self.record(ORDERS)["status"], NEEDS_FIX)
        self.assertEqual(self.check(ORDERS, "sandbox-execution")["status"], "fail")


class ReplayTest(Gate2Case):
    def test_record_names_each_scenario_with_its_status_and_missing_checks(self) -> None:
        self.bind_scenarios(BUNDLE["scenarios"][0], GAP_SCENARIO)
        self.verify(ORDERS, env=NO_SANDBOX)
        check = self.check(ORDERS, "standin-replay")
        self.assertEqual(check["status"], "unverified")
        self.assertEqual(self.replay_rows(ORDERS), [("scenario-2", "incomplete", [0]), ("scenario-1", "passed", [])])
        self.assertEqual(check["counts"], {"failed": 0, "incomplete": 1, "passed": 1})
        self.assertIn("standin-replay: scenario-2 is incomplete: the replay has no check for step 0",
                      self.record(ORDERS)["reasons"])

    def test_report_shows_the_missing_checks_of_each_scenario(self) -> None:
        self.bind_scenarios(BUNDLE["scenarios"][0], GAP_SCENARIO)
        self.verify(ORDERS, env=NO_SANDBOX)
        row = next(r for r in self.report()["capabilities"] if r.get("clean_id") == ORDERS)
        self.assertEqual(row["replay"], [
            {"scenario_id": "scenario-2", "status": "incomplete", "missing": [0], "excluded": 0},
            {"scenario_id": "scenario-1", "status": "passed", "missing": [], "excluded": 0}])
        markdown = (self.c / "report.md").read_text(encoding="utf-8")
        self.assertIn("## Stand-in replay", markdown)
        self.assertIn("- order-feed scenario-2: incomplete, missing steps 0", markdown)
        self.assertIn("- order-feed scenario-1: passed, missing steps none", markdown)

    def test_bundle_without_scenarios_does_not_pass_the_replay(self) -> None:
        self.bind_scenarios()
        self.verify(ORDERS, env=NO_SANDBOX)
        check = self.check(ORDERS, "standin-replay")
        self.assertEqual((check["status"], check["scenarios"]), ("unverified", []))
        self.assertIn("the stand-in bundle has no scenario to replay", check["notes"])

    def test_scenario_that_the_stand_in_answers_differently_does_not_pass(self) -> None:
        wrong = {**FEED_STEP, "expect": {**FEED_STEP["expect"], "body": "{\"rows\": []}"}}
        self.bind_scenarios({**BUNDLE["scenarios"][0], "steps": [wrong]})
        self.verify(ORDERS, env=NO_SANDBOX)
        self.assertEqual(self.check(ORDERS, "standin-replay")["status"], "unverified")
        self.assertEqual(self.replay_rows(ORDERS), [("scenario-1", "failed", [])])

    def test_check_that_names_a_step_outside_the_scenario_does_not_pass(self) -> None:
        self.bind_scenarios({**BUNDLE["scenarios"][0], "checks": [{**FEED_CHECK, "check": {"step": 5, "status": 200}}]})
        self.verify(ORDERS, env=NO_SANDBOX)
        self.assertNotEqual(self.record(ORDERS)["status"], PASSED)
        check = self.check(ORDERS, "standin-replay")
        self.assertEqual((check["status"], check["scenarios"]), ("unverified", []))
        self.assertIn("the web unit needs a valid K/standin/bundle.json", check["notes"])

    def test_replay_that_stops_on_an_error_does_not_pass(self) -> None:
        from intakelib.recreate import cmd_standin, gate2
        from intakelib.task import TaskError

        refused = TaskError("the stand-in refused the reset of scenario-1 with status 500")
        with mock.patch.object(cmd_standin, "replay_all", side_effect=refused):
            check = gate2.check_replay(BUNDLE)
        self.assertEqual((check.status, check.scenarios), ("unverified", []))
        self.assertEqual(check.notes, ["the replay stopped: TaskError: the stand-in refused the reset of scenario-1 "
                                       "with status 500"])

    def test_unit_without_an_http_seam_has_no_replay_check(self) -> None:
        self.verify(LEDGER, env=NO_SANDBOX)
        names = [c["check"] for c in self.record(LEDGER)["checks"]]
        self.assertNotIn("standin-replay", names)


class LinuxStandinTest(Gate2Case):
    def test_bwrap_run_serves_the_stand_in_inside_its_network_namespace(self) -> None:
        from intakelib.recreate import gate2

        tmp = os.path.realpath(tempfile.mkdtemp(prefix="recreate-verify-"))
        self.addCleanup(shutil.rmtree, tmp, True)
        ex = gate2.Exec(state.load(str(self.c)), "bwrap", self.out(ORDERS), 30.0, self.k, BUNDLE)
        argv = ["python3", "-m", "unittest", "tests.test_feed.FeedTest.test_reads_the_feed_from_the_stand_in"]
        wrapped = ex.wrap(argv, tmp)
        self.assertIn("--unshare-net", wrapped)
        binds = [tuple(wrapped[i + 1:i + 3]) for i, arg in enumerate(wrapped) if arg == "--ro-bind"]
        self.assertNotIn(("/", "/"), binds)
        self.assertIn((str(self.k), str(self.k)), binds)
        inner = wrapped[wrapped.index("--") + 1:]
        self.assertEqual(inner[-len(argv):], argv)
        ex.prepare(tmp)
        before = set(gate2.INTAKE_SCRIPTS.rglob("*.pyc"))
        r = subprocess.run(inner, cwd=self.out(ORDERS), env=ex.env(tmp), capture_output=True, text=True, timeout=60)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("Ran 1 test", r.stderr)
        self.assertEqual(set(gate2.INTAKE_SCRIPTS.rglob("*.pyc")) - before, set())

    def test_http_seam_with_replay_none_needs_no_stand_in(self) -> None:
        from intakelib.recreate import gate2

        seam = {"seam_id": "api", "kind": "http", "description": "An HTTP call."}
        self.assertTrue(gate2.is_web({"test_seams": [seam]}))
        self.assertTrue(gate2.is_web({"test_seams": [{**seam, "replay": "standin"}]}))
        self.assertFalse(gate2.is_web({"test_seams": [{**seam, "replay": "none"}]}))


class FixLoopTest(Gate2Case):
    def test_repeated_verify_of_the_same_files_spends_no_fix_round(self) -> None:
        for _ in range(MAX_FIXES + 1):
            self.verify(PRICING, env=NO_SANDBOX)
            doc = self.record(PRICING)
            self.assertEqual((doc["status"], doc["fix_iterations"]), (NEEDS_FIX, 1))
        self.assertIn("the clean files did not change", " ".join(doc["reasons"]))
        self.new_revision(2)
        self.verify(PRICING, env=NO_SANDBOX)
        self.assertEqual(self.record(PRICING)["fix_iterations"], 2)

    def test_copied_unit_gets_3_source_blind_fix_rounds_then_fails(self) -> None:
        for n in range(1, MAX_FIXES + 1):
            self.new_revision(n)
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
        self.new_revision(MAX_FIXES + 1)
        self.verify(PRICING, env=NO_SANDBOX)
        doc = self.record(PRICING)
        self.assertEqual((doc["status"], doc["fix_iterations"]), (FAILED, MAX_FIXES))
        self.verify(PRICING, env=NO_SANDBOX)
        self.assertEqual(self.record(PRICING)["status"], FAILED)

    def test_oversized_outside_file_leaves_the_copied_text_check_unverified(self) -> None:
        write(self.c / "quarantine" / "src" / "bundle.js", "var a = 1;\n" * ((8 << 20) // 11 + 1))
        self.verify(LEDGER, env=NO_SANDBOX)
        copied = self.check(LEDGER, "copied-text")
        self.assertEqual(copied["status"], "unverified")
        self.assertIn("1 outside file(s)", " ".join(copied["notes"]))

    def test_scaffold_copy_spends_no_fix_round_of_another_unit(self) -> None:
        write(self.k / "out" / "lib" / "tariff.js", RATES_JS)
        code, out = self.verify(env=NO_SANDBOX)
        self.assertEqual(code, EXIT_NOT_PASSED)
        rows = {row["unit_id"]: row for row in out["units"]}
        self.assertEqual(self.record("scaffold")["status"], NEEDS_FIX)
        self.assertEqual({e["file"] for e in self.fixes("scaffold")["fixes"]}, {"out/lib/tariff.js"})
        for unit in BUILD:
            self.assertEqual((rows[unit]["status"], rows[unit]["fix_iterations"]), ("waiting", 0), unit)
            self.assertFalse((self.c / "units" / unit / "verify.json").exists(), unit)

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
        files = {e["file"] for e in self.fixes(ORDERS)["fixes"]}
        self.assertEqual(files, {f"units/{ORDERS}/out/static/panel.js"})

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
        self.assert_skipped(PRICING, "handoff-integrity")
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
        self.assert_skipped(LEDGER, "domain-snapshot")

    def assert_skipped(self, unit: str, cause: str) -> None:
        execution = self.check(unit, "sandbox-execution")
        self.assertEqual((execution["status"], execution["runs"]), ("skipped", []))
        self.assertIn(cause, " ".join(execution["notes"]))

    def test_task_incident_skips_the_test_commands(self) -> None:
        write(self.c / "contaminated" / "incidents" / "inc-0badf00e.json",
              {"incident_id": "inc-0badf00e", "detected": "2026-12-07T10:00:00+00:00", "artifact": "role writer",
               "checks": ["domain-snapshot"], "action": "escalated-to-user", "notes": "1 write outside the set"})
        self.verify(LEDGER, env=NO_SANDBOX)
        self.assertEqual(self.record(LEDGER)["status"], FAILED)
        self.assert_skipped(LEDGER, "domain-snapshot")

    def test_security_finding_skips_the_test_commands(self) -> None:
        write(self.out(LEDGER) / "ledger_balance" / "boot.py", DECODE_RUN)
        self.write_review(LEDGER)
        self.verify(LEDGER, env=NO_SANDBOX)
        self.assertEqual(self.record(LEDGER)["status"], NEEDS_FIX)
        self.assert_skipped(LEDGER, "security-resweep")

    def test_review_without_scenario_results_sends_the_unit_back(self) -> None:
        doc = self.review_doc(LEDGER)
        del doc["scenarios"]
        self.log_reviewer(LEDGER, sha256(write(self.k / "units" / LEDGER / "review.json", doc)))
        self.verify(LEDGER, env=NO_SANDBOX)
        coverage = self.check(LEDGER, "reviewer-coverage")
        self.assertEqual(coverage["status"], "fail")
        self.assertEqual(coverage["notes"], ["no reviewer pass result for s1 in verdicts and scenarios"])
        self.assertEqual(self.record(LEDGER)["status"], NEEDS_FIX)

    def test_review_that_no_reviewer_run_wrote_sends_the_unit_back(self) -> None:
        write(self.k / "units" / LEDGER / "review.json", self.review_doc(LEDGER, items=["b2", "b1", "s1"]))
        self.verify(LEDGER, env=NO_SANDBOX)
        coverage = self.check(LEDGER, "reviewer-coverage")
        self.assertEqual(coverage["status"], "fail")
        self.assertEqual(coverage["notes"], [UNBOUND_REVIEW])
        self.assertEqual(self.record(LEDGER)["status"], NEEDS_FIX)

    def test_review_of_older_clean_files_sends_the_unit_back(self) -> None:
        write(self.out(LEDGER) / "ledger_balance" / "extra.py", "VALUE = 1\n")
        self.verify(LEDGER, env=NO_SANDBOX)
        coverage = self.check(LEDGER, "reviewer-coverage")
        self.assertEqual(coverage["status"], "fail")
        self.assertEqual(coverage["notes"], [UNBOUND_REVIEW])

    def test_test_program_outside_the_clean_files_is_refused(self) -> None:
        program = write(self.tmp / "checkout" / "run_tests.py", "print('ok')\n")
        self.write_review(LEDGER, argv=[str(program)])
        self.verify(LEDGER, env=NO_SANDBOX)
        execution = self.check(LEDGER, "sandbox-execution")
        self.assertEqual([r["status"] for r in execution["runs"]], ["refused"])
        self.assertIn("outside the clean files", execution["runs"][0]["output_tail"])

    def rebind_package(self, change) -> None:
        path = self.k / "handoff" / "package.json"
        package = json.loads(path.read_text(encoding="utf-8"))
        item = next(i for i in package["items"] if i["unit_id"] == PRICING)
        change(item)
        bind(self.c, path, package)

    def test_malformed_handoff_spec_fails_only_its_unit(self) -> None:
        body = b"{not json"
        path = next(p for p in (self.k / "handoff").rglob("*.json") if PRICING in p.as_posix())
        bind(self.c, path, body)
        self.rebind_package(lambda item: item.update(sha256=hashlib.sha256(body).hexdigest()))
        code, out = self.verify(env=NO_SANDBOX)
        self.assertEqual(code, EXIT_NOT_PASSED, out)
        self.assertEqual(self.record(PRICING)["status"], FAILED)
        self.assertIn("not a JSON object", " ".join(self.check(PRICING, "handoff-integrity")["notes"]))
        self.assertEqual(self.statuses(), {LEDGER: UNVERIFIED, PRICING: FAILED, CHECKOUT: BLOCKED,
                                           RECEIPTS: BLOCKED, ORDERS: UNVERIFIED})

    def test_capability_handed_off_under_another_unit_id_fails(self) -> None:
        self.rebind_package(lambda item: item.update(unit_id="price-grid"))
        self.verify(env=NO_SANDBOX)
        self.assertEqual(self.record(PRICING)["status"], FAILED)
        self.assertIn("handed off as unit price-grid", " ".join(self.check(PRICING, "handoff-integrity")["notes"]))

    def test_unreadable_record_is_an_error_that_keeps_its_fix_count(self) -> None:
        self.verify(PRICING, env=NO_SANDBOX)
        path = self.c / "units" / PRICING / "verify.json"
        path.write_bytes(path.read_bytes() + b" ")
        before = path.read_bytes()
        self.new_revision(2)
        code, out = self.verify(env=NO_SANDBOX)
        self.assertEqual(code, EXIT_NOT_PASSED)
        rows = {row["unit_id"]: row for row in out["units"]}
        self.assertEqual((rows[PRICING]["status"], rows[PRICING]["verify_log"]), ("error", None))
        self.assertEqual(path.read_bytes(), before)
        self.assertEqual(rows[LEDGER]["status"], UNVERIFIED)
        report = self.report()
        self.assertEqual(self.outcomes(report)[PRICING], "error")
        self.assertFalse(report["final"])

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

    def test_graph_of_another_capability_list_is_refused(self) -> None:
        graph = json.loads((self.c / "graph.json").read_text(encoding="utf-8"))
        for change in ({"capability_list_sha256": "0" * 64}, {}):
            body = {k: v for k, v in graph.items() if k != "capability_list_sha256"} | change
            bind(self.c, self.c / "graph.json", body)
            r = self.cli("verify", "--task", self.c, env=NO_SANDBOX)
            self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
            self.assertIn("built from another C/capabilities.json", r.stderr)

    def test_graph_changed_after_its_record_is_refused(self) -> None:
        path = self.c / "graph.json"
        path.write_bytes(path.read_bytes() + b" ")
        r = self.cli("verify", "--task", self.c, env=NO_SANDBOX)
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("no trusted C/graph.json", r.stderr)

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
        rows = {row["clean_id"]: row for row in report["capabilities"]}
        self.assertEqual(rows[CHECKOUT]["blocked_by"], [PRICING])
        self.assertEqual(rows[CHECKOUT]["unknowns"], [UNKNOWN_NOTE, HANDOFF_NOTE])
        self.assertFalse(report["final"])
        self.assertEqual(rows[PRICING]["verify_log"], f"units/{PRICING}/verify.json")
        self.assertGreater(sum(rows[PRICING]["copied_text"].values()), 0)
        self.assertTrue(rows[PRICING]["reasons"])
        self.assertIsNone(rows[LATER]["verify_log"])
        markdown = (self.c / "report.md").read_text(encoding="utf-8")
        for unit in DECISIONS:
            self.assertIn(unit, markdown)
        self.assertIn(HANDOFF_NOTE, markdown)
        self.assert_source_blind_report(json.dumps(report) + markdown)

    def test_report_shows_a_failing_scaffold(self) -> None:
        write(self.k / "out" / "lib" / "tariff.js", RATES_JS)
        self.verify(env=NO_SANDBOX)
        report = self.report()
        self.assertNotIn("scaffold", self.outcomes(report))
        [row] = report["scaffold"]
        self.assertEqual((row["capability_id"], row["outcome"], row["verify_log"]),
                         ("scaffold", NEEDS_FIX, "units/scaffold/verify.json"))
        self.assertTrue(row["reasons"])
        self.assertFalse(report["final"])
        self.assertIn("| scaffold | - | - | build | needs-fix |", (self.c / "report.md").read_text(encoding="utf-8"))
        self.assert_source_blind((self.k / "units" / "scaffold" / "fixes.json").read_text(encoding="utf-8"))

    def test_report_shows_a_unit_incident_that_gate2_did_not_verify(self) -> None:
        write(self.c / "units" / LEDGER / "incidents" / "inc-0badf00d.json",
              {"incident_id": "inc-0badf00d", "detected": "2026-12-07T10:00:00+00:00", "artifact": "role writer",
               "checks": ["domain-snapshot"], "action": "escalated-to-user", "notes": "1 write outside the set"})
        report = self.report()
        self.assertEqual(self.outcomes(report)[LEDGER], "incident")
        self.assertEqual(self.outcomes(report)[PRICING], "pending")

    def test_report_shows_a_unit_that_failed_its_reviews(self) -> None:
        from intakelib.recreate import app_report, cmd_status

        units = [{"unit": LEDGER, "state": "failed"}, {"unit": PRICING, "state": "written"}]
        with mock.patch.object(cmd_status, "report", return_value={"units": units}):
            report = app_report.build(self.task)
        self.assertEqual(self.schema_errors(report, "app-report"), [])
        self.assertEqual((self.outcomes(report)[LEDGER], self.outcomes(report)[PRICING]), (FAILED, "pending"))

    def test_report_waits_for_the_task_lock(self) -> None:
        from intakelib.recreate import gate2

        args = [sys.executable, "-I", "-B", str(RECREATE), "report", "--task", str(self.c)]
        with gate2.task_lock(state.load(str(self.c))):
            proc = subprocess.Popen(args, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
            time.sleep(2)
            self.assertIsNone(proc.poll())
            self.assertFalse((self.c / "report.json").exists())
        out, err = proc.communicate(timeout=60)
        self.assertEqual(proc.returncode, 0, out + err)
        self.assertEqual(sorted(p.name for p in self.c.glob(".report*")), [])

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
        self.fail_pricing_out(env=NO_SANDBOX)
        r = self.cli("spawn", "writer", "--task", self.c, env=env)
        self.assertEqual(r.returncode, 0, r.stderr)
        start = json.loads(r.stdout)
        self.verify(PRICING, env=NO_SANDBOX)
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
