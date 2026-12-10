from __future__ import annotations

import hashlib
import json
import re
import shlex
from collections import Counter
from typing import Callable, NamedTuple
from urllib.parse import urlsplit

MAX_RECORDS = 1000
MAX_EVIDENCE_BYTES = 64 * 1024 * 1024
MAX_CLAIMS_BYTES = 256 * 1024
MAX_OBLIGATIONS = 5000
MAX_UNKNOWNS = 500
MAX_CLAIM_CHARS = 400
MAX_REASON_CHARS = 1000
MAX_EVIDENCE_ROWS = 50
CAPABILITIES = "C/capabilities.json"
SKIPPED_DECISIONS = ("later", "never")
EVIDENCE_RECORD = re.compile(r"^C/runs/([wr]-[0-9a-f]{16})/(capture|scenario|run)\.json$")
RECORD_SCHEMAS = {"capture": "web-capture", "scenario": "scenario", "run": "observation-run"}
OPEN, OWNED, CLOSED, CONTRADICTED, DUPLICATE = "open", "owned", "closed", "contradicted", "duplicate"
STATUSES = (OPEN, OWNED, CLOSED, CONTRADICTED, DUPLICATE)
UNCLAIMABLE = (CONTRADICTED, DUPLICATE)


class Evidence(NamedTuple):
    path: str
    at: str


class Claim(NamedTuple):
    unit: str
    tests: list[str]
    spec_sha256: str
    claims_sha256: str


class UnitClaims(NamedTuple):
    unit: str
    spec_ids: frozenset[str]
    spec_sha256: str
    claims_sha256: str
    claims: list[dict]


def cut(text: str, limit: int) -> str:
    return text[:limit]


def obligation_id(kind: str, key: list) -> str:
    return "o-" + hashlib.sha256(json.dumps([kind, *key]).encode()).hexdigest()[:16]


class Ledger:
    def __init__(self) -> None:
        self.items: dict[str, dict] = {}
        self.unknowns: list[dict] = []
        self.extra: list[dict] = []
        self.dropped = Counter()

    def unknown(self, path: str | None, reason: str) -> None:
        if len(self.unknowns) >= MAX_UNKNOWNS:
            self.dropped["unknown"] += 1
            return
        self.unknowns.append({"path": path, "reason": cut(reason, MAX_REASON_CHARS)})

    def over(self, reason: str) -> None:
        self.extra.append({"path": None, "reason": reason})

    def _new(self, oid: str, kind: str, claim: str, capabilities: list[str]) -> dict | None:
        if len(self.items) >= MAX_OBLIGATIONS:
            self.dropped["obligation"] += 1
            return None
        item = {"obligation_id": oid, "kind": kind, "claim": cut(claim, MAX_CLAIM_CHARS), "evidence": [],
                "evidence_count": 0, "observed": set(), "capabilities": set(capabilities), "status": OPEN,
                "problems": []}
        self.items[oid] = item
        return item

    def add(self, kind: str, key: list, claim: str, where: Evidence, observed: str,
            capabilities: list[str]) -> str | None:
        oid = obligation_id(kind, key)
        item = self.items.get(oid) or self._new(oid, kind, claim, capabilities)
        if item is None:
            return None
        item["evidence_count"] += 1
        if len(item["evidence"]) < MAX_EVIDENCE_ROWS:
            item["evidence"].append(where._asdict())
        item["observed"].add(observed)
        item["capabilities"].update(capabilities)
        return oid

    def duplicate(self, oid: str, primary: str) -> None:
        self.items[oid]["status"] = DUPLICATE
        self.items[oid]["duplicate_of"] = primary


def _named(caps_by_file: dict[str, list[str]], *paths: str) -> list[str]:
    return sorted({cid for p in paths for cid in caps_by_file.get(p, [])})


def capability_files(caps: list) -> dict[str, list[str]]:
    out: dict[str, list[str]] = {}
    for cap in _kept(caps):
        for rel in _texts(cap, "evidence_files"):
            out.setdefault("C/" + rel, []).append(cap["capability_id"])
    return out


def _texts(cap: dict, key: str) -> list[str]:
    values = cap.get(key)
    return [v for v in values if isinstance(v, str)] if isinstance(values, list) else []


def _kept(caps: list) -> list[dict]:
    good = [c for c in caps if isinstance(c, dict) and isinstance(c.get("capability_id"), str)]
    return sorted((c for c in good if c.get("decision") not in SKIPPED_DECISIONS), key=lambda c: c["capability_id"])


def _norm(text: str) -> str:
    return " ".join(text.lower().split())


def _behavior(ledger: Ledger, first: dict[str, str], cid: str, at: str, text: str) -> None:
    oid = ledger.add("behavior", [cid, _norm(text)], text, Evidence(CAPABILITIES, f"{cid} {at}"), "authored", [cid])
    primary = first.setdefault(_norm(text), oid) if oid else None
    if oid and primary != oid:
        ledger.duplicate(oid, primary)


def _capability(ledger: Ledger, first: dict[str, str], cap: dict) -> None:
    cid = cap["capability_id"]
    for text in _texts(cap, "unknowns"):
        ledger.unknown(CAPABILITIES, f"{cid}: {text}")
    for key in ("behaviors", "acceptance_criteria"):
        for n, text in enumerate(_texts(cap, key)):
            _behavior(ledger, first, cid, f"{key}[{n}]", text)


def capability_obligations(ledger: Ledger, doc: dict) -> None:
    for text in _texts(doc, "unknowns"):
        ledger.unknown(CAPABILITIES, text)
    caps = doc.get("capabilities")
    first: dict[str, str] = {}
    for cap in _kept(caps if isinstance(caps, list) else []):
        _capability(ledger, first, cap)


def _origin_path(url: str) -> tuple[str, str] | None:
    try:
        parts = urlsplit(url)
    except ValueError:
        return None
    return f"{parts.scheme}://{parts.netloc}", parts.path or "/"


def _exchange(ledger: Ledger, rel: str, tx: dict, origins: set[str], caps: list[str]) -> None:
    split = _origin_path(tx["url"])
    if split is None or split[0] not in origins:
        return
    route, method, where = split[0] + split[1], tx["method"].upper(), f"seq {tx['seq']}"
    if tx.get("failure") or tx["status"] is None:
        ledger.unknown(rel, f"{where}: {method} {route} has no complete response")
        return
    claim = f"{method} {route} answers {tx['status']}"
    ledger.add("http", [method, route, tx["status"]], claim, Evidence(rel, where), f"status {tx['status']}", caps)


def capture_obligations(ledger: Ledger, rel: str, doc: dict, caps_by_file: dict[str, list[str]]) -> None:
    caps = _named(caps_by_file, rel)
    origins = set(doc["origins"])
    for tx in doc["http"]:
        _exchange(ledger, rel, tx, origins, caps)


def _assert(ledger: Ledger, rel: str, name: str, row: dict, caps: list[str]) -> None:
    where = f"step {row['index']}"
    if row["status"] == "cancelled":
        ledger.unknown(rel, f"{where} of scenario {name} was cancelled; its assert gives no evidence")
        return
    inputs = json.dumps(row.get("inputs", {}), sort_keys=True)
    claim = f"scenario {name}: assert {row['target']} {inputs}"
    ledger.add("assert", [name, row["target"], inputs], claim, Evidence(rel, where), row["status"], caps)


def scenario_obligations(ledger: Ledger, rel: str, doc: dict, caps_by_file: dict[str, list[str]]) -> None:
    caps = _named(caps_by_file, rel, "C/" + doc["capture"])
    asserts = [row for row in doc["steps"] if row["action"] == "assert"]
    if not asserts:
        ledger.unknown(rel, f"scenario {doc['name']} has no assert step; it states no claim")
    for row in asserts:
        _assert(ledger, rel, doc["name"], row, caps)


def run_obligations(ledger: Ledger, rel: str, doc: dict, caps_by_file: dict[str, list[str]]) -> None:
    if doc["status"] != "exited":
        ledger.unknown(rel, f"run {doc['run_id']} ended {doc['status']}; it gives no exit code")
        return
    claim = f"{shlex.join(doc['argv'])} in {doc['workdir']} exits with the observed code"
    ledger.add("run", [doc["argv"], doc["workdir"]], claim, Evidence(rel, "exit"), f"exit {doc['exit_code']}",
               _named(caps_by_file, rel))


DERIVE = {"capture": capture_obligations, "scenario": scenario_obligations, "run": run_obligations}


def _settle(ledger: Ledger, item: dict) -> None:
    observed = sorted(item["observed"])
    item["observed"], item["capabilities"] = observed, sorted(item["capabilities"])
    if item["kind"] == "assert" and observed == ["failed"]:
        del ledger.items[item["obligation_id"]]
        ledger.unknown(item["evidence"][0]["path"], f"{item['claim']}: the outside app failed this assert in each "
                                                   "run, so the evidence states no claim")
    elif len(observed) > 1:
        item["status"] = CONTRADICTED


def settle(ledger: Ledger) -> None:
    for item in list(ledger.items.values()):
        _settle(ledger, item)
    if not ledger.items and not ledger.dropped["obligation"]:
        ledger.unknown(None, "the evidence gives no obligation")


def _claim(item: dict, owner: UnitClaims, tests: list[str]) -> None:
    missing = sorted(set(tests) - owner.spec_ids)
    if missing:
        item["problems"].append(f"unit {owner.unit} names test ids that its handed-off spec does not hold: "
                                f"{', '.join(missing)}")
        return
    item.setdefault("claimants", []).append(Claim(owner.unit, sorted(set(tests)), owner.spec_sha256,
                                                  owner.claims_sha256))


def apply_claims(ledger: Ledger, owners: list[UnitClaims], problems: list[str]) -> None:
    for owner in owners:
        for row in owner.claims:
            item = ledger.items.get(row["obligation_id"])
            if item is None:
                problems.append(f"unit {owner.unit} claims {row['obligation_id']}, which is not in the ledger")
            else:
                _claim(item, owner, row["tests"])


def _owner(claim: Claim, verifier: str | None) -> dict:
    return {"unit": claim.unit, "tests": claim.tests, "spec_sha256": claim.spec_sha256,
            "claims_sha256": claim.claims_sha256, "verifier_sha256": verifier}


def _unowned(item: dict, claimants: list[Claim]) -> bool:
    if item["status"] in UNCLAIMABLE:
        if claimants:
            item["problems"].append(f"a {item['status']} obligation is not closed by a claim")
        return True
    units = sorted({c.unit for c in claimants})
    if len(claimants) > 1:
        item["problems"].append(f"{len(claimants)} units claim it ({', '.join(units)}); 1 owner closes an "
                                "obligation" if len(units) > 1 else f"unit {units[0]} claims it more than 1 time")
    return len(claimants) != 1


def resolve(item: dict, current: Callable[[str], str | None]) -> None:
    claimants = item.pop("claimants", [])
    if _unowned(item, claimants):
        return
    verifier = current(claimants[0].unit)
    item["owner"] = _owner(claimants[0], verifier)
    item["status"] = CLOSED if verifier else OWNED


def _limits(ledger: Ledger) -> list[dict]:
    rows = [(ledger.dropped["obligation"], "obligation(s) are not listed"),
            (ledger.dropped["unknown"], "unknown(s) are not listed")]
    return [{"path": None, "reason": f"{n} more {text}; the ledger stays open"} for n, text in rows if n]


def _summary(items: list[dict], doc: dict) -> dict:
    counts = Counter(i["status"] for i in items)
    return {"obligations": len(items), **{s: counts[s] for s in STATUSES}, "unknowns": len(doc["unknowns"]),
            "uncovered": len(doc["uncovered"]), "problems": len(doc["problems"])}


def _complete(items: list[dict], doc: dict) -> bool:
    settled = bool(items) and all(i["status"] == CLOSED and not i["problems"] for i in items)
    return settled and not doc["unknowns"] and not doc["problems"]


def ledger_doc(ledger: Ledger, problems: list[str], current: Callable[[str], str | None]) -> dict:
    uncovered = sorted(oid for oid, i in ledger.items.items() if i["status"] == OPEN and not i.get("claimants"))
    for item in ledger.items.values():
        resolve(item, current)
    items = sorted(ledger.items.values(), key=lambda i: (i["kind"], i["obligation_id"]))
    doc = {"obligations": items, "unknowns": ledger.unknowns + ledger.extra + _limits(ledger),
           "uncovered": uncovered, "problems": [cut(p, MAX_REASON_CHARS) for p in problems]}
    doc["summary"] = _summary(items, doc)
    doc["complete"] = _complete(items, doc)
    return doc
