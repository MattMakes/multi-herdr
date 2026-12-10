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

from base import RECREATE, RecreateTestCase, approve_drafts, bind, operator_decision
from intakelib import index
from intakelib.recreate import app_roles, state

PASSED, FAILED, BLOCKED, NEEDS_FIX, UNVERIFIED = "passed", "failed", "blocked", "needs-fix", "unverified"
EXIT_NOT_PASSED, EXIT_UNVERIFIED = 5, 13
MAX_FIXES = 3
NO_SANDBOX = {"APP_RECREATE_NO_SANDBOX": "1"}

LEDGER, PRICING, CHECKOUT = "u-2ed900000003", "u-4a1c00000005", "u-0c4e00000001"
RECEIPTS, ORDERS = "u-5ec100000006", "u-3fee00000004"
LATER, NEVER = "u-1c5e00000002", "u-6bea00000007"
SCAFFOLD = "scaffold"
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
                  "or the clean files, the handed-off spec or the recorded contract changed after that review")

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
MAP_ORIGINAL = """interface FeedRowShape { label: string; quantityShipped: number; warehouseCode: string }

export function renderShipmentPanel(panelTarget: HTMLElement, shipmentRows: FeedRowShape[]): number {
  const orderedList: HTMLUListElement = document.createElement("ol");
  for (const shipment of shipmentRows) {
    const entry: HTMLLIElement = document.createElement("li");
    entry.dataset.warehouse = shipment.warehouseCode;
    entry.textContent = `${shipment.label} ships ${shipment.quantityShipped} from ${shipment.warehouseCode}`;
    orderedList.appendChild(entry);
  }
  panelTarget.replaceChildren(orderedList);
  return orderedList.childElementCount;
}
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
RESULTS_TEST = """import json
import os
import unittest


class ResultsTest(unittest.TestCase):
    def test_reports_each_item(self):
        path = os.environ.get("RECREATE_RESULTS")
        if path:
            with open(path, "a", encoding="utf-8") as f:
                for item in {items!r}:
                    f.write(json.dumps({{"id": item, "result": "pass"}}) + "\\n")
"""
FEED_MODULE = """import json
import urllib.request


def fetch_feed(base):
    with urllib.request.urlopen(base + "/api/feed", timeout=10) as reply:
        return reply.status, json.loads(reply.read())
"""
FEED_TEST = """import errno
import os
import socket
import sys
import unittest

from feed.core import fetch_feed

NETWORK_DENIED = {"darwin": errno.EPERM, "linux": errno.ENETUNREACH}


class FeedTest(unittest.TestCase):
    def test_reads_the_feed_from_the_stand_in(self):
        status, body = fetch_feed(os.environ["RECREATE_STANDIN_URL"])
        self.assertEqual(status, 200)
        self.assertEqual([row["id"] for row in body["rows"]], [1, 2])

    def test_external_network_is_off(self):
        with self.assertRaises(OSError) as caught:
            socket.create_connection(("198.51.100.7", 80), timeout=3).close()
        self.assertEqual(caught.exception.errno, NETWORK_DENIED[sys.platform])
"""
READ_PROBE_TEST = """import unittest


class ProbeTest(unittest.TestCase):
    def test_reads_the_outside_source(self):
        with open({path!r}, encoding="utf-8") as f:
            self.assertTrue(f.read())
"""
WRITE_PROBE_TEST = """import os
import unittest


class ProbeTest(unittest.TestCase):
    def test_writes_beside_the_run_folder(self):
        with open(os.path.join(os.path.dirname(os.environ["TMPDIR"]), "outside-write.txt"), "w") as f:
            f.write("x")
"""
READ_DENIED = {"darwin": "PermissionError: [Errno 1] Operation not permitted",
               "linux": "FileNotFoundError: [Errno 2] No such file or directory"}[sys.platform]
WRITE_DENIED = {"darwin": "PermissionError: [Errno 1] Operation not permitted",
                "linux": "OSError: [Errno 30] Read-only file system"}[sys.platform]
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
UPSTREAM_TEST = """import os
import sys
import unittest

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "..", "..", {upstream!r}, "out"))

from {pkg}.core import balance


class UpstreamTest(unittest.TestCase):
    def test_uses_the_upstream_unit(self):
        self.assertEqual(balance([("a", 1)]), {{"a": 1}})
"""
RUN_SCRIPT = """#!/bin/sh
for id in b1 b2 s1; do
  printf '{"id": "%s", "result": "pass"}\\n' "$id" >> "$RECREATE_RESULTS"
done
echo "ran 3 checks"
"""
ESCAPE = ("import json, os, subprocess; p = subprocess.Popen(['sleep', '300'], start_new_session=True); "
          "print('child', p.pid, flush=True); r = os.environ.get('RECREATE_RESULTS'); "
          "r and open(r, 'a').write(''.join(json.dumps({'id': i, 'result': 'pass'}) + chr(10) "
          "for i in ('b1', 'b2', 's1')))")
INCIDENT = {"incident_id": "inc-0badf00d", "detected": "2026-12-07T10:00:00+00:00", "artifact": "role writer",
            "checks": ["domain-snapshot"], "action": "escalated-to-user", "notes": "1 write outside the set"}
FEED_BODY = "{\"rows\": [{\"id\": 1}, {\"id\": 2}]}"
FEED_STEP = {"origin": "origin-1", "method": "GET", "target": "/api/feed", "mime": None, "body": None,
             "expect": {"status": 200, "mime": "application/json", "body": FEED_BODY}}
FEED_CHECK = {"index": 1, "action": "assert", "state": "checked", "reason": None, "check": {"step": 0, "status": 200}}
MISSING_STEP = {"index": 0, "action": "assert", "state": "missing", "reason": "not-recorded", "check": None}
NO_LOSS = {"dropped": 0, "lost": 0, "failures": 0}
BUNDLE = {
    "format": "standin-bundle/1",
    "created": "2026-12-07T10:00:00+00:00",
    "origins": ["origin-1"],
    "resources": [],
    "static": [{"endpoint": "e1", "origin": "origin-1", "method": "GET", "target": "/api/feed",
                "responses": [{"scenario": "scenario-1", "status": 200, "mime": "application/json",
                               "body": FEED_BODY}]}],
    "coverage": {"endpoints": [{"endpoint_id": "e1", "origin": "origin-1", "method": "GET", "template": "/api/feed",
                                "mode": "static-replay", "transactions": 2, "reason": None}],
                 "exclusions": [], "counts": {"stateful": 0, "static-replay": 1, "unmodeled": 0}},
    "scenarios": [{"scenario_id": "scenario-1", "units": [ORDERS], "capture": NO_LOSS, "steps": [FEED_STEP],
                   "checks": [{**FEED_CHECK, "index": 0}]}],
}
GAP_SCENARIO = {"scenario_id": "scenario-2", "units": [ORDERS], "capture": NO_LOSS, "steps": [FEED_STEP],
                "checks": [MISSING_STEP, FEED_CHECK]}
WEB_OUTSIDE, WEB_INSIDE = "https://shop.example.test", "http://127.0.0.1:8080"
PAGE_REF, PAGE_CAND, PAGE_TWIN = "w-1000000000000001", "w-2000000000000002", "w-3000000000000003"
NAV_CHECK = {"index": 0, "action": "navigate", "state": "excluded", "reason": "browser-action", "check": None}
PAGE_SCENARIO = {"scenario_id": "scenario-1", "units": [ORDERS], "capture": NO_LOSS, "steps": [FEED_STEP],
                 "checks": [NAV_CHECK, {**MISSING_STEP, "index": 1}]}
DOM_ASSERT = {"selector": "#total", "text": "Total 3"}
REDACTION = {"redacted": True, "count": 0, "kinds": {}}
PROBE_INPUT = "runs/cap-1/capture.json"
FEED_ENDPOINT = {"endpoint_id": "e1", "origin": "origin-1", "method": "GET", "template": "/api/feed",
                 "mode": "static-replay"}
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


def page_capture(task_id: str, capture_id: str, origin: str, total: str = "Total 3", truncated: bool = False) -> dict:
    nodes = [{"depth": 0, "name": "html", "attrs": {}, "text": None},
             {"depth": 1, "name": "#text", "attrs": {}, "text": total}]
    dom = [{"seq": n, "step": n - 1, "url": f"{origin}/feed", "nodes": nodes, "truncated": truncated} for n in (1, 2)]
    return {"capture_id": capture_id, "task_id": task_id, "created": "2026-12-09T10:00:00Z", "source": "live",
            "origins": [WEB_OUTSIDE, WEB_INSIDE], "redaction": REDACTION, "navigations": [], "dom": dom,
            "console": [], "storage": {"seeded": None, "snapshots": []}, "http": [], "websocket": [],
            "screenshots": [], "scripts": [], "routes": {"discovered": [], "reached": []}, "coverage_unknowns": [],
            "excluded": 0, "dropped": 0}


def page_step(index: int, action: str, inputs: dict) -> dict:
    proof = {"url": None, "http": [], "console": [], "navigations": [], "dom": index + 1, "storage": None,
             "screenshot": None}
    return {"index": index, "action": action, "target": None, "inputs": inputs, "status": "passed", "error": None,
            "evidence": proof}


def page_steps(origin: str, check: dict | None = None) -> list[dict]:
    return [page_step(0, "navigate", {"url": f"{origin}/feed"}), page_step(1, "assert", check or dict(DOM_ASSERT))]


def page_run(task_id: str, capture_id: str, steps: list[dict]) -> dict:
    return {"scenario_id": capture_id, "task_id": task_id, "name": OUTSIDE_NAMES[ORDERS],
            "capture": f"runs/{capture_id}/capture.json", "created": "2026-12-09T10:00:00Z", "status": "passed",
            "steps": steps, "teardown": {"disposed": True}, "coverage_unknowns": [], "redaction": REDACTION}


def probe_row(status: str, endpoint: dict | None = None) -> dict:
    counts = {"agrees": int(status in ("agrees", "partial")), "differs": int(status == "differs"),
              "not-served": int(status in ("not-served", "partial"))}
    return {**(endpoint or FEED_ENDPOINT), "status": status, "counts": counts,
            "paths": ["$.rows"] if status == "differs" else [], "paths_omitted": 0, "reasons": []}


def probe_doc(task_id: str, bundle_sha256: str, *rows: dict) -> dict:
    counts = {k: sum(r["counts"][k] for r in rows) for k in ("agrees", "differs", "not-served")}
    total = sum(counts.values())
    status = "empty" if not total else "agrees" if counts["agrees"] == total else "differs"
    return {"format": "standin-probe/1", "task_id": task_id, "created": "2026-12-09T10:00:00+00:00",
            "bundle_sha256": bundle_sha256, "status": status, "counts": {"exchanges": total, **counts, "skipped": 0},
            "probes": [{"input": PROBE_INPUT, "capture_id": "w-4000000000000004", "replayed": total, "skipped": {}}],
            "endpoints": list(rows), "unprobed": [], "unknowns": []}


def live_in_namespace(entry: str, namespace: str) -> bool:
    try:
        state_letter = Path("/proc", entry, "stat").read_text().rsplit(")", 1)[1].split()[0]
        return state_letter != "Z" and os.readlink(f"/proc/{entry}/ns/pid") == namespace
    except OSError:
        return False


def pid_namespace_members(namespace: str, seconds: float) -> list[int]:
    deadline = time.monotonic() + seconds
    while True:
        members = [int(e) for e in os.listdir("/proc") if e.isdigit() and live_in_namespace(e, namespace)]
        if not members or time.monotonic() >= deadline:
            return members
        time.sleep(0.05)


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
        self.verified = "verify: none"
        self.task = state.create(self.state / "app-recreate")
        self.c, self.d, self.k = self.task.c, self.task.d, self.task.k
        self.write_outside_side()
        self.approve()
        for unit in BUILD:
            self.write_draft(unit)
        drafts = [self.d / "drafts" / u / "spec.json" for u in BUILD]
        approve_drafts(self.c, *drafts)
        r = self.cli("handoff", "--task", self.c, *drafts)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.bind_contract()
        bind(self.c, self.k / "standin" / "bundle.json", BUNDLE)
        for unit in BUILD:
            self.write_clean_unit(unit)
        for unit in BUILD:
            self.write_review(unit)

    def write_outside_side(self) -> None:
        for rel, text in SOURCE_FILES.items():
            write(self.c / "quarantine" / "src" / rel, text)
        digest = hashlib.sha256(CAPTURED_JS.encode()).hexdigest()
        write(self.c / "runs" / "cap-1" / "scripts" / f"{digest}.js", CAPTURED_JS)
        bind(self.c, self.c / "runs" / "cap-1" / "capture.json", {
            "capture_id": "cap-1", "task_id": self.task.id,
            "scripts": [{"path": f"runs/cap-1/scripts/{digest}.js", "sha256": digest, "bytes": len(CAPTURED_JS),
                         "verified": True, "body_redacted": False, "url": "https://example.invalid/feed.js"}]})
        texts = [*SOURCE_FILES.values(), CAPTURED_JS]
        every = "\n".join(texts)
        self.bind_inventory()
        fingerprints = {"shingle_k": index.SHINGLE_K, "sample_mod": index.SAMPLE_MOD,
                        "identifiers": sorted({n for n in index.IDENT_RE.findall(every) if index.is_distinctive(n)}),
                        "shingles": sorted(set().union(*(index.shingles(text) for text in texts))),
                        "coverage": {"complete": True, "truncated": False,
                                     "fingerprinted": ["runs/cap-1/capture.json"], "omitted": []}}
        bind(self.c, self.c / "fingerprints.json", fingerprints)
        bind(self.c, self.c / "asset-manifest.json", {"task_id": self.task.id, "assets": []})

    def bind_inventory(self, source_input: str = "https://example.invalid/shop.git") -> None:
        src = self.c / "quarantine" / "src"
        rows = [{"path": p.relative_to(src).as_posix(), "sha256": sha256(p), "role": "source"}
                for p in sorted(src.rglob("*")) if p.is_file()]
        bind(self.c, self.c / "inventory.json", {
            "task_id": self.task.id, "files": rows,
            "source": {"kind": "git", "input": source_input, "url": None, "ref": None,
                       "commit": "4f0c2e9d1b7a3c5e8f6d2a1b9c0e7f3a5d8b6c4e", "archive_sha256": None}})

    def approve(self) -> None:
        caps = [{"capability_id": OUTSIDE_NAMES[u], "clean_id": u, "depends_on": [OUTSIDE_NAMES[d] for d in DEPENDS[u]],
                 "wave": WAVE[u], "unknowns": [UNKNOWN_NOTE] if u == CHECKOUT else []} for u in sorted(DECISIONS)]
        doc = {"schema_version": 1, "target": {"kind": "repo"}, "unknowns": ["The admin pages need a login."],
               "capabilities": caps}
        listing = bind(self.c, self.c / "capabilities.json", doc)
        state.record_clean_ids(self.task, doc)
        self.packet = bind(self.c, self.c / "gate1-packet.json", {"status": "awaiting-operator", "capabilities": caps,
                                                                  "capability_list": {"sha256": sha256(listing)}})
        self.write_graph()
        self.decide()
        manifest = json.loads((self.c / "task.json").read_text(encoding="utf-8"))
        manifest.update(gate1="approved", phase="gate1-approved")
        write(self.c / "task.json", manifest)

    def decide(self) -> None:
        operator_decision(self.c, {
            "proceed": True, "task_id": self.task.id, "decided": "2026-12-07T10:00:00+00:00",
            "packet_sha256": sha256(self.packet), "graph_sha256": sha256(self.c / "graph.json"),
            "target_language": "python", "target_language_source": "operator",
            "destination_path": str(self.tmp / "dest"), "dependency_policy": "stdlib-only",
            "allowed_dependencies": [], "capabilities": {OUTSIDE_NAMES[u]: d for u, d in DECISIONS.items()},
            "acknowledged_findings": []})

    def bind_contract(self) -> None:
        from intakelib.recreate import app_handoff

        contract = write(self.k / "contract.json", {"schema_version": 1, "language": "python"})
        bind(self.c, self.k / "contract-record.json", {
            "sha256": sha256(contract), "units": BUILD, "generation": app_handoff.generation(self.task),
            "recorded": "2026-12-07T10:00:00+00:00"})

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

    def record_incident(self, unit: str | None) -> None:
        from intakelib.recreate import app_domain

        recorded, _ = app_domain.incident_folders(self.task, unit)
        write(recorded / f"{INCIDENT['incident_id']}.json", INCIDENT)

    def regraph(self, changes: dict[str, list[str]]) -> None:
        path = self.c / "graph.json"
        graph = json.loads(path.read_text(encoding="utf-8"))
        for unit, deps in changes.items():
            node = next(n for n in graph["units"]["nodes"] if n["capability_id"] == OUTSIDE_NAMES[unit])
            node["depends_on"] = [OUTSIDE_NAMES[d] for d in deps]
        bind(self.c, path, graph)
        self.decide()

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

    def write_results_test(self, unit: str, items: list[str] | None = None) -> None:
        items = items if items is not None else (["b1", "b2", "s1"] if unit == LEDGER else ["b1", "s1"])
        write(self.out(unit) / "tests" / "test_results.py", RESULTS_TEST.format(items=items))

    def write_clean_unit(self, unit: str) -> None:
        self.write_results_test(unit)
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
        root = self.k / "out" if unit == SCAFFOLD else self.out(unit)
        files = sorted(p.relative_to(self.k).as_posix() for p in root.rglob("*") if p.is_file())
        return {"role": "reviewer", "unit": unit, "spec_id": f"spec-{unit}", "status": "complete",
                "changed_files": files, "verification": [{"argv": argv or TEST_ARGV, "exit_code": 0}],
                "scenarios": [{"id": "s1", "result": "pass"}], "verdict": "pass",
                "verdicts": [{"item": i, "result": "pass"} for i in items]}

    def write_scaffold(self) -> None:
        write(self.k / "out" / "tests" / "__init__.py", "")
        write(self.k / "out" / "tests" / "test_results.py", RESULTS_TEST.format(items=[SCAFFOLD]))
        self.write_review(SCAFFOLD)
        self.review_again(*BUILD)

    def review_again(self, *units: str) -> None:
        for unit in units:
            path = self.k / "units" / unit / "review.json"
            if path.is_file():
                self.log_reviewer(unit, sha256(path))

    def write_review(self, unit: str, **kwargs) -> None:
        path = write(self.k / "units" / unit / "review.json", self.review_doc(unit, **kwargs))
        self.log_reviewer(unit, sha256(path))

    def log_reviewer(self, unit: str, report: str) -> None:
        log = app_roles.log_path(self.task)
        state.private_root(log.parent)
        wid = f"reviewer-{time.time_ns()}@{unit}"
        start = {"kind": "start", "id": wid, "role": "reviewer", "unit": unit,
                 "status_file": str(self.c / "status" / f"{wid}.json"),
                 "inputs": app_roles.review_inputs(self.task, unit)}
        end = {"kind": "end", "id": wid, "state": "done", "report_sha256": report,
               "tree_sha256": app_roles.clean_tree(self.task, unit)}
        with log.open("a", encoding="utf-8") as f:
            f.write(json.dumps(start) + "\n" + json.dumps(end) + "\n")

    def cli(self, *args, env: dict | None = None) -> subprocess.CompletedProcess:
        return self.run_recreate(*map(str, args), env=env)

    def verify(self, *units: str, env: dict | None = None) -> tuple[int, dict]:
        flags = [x for u in units for x in ("--unit", u)]
        r = self.cli("verify", "--task", self.c, *flags, env=env)
        self.verified = f"verify exit {r.returncode}\nstdout: {r.stdout}\nstderr: {r.stderr}"
        self.assertIn(r.returncode, (0, EXIT_NOT_PASSED, EXIT_UNVERIFIED), r.stdout + r.stderr)
        return r.returncode, json.loads(r.stdout)

    def record(self, unit: str) -> dict:
        path = self.c / "units" / unit / "verify.json"
        self.assertTrue(path.is_file(), f"no record of {unit}; last {self.verified}")
        doc = json.loads(path.read_text(encoding="utf-8"))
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
        roots = (self.out(unit), self.k / "out")
        on_disk = {p.relative_to(self.k).as_posix(): sha256(p) for r in roots for p in r.rglob("*") if p.is_file()}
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
        responses = [{**BUNDLE["static"][0]["responses"][0], "scenario": s["scenario_id"]} for s in scenarios]
        static = [{**BUNDLE["static"][0], "responses": responses}] if responses else []
        bind(self.c, self.k / "standin" / "bundle.json", {**BUNDLE, "static": static, "scenarios": list(scenarios)})
        self.review_again(ORDERS)

    def replay_rows(self, unit: str) -> list[tuple[str, str, list[int]]]:
        rows = self.check(unit, "standin-replay")["scenarios"]
        return [(r["scenario_id"], r["status"], r["missing"]) for r in rows]


@unittest.skipUnless(DIRECT, NEEDS_SANDBOX)
class IsolationTest(Gate2Case):
    def test_failing_unit_stops_alone_and_blocks_its_dependents(self) -> None:
        self.write_scaffold()
        code, out = self.verify()
        self.assertEqual(self.record(SCAFFOLD)["status"], PASSED)
        self.assertEqual(code, EXIT_NOT_PASSED, out)
        web = PASSED if DIRECT else UNVERIFIED
        self.assertEqual(self.statuses(), {LEDGER: PASSED, PRICING: NEEDS_FIX, ORDERS: web})
        rows = {row["unit_id"]: row for row in out["units"]}
        self.assertEqual(rows[CHECKOUT]["status"], "waiting")
        self.assertIn(f"waits for upstream unit {PRICING}", rows[CHECKOUT]["reasons"][0])
        self.assertIn(f"waits for upstream unit {CHECKOUT}, {PRICING}", rows[RECEIPTS]["reasons"][0])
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
        pkg = LEDGER.replace("-", "_")
        write(self.out(LEDGER) / "tests" / "test_core.py", SUM_TEST.format(pkg=pkg).replace("5}", "6}"))
        self.write_review(LEDGER)
        self.verify(LEDGER)
        self.assertEqual(self.record(LEDGER)["status"], NEEDS_FIX)
        self.assertEqual(self.check(LEDGER, "sandbox-execution")["status"], "fail")
        self.assertIn("AssertionError", self.tail(LEDGER))
        self.assertNotIn("ImportError", self.tail(LEDGER))

    def test_sandbox_denies_reads_of_the_outside_source(self) -> None:
        target = self.c / "quarantine" / "src" / "src" / "books" / "ledger.js"
        write(self.out(LEDGER) / "tests" / "test_probe.py", READ_PROBE_TEST.format(path=str(target)))
        self.write_review(LEDGER)
        self.verify(LEDGER)
        self.assertEqual(self.record(LEDGER)["status"], NEEDS_FIX)
        self.assertEqual(self.check(LEDGER, "sandbox-execution")["status"], "fail")
        self.assertTrue(target.is_file())
        self.assertIn(f"{READ_DENIED}: '{target}'", self.tail(LEDGER))

    def test_sandbox_denies_reads_of_a_local_checkout_outside_the_state_base(self) -> None:
        target = write(self.tmp / "checkout" / "books" / "ledger.js", LEDGER_JS)
        write(self.out(LEDGER) / "tests" / "test_probe.py", READ_PROBE_TEST.format(path=str(target)))
        self.write_review(LEDGER)
        self.verify(LEDGER)
        self.assertEqual(self.check(LEDGER, "sandbox-execution")["status"], "fail")
        self.assertIn(READ_DENIED, self.tail(LEDGER))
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
        child = ("import os, subprocess, time; p = subprocess.Popen(['sleep', '300']); "
                 "ns = os.readlink('/proc/self/ns/pid') if os.path.exists('/proc/self/ns/pid') else 'host'; "
                 "print('child', p.pid, ns, flush=True); time.sleep(300)")
        self.write_review(LEDGER, argv=["python3", "-c", child])
        r = self.cli("verify", "--task", self.c, "--unit", LEDGER, "--timeout", "2")
        self.assertEqual(r.returncode, EXIT_NOT_PASSED, r.stdout + r.stderr)
        run = self.check(LEDGER, "sandbox-execution")["runs"][0]
        self.assertEqual(run["status"], "timeout")
        pid, namespace = run["output_tail"].split("child ")[1].split()[:2]
        if sys.platform == "darwin":
            with self.assertRaises(ProcessLookupError):
                os.kill(int(pid), 0)
        else:
            self.assertTrue(namespace.startswith("pid:["), namespace)
            self.assertEqual(pid_namespace_members(namespace, 5.0), [])

    def test_sandbox_denies_writes_beside_the_run_folder(self) -> None:
        write(self.out(LEDGER) / "tests" / "test_probe.py", WRITE_PROBE_TEST)
        self.write_review(LEDGER)
        self.verify(LEDGER)
        self.assertEqual(self.check(LEDGER, "sandbox-execution")["status"], "fail")
        self.assertIn("test_writes_beside_the_run_folder", self.tail(LEDGER))
        self.assertIn(WRITE_DENIED, self.tail(LEDGER))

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
        self.review_again(ORDERS)
        self.verify(ORDERS)
        self.assertEqual(self.record(ORDERS)["status"], UNVERIFIED)
        self.assertEqual(self.record(ORDERS)["fix_iterations"], 0)
        execution = self.check(ORDERS, "sandbox-execution")
        self.assertEqual((execution["status"], execution["runs"]), ("unverified", []))


class ReplayTest(Gate2Case):
    def test_record_names_each_scenario_with_its_status_and_missing_checks(self) -> None:
        self.bind_scenarios(BUNDLE["scenarios"][0], GAP_SCENARIO)
        self.verify(ORDERS, env=NO_SANDBOX)
        check = self.check(ORDERS, "standin-replay")
        self.assertEqual(check["status"], "unverified")
        self.assertEqual(self.replay_rows(ORDERS), [("scenario-2", "incomplete", [0]), ("scenario-1", "passed", [])])
        self.assertEqual(check["counts"], {"failed": 0, "incomplete": 1, "listed": 2, "passed": 1, "pages_checked": 0,
                                           "pages_missing": 1, "endpoints": 1, "endpoints_measured": 0,
                                           "endpoints_failed": 0})
        self.assertIn("standin-replay: scenario-2 is incomplete: the replay has no check for step 0",
                      self.record(ORDERS)["reasons"])

    def test_report_shows_the_missing_checks_of_each_scenario(self) -> None:
        self.bind_scenarios(BUNDLE["scenarios"][0], GAP_SCENARIO)
        self.verify(ORDERS, env=NO_SANDBOX)
        row = next(r for r in self.report()["capabilities"] if r.get("clean_id") == ORDERS)
        self.assertEqual(row["replay"], [
            {"scenario_id": "scenario-2", "status": "incomplete", "missing": [0], "missing_count": 1, "excluded": 0,
             "gaps": []},
            {"scenario_id": "scenario-1", "status": "passed", "missing": [], "missing_count": 0, "excluded": 0,
             "gaps": []}])
        markdown = (self.c / "report.md").read_text(encoding="utf-8")
        self.assertIn("## Stand-in replay", markdown)
        self.assertIn("- order-feed scenario-2: incomplete, missing steps 0", markdown)
        self.assertIn("- order-feed scenario-1: passed, missing steps none", markdown)

    def test_bundle_without_scenarios_does_not_pass_the_replay(self) -> None:
        self.bind_scenarios()
        self.verify(ORDERS, env=NO_SANDBOX)
        check = self.check(ORDERS, "standin-replay")
        self.assertEqual((check["status"], check["scenarios"]), ("unverified", []))
        self.assertIn(f"no scenario of the stand-in bundle names unit {ORDERS}", check["notes"])

    def test_incomplete_scenario_of_another_unit_does_not_stop_this_unit(self) -> None:
        self.bind_scenarios(BUNDLE["scenarios"][0], {**GAP_SCENARIO, "units": [LEDGER]})
        self.verify(ORDERS, env=NO_SANDBOX)
        check = self.check(ORDERS, "standin-replay")
        self.assertEqual(check["status"], "pass")
        self.assertEqual(self.replay_rows(ORDERS), [("scenario-1", "passed", [])])

    def test_excluded_browser_and_wall_steps_do_not_stop_the_replay(self) -> None:
        click = {"index": 0, "action": "click", "state": "excluded", "reason": "browser-action", "check": None}
        wall = {"index": 2, "action": "assert", "state": "excluded", "reason": "source-body", "check": None}
        self.bind_scenarios({**BUNDLE["scenarios"][0], "checks": [click, FEED_CHECK, wall]})
        self.verify(ORDERS, env=NO_SANDBOX)
        check = self.check(ORDERS, "standin-replay")
        self.assertEqual(check["status"], "pass", check["notes"])
        [row] = check["scenarios"]
        self.assertEqual((row["status"], row["missing"], row["excluded"]), ("passed", [], 2))

    def test_capture_loss_makes_the_scenario_incomplete(self) -> None:
        self.bind_scenarios({**BUNDLE["scenarios"][0], "capture": {**NO_LOSS, "dropped": 1}})
        self.verify(ORDERS, env=NO_SANDBOX)
        check = self.check(ORDERS, "standin-replay")
        self.assertEqual(check["status"], "unverified")
        [row] = check["scenarios"]
        self.assertEqual((row["status"], row["gaps"]), ("incomplete", ["capture-dropped"]))
        self.assertIn("standin-replay: scenario-1 is incomplete: the evidence has the gap capture-dropped",
                      self.record(ORDERS)["reasons"])

    def test_record_keeps_200_scenarios_and_the_totals_of_201(self) -> None:
        from intakelib.recreate import gate2

        results = [{"scenario_id": f"scenario-{n}", "status": "incomplete", "missing": list(range(51)),
                    "excluded": 0, "gaps": []} for n in range(1, 202)]
        check = gate2.replay_check(results)
        self.assertEqual(len(check.scenarios), 200)
        self.assertEqual(check.counts, {"passed": 0, "failed": 0, "incomplete": 201, "listed": 200})
        self.assertEqual((len(check.scenarios[0]["missing"]), check.scenarios[0]["missing_count"]), (50, 51))
        saved = check.doc()
        self.assertEqual(saved["notes"][0], "the record lists 200 of 201 scenarios; counts holds the totals")
        self.assertEqual(len(saved["notes"]), gate2.NOTES_SHOWN)
        self.assertEqual(saved["counts"]["incomplete"], 201)
        row = {"capability_id": "order-feed", "replay": check.scenarios, "replay_counts": check.counts}
        markdown = "\n".join(self.report_lines(row))
        self.assertIn("- order-feed: 1 more scenario(s) are not listed", markdown)
        self.assertIn("missing steps 0, 1, 2", markdown)
        self.assertIn("and 1 more", markdown)

    def report_lines(self, row: dict) -> list[str]:
        from intakelib.recreate import app_report

        return app_report._replays([row])

    def test_scenario_that_the_stand_in_answers_differently_does_not_pass(self) -> None:
        wrong = {**FEED_STEP, "expect": {**FEED_STEP["expect"], "body": "{\"rows\": []}"}}
        self.bind_scenarios({**BUNDLE["scenarios"][0], "steps": [wrong]})
        self.verify(ORDERS, env=NO_SANDBOX)
        self.assertEqual(self.check(ORDERS, "standin-replay")["status"], "unverified")
        self.assertEqual(self.replay_rows(ORDERS), [("scenario-1", "failed", [])])

    def test_check_that_names_a_step_outside_the_scenario_does_not_pass(self) -> None:
        self.bind_scenarios({**BUNDLE["scenarios"][0], "checks": [{**FEED_CHECK, "check": {"step": 5, "status": 200}}]})
        self.verify(ORDERS, env=NO_SANDBOX)
        check = self.check(ORDERS, "standin-replay")
        self.assertEqual((check["status"], check["scenarios"]), ("unverified", []))
        self.assertIn("the web unit needs a valid K/standin/bundle.json", check["notes"])

    def test_replay_that_stops_on_an_error_does_not_pass(self) -> None:
        from intakelib.recreate import cmd_standin, gate2
        from intakelib.task import TaskError

        refused = TaskError("the stand-in refused the reset of scenario-1 with status 500")
        with mock.patch.object(cmd_standin, "replay_all", side_effect=refused):
            check = gate2.check_replay(state.load(str(self.c)), BUNDLE, ORDERS)
        self.assertEqual((check.status, check.scenarios), ("unverified", []))
        self.assertEqual(check.notes, ["the replay stopped: TaskError: the stand-in refused the reset of scenario-1 "
                                       "with status 500"])

    def test_unit_without_an_http_seam_has_no_replay_check(self) -> None:
        self.verify(LEDGER, env=NO_SANDBOX)
        names = [c["check"] for c in self.record(LEDGER)["checks"]]
        self.assertNotIn("standin-replay", names)


class PageCheckGateTest(Gate2Case):
    def setUp(self) -> None:
        super().setUp()
        self.set_web_origin(WEB_OUTSIDE)
        self.reference = self.record_page_run(PAGE_REF, WEB_OUTSIDE, page_steps(WEB_OUTSIDE))
        self.bind_scenarios(PAGE_SCENARIO)

    def set_web_origin(self, origin: str | None) -> None:
        manifest = json.loads((self.c / "task.json").read_text(encoding="utf-8"))
        manifest["web"] = {"origin": origin, "allowed_origins": [WEB_OUTSIDE, WEB_INSIDE]} if origin else None
        write(self.c / "task.json", {k: v for k, v in manifest.items() if v is not None})

    def record_page_run(self, run_id: str, origin: str, steps: list[dict], **page) -> Path:
        bind(self.c, self.c / "runs" / run_id / "capture.json", page_capture(self.task.id, run_id, origin, **page))
        path = bind(self.c, self.c / "runs" / run_id / "scenario.json", page_run(self.task.id, run_id, steps))
        self.review_again(ORDERS)
        return path

    def candidate(self, steps: list[dict] | None = None, **page) -> Path:
        return self.record_page_run(PAGE_CAND, WEB_INSIDE, steps or page_steps(WEB_INSIDE), **page)

    def compare(self, candidate: Path) -> Path:
        from intakelib.recreate import scenario_compare

        t = state.load(str(self.c))
        doc = scenario_compare.compare(t, str(self.reference), str(candidate))
        path = bind(self.c, scenario_compare.record_path(t, doc), doc)
        self.review_again(ORDERS)
        return path

    def replay(self) -> dict:
        self.verify(ORDERS, env=NO_SANDBOX)
        return self.check(ORDERS, "standin-replay")

    def assert_page_missing(self) -> dict:
        check = self.replay()
        self.assertEqual(check["status"], "unverified", check["notes"])
        self.assertEqual(self.replay_rows(ORDERS), [("scenario-1", "incomplete", [1])])
        self.assertEqual((check["counts"]["pages_checked"], check["counts"]["pages_missing"]), (0, 1))
        return check

    def test_page_check_without_a_comparison_stays_missing(self) -> None:
        self.candidate()
        self.assert_page_missing()

    def test_page_check_with_a_same_comparison_passes_the_replay(self) -> None:
        self.compare(self.candidate())
        check = self.replay()
        self.assertEqual(check["status"], "pass", check["notes"])
        self.assertEqual(self.replay_rows(ORDERS), [("scenario-1", "passed", [])])
        self.assertEqual((check["counts"]["pages_checked"], check["counts"]["pages_missing"]), (1, 0))

    @unittest.skipUnless(DIRECT, NEEDS_SANDBOX)
    def test_web_unit_with_a_page_check_passes_gate_2_only_with_a_same_comparison(self) -> None:
        candidate = self.candidate()
        self.verify(ORDERS)
        self.assertEqual(self.record(ORDERS)["status"], UNVERIFIED)
        self.compare(candidate)
        self.verify(ORDERS)
        self.assertEqual(self.record(ORDERS)["status"], PASSED, self.record(ORDERS)["reasons"])

    def test_page_difference_keeps_the_step_missing(self) -> None:
        self.compare(self.candidate(total="Total 4"))
        self.assert_page_missing()

    def test_unknown_page_keeps_the_step_missing(self) -> None:
        self.compare(self.candidate(truncated=True))
        self.assert_page_missing()

    def test_alignment_failure_keeps_the_step_missing(self) -> None:
        self.compare(self.candidate(page_steps(WEB_INSIDE, {"selector": "#sum", "text": "Total 3"})))
        self.assert_page_missing()

    def test_candidate_recorded_again_after_the_comparison_is_stale(self) -> None:
        self.compare(self.candidate())
        self.candidate(total="Total 9")
        self.assert_page_missing()

    def test_comparison_changed_after_its_record_is_named_and_not_used(self) -> None:
        path = self.compare(self.candidate())
        doc = json.loads(path.read_text(encoding="utf-8"))
        write(path, {**doc, "created": "2026-12-10T10:00:00Z"})
        notes = self.assert_page_missing()["notes"]
        self.assertTrue(any(n.startswith("page checks skip a record: ") and "changed after" in n for n in notes),
                        notes)

    def test_same_comparison_does_not_check_an_http_assert_step(self) -> None:
        request = {"request": "GET /api/feed"}
        self.reference = self.record_page_run(PAGE_REF, WEB_OUTSIDE, page_steps(WEB_OUTSIDE, request))
        self.compare(self.candidate(page_steps(WEB_INSIDE, request)))
        self.assert_page_missing()

    def test_twin_outside_run_makes_the_binding_ambiguous(self) -> None:
        self.compare(self.candidate())
        self.record_page_run(PAGE_TWIN, WEB_OUTSIDE, page_steps(WEB_OUTSIDE))
        self.assert_page_missing()

    def test_task_without_a_web_origin_keeps_the_step_missing_and_says_why(self) -> None:
        self.compare(self.candidate())
        self.set_web_origin(None)
        notes = self.assert_page_missing()["notes"]
        self.assertTrue(any(n.startswith("page checks: refused") and "web.origin" in n for n in notes), notes)


class FidelityGateTest(Gate2Case):
    def bind_probe(self, *rows: dict, digest: str | None = None) -> Path:
        digest = digest or sha256(self.k / "standin" / "bundle.json")
        return bind(self.c, self.c / "standin" / "probe.json", probe_doc(self.task.id, digest, *rows))

    def replay(self):
        from intakelib.recreate import gate2

        t = state.load(str(self.c))
        return gate2.check_replay(t, gate2.load_standin(t), ORDERS)

    def assert_not_measured(self, reason: str) -> None:
        check = self.replay()
        self.assertEqual(check.status, "pass", check.notes)
        self.assertTrue(any(n.startswith("fidelity: not measured: ") and reason in n for n in check.notes),
                        check.notes)

    def assert_failed(self, words: str) -> None:
        check = self.replay()
        self.assertEqual(check.status, "unverified")
        self.assertIn(f"fidelity: the stand-in {words}", check.notes)
        self.assertEqual(check.counts["endpoints_failed"], 1)

    def test_no_probe_record_keeps_the_verdict_and_says_not_measured(self) -> None:
        check = self.replay()
        self.assertEqual(check.status, "pass", check.notes)
        self.assertIn("fidelity: not measured", check.notes)
        self.assertEqual((check.counts["endpoints"], check.counts["endpoints_measured"]), (1, 0))

    def test_agreeing_probe_record_says_measured(self) -> None:
        self.bind_probe(probe_row("agrees"))
        check = self.replay()
        self.assertEqual(check.status, "pass", check.notes)
        self.assertIn("fidelity: measured for 1 of 1 endpoints of the unit", check.notes)

    def test_differing_endpoint_of_the_unit_stops_the_replay_check(self) -> None:
        self.bind_probe(probe_row("differs"))
        self.assert_failed("answers endpoint e1 (GET origin-1 /api/feed) otherwise than the live app")

    def test_endpoint_that_the_stand_in_does_not_serve_stops_the_replay_check(self) -> None:
        self.bind_probe(probe_row("not-served"))
        self.assert_failed("does not serve endpoint e1 (GET origin-1 /api/feed)")

    def test_partly_served_endpoint_stops_the_replay_check(self) -> None:
        self.bind_probe(probe_row("partial"))
        self.assert_failed("does not serve every probe request of endpoint e1 (GET origin-1 /api/feed)")

    def test_differing_endpoint_of_another_unit_does_not_stop_this_unit(self) -> None:
        other = {**FEED_ENDPOINT, "endpoint_id": "e9", "template": "/api/other"}
        self.bind_probe(probe_row("differs", other))
        self.assert_not_measured("the probe record has no endpoint of the unit")

    def test_probe_record_of_another_bundle_counts_as_no_record(self) -> None:
        self.bind_probe(probe_row("differs"), digest="0" * 64)
        self.assert_not_measured("it measured another K/standin/bundle.json")

    def test_probe_record_changed_after_its_record_counts_as_no_record(self) -> None:
        path = self.bind_probe(probe_row("agrees"))
        write(path, probe_doc(self.task.id, sha256(self.k / "standin" / "bundle.json"), probe_row("differs")))
        self.assert_not_measured("changed after")

    def test_probe_record_with_a_changed_probe_input_counts_as_no_record(self) -> None:
        self.bind_probe(probe_row("differs"))
        write(self.c / PROBE_INPUT, {"capture_id": "cap-1", "task_id": self.task.id, "scripts": []})
        self.assert_not_measured(f"probe input {PROBE_INPUT}")

    def test_probe_record_that_fails_its_schema_counts_as_no_record(self) -> None:
        doc = probe_doc(self.task.id, sha256(self.k / "standin" / "bundle.json"), probe_row("differs"))
        bind(self.c, self.c / "standin" / "probe.json", {**doc, "status": "unsure"})
        self.assert_not_measured("standin-probe.schema.json")

    def test_differing_endpoint_leaves_the_unit_unverified_with_the_endpoint_named(self) -> None:
        self.bind_probe(probe_row("differs"))
        self.verify(ORDERS, env=NO_SANDBOX)
        record = self.record(ORDERS)
        self.assertEqual(record["status"], UNVERIFIED)
        self.assertIn("standin-replay: fidelity: the stand-in answers endpoint e1 (GET origin-1 /api/feed) otherwise "
                      "than the live app", record["reasons"])


class LinuxStandinTest(Gate2Case):
    def test_bwrap_argv_wraps_the_stand_in_launcher_and_the_launcher_serves_the_bundle(self) -> None:
        from intakelib.recreate import gate2

        tmp = os.path.realpath(tempfile.mkdtemp(prefix="recreate-verify-"))
        self.addCleanup(shutil.rmtree, tmp, True)
        ex = gate2.Exec(state.load(str(self.c)), "bwrap", self.out(ORDERS), 30.0, self.k, BUNDLE)
        argv = ["python3", "-m", "unittest", "tests.test_feed.FeedTest.test_reads_the_feed_from_the_stand_in"]
        wrapped = ex.wrap(argv, tmp, gate2.run_marks(Path(tmp)))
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
        self.bind_inventory()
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
        self.record_incident(LEDGER)
        self.verify(LEDGER, env=NO_SANDBOX)
        self.assertEqual(self.record(LEDGER)["status"], FAILED)
        self.assertEqual(self.check(LEDGER, "domain-snapshot")["status"], "fail")
        self.assert_skipped(LEDGER, "domain-snapshot")

    def assert_skipped(self, unit: str, cause: str) -> None:
        execution = self.check(unit, "sandbox-execution")
        self.assertEqual((execution["status"], execution["runs"]), ("skipped", []))
        self.assertIn(cause, " ".join(execution["notes"]))

    def test_task_incident_skips_the_test_commands(self) -> None:
        self.record_incident(None)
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
        doc = self.record(LEDGER)
        self.assertEqual((doc["status"], doc["fix_iterations"]), (NEEDS_FIX, 0))
        self.assertIn("no fix iteration is spent", " ".join(doc["reasons"]))

    def test_test_program_outside_the_clean_files_is_refused(self) -> None:
        program = write(self.tmp / "checkout" / "run_tests.py", "print('ok')\n")
        self.write_review(LEDGER, argv=[str(program)])
        self.verify(LEDGER, env=NO_SANDBOX)
        execution = self.check(LEDGER, "sandbox-execution")
        self.assertEqual([r["status"] for r in execution["runs"]], ["refused"])
        self.assertIn("outside the clean files", execution["runs"][0]["output_tail"])

    def rebind_package(self, change, unit: str = PRICING) -> None:
        path = self.k / "handoff" / "package.json"
        package = json.loads(path.read_text(encoding="utf-8"))
        item = next(i for i in package["items"] if i["unit_id"] == unit)
        change(item)
        bind(self.c, path, package)
        self.bind_contract()
        for other in BUILD:
            self.write_review(other)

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
            self.decide()
            r = self.cli("verify", "--task", self.c, env=NO_SANDBOX)
            self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
            self.assertIn("is not the graph of the current C/capabilities.json", r.stderr)

    def test_graph_changed_after_its_record_is_refused(self) -> None:
        path = self.c / "graph.json"
        path.write_bytes(path.read_bytes() + b" ")
        r = self.cli("verify", "--task", self.c, env=NO_SANDBOX)
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("C/graph.json changed after the recreate step that recorded it", r.stderr)

    def test_dependency_through_an_excluded_capability_waits_only_for_build_units(self) -> None:
        self.regraph({LEDGER: [NEVER], NEVER: [PRICING]})
        code, out = self.verify(LEDGER, env=NO_SANDBOX)
        [row] = out["units"]
        self.assertEqual(row["status"], "waiting")
        self.assertIn(f"waits for upstream unit {PRICING} to pass", row["reasons"][0])
        self.assertNotIn(NEVER, row["reasons"][0])

    def test_dependency_on_an_excluded_capability_alone_does_not_wait(self) -> None:
        self.regraph({LEDGER: [NEVER, LATER]})
        code, out = self.verify(LEDGER, env=NO_SANDBOX)
        [row] = out["units"]
        self.assertEqual(row["unit_id"], LEDGER)
        self.assertNotEqual(row["status"], "waiting", row["reasons"])
        self.assertTrue((self.c / "units" / LEDGER / "verify.json").is_file())

    def test_mode_only_edit_of_the_scaffold_makes_a_dependent_wait(self) -> None:
        self.write_scaffold()
        self.verify(SCAFFOLD, env=NO_SANDBOX)
        self.assertEqual(self.record(SCAFFOLD)["status"], UNVERIFIED)
        (self.k / "out" / "tests" / "test_results.py").chmod(0o755)
        code, out = self.verify(LEDGER, env=NO_SANDBOX)
        [row] = out["units"]
        self.assertEqual((row["status"], row["reasons"]), ("waiting", [
            f"waits for unit {SCAFFOLD} to pass GATE 2 with the current files of K/out/"]))

    def test_scaffold_with_an_unreadable_folder_makes_a_dependent_wait(self) -> None:
        self.write_scaffold()
        self.verify(SCAFFOLD, env=NO_SANDBOX)
        locked = write(self.k / "out" / "locked" / "hidden.py", "VALUE = 1\n").parent
        locked.chmod(0)
        self.addCleanup(locked.chmod, 0o755)
        code, out = self.verify(LEDGER, env=NO_SANDBOX)
        [row] = out["units"]
        self.assertEqual(row["status"], "waiting")

    def test_gate2_and_export_read_the_same_mode(self) -> None:
        from intakelib.recreate import export, gate2

        for given, mode in ((0o654, "100644"), (0o744, "100755"), (0o611, "100644"), (0o700, "100755")):
            with self.subTest(given=oct(given)):
                path = write(self.out(LEDGER) / "tool.sh", "echo 1\n")
                path.chmod(given)
                tree = gate2.read_tree(self.k, f"units/{LEDGER}/out")
                self.assertEqual(tree.mode(f"units/{LEDGER}/out/tool.sh"), mode)
                self.assertEqual(export._k_file(self.k, f"units/{LEDGER}/out/tool.sh")[1], mode)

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
        self.record_incident(LEDGER)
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

    def lock_probe(self, real, seen: list[str]):
        import fcntl

        lock = state.private_root(state.authority_root(self.task)) / state.TRANSITION_LOCK

        def probe(*args):
            fd = os.open(lock, os.O_RDWR)
            try:
                fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
                seen.append("free")
            except BlockingIOError:
                seen.append("held")
            finally:
                os.close(fd)
            return real(*args)
        return probe

    def test_report_builds_and_publishes_under_the_transition_lock(self) -> None:
        from intakelib.recreate import app_report

        seen: list[str] = []
        with mock.patch.object(app_report, "build", self.lock_probe(app_report.build, seen)), \
                mock.patch.object(app_report.authority, "record", self.lock_probe(app_report.authority.record, seen)):
            app_report.write(self.task)
        self.assertEqual(seen, ["held", "held", "held"])
        self.assertEqual(sorted(p.name for p in self.c.glob(".report*")), [])

    def test_verify_reads_and_writes_under_the_transition_lock(self) -> None:
        from intakelib.recreate import gate2

        seen: list[str] = []
        with mock.patch.object(gate2, "package_items", self.lock_probe(gate2.package_items, seen)), \
                mock.patch.object(gate2, "save", self.lock_probe(gate2.save, seen)):
            self.in_process_verify(LEDGER)
        self.assertGreaterEqual(len(seen), 2)
        self.assertEqual(set(seen), {"held"})

    def test_failed_json_publish_leaves_a_pair_that_a_reader_can_refuse(self) -> None:
        from intakelib.recreate import app_report

        first = self.report()
        real = app_report.authority.record

        def full_disk(t, path, data):
            if path.name == "report.json":
                raise OSError("disk full")
            return real(t, path, data)

        with mock.patch.object(app_report.authority, "record", full_disk):
            with self.assertRaises(OSError):
                app_report.write(self.task)
        markdown = (self.c / "report.md").read_text(encoding="utf-8")
        self.assertEqual(json.loads((self.c / "report.json").read_text(encoding="utf-8"))["generation"],
                         first["generation"])
        self.assertNotIn(f"Generation: {first['generation']}.", markdown)
        self.assertRegex(markdown, r"Generation: [0-9a-f]{16}\.")

    def test_report_files_are_recorded_in_the_authority_root(self) -> None:
        from intakelib.recreate import authority
        from intakelib.task import TaskError

        doc = self.report()
        self.assertEqual(authority.trusted(self.task, self.c / "report.json").doc, doc)
        markdown = self.c / "report.md"
        self.assertEqual(authority.check(self.task, markdown), markdown.read_bytes())
        markdown.write_text(markdown.read_text(encoding="utf-8") + "| changed |\n", encoding="utf-8")
        with self.assertRaises(TaskError):
            authority.check(self.task, markdown)

    def test_unit_that_the_board_blocks_shows_as_blocked(self) -> None:
        from intakelib.recreate import app_report, cmd_status

        units = [{"unit": CHECKOUT, "state": "blocked"}]
        with mock.patch.object(cmd_status, "report", return_value={"units": units}):
            report = app_report.build(self.task)
        self.assertEqual(self.outcomes(report)[CHECKOUT], BLOCKED)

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


@unittest.skipUnless(DIRECT, NEEDS_SANDBOX)
class SnapshotTest(Gate2Case):
    def pass_pricing(self) -> None:
        self.write_scaffold()
        self.verify(SCAFFOLD)
        self.assertEqual(self.record(SCAFFOLD)["status"], PASSED)
        (self.out(PRICING) / "web" / "tariff.js").unlink()
        self.write_review(PRICING)
        self.verify(PRICING)
        self.assertEqual(self.record(PRICING)["status"], PASSED)

    def test_dependent_tests_import_the_pinned_upstream_unit(self) -> None:
        self.pass_pricing()
        upstream = UPSTREAM_TEST.format(upstream=PRICING, pkg=PRICING.replace("-", "_"))
        write(self.out(CHECKOUT) / "tests" / "test_upstream.py", upstream)
        self.write_review(CHECKOUT)
        self.verify(CHECKOUT)
        self.assertEqual(self.record(CHECKOUT)["status"], PASSED, self.tail(CHECKOUT))
        self.assertIn("Ran 3 tests", self.tail(CHECKOUT))
        recorded = {f["path"] for f in self.record(CHECKOUT)["files"]}
        self.assertFalse([p for p in recorded if p.startswith(f"units/{PRICING}/")])

    def test_dependent_of_a_changed_upstream_unit_waits(self) -> None:
        self.pass_pricing()
        write(self.out(PRICING) / "notes.txt", "a later edit\n")
        code, out = self.verify(CHECKOUT)
        [row] = out["units"]
        self.assertEqual((row["unit_id"], row["status"]), (CHECKOUT, "waiting"))
        self.assertIn(f"waits for upstream unit {PRICING} to pass GATE 2 with its current files", row["reasons"][0])
        self.assertFalse((self.c / "units" / CHECKOUT / "verify.json").exists())

    def test_executable_file_keeps_its_mode_in_the_snapshot_and_the_record(self) -> None:
        script = write(self.out(LEDGER) / "run.sh", RUN_SCRIPT)
        script.chmod(0o755)
        self.write_review(LEDGER, argv=["./run.sh"])
        self.verify(LEDGER)
        self.assertEqual(self.record(LEDGER)["status"], PASSED, self.tail(LEDGER))
        modes = {f["path"]: f["mode"] for f in self.record(LEDGER)["files"]}
        self.assertEqual(modes.pop(f"units/{LEDGER}/out/run.sh"), "100755")
        self.assertEqual(set(modes.values()), {"100644"})

    def test_review_binds_to_the_files_that_gate2_captured(self) -> None:
        from intakelib.recreate import gate2

        path = self.out(LEDGER) / LEDGER.replace("-", "_") / "core.py"
        good = path.read_text(encoding="utf-8")
        bad = good + "\nEXTRA = 1\n"
        write(path, bad)
        real = gate2.check_coverage

        def swap(t, unit):
            write(path, good)
            try:
                return real(t, unit)
            finally:
                write(path, bad)

        with mock.patch.object(gate2, "check_coverage", swap):
            self.in_process_verify(LEDGER)
        coverage = self.check(LEDGER, "reviewer-coverage")
        self.assertEqual((coverage["status"], coverage["notes"]), ("fail", [UNBOUND_REVIEW]))
        self.assertEqual(self.record(LEDGER)["status"], NEEDS_FIX)

    def test_tests_that_write_no_result_line_do_not_pass(self) -> None:
        (self.out(LEDGER) / "tests" / "test_results.py").unlink()
        self.write_review(LEDGER)
        self.verify(LEDGER)
        execution = self.check(LEDGER, "sandbox-execution")
        self.assertEqual([r["status"] for r in execution["runs"]], ["pass"])
        self.assertEqual(execution["status"], "fail")
        self.assertIn("the test commands wrote no result line to the file of RECREATE_RESULTS", execution["notes"])
        self.assertEqual(execution["counts"], {"passed": 0, "required": 3, "result_lines": 0})
        self.assertEqual(self.record(LEDGER)["status"], NEEDS_FIX)

    def test_tests_that_skip_a_required_item_do_not_pass(self) -> None:
        self.write_results_test(LEDGER, ["b1", "s1"])
        self.write_review(LEDGER)
        self.verify(LEDGER)
        execution = self.check(LEDGER, "sandbox-execution")
        self.assertEqual(execution["notes"], ["no result line for b2"])
        self.assertEqual(self.record(LEDGER)["status"], NEEDS_FIX)

    def test_stale_pass_shows_as_pending_in_the_report(self) -> None:
        from intakelib.recreate import app_report, cmd_status

        self.write_scaffold()
        code, _ = self.verify(SCAFFOLD, LEDGER)
        self.assertEqual(code, 0, f"{self.verified}\nscaffold run output:\n{self.tail(SCAFFOLD)}")
        self.assertEqual(self.record(LEDGER)["status"], PASSED)
        self.assertEqual(self.outcomes(self.report())[LEDGER], PASSED)
        units = [{"unit": LEDGER, "state": "written"}]
        with mock.patch.object(cmd_status, "report", return_value={"units": units}):
            report = app_report.build(self.task)
        row = next(r for r in report["capabilities"] if r.get("clean_id") == LEDGER)
        self.assertEqual(row["outcome"], "pending")
        self.assertIn("the pass is not current", " ".join(row["reasons"]))


class ReportFreshnessTest(Gate2Case):
    CHAIN = (SCAFFOLD, PRICING, CHECKOUT)

    def save_passes(self) -> None:
        from intakelib.recreate import gate2

        self.write_scaffold()
        t = state.load(str(self.c))
        for unit in self.CHAIN:
            loaded = gate2.load_unit(t, unit)
            gate2.save(t, gate2.record(t, loaded, (PASSED, 0, []), []))

    def outcome(self, unit: str) -> str:
        from intakelib.recreate import app_report, cmd_status

        units = [{"unit": u, "state": PASSED} for u in self.CHAIN]
        with mock.patch.object(cmd_status, "report", return_value={"units": units}):
            report = app_report.build(state.load(str(self.c)))
        return next(r for r in report["capabilities"] if r.get("clean_id") == unit)["outcome"]

    def test_pass_shows_while_the_chain_is_current(self) -> None:
        self.save_passes()
        self.assertEqual(self.outcome(CHECKOUT), PASSED)

    def test_shared_upstream_is_evaluated_1_time(self) -> None:
        from intakelib.recreate import app_roles, gate2

        self.save_passes()
        layer = {SCAFFOLD: [], PRICING: [SCAFFOLD], CHECKOUT: [SCAFFOLD, PRICING], RECEIPTS: [SCAFFOLD, PRICING],
                 ORDERS: [SCAFFOLD, CHECKOUT, RECEIPTS]}
        passes = gate2.Passes(state.load(str(self.c)), layer)
        with mock.patch.object(app_roles, "fresh_record", wraps=app_roles.fresh_record) as fresh:
            for unit in (CHECKOUT, RECEIPTS, ORDERS):
                passes.current(unit)
        seen = [c.args[1] for c in fresh.call_args_list]
        self.assertEqual(sorted(seen), sorted(set(seen)))
        self.assertIn(PRICING, seen)

    def test_upstream_edit_makes_the_dependent_pass_pending(self) -> None:
        self.save_passes()
        write(self.out(PRICING) / "notes.txt", "a later edit\n")
        self.assertEqual(self.outcome(CHECKOUT), "pending")

    def test_upstream_mode_edit_makes_the_dependent_pass_pending(self) -> None:
        self.save_passes()
        (self.out(PRICING) / "tests" / "test_core.py").chmod(0o755)
        self.assertEqual(self.outcome(CHECKOUT), "pending")

    def test_upstream_review_that_no_reviewer_wrote_makes_the_dependent_pass_pending(self) -> None:
        self.save_passes()
        write(self.k / "units" / PRICING / "review.json", {**self.review_doc(PRICING), "status": "partial"})
        self.assertEqual(self.outcome(CHECKOUT), "pending")

    def test_unreadable_folder_makes_the_pass_pending(self) -> None:
        self.save_passes()
        locked = write(self.out(CHECKOUT) / "locked" / "hidden.py", "VALUE = 1\n").parent
        locked.chmod(0)
        self.addCleanup(locked.chmod, 0o755)
        self.assertEqual(self.outcome(CHECKOUT), "pending")


class InputTest(Gate2Case):
    def test_unit_incident_in_the_authority_root_fails_the_unit(self) -> None:
        from intakelib.recreate import app_domain

        recorded, copy = app_domain.incident_folders(self.task, LEDGER)
        write(recorded / "inc-0badf00d.json", INCIDENT)
        self.assertFalse(copy.exists())
        self.verify(LEDGER, env=NO_SANDBOX)
        self.assertEqual(self.record(LEDGER)["status"], FAILED)
        self.assertEqual(self.check(LEDGER, "domain-snapshot")["status"], "fail")

    def revise_spec(self, unit: str) -> None:
        path = self.k / "handoff" / unit / "spec.json"
        spec = json.loads(path.read_text(encoding="utf-8"))
        spec["summary"] = "The unit gives 1 revised capability of the internal app."
        bind(self.c, path, spec)
        digest = sha256(path)
        package = self.k / "handoff" / "package.json"
        doc = json.loads(package.read_text(encoding="utf-8"))
        next(i for i in doc["items"] if i["unit_id"] == unit)["sha256"] = digest
        bind(self.c, package, doc)
        self.bind_contract()

    def test_review_of_an_older_spec_with_the_same_spec_id_sends_the_unit_back(self) -> None:
        self.revise_spec(LEDGER)
        self.verify(LEDGER, env=NO_SANDBOX)
        self.assertEqual(self.check(LEDGER, "handoff-integrity")["status"], "pass")
        coverage = self.check(LEDGER, "reviewer-coverage")
        self.assertEqual((coverage["status"], coverage["notes"]), ("fail", [UNBOUND_REVIEW]))
        self.assertEqual(self.record(LEDGER)["fix_iterations"], 0)
        self.write_review(LEDGER)
        self.verify(LEDGER, env=NO_SANDBOX)
        self.assertEqual(self.check(LEDGER, "reviewer-coverage")["status"], "pass")

    def test_review_of_an_older_contract_sends_the_unit_back(self) -> None:
        write(self.k / "contract.json", {"schema_version": 1, "language": "python", "note": "revised"})
        self.bind_contract_record()
        self.verify(LEDGER, env=NO_SANDBOX)
        coverage = self.check(LEDGER, "reviewer-coverage")
        self.assertEqual((coverage["status"], coverage["notes"]), ("fail", [UNBOUND_REVIEW]))

    def bind_contract_record(self) -> None:
        from intakelib.recreate import app_handoff

        bind(self.c, self.k / "contract-record.json", {
            "sha256": sha256(self.k / "contract.json"), "units": BUILD, "generation": app_handoff.generation(self.task),
            "recorded": "2026-12-07T10:00:00+00:00"})

    def copied_notes(self) -> list[str]:
        self.verify(LEDGER, env=NO_SANDBOX)
        copied = self.check(LEDGER, "copied-text")
        self.assertEqual(copied["status"], "unverified")
        return copied["notes"]

    def test_deleted_outside_file_leaves_the_copied_text_check_unverified(self) -> None:
        (self.c / "quarantine" / "src" / "src" / "money" / "rates.js").unlink()
        self.assertIn("1 outside file(s) were not compared", " ".join(self.copied_notes()))

    def test_changed_outside_file_leaves_the_copied_text_check_unverified(self) -> None:
        write(self.c / "quarantine" / "src" / "src" / "money" / "rates.js", "var other = 1;\n")
        self.assertIn("1 outside file(s) were not compared", " ".join(self.copied_notes()))

    def captured_script(self) -> Path:
        [path] = (self.c / "runs" / "cap-1" / "scripts").glob("*.js")
        return path

    def test_deleted_captured_script_leaves_the_copied_text_check_unverified(self) -> None:
        self.captured_script().unlink()
        self.assertIn("fingerprint(s) of the trusted C/fingerprints.json are in no outside file",
                      " ".join(self.copied_notes()))

    def test_changed_captured_script_leaves_the_copied_text_check_unverified(self) -> None:
        write(self.captured_script(), CAPTURED_JS.replace("feedRows", "feedItems"))
        self.assertIn("1 outside file(s) were not compared", " ".join(self.copied_notes()))

    def test_renamed_captured_script_leaves_the_copied_text_check_unverified(self) -> None:
        path = self.captured_script()
        path.rename(path.with_name("0" * 64 + ".js"))
        self.assertIn("1 outside file(s) were not compared", " ".join(self.copied_notes()))

    def bind_map_original(self, original: str | None) -> Path:
        digest = hashlib.sha256(CAPTURED_JS.encode()).hexdigest()
        kept = hashlib.sha256(MAP_ORIGINAL.encode()).hexdigest()
        path = write(self.c / "runs" / "cap-1" / "scripts" / f"{kept}.src", MAP_ORIGINAL)
        row = {"path": f"runs/cap-1/scripts/{digest}.js", "sha256": digest, "bytes": len(CAPTURED_JS),
               "verified": True, "body_redacted": False, "url": "https://example.invalid/feed.js"}
        if original is not None:
            row["originals"] = [{"name": "src/feed/boot.ts", "path": f"runs/cap-1/scripts/{original}.src",
                                 "sha256": kept, "bytes": len(MAP_ORIGINAL), "verified": True}]
        bind(self.c, self.c / "runs" / "cap-1" / "capture.json",
             {"capture_id": "cap-1", "task_id": self.task.id, "scripts": [row]})
        prints = json.loads((self.c / "fingerprints.json").read_text(encoding="utf-8"))
        prints["shingles"] = sorted(set(prints["shingles"]) | index.shingles(MAP_ORIGINAL))
        bind(self.c, self.c / "fingerprints.json", prints)
        return path

    def test_source_map_original_kept_on_c_completes_the_copied_text_check(self) -> None:
        self.bind_map_original(None)
        self.assertIn("fingerprint(s) of the trusted C/fingerprints.json are in no outside file",
                      " ".join(self.copied_notes()))
        kept = hashlib.sha256(MAP_ORIGINAL.encode()).hexdigest()
        self.bind_map_original(kept)
        self.verify(LEDGER, env=NO_SANDBOX)
        self.assertEqual(self.check(LEDGER, "copied-text")["status"], "pass")

    def test_copy_of_a_source_map_original_is_caught(self) -> None:
        self.bind_map_original(hashlib.sha256(MAP_ORIGINAL.encode()).hexdigest())
        write(self.out(LEDGER) / "web" / "boot.ts", MAP_ORIGINAL)
        self.verify(LEDGER, env=NO_SANDBOX)
        copied = self.check(LEDGER, "copied-text")
        self.assertEqual(copied["status"], "fail")
        self.assertIn(f"units/{LEDGER}/out/web/boot.ts", " ".join(copied["notes"]))

    def test_changed_source_map_original_leaves_the_copied_text_check_unverified(self) -> None:
        path = self.bind_map_original(hashlib.sha256(MAP_ORIGINAL.encode()).hexdigest())
        write(path, MAP_ORIGINAL.replace("panelTarget", "panelNode"))
        self.assertIn("1 outside file(s) were not compared", " ".join(self.copied_notes()))

    def test_unreadable_clean_folder_fails_the_copied_text_check(self) -> None:
        locked = write(self.out(LEDGER) / "locked" / "hidden.py", "VALUE = 1\n").parent
        locked.chmod(0)
        self.addCleanup(locked.chmod, 0o755)
        self.verify(LEDGER, env=NO_SANDBOX)
        copied = self.check(LEDGER, "copied-text")
        self.assertEqual(copied["status"], "fail")
        self.assertIn(f"units/{LEDGER}/out/locked", " ".join(copied["notes"]))
        self.assertIn("a folder that cannot be read", " ".join(copied["notes"]))

    def test_sandbox_hides_the_authority_and_operator_roots_and_the_source_input(self) -> None:
        from intakelib.recreate import gate2

        checkout = self.tmp / "checkout"
        write(checkout / "books" / "ledger.js", LEDGER_JS)
        self.bind_inventory(str(checkout))
        t = state.load(str(self.c))
        hidden = gate2.hidden_paths(t)
        for path in (state.authority_root(t), state.operator_root(t), checkout):
            self.assertTrue(path.exists(), path)
            self.assertTrue(any(Path(path).resolve().is_relative_to(h) for h in hidden), path)
        decision = state.authority_root(t) / "snapshots" / "x.json"
        self.assertIsNotNone(gate2.refused_argv(t, ["python3", str(decision)], self.out(LEDGER)))
        operator = state.operator_root(t) / "decision.json"
        self.assertIsNotNone(gate2.refused_argv(t, ["python3", f"--in={operator}"], self.out(LEDGER)))

    def test_deeply_nested_spec_is_refused_without_an_error(self) -> None:
        from intakelib.recreate import gate2

        self.assertIsNone(gate2._parsed(b"[" * 200_000 + b"]" * 200_000))


class ResultsTest(unittest.TestCase):
    REQUIRED = ["b1", "s1"]

    def problems(self, *bodies: bytes) -> list[str]:
        from intakelib.recreate import gate2

        check = gate2.Check("sandbox-execution")
        gate2.check_results(check, self.REQUIRED, [gate2.parse_results(b) for b in bodies])
        return check.notes

    def lines(self, *pairs: tuple[str, str]) -> bytes:
        return "".join(json.dumps({"id": i, "result": r}) + "\n" for i, r in pairs).encode()

    def test_every_required_item_with_a_pass_line_passes(self) -> None:
        self.assertEqual(self.problems(self.lines(("b1", "pass")), self.lines(("s1", "pass"))), [])

    def test_no_result_line_fails(self) -> None:
        self.assertEqual(self.problems(b"", b"\n"),
                         ["the test commands wrote no result line to the file of RECREATE_RESULTS"])

    def test_line_that_is_not_a_result_object_fails(self) -> None:
        for bad in (b"pass\n", b'{"id": "b1"}\n', b'{"id": "b1", "result": "ok"}\n',
                    b'{"id": "b1", "result": "pass", "why": "x"}\n', b'["b1", "pass"]\n'):
            with self.subTest(bad=bad):
                notes = self.problems(bad + self.lines(("b1", "pass"), ("s1", "pass")))
                self.assertEqual(notes, ["result line 1 is not a JSON object with only an id and a result pass or "
                                         "fail"])

    def test_line_that_repeats_a_member_fails(self) -> None:
        for bad in (b'{"id": "b1", "result": "fail", "result": "pass"}\n',
                    b'{"id": "zz", "id": "b1", "result": "pass"}\n'):
            with self.subTest(bad=bad):
                notes = self.problems(bad + self.lines(("b1", "pass"), ("s1", "pass")))
                self.assertIn("result line 1 is not a JSON object with only an id and a result pass or fail", notes)

    def test_line_that_is_not_utf_8_fails(self) -> None:
        for bad in (b'{"id": "b1", "result": "pass"}\xff\n', b'{"id": "b1\xc3", "result": "pass"}\n',
                    b'{"id": "b1\\ud800", "result": "pass"}\n'):
            with self.subTest(bad=bad):
                notes = self.problems(bad + self.lines(("b1", "pass"), ("s1", "pass")))
                self.assertEqual(notes, ["result line 1 is not a JSON object with only an id and a result pass or "
                                         "fail"])

    def test_unknown_id_fails(self) -> None:
        notes = self.problems(self.lines(("b1", "pass"), ("s1", "pass"), ("zz", "pass")))
        self.assertEqual(notes, ["the result lines name 1 unknown id(s): zz"])

    def test_2_different_results_for_1_id_fail(self) -> None:
        notes = self.problems(self.lines(("b1", "pass"), ("s1", "pass")), self.lines(("b1", "fail")))
        self.assertIn("the result lines give 2 results for b1", notes)

    def test_fail_line_fails(self) -> None:
        self.assertEqual(self.problems(self.lines(("b1", "fail"), ("s1", "pass"))), ["the result line of b1 is fail"])

    def test_missing_id_fails(self) -> None:
        self.assertEqual(self.problems(self.lines(("b1", "pass"))), ["no result line for s1"])

    def result_file(self, tmp: str) -> Path:
        folder = Path(tmp, "results")
        folder.mkdir()
        return folder / "results.jsonl"

    def test_result_file_over_1_mib_or_a_symlink_is_not_read(self) -> None:
        from intakelib.recreate import gate2

        with tempfile.TemporaryDirectory() as tmp:
            path = self.result_file(tmp)
            path.write_bytes(self.lines(("b1", "pass")) * ((1 << 20) // 30 + 1))
            self.assertGreater(path.stat().st_size, 1 << 20)
            reported = gate2.read_results(tmp)
            self.assertEqual((reported.found, reported.lines), ({}, 0))
            self.assertIn("cannot be read", reported.problems[0])
            path.unlink()
            target = Path(tmp, "elsewhere.jsonl")
            target.write_bytes(self.lines(("b1", "pass"), ("s1", "pass")))
            path.symlink_to(target)
            reported = gate2.read_results(tmp)
            self.assertEqual(reported.found, {})
            self.assertIn("cannot be read", reported.problems[0])

    def test_scaffold_unit_needs_the_id_scaffold(self) -> None:
        from intakelib.recreate import gate2

        unit = gate2.Unit(gate2.SCAFFOLD, gate2.Tree(Path("out"), "out/"), gate2.Tree(Path("out"), "out/"))
        self.assertEqual(gate2.required_ids(unit), ["scaffold"])


class LimitTest(Gate2Case):
    def copied(self) -> dict:
        self.in_process_verify(LEDGER)
        return self.check(LEDGER, "copied-text")

    def test_clean_tree_over_the_file_count_limit_is_not_passed(self) -> None:
        from intakelib.recreate import gate2

        with mock.patch.object(gate2, "TREE_FILES", 3):
            copied = self.copied()
        self.assertEqual(copied["status"], "fail")
        self.assertIn("over the limit of 3 files in 1 tree", " ".join(copied["notes"]))

    def test_clean_tree_over_the_file_count_limit_keeps_1_overflow_row(self) -> None:
        from intakelib.recreate import gate2

        for n in range(11):
            write(self.out(LEDGER) / "many" / f"f{n:02}.txt", f"value {n}\n")
        with mock.patch.object(gate2, "TREE_FILES", 3):
            tree = gate2.read_tree(self.k, f"units/{LEDGER}/out")
        self.assertEqual(len(tree.files), 3)
        self.assertEqual(list(tree.problems.values()), ["over the limit of 3 files in 1 tree"])

    def test_repeated_reference_text_fills_the_index_budget(self) -> None:
        from intakelib.recreate import copied_text

        with mock.patch.object(copied_text, "KEY_BUDGET", 20_000):
            index = copied_text.Index([], copied_text.Limits())
            added = [index.add(f"ref-{n}.js", RATES_JS) for n in range(400)]
            self.assertIn(False, added)
            self.assertLessEqual(index.keys(), 20_000)

    def test_clean_tree_over_the_size_limit_is_not_passed(self) -> None:
        from intakelib.recreate import gate2

        with mock.patch.object(gate2, "TREE_LIMIT", 300):
            copied = self.copied()
        self.assertEqual(copied["status"], "fail")
        self.assertIn("MiB for 1 tree", " ".join(copied["notes"]))

    def test_full_comparison_index_leaves_the_copied_text_check_unverified(self) -> None:
        from intakelib.recreate import copied_text

        with mock.patch.object(copied_text, "KEY_BUDGET", 10):
            copied = self.copied()
        self.assertEqual(copied["status"], "unverified")
        self.assertIn("the comparison index is full", " ".join(copied["notes"]))

    def test_spec_text_over_the_reference_budget_leaves_the_copied_text_check_unverified(self) -> None:
        from intakelib.recreate import gate2

        outside = sum(len(t.encode()) for t in (*SOURCE_FILES.values(), CAPTURED_JS))
        with mock.patch.object(gate2, "REFERENCE_BUDGET", outside + 10):
            copied = self.copied()
        self.assertEqual(copied["status"], "unverified")
        self.assertIn("outside file(s) were not compared", " ".join(copied["notes"]))

    def test_blocked_dependent_that_cannot_be_recorded_is_an_error_and_others_continue(self) -> None:
        spec = self.k / "handoff" / PRICING / "spec.json"
        spec.write_text(spec.read_text(encoding="utf-8").replace("Unit behavior", "Unit behaviour"), encoding="utf-8")
        write(self.out(CHECKOUT) / "bad\nname.py", "VALUE = 1\n")
        code, out = self.verify(env=NO_SANDBOX)
        self.assertEqual(code, EXIT_NOT_PASSED, out)
        rows = {row["unit_id"]: row for row in out["units"]}
        self.assertEqual(rows[CHECKOUT]["status"], "error")
        self.assertFalse((self.c / "units" / CHECKOUT / "verify.json").exists())
        self.assertEqual(self.statuses(), {LEDGER: UNVERIFIED, PRICING: FAILED, RECEIPTS: BLOCKED,
                                           ORDERS: UNVERIFIED})

    def test_record_above_1_000_000_bytes_is_saved_and_read_back(self) -> None:
        from intakelib.recreate import gate2

        self.verify(LEDGER, env=NO_SANDBOX)
        doc = self.record(LEDGER)
        pad = [{"path": f"units/{LEDGER}/out/pad/{n:05}.py", "sha256": "0" * 64, "mode": "100644"}
               for n in range(8000)]
        doc["files"] = sorted(doc["files"] + pad, key=lambda r: r["path"])
        t = state.load(str(self.c))
        gate2.save(t, doc)
        self.assertGreater((self.c / "units" / LEDGER / "verify.json").stat().st_size, 1_000_000)
        self.assertEqual(gate2.stored_record(t, LEDGER), doc)


class ReportTableTest(unittest.TestCase):
    def test_title_with_a_pipe_keeps_10_columns(self) -> None:
        import re

        from intakelib.recreate import app_report

        row = {"capability_id": "date-tools", "clean_id": LEDGER, "title": "Dates | time zones `x` \\",
               "decision": "build", "outcome": PASSED, "fix_iterations": 0, "blocked_by": [], "copied_text": {},
               "security": {}, "verify_log": None}
        line = app_report._table([row])[2]
        self.assertEqual(len(re.split(r"(?<!\\)\|", line.replace("\\\\", ""))), 12)
        self.assertIn("Dates \\| time zones \\`x\\` \\\\", line)


class TeardownTest(Gate2Case):
    @unittest.skipUnless(SEATBELT, "the run marks need Seatbelt")
    def test_teardown_ends_a_process_that_left_the_group_of_the_run(self) -> None:
        self.write_review(LEDGER, argv=["python3", "-c", ESCAPE])
        self.verify(LEDGER)
        run = self.check(LEDGER, "sandbox-execution")["runs"][0]
        pid = int(run["output_tail"].split("child ")[1].split()[0])
        self.addCleanup(self.kill_quietly, pid)
        self.assertEqual(run["status"], "pass", run["output_tail"])
        deadline = time.monotonic() + 5
        while time.monotonic() < deadline and self.alive(pid):
            time.sleep(0.05)
        self.assertFalse(self.alive(pid))

    @staticmethod
    def alive(pid: int) -> bool:
        try:
            os.kill(pid, 0)
        except ProcessLookupError:
            return False
        return True

    @staticmethod
    def kill_quietly(pid: int) -> None:
        try:
            os.kill(pid, 9)
        except ProcessLookupError:
            pass

    def test_teardown_gets_the_run_marks_and_the_unreaped_leader(self) -> None:
        from intakelib.recreate import gate2, runner

        seen: list = []

        def probe(proc, marks):
            seen.append((proc.returncode, self.alive(proc.pid), marks))
            return {"status": "clean"}

        folder = Path(os.path.realpath(tempfile.mkdtemp(prefix="recreate-marks-")))
        self.addCleanup(shutil.rmtree, folder, True)
        marks = gate2.run_marks(folder)
        proc = subprocess.Popen(["/bin/sh", "-c", "exit 3"], start_new_session=True)
        ex = gate2.Exec(state.load(str(self.c)), "sandbox-exec", self.out(LEDGER), 30.0, self.k)
        with mock.patch.object(runner, "teardown", probe):
            self.assertEqual(gate2._wait(proc, ex, marks), (3, True))
        self.assertEqual(seen, [(None, True, (str(folder / "mark-deny"), str(folder / "mark-allow")))])
        self.assertTrue(all(Path(m).is_file() for m in marks))
        profile = gate2.verify_profile([], [], str(folder), None, marks)
        self.assertIn(f'(deny file-read-data (literal "{marks[0]}"))', profile)
        self.assertIn(f'(allow file-read-data (literal "{marks[1]}"))', profile)

    def test_sandbox_reads_grant_no_runtime_install_tree(self) -> None:
        from intakelib.recreate import gate2

        home_bin = self.tmp / "home-runtime" / "bin"
        tool = write(home_bin / "python3", "#!/bin/sh\nexit 0\n")
        tool.chmod(0o755)
        with mock.patch.dict(os.environ, {"PATH": f"{home_bin}{os.pathsep}{os.environ.get('PATH', '')}"}):
            ex = gate2.Exec(state.load(str(self.c)), "sandbox-exec", self.out(LEDGER), 30.0, self.k)
            self.assertEqual(ex.reads(), [str(self.k)])
            env = ex.env(str(self.tmp))
            self.assertNotIn(str(home_bin), env["PATH"].split(os.pathsep))
            roots = [os.path.realpath(r) for r in gate2.system_reads()]
            for folder in env["PATH"].split(os.pathsep):
                self.assertTrue(any(Path(os.path.realpath(folder)).is_relative_to(r) for r in roots), folder)
            self.assertNotEqual(gate2._program("python3", self.out(LEDGER), []), os.path.realpath(tool))

    def test_program_found_only_outside_the_system_folders_is_refused(self) -> None:
        home_bin = self.tmp / "home-runtime" / "bin"
        tool = write(home_bin / "pytool-7f3a", "#!/bin/sh\nexit 0\n")
        tool.chmod(0o755)
        self.write_review(LEDGER, argv=["pytool-7f3a", "-m", "unittest"])
        path = f"{home_bin}{os.pathsep}{os.environ.get('PATH', '')}"
        self.verify(LEDGER, env={**NO_SANDBOX, "PATH": path})
        execution = self.check(LEDGER, "sandbox-execution")
        self.assertEqual([r["status"] for r in execution["runs"]], ["refused"])
        self.assertIn("GATE 2 grants no other runtime", execution["runs"][0]["output_tail"])

    def toolchain(self, name: str = "toolchain") -> Path:
        root = Path(os.path.realpath(self.tmp)) / name
        tool = write(root / "bin" / "rtool-7f3a", RUN_SCRIPT)
        tool.chmod(0o755)
        return root

    def approve_toolchains(self, *roots: str) -> None:
        folder = state.operator_root(self.task)
        state.private_root(folder)
        write(folder / "toolchains.json", {"read_roots": list(roots)})

    @unittest.skipUnless(SEATBELT, "the read grant needs Seatbelt")
    def test_operator_approved_toolchain_folder_runs_and_no_other_does(self) -> None:
        root = self.toolchain()
        self.write_review(LEDGER, argv=["rtool-7f3a"])
        env = {"PATH": f"{root / 'bin'}{os.pathsep}{os.environ.get('PATH', '')}"}
        self.verify(LEDGER, env=env)
        runs = self.check(LEDGER, "sandbox-execution")["runs"]
        self.assertEqual([r["status"] for r in runs], ["refused"])
        self.assertIn("O/toolchains.json read_roots", runs[0]["output_tail"])
        self.approve_toolchains(str(root))
        self.verify(LEDGER, env=env)
        self.assertEqual(self.record(LEDGER)["status"], PASSED, self.tail(LEDGER))

    def test_toolchain_folder_that_is_wide_or_near_a_hidden_folder_is_refused(self) -> None:
        from intakelib.recreate import gate2
        from intakelib.task import TaskError

        root = self.toolchain()
        link = Path(os.path.realpath(self.tmp)) / "toolchain-link"
        link.symlink_to(root)
        t = state.load(str(self.c))
        self.assertEqual(gate2.toolchain_roots(t), [])
        bad = ["/", os.path.realpath(Path.home()), "toolchain", str(root) + "/../toolchain", str(link),
               str(root / "missing"), os.path.realpath(self.c), os.path.realpath(self.c.parent.parent),
               os.path.realpath(self.k), os.path.realpath(self.out(LEDGER)), os.path.realpath(self.k / "units")]
        for given in bad:
            with self.subTest(root=given):
                self.approve_toolchains(str(root), given)
                with self.assertRaisesRegex(TaskError, "O/toolchains.json"):
                    gate2.toolchain_roots(t)
        self.approve_toolchains(str(root), str(root))
        self.assertEqual(gate2.toolchain_roots(t), [str(root)])
        ex = gate2.Exec(t, "sandbox-exec", self.out(LEDGER), 30.0, self.k)
        self.assertEqual(ex.reads(), [str(self.k), str(root)])

    def test_rustup_and_nvm_folders_are_approvable_and_cargo_is_not(self) -> None:
        from intakelib.recreate import gate2
        from intakelib.task import TaskError

        home = Path(os.path.realpath(self.tmp)) / "home"
        rustup = home / ".rustup" / "toolchains" / "stable-aarch64-apple-darwin"
        nvm = home / ".nvm" / "versions" / "node" / "v20.11.0"
        write(rustup / "bin" / "cargo", "#!/bin/sh\n")
        write(rustup / "lib" / "rustlib" / "settings.toml", "profile = 'default'\n")
        write(nvm / "bin" / "node", "#!/bin/sh\n")
        write(nvm / "lib" / "node_modules" / "npm" / ".npmrc", "")
        write(home / ".cargo" / "bin" / "cargo", "#!/bin/sh\n")
        t = state.load(str(self.c))
        with mock.patch.object(Path, "home", return_value=home):
            self.approve_toolchains(str(rustup), str(nvm))
            self.assertEqual(gate2.toolchain_roots(t), sorted([str(rustup), str(nvm)]))
            for wide in (home / ".cargo", home / ".cargo" / "bin", home / ".config" / "tool"):
                write(wide / "keep.txt", "x\n")
                with self.subTest(root=wide):
                    self.approve_toolchains(str(wide))
                    with self.assertRaisesRegex(TaskError, "can hold credentials"):
                        gate2.toolchain_roots(t)
            self.approve_toolchains(str(nvm))
            shipped = nvm / "lib" / "node_modules" / "npm" / ".npmrc"
            self.assertEqual(gate2.toolchain_roots(t), [str(nvm)])
            write(shipped, "x")
            with self.assertRaisesRegex(TaskError, "holds a credential file"):
                gate2.toolchain_roots(t)
            shipped.unlink()
            shipped.symlink_to(home / "empty")
            write(home / "empty", "")
            with self.assertRaisesRegex(TaskError, "holds a credential file"):
                gate2.toolchain_roots(t)

    @unittest.skipUnless(SEATBELT, "the read grant needs Seatbelt")
    def test_credential_file_that_gets_content_refuses_the_next_run(self) -> None:
        root = self.toolchain("toolchain-" + "x" * 150)
        empty = write(root / "etc" / ".npmrc", "")
        self.approve_toolchains(str(root))
        self.write_review(LEDGER, argv=["rtool-7f3a"])
        env = {"PATH": f"{root / 'bin'}{os.pathsep}{os.environ.get('PATH', '')}"}
        self.verify(LEDGER, env=env)
        self.assertEqual(self.record(LEDGER)["status"], PASSED, self.tail(LEDGER))
        write(empty, "//registry.example.invalid/:_authToken=x\n")
        code, out = self.verify(LEDGER, env=env)
        [row] = out["units"]
        self.assertEqual(row["status"], "error")
        self.assertIn("O/toolchains.json", row["reasons"][0])
        self.assertIn("holds a credential file", row["reasons"][0])

    def test_launch_with_a_bundle_serves_the_stand_in_to_the_seatbelt_run(self) -> None:
        import http.client
        from urllib.parse import urlsplit

        from intakelib.recreate import gate2

        seen: list[int] = []

        def started(ex, argv, tmp, log):
            url = urlsplit(ex.env(tmp)[gate2.STANDIN_ENV])
            conn = http.client.HTTPConnection(url.hostname, url.port, timeout=10)
            conn.request("GET", "/")
            seen.append(conn.getresponse().status)
            conn.close()
            Path(log).write_bytes(b"")
            return 0, True

        t = state.load(str(self.c))
        ex = gate2.Exec(t, "sandbox-exec", self.out(LEDGER), 30.0, self.k, BUNDLE)
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(gate2, "_started", started):
            gate2._launch(ex, ["true"], tmp, Path(tmp) / "output.log")
        self.assertEqual(len(seen), 1)

    def test_prepare_gives_each_run_a_new_empty_result_file(self) -> None:
        from intakelib.recreate import gate2

        tmp = Path(tempfile.mkdtemp(prefix="recreate-verify-"))
        self.addCleanup(shutil.rmtree, tmp, True)
        ex = gate2.Exec(state.load(str(self.c)), "sandbox-exec", self.out(LEDGER), 30.0, self.k)
        ex.prepare(str(tmp))
        result = tmp / "results" / "results.jsonl"
        result.write_text('{"id": "b1", "result": "pass"}\n', encoding="utf-8")
        ex.prepare(str(tmp))
        self.assertEqual(result.read_bytes(), b"")
        shutil.rmtree(tmp / "results")
        (tmp / "results").symlink_to(self.k)
        ex.prepare(str(tmp))
        self.assertFalse((tmp / "results").is_symlink())
        self.assertFalse((self.k / "results.jsonl").exists())


if __name__ == "__main__":
    unittest.main()
