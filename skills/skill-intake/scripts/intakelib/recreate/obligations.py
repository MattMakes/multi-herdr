from __future__ import annotations

import hashlib
import json
import re
import shlex
from collections import Counter
from typing import Callable, Iterator, NamedTuple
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
AUTHORED = ("behaviors", "acceptance_criteria")
EVIDENCE_RECORD = re.compile(r"^C/runs/([wr]-[0-9a-f]{16})/(capture|scenario|run)\.json$")
RECORD_SCHEMAS = {"capture": "web-capture", "scenario": "scenario", "run": "observation-run"}
OPEN, OWNED, CLOSED, CONTRADICTED, DUPLICATE = "open", "owned", "closed", "contradicted", "duplicate"
STATUSES = (OPEN, OWNED, CLOSED, CONTRADICTED, DUPLICATE)
UNCLAIMABLE = (CONTRADICTED, DUPLICATE)


class Evidence(NamedTuple):
    path: str
    at: str


class Found(NamedTuple):
    kind: str
    key: list
    claim: str
    observed: str


class Claim(NamedTuple):
    unit: str
    tests: list[str]
    spec_sha256: str
    claims_sha256: str


class UnitClaims(NamedTuple):
    unit: str
    spec_sha256: str
    spec_ids: frozenset[str]
    claims_sha256: str
    claims: list[dict]


def cut(text: str, limit: int) -> str:
    return text[:limit]


def obligation_id(kind: str, key: list) -> str:
    return "o-" + hashlib.sha256(json.dumps([kind, *key]).encode()).hexdigest()[:16]


def _note(item: dict, found: Found, where: Evidence, caps: list[str]) -> None:
    item["evidence_count"] += 1
    if len(item["evidence"]) < MAX_EVIDENCE_ROWS:
        item["evidence"].append(where._asdict())
    item["observed"].add(found.observed)
    item["capabilities"].update(caps)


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

    def _new(self, oid: str, found: Found) -> dict | None:
        if len(self.items) >= MAX_OBLIGATIONS:
            self.dropped["obligation"] += 1
            return None
        item = {"obligation_id": oid, "kind": found.kind, "claim": cut(found.claim, MAX_CLAIM_CHARS),
                "evidence": [], "evidence_count": 0, "observed": set(), "capabilities": set(), "status": OPEN,
                "problems": []}
        self.items[oid] = item
        return item

    def add(self, found: Found, where: Evidence, caps: list[str]) -> str | None:
        oid = obligation_id(found.kind, found.key)
        item = self.items.get(oid) or self._new(oid, found)
        if item is None:
            return None
        _note(item, found, where, caps)
        return oid

    def duplicate(self, oid: str, primary: str) -> None:
        self.items[oid]["status"] = DUPLICATE
        self.items[oid]["duplicate_of"] = primary

    def all_unknowns(self) -> list[dict]:
        rows = [(self.dropped["obligation"], "obligation(s) are not listed"),
                (self.dropped["unknown"], "unknown(s) are not listed")]
        limits = [{"path": None, "reason": f"{n} more {text}; the ledger stays open"} for n, text in rows if n]
        return self.unknowns + self.extra + limits


class Source(NamedTuple):
    ledger: Ledger
    rel: str
    caps: list[str]

    def unknown(self, reason: str) -> None:
        self.ledger.unknown(self.rel, reason)

    def add(self, found: Found, at: str) -> str | None:
        return self.ledger.add(found, Evidence(self.rel, at), self.caps)


def _texts(cap: dict, key: str) -> list[str]:
    values = cap.get(key)
    return [v for v in values if isinstance(v, str)] if isinstance(values, list) else []


def _kept(caps: list) -> list[dict]:
    good = [c for c in caps if isinstance(c, dict) and isinstance(c.get("capability_id"), str)]
    return sorted((c for c in good if c.get("decision") not in SKIPPED_DECISIONS), key=lambda c: c["capability_id"])


def capability_files(caps: list) -> dict[str, list[str]]:
    out: dict[str, list[str]] = {}
    for cap in _kept(caps):
        for rel in _texts(cap, "evidence_files"):
            out.setdefault("C/" + rel, []).append(cap["capability_id"])
    return out


def _norm(text: str) -> str:
    return " ".join(text.lower().split())


def _authored_rows(cap: dict) -> Iterator[tuple[str, str]]:
    for key in AUTHORED:
        for n, text in enumerate(_texts(cap, key)):
            yield f"{key}[{n}]", text


class _Authored:
    def __init__(self, ledger: Ledger) -> None:
        self.ledger = ledger
        self.first: dict[str, str] = {}

    def text(self, cid: str, at: str, text: str) -> None:
        oid = Source(self.ledger, CAPABILITIES, [cid]).add(Found("behavior", [cid, _norm(text)], text, "authored"),
                                                           f"{cid} {at}")
        primary = self.first.setdefault(_norm(text), oid) if oid else None
        if oid and primary != oid:
            self.ledger.duplicate(oid, primary)

    def capability(self, cap: dict) -> None:
        cid = cap["capability_id"]
        for unknown in _texts(cap, "unknowns"):
            self.ledger.unknown(CAPABILITIES, f"{cid}: {unknown}")
        for at, text in _authored_rows(cap):
            self.text(cid, at, text)


def capability_obligations(ledger: Ledger, doc: dict) -> None:
    for text in _texts(doc, "unknowns"):
        ledger.unknown(CAPABILITIES, text)
    caps = doc.get("capabilities")
    authored = _Authored(ledger)
    for cap in _kept(caps if isinstance(caps, list) else []):
        authored.capability(cap)


def _named(caps_by_file: dict[str, list[str]], *paths: str) -> list[str]:
    return sorted({cid for p in paths for cid in caps_by_file.get(p, [])})


def _route(url: str, origins: set[str]) -> str | None:
    try:
        parts = urlsplit(url)
    except ValueError:
        return None
    origin = f"{parts.scheme}://{parts.netloc}"
    return origin + (parts.path or "/") if origin in origins else None


def _exchange(src: Source, tx: dict, origins: set[str]) -> None:
    route = _route(tx["url"], origins)
    if route is None:
        return
    method, status = tx["method"].upper(), tx["status"]
    if tx.get("failure") or status is None:
        src.unknown(f"seq {tx['seq']}: {method} {route} has no complete response")
        return
    src.add(Found("http", [method, route, status], f"{method} {route} answers {status}", f"status {status}"),
            f"seq {tx['seq']}")


def capture_obligations(ledger: Ledger, rel: str, doc: dict, caps_by_file: dict[str, list[str]]) -> None:
    src = Source(ledger, rel, _named(caps_by_file, rel))
    origins = set(doc["origins"])
    for tx in doc["http"]:
        _exchange(src, tx, origins)


def _assert(src: Source, name: str, row: dict) -> None:
    where = f"step {row['index']}"
    if row["status"] == "cancelled":
        src.unknown(f"{where} of scenario {name} was cancelled; its assert gives no evidence")
        return
    inputs = json.dumps(row.get("inputs", {}), sort_keys=True)
    claim = f"scenario {name}: assert {row['target']} {inputs}"
    src.add(Found("assert", [name, row["target"], inputs], claim, row["status"]), where)


def scenario_obligations(ledger: Ledger, rel: str, doc: dict, caps_by_file: dict[str, list[str]]) -> None:
    src = Source(ledger, rel, _named(caps_by_file, rel, "C/" + doc["capture"]))
    asserts = [row for row in doc["steps"] if row["action"] == "assert"]
    if not asserts:
        src.unknown(f"scenario {doc['name']} has no assert step; it states no claim")
    for row in asserts:
        _assert(src, doc["name"], row)


def run_obligations(ledger: Ledger, rel: str, doc: dict, caps_by_file: dict[str, list[str]]) -> None:
    src = Source(ledger, rel, _named(caps_by_file, rel))
    if doc["status"] != "exited":
        src.unknown(f"run {doc['run_id']} ended {doc['status']}; it gives no exit code")
        return
    claim = f"{shlex.join(doc['argv'])} in {doc['workdir']} exits with the observed code"
    src.add(Found("run", [doc["argv"], doc["workdir"]], claim, f"exit {doc['exit_code']}"), "exit")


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


def _rows(owners: list[UnitClaims]) -> Iterator[tuple[UnitClaims, dict]]:
    for owner in owners:
        for row in owner.claims:
            yield owner, row


def apply_claims(ledger: Ledger, owners: list[UnitClaims], problems: list[str]) -> None:
    for owner, row in _rows(owners):
        item = ledger.items.get(row["obligation_id"])
        if item is None:
            problems.append(f"unit {owner.unit} claims {row['obligation_id']}, which is not in the ledger")
        else:
            _claim(item, owner, row["tests"])


def _owner(claim: Claim, verifier: str | None) -> dict:
    return {"unit": claim.unit, "tests": claim.tests, "spec_sha256": claim.spec_sha256,
            "claims_sha256": claim.claims_sha256, "verifier_sha256": verifier}


def _many(units: list[str], count: int) -> str:
    if len(units) > 1:
        return f"{count} units claim it ({', '.join(units)}); 1 owner closes an obligation"
    return f"unit {units[0]} claims it more than 1 time"


def _unowned(item: dict, claimants: list[Claim]) -> bool:
    if item["status"] in UNCLAIMABLE:
        if claimants:
            item["problems"].append(f"a {item['status']} obligation is not closed by a claim")
        return True
    if len(claimants) > 1:
        item["problems"].append(_many(sorted({c.unit for c in claimants}), len(claimants)))
    return len(claimants) != 1


def resolve(item: dict, current: Callable[[str], str | None]) -> None:
    claimants = item.pop("claimants", [])
    if _unowned(item, claimants):
        return
    verifier = current(claimants[0].unit)
    item["owner"] = _owner(claimants[0], verifier)
    item["status"] = CLOSED if verifier else OWNED


def _uncovered(ledger: Ledger) -> list[str]:
    return sorted(oid for oid, i in ledger.items.items() if i["status"] == OPEN and not i.get("claimants"))


def _summary(doc: dict) -> dict:
    counts = Counter(i["status"] for i in doc["obligations"])
    return {"obligations": len(doc["obligations"]), **{s: counts[s] for s in STATUSES},
            "unknowns": len(doc["unknowns"]), "uncovered": len(doc["uncovered"]), "problems": len(doc["problems"])}


def _complete(doc: dict) -> bool:
    items = doc["obligations"]
    settled = bool(items) and all(i["status"] == CLOSED and not i["problems"] for i in items)
    return settled and not doc["unknowns"] and not doc["problems"]


def ledger_doc(ledger: Ledger, problems: list[str], current: Callable[[str], str | None]) -> dict:
    uncovered = _uncovered(ledger)
    for item in ledger.items.values():
        resolve(item, current)
    doc = {"obligations": sorted(ledger.items.values(), key=lambda i: (i["kind"], i["obligation_id"])),
           "unknowns": ledger.all_unknowns(), "uncovered": uncovered,
           "problems": [cut(p, MAX_REASON_CHARS) for p in problems]}
    return {**doc, "summary": _summary(doc), "complete": _complete(doc)}
